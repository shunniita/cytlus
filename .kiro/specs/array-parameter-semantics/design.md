# Design Document

## Overview

**Purpose**: 固定長配列を、structと同じく関数の引数と戻り値に使えるようにする。実引数はcalleeへ、戻り値は呼出し側へ、それぞれ独立したコピーとして渡る。
**Users**: Cyanで配列を関数へ渡す・関数から返すsourceを書く開発者と、生成Cを標準Cとしてコンパイルする開発者。
**Impact**: 現在は、意味解析が配列parameter（`src/semantic.rs:244`）と配列return（`src/semantic.rs:140`）を期限付きguardで拒否している。本設計はこの2つのguardを撤去し、`array-value-semantics`のwrapper表現を関数境界へ広げる。型検査とsignatureの生成は既存の経路をそのまま使う。新しく決めるのは、値位置（実引数、`return`の値）に書いた配列リテラルのC表現と、配列を返す呼出しの結果からの読み取りの2点だけである。

### Goals

- 配列parameterと配列returnを受理し、既存の型不一致診断と可変性診断で検査する（1.1〜1.6、2.1〜2.7）
- 実引数と戻り値をwrapperの値として渡し、コピーの独立性と評価回数を保つ（3.1〜3.7）
- 標準C99以降としてコンパイルでき、pointer調整で長さを失わないCを出す（4.1、4.2）
- 配列signatureを含まない既存sourceの生成Cを変えない（5.1〜5.4）

### Non-Goals

- 参照渡し、読み取り専用view、alias、slice（将来の参照spec）
- mutable parameter、bounds check、配列長の上限とスタック使用量（`target-array-length-limits`）
- 実引数どうしの評価順序（`expression-evaluation-order`）
- `main`の戻り値型の規則。structを返す`main`と同じく、本specでは検査しない
- parameterへの`const`付与（research.md参照）

## Boundary Commitments

### This Spec Owns

- 配列parameterと配列returnの受理。2つの期限付きguardの撤去
- 値位置の配列リテラル（実引数、`return`の値）のC表現と、その記録（`ArrayLiteralValueTable`）
- 配列を返す呼出しの結果を起点とするアクセス列の受理（`CallResultTable`の起点型の拡張）
- 上記に追従するテスト、利用者向け文書、roadmapのseam 1の更新

### Out of Boundary

- 型検査の規則。実引数と`return`の値の型一致は既存の`type_call`と`check_returned_value`が判定し、本specは診断を追加も変更もしない
- 可変性の規則。parameterへの代入は既存の`check_place_update`が拒否する
- wrapper表現、型定義の出力順、一時変数の共有規則、呼出し結果の描画契約（`array-value-semantics`）
- signatureとprototypeの生成形（`format_signature`は変更しない）
- 値としての`if`、配列同士の比較、mutable parameterの既存の拒否
- structリテラルのC表現（compound literalのまま）

### Allowed Dependencies

- `array-value-semantics`が導入した`ArrayAssignPlan`、`CallResultPlan`、`CTempType`、`render_array_literal_assignments`、`type_definitions`
- `src/cnames.rs`の`NameRegistry`と共有slotの割当て。新しい識別子の種類は導入しない
- Codegenは`ValidatedProgram`の公開経路だけを読む
- 新しい外部crateと新しいCヘッダを追加しない

### Revalidation Triggers

- **`array-value-semantics`**: designの「`CallResultPlan.ty`は現在の受理範囲では`Struct`」という事後条件は、本specで`Struct | Array`へ読み替える。要件6.3の「配列parameterと配列returnの既存の診断を変更しない」は、roadmapのSuperseded Ownershipに記録済みのとおり本specの完了で撤去する。承認済み文書の原文は書き換えない
- **`c-target-name-safety`**: 新しい識別子の種類は増えない。wrapper型名と一時変数は既存の割当て経路を使う。同specのテスト群を再実行して、安全性と決定性を再確認する
- **`type-system-and-semantic-analysis`**: 配列parameterと配列returnの期限付きguard（roadmap seam 1）を撤去する
- **`expression-evaluation-order`**: 実引数の評価順序を定める際、実引数の配列リテラルは共有slotへ組み立てるComma式であり、その内部は左から右へ順序付いている。実引数どうしの順序は本specでは与えない
- **将来の参照spec**: 値コピーが既定である。参照渡しは明示構文として加え、既定を変えない
- **`target-array-length-limits`**: 配列の値渡しは、calleeのparameterと戻り値の受け渡し領域の分だけスタック使用量を増やす。同specでは、配列を値で渡す・返す関数のスタック使用量も測定対象に含める。本specでは測定しない（5.4）

