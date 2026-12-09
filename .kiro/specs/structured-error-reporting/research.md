# Research & Design Decisions: structured-error-reporting

## Summary

- **Feature**: `structured-error-reporting`
- **Discovery Scope**: Extension（既存コンパイラへの統合。外部依存の追加なし）
- **改訂**: 2026-08-13。`research-review.md` のレビュー指摘を反映し、事実誤認・過大表現・既決事項を修正。

### Key Findings

1. **位置情報の生成基盤は既にある**。`Token` は `line` / `column` を保持し、値も正しく1始まりで入っている。
   さらに **`Token.line` / `Token.column` を読み出すコードは1箇所も存在しない**（実測）。
   したがって Token の位置表現は、既存利用者を壊さずに差し替えられる。
2. **無言の誤コンパイルが3種類実在する**（いずれも診断ゼロ・終了コード0）。
   - 語彙外の文字: `let x = 5 @ 3;` → `i32 x = 5; 5; 3;`
   - 範囲外の整数リテラル: `let big = 99999999999999999999;` → `i32 big = 0;`
   - 閉じないブロックコメント: `/* ...` 以降のファイル全体を飲み込み、`-> i32` の関数が
     return を持たない `i32 main(void) { }` になる（Cでは未定義動作）
3. **構造的原因は診断の記録責任の不統一**。明示的な失敗 return は18箇所あり、
   そのうち少なくとも13箇所は当該地点で診断を生成していない。

---

## Research Log

### 現行実装の構造

- **Context**: 診断機構をどの層に置くかを決めるため、依存方向と既存の責務分担を確認した。
- **Findings**:
  - 依存方向は `main.rs → lib.rs → {lexer, parser, codegen}`、`parser → {lexer, token, ast}`。
  - 診断型は `parser`（生成）と `main`（表示）の両方から参照されるため、
    `token.rs` と同じ最下層に置くのが依存方向に沿う。
  - 規模は `parser.rs` が約1,200行で最大。他は数百行台（行数は設計根拠ではないため概数で記録）。
- **Implications**: 新規モジュールを最下層に置き、上位が一方向に依存する形が既存構造と整合する。

### 失敗経路の監査

- **Context**: Requirement 6（無言読み飛ばしの禁止）の作業量を見積もるため。
- **Findings**:
  - 明示的な失敗 return は **18箇所**（`return None` 17 + `return vec![]` 1）。
  - うち当該地点で診断を生成しているのは **5箇所のみ**（`parser.rs` 行 357, 382, 392, 449, 456）。
  - 残り **13箇所は無言**。特に `parser.rs:673` は
    `return vec![]; // Error handling skipped for brevity` で、
    閉じ括弧不整合時に引数リストを空にして解析を続行する。
  - **この18件は明示的 return のみの数であり、`?` による暗黙の失敗伝播は含まない。**
    `?` の伝播経路は実装時に別途監査が必要。
- **Implications**: 戻り値型を統一し「生成」と「保存」を分離しないと押し忘れが再発する。

### 既存テスト資産の到達範囲

- **Context**: 本仕様の回帰網として何が使えるかを確認するため。
- **Findings**:
  - snapshot 18件は **正常入力に対する生成Cの不変性**を確認する。本仕様は生成Cを変えないため有用。
  - ただし snapshot は次を保証しない: 診断の内容・位置・キャレット表示 / 不正入力を成功扱いしないこと /
    stderr と終了コード / エラー後のコード生成抑止。
  - さらに snapshot runner は期待ファイルが無いケースを **SKIP** として扱い、失敗にしない（実測）。
  - **結論: snapshot 不変は必要な回帰確認の一部だが、完全な安全網ではない。**
- **Implications**: ライブラリ単体テスト・CLI統合テストを併設して初めて本仕様の受入基準を覆える。

### Rust/Cargo の検証手段

