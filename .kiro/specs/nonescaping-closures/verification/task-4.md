# タスク4：親の作成地点と子の本体の識別

## 対象と契約

対象は `spec/nonescaping-closures` の `37c4ecec4d1f5fe9a1a05ce5956d7e152c2e9ce6` からの差分。要件 `f07a6f73`、設計 `782b3b15`、タスク `01b5d6b6` の仮承認を確認した。要件1.2、2.5、3.1、3.4、4.2、設計「捕捉と本体の解析」「意味解析から生成器へ渡すデータ」「構造とファイル」のうち、タスク4の境界「本体の識別と意味表」を対象とする。stage、コミット、承認記録、tasks.mdは変更していない。

Task Brief：通常関数、リテラル、generic宣言の本体を識別し、本体ごとの構造解析結果を保管する。明示した子の式・仮引数・ローカル宣言位置を照会できる。親の式列に現れるリテラルは作成式だけとし、入れ子の後の親の式も親に保つ。兄弟・入れ子・同じ位置の2具体化を区別し、通常関数・extern・具体化のFunctionIdと既存出力を保つ。

リテラル本体の型検査、捕捉・間接呼び出し、借用・所有・return/deferの検査、子からの依存収集、生成計画とC生成は後続タスクである。今回のBodyAnalysisは構造解析の結果であり、これらの検査済み結果とは扱わない。

## 実装と受入条件

- `src/types.rs` のBodyOwnerは具体関数とgeneric宣言を区別する。BodyIdは通常本体か、所有文脈とリテラルの位置で識別した子本体を表す。FunctionIdの採番と既存関数列は変更していない。
- 新設 `src/semantic/bodies.rs` のBodyTableが、本体ごとの親キー、式列、仮引数・ローカルの宣言位置を保持する。既存のwalk_bodyを本体ごとに使い、子の本体へは子のキーで明示して進む。親子の識別にspan範囲の大小を使わない。
- ローカルにはlet、tuple分解、for-each、式と文のmatchパターンを含める。入れ子のtuple・配列・variant・structパターンも走査する。ORの各候補が導入する同じ束縛には、既存の意味表と同じ左端の宣言位置を使う。結果は宣言のソース順で保持する。
- `src/semantic.rs` の既存analyze_body_groupが、型検査より前に実際のFunctionDefから表を作る。通常解析、generic宣言検査、具体化検査のすべてがこの経路を使う。ソースのASTを複製せず、既存のspanを所有する。
- `src/semantic/generic_types/functions/worklist.rs` は、各本体の構造解析結果を既存の検査結果とともに受け取る。具体化の本体は既存のactive文脈で識別し、宣言文脈とは別の表に集約する。新たな依存辺や具体化要求は追加していない。
- 成功時はSemanticModelへ表を移し、generic宣言の結果も保持する。`src/validated.rs` のbody_analysisは明示されたBodyIdで結果を返す。通常関数のsource_function_at、body_at、既存のfunction_usesには入れ子の範囲を追加していない。

| 要件 | タスク4で確認した観測 |
|---|---|
| 1.2、2.5 | 同名の親ローカルと子仮引数を別本体に保持し、子のローカルは親に含まれない。子の中のtuple分解・match束縛も子から照会できる。型検査と自由変数解決はタスク5に残る。 |
| 3.1 | 兄弟リテラルと入れ子を別キーで取得し、直近の親キーを確認した。同一リテラル位置を含むi32・boolの具体化は別の具体関数を所有者とし、generic宣言文脈とも一致しない。 |
| 3.4 | deferブロック内の作成式は親に、そこで作る子の宣言は子に保持される。子のreturn/deferを検査・実行する機能はタスク6以降に残る。 |
| 4.2 | 通常関数・extern・2具体化の既存IDを照会した。636ケースで終了値・C・標準エラーが開始版とバイト一致した。 |

## 検証証拠

argv、cwd、終了コード、PATH接頭辞は `target/nc4-evidence/commands.json`、完全なstdout・stderr・exitは同ディレクトリに保存した。`tested-files.json` はHEAD、802個のソース・試験・ビルド入力、候補コンパイラと実行されたRust試験実体のSHA-256を記録する。ツールチェーンは `versions.json` にある。PowerShell runtime、MSYS UCRT64・Clang64をPATHへ追加し、試験群は直列に実行した。

REDは `cargo test --locked --offline --lib body_identity`。実装前に受入試験2件を追加し、BodyId・BodyOwner・本体別表・明示照会が存在しないためコンパイルで失敗した。exit 101、`red.stdout`、`red.stderr`、`red.exit` に保存した。その後、同じ2件がGREENとなり、4件へ広げた最終の内部試験も成功した。

追加試験の初回には、型注釈のない配列リテラルをfor-eachの対象に置いたため既存診断が出た。for-eachの所有範囲を確かめる入力を既存の範囲構文へ直し、診断を緩めずに成功した。`focused2.*` に失敗を保存した。実CLI入力の初回は `return;` が既存構文で拒否された。入力を値付きreturnへ訂正した。初回の入力・観測は `cli-initial/`、失敗ログは `cli.*`、最終入力・観測は `cli/` と `cli-final.*` にある。

