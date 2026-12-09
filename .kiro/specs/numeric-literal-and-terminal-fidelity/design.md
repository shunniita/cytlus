# Technical Design: numeric-literal-and-terminal-fidelity

**Status**: Revised design approved

## Overview

本機能は、Cyanを書く開発者に対し、整数リテラルの数学的な値がコンパイラ内部で失われないことと、制御文字を含む診断引用行が端末上で安全に読めることを保証する。既存のLexer、Parser、AST、Codegen、構造化診断を拡張し、基数分類、無損失な整数値、限定的な型文脈解決、端末表示投影をそれぞれ単一の責務へ分離する。

設計はユーザーが選択したO2を採る。一般的な意味解析は導入せず、`i64` を超える値について、明示的な `u64` 型注釈を持つ直接初期値だけを許可する暫定validatorを置く。診断側は公開 `Span` と5行レイアウトを維持し、元ソース座標と可視化後の表示座標をprivateな投影値で分離する。

### Goals

- 基数プレフィックスを数値分類の正本とし、`0x1e5` と `0x1E5` を整数485として受理する。
- `u64::MAX` までの正の整数値をTokenからASTまで無損失で保持する。
- 明示的な `u64` の直接初期値だけに限定した文脈検証を、将来のSemantic Analyzerへ置換可能な境界として導入する。
- C0、DEL、C1を引用行で可視化し、元位置と投影後caretの両方を正しく保つ。
- 既存の構造化診断、コード生成抑止、診断順、5行構成、正常系の数学的値を維持する。

### Non-Goals

- 型注釈のない整数型推論、`u64` 以外の代入可能性、式全体の型検査
- `u64` 戻り値、関数引数、中置式、配列要素などに対する `i64` 超リテラルの許可
- 新しい数値suffix構文、負数の値域、算術overflow、定数畳み込み
- AST全体の型表現、typed AST、HIR、一般Semantic Analyzerの導入
- タブ、全角、結合文字のterminal cell幅推定
- 診断の複数行表示、色付け、JSON形式、`Span` の形、5行レイアウトの変更

### Terminology

- **整数リテラル初期値**: Parserが構文上透明な括弧を処理した後、`Statement::Let.value` のAST rootが `Expression::IntegerLiteral` である初期値。`let x: u64 = 1;` と `let x: u64 = (1);` を含む。
- **整数式**: 中置演算、前置演算、call、indexなど、AST rootが `Expression::IntegerLiteral` ではない式。内部に整数リテラルを含んでも、一般的な期待型伝播が必要なため本specのwide `u64` 許可対象ではない。
- **wide integer**: `i64::MAX` より大きく `u64::MAX` 以下の `IntegerMagnitude`。
- **非式数値位置**: 現行Parserが整数Tokenを式ASTへ残さず直接消費する構文位置。現在は配列型のsizeだけが該当する。

## Boundary Commitments

### This Spec Owns

- 基数プレフィックスに基づく整数と10進浮動小数の分類順序
- `0..=u64::MAX` の整数magnitudeを表す内部値と、`u64::MAX` 超の字句診断
- `i64::MAX` 超の式リテラルを許可できる唯一の暫定文脈として、明示的な `let name: u64 = <direct integer literal>;` を識別すること
- 非式数値位置のwide integerを、式validatorの走査外へ漏らさずParser境界で拒否する期限付きguard
- 検証済みのwide `u64` リテラルをportableなC99/C11整数定数へ変換する契約
- 診断引用行に対するC0、DEL、C1の表示投影とcaret mapping
- この変更に必要な数値、診断、CLI、snapshot、gcc/clang E2Eの検証契約

### Out of Boundary

- 一般型適合、型推論、式の期待型伝播は `type-system-and-semantic-analysis` が所有する。
- 診断値、`Span`、回復、順序、stderr、非0終了、コード生成抑止は `structured-error-reporting` の既存契約を再定義しない。
- `i64::MAX` 超の値は、上記「整数リテラル初期値」に該当する明示的な `u64` 初期値以外では従来どおり範囲外診断とする。配列sizeなど式ASTへ残らない位置もこの拒否対象に含める。この制限をCyanの恒久的な型規則とはみなさない。
- 数値の元表記を生成Cへ保存することは保証しない。数学的な値を保存する。
- source nameや診断message一般のsanitizationは扱わない。引用するsource lineだけを対象とする。

### Allowed Dependencies

- `numeric` はRust標準libraryだけに依存し、Lexer、Token、ASTの型には依存しない。
- `token` と `ast` は `numeric` の値型を利用できる。
- `lexer` は `numeric` の整数parse結果を `TokenType` へ写像できる。
- `parser` は `numeric` の `fits_legacy_signed_range` だけを非式数値位置の期限付きguardとして利用できる。`parser` は `numeric_context` に依存しない。
- `numeric_context` は `ast`、`numeric`、`diagnostic` に依存し、ParserやCodegenへ依存しない。
- `codegen` は検証済みprogram viewとASTに依存し、LexerやParserへ依存しない。
- `diagnostic` の表示投影は同module内のprivate componentとし、Token、Parser、CLIへescape責務を漏らさない。
- 新しい外部crateは追加しない。生成Cは既に出力している `<stdint.h>` の `UINT64_C` を利用する。

依存方向は次を守る。

```text
numeric / diagnostic
→ token / ast
→ lexer / parser
→ numeric_context
→ codegen
→ lib compile orchestration
→ main CLI
```

### Revalidation Triggers

