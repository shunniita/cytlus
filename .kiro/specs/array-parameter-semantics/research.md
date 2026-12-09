# Research & Design Decisions

## Summary

- **Feature**: `array-parameter-semantics`
- **Discovery Scope**: Extension（`array-value-semantics`のwrapper表現を関数境界へ広げる）
- **Key Findings**:
  - 配列parameterと配列returnの型検査は、既存の`type_call`と`check_returned_value`がそのまま扱える。実引数には宣言型が、`return`の値には戻り値型が期待型として渡り、配列型の一致は構造比較で判定される。新しい型検査は要らない。
  - 生成Cは、wrapperを値で受け渡すだけで関数境界を越えられる。`format_signature`は`c_declarator`経由でwrapper型名を出し、型定義（`// Struct Definitions`）はprototypeより前に出る。parameterと戻り値の型は宣言位置で`DeclarationTypes`へ登録済みなので、guardを外せば`type_definitions`とwrapper名の割当てへ自動的に流れる。
  - 本specで新しい仕組みが要るのは1点だけである。値位置（実引数、`return`の値）に書いた配列リテラルは、semanticが受理するのにCodegenが`unreachable!`で落ちる。この形のC表現を決める必要がある。
  - `make()[0]`は、`CallResultTable::record_access`が起点の型を`Struct`に限っているため計画が記録されない。`Array`を加えるだけで、既存の一時変数経路（`CTempType::Value`）が配列wrapperにも使える。

## Research Log

### 既存の型検査が配列signatureを扱えるか

- **Context**: guardを外した後、実引数と`return`の検査を新設する必要があるか。
- **Sources Consulted**: `src/semantic/typing.rs`の`type_call`（1691行）、`type_array_literal`（2027行）、`src/semantic.rs`の`check_returned_value`（1055行）、`resolve_type`（739行）。
- **Findings**:
  - `type_call`は各実引数に`signature.params[i]`を期待型として渡し、`actual != declared`で不一致を報告する。`ResolvedType::Array`の比較は要素型と長さを含む構造比較である。
  - `type_array_literal`は期待型が`Array`のときだけ型付けできる。実引数と`return`の値には期待型が届くので、`f([1, 2])`と`return [1, 2];`は型付けできる。
  - `check_returned_value`は戻り値型を期待型として渡し、不一致を`expected …, found …`で報告する。
  - `tests/compile.rs:26`のテストは、guard 2件に加えて「`expected [i32; 2], found [i32; 3]`」の3件目が出ることを既に確かめており、そのコメントは「配列のシグネチャが将来書けるようになっても残る誤り」と書いている。
  - ただし配列リテラルの実引数・`return`値では、`type_array_literal`が先に要素数（リテラルの位置へ`expected N elements, found M`）と要素型（要素の位置へ`expected …, found …`）を報告して`Poisoned`を返す。このため、呼出し側の`expected [i32; 2], found [i32; 3]`は出ない（`src/semantic/typing.rs:2044〜2061`）。
- **Implications**: 要件1.3、1.4、2.3、2.4は既存の診断で満たされる。本specは診断を追加しない。文言と報告位置は式の形で変わるので、designのError Handlingに形ごとの表を置き、テストで完全一致を確かめる。

### 生成Cの関数境界

- **Sources Consulted**: `src/codegen.rs`の`format_signature`（487行）、`c_declarator`（191行）、`generate`（316〜410行）、`src/semantic.rs`の`DeclarationTypes`（846〜888行）、`src/cnames.rs`の`CNames::build`（120行〜。wrapper名の割当ては346〜355行）。
- **Findings**:
  - `format_signature`はparameterと戻り値の両方を`c_declarator`で組み立てる。`c_declarator`は配列型を`names.array_type(ty)`（wrapper型名）へ写すので、`cyan_array_i32_3 sum(cyan_array_i32_3 xs)`が出る。
  - 型定義は`// Struct Definitions`の見出しの下に`type_definitions`の順で出力され、その後に`// Function Prototypes`が出る。signatureに現れるwrapperは、prototypeの時点で完全型である。
  - parameterの型は名前のspan、戻り値の型は関数名のspanを鍵に`DeclarationTypes`へ登録される。`local_array_types_in_declaration_order`はstruct field以外の配列型をspan順に返すので、parameterと戻り値の型もここに含まれる。同関数のdoc commentは「診断なしのprogramでは配列parameterと配列returnは存在しない」と書いており、これは本specで更新が要る。
  - `CNames::build`は`type_definitions`の各配列型にwrapper名を割り当てる。新しい識別子の種類は増えない。
  - Cのstructは値で受け渡しでき、pointer調整を受けない。wrapperの値渡しで要件4.2を満たす。
