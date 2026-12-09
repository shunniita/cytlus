# Technical Design: structured-error-reporting

## Overview

**Purpose**: 本機能は、Cyanコンパイラが報告する診断に「どこが」「なぜ」間違っているかを持たせ、
該当ソース行とキャレットを添えて提示する基盤を提供する。同時に、解釈できなかった入力が
無言で読み飛ばされて誤ったCコードが生成される経路を塞ぐ。

**Users**: Cyanを書く開発者が日常のコンパイル時に利用する。加えて、後続の意味解析フェーズが
自らの診断を載せる土台として利用する。

**Impact**: 初期実装で構造化診断、既知の字句エラー、トップレベル回復を導入したが、
実装後の敵対的検証により、未閉鎖ブロック、実入力のU+0000、非有限浮動小数、
基数リテラルの不正桁、文境界、識別子必須位置に無言成功経路が残っていることが判明した。
本設計は位置情報を持つ単一の診断型を維持しつつ、LexerとParserの成功条件を
「入力を黙って切り捨てず、構文単位を完全に閉じた場合」に強化する。正常入力の生成Cは変更しない。

### Goals

- すべての診断が、ソース上の位置（ファイル名・行・列・対象範囲）を保持する。
- 診断がメッセージ・該当ソース行・キャレットを伴って標準エラー出力に提示される。
- 構文の誤り1箇所につき診断1件に収める（トップレベル宣言単位の回復）。
- 字句として解釈できない入力を検出し、無言の誤コンパイルを発生させない。
- 診断が1件以上ある場合、Cコードを一切出力しない。

### Non-Goals

- 意味解析が検出する誤りの内容（型不一致・未定義変数など）。本機能は器のみを提供する。
- 重大度区分（`warning`）、安定エラーコード（`E0001` 形式）、診断の多言語化。
- IDE連携を目的とした機械可読形式（JSON等）での診断出力。
- タブ・全角文字・結合文字の**表示幅**のモデル化（列とキャレット幅は文字数で数える）。
- 生成されるCコードの変更。

## Boundary Commitments

### This Spec Owns

- **診断の値表現**: 位置（`Span`）とメッセージを持つ単一の診断型。この型の形を定義し安定させる。
- **位置の正本**: ソース先頭からのバイトオフセット半開区間。行番号・列番号はここから導出する。
- **診断の表示**: 診断値とソース文字列から人が読むテキストを生成する純関数。出力書式を所有する。
- **字句の妥当性判定**: 語彙外の文字、保持できない数値リテラル、不正形式の数値、閉じないブロックコメントの検出。
- **入力終端の識別**: 実入力のU+0000とLexer内部のEOF状態を区別し、前者を語彙外文字として扱う。
- **数値字面の完全性**: 非有限浮動小数、桁の無い数値、不正な基数桁を含む数値候補を黙って別値・別トークンへ変換しない。
- **構文エラーからの回復境界**: トップレベル宣言単位の同期処理と、診断の一意な保存。
- **構文単位の完全性**: ブロック終端、文境界、識別子必須位置を検証し、不完全な構文を成功扱いしない。
- **コンパイル入力の契約**: ソース名と本文の受け渡し、および診断有無によるコード生成の可否判定。

### Out of Boundary

- **何を意味的な誤りとするか**: 意味解析フェーズが所有する。本仕様は診断型を提供するのみで、
  型検査・スコープ解決・未定義参照の判定規則を一切持たない。
- **同一トップレベル宣言内の2件目以降の構文エラー**: 回復はトップレベル宣言単位であり、
  宣言内の後続エラーは次回の実行で報告される（Requirement 3 の Boundary Context に準拠）。
- **表示幅の計算**: タブ展開・東アジア文字幅・結合文字の扱いは所有しない。
- **Cコード生成の内容**: `codegen.rs` は本仕様で変更しない。診断の有無による呼び出し可否のみを制御する。
- **複数ソースファイルの管理**: `import` / モジュールシステムは Phase 3 以降の別仕様が所有する。

### Allowed Dependencies

- Rust 標準ライブラリのみ。**外部クレートを追加しない**（`Cargo.toml` の依存はゼロを維持する）。
  既成の診断レンダラ（`codespan-reporting` / `ariadne` / `miette`）は steering `tech.md` の
  「依存を最小限に」に反し、要求される表示に対して過剰なため採用しない（`research.md` 参照）。
- 依存方向は次の一方向に限る。右のモジュールは左に依存してよいが、逆は禁止する。

  ```
  diagnostic → token → lexer → parser → lib → main
                         ast ↗
  ```

  - `diagnostic` はプロジェクト内の他モジュールに依存しない（最下層）。
  - `lexer` は `parser` を知らない。診断一覧を保持しない。
  - `codegen` は `diagnostic` に依存しない（本仕様の変更対象外）。

### Revalidation Triggers

- **`Span` の形の変更**（複数ソース対応で `source_id` を追加する等）→ `Token`・`Lexer`・`Parser`・
  レンダラの全利用箇所を再確認する。モジュールシステム導入時に必ず発生する。
- **診断型へのフィールド追加**（重大度・エラーコード）→ 表示書式と、それを固定している
  CLI統合テストの期待値を再確認する。
- **`compile()` のシグネチャ変更** → `main.rs` と `tests/` の全呼び出し元。
- **表示書式の変更** → 書式を固定している統合テストの期待値。書式は利用者が目にする契約とみなす。
- **依存方向の変更**（例: `lexer` が診断一覧を持つ設計への回帰）→ `Lexer::clone()` を使う
  先読み経路（`is_struct_literal_start`）での診断の重複・欠落を再検証する。
- **EOF表現または文字走査方式の変更** → 実入力U+0000、空入力、コメント終端、EOF Spanを再検証する。
- **数値字句規則の変更** → 基数ごとの不正桁、サフィックス、浮動小数の有限性、最大字面の消費を再検証する。