- `TokenType::Int` または `Expression::IntegerLiteral` のpayload変更
- 型注釈が文字列から型IDへ変わる、またはSemantic Analyzerが導入される変更
- direct initializer以外へ `i64::MAX` 超の整数を許可する言語仕様変更
- Cの整数定数表現、target C version、`<stdint.h>` 利用方針の変更
- `Span` の単位、行列の定義、複数行Span、診断5行構成の変更
- control escape表記またはterminal cell幅modelの変更
- snapshot/E2E runnerがcase discovery、missing expected、compiler flagsを変更する場合

## Architecture

### Existing Architecture Analysis

- `Lexer::read_number` は基数別に候補字面を収集できるが、後段が字面中の `e` / `E` を優先してFloatへ分類する。
- 整数はLexerで `i64` に変換され、`TokenType::Int(i64)` とASTの `value: i64` を経てCodegenで10進文字列になる。
- Parserは `let` の型注釈を初期式より先に読むが、期待型を式解析へ渡さない。
- compile経路にSemantic Analyzerはなく、Parser診断が空なら直接Codegenへ進む。
- `diagnostic::render` はpure functionだが、`Location` が元columnと生 `line_text` を返し、同じcolumnをcaret padに使う。

### Architecture Pattern & Boundary Map

選択するpatternは、無損失なsource representationと限定的なcontext resolutionを分離する段階移行である。数値と診断は別componentだが、どちらも「ソースの意味または位置を出力まで変質させない」という同一feature contractと、単一compiler binaryのvalidation gateを共有するため、同じspec内のparallel-safe vertical sliceとする。

```mermaid
graph LR
    Source[Source text] --> Lexer
    Lexer --> NumericParser[Numeric parser]
    NumericParser --> Tokens[Token stream]
    Tokens --> Parser
    Parser --> Program[Program AST]
    Program --> ContextValidator[Numeric context validator]
    ContextValidator --> ValidatedProgram[Validated program]
    ValidatedProgram --> CodeGenerator
    CodeGenerator --> CSource[C source]
    Program --> Diagnostics
    Diagnostics --> LocationResolver[Location resolver]
    LocationResolver --> DisplayProjection[Display projection]
    DisplayProjection --> Renderer
    Renderer --> Stderr
```

**Architecture Integration**

- **Selected pattern**: O2 incremental。値のsyntax authority、context authority、C表現、terminal presentationを分離する。
- **Boundary rationale**: Lexerは期待型を知らず、Codegenは値域を判断しない。暫定validatorだけが今回許可する文脈を知る。
- **Existing patterns preserved**: byte-offset `Span`、Tokenの元字面、Parserによる字句診断の1回記録、compileの診断gate、pure renderer。
- **New components**: `numeric` は共有値型、`numeric_context` は式リテラルの期限付きcontext resolution、`ParserWideIntegerGuard` は非式数値位置の期限付き拒否、`DisplayProjection` はprivateな表示座標を所有する。
- **Steering compliance**: 追加依存なし、C99/C11の `<stdint.h>`、明示的な失敗、可読な生成Cを維持する。

### Technology Stack

| Layer | Choice / Version | Role in Feature | Notes |
|---|---|---|---|
| Compiler implementation | Rust edition 2024 | 無損失整数型、validator、renderer | 外部crate追加なし |
| Generated target | Standard C99/C11 | `u64` 定数と既存C出力 | `<stdint.h>` と `UINT64_C` を使用 |
| CLI | 既存 `cyanc` | stdout、stderr、終了code契約 | I/O boundaryは変更しない |
| Verification | Cargo test、PowerShell runners、gcc、clang | unit、integration、snapshot、E2E | 実装後にfresh実行する |

## File Structure Plan

### Directory Structure

```text
src/
├── numeric.rs                 # 基数とu64までの整数magnitudeの値契約
├── numeric_context.rs         # 暫定的なwide integer文脈検証と検証済みprogram view
├── token.rs                   # ParsedIntegerLiteralを運ぶTokenType
├── lexer.rs                   # 最大候補字面の収集と基数優先分類
├── ast.rs                     # 無損失整数magnitudeを持つ式
├── parser.rs                  # 式整数をASTへ転送し、非式数値位置のwide値を期限付きguardで拒否
├── diagnostic.rs              # 元位置解決とprivateなterminal表示投影
├── codegen.rs                 # 検証済みcontextに基づくC整数表現
├── lib.rs                     # Parser後validatorを含むcompile pipeline
└── main.rs                    # 既存CLI出力契約を維持
tests/
├── compile.rs                 # 正常な生成Cとportable u64表現
├── diagnostics.rs             # 数値failureの件数、Span、順序、抑止
├── cli.rs                     # stderr raw bytesとprocess contract
├── e2e/cases/19_numeric_fidelity.cyan
├── e2e/run_e2e.ps1           # SKIPを成功にしないrunner gate
├── snapshot/expected/19_numeric_fidelity.c
└── snapshot/run_snapshot.ps1 # missing expectedを成功にしないrunner gate
```

### New Files

- `src/numeric.rs` — `IntegerRadix`、`IntegerMagnitude`、`ParsedIntegerLiteral`、整数字面parse errorを所有する。
- `src/numeric_context.rs` — direct `u64` initializerだけを解決し、検証済みprogram viewまたは診断を返す暫定boundary。
- `tests/e2e/cases/19_numeric_fidelity.cyan` — 16進 `e/E` と `u64::MAX` を含むC compile path。
- `tests/snapshot/expected/19_numeric_fidelity.c` — 485と `UINT64_C` の生成C baseline。

### Modified Files