## Architecture

### Existing Architecture Analysis

- 型検査: `type_call`は各実引数に宣言型を期待型として渡し、構造比較で不一致を報告する。`check_returned_value`は戻り値型を期待型として渡す。`type_array_literal`は期待型が`Array`なら型付けできる。配列signatureに対して新しい検査は要らない。
- 宣言型: parameterの型は名前のspan、戻り値の型は関数名のspanで`DeclarationTypes`へ登録済み。`local_array_types_in_declaration_order`はstruct field以外の配列型をspan順に返すので、guardを外せばparameterと戻り値の配列型も`type_definitions`とwrapper名の割当てへ流れる。
- 生成C: `format_signature`はparameterと戻り値を`c_declarator`で組み立て、配列型はwrapper型名になる。型定義はprototypeより前に出る。
- 一時変数: `planned_temp_sites`が`ArrayAssignPlan`と`CallResultTable`の鍵を集め、共有slotへ名前を振る。`render_array_literal_assignments`は組み立て先の名前を受け取って要素ごとの代入を積む。

### Architecture Pattern & Boundary Map

```mermaid
graph TB
    Guards[collect_params and return check] --> Decl[DeclarationTypes]
    Decl --> Defs[type_definitions]
    TypeCall[type_call arguments] --> LitTable[ArrayLiteralValueTable]
    Return[check_returned_value] --> LitTable
    Access[type_index_access] --> CallTable[CallResultTable array base]
    LitTable --> Model[SemanticModel]
    CallTable --> Model
    Defs --> Model
    Model --> Validated[ValidatedProgram]
    Validated --> Names[CNames slots]
    Validated --> Codegen[CodeGenerator]
    Names --> Codegen
```

**Architecture Integration**:

- Selected pattern: `array-value-semantics`と同じ「semanticが位置鍵の計画を記録し、`CNames`がslotを配り、Codegenは読むだけ」
- Domain boundaries: 受理と計画はsemantic、名前は`CNames`、Cの字面はCodegen
- Existing patterns preserved: 位置鍵の計画表、`ValidatedProgram`の単一構築経路、共有slot、描画時の置き換え表
- New components rationale: `ArrayLiteralValueTable`は、Codegenが値位置の配列リテラルを識別し、組み立て用slotを引くために要る。それ以外は既存componentの条件拡張である
- Steering compliance: C99以降の標準C、外部crateなし、一時変数は順序または寿命を観測できる箇所だけ

### Technology Stack

| Layer | Choice / Version | Role in Feature | Notes |
|-------|------------------|-----------------|-------|
| Compiler | Rust（既存crate構成） | semantic・命名・Codegenの変更 | 新規crateなし |
| Target | 標準C99以降 | wrapperの値渡し、コンマ演算子 | 新規ヘッダなし。compound literalを新たに導入しない |
| Verification | gcc / clang（CI: GCC 14、Clang 18） | E2Eでの実行確認 | 新規ケースはC99でも実行する |

## C表現

| Cyan | 生成C |
|------|-------|
| `fn sum(xs: [i32; 3]) -> i32` | `i32 sum(cyan_array_i32_3 xs)` |
| `fn make() -> [i32; 2]` | `cyan_array_i32_2 make(void)` |
| `fn rows(m: [[i32; 2]; 2]) -> [[i32; 2]; 2]` | `cyan_array_i32_2x2 rows(cyan_array_i32_2x2 m)` |
| `sum(xs)`、`sum(b.values)`、`sum(m[0])`、`sum(make())` | `sum(xs)`、`sum(b.values)`、`sum(m.cyan_items[0])`、`sum(make())` |
| `sum([1, 2, 3])` | `sum((l.cyan_items[0] = 1, l.cyan_items[1] = 2, l.cyan_items[2] = 3, l))` |
| `rows([[1, 2], row])` | `rows((l.cyan_items[0].cyan_items[0] = 1, l.cyan_items[0].cyan_items[1] = 2, l.cyan_items[1] = row, l))` |
| `return xs;`、`return make();` | `return xs;`、`return make();` |
| `return [1, 2];` | `return l.cyan_items[0] = 1, l.cyan_items[1] = 2, l;` |
| `let v = make();` | `const cyan_array_i32_2 v = make();` |
| `make()[0]` | `(t = make(), t.cyan_items[0])` |
| `grid()[1][0]` | `(t = grid(), t.cyan_items[1].cyan_items[0])` |
| `points()[0].x` | `(t = points(), t.cyan_items[0].x)` |
| `sum([make()[0], 1, 2])` | `sum((l.cyan_items[0] = (t = make(), t.cyan_items[0]), l.cyan_items[1] = 1, l.cyan_items[2] = 2, l))` |