## Architecture

### Existing Architecture Analysis

- **維持する構造**: `main → lib → {lexer, parser, codegen}` の一方向依存。
  ユニットテストは各モジュール内 `#[cfg(test)]`、統合テストは `tests/*.rs` から `cyan::` を叩く配置。
- **維持する契約**: 成功時はCコードを標準出力、失敗時は診断を標準エラー出力・終了コード非0。
  E2Eランナー `tests/e2e/run_e2e.ps1` がこの契約に依存している。
- **解消する技術的負債**:
  - `Token.line` / `Token.column` の逐次記帳。**読み出し箇所は実測ゼロ**であり、`Span` に置換して記帳ごと削除する。
  - パース関数の戻り値型が `Result<_, String>`（4関数）と `Option<_>`（12関数）に分裂し、
    診断の記録責任が呼び出し側と発生側に分かれている。これが無言failure 13箇所の構造的原因。
  - `main.rs` の空入力早期 return（診断なし・C出力なし・終了コード0）。Requirement 5.4 と食い違うため削除する。
  - LexerのEOF番兵と実入力U+0000が同じ `char` 値であり、入力途中のNUL以降を無言で捨てる。
  - ParserがEOFをブロックの正常終端として扱い、文境界と識別子必須位置を検証しないため、
    不完全な構文を別のASTへ再解釈して成功する。
- **回避する制約**: `parser.rs` の `is_struct_literal_start()` が先読みのため `Lexer` を `clone()` する。
  Lexer に可変の診断一覧を持たせると、この経路で診断が失われるか重複する。
  → Lexer は不正入力を**値**として返す設計にし、原理的に回避する。

### Architecture Pattern & Boundary Map

```mermaid
graph TB
    subgraph Detection
        Lexer[lexer: token generator]
        Parser[parser: syntax and recovery]
    end
    subgraph Value
        Diagnostic[diagnostic: Span and Diagnostic]
    end
    subgraph Presentation
        Renderer[diagnostic: render function]
        CLI[main: stderr and exit code]
    end
    Pipeline[lib: compile pipeline]
    Codegen[codegen: unchanged]

    Lexer -->|Invalid token as value| Parser
    Parser -->|generates| Diagnostic
    Lexer -->|carries Span| Diagnostic
    Parser -->|sorted diagnostics| Pipeline
    Pipeline -->|no diagnostics| Codegen
    Pipeline -->|diagnostics| CLI
    CLI --> Renderer
    Renderer --> Diagnostic
```

**Architecture Integration**:

- **Selected pattern**: 検出（Lexer/Parser）・値（Diagnostic）・表示（Renderer/CLI）の3層分離。
  表示を純関数としてライブラリ側に置くことで、プロセス起動を伴わない単体検証が可能になる。
- **Domain boundaries**: 「何が誤りか」は検出層、「誤りをどう持つか」は値層、
  「どう見せるか」は表示層が単独で所有する。同一の関心を2層が共有しない。
- **診断の2チャネル**（重要）: 診断の生成元は2つあり、**カテゴリで排他**とする。
  - **字句チャネル**: `Parser::next_token` が、Lexerから読み取ったトークンが `Invalid` である場合に
    その場で1件記録する。トークン1個につき厳密に1回。
  - **構文チャネル**: パース関数が診断を `Err` で返し、`parse_program` の宣言ループが
    宣言1件につき1回だけ保存してから同期する。中間関数は `?` で伝播するのみで保存しない。
  - 両チャネルは同一の `Vec<Diagnostic>` に追記するが、記録する誤りの種類が重ならないため
    二重記録が起きない。「push しつつ同じ誤りを `Err` でも返す」実装は禁止する。
  - **排他を型で保証する**: 構文チャネルの失敗値は `Diagnostic` ではなく
    「未記録の診断を伴う中断」と「字句チャネルが既に記録済みの中断」の2状態を持つ。
    `Invalid` トークンは字句チャネルが必ず記録するため、そこに起因する構文的な中断は
    後者として返し、同じ位置に診断を重ねない。これが無いと `@` 1文字で
    「unknown character」と「expected an expression」の2件が出てしまう。
- **Existing patterns preserved**: 一方向依存、CLI入出力契約、テスト配置。
- **完全消費の不変条件**: `compile()` が `Ok` を返すのは、LexerがEOF状態まで入力を走査し、
  Parserが各構文単位を正しい終端まで消費した場合に限る。強制前進は成功ASTの生成に使わない。
- **Steering compliance**: 「依存を最小限に」（外部クレート追加なし）、
  「エラーメッセージは分かりやすく」（該当行とキャレット）、「明示的 > 暗黙的」（無言failureの排除）。

### Technology Stack

| Layer | Choice / Version | Role in Feature | Notes |
|-------|------------------|-----------------|-------|
| CLI | Rust 標準ライブラリ (edition 2024) | 診断の標準エラー出力への提示、終了コード決定 | `std::process::exit` のみ使用 |
| Library | Rust 標準ライブラリのみ | 診断値・位置算出・表示生成 | **新規外部依存なし**。`Cargo.toml` の依存はゼロを維持 |
| Test | cargo test + `CARGO_BIN_EXE_cyanc` | ライブラリ単体検証とCLI契約検証 | プロセス起動によるstdout/stderr/終了コード検証 |
| Test | PowerShell 7 (既存ランナー) | 生成Cの不変性確認 (snapshot 18件) | 本仕様では生成Cを変えないため全件不変が期待値 |

## File Structure Plan

### Directory Structure

