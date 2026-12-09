# Technical Design: binding-mutability-and-assignment

## Overview

Cyanの束縛に不変と可変の区別を導入する。`let`は不変、`let mut`は可変とし、直接代入、field更新、配列要素更新の可否をすべて代入先のroot bindingの可変性で決める。違反と代入できない左辺は意味解析で診断し、C生成に進ませない。

変更は既存の4境界に収める。parserは`mut`をASTへ保持し、意味解析の`ScopeStack`は束縛ごとに可変性と由来（local か parameter か）を持つ。`type_assign`は左辺の型付けに成功したあとで場所の形とrootの可変性を検査する。Codegenは検証済みASTの宣言から可変性を読み、不変の宣言に`const`を付ける。

副次的な効果として、今は診断されずに不正なCへ流れている`f() = 3;`や`(x + 1) = 2;`が、代入できない左辺として拒否されるようになる。

配列型の代入先（`xs = ys`、`xs = [2]`、`arrays.values[0] = [4]`）も今は不正なCになる。Cの配列は値として代入できないためで、この形は未対応として暫定的に拒否する（Req 3.8）。配列値のコピーの意味とC表現は`array-value-semantics`（未起票）が定め、そこでこの拒否を撤去する。

### Goals

- `let`と`let mut`の区別を構文、意味解析、生成Cで一貫させる。
- 直接代入と部分更新を1つのroot binding規則で判定し、原因診断に派生診断を重ねない。
- 既存の非更新sourceは`mut`なしで受理を続ける。`const`付与によるsnapshotの変更は1回で済ませる。

### Non-Goals

- mutable parameterの実装。parameter位置の`mut`は専用診断で拒否するだけにとどめる。
- 参照、alias、所有権、borrow、bounds checkの規則。
- 再宣言、shadowing、初期化前使用の既存規則の変更。
- 配列値のコピー。配列型の代入先は拒否するだけで、生成方法は定めない。配列リテラル以外の配列型の式を初期値、配列リテラルの要素、structリテラルのfieldに書く形（`let zs = ys;`、`let v = b.values;`、`let row = m[0];`、`[ys, ys]`、`Box { values: ys }`）は代入ではないのでこの機能では扱わず、完了後も不正なCを生成する。
- 代入の左右の評価順序。`EO-ASSIGN-ORDER`（steering `tech.md`）の実装は`expression-evaluation-order`が所有する。

## Boundary Commitments

### This Spec Owns

- `let mut`構文と、parameter位置の`mut`を受理して専用診断へ回す構文経路。
- ASTの`Mutability`と、`Parameter`が持つ`mut`の位置。
- 意味解析における束縛の由来（可変local、不変local、parameter）の記録と照会。
- 代入先の分類（binding、field、配列要素、代入不可）と、root bindingによる更新可否の判定。
- 可変性違反、parameterへの更新、代入不可の左辺、mutable parameter未対応、配列型代入未対応の5種類の診断文言。
- 配列型の代入先を拒否する暫定guardと、その撤去条件（Revalidation Triggers）。
- 不変のlocal宣言に`const`を付ける生成規則と、それに伴うsnapshot、source、文書の移行。

### Out of Boundary

- 代入の左右や添字の評価順序。生成Cは今のまま`lhs = rhs`を出力し、Cの未規定な順序を引き継ぐ。`EO-POLICY`への不適合は`expression-evaluation-order`が解消する。
- 生成されるparameter宣言。parameterはCyan上で不変だが、C側に`const`は付けない（Req 5はlocal bindingだけを対象にする）。
- Codegenが導入する一時変数（`cyan_temp*`）の宣言。Cyanの束縛ではないので可変性の規則を適用しない。
- 配列値のコピーの意味とC表現。`array-value-semantics`が所有する。
- 固定長配列parameterの意味。`array-parameter-semantics`が所有し、それまでの「array parameter is unsupported」guardは変更しない。
- `Diagnostic`、`Span`、診断表示形式。

### Allowed Dependencies

- `structured-error-reporting`の`Diagnostic::new`と、`semantic.rs`での`span.start`によるsort（Req 4.2のsource順はこのsortが担う）。
- `type-system-and-semantic-analysis`の`ScopeStack`と、宣言時の予約名・重複診断。
- `core-type-checking-and-inference`の`type_assign`、`operand_type`、`TypeResult::Poisoned`による派生診断抑止。
- `c-target-name-safety`の`CNames`と`c_declarator`。宣言子の組み立て方は変えず、先頭に修飾子を足すだけにする。
- 外部crateは追加しない。

