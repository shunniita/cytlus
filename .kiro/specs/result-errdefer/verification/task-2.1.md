# Task 2.1 検証記録

## Task Brief

- 対象版: `e2d78cdd10963856c94d855fa961f72f0e10bea9`、開始時clean。Task 1 VERIFIEDを前提とする。
- 合否: 要件1.1、1.3、1.4、1.5、4.2。通常関数・未使用の汎用宣言の通常コンパイル入口で、式文・if・文match・blockのerrdeferを解析する。予約語、不正文法、関数直下以外の登録、遅延処理内の相互登録とreturn/break/continueを位置付きで拒否する。参照解決・型・mutable・shadow検査を維持する。
- 完了条件: `Defer`に常時／失敗時条件を保持し、同じ本体パーサー・意味解析を使用する。誤りへ暫定診断を重ねず、有効な登録は本体検証の後に検証ゲートで明示診断しCを出さない。
- 設計: design.md「構文と意味解析」の構文・場所・遅延本体制限。標準Resultの由来判定（Task 2.2）、所有権、C生成は対象外。
- 検証: 変更前の受入テストRED、affected cargo tests、fmt/build、Task 1比較runnerによる基準binaryとのbyte比較。cccc変更前後を同対象・バージョンで比較する。標準全検証は親の最終担当が実行する。
- 調査: 親のグラフ世代 `2026-11-27T15:55:15Z`、worktree未登録・metadata_changedのため、親の結果と実ソースを使用した。

## 実装と要件対応

| 要件 | 実装と検証 |
|---|---|
| 1.1 | `src/ast.rs`の `DeferCondition::{Always, OnError}` と共通 `DeferBody`。`src/parser.rs::parse_defer_statement` で式文・if・文match・blockを解析する。通常関数・未使用の汎用宣言・i32/boolによる複数具体化で検証した。戻り型の由来判定はTask 2.2に属する。 |
| 1.3 | `src/semantic.rs::analyze_statements` の再帰深さで直下を判定する。if/else-if、while、通常for、範囲/配列for-each、let-else、文match腕を拒否する。for-eachがblock用関数を介さず文走査へ直接入る経路も同じ判定を通る。 |
| 1.4 | `analyze_defer` と既存return/break/continue検査が、内側の文の位置と実際の外側キーワードで診断する。defer/errdeferの相互登録、遅延matchとlet-else内の禁止文、さらに深い登録とreturnを検証した。 |
| 1.5 | `src/token.rs`の予約語、共通本体パーサーの不正文法診断。関数・struct・enum・field・引数・変数・型仮引数の名前、不正な本体、閉じ括弧・EOFを検証した。 |
| 4.2 | 既存入力244件×2profileの終了値・stdout・stderrを基準版とバイト比較した。予約語識別子は別の対照として予定した拒否を確認した。 |

`DeferShadowFrames`は既存の参照収集とscopeの規則を保ち、診断に使う登録キーワードを保持する。通常let、tuple let、pattern let/let-else、for-eachの同名宣言を同じ条件で拒否する。未定義名・型・mutable・shadowの各誤りには暫定停止診断が重ならない。遅延本体だけのローカル名は後続の宣言を妨げない。

`src/validated.rs::validate_for_compilation`は通常関数・汎用関数の意味解析が成功した後で `errdefer` を明示診断する。現段階では `ValidatedProgram` を生成しないため、未実装の実行条件が通常deferとしてCへ出ることはない。`moves/flow.rs`の変更はAST追加へのパターン対応だけで、所有規則を変更していない。`ast.rs`のBreak/Continue表記の圧縮はcargo fmtによる整形である。

## REDとGREEN

作業ディレクトリは `C:\build\Documents\GitFiles\newlang_to_C\target\wt-result-errdefer`。実行日は2026-11-28 JST。以下のログは特記しない限り `target/test-logs/result-errdefer/task-2.1/` に保存した。

変更前:

```powershell
cargo test --locked --test result_errdefer
```

終了101、0成功・6失敗。`red.log`に全ログがある。正常な登録は ``expected `;` after the expression statement, found `record` `` となり、`fn errdefer() {}` はCを生成してしまった。実装後の追加境界を含む最終テストは9件すべて成功した。

初回GREEN確認で、テスト入力のfor-eachに既存文法で使わない括弧があったため修正した。位置oracleのreturnが末尾の別のreturnを指していた点と、配列literalに型注釈が必要な点も修正した。期待する登録場所・診断件数・禁止文・型の判定は緩めていない。初回・追加時の失敗は `green-first.log`、`green-second.log`、`green-expanded.log` に保存した。

最終の関連テスト:

```powershell
$env:PATH = 'C:\build\.cache\codex-runtimes\codex-primary-runtime\dependencies\native\powershell;C:\msys64\ucrt64\bin;C:\msys64\clang64\bin;' + $env:PATH
cargo test --locked --lib --test result_errdefer --test defer_statements --test let_else --test standard_option_result --test let_patterns --test range_foreach_syntax --test generic_function_diagnostics --test move_types
```

終了0、計1,307件成功。`affected-path.log`に全ログがある。内訳はlib 1,094、defer 23、generic_function_diagnostics 6、let_else 32、let_patterns 49、move_types 74、range_foreach_syntax 8、result_errdefer 9、standard_option_result 12。