`l`は配列型の`Value` slot、`t`は戻り値型の`Value` slotで、いずれも`CNames`が割り当てる。

- parameterと戻り値はwrapperの値である。Cのstructは値で受け渡され、配列parameterのpointer調整（C99 §6.7.5.3p7）を受けない（4.2）。calleeのparameterは呼出し側のオブジェクトと別のオブジェクトであり、戻り値は呼出し側へコピーされる（3.1〜3.5）。
- 場所（binding、field、行）や呼出しの結果を実引数・`return`値に書く形は、Cの式そのものである。一時領域は要らない。
- 値位置の配列リテラルは、`array-value-semantics`の代入の右辺と同じく共有slotへ組み立て、末尾でslotを値として使う。compound literalは使わない（research.md「Decision: 値位置の配列リテラル」）。実引数は`AssignmentValue`文脈なので括弧が付き、`return`は`Value`文脈でComma形をそのまま出す。
- 配列を返す呼出しの結果を起点とするアクセス列は、structを返す場合と同じ`(t = call, chain)`で出す。C99の関数結果の寿命制約（§6.5.2.2p5）はwrapperでも変わらないためである。
- parameterには`const`を付けない。配列でないparameterの現行の出力に揃える。

## File Structure Plan

### Modified Files

- `src/semantic.rs`
  - 関数収集の`array return type`のguard（139〜143行）と、`collect_params`の`array parameter`のguard（244〜246行）を削除する
  - `DeclarationTypes::local_array_types_in_declaration_order`を`declared_array_types_in_declaration_order`へ改名し、doc commentの「配列parameterと配列returnは存在しない」を、parameterと戻り値の型も含む説明へ改める。guardの撤去後はparameterと戻り値の配列型も返すので、`local`のままでは名前が中身と合わなくなるためである。呼出し元は401行と、2889〜2897行のテストの2か所
  - `analyze_bodies`の戻り値と`SemanticModel`に`ArrayLiteralValueTable`を加え、`ValidatedProgram`へ`array_literal_value_at`・`array_literal_value_sites`を渡す
  - `check_returned_value`で、受理した`return`値が`Expression::ArrayLiteral`なら記録する
  - guardを期待する3つのテストを書き換える。1473行のmutable配列parameterのテストはmutable parameterの診断1件だけの期待へ、1503行の入れ子signatureのテストは受理の期待へ、1534行の独立した拒否を集計するテストは期待する診断位置から配列parameterと配列returnの型の2つを除いた期待へ変える
- `src/semantic/typing.rs`
  - `ArrayLiteralValueTable`を追加し、`TypingContext`へ載せる
  - `type_call`で、宣言型と一致した`Expression::ArrayLiteral`の実引数を記録する
  - `CallResultTable::record_access`の起点条件を`Struct | Array`へ広げ、`debug_assert`を合わせる
