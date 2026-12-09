# タスク2：関数型とリテラルの構文解析

## 対象と契約

対象は `spec/nonescaping-closures` の `72b76d3` からの作業差分。要件 `f07a6f73`、設計 `782b3b15`、タスク `01b5d6b6` の仮承認を確認した。要件1.1、1.2、1.4、4.2、設計「構造とファイル」「型と名前解決」「エラー処理と実装の検証」、tasks.mdのタスク2だけを対象とする。承認状態、タスクのチェック欄、コミットは変更していない。

Task Brief：型位置の `fn(T1, T2) -> R` と式位置の `fn(x: T1, y: T2) -> R { ... }` を解析し、型・仮引数名・本体・全体の位置を保持する。0引数、複数引数、入れ子、欠落要素の診断と次の通常関数への回復を検証する。公開コンパイル入口は暫定診断で新構文を拒否し、既存入力の終了値・生成C・診断を変えない。

署名の適格性、捕捉、リテラル本体の型付け、呼び出し、C表現はタスク3以降の範囲であり、ここでは実装していない。

## 実装と責務

- `src/types.rs` の `TypeSyntax::Function` が引数型列、必須の戻り型、型全体のspanを保持する。構成する各型も自身のspanを持つ。
- `src/ast.rs` の `Expression::FunctionLiteral` が `fn` トークン、既存の `Parameter`、戻り型、既存の `BlockStatement` を保持する。式全体のspanは `fn` から閉じ `}` までを覆う。
- `src/parser.rs` の `parse_function_type` と `parse_function_literal` が既存の型・仮引数・ブロック解析を使う。成功時は末尾トークン上で停止し、外側の引数列・文・トップレベル宣言を消費しない。ブロックの回復点は `fn (` と通常関数宣言を区別する。
- 型引数の調査は `src/parser/tagged_unions.rs` と `src/semantic/generic_types/uses.rs` で関数型の構成型も調べる。型解決・generic型束縛・式型付けは暫定診断を返す。リテラルは親本体の走査・借用・C名収集では末端として扱う。評価計画とC生成には拒否済み入力を渡さない契約を明示した。

暫定診断は次の3箇所にある。タスク11で成功経路を接続するときの確認対象になる。

| 箇所 | 診断 |
|---|---|
| `src/semantic.rs` の `resolve_type` | `function types are not yet supported` |
| `src/semantic/generic_types.rs` の `TypeDeclarations::bind` | `function types are not yet supported` |
| `src/semantic/typing.rs` の `type_expression_inner` | `function literals are not yet supported` |

既存の意味解析が未使用genericの署名・本体・型宣言も検査するため、共通入口に全ASTの重複走査は追加していない。既存の型エラーと有効なリテラルを同居させても、どちらの記述順でも既存診断が残り、暫定診断は1件だけになる。構文エラーは意味解析より先に返る。リテラル内部の意味診断は後続タスクの本体解析で扱う。

## 検証結果

実行環境はWindows、rustc 1.100.0、cargo 1.100.0、Python 3.14.9、Git 2.56.1.windows.1、cccc 1.8.0。実際のargv・cwd・exitは `target/nc2-evidence/commands.json`、対象全ファイルと候補実体のハッシュは `tested-files.json`、ツールの実測は `versions.json` に保存した。各コマンドの完全なstdout・stderrは同ディレクトリにある。重い試験は直列で実行した。C実行試験ではPowerShell依存先、`C:\msys64\ucrt64\bin`、`C:\msys64\clang64\bin` をPATHに加えた。

意味のあるREDは、実装前に `cargo test --locked --offline --test nonescaping_closures` を実行した結果である。型位置の `fn` に `expected a parameter type, found fn`、式位置の `fn` に `expected an expression, found fn` が出て、1件が失敗した。exit 101、ログは `red.log` と `red.exit`。同じ受理試験が実装後に成功した結果は `green.stdout`、`green.stderr`、`green.exit` にある。

| 確認 | コマンド・証拠 | 結果 |
|---|---|---|
| 専用の構文・診断・公開CLI | `cargo test --locked --offline --test nonescaping_closures`。最終実行は下の関連統合試験に含む | 8件成功 |
| 内部試験 | `cargo test --locked --offline --lib`、`lib.*` | 1079件成功、exit 0 |
| 関連統合試験 | `cargo test --locked --offline --test nonescaping_closures --test readonly_array_slices --test generic_function_diagnostics --test generic_function_modules --test generic_types_contract --test diagnostics --test type_diagnostics --test modules_cli`、`final-with-path-contracts.*` | 合計161件成功、exit 0 |
| 書式 | `cargo fmt --all -- --check`、`final-fmt.*` | exit 0 |
| Clippy | `cargo clippy --locked --offline --all-targets -- -D warnings`、`final-clippy.*` | exit 0 |
| 候補実体 | `cargo build --locked --offline --bin cytlusc`、`build.*` | exit 0 |
| 実CLIの保存観測 | `python -X utf8 -B target/nc2-evidence/cli_evidence.py`、`cli/commands.json` と全raw出力 | 28ケース成功、exit 0 |
| 既存入力比較 | タスク1の `compat.py run` と `check`、`target/nc2-compat/` | 636ケース一致、負対照3/3検出、復元後636一致、双方exit 0 |
| 差分 | `git diff --check`、`final-diff.*` | exit 0 |