```
src/
├── diagnostic.rs   # NEW: Span, Diagnostic, render(). 他モジュールに依存しない最下層
├── token.rs        # MOD: Token が Span を保持。LexErrorKind と TokenType::Invalid を追加
├── lexer.rs        # MOD: バイトオフセット追跡。不正入力を Invalid トークンとして値で返す
├── parser.rs       # MOD: PResult 統一、診断2チャネル、synchronize()
├── lib.rs          # MOD: CompileInput、診断のソート、パイプライン制御
├── main.rs         # MOD: 診断のレンダリングと終了コード。空入力の特例を削除
├── ast.rs          # 変更なし
└── codegen.rs      # 変更なし

tests/
├── diagnostics.rs  # NEW: 診断内容・位置・表示書式のライブラリ単体検証
├── cli.rs          # NEW: CLI契約 (stdout/stderr/終了コード) の検証
└── compile.rs      # MOD: 新シグネチャへの追随
```

### Modified Files

- `src/token.rs` — `Token.line` / `Token.column` を `span: Span` に置換。
  `TokenType::Illegal` を `TokenType::Invalid(LexErrorKind)` に置換。`LexErrorKind` とそのメッセージ対応を追加。
- `src/lexer.rs` — 行・列の逐次記帳を削除し、バイトオフセット追跡に置換。
  語彙外文字、保持不能な数値、不正形式の数値、閉じないコメントを `Invalid` として返す。
  EOFを入力位置で判定し、実入力U+0000を通常の不正文字として走査する。
- `src/parser.rs` — `errors: Vec<String>` を `diagnostics: Vec<Diagnostic>` に置換。
  全パース関数を `PResult<T>` に統一。同期点を保持する `synchronize()`、ブロック終端・文境界・
  識別子必須位置の検証、`next_token` の字句チャネルを追加。
  テストヘルパ `check_parser_errors` を新型に追随。
- `src/lib.rs` — `CompileInput` と `CompileFailure` を導入。診断集合を入力のソース名へ束縛し、
  返却直前に `span.start` で安定ソートする。
- `src/main.rs` — ソース名を `CompileInput` に渡し、失敗結果が保持する同じ名前で診断を `render()` して標準エラー出力へ。
  空入力の早期 return を削除（Requirement 5.4）。
- `tests/compile.rs` — `CompileInput` / `CompileFailure` 契約と、成功時の完全消費を検証する。
- `tests/diagnostics.rs` — 位置・件数・順序に加え、敵対的入力が必ず診断になることを検証する。
- `tests/cli.rs` — 敵対的入力でstdout空・stderr診断・非0終了を検証する。

## System Flows

### 診断の生成から提示まで

```mermaid
sequenceDiagram
    participant CLI as main
    participant Pipe as lib compile
    participant P as Parser
    participant L as Lexer
    participant R as render

    CLI->>Pipe: CompileInput with source_name and source
    Pipe->>P: parse_program
    loop per token read
        P->>L: next_token
        L-->>P: Token with Span
        alt token is Invalid
            P->>P: record lexical diagnostic once
        end
    end
    loop per top level declaration
        P->>P: parse declaration
        alt declaration failed
            P->>P: store returned diagnostic once
            P->>P: synchronize to next fn or struct
        end
    end
    P-->>Pipe: Program and diagnostics
    alt diagnostics is empty
        Pipe->>Pipe: generate C code
        Pipe-->>CLI: Ok with C code
        CLI->>CLI: print to stdout and exit 0
    else diagnostics present
        Pipe->>Pipe: stable sort by span start
        Pipe-->>CLI: Err with source name and diagnostics
        loop per diagnostic
            CLI->>R: render with source and source_name
            R-->>CLI: rendered text
            CLI->>CLI: write to stderr
        end
        CLI->>CLI: exit non zero
    end
```

**Key decisions**:

- **並べ替えの必要性**: パーサは1トークン先読みするため、字句チャネルの診断が
  構文チャネルより先に記録され得る。記録順は出現順を保証しないため、
  返却直前の安定ソートで Requirement 2.5 を満たす。同位置の診断は検出順を保つ。
- **ゲートの位置**: コード生成の抑止判定は `lib.rs` の1箇所に集約する。
  `main.rs` は判定せず、`Ok` / `Err` に従うだけとする。

### 字句エラーの検出タイミング

```mermaid
stateDiagram-v2
    [*] --> Scanning
    Scanning --> Scanning: valid token
    Scanning --> UnknownChar: character outside Cyan vocabulary
    Scanning --> OutOfRange: numeric literal cannot be held
    Scanning --> Malformed: numeric spelling is invalid
    Scanning --> Unterminated: EOF inside block comment
    UnknownChar --> Scanning: emit Invalid token and continue
    OutOfRange --> Scanning: emit Invalid token and continue
    Malformed --> Scanning: emit Invalid token and continue
    Unterminated --> Eof: emit Invalid token then Eof
```

**Key decisions**:

- 字句エラーは、物理的なEOFまで走査可能な場合は**解析を止めない**。`Invalid` トークンを返して走査を続けるため、
  1回の実行で複数の字句エラーを報告できる（Requirement 4.2）。
- 閉じないブロックコメントの `Span` はコメント**開始位置**を指す（Requirement 4.5）。
  終端はEOFだが、開発者が直すべき位置は開始位置であるため。
- 実入力U+0000はEOFではなく `UnknownCharacter` であり、その次の文字から走査を継続する。
- 数値は有効部分だけで切らず、数値に連続する数字・識別子文字を含む候補字面全体を検証する。
  浮動小数は変換成功後も有限値であることを要求する。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|-------------|---------|------------|------------|-------|