- `src/token.rs` — `TokenType::Int` のpayloadを無損失整数値へ変更し、既存LexErrorKindとの写像を維持する。
- `src/lexer.rs` — 基数プレフィックスをFloat判定より優先し、整数parseを `numeric` へ委譲する。
- `src/ast.rs` — integer expressionの `i64` payloadを `IntegerMagnitude` へ置換する。
- `src/parser.rs` — 式の新payloadをASTへ転送し、test helperを新型へ追従させる。配列sizeのようにAST式へ残らないwide整数だけは、一般型適合ではなく走査漏れ防止の期限付きguardとして拒否する。
- `src/lib.rs` — Parser成功後に `numeric_context` を実行し、失敗時はCodegenを呼ばない。
- `src/codegen.rs` — 検証済みprogram viewを入力とし、wide `u64` contextだけ `UINT64_C` を生成する。
- `src/diagnostic.rs` — source locationとdisplay projectionを分離し、control-safe lineとcaretを生成する。
- `tests/compile.rs` — `0x1e5` と `u64::MAX` の生成結果を検証する。
- `tests/diagnostics.rs` — 不正基数桁、`u64::MAX+1`、非許可wide contextの診断contractを検証する。
- `tests/cli.rs` — controlを含むstderrのraw byte検査を追加する。
- `tests/e2e/run_e2e.ps1`、`tests/snapshot/run_snapshot.ps1` — fixture metadataまたはexpected不足によるSKIPを非0終了にし、未検証caseを成功へ数えない。

`src/main.rs` は責務と動作を変えない。必要な変更が生じた場合はrenderer contractの漏出として設計を再確認する。

## System Flows

### Numeric literal flow

```mermaid
sequenceDiagram
    participant L as Lexer
    participant N as NumericParser
    participant P as Parser
    participant V as ContextValidator
    participant C as CodeGenerator

    L->>N: Complete numeric lexeme
    N-->>L: Integer value or parse error
    L->>P: Token with magnitude and span
    P->>V: Program AST
    alt Explicit u64 direct initializer
        V-->>C: Validated program with Uint64 context
        C-->>C: Emit UINT64 C constant
    else Legacy compatible magnitude
        V-->>C: Validated program with Legacy context
        C-->>C: Emit decimal value
    else Wide value in unsupported context
        V-->>P: Positioned diagnostic
    end
```

### Diagnostic display flow

```mermaid
sequenceDiagram
    participant R as Renderer
    participant L as LocationResolver
    participant D as DisplayProjection
    participant M as MainCLI

    R->>L: Source and byte span
    L-->>R: Original line column and line range
    R->>D: Line text and relative span
    D-->>R: Safe text caret offset caret width
    R-->>M: Existing five line diagnostic
    M-->>M: Write stderr
```

元line/columnはheaderだけのauthorityであり、caret padには使用しない。display projectionはterminal cell幅ではなく、可視化後のUnicode scalar数を用いる。

Parserが式ASTへ残さず直接消費する配列sizeは、`i64::MAX` 超なら全字面Spanの範囲外診断にする。これにより、式validatorが走査できないwide integerもCodegenへ漏れない。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|---|---|---|---|---|
| 1.1 | 有効な基数付き整数を値として保持 | NumericParser、Lexer、IntegerMagnitude | `parse_integer_literal` | Numeric literal flow |
| 1.2 | 16進のe/Eを整数桁として扱う | Lexer、IntegerRadix | 基数優先分類contract | Numeric literal flow |
| 1.3 | `0x1e5` と `0x1E5` を485として生成 | NumericParser、CodeGenerator | `ParsedIntegerLiteral`、validated generation | Numeric literal flow |
| 1.4 | 不正基数桁を全字面の診断1件にする | Lexer、既存Parser diagnostic channel | `NumericLiteralParseError` → `LexErrorKind` | Numeric literal flow |
| 1.5 | 有効値を別値へ置換しない | IntegerMagnitude、ValidatedNumericProgram | checked construction invariant | Numeric literal flow |
| 2.1 | 明示的u64初期値でu64全域を許可 | NumericContextValidator | `validate_numeric_contexts` | Numeric literal flow |
| 2.2 | u64最大値を同値のCへ変換 | NumericContextValidator、CodeGenerator | `IntegerEmission::Uint64Constant` | Numeric literal flow |
| 2.3 | u64最大値超を診断 | NumericParser、Lexer | checked `u64` parse | Numeric literal flow |
| 2.4 | 桁落ち、符号反転、wrapを禁止 | IntegerMagnitude、NumericContextValidator、ParserWideIntegerGuard | private field、checked constructor、non-expression guard | Numeric literal flow |
| 2.5 | i64最大値以下の値を維持 | IntegerMagnitude、CodeGenerator | `IntegerEmission::LegacyDecimal` | Numeric literal flow |
| 3.1 | C0、DEL、C1を可視化 | DisplayProjection | `project_source_line` | Diagnostic display flow |
| 3.2 | 生controlをstderrへ流さない | DisplayProjection、Renderer、CLI test | terminal-safe text invariant | Diagnostic display flow |
| 3.3 | controlを含む対象へcaretを合わせる | DisplayProjection | projected range contract | Diagnostic display flow |
| 3.4 | 対象前escape分だけcaretを移動 | DisplayProjection | `caret_offset` | Diagnostic display flow |
| 3.5 | headerは元line/columnを維持 | LocationResolver、Renderer | source coordinate contract | Diagnostic display flow |
| 3.6 | 通常Unicodeと既存caretを維持 | DisplayProjection | selective escape contract | Diagnostic display flow |
| 4.1 | 既存の正常数値の数学的値を維持 | NumericParser、CodeGenerator、regression suite | Legacy emission contract | Numeric literal flow |
| 4.2 | 既存の数値failure contractを維持 | Lexer、Parser diagnostic channel、compile gate | existing `LexErrorKind` mapping | Numeric literal flow |
| 4.3 | 診断時stdout空、stderr、非0 | compile gate、MainCLI | existing `Result` and process contract | Both flows |
| 4.4 | 診断順と5行構成を維持 | compile sort、Renderer | existing render template | Diagnostic display flow |