- **Implications**: signatureとprototypeの生成に変更は要らない。変更はguardの撤去と、`DeclarationTypes`のdoc comment・名前の修正だけである。

### 値位置の配列リテラル

- **Context**: `f([1, 2])`と`return [1, 2];`は型付けを通るが、`render_expression_with`の`ArrayLiteral`分岐は`unreachable!("array literal requires initializer context")`である（`src/codegen.rs:852`）。
- **Sources Consulted**: `src/codegen.rs`の`render_array_literal_assignments`（938行）、`render_array_assignment`（864〜936行）、`StructLiteral`分岐（818〜830行）、`in_context`（105〜128行）、`src/cnames.rs`の`planned_temp_sites`（527行）。`array-value-semantics/research.md`「一時領域の比較」と「Decision: 本specが導入する一時変数は完全式をまたいで共有する」。
- **Findings**:
  - structリテラルは、どの式位置でもcompound literal `(Box){ .values = … }`として出る。
  - 配列リテラルの代入では、`array-value-semantics`がcompound literalをやめ、共有slotの一時変数へ要素ごとに組み立ててから代入する形を採った。理由は、`-O0`ではcompound literalが代入文の数だけスタック領域を積み上げる一方、共有slotは完全式あたりの同時使用数で上限が決まるためである。同specのTechnology Stack表は「新たにcompound literalを導入しない」と定めている。
  - `render_array_literal_assignments`は、組み立て先の名前と置き換え表を受け取り、入れ子の配列リテラルを再帰的に降りて要素ごとの代入をpartsへ積む。この関数は値位置でもそのまま使える。
  - 実引数は`AssignmentValue`文脈で描画され、Comma形には括弧が付く。`return`は`Value`文脈で、Comma形をそのまま出す（既存の`return cyan_temp0 = 2, cyan_checked_add_i32(cyan_temp0, 3);`と同じ）。
  - `planned_temp_sites`は「1つのspanに一時変数の種類は1つ」を検査する。実引数と`return`の配列リテラルのspanは、`ArrayAssignPlan.literal`（代入の右辺）や呼出し結果の鍵と一致しない。`type_assign`は`Unit`を返すので、`f(xs = [1, 2])`や`return xs = [1, 2];`は型不一致で拒否され、`ValidatedProgram`に至らない。
- **Implications**: 値位置の配列リテラルは、代入の右辺と同じ「共有slotへ組み立ててから値として使う」形で出す。semanticが対象のリテラルを記録し、Codegenは`(l.cyan_items[0] = e1, …, l)`を出す。詳細はDesign Decisions。

### 配列を返す呼出しの結果からの読み取り

- **Context**: `make()[0]`は`array return type is unsupported`で拒否されている（`tests/type_diagnostics.rs:66`、2026-09-28のpanic修正で追加）。guardを外すと、C99の関数結果の寿命制約（§6.5.2.2p5）を避ける必要がある。
- **Sources Consulted**: `src/semantic/typing.rs`の`CallResultTable::record_access`（1027〜1053行）、`type_index_access`（1833行）、`type_member_access`（1877行）、`src/cnames.rs`の`planned_temp_sites`、`src/codegen.rs`の`render_call_result`（971行）と`c_temp_declarator`（200行）。
- **Findings**:
  - `record_access`は、起点が`Expression::Call`で型が`Struct`のときだけ計画を作る。`debug_assert!(matches!(plan.ty, ResolvedType::Struct(_)))`も同じ前提を置く。
  - 起点の型が`Array`なら、添字アクセスだけが型付けを通る（member accessは`member access does not accept`で拒否）。`make()[0].x`は、添字で記録した計画がmember accessへ昇格する既存の経路で扱える。
  - 一時変数は`CTempType::Value(plan.ty)`で宣言され、`c_temp_declarator`→`c_declarator`がwrapper型名を出す。共有slotの規則は型ごとなので、配列型のslotも同じ規則に乗る。