| 1.1 | 行・列・長さを含めて報告 | Span, Token, render | `Span{start,end}`, `render()` | 診断の生成から提示まで |
| 1.2 | 位置はトークン開始位置 | Lexer, Token | `Token.span` | 字句エラーの検出タイミング |
| 1.3 | 行・列は1始まり | render | `render()` | — |
| 1.4 | ファイル名を含める | CompileInput, render | `CompileInput.source_name` | 診断の生成から提示まで |
| 2.1 | メッセージ＋該当行＋キャレット | render | `render()` 出力書式 | 診断の生成から提示まで |
| 2.2 | 2文字以上は範囲ぶんキャレット | render, Span | `Span::len()` | — |
| 2.3 | 標準エラー出力へ | CLI | — | 診断の生成から提示まで |
| 2.4 | メッセージは英語 | Diagnostic, LexErrorKind | `LexErrorKind::message()` | — |
| 2.5 | ソース出現順で表示 | compile | 安定ソート | 診断の生成から提示まで |
| 3.1 | 単一構文エラーで診断1件 | Parser | 構文チャネル + `synchronize()` | 診断の生成から提示まで |
| 3.2 | 後続宣言の解析を継続 | Parser | 同期点を保持する `synchronize()` | 診断の生成から提示まで |
| 3.3 | 独立した複数エラーを各々報告 | Parser | `parse_program` 宣言ループ | 診断の生成から提示まで |
| 3.4 | 前進不能でも有限完了・同一位置の診断を繰り返さない | Parser | トークン位置 + `tokens_read` 前進判定 | — |
| 4.1 | 語彙外の文字を報告 | Lexer, LexErrorKind | U+0000を含む `Invalid(UnknownCharacter)` | 字句エラーの検出タイミング |
| 4.2 | 複数の不正文字を各々報告 | Lexer, Parser | 字句チャネル | 字句エラーの検出タイミング |
| 4.3 | 保持できない数値リテラルを報告 | Lexer, LexErrorKind | `Invalid(NumericLiteralOutOfRange)` | 字句エラーの検出タイミング |
| 4.4 | 数値を黙って置換しない | Lexer | 最大字面検証、非有限値拒否 | 字句エラーの検出タイミング |
| 4.5 | 閉じないブロックコメントを報告 | Lexer, LexErrorKind | `Invalid(UnterminatedBlockComment)` | 字句エラーの検出タイミング |
| 5.1 | 診断ありならC出力なし | compile | `Result` の `Err` 分岐 | 診断の生成から提示まで |
| 5.2 | 診断ありなら非0終了 | CLI | — | 診断の生成から提示まで |
| 5.3 | 診断なしならC出力＋0終了 | compile, CLI | `Result` の `Ok` 分岐 | 診断の生成から提示まで |
| 5.4 | 宣言0個なら型定義のみ出力＋0終了 | CLI, compile | 空入力特例の削除 | 診断の生成から提示まで |
| 6.1 | 式位置の解釈不能トークンを報告 | Parser | `parse_prefix` の `PResult` 化 | 診断の生成から提示まで |
| 6.2 | 診断0件なら入力全体を反映 | Lexer, Parser, compile | 完全走査・構文終端契約 | 診断の生成から提示まで |
| 6.3 | 解釈できなければ必ず1件以上報告 | Lexer, Parser | 両チャネル + 構文完全性検査 | 診断の生成から提示まで |

## Components and Interfaces

| Component | Layer | Intent | Req Coverage | Key Dependencies (P0/P1) | Contracts |
|-----------|-------|--------|--------------|--------------------------|-----------|
| `Span` | diagnostic | ソース上の範囲をバイトオフセット半開区間で表す | 1.1, 1.2, 2.2 | なし | Service |
| `Diagnostic` | diagnostic | メッセージと位置を持つ診断値 | 1.1, 2.4 | Span (P0) | Service |
| `render` | diagnostic | 診断とソースから提示テキストを生成する純関数 | 1.1, 1.3, 1.4, 2.1, 2.2 | Span (P0) | Service |
| `LexErrorKind` | token | 字句エラーの種別と英語メッセージ | 2.4, 4.1, 4.3, 4.5 | なし | Service |
| `Token` | token | 種別・字面・位置を持つトークン | 1.1, 1.2 | Span (P0) | State |
| `Lexer` | lexer | トークン生成器。不正入力を値として返す | 1.2, 4.1–4.5 | Token (P0) | Service |
| `Parser` | parser | 構文解析、回復、診断の保存 | 3.1–3.4, 4.2, 6.1–6.3 | Lexer (P0), Diagnostic (P0) | Service, State |
| `compile` | lib | パイプライン制御、診断の整列、生成の可否判定 | 2.5, 5.1, 5.3, 5.4, 6.2 | Parser (P0), CodeGenerator (P0) | Service |
| CLI | main | 診断の提示と終了コード決定 | 1.4, 2.3, 5.2, 5.4 | compile (P0), render (P0) | Service |

### diagnostic 層

#### Span

| Field | Detail |
|-------|--------|
| Intent | ソース上の範囲をバイトオフセットの半開区間で表す |
| Requirements | 1.1, 1.2, 2.2 |

**Responsibilities & Constraints**
- 位置の**正本**はソース先頭からのバイトオフセット。行・列は保持せず、表示時に導出する。
- 半開区間 `[start, end)`。`start == end` は空範囲を表す。
- ソース名を持たない（複数ソース対応は Out of Boundary）。

**Dependencies**
- なし（最下層）

**Contracts**: Service [x]

##### Service Interface
```rust
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self;
    pub fn len(&self) -> usize;
    pub fn is_empty(&self) -> bool;
}
```
- Preconditions: `start <= end`。両者はソース文字列の文字境界を指すバイトオフセットであること。
- Postconditions: `len()` は `end - start` を返す。
- Invariants: `Span` はソース文字列と独立に存在してよいが、
  `render()` に渡す際は同一ソースに対する `Span` でなければならない。

**Implementation Notes**
- Integration: `Token` が保持し、`Diagnostic` が保持する。
- Validation: 文字境界の妥当性は Lexer が生成時に保証する（トークン境界は常に文字境界）。
- Risks: 複数ソース対応時に `source_id` の追加が必要（Revalidation Trigger に記載）。