- **Context**: 診断表示をどこに置くと自動検証できるかを判断するため。
- **Sources Consulted**: [Cargo Book: cargo test](https://doc.rust-lang.org/cargo/commands/cargo-test.html)
- **Findings**: Cargo は統合テストに `CARGO_BIN_EXE_<name>` を提供するため、
  `tests/*.rs` からバイナリを起動して stdout / stderr / 終了コードを自動検証できる。
- **Implications**: 「表示を `main.rs` に置くと検証できない」は誤り。実際の弱点は
  責務の密結合と、検証がプロセス起動を伴う重いCLIテストに寄る点である（後述の Option A 評価に反映）。

### 位置情報の単位

- **Context**: キャレットの桁合わせと列番号の報告単位を決めるため。
- **Sources Consulted**: [Rust `str`](https://doc.rust-lang.org/std/primitive.str.html),
  [Rust `char`](https://doc.rust-lang.org/std/primitive.char.html)
- **Findings**:
  - `lexer.rs` の `is_letter()` は `char::is_alphabetic()` を使うため **非ASCII識別子が通る**
    （`let 変数 = 5;` が有効）。
  - `str::len()` はバイト数、`char` は Unicode scalar value であり表示幅とは一致しない。
    タブ・全角・結合文字ではバイト位置・文字数・表示幅の3者が食い違う。
- **Implications**: 内部の正本を1つに固定し、報告単位は表示時に導出する必要がある。

---

## Architecture Pattern Evaluation

| Option | Description | Strengths | Risks / Limitations | Notes |
|--------|-------------|-----------|---------------------|-------|
| A: 既存拡張のみ | `Token` を拡張し `Parser::errors` の型を差し替え、表示を `main.rs` に直接書く | 変更ファイルが少ない。新規依存ゼロ | CLI入出力と診断レンダリングが `main.rs` で密結合。レンダラ単体の細かなテストや将来の別フロントエンドからの再利用が困難。検証がプロセス起動を伴う重いCLIテストに寄る | 却下 |
| B: 診断モジュール新設 | `Span` / 診断型 / レンダラを新規モジュールに集約 | レンダラを純関数として単体検証できる。意味解析フェーズが同型を再利用できる。最下層に置けるため依存方向に反しない | ファイルが1つ増える。`Span` の表現設計が必要 | 採用の土台 |
| C: B を土台に段階移行 | B の新設後、パーサ移行を5段に分割 | 各段でテスト緑を保てる。最も手数の多い無言failure解消を最後に分離できる。途中で止めても壊れない | 中間状態で「一部の診断は位置が正確、一部は暫定」が生じる | **採用** |

---

## Design Decisions

### Decision: `Span` はバイトオフセットの半開区間とする

- **Context**: 非ASCII識別子が通るため、バイト位置・文字数・表示幅が食い違う（上記「位置情報の単位」）。
- **Alternatives Considered**:
  1. `start + length`（文字数） — 範囲の合成がしにくく、ソース文字列のスライスに使えない
  2. `start..end`（バイトオフセット、半開区間）
- **Selected Approach**: `Span { start: usize, end: usize }` をバイトオフセットの半開区間とする。
  長さは `end - start` で導出。行番号・列番号・キャレット幅は**表示時にソース文字列から導出**する。
- **Rationale**: 内部の正本を1つ（バイトオフセット）に固定できる。ソースのスライスに直接使える。
  空範囲を表現できる。
- **Trade-offs**: 列番号の算出に行頭からの走査が必要（診断1件あたりの処理であり無視できる）。
- **Follow-up**: 報告する列番号は**文字数**（1始まり）とし、キャレット幅も文字数とする。
  タブ・全角・結合文字の**表示幅**は本仕様ではモデル化しない（Out of Boundary に明記）。

### Decision: `Token` は独立した長さではなく `Span` を持つ

- **Context**: Requirement 1.1 が対象範囲の長さを要求する。
- **Alternatives Considered**:
  1. `Token` に `length` フィールドを追加 — `literal` / 開始位置 / 長さの整合性を常に保つ必要がある
  2. `Token` の `line` / `column` を `span: Span` に置き換える
- **Selected Approach**: 2 を採用。`Token { token_type, literal, span }` とし、`line` / `column` を削除。
- **Rationale**: 状態の重複を排除できる。**`Token.line` / `Token.column` の読み出し箇所は実測ゼロ**であり、
  削除による波及がない。`lexer.rs` の行・列の逐次記帳（改行時の `column = 0` リセット等）も不要になり、
  記帳ロジックそのものが消える。
- **Trade-offs**: `lexer.rs` にバイトオフセットの追跡を追加する必要がある。
- **Follow-up**: `token.rs:143` のドキュメントコメント「列番号（0始まり）」は誤記だったが、
  フィールド削除により問題ごと消える。

### Decision: ソース名は `Span` ではなく入力境界が持つ

- **Context**: Requirement 1.4 がファイル名を要求する。将来の `import` も考慮する必要がある。
- **Alternatives Considered**:
  1. `Span` に `source_id` を持たせ、`SourceFile { name, source }` を管理する
  2. ソース名を `CompileInput` に1つ持ち、レンダラへ渡す
- **Selected Approach**: 2 を採用。`CompileInput { source_name, source }` を導入し、`Span` は純粋なオフセットに保つ。
- **Rationale**: 現在のコンパイラは単一ファイル入力であり、`import` は Phase 3 以降。
  全 `Span` に `source_id` を持たせるのは現時点で使われない一般化になる（Simplification）。
- **Trade-offs**: 複数ソース対応時に `Span` の形を変える必要がある。
- **Follow-up**: モジュールシステム導入を Revalidation Trigger として design.md に明記する。

### Decision: 診断は検出地点で生成し、回復境界で1回だけ保存する

- **Context**: 「発生箇所のみが記録する」という当初の表現は、生成と保存が混ざっていて曖昧だった。
- **Selected Approach**: 責務を3段に分ける。
  1. 誤りを最初に検出した関数が、位置付きの診断値を**生成して `Err` で返す**
  2. 回復できる境界（トップレベル宣言のループ）が、その診断を一覧へ**1回だけ保存する**
  3. 中間の関数は `?` で伝播するだけで、保存しない
- **Rationale**: 「push しながら同じエラーを `Err` でも返す」実装を構造的に禁止でき、二重記録を防げる。
- **Trade-offs**: 全パース関数の戻り値型を統一する横断改修が必要。
- **Follow-up**: 字句由来の診断は上記の `Err` 経路に乗らないため、別チャネルとして
  責務境界を design.md で明示する（カテゴリで排他とする）。

### Decision: Lexer は診断一覧を持たず、不正入力を値として返す

- **Context**: `parser.rs` の `is_struct_literal_start()` が先読みのため `Lexer` を `clone()` する。
- **Selected Approach**: `Lexer` は副作用の少ないトークン生成器に保ち、不正入力を
  `TokenType::Invalid(LexErrorKind)` として値で返す。診断一覧への保存は Parser 側で行う。
- **Rationale**: Lexer 内部に可変の診断一覧を持たせると、clone した先読み経路で
  診断が失われる、または統合方法により重複する。値で返せばこの問題が原理的に起きない。
- **Trade-offs**: `TokenType` に判別用のバリアントが増える。
- **Follow-up**: 既存の `TokenType::Illegal` を `Invalid(LexErrorKind)` で置き換える。

### Decision: 診断はソース位置で並べ替えてから返す

- **Context**: Requirement 2.5 がソース出現順の表示を要求する。
- **Findings**: パーサは1トークン先読みするため、字句由来の診断が
  構文由来の診断より先に記録され得る。記録順＝出現順は保証されない。
- **Selected Approach**: `compile()` が返す直前に `span.start` で**安定ソート**する。
- **Rationale**: 検出順に依存せず 2.5 を満たせる。同位置の診断は検出順を保てる。

### Decision: `compile()` の互換ラッパーは設けない

- **Context**: シグネチャを `CompileInput` 化すると既存呼び出しが壊れる。
- **Findings**: 呼び出し元は `src/main.rs` と `tests/compile.rs` の2箇所のみ。
  クレートは v0.1.0 で未公開であり、外部利用者は存在しない。
- **Selected Approach**: 互換ラッパーを設けず、シグネチャを置き換える。
- **Rationale**: 使われない互換層を残すのは Simplification に反する。

---

## Synthesis Outcomes

### Generalization

- Requirement 4（字句）と Requirement 6（構文）は、いずれも
  **「解釈できなかった入力を無言で通さない」**という同一問題の変種である。
  → 診断型を1種類に統一し、字句・構文の区別は診断の**メッセージ**のみに現れる設計とする。
  検出側が2チャネルに分かれても、保存先と表示経路は共通にする。
- Requirement 1（位置）と Requirement 2（表示）は「`Span` を持つ診断」と
  「`Span` + ソースから表示を作る純関数」に分けることで、両方が同じ基盤で満たされる。

### Build vs. Adopt

- `codespan-reporting` / `ariadne` / `miette` といった既成の診断レンダラが存在する。
- **却下**。理由: (1) steering の `tech.md` が「標準ライブラリは薄く」「依存を最小限に」を掲げ、
  現在 `Cargo.toml` の依存はゼロである。(2) 本仕様が要求する表示は
  「メッセージ + 該当行 + キャレット」のみで、既成ライブラリの機能の大半が不要。
  (3) 出力形式を snapshot 的に固定したいため、外部ライブラリの版差で表示が変わる余地を避けたい。
- 行番号・列番号の算出、キャレット生成はいずれも標準ライブラリで完結する。

### Simplification

- `Span::merge()`（複数トークンにまたがる範囲の合成）は**入れない**。
  現行の全受入基準は単一トークン範囲で満たせる。
- 重大度（severity）とエラーコードは要件で Out of scope と明示済みのため、型に持たせない。
- `Span` への `source_id` は導入しない（上記 Decision 参照）。
- 診断一覧を包む専用のコレクション型（`DiagnosticBag` 等）は作らず、`Vec<Diagnostic>` を使う。
  現時点で不変条件を強制する必要がなく、指標のない抽象化になる。

---

## 既決事項（追加調査は不要）

`research-review.md` の指摘どおり、初版で `Research Needed` としていた3項目は
現行 `requirements.md` で既に決定済みである。設計・実装で満たすべき確定条件として扱う。

| 項目 | 確定内容 | 根拠 |
| --- | --- | --- |
| 空入力の扱い | 診断なし・型定義のみのCを出力・終了コード0 | Requirement 5.4 |
| 回復の粒度 | トップレベル宣言単位。同一宣言内の2件目以降は対象外 | Requirement 3.2 / Boundary Context |
| 保持不能な数値リテラル | 診断を出し、値を黙って置換しない | Requirement 4.3, 4.4 |
| 閉じないブロックコメント | コメント開始位置を示す診断を出す | Requirement 4.5（本改訂で追記） |

---

## Risks & Mitigations

- **失敗伝播の横断改修で診断の重複記録・取りこぼしが起きる**
  → 「生成は検出地点、保存は回復境界で1回」を不変条件として明文化し、
  字句チャネルと構文チャネルをカテゴリで排他にする。統合テストで診断件数を厳密にアサートする。
- **`?` による暗黙の失敗伝播が監査漏れになる**
  → 戻り値型を `Result<T, Diagnostic>` に統一した時点で、`?` は必ず診断を運ぶようになる。
  型で保証されるため、明示的 return 18箇所の監査で足りる。
- **`Lexer::clone()` の先読み経路で診断が失われる／重複する**
  → Lexer に診断一覧を持たせない設計で原理的に回避。
- **snapshot だけでは本仕様の受入基準を覆えない**
  → ライブラリ単体テスト（レンダラ・診断内容）と CLI 統合テスト（stdout/stderr/終了コード）を併設。
- **既存テストが `Vec<String>` を前提にしている**
  → 影響は `parser.rs` 内の `check_parser_errors` ヘルパ1箇所に集約されている。

**工数**: M（3〜7日）。**リスク**: Medium。
パーサ全体の失敗伝播・回復・診断の一意な保存を同時に扱うため、Low ではなく Medium と見る。

---

## References

- [Cargo Book: cargo test](https://doc.rust-lang.org/cargo/commands/cargo-test.html) — `CARGO_BIN_EXE_<name>` による CLI 統合テスト
- [Rust `str`](https://doc.rust-lang.org/std/primitive.str.html) — `len()` がバイト数であること
- [Rust `char`](https://doc.rust-lang.org/std/primitive.char.html) — Unicode scalar value と表示幅の非一致
- `.kiro/specs/structured-error-reporting/research-review.md` — 初版に対するレビュー記録

---

## 2026-08-13 実装後の敵対的検証と設計改訂

### Summary

- **Discovery Scope**: Extension（実装済み機能の是正）
- 通常の37テスト、snapshot 18件、gcc/clang E2E各18件は成功したが、
  診断ゼロ・終了コード0となる反例を複数確認した。
- 詳細な入力、実測結果、要件違反、是正条件は
  `adversarial-review-2026-08-13.md` を正本とする。

### Research Log: 成功条件が局所ケースの列挙に偏っていた

- **Context**: `Invalid` と `PResult` を導入しても、入力を別のASTへ再解釈する経路が残った。
- **Sources Consulted**: 現行Lexer/Parser、CLI実行結果、gcc構文検査、承認済みrequirements/design。
- **Findings**:
  - 未閉鎖ブロックはEOFを正常終端として受理する。
  - 実入力U+0000はEOF番兵と衝突し、後続入力を捨てる。
  - `f64`変換は非有限値でも成功し、CodeGeneratorが`inf`を出す。
  - `0b102`は有効接頭部と後続整数へ分割される。
  - `return 1 2;`は複数文へ再解釈される。
  - パラメータ名・フィールド名のトークン種が検証されない。
- **Implications**: 成功条件を「既知エラーが無い」ではなく、
  「Lexerが物理EOFまで入力を走査し、Parserが各構文単位を正しい終端まで消費した」に一般化する。

### Design Decision: EOFを文字値から分離する

- **Context**: `char`の`'\0'`をEOF番兵にすると実入力U+0000と区別できない。
- **Alternatives Considered**:
  1. U+0000を入力前処理で拒否する。
  2. Lexerの入力位置または明示EOF状態で終端を判定する。
- **Selected Approach**: Lexerが入力位置によりEOFを判定し、実入力U+0000は通常の不正文字として返す。
- **Rationale**: 入力前処理という新しい診断経路を増やさず、既存の字句チャネルで位置・順序・継続走査を維持できる。

### Design Decision: 数値は最大候補字面を検証する

- **Context**: 基数ごとの有効桁だけを読むと、不正桁が別の式へ再解釈される。
- **Selected Approach**: 数値に連続する数字・識別子文字を候補字面へ含め、基数・サフィックス・形式を全体で検証する。
  浮動小数は変換成功後に有限性も検証する。
- **Trade-offs**: Lexerの数値検証は増えるが、「不正字面を別トークンへ分割しない」という単一の不変条件で
  `0x`、`1.0e`、`0b102`、不正サフィックスを統一的に扱える。

### Design Decision: ソース名を失敗結果へ束縛する

- **Context**: `CompileInput.source_name`は現行`compile()`で使用されず、CLIが別経路の名前をrendererへ渡している。
- **Alternatives Considered**:
  1. `source_name`を`CompileInput`から削除し、表示層だけの引数にする。
  2. 失敗結果がソース名と診断集合をまとめて返す。
- **Selected Approach**: `CompileFailure { source_name, diagnostics }`を返し、CLIはその名前をrendererへ渡す。
- **Rationale**: 個々の`Span`へ名前を複製せず、単一ソースのidentityを診断集合に束縛できる。

### Risks & Mitigations

- **同期点を保持すると同一`fn`を再試行する危険**
  → 宣言開始位置と`tokens_read`の両方で前進を検証し、同一位置の再試行時だけ打ち切る。
- **文終端を厳密化すると既存のセミコロン省略挙動へ影響する可能性**
  → 現行の正常E2Eを回帰基準にしつつ、許可終端を設計で列挙してからParserへ反映する。
- **数値の最大字面化で識別子との境界が変わる可能性**
  → 有効サフィックス、未知サフィックス、数値直後の識別子を個別のREDテストで固定する。