Coverageは20/20 acceptance criteriaをdesign component、contract、flow、planned verificationへ接続する。実装とverificationは未実行であり、design coverageをruntime successとは扱わない。

## Components and Interfaces

| Component | Domain / Layer | Intent | Requirements | Dependencies | Contracts |
|---|---|---|---|---|---|
| NumericLiteralModel | Foundation | 基数とu64までのmagnitudeを無損失で表す | 1.1–1.5, 2.3–2.5, 4.1–4.2 | Rust std P0 | State、Service |
| LexerIntegration | Lexical analysis | 基数優先分類と既存診断channelへの写像 | 1.1–1.4, 2.3, 4.1–4.2 | NumericLiteralModel P0、Token P0 | Service |
| ParserWideIntegerGuard | Parsing boundary | 式ASTへ残らないwide integerの走査漏れを防ぐ | 2.3–2.4, 4.2–4.3 | NumericLiteralModel P0、Parser P0 | Service |
| NumericContextValidator | Validation | 式中のwide integerを限定文脈だけで許可する | 2.1–2.5, 4.2–4.3 | AST P0、Diagnostic P0 | Service、State |
| NumericCodegen | C generation | 解決済みcontextをC整数表記へ変換する | 1.3, 2.2, 2.4–2.5, 4.1 | ValidatedNumericProgram P0 | Service |
| SourceLocationResolver | Diagnostic | 元ソースのline、column、line範囲を解決する | 3.3–3.6, 4.4 | Span P0 | Service、State |
| DisplayProjection | Diagnostic | 引用行をsafe textと表示caretへ投影する | 3.1–3.4, 3.6, 4.4 | SourceLocationResolver P0 | Service、State |
| CompileOrchestrator | Application | parser、validator、codegenのgate順を固定する | 1.4, 2.3, 4.2–4.4 | Parser P0、Validator P0、Codegen P0 | Service |

### Foundation

#### NumericLiteralModel

| Field | Detail |
|---|---|
| Intent | 整数字面の基数と数学的magnitudeを、期待型と独立に表す |
| Requirements | 1.1, 1.2, 1.5, 2.3, 2.4, 2.5, 4.1, 4.2 |

**Responsibilities & Constraints**

- `IntegerMagnitude` の内部値は `u64` とし、checked parse以外から不正値を作らない。
- `IntegerRadix` はBinary、Octal、Decimal、Hexadecimalだけを表す。
- 基数prefixを除くdigits、underscore、既存suffixを検証し、完全な候補字面を消費する。
- 浮動小数の有限性判定は既存Lexer pathに残し、整数modelへ取り込まない。

**Dependencies**

- External: Rust標準libraryの整数parse — magnitude検証（P0）
- Inbound: LexerIntegration — 完全な数値候補字面（P0）
- Outbound: Token、AST、NumericContextValidator — 値型（P0）

**Contracts**: Service [x] / State [x]

##### Service Interface

```rust
pub enum IntegerRadix {
    Binary,
    Octal,
    Decimal,
    Hexadecimal,
}

pub struct IntegerMagnitude(u64);

impl IntegerMagnitude {
    pub const fn value(self) -> u64;
    pub const fn fits_legacy_signed_range(self) -> bool;
}

pub struct ParsedIntegerLiteral {
    pub radix: IntegerRadix,
    pub magnitude: IntegerMagnitude,
}

pub enum IntegerLiteralParseError {
    Malformed,
    OutOfRange,
}

pub fn parse_integer_literal(
    literal: &str,
    radix: IntegerRadix,
) -> Result<ParsedIntegerLiteral, IntegerLiteralParseError>;
```

- Preconditions: `literal` はLexerが収集した1つの完全な数値候補字面である。
- Postconditions: 成功時のmagnitudeは字面の数学的値と等しく、`u64::MAX` 以下である。
- Invariants: overflow、invalid digit、digit欠落を0や別値へ置換しない。
- `value()` はchecked construction済みの数学的値だけを返し、Codegenはcastや再parseなしで10進化できる。
- `fits_legacy_signed_range()` は非式数値位置の期限付きguardとvalidatorが同じ境界値を共有するための唯一の判定とする。

**Implementation Notes**

- Integration: Lexerがprefixからradixを決めて呼び出す。
- Validation: 各radixの境界、underscore、suffix、不正tail、`u64::MAX+1` をtable testにする。
- Risks: suffixの切り分けで16進digit `e/f` をsuffixやFloatと認識しない。

### Lexical and Context Validation

#### LexerIntegration

| Field | Detail |
|---|---|
| Intent | 基数prefixをFloat markerより先に評価し、整数parse errorを既存診断へ写像する |
| Requirements | 1.1, 1.2, 1.3, 1.4, 2.3, 4.1, 4.2 |

**Contracts**: Service [x]

- Prefix `0x`、`0b`、`0o` がある候補は、字面中の `e/E` や `f` に関係なく整数pathへ送る。
- prefixのない候補だけが既存の`.`、`e/E`によるFloat判定を使う。
- `Malformed` は `LexErrorKind::MalformedNumericLiteral`、`OutOfRange` は `NumericLiteralOutOfRange` へ写像する。
- Tokenの`literal`と`span`は完全な候補字面を保持する。