- `src/types.rs` — `ArrayLiteralValuePlan`を追加する
- `src/validated.rs` — `array_literal_value_at`・`array_literal_value_sites`を追加し、248〜257行のguardを期待するテストを、受理と計画の完全性の期待へ書き換える
- `src/cnames.rs` — `planned_temp_sites`に`ArrayLiteralValueTable`の鍵を`CTempType::Value(plan.ty)`として加える。既存の2表と同じく、`span_within(function, site)`で対象の関数に含まれる鍵だけに絞る
- `src/codegen.rs` — `render_expression_with`の`ArrayLiteral`分岐で、`array_literal_value_at(span)`が`Some`なら`render_array_literal_assignments`で組み立ててComma形を返す。`None`なら従来どおり`unreachable!`
- `src/codegen/tests.rs` — signature、値位置のリテラル、配列を返す呼出し結果の生成形の単体テストを追加する
- `tests/compile.rs` — 26〜41行を「``expected `[i32; 2]`, found `[i32; 3]` ``の1件だけ」の期待へ、55〜74行のglobal診断を`mut` parameterへ置き換える
- `tests/type_diagnostics.rs` — 66〜75行を、受理の期待へ書き換える
- `tests/e2e/cases/84_array_parameter_copies.cyan` 〜 `86_array_signature_composition.cyan` — 新規E2Eケース（Testing Strategy参照）。snapshotの期待出力も同名で追加する
- `docs/LANGUAGE_SPEC.md` — 422〜423行の「配列型の仮引数と配列型の戻り値は未サポート」を削除し、配列の値渡しの説明を加える
- `README.md`、`README.ja.md` — 19行の機能表と33行の「配列parameterと配列returnは未対応」を更新する
- `examples/array_test.cyan` — 6行目のコメント「配列を引数に取る関数はまだ書けないので」を削除する。プログラム本体は変えない
- `.kiro/steering/roadmap.md` — seam 1を解消済みにし、Specs一覧のcheckboxを更新する。`array-value-semantics`の項目（221〜222行）にある「配列parameterの受理は…引き続き所有する」「同specの完了までは既存の拒否を維持する」を、受理済みの記述へ改める。Superseded Ownershipの本specの行（196行）の「現在の所有」を、「完了時に撤去する」から撤去済みの記述へ改める

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|-------------|---------|------------|------------|-------|
| 1.1 | 配列parameterの宣言を受理 | SignatureAcceptance | `collect_params` | — |
| 1.2 | 未対応診断を出さない | SignatureAcceptance | guardの削除 | — |
| 1.3 | 型の合う実引数を受理 | 既存の`type_call`、ArrayLiteralValueRecorder、ArrayLiteralValueRenderer | 期待型の供給、`ArrayLiteralValueTable` | C表現 |
| 1.4 | 実引数の型不一致診断 | 既存の`type_call`、`type_array_literal` | Error Handlingの表 | — |
| 1.5 | callee内での読み取り | 既存の型付け | localと同じ規則 | — |
| 1.6 | parameterへの代入の拒否 | 既存の`check_place_update` | `parameters are immutable` | — |
| 2.1 | 配列returnの宣言を受理 | SignatureAcceptance | 関数収集 | — |
| 2.2 | 未対応診断を出さない | SignatureAcceptance | guardの削除 | — |
| 2.3 | 型の合う`return`を受理 | 既存の`check_returned_value`、ArrayLiteralValueRecorder、ArrayLiteralValueRenderer | 期待型の供給、`ArrayLiteralValueTable` | C表現 |
| 2.4 | `return`の型不一致診断 | 既存の`check_returned_value`、`type_array_literal` | Error Handlingの表 | — |
| 2.5 | 呼出し結果を書ける位置 | 既存の型付け（`resolve_let_type`、`type_assign`、`type_call`等） | 期待型の一致、可変性規則、Error Handlingの表 | — |
| 2.6 | 呼出し結果への添字・field | CallResultRecorder | `record_access`の`Array`起点 | C表現 |
| 2.7 | 型注釈なし`let`の型 | 既存の`resolve_let_type` | 変更なし | — |
| 3.1 | parameterが実引数のコピー | SignatureAcceptance、既存のwrapper表現 | wrapperの値渡し | C表現 |
| 3.2 | 呼出し結果が`return`値のコピー | SignatureAcceptance、既存のwrapper表現 | wrapperの値返し | C表現 |
| 3.3 | calleeの終了後も値を保つ | SignatureAcceptance、既存のwrapper表現 | 値返し | C表現 |
| 3.4 | 呼出し後の更新が戻り値に及ばない | SignatureAcceptance、既存のwrapper表現 | 値渡し・値返し | C表現 |
| 3.5 | 複数の実引数が独立 | SignatureAcceptance、既存のwrapper表現 | 値渡し | C表現 |
| 3.6 | 実引数と呼出しを各1回評価 | ArrayLiteralValueRecorder、ArrayLiteralValueRenderer | 式の描画、共有slot | C表現 |
| 3.7 | 呼出し1回、添字は呼出しの後 | CallResultRecorder、既存の`render_call_result` | `(t = call, chain)` | C表現 |
| 4.1 | C99以降でコンパイル | 全component | wrapper、Comma式 | Testing Strategy |
| 4.2 | pointer調整で長さを失わない | SignatureAcceptance、既存の`c_declarator` | wrapperの値渡し | C表現 |
| 5.1 | 配列signatureを含まないsourceの不変 | 全componentの適用条件 | 各変更は配列signatureか配列を返す呼出しがある入力にだけ効く | Integration（snapshot） |
| 5.2 | 配列fieldを持つstructの不変 | 同上 | 既存のstructの値渡しは変えない | Integration（snapshot） |
| 5.3 | mutable parameter等の診断の不変 | SignatureAcceptance | `mutable parameter`の`report_unsupported`は残す | Unit Tests |
| 5.4 | 参照・順序等の範囲外 | 該当なし（Non-Goals） | — | — |