#### Diagnostic

| Field | Detail |
|-------|--------|
| Intent | メッセージと位置を持つ、コンパイルエラー1件の値表現 |
| Requirements | 1.1, 2.4 |

**Responsibilities & Constraints**
- 重大度・エラーコードを**持たない**（要件で Out of scope）。すべて error 相当として扱う。
- メッセージは英語の1行とする。改行を含めない。
- 字句由来・構文由来を型で区別しない。区別はメッセージ文面にのみ現れる（Generalization の結果）。

**Dependencies**
- Outbound: `Span` — 位置の保持 (P0)

**Contracts**: Service [x]

##### Service Interface
```rust
pub struct Diagnostic {
    pub message: String,
    pub span: Span,
}

impl Diagnostic {
    pub fn new(message: impl Into<String>, span: Span) -> Self;
}
```
- Preconditions: `message` は空でないこと。
- Postconditions: 生成後にフィールドは変更されない（値として扱う）。

**Implementation Notes**
- Integration: `Parser` が生成し、`Vec<Diagnostic>` として `compile()` が返す。
- Risks: フィールド追加は表示書式の契約に波及する（Revalidation Trigger に記載）。

#### render

| Field | Detail |
|-------|--------|
| Intent | 診断とソースから、人が読む提示テキストを生成する |
| Requirements | 1.1, 1.3, 1.4, 2.1, 2.2 |

**Responsibilities & Constraints**
- **純関数**。入出力以外の副作用を持たない。標準エラー出力への書き込みは行わない（CLIの責務）。
- 行番号・列番号をここで導出する。列番号とキャレット幅は**文字数**で数える（1始まり）。
- 表示幅（タブ展開・東アジア文字幅・結合文字）はモデル化しない。

**Dependencies**
- Outbound: `Span` — 範囲の参照 (P0)

**Contracts**: Service [x]

##### Service Interface
```rust
pub fn render(diagnostic: &Diagnostic, source: &str, source_name: &str) -> String;
```

出力書式を次に固定する。`w` は行番号の十進表記の桁数（`line.to_string().len()`）とする。
各行の構成を桁単位で厳密に定める。

| 行 | 構成 |
|---|---|
| 1 | `error: ` + `message` |
| 2 | 空白 `w` 個 + `--> ` + `source_name` + `:` + `line` + `:` + `column` |
| 3 | 空白 `w+1` 個 + `\|` |
| 4 | `line` + ` \| ` + 該当行のテキスト |
| 5 | 空白 `w+1` 個 + `\| ` + 空白 `column-1` 個 + `^` を `caret_width` 個 |

`line = 3`（したがって `w = 1`）、`column = 15`、`caret_width = 1` の場合の出力例:

```
error: unknown character `@`
 --> examples/hello.cyan:3:15
  |
3 |     let x = 5 @ 3;
  |               ^
```

- Preconditions: `diagnostic.span` は `source` に対する有効なバイトオフセットであること。
- Postconditions: 戻り値は末尾改行を含まない。呼び出し側が行区切りを付ける。
- Invariants:
  - `line` は `span.start` より前に現れる `\n` の個数 + 1。
  - `column` は該当行の先頭から `span.start` までの**文字数** + 1。
  - `caret_width` は `span` の文字数。ただし該当行の末尾を超える場合は行末までに切り詰め、
    最小値を 1 とする（空範囲・EOF位置でもキャレットを1つ出す）。
  - `span.start == source.len()`（EOF）の場合、`line` は最終行、`column` は最終行の文字数 + 1。

**Implementation Notes**
- Integration: CLI が診断ごとに呼び出し、結果を標準エラー出力へ書く。
- Validation: 書式は利用者が目にする契約であるため、`tests/diagnostics.rs` で文字列として固定する。
- Risks: 複数行にまたがる `Span` は先頭行のみ表示する。現行の全受入基準は単一トークン範囲で満たされる。

### token 層

#### LexErrorKind

| Field | Detail |
|-------|--------|
| Intent | 字句エラーの種別を表し、対応する英語メッセージを提供する |
| Requirements | 2.4, 4.1, 4.3, 4.5 |

**Responsibilities & Constraints**
- 種別は次の4つに限る。増える場合は要件または既存要件の境界解釈の再承認を伴う。
- メッセージ文面を所有する。`Parser` はメッセージを組み立てない。
- `UnknownCharacter`のメッセージでは制御文字をエスケープして可視化する。
  U+0000を生のNULとして診断文字列へ埋め込まない。

**Dependencies**
- なし

**Contracts**: Service [x]

##### Service Interface
```rust
pub enum LexErrorKind {
    UnknownCharacter(char),
    NumericLiteralOutOfRange,
    MalformedNumericLiteral,
    UnterminatedBlockComment,
}

impl LexErrorKind {
    pub fn message(&self) -> String;
}
```

`MalformedNumericLiteral` は桁を持たないリテラル（`0x`）、不正な基数桁（`0b102`）、
浮動小数として解釈できないリテラル（`1.0e`）を受け持つ。
`NumericLiteralOutOfRange` は整数の範囲外と、`f64` 変換結果が非有限になる浮動小数を受け持つ。
いずれもRequirement 4.3–4.4の「保持できない値を診断し、別値へ黙って置換しない」の具体化である。
- Postconditions: `message()` は英語の1行を返す。

#### Token

| Field | Detail |
|-------|--------|
| Intent | 種別・字面・ソース上の位置を持つトークン |
| Requirements | 1.1, 1.2 |

**Responsibilities & Constraints**
- `line` / `column` を**持たない**。位置は `span` のみが正本。
- `TokenType::Illegal` を廃止し、`TokenType::Invalid(LexErrorKind)` に置換する。

**Dependencies**
- Outbound: `Span` — 位置の保持 (P0)

**Contracts**: State [x]