| 検証 | コマンドとログ | 結果 |
|---|---|---|
| 本体の内部契約 | `cargo test --locked --offline --lib body_identity`、`focused-final.*` | 4件成功、exit 0 |
| 内部回帰 | `cargo test --locked --offline --lib`、`lib.*` | 1092件成功、exit 0 |
| 関連統合 | `cargo test --locked --offline --test nonescaping_closures --test readonly_array_slices --test generic_function_diagnostics --test generic_function_modules --test generic_types_contract --test diagnostics --test type_diagnostics --test modules_cli`、`contracts.*` | 162件成功、exit 0 |
| 生成・評価順の回帰 | `cargo test --locked --offline --test generic_functions_codegen --test evaluation_order`、`codegen-regressions.*` | 32件成功、exit 0 |
| 書式・Clippy | `cargo fmt --all -- --check`、`cargo clippy --locked --offline --all-targets -- -D warnings`、`fmt-check.*`、`clippy.*` | 双方exit 0 |
| 候補コンパイラ | `cargo build --locked --offline --bin cytlusc`、`build.*` | exit 0 |
| 実CLI | `python -X utf8 -B target/nc4-evidence/cli_evidence.py`、`cli-final.*`、`cli/commands.json` | 2プロファイル12ケース成功、exit 0 |
| 互換比較 | compat.pyのrunとcheck、`compat.*`、`compat-check.*`、`target/nc4-compat/` | 636ケース一致、負対照3/3検出、復元後も一致、双方exit 0 |
| 差分 | `git diff --check`、`diff-check.*` | exit 0 |

実CLIでは、入れ子、同じリテラル位置を持つ2具体化、defer内の作成は位置付き暫定診断となり、C出力は空、終了値は1だった。リテラル後の親の型エラーも診断される。公開入口の暫定診断を取り除いていない。

親が別クレートから追加で実行した公開API試験では、同じバイト列のgeneric関数をleft・rightの2モジュールに置き、それぞれ2種類に具体化した。宣言ID1・2、extern ID3、leftの具体化ID4・6、rightの具体化ID5・7を確認し、4本のbody_analysisを取得できた。externは本体を持たず、モジュール内の相対位置が同じローカルも絶対span215・270で区別できた。exit 0、親から渡された生ログは `../closure-owner-control-yjvcsmyq/public-probe/run.json`、`run.stdout`、`run.stderr`。これは実装担当が再実行した結果ではなく、親の追加観測として記録する。

候補コンパイラのSHA-256は `cf636de713456d24392503d26bcb547e561d8439b0930e63ee893f6fcaa9dbc5`。比較開始コンパイラは `../wt-readonly-array-slices/target/debug/cytlusc.exe`、SHA-256は `517f8f6f52043b45c8c508244ca60b18f47e1821422027068b4cce0b78cf76a5`。同じ363ファイル・318プログラムの同じ相対argvを両プロファイルに渡し、受理566・拒否70ケースの生成C・標準エラー・終了値を照合した。

## 複雑度と根拠の範囲

cccc 1.8.0を同じ設定・対象で実行した。変更前の4ファイルはHEADのgit showから `target/nc4-evidence/before/` へ取り出し、blobとSHA-256を `baseline-provenance.json` に記録した。`cccc --no-cache --table <files...>` と同じ対象のJSON出力を保存した。すべてexit 0、変更前4ファイル761関数、変更後4ファイル764関数、新規bodies.rsは1ファイル24関数、すべてparse_error_count 0だった。ログは `cccc-before.*`、`cccc-before-table.*`、`cccc-after.*`、`cccc-after-table.*`、`cccc-new.*`、`cccc-new-table.*` にある。

| 関数 | 認知的複雑度 前→後 | 循環的複雑度 前→後 |
|---|---|---|
| analyze_body_group | 15→19 | 12→14 |
| analyze_function_instances | 1→1 | 2→2 |
| check_instances | 21→21 | 14→14 |
| check_body | 7→7 | 8→8 |
| 新規analyze_bodyの走査closure | 11 | 10 |
| 新規pattern_locals | 10 | 8 |

Codebase-memoryで専用worktree、索引世代 `2026-11-27T21:56:24Z`、対象関数、呼び出し方向とソース片を確認した。根拠としたpathのcoverageに記録された欠落はなかったが、既存pathはmetadata_changed、新規bodies.rsはnot_trackedだったため実ソースで補った。索引だけによる網羅性は主張しない。

## 独立レビュー

独立レビュアーは親子の帰属、具体化と宣言の識別、公開APIからの照会、既存のIDと出力を確認し、タスク4を承認した。対象802ファイル、試験実体11本と候補コンパイラのハッシュが一致した。

別クレートから同一内容のモジュールを2つ読み込み、それぞれのgeneric関数を2種類の型で具体化した。宣言IDは1と2、外部C宣言は3、左の具体化は4と6、右は5と7となった。ローカル宣言のファイル内位置は同じでも、プログラム全体の位置215と270で各ファイルを区別できた。実行結果は `../closure-owner-control-yjvcsmyq/public-probe/run.json` と隣接する生ログに保存した。追加のCLI比較6件でも終了値・標準出力・標準エラーがタスク3の実体と一致した。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: タスク4の本体識別、親子を分けた構造解析結果の保管と明示照会、既存ID・出力の互換性を実装・検証した。
- EVIDENCE: 内部1092件、関連統合194件、実CLI12ケース、636ケース一致と負対照、fmt・Clippy・全変更Rustのcccc、保存したrawログ・ソース・実体ハッシュ。
- GAPS: 標準14群は機能全体の検証時に実行する。リテラル本体の型検査・捕捉・間接呼び出し・借用・所有・依存収集・専用評価計画・C生成は後続タスクで扱う。
- NOTES: 未使用generic宣言にも本体の構造解析を行う。新設・変更した条項はない。今回の境界では設計と既存コードの食い違いは見つからなかった。