### Revalidation Triggers

- 不変localの`const`宣言は、`array-value-semantics`が選べるC表現を制約する。`const i32 zs[1]`は宣言後の`memcpy`では初期化できないので、配列を値として初期化する表現（structで包む、初期化専用のhelperなど）は`const`宣言と両立する形でなければならない。同specのdesignでこの制約を確認する。
- `array-value-semantics`が配列型の代入を生成できるようにしたら、配列型代入のguard（D7）を撤去する。撤去後は配列型の代入先も`AssignTarget`とroot bindingの可変性で判定され、Req 2.1、3.1、3.2の「配列型でない」という限定を外す要件改訂が必要になる。D7の診断テストは受理テストへ置き換える。
- `Binding`の由来の形、または代入先分類の規則を変えた場合、`array-parameter-semantics`を再確認する。配列parameterの要素更新はこの規則の上に載る。
- mutable parameterを導入する場合は、`BindingOrigin::Parameter(Mutable)`をD6の抑止用から本来の意味へ移し、C側の`const`方針を見直す。
- `expression-evaluation-order`が代入の生成形を一時変数へ変える場合、その一時変数が`const`宣言と衝突しないことを確認する。
- `c_declarator`の出力形を変える場合、`const`の前置位置を再確認する。

## Architecture

### Existing Architecture Analysis

- パイプラインは lexer → parser → `validate_program`（名前解決と型付けを1回の走査で行う）→ `ValidatedProgram` → Codegen。
- 意味解析は`ScopeStack`で束縛を持ち、宣言の入口は`declare_binding`（local）と`declare_parameter`の2つ。
- `type_assign`は左辺を`operand_type`で型付けし、失敗時は`Poisoned`で抜ける。この早期returnが名前解決と添字の失敗からの派生診断を止めている。
- 未対応機能は構文で受理し、意味解析が`report_unsupported`で「… is unsupported」と拒否する。配列parameterと同じパターンをparameterの`mut`にも使う。

### Architecture Pattern & Boundary Map

```mermaid
graph LR
    Parser --> Ast
    Ast --> ScopeStack
    Ast --> TypeAssign
    ScopeStack --> TypeAssign
    TypeAssign --> Diagnostics
    Ast --> Codegen
    ScopeStack -.-> Validated
    Validated --> Codegen
```

- 可変性は宣言された事実であり、推論で決まる値ではない。そのため`ValidatedProgram`に新しい表は作らず、Codegenは`ValidatedProgram::program()`が返す検証済みASTの`Statement::Let.mutability`を読む。「Codegenは`ValidatedProgram`だけを受け取る」という制約はそのまま守られる。
- 依存方向は ast → semantic → validated → codegen の既存の向きに従う。`Mutability`はastに置き、semanticとcodegenが参照する。

### Technology Stack

| Layer | Choice / Version | Role in Feature | Notes |
|---|---|---|---|
| Compiler | Rust（既存toolchain） | parser、意味解析、Codegenの拡張 | 外部crateなし |
| 生成C | C99以降 | `const`修飾でCyanの不変性を表す | C99の自動変数`const`とcompound literal初期化の範囲内 |

## File Structure Plan

### Modified Files