## Components and Interfaces

| Component | Domain/Layer | Files | Intent | Req Coverage | Key Dependencies | Contracts |
|-----------|--------------|-------|--------|--------------|------------------|-----------|
| SignatureAcceptance | semantic | `src/semantic.rs` | 2つのguardを撤去し、宣言型の配列を`type_definitions`へ流す | 1.1, 1.2, 2.1, 2.2, 3.1–3.5, 4.2, 5.3 | DeclarationTypes (P0) | なし（既存の振る舞いの変更） |
| ArrayLiteralValueRecorder | semantic | `src/types.rs`、`src/semantic/typing.rs`、`src/semantic.rs`、`src/validated.rs`、`src/cnames.rs` | 値位置の配列リテラルを記録し、slotを割り当てる | 1.3, 2.3, 3.6 | TypingContext (P0) | Service, State |
| CallResultRecorder（拡張） | semantic | `src/semantic/typing.rs` | 配列を返す呼出しの結果を起点とするアクセス列を記録する | 2.6, 3.7 | CallResultTable (P0) | なし（既存の表の条件拡張） |
| ArrayLiteralValueRenderer | codegen | `src/codegen.rs` | 値位置の配列リテラルをComma式で出す | 1.3, 2.3, 3.6 | ValidatedProgram (P0), CNames (P0) | なし（既存の描画分岐の拡張） |

新しい公開契約を持つのはArrayLiteralValueRecorderだけである。ほかの3つは既存の関数の条件や分岐を変えるだけなので、下のブロックでは変更点と事前・事後条件だけを書く。

### semantic

#### SignatureAcceptance

| Field | Detail |
|-------|--------|
| Intent | 配列parameterと配列returnを宣言として受理する |
| Requirements | 1.1, 1.2, 2.1, 2.2 |

**Responsibilities & Constraints**

- `collect_params`と関数収集から`report_unsupported(…, "array parameter" / "array return type", …)`を削除する。`mutable parameter`の拒否は残す（5.3）。
- `DeclarationTypes`はparameterと戻り値の配列型を既に登録している。改名とdoc commentの修正だけを行い、登録の経路は変えない。
- 名前解決の順序、診断の順序、他の宣言診断は変えない。

- Preconditions: なし（既存の型解決が配列型を返す）。
- Postconditions: 診断なしのprogramでは、parameterと戻り値に現れる配列型の全層が`type_definitions`に1回ずつ含まれ、`CNames`がwrapper名を割り当てる。
- Invariants: `format_signature`はparameterと戻り値の両方を`c_declarator`で組み立て、wrapperは`// Struct Definitions`でprototypeより前に定義される。

#### ArrayLiteralValueRecorder

| Field | Detail |
|-------|--------|
| Intent | 実引数と`return`の値に書かれ、型付けに成功した配列リテラルを、リテラルのspanを鍵に記録する |
| Requirements | 1.3, 2.3, 3.6 |

**Responsibilities & Constraints**

- 記録する位置は2つだけである。`type_call`の実引数（`actual == declared`のとき）と、`check_returned_value`の`return`値（`actual == return_type`のとき）。
- 記録するのは最も外側のリテラルだけである。入れ子のリテラルはCodegenの組み立てが再帰的に降りる。
- `let`の初期値、代入の右辺、配列リテラルの要素、structリテラルのfieldは記録しない。これらは初期化子または`ArrayAssignPlan.literal`が扱う。

**Contracts**: Service [x] / State [x]