##### State Management
- State model: `Token { token_type: TokenType, literal: String, span: Span }`
- Persistence & consistency: `span` はトークンの字面が占めるバイト範囲と一致する。
  `literal` と `span` の整合は Lexer が生成時に保証する。
- Concurrency strategy: 該当なし（単一スレッド）。

### lexer 層

#### Lexer

| Field | Detail |
|-------|--------|
| Intent | ソースをトークン列に変換し、不正入力を値として返す |
| Requirements | 1.2, 4.1, 4.2, 4.3, 4.4, 4.5 |

**Responsibilities & Constraints**
- **診断一覧を保持しない**。`clone()` される先読み経路で診断が失われる／重複するのを避けるため。
- 各トークンにバイトオフセット範囲の `Span` を付与する。
- 不正入力に対し `Invalid` トークンを返して**走査を継続する**（Requirement 4.2）。
- 数値リテラルが保持できない場合、`Int` / `Float` トークンを**生成しない**（Requirement 4.4）。
- 数値候補は有効な接頭部分だけをトークン化しない。連続する不正桁またはサフィックス候補を含む
  最大字面を検証し、不正なら字面全体を1つの `Invalid` とする。
- 浮動小数は構文解析の成功だけでなく `is_finite()` を満たすことを要求する。
- EOFは `ch == '\0'` だけで判定せず、入力位置に基づく明示状態で判定する。
  実入力U+0000は `Invalid(UnknownCharacter('\0'))` を返し、次の文字へ進む。
- 閉じないブロックコメントでは、コメント開始位置を `Span` とする `Invalid` を返し、続いて `Eof` を返す。

**Dependencies**
- Inbound: `Parser` — トークンの取得 (P0)
- Outbound: `Token`, `Span`, `LexErrorKind` — トークンの構築 (P0)

**Contracts**: Service [x]

##### Service Interface
```rust
impl Lexer {
    pub fn new(input: String) -> Self;
    pub fn next_token(&mut self) -> Token;
}
```
- Preconditions: なし。
- Postconditions: 返す `Token` の `span` はソース内の有効な文字境界を指す。
  入力終端に達した後は常に `Eof` を返す。
- Invariants:
  - `Clone` を導出し続ける（先読みのため）。クローン間で共有される可変状態を持たない。
  - トークン列の `span.start` は単調非減少である。
  - 実入力の各文字は、トークンの字面またはコメント・空白としての明示的な読み飛ばしに属する。
    実入力U+0000を含め、EOF番兵との衝突で残りの入力を捨てない。

**Implementation Notes**
- Integration: 行・列の逐次記帳（`line += 1`、`column = 0` リセット）を削除し、
  バイトオフセットの追跡に置き換える。`is_letter()` が非ASCII識別子を許すため、
  オフセットの加算はUTF-8のバイト長に基づく。
- Validation: `Span` の妥当性はユニットテストで、マルチバイト文字を含む入力に対して検証する。
- Risks: 既存の `line` / `column` 記帳を削除するため、`token.rs` の
  ドキュメントコメント「列番号（0始まり）」の誤記も同時に解消される。

### parser 層

#### Parser

| Field | Detail |
|-------|--------|
| Intent | 構文解析、トップレベル宣言単位の回復、診断の一意な保存 |
| Requirements | 3.1, 3.2, 3.3, 3.4, 4.2, 6.1, 6.2, 6.3 |

**Responsibilities & Constraints**
- **診断の保存責任を単独で持つ**。上位（`lib.rs`）は保存せず、整列と受け渡しのみを行う。
- 保存規則を2チャネルに分け、カテゴリで排他とする。
  - **字句チャネル**: `next_token` がLexerから読んだトークンが `Invalid` のとき、
    その場で1件保存する。トークン1個につき厳密に1回。
  - **構文チャネル**: パース関数は診断を `Err` で返す。保存は `parse_program` の
    宣言ループのみが行い、宣言1件につき1回。中間関数は `?` で伝播するだけで保存しない。
- 「保存しつつ同じ誤りを `Err` でも返す」実装を禁止する。
- 回復粒度はトップレベル宣言単位（`fn` / `struct` / `Eof` まで読み飛ばす）。
- 同期開始時に現在トークンが `fn` / `struct` なら、その同期点を消費しない。
  無限ループ防止の前進は「同じ宣言開始位置を再試行したか」で判定し、同期点の無条件破棄で代用しない。
- ブロックは `RBrace` でのみ正常終了する。`Eof` または次のトップレベル宣言開始に達した場合、
  未閉鎖ブロックの診断を返し、その宣言開始トークンを回復処理へ引き渡す。
- 関数名、パラメータ名、構造体名、フィールド名などの識別子必須位置では`Ident`を要求する。
- 引数型、戻り値型、フィールド型、明示変数型では、プリミティブ型キーワードまたは`Ident`を要求する。
  配列型は既存の`[type; size]`構文を完全に閉じる。未知の型名かどうかは意味解析の責務である。
- `let`、`return`、通常の式文は`;`を必須終端とする。`if` / `while`のブロック文は`}`で終端する。
  隣接する式や文開始トークンを、セミコロン省略として自動分割しない。

**Dependencies**
- Inbound: `compile` — プログラムと診断の取得 (P0)
- Outbound: `Lexer` — トークン取得 (P0), `Diagnostic` / `Span` — 診断生成 (P0), `ast` — AST構築 (P0)

**Contracts**: Service [x], State [x]

##### Service Interface
```rust
/// パースを中断した理由。診断が未記録か既記録かを型で区別する。
pub enum ParseAbort {
    /// この中断に対応する診断をまだ記録していない
    Unreported(Diagnostic),
    /// 字句チャネルが既に記録済みのトークンに起因する中断
    Reported,
}

pub type PResult<T> = Result<T, ParseAbort>;

pub struct Parser {
    pub diagnostics: Vec<Diagnostic>,
    // 非公開: lexer, cur_token, peek_token, tokens_read
}

impl Parser {
    pub fn new(l: Lexer) -> Self;
    pub fn parse_program(&mut self) -> Program;
}
```