- **Implications**: `record_access`の条件を`Struct | Array`へ広げる。Codegenと`CNames`の変更は要らない。`array-value-semantics` designの「`ty`は現在の受理範囲では`Struct`」という事後条件は、本specのRevalidation Triggerで読み替える。

### 撤去するguardと追従が要るテスト・文書

- **Sources Consulted**: `rg`による`array parameter|array return type|配列parameter|配列return`の全件検索。
- **Findings**:
  - guard本体: `src/semantic.rs:139〜143`（return）、`src/semantic.rs:244〜246`（parameter）。
  - テスト: `src/semantic.rs`の1487行付近と1519〜1521行、`src/validated.rs:248〜257`、`tests/compile.rs:26〜41`と`55〜74`、`tests/type_diagnostics.rs:66〜75`。
  - 文書: `docs/LANGUAGE_SPEC.md:422〜423`、`README.md:19、33`、`README.ja.md:19、33`、`examples/array_test.cyan:6`のコメント「配列を引数に取る関数はまだ書けないので」。
  - roadmap: `array-value-semantics`の項目（221〜222行）にある「配列parameterの受理は…引き続き所有する」「同specの完了までは既存の拒否を維持する」。
  - roadmap: seam 1（`type-system-and-semantic-analysis` ↔ `array-parameter-semantics`）、Specs一覧のcheckbox。Superseded Ownershipの読み替えは要件承認時に追記済み。
- **Implications**: File Structure PlanとTesting Strategyに、上の各位置を個別に挙げる。

## Architecture Pattern Evaluation

| Option | Description | Strengths | Risks / Limitations | Notes |
|--------|-------------|-----------|---------------------|-------|
| A. wrapperの値渡し | parameterと戻り値をwrapper型の値としてC関数へ渡す | signature生成に変更なし。structと同じ意味。pointer調整を受けない | 大きい配列ではコピーとスタック使用が増える | 採用。要件で値コピーと決定済み |
| B. constポインタ渡し | parameterを`const W *`で渡し、callee側のアクセスを`->`へ変える | コピーなし | callee側の描画、一時値のアドレス取得、returnとの非対称。要件の値コピーと将来の参照構文の余地に反する | 却下 |

## Design Decisions

### Decision: 値位置の配列リテラルは共有slotへ組み立ててから値として使う

- **Context**: `f([1, 2])`、`return [1, 2];`、その入れ子（`f([[1, 2], [3, 4]])`）と要素に式を含む形（`f([g()[0], 1])`）を、標準CとしてC生成する必要がある。
- **Alternatives Considered**:
  1. compound literal `(cyan_array_i32_2){ { 1, 2 } }` — Codegen 1行で済み、structリテラルの既存の出し方と揃う。
  2. 共有slotへの組み立て `(l.cyan_items[0] = 1, l.cyan_items[1] = 2, l)` — 代入の右辺と同じ経路。semanticが対象のリテラルを記録し、`CNames`が`Value(配列型)`のslotを割り当てる。
- **Selected Approach**: 2。`type_call`で受理した配列リテラルの実引数と、`check_returned_value`で受理した配列リテラルの`return`値を、リテラルのspanを鍵に`ArrayLiteralValueTable`へ記録する。Codegenは`render_array_literal_assignments`で組み立て、末尾にslot名を置いたComma形を返す。
- **Rationale**:
  - `array-value-semantics`は「新たにcompound literalを導入しない」と定め、`-O0`でcompound literalが出現数だけ領域を積み上げる測定結果を根拠に、代入の右辺を共有slot方式へ変えた。値位置でも同じ蓄積が起きるので、同じ方式で上限を保つ。
  - 実引数は`AssignmentValue`文脈なのでComma形に括弧が付き、`return`はComma形をそのまま書ける。既存の文脈別括弧規則で足りる。
  - 組み立て処理は既存関数の再利用で、入れ子と要素内の呼出し結果（置き換え表）も既に扱える。