**Implementation Notes**

- Integration: ParserのInvalid記録channelと1診断contractを変更しない。
- Validation: `0x1e5`、`0x1E5`、`1e5`、`1.0e5`、`0b102`、`0x`を対照表で検証する。
- Risks: classification順変更が有限Floatやsuffixの既存受理を変えないことを回帰testで確認する。

#### ParserWideIntegerGuard

| Field | Detail |
|---|---|
| Intent | 式ASTへ残らない数値位置がwide integer検証を迂回しないようにする |
| Requirements | 2.3, 2.4, 4.2, 4.3 |

**Contracts**: Service [x]

- 現行構文で対象となる位置は、`let` の配列型注釈に含まれるsizeだけである。
- 配列size tokenのmagnitudeが `fits_legacy_signed_range()` を満たす場合は、既存どおり元字面を型表現へ渡す。
- wide integerの場合はtokenの全Spanへ既存の範囲外診断を1件出し、部分的な型文字列やProgramを成功扱いしない。
- このguardは配列sizeの型適合やtarget依存の最大配列長を決めない。非式位置が式validatorの走査外になる穴だけを塞ぐ。
- 新しい非式数値位置が文法へ追加された場合は、この一覧と走査責務を再検証する。

**Implementation Notes**

- Integration: Parserは`numeric_context`へ依存せず、共有値型のlegacy境界predicateだけを使う。
- Validation: `i64::MAX`とその直上を配列sizeに置き、前者の既存構文保持と後者の1診断・C抑止を確認する。
- Risks: Semantic Analyzer導入後も残ると二重規則になるため、Temporary Path契約に従って削除する。

#### NumericContextValidator

| Field | Detail |
|---|---|
| Intent | 一般意味解析を導入せず、wide integerの一時的な許可文脈を一箇所に限定する |
| Requirements | 2.1, 2.2, 2.4, 2.5, 4.2, 4.3 |

**Responsibilities & Constraints**

- Parser診断が0件のProgramだけを受け取る。
- すべてのinteger expressionを走査する。
- `magnitude <= i64::MAX` はlegacy contextとして許可する。
- `magnitude > i64::MAX` は、式が `value_type == Some("u64")` のLet文の直接initializerである場合だけ `Uint64Constant` として解決する。
- それ以外のwide integerは元token spanの範囲外診断にする。これは恒久型規則ではなく、既存拒否を守る暫定policyである。
- 診断が1件でもあれば検証済みprogram viewを返さない。

**Dependencies**

- Inbound: Program AST — 未検証の整数式（P0）
- Outbound: CodeGenerator — 検証済みprogram viewと整数emission context（P0）
- Outbound: CompileOrchestrator — 位置付きdiagnostics（P0）

**Contracts**: Service [x] / State [x]

##### Service Interface

```rust
pub enum IntegerEmission {
    LegacyDecimal,
    Uint64Constant,
}

pub struct ResolvedIntegerLiteral {
    pub span: Span,
    pub emission: IntegerEmission,
}

pub struct ValidatedNumericProgram<'a> {
    program: &'a Program,
    resolved_literals: Vec<ResolvedIntegerLiteral>,
}

pub fn validate_numeric_contexts(
    program: &Program,
) -> Result<ValidatedNumericProgram<'_>, Vec<Diagnostic>>;

impl<'a> ValidatedNumericProgram<'a> {
    pub fn program(&self) -> &'a Program;
    pub fn emission_for(&self, span: Span) -> IntegerEmission;
}
```

- Preconditions: Programの構文・字句診断は0件である。
- Postconditions: Codegenが参照する全integer literalにemission contextが一意に決まり、`emission_for` はそのSpanに対応する値を返す。
- Invariants: wide integerは`Uint64Constant`または1件の診断のどちらかになり、暗黙のlegacy emissionへ落ちない。
- Invariants: private fieldとvalidator経由のconstructorにより、Program中のinteger Spanに未解決entryや重複entryを持つ `ValidatedNumericProgram` は生成できない。

**Implementation Notes**

- Integration: `compile()` はParser gateの後、Codegenの前にこのvalidatorを1回だけ呼ぶ。
- Validation: direct `u64`、無注釈、`i64`注釈、return、infix、array、struct field、call argumentを分類testにする。
- Risks: 一般Semantic Analyzerと責務が重なるため、後述のTemporary Path契約を必須とする。

### C Generation

#### NumericCodegen

| Field | Detail |
|---|---|
| Intent | 検証済みのinteger emission contextを、値域判断なしでC表記へ変換する |
| Requirements | 1.3, 2.2, 2.4, 2.5, 4.1 |

**Contracts**: Service [x]

```rust
impl CodeGenerator {
    pub fn generate(&mut self, program: &ValidatedNumericProgram<'_>) -> String;
}
```

- `LegacyDecimal` はmagnitudeの10進表記を出す。
- `Uint64Constant` は `UINT64_C(<decimal magnitude>)` を出す。
- `UINT64_C` の引数にsuffixを付けず、macroがtarget実装に適した定数型を与える。
- Codegenは型適合や値域を再判定せず、未検証Programを受け取らない。

**Implementation Notes**

- Integration: 既存の `<stdint.h>` includeと `typedef uint64_t u64` を維持する。
- Validation: snapshotで表記、gcc/clang C11 compileでportableな受理を確認する。
- Risks: `CodeGenerator::generate` のRust APIは内部利用者に破壊的となる。canonical public pathは `cyan::compile` とし、repository内call siteを全更新する。