- `src/ast.rs` — `Mutability`列挙を追加する。`Statement::Let`に`mutability`、`Parameter`に`mut_span: Option<Span>`を追加する。
- `src/parser.rs` — `parse_let_statement`が`let`直後の`mut`を読む。`parse_function_params`がparameter名の前の`mut`を読み、その位置を保持する。
- `src/semantic.rs` — `Binding`に`origin: BindingOrigin`を追加する。`declare_binding`は`Mutability`を受け取り、`declare_parameter`は`Parameter(mutability)`由来で登録する。`binding_origin(name)`照会を追加し、名前の探索は`lookup`へ一本化する。global収集でparameterの`mut_span`を`report_unsupported(…, "mutable parameter", span)`へ渡す。
- `src/semantic/typing.rs` — `type_assign`に代入先の分類とroot binding検査を加える。分類は同ファイル内の純粋関数`assignment_place`として置く。
- `src/codegen.rs` — `Statement::Let`の生成で、`Mutability::Immutable`なら宣言の先頭に`const `を付ける。
- `src/codegen/tests.rs`、`src/semantic.rs`と`src/semantic/typing.rs`のtest module、`src/parser.rs`のtest、`tests/*.rs` — 新規テストと、代入を含むインラインsourceの`let mut`移行（対象は検査を有効にした直後の失敗一覧で確定する）。
- `tests/e2e/cases/*.cyan`のうち束縛を更新する11件（`07_while_loop`、`09_struct_assign`、`11_array_assign`、`12_loop_array`、`15_logical_ops`、`18_bool`、`19_numeric_fidelity`、`20_cast`、`57_float_literals`、`63_expression_parentheses`、`74_bitwise_operators`）— 更新される束縛を`let mut`にする。これらはsnapshotとE2Eの共通入力で、`cargo test`は読まない。
- `examples/array_test.cyan`、`examples/phase2_test.cyan` — 更新される束縛を`let mut`にする。どのテストも実行しないので、移行後に`cyanc`でコンパイルが通ることを手で確かめる。
- `tests/snapshot/expected/*.c` — 不変宣言の`const`付与に伴う再生成（77件）。
- `tests/float/stop.cyan` — 更新される束縛を`let mut`にする。float matrixのstop suite（`float-release`段）だけが読む入力。
- `src/validated.rs`、`tests/bitwise_checks.rs`、`tests/cli.rs`、`tests/compile.rs` — テスト内sourceの`let mut`移行と、CLI・コンパイル経路の新規テスト。
- `README.md`、`README.ja.md`、`docs/LANGUAGE_SPEC.md` — `let`/`let mut`の規則を現行仕様として記述する。

新規ファイルは作らない。`assignment_place`は`type_assign`だけが呼ぶ小さな純粋関数なので、`typing.rs`に置く。

## System Flows

```mermaid
flowchart TD
    Start[assignment] --> Classify[classify the place]
    Classify -->|not a place| Invalid[report invalid left-hand side]
    Invalid --> Inner[type both sides only for their own errors]
    Classify -->|place with root| TypeLeft[type the left side]
    TypeLeft -->|failed| Poison[return Poisoned without more diagnostics]
    TypeLeft -->|typed| ArrayCheck{target type is an array}
    ArrayCheck -->|yes| Unsupported[report array assignment unsupported]
    ArrayCheck -->|no| Origin[look up root origin]
    Unsupported --> Value
    Origin -->|mutable| Ok[accept]
    Origin -->|immutable local| Immut[report immutable variable]
    Origin -->|immutable parameter| Param[report parameter]
    Immut --> Value[type the value against the target type]
    Param --> Value
    Ok --> Value
```

