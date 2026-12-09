# Gap Analysis: binding-mutability-and-assignment

調査日: 2026-09-25（`main` 1f2f642、bitwise-logic-operators マージ後）。要件は未承認の状態で調べた。

## Analysis Summary

- 必要な変更は既存の4境界（parser → AST → `ScopeStack`/`type_assign` → `generate_statement`）に収まる。新しいモジュールは不要。
- 要件を書いたあとに入った spec（checked arithmetic、shift、bitwise）は代入の意味論に触れていない。要件の前提は今も成り立つ。
- Req 3.6（代入可能な場所の検査）は新機能ではなく、既存の欠陥の修正にあたる。現状 `f() = 3;` と `(x + 1) = 2;` は診断なしで不正な C になる（下の実測を参照）。
- 移行の重さは source 側ではなく snapshot 側にある。source の更新箇所は約20件だが、Req 5.1 の `const` 付与で期待 C 77件の大半が変わる。
- design で決めることは3点。`const` の置き方、`ValidatedProgram` がどうやって可変性を渡すか、代入の評価順（Req 5.4）。

## 現状

| 層 | 場所 | 現状 | 要件とのギャップ |
|---|---|---|---|
| Lexer | [token.rs:141](../../../src/token.rs#L141) | `mut` は予約語 `TokenType::Mut` | なし |
| Parser | [parser.rs:415](../../../src/parser.rs#L415) `parse_let_statement` | `let` の直後に識別子を要求し、`let mut` は「expected a variable name」で失敗 | `mut` を読んで AST に載せる（Req 1.1–1.2） |
| Parser | [parser.rs:297](../../../src/parser.rs#L297) `parse_function_params` | 引数位置の `mut` は「a parameter name」の汎用パースエラーになる | Req 1.5 は `mut` 位置を指す専用診断を求める。パーサーで拒否するか、読んだうえで sema が拒否するかを design で決める |
| AST | [ast.rs:77](../../../src/ast.rs#L77) `Statement::Let` | 可変性フィールドがない | `mutable: bool` 相当の追加。`Statement::Let` のパターンマッチは parser テストなどに約10箇所ある |
| Sema | [semantic.rs:833](../../../src/semantic.rs#L833) `Binding` | `name` と `state` だけを持つ | 可変性と、引数かどうかの区別を持たせる。Req 2.3 と 3.5 は引数専用の文言を求めているので、bool 1個では足りない |
| Sema | [semantic.rs:868](../../../src/semantic.rs#L868) `declare_binding` と [semantic.rs:990](../../../src/semantic.rs#L990) `declare_parameter` | 宣言の入口が2つに分かれている | 両方で可変性の種別を登録する |
| Sema | [typing.rs:1981](../../../src/semantic/typing.rs#L1981) `type_assign` | 左右の型一致だけを見る。左辺は `operand_type` にそのまま渡している | 左辺の形を検査し、root binding をたどって可変性を判定する（Req 2, 3）。左辺の解決に失敗すると `operand_type` が `None` を返し、`Poisoned` で抜けるので、Req 2.5・3.7・4.3 の派生診断抑止は今の早期 return の流れに乗せられる |
| Validated | [validated.rs:53](../../../src/validated.rs#L53) `resolved_type_at` | 宣言 span をキーに型を渡している | 可変性を同じように宣言 span で引けるようにする必要がある。Codegen は `ValidatedProgram` だけを読むという制約がある |
| Codegen | [codegen.rs:562](../../../src/codegen.rs#L562) と [codegen.rs:187](../../../src/codegen.rs#L187) `c_declarator` | `{base} {name}{dims} = init;` の形で出力し、`const` は付かない | 不変の束縛に `const` を付ける（Req 5.1–5.3）。配列は要素型に const が付けば要素も変更不能になり、構造体も `const T x` で field が変更不能になる。C99 で表現できる |

### 実測（Req 3.6 の現状）

```text
fn main() -> i32 { let x: i32 = 0; f() = 3; (x + 1) = 2; x = 5; return x; }
```

診断は出ず、次の C が生成される。

```c
f() = 3;
(cyan_temp0 = x, cyan_checked_add_i32(cyan_temp0, 1)) = 2;
```

どちらも C の左辺値ではないので、C コンパイラの段階で落ちる。

## 移行の規模

| 対象 | 件数 | 備考 |
|---|---|---|
| `.cyan` で束縛を更新しているもの | 13 | E2E 11件（07, 09, 11, 12, 15, 18, 19, 20, 57, 63, 74）と`examples/`の2件。当初2件と数えたのはgrepの誤りで、2026-09-26のレビューで訂正した |
| Rust テスト内のインライン source で代入を含むもの | 約16 | `codegen/tests.rs` 5、`semantic.rs` 4、`compile.rs` 3、`parser.rs` 2、ほか。grep による概数 |
| snapshot の期待 C | 77ファイル、ローカル宣言約291行 | 不変束縛に `const` を付けると大半の行が変わる。roadmap seam 4 のとおり、`let mut` への移行と同じ作業単位で一度だけ更新する |

snapshot の差分の大半は `const` の機械的な付与になる。目視レビューの負担を減らすため、Codegen の変更と snapshot 更新を1コミットにまとめ、source の移行とは分けると確認しやすい。

## 実装アプローチの候補

### Option A: 既存コンポーネントを拡張する（有力）

- parser、AST、`Binding`、`type_assign`、`ValidatedProgram`、`generate_statement` にそれぞれ最小限の追加をする。
- ✅ 境界が要件の Boundary Candidates と1対1に対応する。新しいファイルは不要。
- ❌ `semantic.rs`（4531行）と `typing.rs`（4042行）がさらに大きくなる。

### Option B: 代入先の検査を新モジュールに切り出す

- 左辺の形の分類と root 探索を `semantic/place.rs` のような独立モジュールにする。`returns.rs` を切り出したときと同じ形。
- ✅ 巨大ファイルの肥大を避けられる。左辺の分類は純粋関数なので単体テストしやすい。
- ❌ root binding の可変性を引くには `ScopeStack` へのアクセスが必要なので、インターフェースを1本設計する必要がある。

### Option C: ハイブリッド

- 左辺の分類（binding / field / index / 代入不可）と root 名の抽出だけを純粋関数として切り出す。可変性の照会と診断は `type_assign` の中に置く。
- 切り出す範囲は design でのファイルサイズ判断に任せる。

## Research Needed（design で決めること）

1. **`const` の綴り**: `const i32 x` と `i32 const x` のどちらにするか。roadmap seam 4 により、この spec の design で確定させる。Codegen が生成する一時変数（`cyan_temp0`）は対象外にする。
2. **可変性の受け渡し**: `resolved_type_at` と同じく宣言 span をキーにした表にするか、`ResolvedType` と対にした構造体にするか。
3. **Req 1.5 の拒否位置**: パーサーで `mut` を読んで AST に保持し、sema が専用診断を出す方法と、パーサーで専用診断を出す方法がある。既存の「パースは受理し、sema が未対応として拒否する」パターン（roadmap seam 1）に揃えるなら前者になる。
4. **Req 5.4 の評価順**: `arr[i + 1] = g()` のように左右に副作用や検査付き算術がある場合、C の `=` は左右オペランドの評価順を規定しない。既存の評価順の取り決め（ブランチ `docs/sync-status-and-evaluation-order` 周辺）と照らし合わせ、要件どおり「それぞれ1回だけ評価」で足りるのか、順序も規定するのかを確認する。
5. **初期化子との相互作用**: `let x: i32 = y = 1;` は今も値位置の `Unit` として拒否される。可変性の診断とどちらを先に出すかを Req 4.3 に沿って決める。

## Complexity & Risk

- **Effort: M（3〜7日）**。各層の変更は小さいが、snapshot 77件の再生成と目視確認が工数の大半を占める。
- **Risk: Low〜Medium**。既存パターンの延長で書ける。リスクは snapshot 差分の大きさでレビューが粗くなることと、Req 5.4 の評価順の解釈の2点。

---

# Design Decisions（2026-09-25、design生成時）

Discovery: light（既存コンパイラの拡張。新しい依存なし）。

## Research Needed の解決

1. **`const`の綴り**: `const T x`（前置）とする。`c_declarator`の組み立てを変えずに先頭へ足すだけで済み、配列は要素、structはmemberまで変更不能になる。一時変数`cyan_temp*`は対象外。Codegenはlocalのアドレスを取らない（`&`を生成する箇所がない）ので、`const`化で型が合わなくなる経路はない。
2. **可変性の受け渡し**: `ValidatedProgram`に表を追加しない。可変性は宣言された事実で、意味解析が決め直す値ではないため、Codegenは検証済みASTの`Statement::Let.mutability`を読む。型は推論で決まるので表が要るが、可変性はそうではない。
3. **parameterの`mut`**: parserで受理して`Parameter.mut_span`に残し、global収集で`report_unsupported("mutable parameter")`とする。roadmap seam 1（配列parameter）と同じ「構文は受理し、意味解析が未対応として拒否する」パターンに揃えた。
4. **評価順（Req 5.4）**: steering `tech.md`の`EO-ASSIGN-ORDER`（2026-09-15承認）は左辺を右辺より先に評価すると定めるが、「添字代入」の順序の実装は`expression-evaluation-order`（未起票）が所有すると roadmap に明記されている。Req 5.4は「各1回」だけを求めており、既存の`lhs = rhs`生成で満たせる。順序はOut of Boundaryとした。要件の変更は不要。
5. **初期化子との相互作用**: `let y: i32 = x = 1;`の可変性診断と値位置`Unit`拒否は独立した原因なので、両方報告する。

## Synthesis

- **Generalization**: 直接代入と部分更新を`Place`（`Direct`/`Part`/`NotAPlace`）の1つの分類にまとめた。Req 2と3の判定は同じroot探索と由来照会で済む。
- **Build vs Adopt**: 外部に採用できるものはない。既存の`report_unsupported`、`operand_type`の早期return、診断の`span.start` sortを再利用する。
- **Simplification**: 新しいモジュールもValidatedProgramのAPIも作らない。`assignment_place`は`type_assign`の唯一の呼び出し元のそばに置く。Gap分析のOption B/Cのうち、ファイル分割は見送った（追加は数十行の見込み）。

## Risks

- snapshot 77件の差分が大きく、レビューが粗くなる。差分が`const `の追加だけであることをスクリプトで確かめ、コミットを分ける。
- `const`のstructをcompound literalで初期化する形、`const`の多次元配列、compound literalを要素に持つ`const`のstruct配列は、gccの`-std=c99`と`-std=c23`で`-Wall -Wextra -pedantic`でも警告なしでコンパイルでき、実行結果も正しかった（2026-09-25に確認）。

---

# Requirements Revision（2026-09-26、設計レビュー NO-GO への対応）

## 指摘

設計レビュー（Codex）で P1 が1件あった。配列型の代入先は型が合えば可変性検査も通り、既存の`lhs = rhs`生成で`xs = { 2 };`、`xs = ys;`、`arrays.values[0] = { 4 };`という不正なCになる。cyancは終了コード0、`gcc -std=c99`は3件ともエラーになることを再現した。

同じ原因（Cの配列は値として代入も初期化もできない）で、代入以外の形も不正なCになることを追加で確かめた。

| 形 | 生成C | gcc |
|---|---|---|
| `let zs: [i32; 1] = ys;` | `i32 zs[1] = ys;` | invalid initializer |
| `[ys, ys]` | `{ ys, ys }` | pointerからintへの初期化 |
| `Box { values: ys }` | `(Box){ .values = ys }` | 同上 |
| `let v = b.values;` | `i32 v[1] = b.values;` | invalid initializer |
| `let row = m[0];` | `i32 row[1] = m[0];` | invalid initializer |
| `let c = b;`（配列fieldを持つstruct） | `Box c = b;` | 正常（Cのstruct代入は配列memberもコピーする） |

## 決定

ユーザーが案3を選んだ（2026-09-26）。

- 本specは配列型の代入先を未対応として暫定拒否する（新Req 3.8）。可変性の診断より先に判定し、可変性の診断は重ねない。右辺の型不一致は独立した原因として報告する。
- 配列値のコピーの意味とC表現は、新spec `array-value-semantics`（未起票）が所有する。代入以外の3形もそこで扱う。`array-parameter-semantics`は、その表現を使って関数境界を扱う。roadmapのSpecsとseam 5に反映した。
- 撤去条件: `array-value-semantics`が配列型の代入を生成できるようにした時点で3.8を撤去し、2.1、3.1、3.2の「配列型でない」という限定を外す。
- 本specの完了は、配列値の問題全体の解決を意味しない。代入以外の3形は完了後も不正なCを生成する既知の未解決として、requirementsのBoundary Contextに明記した。
- 未解決の形は「配列リテラル以外の配列型の式」で括る。変数だけでなく配列型fieldと多次元配列の行も同じ原因で壊れることを実測した（2026-09-26）。
- `const`宣言は`array-value-semantics`のC表現を制約する（宣言後の`memcpy`では`const`配列を初期化できない）。designのRevalidation Triggersとroadmap seam 5に記した。
- 生成前にこれら3形も拒否する暫定対策は採らない。採る場合は非更新sourceの受理を約束するReq 6.1の見直しが必要になるため、範囲に含めなかった。

## 再承認の対象

requirementsの変更箇所は次のとおり。spec.jsonの要件承認を外した。

- Boundary Context: Out of scopeへの「配列値のコピーの意味とC表現」の追加、「暫定拒否と撤去条件」「既知の未解決」の2項目の追加
- 2.1、3.1、3.2: 「配列型でない」という限定の追加
- 3.8: 新設

---

# 敵対的レビューの反映（2026-09-26）

`/code-review`、`/ponytail-review`、`/mino-design-by-contract`の結果を反映した。

- 移行対象を13件（E2E 11件、examples 2件）に訂正した。E2Eは`cargo test`が読まないので、タスク3.4は`cargo test`の失敗一覧ではなく、この固定の一覧で移行する。
- `mut`付きparameterは由来を`Local(Mutable)`として登録し、代入にD3/D4を重ねずD6だけを出す（Req 4.3）。
- `binding_origin`の`Invalid`分岐と`Option`を削った。`Invalid`の束縛は`resolve`が失敗するので到達しない。
- roadmapのBoundary Strategyにあった「可変性と配列引数は独立」を、新しい依存に合わせて直した。
- 棄却: 「`mut`は予約語ではない」という指摘。`token.rs`で`TokenType::Mut`として予約済みで、`let mut = 1;`は現状でも拒否される。