内部の全パース関数は `PResult<T>` を返す。現行の `Result<_, String>`（4関数）と
`Option<_>`（12関数）の分裂を解消する。

失敗値を素の `Diagnostic` にせず `ParseAbort` にするのは、2チャネルの排他を
型で強制するためである。`expect_peek` と `parse_prefix` は、対象トークンが
`Invalid` の場合に `Reported` を返す。

- Preconditions: `parse_program` は1インスタンスにつき1回のみ呼ぶ。
- Postconditions:
  - 入力の一部を解釈できなかった場合、`diagnostics` は1件以上を含む（Requirement 6.3）。
  - `diagnostics` が空の場合、返す `Program` は入力の全宣言を含む（Requirement 6.2）。
  - 単一の構文エラーに対し `diagnostics` はちょうど1件を含む（Requirement 3.1）。
  - すべてのブロック、文、識別子・型必須位置が構文契約を満たした場合に限り、その宣言をASTへ追加する。
- Invariants:
  - 同一の誤りが2件以上保存されない。
  - `parse_program` は有限時間で終了する。1トークンも消費できない場合は
    1トークンだけ強制前進して継続し、同一位置に対する診断を繰り返さない（Requirement 3.4）。
    解析全体を即時中止しないのは、3.2 / 3.3（後続宣言の継続解析と独立エラーの各報告）を
    優先するためである（requirements.md「前進不能時の方針」参照）。

##### State Management
- State model: `diagnostics: Vec<Diagnostic>` を追記のみで蓄積する。削除・書き換えを行わない。
- Persistence & consistency: 記録順は出現順を**保証しない**（先読みのため）。
  整列は `compile` の責務とする。
- Concurrency strategy: 該当なし（単一スレッド）。

**Implementation Notes**
- Integration: `synchronize()` を追加し、`parse_program` の `_ =>` アームの
  「トークン1個ごとに診断1件push」を置き換える。既存の `tokens_read` カウンタを
  Requirement 3.4 の前進判定に再利用する（新規機構は不要）。
- Validation: 現在カスケード20行超となる入力を、診断1件になることの回帰テストとして固定する。
- Risks: `PResult` 化だけでは、失敗を返さず不完全なASTを成功値として返す経路は塞げない。
  EOF、文終端、識別子必須位置、同期点保持をそれぞれ契約テストで固定する。

### lib 層

#### compile

| Field | Detail |
|-------|--------|
| Intent | パイプライン制御、診断の整列、コード生成の可否判定 |
| Requirements | 2.5, 5.1, 5.3, 5.4, 6.2 |

**Responsibilities & Constraints**
- 診断が1件以上ある場合、`CodeGenerator` を**呼ばない**（Requirement 5.1）。
- 返却直前に `span.start` で**安定ソート**する（Requirement 2.5）。
- ソース名は`CompileInput`で受け取り、失敗結果の`CompileFailure`へ移して診断集合と関連付ける。
  Parserへは渡さず、個々の`Span`にも複製しない。
- 宣言0個の入力を誤りとして扱わない（Requirement 5.4）。

**Dependencies**
- Inbound: CLI — コンパイル要求 (P0)
- Outbound: `Lexer` / `Parser` (P0), `CodeGenerator` (P0)

**Contracts**: Service [x]

##### Service Interface
```rust
pub struct CompileInput<'a> {
    pub source_name: &'a str,
    pub source: &'a str,
}

pub struct CompileFailure<'a> {
    pub source_name: &'a str,
    pub diagnostics: Vec<Diagnostic>,
}

pub fn compile<'a>(input: CompileInput<'a>) -> Result<String, CompileFailure<'a>>;
```
- Preconditions: なし。空の `source` も有効な入力とする。
- Postconditions:
  - `Ok(c_code)` の場合、診断は0件であり、`c_code` は入力の全宣言を反映する。
  - `Err(failure)` の場合、`failure.diagnostics` は空でなく、`span.start` の昇順に並ぶ。
    `failure.source_name` は入力の`source_name`と同一である。
  - `source` が宣言を含まない場合、`Ok` に型定義のみのCコードを返す（Requirement 5.4）。
- Invariants: `Err` を返す経路でCコードを生成しない。

**Implementation Notes**
- Integration: 互換ラッパー（旧 `compile(source: &str)`）は設けない。
  呼び出し元は `src/main.rs` と `tests/` のみで、クレートは未公開のため互換層は不要。
- Risks: `source_name` を `Parser` に渡さない設計のため、
  複数ソース対応時に `Span` へ `source_id` を追加する変更が必要（Revalidation Trigger）。

### main 層

#### CLI

| Field | Detail |
|-------|--------|
| Intent | 診断の提示と終了コードの決定 |
| Requirements | 1.4, 2.3, 5.2, 5.4 |

**Responsibilities & Constraints**
- 診断の有無を**判定しない**。`compile()` の `Ok` / `Err` に従う。
- 診断を `render()` に渡し、結果を標準エラー出力へ書く。標準出力には書かない。
- ファイルパスを `source_name` として供給し、失敗結果が返す同じ名前をrendererへ渡す（Requirement 1.4）。
- 空入力の早期 return を**削除**する（Requirement 5.4）。

**Dependencies**
- Outbound: `compile` (P0), `render` (P0)

**Contracts**: Service [x]

**Implementation Notes**
- Integration: 既存のCLI契約（成功=stdout+0、失敗=stderr+非0）を維持する。
  `tests/e2e/run_e2e.ps1` がこの契約に依存している。
- Validation: `tests/cli.rs` が `CARGO_BIN_EXE_cyanc` 経由で契約を検証する。