- 場所かどうかは左辺の形だけで決まるので、型付けより先に分類する。代入できない式を値として型付けすると、`Unit`を返す呼び出し（`g() = 1`）で値位置の`Unit`拒否が根本原因の代わりに出てしまう。代入できない式では、左辺を式文と同じ位置で型付けし、両辺の内側の誤りだけを報告する。右辺には、左辺の型が分かっていて`Unit`でなければ、それをリテラルの手掛かりとして渡す（渡さないと`g() = 3000000000`で既定の`i32`に収まらないという派生診断が出る）。左辺の型との不一致は代入先の誤りから派生するので報告しない。
- 場所の左辺の型付けに失敗したら、配列型・可変性の検査も右辺の型付けも行わない。これは既存の挙動で、Req 2.5、3.7、4.3の抑止はこの早期returnが担う。
- 配列型の代入先は可変性を調べる前に拒否する。`let`の配列に`mut`を足すよう促しても、足したあとで結局未対応になるからである。guardを撤去すれば、同じ代入先はそのまま可変性の検査へ進む。
- 場所と可変性の診断は右辺の型検査を止めない。右辺の型不一致は代入先の可変性から派生するものではなく、独立した原因なので両方を報告する（Req 2.4、4.2）。診断の出力順は既存のspan順sortが決める。
- rootが`Invalid`の束縛なら、`resolve`が`None`を返すので左辺の型付けが失敗し、可変性の検査には到達しない。
- 同一スコープの再宣言（重複する仮引数、仮引数と同名の`let`を含む）が拒否されると、先の束縛が残る。再宣言側に`mut`があれば先の束縛を可変にする。利用者は可変を意図しており、先の束縛の可変性で代入を咎めると再宣言の診断から派生した2件目になる（Req 4.3）。どちらにも`mut`が無ければ、代入の拒否は独立した原因として報告する。再宣言の診断そのものは変えない（Req 6.4）。
- 配列型の仮引数への要素代入・全体代入では、`array parameter is unsupported`に加えて仮引数更新または配列型代入の診断が出る。仮引数が不変であることと配列型代入が未対応であることは、配列仮引数の未対応とは独立した原因なので抑止しない。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|---|---|---|---|---|
| 1.1 | `let`は不変 | Parser, ScopeStack | `Mutability::Immutable`, `declare_binding` | — |
| 1.2 | `let mut`は可変 | Parser, ScopeStack | `Mutability::Mutable`, `declare_binding` | — |
| 1.3 | 可変性以外の解決と型は共通 | ScopeStack | `resolve`は`origin`を参照しない | — |
| 1.4 | shadowing時は解決先自身の可変性 | ScopeStack | `binding_origin`は`resolve`と同じ内側優先の探索 | Origin |
| 1.5 | parameterの`mut`は専用診断 | Parser, global収集 | `Parameter.mut_span`, `report_unsupported` | — |
| 2.1 | 配列型でない可変localへの代入を受理 | TypeAssign | `assignment_place`, `BindingOrigin::Local(Mutable)` | Ok |
| 2.2 | 不変localへの代入を拒否 | TypeAssign | 診断 D1 | Immut |
| 2.3 | parameterへの代入を拒否 | TypeAssign | 診断 D3 | Param |
| 2.4 | 型不一致診断を維持 | TypeAssign | 既存の`expected …, found …` | Value |
| 2.5 | 未定義名から派生させない | TypeAssign | 左辺型付け失敗時の早期return | Poison |
| 3.1 | 可変rootの配列型でないfield更新を受理 | TypeAssign | `AssignTarget::Place { part: true }` | Ok |
| 3.2 | 可変rootの配列型でない要素更新を受理 | TypeAssign | `AssignTarget::Place { part: true }` | Ok |
| 3.3 | 多段のaccessは最初のbindingで判定 | TypeAssign | `assignment_place`の再帰 | Classify |
| 3.4 | 不変rootの部分更新を拒否 | TypeAssign | 診断 D2 | Immut |
| 3.5 | parameter rootの部分更新を拒否 | TypeAssign | 診断 D4 | Param |
| 3.6 | 代入不可の左辺を拒否 | TypeAssign | 診断 D5、型付けより先に分類 | Invalid |
| 3.7 | field/index解決失敗から派生させない | TypeAssign | 左辺型付け失敗時の早期return | Poison |
| 3.8 | 配列型の代入先を未対応として拒否 | TypeAssign | 診断 D7、可変性検査の前に判定 | ArrayCheck |
| 4.1 | 更新対象のspan | TypeAssign | 左辺全体の`Expression::span()` | — |
| 4.2 | 独立した違反をsource順に報告 | TypeAssign, 既存sort | `span.start`によるsort | Value |
| 4.3 | 重複する派生診断を抑止 | TypeAssign, ScopeStack | 早期return、`mut`付きparameterを可変として登録、再宣言の`mut`を先の束縛へ引き継ぐ | Poison, Inner |
| 4.4 | 診断があればCを出力しない | 既存パイプライン | `validate_program`の`Err` | — |
| 4.5 | 表示形式を維持 | 既存Diagnostic | 変更なし | — |
| 5.1 | 不変localは`const` | Codegen | `const `前置 | — |
| 5.2 | 可変localに修飾なし | Codegen | 前置なし | — |
| 5.3 | 不変struct・配列も変更不能 | Codegen | `const T x`、`const T x[N]` | — |
| 5.4 | 代入先と値を各1回評価 | Codegen | 既存の`lhs = rhs`生成を維持。配列型はD7で拒否済みなので、生成される代入はすべてCで代入可能な型になる | — |
| 5.5 | C99以降 | Codegen | 自動変数の`const`だけを使う | — |
| 6.1 | 非更新sourceは`mut`なしで受理 | 全体 | snapshotの入力sourceは変更しない | — |
| 6.2 | `let`の束縛の更新は拒否 | TypeAssign | 診断 D1, D2 | Immut |
| 6.3 | `mut`追加は可変性以外を変えない | Codegen, ScopeStack | 差分は`const `の有無だけ | — |
| 6.4 | 再宣言・shadowing・初期化前使用は不変 | ScopeStack | `declare_binding`の既存判定を維持 | — |
| 6.5 | 参照等を完了条件に含めない | — | Non-Goals | — |