### Diagnostic Presentation

#### SourceLocationResolver

| Field | Detail |
|---|---|
| Intent | byte Spanから元ソースの位置と単一行内rangeを導出する |
| Requirements | 3.3, 3.4, 3.5, 3.6, 4.4 |

**Contracts**: Service [x] / State [x]

- headerのline/columnは従来どおり元ソースのUnicode scalar数で1始まりとする。
- LFをline delimiterとし、直前のCRがCRLF pairを作る場合だけdelimiterとしてline textから除外する。
- EOF直前またはline中のCRはsource contentとして残し、DisplayProjectionが `\\r` へ可視化する。
- spanが行末を越える場合は現在と同様に当該行末へclipする。

#### DisplayProjection

| Field | Detail |
|---|---|
| Intent | 元line textとrelative Spanを、安全な表示textとcaret座標へ一度に投影する |
| Requirements | 3.1, 3.2, 3.3, 3.4, 3.6, 4.4 |

**Dependencies**

- Inbound: SourceLocationResolver — line textとrelative byte range（P0）
- Outbound: `render()` — safe text、caret offset、caret width（P0）
- External: Rust `char::escape_default` — 可視escape表記（P1）

**Contracts**: Service [x] / State [x]

```rust
struct DisplayProjection {
    text: String,
    caret_offset: usize,
    caret_width: usize,
}

fn project_source_line(
    line_text: &str,
    relative_span_bytes: Range<usize>,
) -> DisplayProjection;
```

- `relative_span_bytes` はline text先頭を0とするUTF-8 byte offsetの半開区間であり、元の`Span`からSourceLocationResolverが導出する。
- `relative_span_bytes.start` と `end` はchar boundaryへ安全にclip済みで、line textの範囲内にある。
- C0 `U+0000..=U+001F` とDEL/C1 `U+007F..=U+009F` だけを `escape_default()` 相当で展開する。
- その他のUnicode scalarは元の文字をそのまま1つ追加する。
- `caret_offset` は対象前prefixの投影後scalar数、`caret_width` は対象rangeの投影後scalar数とする。
- 空SpanとEOF位置のcaret幅は1を維持する。
- `text` 自身は改行を含まず、rendererだけが既存4個のline separatorで5行を構成する。

**Implementation Notes**

- Integration: `Location` の元columnをcaret padに使わず、projectionのoffsetを使う。
- Validation: controlが対象前・対象内・対象後にあるcase、通常Unicode、CRLF、EOF CR、空Spanをunit testにする。
- Risks: tabもC0なので `\\t` へ可視化される。terminal cell幅の推定ではなく明示escapeとして扱う。

### Application Orchestration

#### CompileOrchestrator

| Field | Detail |
|---|---|
| Intent | 構文成功、数値文脈成功、Codegenの順序と失敗時抑止を固定する |
| Requirements | 1.4, 2.3, 4.2, 4.3, 4.4 |

**Contracts**: Service [x]

```text
Lexer and Parser
→ if diagnostics then stable sort and CompileFailure
→ NumericContextValidator
→ if diagnostics then stable sort and CompileFailure
→ CodeGenerator with ValidatedNumericProgram
→ C source
```

- Parser failure時はcontext validatorを実行せず、partial AST由来の二次診断を作らない。
- validator failure時はCodegenを実行しない。
- 診断は既存と同じ `span.start` のstable sortを通る。
- CLIのstdout、stderr、exit code contractは変更しない。

## Data Models

### Domain Model

```mermaid
classDiagram
    class IntegerRadix
    class IntegerMagnitude
    class ParsedIntegerLiteral
    class ResolvedIntegerLiteral
    class ValidatedNumericProgram
    class SourceLocation
    class DisplayProjection

    ParsedIntegerLiteral --> IntegerRadix
    ParsedIntegerLiteral --> IntegerMagnitude
    ValidatedNumericProgram --> ResolvedIntegerLiteral
    SourceLocation --> DisplayProjection
```

### Invariants

- `IntegerMagnitude` は `u64::MAX` を超えない。
- TokenとASTのinteger valueは同一magnitudeを保持する。
- Program AST内の1つのinteger expression Spanは1つのemission contextだけを持つ。非式数値位置はParserWideIntegerGuardがCodegen前に確定する。
- `ValidatedNumericProgram` が存在する場合、未診断のunsupported wide integerは存在しない。
- source lineの元columnとdisplay caret offsetは異なる座標系として混用しない。
- `DisplayProjection.text` に対象controlおよびline separatorを含めない。

永続storage、schema migration、network data contractは存在しない。

## Error Handling

### Error Strategy

| Failure | Detection owner | Diagnostic / response | Recovery |
|---|---|---|---|
| 基数桁欠落・不正桁・不正suffix tail | NumericLiteralModel / Lexer | `malformed numeric literal`、全字面Span | Invalid tokenとして既存Parser recoveryへ渡す |
| 正の整数がu64最大値超 | NumericLiteralModel / Lexer | `numeric literal is out of range for its type` | Codegen抑止 |
| i64最大値超が配列sizeなど非式数値位置 | ParserWideIntegerGuard | 同じ範囲外message、integer token Span | Program成功を抑止 |
| i64最大値超が非許可文脈 | NumericContextValidator | 同じ範囲外message、integer token Span | Codegen抑止 |
| controlを含む引用行 | DisplayProjection | escape済み引用行と対応caret | 表示継続。診断自体は失わない |
| spanがsource外・文字境界外 | SourceLocationResolver | 既存どおり安全な境界へclip | panicせず最小caretを表示 |