## Error Handling

### Error Strategy

本仕様が扱う誤りはすべてコンパイル時の**利用者入力の誤り**であり、実行時障害ではない。
したがって回復戦略は「可能な限り多くの独立した誤りを1回の実行で報告し、
誤った成果物を一切出力しない」に統一する。

### Error Categories and Responses

| カテゴリ | 検出層 | 応答 | 継続 |
|---|---|---|---|
| 字句エラー（語彙外文字・実入力NUL・保持不能/不正形式の数値・閉じないコメント） | Lexer が値で返し、Parser が保存 | 位置付き診断 | 物理EOFまで走査可能なら継続。1回の実行で複数報告 |
| 構文エラー | パース関数が `Err` で返し、`parse_program` が保存 | 位置付き診断 | 次のトップレベル宣言まで同期して継続 |
| 未閉鎖ブロック・不正な文境界・識別子位置 | Parserが構文契約として検出 | 位置付き診断 | 次のトップレベル宣言を保持して同期 |
| 前進不能 | Parser（トークン位置と`tokens_read`の前進判定） | 既存の診断のみ | 1トークン強制前進して継続。同一位置は再試行しない |
| 入出力エラー（ファイル読み込み失敗） | CLI | 診断機構を通さないメッセージ | 即時終了 |

**Process Flow Visualization**: 「診断の生成から提示まで」および
「字句エラーの検出タイミング」の図を参照。

### Monitoring

コンパイラCLIであり、実行時の可観測性基盤は持たない。
検証は決定的なテスト（診断件数・位置・書式・終了コードの厳密一致）で行う。

## Testing Strategy

**前提**: 既存 snapshot 18件は正常入力に対する生成Cの不変性のみを確認する。
本仕様は生成Cを変えないため**全件不変が期待値**だが、snapshot は診断の内容・位置・
表示・終了コード・生成抑止を保証しない。また期待ファイル欠落を SKIP として扱い失敗にしない。
したがって以下の3層を併設して初めて受入基準を覆える。

### Unit Tests（各モジュール内 `#[cfg(test)]`）

1. `render` の出力書式を文字列として固定する — 単一文字範囲・複数文字範囲・行頭・EOF位置の4形（1.1, 1.3, 2.1, 2.2）
2. `render` の列番号が多バイト文字を含む行で正しい — `let 変数 = @;` で列が文字数基準になること（1.3, 2.2）
3. `Lexer` が語彙外の文字・保持不能な整数・閉じないコメントに `Invalid` を返し、`Span` が正しい（1.2, 4.1, 4.3, 4.5）
4. `Lexer` が保持不能な整数・非有限浮動小数に `Int` / `Float` を生成せず、`0x`、`1.0e`、`0b102`を字面全体の`Invalid`として返す（4.3, 4.4）
5. 実入力U+0000を`Invalid`として返した後も、後続トークンの走査を継続する（4.1, 4.2）
6. Parserが未閉鎖ブロック、セミコロン欠落、隣接式、非識別子の名前、非型トークンを成功ASTへ変換しない（3.1, 6.1, 6.2, 6.3）
7. `Parser` が単一構文エラーで診断ちょうど1件を保存する（3.1）

### Integration Tests（`tests/diagnostics.rs`, `tests/compile.rs`）

1. 現在カスケード20行超となる入力で診断が1件のみになる — 回帰の要（3.1）
2. 互いに独立した2つの宣言に誤りがある入力で、診断が2件かつ両方が報告される（3.2, 3.3）
3. 語彙外の文字を2箇所含む入力で診断が2件（4.2）
4. 字句エラーと構文エラーが混在する入力で、診断が `span.start` 昇順に並ぶ — 先読みによる記録順の乱れを覆う（2.5）
5. `let x = 5 @ 3;` が `Err` を返し、Cコードを一切返さない — 無言の誤コンパイルの回帰（5.1, 6.1, 6.3）
6. 宣言0個の入力が `Ok` を返し、型定義のみのCコードになる（5.4, 6.2）
7. 閉じないブロックコメントを含む入力が `Err` を返す — 現在は関数本体を飲み込んで成功する（4.5, 6.3）
8. 閉じ波括弧のない宣言が`Err`となり、直後の`fn` / `struct`を捨てずに後続宣言の誤りも報告する（3.1, 3.2, 3.3, 6.3）
9. `return 1 2;`、セミコロン欠落、`fn f(1: i32)`、`fn f(x: 1)`、`struct S { 1: i32 }`が`Err`となり、Cコードを返さない（5.1, 6.1, 6.2, 6.3）
10. `CompileFailure.source_name`が入力名と一致し、呼び出し側が別名を挿入せず表示できる（1.4）

### CLI Tests（`tests/cli.rs`, `CARGO_BIN_EXE_cyanc` 経由）

1. 正常入力: 標準出力にCコード、標準エラー出力は空、終了コード0（5.3）
2. 誤りを含む入力: 標準出力が空、標準エラー出力に該当行とキャレット、終了コード非0（2.3, 5.1, 5.2）
3. 診断にファイルパスが含まれる — `--> <path>:<line>:<column>` の形（1.4）
4. 空ファイル: 標準出力に型定義のみのCコード、終了コード0（5.4）
5. 敵対的入力（未閉鎖ブロック、U+0000、非有限浮動小数、不正基数桁、隣接式、非識別子名）:
   標準出力が空、位置付き診断、終了コード非0（4.1, 4.3, 4.4, 5.1, 5.2, 6.3）

### Regression Suites（既存、変更なし）

1. snapshot 18件が全件不変であること — 生成Cを変えていないことの証明
2. E2E 18件 × gcc / clang が全件通過すること — CLI契約の維持
3. 診断なしで生成されたCは、既存E2E対象と敵対的数値境界ケースについてgcc/clangの構文検査を通過すること