- **Trade-offs**: semanticに記録表が1つ増える。structリテラル（compound literal）と配列リテラル（共有slot）で出し方が揃わないが、これは`array-value-semantics`が代入で既に選んだ非対称である。
- **Follow-up**: 同じ完全式に配列リテラルの実引数が2つある場合（`f([a()], [b()])`）に、別々のslotが割り当たることを`CNames`のテストで確かめる。structリテラルのfield内の配列リテラルは`generate_initializer`を通るので、記録しない。

### Decision: 呼出し結果の計画を配列型の起点にも記録する

- **Context**: `make()[0]`、`grid()[1][0]`、`points()[0].x`を、C99の関数結果の寿命制約に触れずに生成する。
- **Alternatives Considered**:
  1. `record_access`の条件を`Struct | Array`へ広げる。
  2. 配列を返す呼出しの結果への添字だけを別の表で扱う。
- **Selected Approach**: 1。計画の構造、一時変数の種類、Codegenの描画契約はそのまま使う。
- **Rationale**: `CTempType::Value(ty)`とその宣言は型を問わない。昇格の規則（外側のアクセスへ計画を移す）も型に依存しない。
- **Trade-offs**: なし。`debug_assert`と、`array-value-semantics` designの事後条件の記述を読み替える。

### Decision: 配列parameterに`const`を付けない

- **Context**: Cyanのparameterは不変で、不変localには`const`が付く。配列parameterにも付けるかを要件段階で保留した。
- **Alternatives Considered**:
  1. 付けない。既存の配列でないparameterと同じ扱い。
  2. 配列parameterにだけ付ける。
  3. すべてのparameterに付ける。
- **Selected Approach**: 1。
- **Rationale**: 現在の生成Cは、どの型のparameterにも`const`を付けていない。2は型で扱いが割れ、3は全snapshotを書き換える別の変更である。parameterへの代入はsemanticが拒否するので、`const`が無くてもCyanの意味は保たれる。
- **Follow-up**: 全parameterへの`const`付与を望むなら、`c-target-fidelity`系の後続specとして起票する。

### Decision: `main`の戻り値型が配列である形は本specで規定しない

- **Context**: 配列returnを許すと`fn main() -> [i32; 2]`が書けるようになる。
- **Selected Approach**: 要件のOut of scopeに従い、`main`の戻り値型の規則は本specで変えない。structを返す`main`が現在検査されていないのと同じ扱いである。
- **Follow-up**: `main`のsignature規則を定めるspecが起票されたら、配列も同じ規則へ含める。

## Risks & Mitigations

- 値位置のリテラルの記録漏れ — `ValidatedProgram`の完全性テストで、fixture内の期待span集合と照合する。`array-value-semantics`と同じ方式。
- 一時変数のspan衝突（同じspanに2種類） — `planned_temp_sites`の既存assertで検出する。`type_assign`が`Unit`を返すため、代入の右辺と値位置のリテラルは同じspanにならない。
- 大きい配列の値渡しによるスタック使用 — Out of boundary（要件5.4）。本specでは測定しない。`target-array-length-limits`へ、配列を値で渡す・返す関数も測定対象に含めるよう申し送る（design.md Revalidation Triggers）。
- 既存snapshotの変化 — guardの撤去は拒否されていた入力にだけ効き、`record_access`の拡張は配列を返す呼出しにだけ効き、リテラルの記録は配列signatureを持つ入力にだけ効く。既存83件のsnapshotが変わらないことを検証項目にする。

## References

- `.kiro/specs/array-value-semantics/design.md` — wrapper表現、一時変数の共有規則、呼出し結果の描画契約
- `.kiro/specs/array-value-semantics/research.md` — 「一時領域の比較」「Decision: 本specが導入する一時変数は完全式をまたいで共有する」
- [C99 draft N1256](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1256.pdf) — §6.5.2.2p5（関数結果へのアクセス）、§6.5.2.5（compound literal）、§6.7.5.3p7（parameterの配列型の調整）
- `.kiro/steering/tech.md` — C99以降、`EO-POLICY`
- `.kiro/steering/roadmap.md` — seam 1、Superseded Ownership