context validatorはParser診断がない場合だけ動くため、同一のlexical invalid tokenへ二次診断を重ねない。

### Monitoring

常駐serviceやruntime monitoringはない。実装時の観測はテスト失敗、CLI process output、snapshot差分、gcc/clang compile resultを正本とする。

## Testing Strategy

### Unit Tests

- `numeric.rs`: 各radix、`0x1e5` / `0x1E5`、underscore、既存suffix、digit欠落、不正tail、`i64::MAX`、`u64::MAX`、`u64::MAX+1`。
- `lexer.rs`: radix prefixが `e/E` より優先され、10進指数表記はFloatのままであること。Invalid tokenが全字面Spanを持つこと。
- `parser.rs`: 配列sizeの`i64::MAX`は既存構文を保ち、その直上のwide値は全字面Spanの診断1件となること。
- `numeric_context.rs`: direct `u64` initializerだけwide integerを解決し、無注釈、他型、return、infix、call、array literal、struct fieldでは診断すること。
- `diagnostic.rs`: C0、DEL、C1を対象前・対象内・対象後へ置き、safe text、caret offset、caret widthを直接比較すること。
- `diagnostic.rs`: 通常Unicode、LF、CRLF、line中CR、EOF直前CR、空Span、source末尾clipの既存契約。

### Integration Tests

- `tests/compile.rs`: `0x1e5` / `0x1E5` が診断なしで485を生成する。
- `tests/compile.rs`: 明示的 `u64::MAX` が `UINT64_C(18446744073709551615)` を生成する。
- `tests/diagnostics.rs`: `u64::MAX+1` とunsupported wide contextが診断1件、全字面Span、C生成なしとなる。
- `tests/diagnostics.rs`: 既存の不正基数、非有限Float、`i64::MAX` 以下の正常値が回帰しない。
- `tests/cli.rs`: stdout空、stderr非空、非0終了、元path/line/column、診断順を維持する。

### Raw Terminal Output Tests

- `tests/cli.rs` では `String::from_utf8_lossy` だけで表示結果を確認せず、stderrがvalid UTF-8であることを確認してからUnicode scalarとして検査する。
- C0とDELはraw byteでも検査し、C1はUTF-8 continuation byteを誤検出しないようdecode後のscalarで検査する。
- rendererまたはCLIが構造として生成したLFを除き、引用source由来のC0、DEL、C1が残らないことを確認する。
- NUL、BEL、TAB、ESC、DEL、U+0085を最低代表caseとし、それぞれの可視escapeとcaret対応も確認する。

### Snapshot and E2E Tests

- `19_numeric_fidelity.cyan` は `0x1e5`、`0x1E5`、括弧付きと括弧なしの`u64::MAX`整数リテラル初期値を含み、transpileとC compileが成功することを確認する。
- 対応expected fileを必ず追加し、snapshot runnerのmissing expectedによるSKIPを成功証拠にしない。
- snapshot/E2E runnerはSKIPを件数化して非0終了にし、fixture metadataまたはexpected不足をfull verificationの失敗にする。
- `pwsh tests/snapshot/run_snapshot.ps1` で全expected差分なしを確認する。
- gccとclangの両方でC11 compileと実行を行う。runtime exit codeだけではu64値全体を観測できないため、値のoracleはRust integration testの生成文字列とsnapshotを併用する。

### Full Verification Commands

```powershell
cargo test
pwsh tests/snapshot/run_snapshot.ps1
pwsh tests/e2e/run_e2e.ps1 -Compiler gcc
pwsh tests/e2e/run_e2e.ps1 -Compiler clang
```

これらはplanned validationであり、設計生成時点の成功証拠ではない。

### Runtime Prerequisite Gate

- `cargo`、`pwsh`、`gcc`、`clang` をfull validation開始前にcommandとして解決する。
- 2026-08-17 JSTの現環境確認では`cargo`、`pwsh`、`gcc`は解決できたが、`clang`はPATH上にない。Clang E2Eが実行可能になるまでengineering completionを主張しない。
- Clangの導入またはPATH設定はrepositoryの実装変更と分離し、必要になった時点で環境変更の承認を得る。

## Security Considerations

- terminal control injectionを出力integrity riskとして扱い、引用行のC0/DEL/C1を必ず可視化する。
- 通常Unicodeを一律escapeしない。安全対象を明示範囲に限定し、診断可読性を維持する。
- source nameとmessage一般のsanitizationは本spec外であり、将来そこへcontrolを許す入力経路が追加された場合はrevalidationする。

## Performance & Scalability

- 数値parseは候補字面長に対して線形、display projectionは引用する1行のscalar数に対して線形とする。
- context validatorはProgram ASTを1回走査する。型意味解析が導入されるまでの暫定passであり、cacheやparallelizationは追加しない。
- 未計測のlatency目標は設定しない。既存test suiteで明らかな退行がある場合だけprofileする。

## Transition and Removal Plan

### Transition Phases

| Phase | Change | Preconditions | Exit criteria | Abort conditions | Recovery |
|---|---|---|---|---|---|
| TP1 | R1–R4のRED characterization tests | requirementsとdesign承認 | failureが既知症状に一致 | 既存contractと異なるfailure | test期待値を見直し、実装へ進まない |
| TP2 | Numeric model、Lexer分類、AST payload、非式数値guard | TP1完了 | `0x1e5`、u64境界、配列size guard、既存数値unit成功 | 値置換、走査漏れ、複数診断、既存Float回帰 | TP2差分をrevert |
| TP3 | NumericContextValidatorとCodegen context | TP2完了 | direct u64だけ許可、portable C snapshot成功 | 他文脈のwide値が無診断で通る | TP3差分をrevertしTP2の無損失表現まで戻す |
| TP4 | DisplayProjection | 診断RED tests完了 | raw controlなし、元位置、caret、5行維持 | 通常UnicodeまたはCRLF回帰 | TP4差分をrevert |
| TP5 | full Cargo、snapshot、gcc/clang validation | TP2–TP4完了 | 全必須command成功、SKIPなし | failureまたは未実行platformを成功扱い | failing sliceへ戻して修正 |