初回のPATHではlibのGCC利用4件と、別に実行したdeferのGCC利用5件が終了1・stderr空で失敗した。`affected.log` と `integration.log` に保持している。親から共有された上記PATHを同じコマンドに適用した後、全件成功した。生成Cと各テストのgccログも既存のtarget配下に残している。ソースや期待値を変えて回避していない。

```powershell
cargo fmt --all -- --check
cargo build --locked
python tests/result_errdefer/compat.py target/errdefer-probe/cytlusc-d6dca0c.exe target/debug/cytlusc.exe --keyword-rejection
python target/test-logs/result-errdefer/task-2.1/cli-check.py
git diff --check
```

すべて終了0。fmt/buildは `fmt.log` / `build.log`。比較runnerは `compat-corrected.log` と `target/test-logs/result-errdefer/task-1/compat-20261127T185904908762Z/` に全観測を保存した。最初に基準binaryを親checkout直下のtargetと解釈した起動はパス不在で終了1となり、`compat.log` に残した。正しいworktree内の上記パスで比較が完了した。

| profile | 既存の受理 | 既存の拒否 | 予約語識別子対照 |
|---|---:|---:|---|
| hosted | 232 | 12 | 基準0→変更版1、stdoutなし、指定位置の診断 |
| freestanding | 232 | 12 | 基準0→変更版1、stdoutなし、指定位置の診断 |

245 entry・283入力ファイル。通常488比較は終了値・生成C・診断がすべてバイト一致した。対照2比較を含む980回の実コンパイラ起動を行った。基準版のSHA-256は `20b37e9b02fbfa15c67d5c8cd5b410c5cc7696cefc1cd83dfc00880a6aebd980`、完成binaryは `5fd8e146b02084098d732d6dde3b391fc6cf1f8fb19287fd3cea333635ab4f03`。runner自身の負対照はTask 1 VERIFIEDの証拠を再利用した。

`cli-check.py`は完成binaryをファイル入力で起動する。式・if・match・block、複数型で具体化する汎用関数、内側登録、defer内登録、型誤り、予約語、不正文法の10入力×2profileを実測した。全20回が終了1、stdout 0byte、期待診断あり。型誤りに暫定診断が混じらないことも確認した。script・入力・raw stdout/stderr・binary hash・argv・終了値は `cli/summary.json` と同ディレクトリのファイルにある。

## 複雑度

`cccc 1.8.0`を使用した。親が取得済みの11ファイルの基準は `../errdefer-metrics-c2264ef/baseline.json` と `baseline-table.txt`。追加で編集する `src/semantic/patterns.rs` と `src/semantic/range_foreach.rs` は編集前に測定し、同ディレクトリの `baseline-additional.json` に保存した。追加基準は終了0、2ファイル・149関数・解析エラー0。

```powershell
cccc --no-cache --table src/ast.rs src/token.rs src/parser.rs src/semantic.rs src/semantic/moves/flow.rs src/semantic/patterns.rs src/semantic/range_foreach.rs src/validated.rs tests/result_errdefer.rs
cccc --no-cache src/ast.rs src/token.rs src/parser.rs src/semantic.rs src/semantic/moves/flow.rs src/semantic/patterns.rs src/semantic/range_foreach.rs src/validated.rs tests/result_errdefer.rs
```

両方終了0。`cccc-table.txt` と `cccc.json` に保存した。JSONは9ファイル・1,187関数・解析エラー0。既存設定を変更せず、合意済みの閾値がないため数値上限のゲートは加えていない。新規テストに変更前の関数はない。ファイル単位の対応は `metrics-summary.json`。

| 関数 | 認知的複雑度 変更前→後 | 循環的複雑度 変更前→後 |
|---|---:|---:|
| parse_defer_statement | 3→5 | 9→10 |
| analyze_defer | 2→4 | 4→6 |
| analyze_statements | 64→64 | 37→37 |
| conflicts_with_earlier_defer | 1→1 | 2→2 |
| validate_for_compilation | 3→4 | 3→4 |

## 限界と引継ぎ

Task 2.1の実装と対象検証を完了し、親のレビューに渡す。Task 2.2の型由来・戻り型制限、成否別の所有検査・C生成・実行は未実装で、正常な登録も意図どおり停止する。標準全検証は親の最終実行担当へ残す。仕様承認、tasks.md、spec.json、Task 1のファイル、stage/commitは変更していない。

文書と実装の食い違いは新たに見つからなかった。既存の不正文法メッセージはmatchを列挙していないが、実パーサーは文matchを受理する。この既存文面は通常deferの診断互換性のため維持した。

## 完了確認

独立レビューは APPROVED。担当者も manifest の10ファイルと使用バイナリのハッシュ、関連1,307件の合格、既存入力488件の互換性、予約語の対照2件を確認した。同じ宣言を持つ同梱・ローカルの Result の両方について、汎用関数の正常な登録がこの段階の明示診断で終了し、C を出力しないことも両プロファイルで確認した。Task 2.1 は VERIFIED。両型の区別は Task 2.2 で検証する。