```rust
// src/types.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrayLiteralValuePlan {
    /// リテラルの型。常に`ResolvedType::Array`。組み立て用slotの宣言型になる。
    pub ty: ResolvedType,
}

// src/semantic/typing.rs
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct ArrayLiteralValueTable {
    /// 鍵は配列リテラル式のspan。
    entries: Vec<(Span, ArrayLiteralValuePlan)>,
}
impl ArrayLiteralValueTable {
    pub(crate) fn record(&mut self, literal: Span, ty: ResolvedType);
    pub(crate) fn plan_at(&self, literal: Span) -> Option<&ArrayLiteralValuePlan>;
    pub(crate) fn sites(&self) -> &[(Span, ArrayLiteralValuePlan)];
}

// src/validated.rs
impl ValidatedProgram<'_> {
    pub fn array_literal_value_at(&self, literal: Span) -> Option<&ArrayLiteralValuePlan>;
    pub fn array_literal_value_sites(&self) -> &[(Span, ArrayLiteralValuePlan)];
}
```

- Preconditions: `literal`は`Expression::ArrayLiteral`のspanで、期待型と一致する型付けに成功している。
- Postconditions: 同じspanを2回記録しない。`ty`は必ず配列型。鍵は`ArrayAssignPlan.literal`や`CallResultTable`の鍵と重ならない。根拠は`type_assign`が`Unit`を返すことで、代入式は実引数・`return`値として型不一致になり`ValidatedProgram`に至らない。この前提が崩れた場合は、`planned_temp_sites`の「1つのspanに一時変数の種類は1つ」のassertが検出する。
- Invariants: 記録は診断の有無に関わらず行ってよい。診断が1件でもあればC生成へ進まない。

**Implementation Notes**

- Integration: `BodyOutputs`と`analyze_bodies`の戻り値の組に表を加え、`SemanticModel`へ格納する。`planned_temp_sites`は、既存の2表と同じく`span_within(function, site)`で対象関数の鍵だけに絞り、各鍵を`CTempType::Value(plan.ty)`として集める。共有slotの規則（完全式ごと、型と出現順）はそのまま適用される。
- Validation: 完全性テストは、fixture内の期待span集合と照合する（`array-value-semantics`「ValidatedProgramの完全性」と同じ方式）。
- Risks: 同じ完全式に配列リテラルの実引数が2つある`f([a()], [b()])`は、出現順で別slotになる。`CNames`のテストで確かめる。

#### CallResultRecorder（拡張）

| Field | Detail |
|-------|--------|
| Intent | 起点の呼出しの型が`Array`でも計画を記録する |
| Requirements | 2.6, 3.7 |

- `record_access`の起点条件を`Expression::Call if matches!(base_type, Struct(_) | Array { .. })`へ広げ、`debug_assert!`も同じ条件にする。
- 起点が`Array`のとき、最初のアクセスは常に添字である（member accessは型付けで拒否される）。添字で記録した計画は、外側のfield・添字アクセスへ既存の規則で昇格する。
- 一時変数は`CTempType::Value(plan.ty)`で、宣言はwrapper型名になる。Codegenの`render_call_result`と描画契約は変更しない。

### codegen

#### ArrayLiteralValueRenderer

| Field | Detail |
|-------|--------|
| Intent | 値位置の配列リテラルを、共有slotへ組み立てるComma式として出す |
| Requirements | 1.3, 2.3, 3.6 |

**Responsibilities & Constraints**

- `render_expression_with`の`ArrayLiteral`分岐は、`self.validated.array_literal_value_at(expr.span())`が`Some`なら次を返す。
  - `render_array_literal_assignments(expr, temp, replacements, &mut parts)`で各葉の代入を積む。`temp`は`self.names.temp_at(expr.span())`。
  - 末尾に`temp`を置き、`parts.join(", ")`を`CExprForm::Comma`として返す。
  - `None`なら従来の`unreachable!`のままとする。初期化子の中のリテラルは`generate_initializer`が処理し、代入の右辺は`render_array_assignment`が処理する。
- 要素は左から順に、それぞれ1回だけ描画される（3.6）。要素の中の呼出し結果の計画は、既存の置き換え表を通して描画される。
- signatureと`return`、場所を渡す実引数の生成は変更しない。

**Implementation Notes**

- Integration: `in_context`の既存規則で、実引数（`AssignmentValue`）のComma形には括弧が付き、`return`（`Value`）には付かない。新しい文脈は追加しない。
- Validation: Testing Strategyの単体テストとsnapshot。
- Risks: 値位置のリテラルのslotは配列wrapper1個分の領域を関数に足す。個数は完全式あたりの同時使用数で決まり、呼出し位置の数には比例しない。