各phaseは同一binaryのsource変更で、persistent data migration、dual write、deploy orderはない。irreversible pointは存在せず、Git差分単位でrollbackできる。

### Temporary Path Contract

| Artifact | Owner | Introduced at | Purpose | Observation | Removal condition | Removal phase |
|---|---|---|---|---|---|---|
| `src/numeric_context.rs` | numeric literal fidelity spec | TP3 implementation commit | 一般意味解析前にdirect u64 initializerだけを安全に許可 | context unit tests、R2 integration tests | Semantic Analyzerが各integer literalへ解決済み型を付与し、R2 testsを同じoracleで通す | `type-system-and-semantic-analysis` integration |
| ParserWideIntegerGuard | numeric literal fidelity spec | TP2 implementation commit | 式ASTへ残らない配列sizeのwide値が検証を迂回するのを防ぐ | parser境界test、unsupported-context integration tests | Type ASTまたはSemantic Analyzerが配列sizeを含む全整数出現を解決し、同じ拒否oracleを通す | `type-system-and-semantic-analysis` integration |
| Legacy rejection for unsupported wide contexts | NumericContextValidator | TP3 implementation commit | 未承認の型意味を追加せず旧拒否を保つ | unsupported-context characterization tests | 対応文脈の型規則が承認されSemantic Analyzerで実装される | same as above |

削除時は先にSemantic Analyzer側で式と非式数値位置を含む同じR2 contract testsを通し、次にCodegen入力を解決済み型へ切り替え、最後にtemporary module、Parser guard、tests中の「暫定」期待だけを削除する。旧pathを先に削除しない。

## Architecture Decision and Validation Status

- **Selected option**: O2。ユーザーの「んじゃO2で」によりSG1はsatisfied。
- **R2 scope resolution**: 「初期値として整数リテラル」は、透明な括弧を除いたAST rootが整数リテラルであるcaseとする。算術式は含めない。
- **Target decision maturity**: approved。task reviewで見つかった実装抜けを修正し、2026-08-17 JSTに改訂designが再承認された。
- **Subject verdict**: coherent for design review。責務、temporary path、recovery、validation oracleが一意に定義されている。
- **Engineering status**: planned。実装および新規validationは未実行。
- **Next gate**: tasks生成・承認。その後にRED testsから実装する。

### ADR Summary

| Field | Decision |
|---|---|
| Title | 無損失整数magnitudeと表示投影を分離し、限定validatorで段階移行する |
| Lifecycle | approved baseline |
| Maturity | approved。O2、利用者向け挙動、走査漏れ防止、検証前提を確認済み |
| Owner / Approver | `shunniita` |
| Selected approach | O2 incremental |
| Alternatives | O0現状維持、O1局所特例、O3一般Semantic Analyzer先行 |
| Main trade-off | 一般型解析を先取りしない代わりに、期限付き `numeric_context` を導入する |
| Reevaluate when | Semantic Analyzer導入、typed AST導入、direct initializer外のwide integer要件追加 |

### Architecture Trace

| Trace | Product value / quality | Current finding | Target decision | Transition | Planned validation | Status |
|---|---|---|---|---|---|---|
| AT1 | 書いた基数値を変質させない / functional correctness | F1 基数authority喪失 | T1 NumericLiteralModelを値のsource of truthにする | TP1–TP2 | V1、V2、V8 | covered in design |
| AT2 | Cyanのu64範囲を内部都合で失わない / correctness、portability、modifiability | F2 i64への早期狭窄 | T2 限定validator、T3検証済みcontextだけを読むCodegen | TP1–TP3、将来のtemporary path removal | V3、V4、V8 | covered in design |
| AT3 | 原因位置を端末上で安全に読む / usability、terminal safety | F3 元座標と表示座標の混同 | T4 DisplayProjectionを表示座標の単一ownerにする | TP1、TP4 | V5、V6、V7 | covered in design |

`covered in design` はcomponent、contract、transition、oracleが定義済みという意味であり、V1–V8の実行成功を意味しない。

### Platform Validation Boundary

- LF、CRLF、line中CR、EOF直前CRはOSに依存しないstring fixtureとして必須testにする。
- WindowsではCLI processのstderr raw outputを実行する。Linux/macOSをrelease対象として主張する場合は、同じCLI testを各native runnerで実行するまでplatform parityをverifiedとしない。
- gcc/clangの両方で生成Cを検証するが、compiler2種の成功をOS3種の成功へ読み替えない。

### Rejection Criteria

- LexerまたはCodegenが対象型の一般的な適合性を判断する設計へ広がる。
- `IntegerMagnitude` がsilent fallback、wrap、符号castを許す。
- direct u64以外のwide integerを無診断で受理する。
- Codegenが未検証Programを受け取れる。
- 引用行escapeとcaret mappingが別ownerまたは別走査規則を持つ。
- 20件のacceptance criteriaのいずれかに実装test oracleがない。
- snapshot expectedの欠落、gcc/clang未実行、raw byte未検査を成功と扱う。
- temporary validatorのowner、観測、削除条件、削除phaseがtasksから消える。