## Components and Interfaces

| Component | Layer | Intent | Req Coverage | Key Dependencies | Contracts |
|---|---|---|---|---|---|
| Parser（let・parameter） | 構文 | `mut`の読み取りとASTへの保持 | 1.1, 1.2, 1.5 | ast (P0) | State |
| ScopeStack | 意味解析 | 束縛の由来の記録と照会 | 1.1–1.4, 6.4 | ast (P0) | Service |
| TypeAssign | 意味解析 | 代入先の分類、配列型guard、更新可否の判定 | 2.x, 3.x, 4.1–4.3, 6.2 | ScopeStack (P0), operand_type (P0) | Service |
| Codegen（let宣言） | 生成 | 不変宣言の`const`化 | 5.x, 6.3 | ValidatedProgram (P0), c_declarator (P1) | — |

### 構文

#### Parser と AST

| Field | Detail |
|---|---|
| Intent | `let mut`とparameter位置の`mut`を読み、ASTに残す |
| Requirements | 1.1, 1.2, 1.5 |

**Responsibilities & Constraints**
- `let`の直後に`mut`があれば読み進め、`Mutability::Mutable`を記録する。なければ`Immutable`とする。`mut`のあとに識別子がなければ既存の「expected a variable name after `let`」系のパースエラーになる。
- parameter名の前に`mut`があれば読み進め、`Parameter.mut_span = Some(mut_token.span)`とする。拒否は意味解析が行う。パースを失敗させないので、同じ関数内の他の誤りも続けて報告される。

**Contracts**: State [x]

```rust
pub enum Mutability {
    Immutable,
    Mutable,
}

Statement::Let {
    token: Token,
    mutability: Mutability,
    name: Identifier,
    value: Expression,
    value_type: Option<TypeSyntax>,
}

pub struct Parameter {
    pub mut_span: Option<Span>,
    pub name: Identifier,
    pub param_type: TypeSyntax,
}
```

- Invariants: `Statement::Let`の`name`と`token`の位置は変わらない。宣言spanをキーにした型の表（`resolved_type_at`）はそのまま使える。

### 意味解析

#### ScopeStack

| Field | Detail |
|---|---|
| Intent | 束縛の由来を記録し、代入検査へ返す |
| Requirements | 1.1, 1.2, 1.3, 1.4, 6.4 |

**Responsibilities & Constraints**
- `declare_binding`は`Mutability`を受け取り、`BindingOrigin::Local(mutability)`で登録する。重複、予約名、構造体名の判定と、判定に失敗したときの`Invalid`登録は変えない。
- `declare_parameter`は`Mutability`を受け取り、`BindingOrigin::Parameter(mutability)`で登録する。`mut`付きのparameterは`Parameter(Mutable)`になる。`mut`はD6で既に拒否しているので、その変数への代入にD3/D4を重ねない（Req 4.3）。プログラムは診断ありで終わるのでCは出力されない。
- `resolve`と`binding_kind`は`origin`を見ない。可変性は名前解決と型に影響しない（Req 1.3）。
- `binding_origin`は`resolve`と同じく内側のscopeから探し、最初に一致した束縛の由来を返す。shadowingの解決先と可変性の参照先が常に一致する（Req 1.4）。

**Contracts**: Service [x]

```rust
enum BindingOrigin {
    Local(Mutability),
    Parameter(Mutability),
}

impl ScopeStack {
    fn declare_binding(
        &mut self,
        name: &Identifier,
        mutability: Mutability,
        struct_names: &HashSet<&str>,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<BindingId>;

    fn binding_origin(&self, name: &str) -> Option<BindingOrigin>;
}
```