診断spanの試験を厳密なバイト位置の一致へ強化した後、上表の最終ログで再確認し、14件の保存ハッシュすべてが実ファイルと一致することを確認した。ソースと候補実体は変わっていないため、内部試験と636ケースの証拠は再利用した。PATH追加を落とした1回の再実行は、既存のスライス実行試験がCコンパイル時に失敗してexit 101となった。`final-contracts.*` にその失敗を保存し、`commands.json` の `without-tool-path-contracts` に記録した。同じPATHを戻した最終実行では全161件が成功した。

専用試験は型・本体の入れ子、0引数・複数引数、型の戻り値・配列・タプル・enum・型引数内への配置、直接引数・文・defer内のリテラルを解析する。型、仮引数名、`fn`、ブロック両端、リテラル全体のspanをソース部分文字列で照合する。欠落した引数型・戻り型・矢印の診断文と位置、未閉鎖本体から次の通常関数への回復を確認した。

保存した実CLI観測はhosted・freestandingの両方を含む。通常関数の成功はCを出力する。新構文、未使用generic本体・型宣言、import先の関数型、extern/export署名、型・矢印・波括弧の欠落はすべてexit 1、stdout 0バイト、位置付き診断となる。独立した既存型エラーの前後双方で `expected bool, found i32` が残り、診断は合計2件である。import先の診断は `child.cyt` の位置を指す。raw入力と出力は `target/nc2-evidence/cli/` に保存した。

互換性比較の基準は `../wt-readonly-array-slices/target/debug/cytlusc.exe`、SHA-256は `517f8f6f52043b45c8c508244ca60b18f47e1821422027068b4cce0b78cf76a5`。候補実体は `target/debug/cytlusc.exe`、SHA-256は `21aee36f2ada70507adfb96c2980c96eef917e74cd2ec9722b7fad6572651678`。同じ363ファイル・318プログラムを同じ相対argvで両プロファイルに渡し、受理566ケース・拒否70ケースについて終了値・生成C・診断のrawバイトを照合した。実際のコマンドと実体ハッシュは比較runの `identity.json`、`commands.json` にもある。

## 複雑度とソースの対応

変更した既存Rustソース12ファイルを、同一のcccc 1.8.0・設定・対象で変更前後に測定した。変更前は独立した `../wt-readonly-array-slices/` を読み、各ファイルが対象HEADの内容とLF正規化後に一致することを `baseline-source-provenance.json` に記録した。新規試験は別途測定した。

コマンドは `cccc --no-cache --table <対象ファイル...>` と `cccc --no-cache <同じ対象ファイル...>`。全実行exit 0、変更前12ファイル2040関数、変更後12ファイル2043関数、新規試験1ファイル10関数、すべてparse_error_count 0。JSONとtableは `cccc-before.*`、`cccc-after.*`、`final-cccc-test.*`、`final-cccc-test-table.*` に保存した。

| 関数 | 認知的複雑度 前→後 | 循環的複雑度 前→後 |
|---|---:|---:|
| `parse_block_contents` | 10→11 | 13→14 |
| `parse_prefix` | 18→18 | 21→22 |
| `parse_type_syntax_context` | 26→27 | 15→16 |
| `parse_function_literal` | 新規0 | 新規1 |
| `parse_function_type` | 新規6 | 新規4 |
| `type_expression_inner` | 7→7 | 27→28 |

Codebase-memoryは専用worktreeの索引世代とcheckoutを確認し、関係する関数・呼び出し元・ソース片を参照した。全変更pathのcoverageは記録された解析欠落なし、freshnessはmetadata_changedだったため、変更箇所の実ソースを確認した。`src/semantic/patterns/coverage` は索引対象外だが、今回変更していない。

## 独立レビュー

独立レビュアーは候補実体 `21aee36f` に対応する差分、試験と保存ログを照合し、タスク2を承認した。追加で通常関数と壊れた宣言の回復を含む9入力（受理1件・拒否8件）を開始版と候補版に渡し、終了値・標準出力・標準エラーの一致を確認した。比較結果と両版の出力は作業ツリーから見て `../closure-parser-recovery-hr795z_b/` にある。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: タスク2の構文木、位置付き診断、回復、未対応C生成の抑止、既存入力の互換性を実装・検証した。
- EVIDENCE: 専用8件を含む関連161件、内部1079件、実CLI28ケース、636ケースのバイト比較と負対照、fmt、Clippy、全変更Rustのcccc、ソース・実体ハッシュとrawログ。
- GAPS: 標準14群は親が最終候補で実行するため、ここでは実行していない。新機能の意味解析・C生成・実行はタスク3以降の範囲であり、FEATURE_GOは主張しない。
- NOTES: コミット、stage、承認記録、tasks.mdの更新はしていない。対象文書と既存コードの食い違いは見つからなかった。