### ValidatedProgramの完全性

診断がない場合に、次を満たす。

- 実引数と`return`値に書かれたすべての配列リテラル（最も外側）に、ちょうど1つの`ArrayLiteralValuePlan`がある。それ以外の配列リテラルにはない。
- 配列を返す呼出しの結果を起点とするアクセス列には、主経路ごとの最大のspanにちょうど1つの`CallResultPlan`がある。
- parameterと戻り値に現れる配列型の全層が`type_definitions`に含まれる。

## Error Handling

- 新しい診断は追加しない。`array parameter is unsupported`と`array return type is unsupported`を削除する。
- 型不一致と可変性の違反は、配列型でない値と同じ既存の経路が報告する（1.4、1.6、2.4、2.5）。文言と報告位置は、誤りを含む式の形で決まる。

| 形（例） | 文言 | 報告位置 | 報告する既存処理 |
|---|---|---|---|
| 場所を渡す実引数の型不一致（`take(ys)`、`ys: [i64; 2]`／`take(m)`、`m: [[i32; 3]; 2]`を`[[i32; 2]; 2]`へ） | ``expected `[i32; 2]`, found `[i64; 2]` ``など、宣言型と実引数の型 | 実引数の式 | `type_call` |
| 配列リテラルの実引数の要素数不一致（`take([1, 2, 3])`） | `expected 2 elements, found 3` | リテラル（入れ子なら長さの合わない内側のリテラルごと） | `type_array_literal` |
| 配列リテラルの実引数の要素型不一致（`take([a, 2])`、`a: i64`） | ``expected `i32`, found `i64` `` | 要素の式 | `type_array_literal` |
| `return`の場所の型不一致（`return values;`、`[i32; 3]`を`[i32; 2]`へ） | ``expected `[i32; 2]`, found `[i32; 3]` `` | `return`の値 | `check_returned_value` |
| `return`の配列リテラルの要素数・要素型の不一致 | 上の2行と同じ | 上の2行と同じ | `type_array_literal` |
| 呼出し結果の型不一致（`let v: [i32; 3] = make();`） | ``expected `[i32; 3]`, found `[i32; 2]` `` | 初期値の式 | `resolve_let_type`（代入・実引数・`return`ではそれぞれ`type_assign`・`type_call`・`check_returned_value`） |
| 不変localへの呼出し結果の代入（`v = make();`） | ``cannot assign to immutable variable `v` `` | 代入先 | `check_place_update` |
| parameterへの代入（`xs = ys;`、`xs[0] = 1;`、`m[0] = row;`） | ``cannot assign to parameter `xs`; parameters are immutable``（要素・行なら`a field or element of `が入る） | 代入先 | `check_place_update` |

- どの形も、誤り1つにつき診断は1件である。配列リテラルの型付けが失敗すると`Poisoned`が返り、呼出し側は実引数・`return`値として2件目を重ねない。
- `mutable parameter`、値としての`if`、配列同士の比較の診断は変更しない（5.3）。
- 必須のslot名を引けない場合は、既存の`temp_at`と同じく内部の不変条件違反としてpanicする。

## Testing Strategy

### Unit Tests

- **semantic（guardの撤去と診断）**（1.1、1.2、1.4、1.6、2.1、2.2、2.4、2.5、5.3）:
  - `fn take(xs: [i32; 2]) -> i32`、`fn make() -> [i32; 2]`、入れ子`[[i32; 2]; 2]`のsignatureを診断0件で受理する。
  - Error Handlingの表の各行について、文言と報告位置を完全一致で確かめ、診断が1件だけであることとC sourceを出力しないことを確かめる。1.4の「いずれかの次元」は、外側の長さの不一致（`[i32; 3]`を`[i32; 2]`へ）と、内側の長さだけの不一致（`[[i32; 3]; 2]`を`[[i32; 2]; 2]`へ）の両方を置く。2.5は、`let`の初期値・代入・実引数・`return`の各位置での呼出し結果の型不一致と、不変localへの呼出し結果の代入を置く。parameterへの代入は、parameter自身、スカラ要素、多次元配列parameterの行の3つを置く。
  - `mut`parameter、値としての`if`、配列比較の既存の拒否を維持する。