- `resolve`、`binding_kind`、`binding_origin`は同じ内側優先の探索（`lookup`）を共有する。
- Postconditions: 名前が見つからなければ`None`。代入検査は左辺の型付けに成功したあとで呼ぶので実際には`Some`になるが、`None`でも診断を出さずに終える（panicしない）。

#### TypeAssign

| Field | Detail |
|---|---|
| Intent | 代入先が場所であること、配列型でないこと、root bindingが更新を許すことを検査する |
| Requirements | 2.1–2.5, 3.1–3.8, 4.1–4.3, 6.2 |

**Responsibilities & Constraints**
- `assignment_place`は左辺の形だけを見る純粋関数とする。`Identifier`は`Place { root, part: false }`、`MemberAccess`と`IndexAccess`は`object`・`array`を再帰的にたどり、`Identifier`に行き着けば`Place { root, part: true }`、それ以外に行き着けば`NotAPlace`を返す。`part`は診断の文言だけが使う。
- 検査の順序は System Flows のとおり。配列型と可変性の検査は`check_place_update`にまとめ、直接代入と部分更新で共有する。
- 配列型の判定には、左辺の型付けで得た`target`が`ResolvedType::Array`かどうかを使う。配列の中のscalarやstructの要素（`a[i] = 1`、`ps[0] = p`）は配列型ではないので通常どおり可変性で判定する。配列fieldを含むstruct全体の代入（`b = c`）もstruct型なので拒否しない。Cのstruct代入は配列memberごとコピーする。
- 診断のspanは左辺全体の`left.span()`とする（Req 4.1）。

**Contracts**: Service [x]

```rust
enum AssignTarget<'a> {
    Place { root: &'a Identifier, part: bool },
    NotAPlace,
}

fn assignment_place(left: &Expression) -> AssignTarget<'_>;
```

**診断文言**

| ID | 条件 | 文言 |
|---|---|---|
| D1 | `part: false`、root が不変local | ``cannot assign to immutable variable `x` `` |
| D2 | `part: true`、root が不変local | ``cannot assign to a field or element of immutable variable `p` `` |
| D3 | `part: false`、root が不変parameter | ``cannot assign to parameter `x`; parameters are immutable`` |
| D4 | `part: true`、root が不変parameter | ``cannot assign to a field or element of parameter `p`; parameters are immutable`` |
| D5 | `NotAPlace` | `invalid left-hand side of assignment` |
| D6 | parameter位置の`mut`（`mut`のspan） | `mutable parameter is unsupported`（既存の`report_unsupported`） |
| D7 | 場所だが代入先の型が配列 | `array assignment is unsupported`（`typing.rs`の既存`report_unsupported`） |

- D1とD2は、どのbindingを`let mut`にすれば直るかがわかるようにroot名を示す。
- D7は可変性の診断（D1–D4）を置き換える。右辺の型不一致は独立した原因なので、D7と併せて報告する（Req 3.8、4.2）。
- D6はglobal収集で報告する。同じparameterの型が配列ならarray parameter診断も別に出る。それぞれ独立した原因である。`mut`付きparameterへの代入はD6だけになる（ScopeStack参照）。

**Implementation Notes**
- 括弧はASTに残らないので、`(x) = 1`は`Place { root: x, part: false }`として扱う。
- `let y: i32 = x = 1;`では、内側の代入の可変性診断と、外側の値位置`Unit`拒否が両方出る。原因が独立しているので抑止しない。

### 生成

#### Codegen（let宣言）

| Field | Detail |
|---|---|
| Intent | 不変のlocal宣言を`const`付きで出力する |
| Requirements | 5.1–5.5, 6.3 |

**Responsibilities & Constraints**
- `Statement::Let`の`mutability`が`Immutable`なら、`c_declarator`の結果の先頭に`const `を付ける。`const i32 x = 0;`、`const i32 arr[3] = { 1, 2, 3 };`、`const Point p = (Point){ .x = 1, .y = 2 };`の形になる。
- Cでは配列の`const`は要素へ、structの`const`はmemberへ及ぶので、Req 5.3は前置1箇所で満たせる。
- `const`の位置は`const T`（修飾子前置）とする。C sourceで最も一般的な書き方で、`c_declarator`の組み立てを変えずに済む。
- 代入式の生成（`lhs = rhs`）は変えない。配列型の代入はD7で意味解析が拒否するので、Codegenに配列の代入は届かない。左辺と右辺はC上でそれぞれ1回ずつ評価される（Req 5.4）。順序は Out of Boundary。

## Error Handling

- 追加する診断はすべて意味解析のエラーで、`validate_program`が`Err`を返すのでCは出力されない（Req 4.4）。
- 回復: 可変性の違反は束縛の状態を変えない。以降の参照と代入は同じ束縛に対して通常どおり検査され、同じ束縛への独立した違反はそれぞれ報告される。

## Testing Strategy

### Unit Tests

- Parser: `let mut x = 1;`と`let mut x: i32 = 1;`が`Mutable`、`let x = 1;`が`Immutable`になる。`fn f(mut a: i32)`が`mut_span`に`mut`の位置を持つ（1.1, 1.2, 1.5）。
- `assignment_place`: `x`、`p.x`、`a[i]`、`a[i].x`、`p.xs[0]`、`f()`、`f().x`、`[1, 2][0]`、`x + 1`の分類（3.3, 3.6）。
- ScopeStack: shadowingの双方向（外側が不変で内側が`let mut`なら更新可、逆は不可）（1.4）。

### Semantic Tests（診断）

- `mut`付きparameterへの代入がD6の1件だけになる（4.3）。
- D1–D7それぞれの文言とspan（2.2, 2.3, 3.4, 3.5, 3.6, 3.8, 1.5, 4.1）。
- D7の対象: `let mut`の配列への直接代入、配列型fieldへの代入、多次元配列の行の置き換え。いずれも可変性診断を伴わない。`let`の配列への代入もD7の1件だけになる。長さの違う配列を代入するとD7と型不一致の2件になる（3.8, 4.2）。
- D7の対象外: 配列のscalar要素、struct要素、配列fieldを含むstruct全体への代入は、可変性だけで判定される（3.1, 3.2）。
- 可変rootへの直接代入、field更新、配列要素更新、多段更新は無診断（2.1, 3.1, 3.2, 3.3）。
- 未定義名への代入、未定義fieldへの代入、添字の型誤りのある代入は原因診断1件だけ（2.5, 3.7, 4.3）。
- 不変localへの型不一致代入は D1 と型不一致の2件をsource順に出す（2.4, 4.2）。
- 独立した2つの違反が両方source順に出る（4.2）。
- 既存の再宣言、初期化前使用の診断が変わらない（6.4）。

### Codegen Tests

- 不変のscalar、struct、配列、多次元配列が`const`付きで出る。可変の同じ宣言は`const`なしで出る（5.1, 5.2, 5.3）。
- 同じsourceの`let`と`let mut`で、生成Cの差が宣言の`const `だけである（6.3）。
- 一時変数`cyan_temp*`の宣言に`const`が付かない。
- 既存テスト`parentheses_preserve_existing_array_initializer_acceptance`（`src/codegen/tests.rs`）は、不正なCの`xs = { 2 };`と`arrays.values[0] = { 4 };`を期待している。代入の部分はD7の診断テストへ移し、初期値の`.values = { { 3 } }`の確認だけを残す。

### Integration / E2E

- snapshot 77件を再生成し、差分が`const `の追加だけであることを機械的に確認する（6.1, 5.1）。
- e2e（gccでコンパイルと実行）: `const`付きの生成Cがwarningなしでコンパイルでき、`11_array_assign`と`57_float_literals`が`let mut`で従来の結果を返す（5.5, 3.2）。
- CLI: 可変性診断の表示がファイル名、行、列、source引用、caretの既存形式で出る。診断があればC出力ファイルを作らない（4.4, 4.5）。

## Migration Strategy

1. AST、parser、意味解析、Codegenを変更する。同じ作業単位で、代入を含むインラインsource、e2e 11件、examples 2件を`let mut`へ移行する。この時点で`cargo test`は緑になるが、snapshotの比較は手順2まで失敗する。手順1と2は同じPRに入れる。
2. snapshotを再生成する。差分が`const `の追加だけであることをスクリプトで確かめ、コミットを分けて目視レビューを軽くする（roadmap seam 4: corpusの移行は1回だけ）。
3. `README.md`のAssignment行と`docs/LANGUAGE_SPEC.md`の`let`の記述を現行仕様に更新する。