- **`ArrayLiteralValueTable`**（1.3、2.3）:
  - `take([1, 2])`、`return [1, 2];`は、リテラルのspanを鍵に1件ずつ記録する。
  - `rows([[1, 2], [3, 4]])`は外側のリテラルだけを記録する。
  - `let xs: [i32; 2] = [1, 2];`、`xs = [1, 2];`、`Box { values: [1, 2] }`は記録しない。
  - `take([1, 2, 3])`（型不一致）では、診断が出る。記録の有無は問わない。
  - 各fixtureで、期待span集合と鍵・型・所属関数を照合する。
- **`CallResultTable`（`Array`起点）**（2.6、3.7）:
  - `make()[0]`、`grid()[1][0]`、`points()[0].x`は、最も外側のアクセス式を鍵に1件ずつ記録し、`ty`が戻り値の配列型になる。
  - `take(make())`、`let v = make();`、`return make();`はアクセスを伴わないので記録しない。
  - `make()[pick().i]`は外側の連なりと`pick().i`の2件を記録する。
- **`CNames`**（3.6）:
  - 値位置のリテラルと配列を返す呼出し結果の一時変数が`CTempType::Value(配列型)`として列挙される。
  - `take([a()], [b()])`は同じ完全式で別々のslotになる。別々の文の`take([1, 2]); take([3, 4]);`は1つのslotを共有する。
  - 配列signatureを含まない入力では、一時変数の名前と番号が従来と一致する。
- **Codegen**（3.1〜3.7、4.2）:
  - C表現節の各行について、生成Cが表のとおりになる。
  - signatureに`[`が現れない（pointer調整を受ける配列宣言が出ない）。
  - 値位置のリテラルでは、各要素が1回だけ現れ、実引数では括弧付き、`return`では括弧なしのComma式になる。
  - 配列を返す呼出し結果のアクセスでは、呼出しが1回だけ現れ、`make().`の形が残らない。

### Integration（snapshot）

- 既存83件のsnapshotが変わらないことを確認する（5.1、5.2）。guardの撤去は拒否されていた入力にだけ効き、`record_access`の拡張は配列を返す呼出しにだけ効き、リテラルの記録は配列signatureを持つ入力にだけ効くためである。
- 新規E2Eケースのsnapshotを追加し、差分がsignature、値位置のリテラル、呼出し結果のアクセスだけであることを目視で確認する。

### E2E（`tests/e2e/cases`、`// expect:`で判定）

- `84_array_parameter_copies`（1.1、1.3、1.5、3.1、3.5、3.6）: 配列リテラル、local、parameter、配列型field、多次元配列の行、呼出し結果を実引数に渡す。callee内で添字、多次元添字、要素のfield、localへのコピーを行う。同じ配列を2つのparameterに渡し、片方を経由した計算がもう片方に影響しないことを確かめる。入れ子の配列parameterを含む。
- `85_array_return_copies`（2.1、2.3、2.5、2.6、2.7、3.2、3.3、3.4）: 配列リテラル、local、parameter、配列型field（`return b.values;`）、多次元配列の行（`return m[0];`）を`return`し、呼出し後に返却元を書き換えても戻り値が変わらないことを確かめる。呼出し結果を`let`（型注釈なしを含む）、代入、配列リテラルの要素、structリテラルのfield、実引数、`return`に書く。`make()[0]`、`grid()[1][0]`、`points()[0].x`を読む。呼出し後に実引数の配列を書き換えても、以前の戻り値が変わらないことを確かめる（calleeがparameterをそのまま返す場合を含む）。
- `86_array_signature_composition`（3.6、3.7、4.1）: `take(make())`、`take([make()[0], 1])`、添字内の呼出し結果、ループ内の呼出し、再帰呼出し、短絡で未評価の側にある配列を返すtrap関数を組み合わせる。trap関数が呼ばれないこと、ループごとに値が更新されること、再帰で外側の一時値が壊れないことを確かめる。
- 既存の`78`〜`83`と、配列を含まないケースは期待値を変えずに通る。
- 新規の3ケースは、既定のC11に加えて`-Std c99`でも実行する（4.1）。

### 全体検証

- `pwsh -NoProfile -File tests/run_compact.ps1`
- `pwsh tests/e2e/run_e2e.ps1 -Compiler gcc -Std c99 -Filter '*array*'`と、`-Compiler clang`での同じ実行
- `c-target-name-safety`のテスト群を含む全unit test（`cargo test`）で、識別子の安全性と決定性を再確認する
