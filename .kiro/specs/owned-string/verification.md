# 所有文字列の検証記録

## 1.1 開始版と実行環境（2026-12-24）

対象は `spec/owned-string` の `758979c42997a46e91f40262dbc8abe68c2ca2d9`。要件 1.7・8.1・8.3、設計 T6、タスク 1.1 の環境準備を直接検証した。編集前の staged・unstaged・untracked はすべて空。挙動の変更はないため RED は対象外とする。

証拠の基点を `C:/Users/Astromeda/AI-Temp/work/owned-string-20261224-fj825e7c/t11/`（以下 `t11/`）とする。`source-control.json` に対象版・ブランチ・編集前状態・アーカイブのコマンドと終了値を、各環境の `commands.json` に全測定コマンド・作業先・終了値・所要時間を保存した。標準出力と標準エラーは同名の `.stdout`・`.stderr`、ドライバーの全出力と終了値は `windows-driver.log/.exit`・`wsl-driver.log`・`wsl-launch.stderr/.exit` にある。MSVC の環境取得はコマンドと終了値だけを残し、環境変数の値は保存しない。

### 固定したコンパイラ

`git archive` で開始版を保存し、Windows と WSL Ubuntu でそれぞれ独立に展開して `cargo build --locked --offline --bin cytlusc` を実行した。両方とも終了値0。ビルド先は環境別の `build/`、保存したバイナリはその外にあり、以後の通常ビルドでは上書きされない。

| 保存物（`t11/` 以下） | SHA-256 |
|---|---|
| `source-758979c.tar` | `23b1fd787db421de5415c4b90ffd1a4a242000148e82322275abe3223dd824b0` |
| `windows/cytlusc-start.exe` | `818a6e4a87304a2ec8b4981a564b0cf7b1bf53744a135bf8fefd5379e24859ba` |
| `wsl-ubuntu/cytlusc-start` | `3a2527e4b51f29e6959098e122e343affc3b859a0be2a5043742ec329776be34` |

版はコミットで識別する。引数なしの CLI は使用法を標準エラーに表示して終了値1になった（`cli-usage.stderr`）。環境の詳細は `platform.json`・`tool-paths.json`、ビルドの全出力は `build.stdout/.stderr`、バイナリのハッシュは `binary.sha256` にある。

### 実行環境と使える構成

| ツール | Windows 11 x86_64（10.0.26300） | WSL Ubuntu 26.04.1 LTS x86_64 |
|---|---|---|
| Rust / Cargo | 1.100.1 / 1.100.1、`x86_64-pc-windows-msvc` | 1.100.1 / 1.100.1、`x86_64-unknown-linux-gnu` |
| Python | 3.14.7、`~/.local/bin/python3.exe` から起動 | 3.14.4、`/usr/bin/python3` |
| PowerShell | 7.7.1 | 7.7.0 |
| GCC | MSYS2 ucrt64 16.2.0 | 14.3.0 |
| Clang | MSYS2 ucrt64 / clang64 23.1.6 | 18.1.8 |
| MSVC | 19.44.35230、VsDevCmd の x64 環境 | 対象外（`cl` 不在、終了値127） |

Windows の子プロセスには実体のある Python と `C:/msys64/ucrt64/bin` を PATH の先頭に置いた。clang64 の実行時は `C:/msys64/clang64/bin` をさらに先頭に置いた。WSL は `bash -lc` で `~/.cargo/env` を読み、`~/.local/ci-compilers` と `~/.local/bin` を先頭に置いた。MSVC は `VsDevCmd.bat -no_logo -arch=x64` で設定した。`/Bv` の単独実行は版を表示し、入力ファイルがないため終了値2となる。コンパイラの一時出力先は各環境の `compiler-temp/` に固定した。

正常なCと、ヒープの範囲外書き込み・符号付き整数の溢れを意図的に含むCで、サニタイザーの可用性を確認した。正常例が終了値0、違反例が非0かつ対応する診断を出す構成だけを利用可とした。結果は各環境の `sanitizers.json` と `san-*.stdout/.stderr` にある。

| 構成 | AddressSanitizer | UndefinedBehaviorSanitizer |
|---|---|---|
| Windows ucrt64 GCC | リンク失敗（runtime 不足、終了値1） | リンク失敗（runtime 不足、終了値1） |
| Windows ucrt64 Clang | リンク失敗（runtime 不足、終了値1） | 正常例は動くが違反例はリンク失敗（終了値1）。検出には使えない |
| Windows clang64 Clang | 利用可。正常0、違反3、`AddressSanitizer` 診断あり | 利用可。正常0、違反1、`runtime error:` 診断あり |
| Windows MSVC | リンク失敗（終了値2、`clang_rt.asan_static_runtime_thunk-x86_64.lib` 不足） | 対象外 |
| WSL GCC / Clang | 利用可。両方とも正常0、違反-6、`AddressSanitizer` 診断あり | 利用可。両方とも正常0、違反1、`runtime error:` 診断あり |

この可用性確認は O0。機能全体のサニタイザー検証や標準検証は後続のタスク 6.3 で行う。

### allocator 公開後の既存比較

保存した各バイナリで `python3 tests/allocator/compat.py <保存したcompiler> --published --scratch <環境別の新しいcompatフォルダー>` を実行した。使用した入力と期待値は開始版アーカイブ内の固定記録であり、測定結果から更新していない。比較項目は終了値・標準出力（生成C）・標準エラー（診断）・ヘッダーの有無と全バイトである。

| 固定記録 | 入力数 × hosted / freestanding | 実行観測数 |
|---|---|---|
| str-operations までの既存記録 | 1,191 × 2 | 2,382 |
| その後の `.cyt`・文書例・Rust 内の入力・既存名の例 | 5,604 × 2 | 11,208 |
| 合計（各環境） | 記録群ごとの入力・構成の組 | 13,590 |

`--published` は全13,590観測を実行したうえで、`tests/allocator/compat/names/no_module/missing.cyt` と `missing_unused.cyt` の hosted / freestanding、計4観測だけを照合から除く。これらは allocator 公開によって未配置の診断から受理へ変わる入力である。照合対象は13,586観測。既存群の `STD/007.cyt` の2観測は一部の生成Cの文字列で判定するが、追加群にも同入力が入り、こちらで開始版の全バイトを比較する。同じパスを別の時点の内容で持つ入力があるため、表の入力数は群をまたいだ一意パス数ではない。

| 環境 | 実行観測数 | 照合対象 | 差分 | コマンド終了値 |
|---|---|---|---|---|
| Windows | 13,590 | 13,586 | 0 | 0 |
| WSL Ubuntu | 13,590 | 13,586 | 0 | 0 |

各環境の `compat.stdout/.stderr`・`compat/failures.json` に結果がある。`summary.json` に内訳・除外した全キー・記録の SHA-256 を保存した。既存記録のハッシュは `b79831b797c478938c3eb132f3c8f286a4cf254e778cbde21176df1cdfdc6981`、追加記録は `735a040ac39f6c3d7c3705922dfe0b5a33e5a329cb562b23944bc1058ec1b4f3`。自己試験と今回用の基準の拡張はタスク 1.2 の対象とする。

### ヒープ・固定領域での試作

各開始版で `.kiro/specs/owned-string/prototype/main.cyt` をコンパイルし、その生成Cを実行した。操作列は同じ汎用関数 `run<A: alloc.Allocator>` から、容量0で作成 → `こんにちは、` を追加 → `😀` を追加 → `!` を追加 → 使用長までを借用して出力 → `defer` で解放。これをヒープ、128バイトの固定領域の順に行い、最後に固定領域を `finish` する。

期待値は元の文字列リテラルの UTF-8 バイト列から独立に求めた。1回23バイト、標準出力は `こんにちは、😀!こんにちは、😀!`（改行なし、46バイト）、終了値0、標準エラー空。両環境の全実行が一致した。

| 実行構成 | Windows | WSL Ubuntu |
|---|---|---|
| GCC C99 / C11 / C17 / C23 × O0 / O2 | 8構成成功 | 8構成成功 |
| Clang C99 / C11 / C17 / C23 × O0 / O2 | ucrt64・clang64 各8構成成功 | 8構成成功 |
| MSVC C11 / C17 × Od / O2 | 4構成成功 | 対象外 |

生成Cは `prototype.c`、各構成のコンパイルと実行の出力は `prototype-*.stdout/.stderr`、操作列と独立期待値は `prototype-summary.json` にある。試作の現行 `main.cyt` はヒープと出力関数を使う hosted の実行であり、新しい所有文字列の実装や freestanding での同一操作列の最終検証とは区別する。

### 再現手順

再実行時は既存の固定バイナリとログを上書きせず、`AI-Temp/work/` 以下に新しい一意フォルダーを作る。そこへ `t11/measure.py`・`t11/wsl-run.sh` をコピーし、次のアーカイブを `source-758979c.tar` として置く。

```powershell
git archive --format=tar --output=<新しいフォルダー>/source-758979c.tar 758979c42997a46e91f40262dbc8abe68c2ca2d9
& "$HOME/.local/bin/python3.exe" -u <新しいフォルダー>/measure.py
wsl.exe -d Ubuntu -- bash -lc 'bash <新しいフォルダーの/mnt/cパス>/wsl-run.sh'
```

`measure.py` は環境別にソースを展開し、環境取得、隔離ビルド、固定バイナリの保存とハッシュ、公開後比較、試作のC実行、サニタイザーの正負対照を直列に実行する。Windows ドライバーの最終終了値は0。WSL の測定は `MEASURE_COMPLETE` まで完了したが、実行中の `wsl-run.sh` を再現用の相対パスに書き換えたため、その後の外側 bash は `error reading input file: No data available` で終了値1になり、測定プロセスの最終終了値を保存する行には到達していない。この失敗は `wsl-launch.stderr/.exit` に保持した。測定された個々のコマンドの終了値は `commands.json` にあり、固定比較と試作の全構成は0。`validate-evidence.py` によるバイナリハッシュ・両環境の比較結果・44構成の出力・サニタイザーの正負対照の保存済み証拠の照合と `bash -n wsl-run.sh` は終了値0（`evidence-validation.log/.exit`・`.json`）。修正後のラッパーも別の小さなディレクトリで終了値0と7を返すダミー測定に適用し、両方を正しく保存・伝播した（`wrapper-controls.json`、確認スクリプトの終了値0）。測定一式は重複実行していない。リポジトリのソースコードは変更していないため、書式・Clippy・Rust試験・変更関数の複雑度測定は対象外。`tests/run_compact.ps1` はタスク 6.3 の単独実行で扱う。

## 1.2 今回の開始版で比較する入力と期待結果

作業対象は `spec/owned-string` の `dbafe1f3f52edc35b5b5006998a5aeddaed869b5`。編集前の staged・unstaged・untracked はすべて空。要件7.1・8.3・8.4、設計T6、タスク1.2の全箇条を対象とした。コンパイラの挙動は変えていないため、挙動変更の RED は対象外とする。比較器は固定記録の破損と独立実行の負対照で検証した。タスクのチェックと承認状態は変更していない。

証拠の基点は1.1と同じ作業フォルダーの `t12/`。以降の短いパスはここからの相対パスとする。初期期待値は1.1の `windows/cytlusc-start.exe`（SHA-256 `818a6e4a87304a2ec8b4981a564b0cf7b1bf53744a135bf8fefd5379e24859ba`）から一度だけ採取した。WSLの比較には1.1の `wsl-ubuntu/cytlusc-start`（`3a2527e4b51f29e6959098e122e343affc3b859a0be2a5043742ec329776be34`）を使い、実行前にハッシュを照合した（`wsl-binary-hash.log/.exit`、終了値0）。開始版のコミットはどちらも1.1に記録した `758979c42997a46e91f40262dbc8abe68c2ca2d9`。

### 固定物と入力の復元

`tests/owned_string/compat.py` は既存の `tests/allocator/compat.py` と `tests/str_operations/compat.py` を再利用する。既存2群の入力・データは変更しない。同じパスでも群ごとの元の内容から別々に復元する。既存2群には24キーの重複があり、11ファイルは内容も違うため、実行用のファイル集合を併合しない。今回の追加物は `start.json.gz`、その `start.sha256`、使い方を記した `README.md`。

| 群 | 入力数 | hosted / freestanding 観測数 | ヘッダーあり |
|---|---:|---:|---:|
| `frozen`（既存） | 1,191 | 2,382 | 319 |
| `allocator`（既存） | 5,604 | 11,208 | 512 |
| `owned`（今回） | 494 | 988 | 81 |
| 合計 | 7,289 | 14,578 | 912 |

入力数は群ごとの数で、全群で一意なパスの数ではない。全観測で終了値・標準出力・診断の全バイト・ヘッダーの有無と全バイトを照合する。生成Cの不在は標準出力が空であることとして比較する。診断の位置・件数・順序も含む。ヘッダーなしと空のヘッダーを区別する。

allocator の `--published` で除外した `missing.cyt`・`missing_unused.cyt` の4観測と、既存の `STD/007.cyt` で一部のC文字列だけを判定していた2観測も、元の各群の入力を開始版で実行し、今回の固定物の `overrides` に全バイトを保存した。今回の比較では除外せず、全14,578観測を照合する。

追加494入力の内訳は、既存の `collect` による今回の差分231入力、allocator試験の実際の生成入力227入力、明示した36入力。文書・埋め込みリテラル・`.cyt`・同名モジュールと型と関数・未配置例・直接渡し例を含む。各入力と依存、採取元、変更段階は圧縮JSON内の `files`・`origins`・`transitions` に保存した。

`format!` のリテラル断片だけを完成した生成例として扱わないため、既存 allocator 試験を一時コピーし、`sources()` が実際に受け取る入力と依存を採取した。26試験は成功（`exporter-run.log/.exit`、終了値0）、443回・内容で重複を除くと229種類。そのうち仮想名と絶対パスを使うライブラリ専用の2種類・4回はCLIの実ファイルとして復元せず、残る227種類を加えた。通常の同名ローカルモジュールの優先は別の固定例にもある。実行用の allocator 例では、設計例の容量差し替え・ヒープ版、ラッパーの連結、確保元不一致、バイト列、CLI拒否例、文書試験の解放削除とヒープ差し替えを明示展開した。

抽出は既存ライブラリで入力を得る作業で、期待結果の根拠にはしていない。期待結果はSHA固定の1.1開始バイナリだけから、上書きを拒否する外部の `freeze.py` で採取した（`capture.log/.exit`、終了値0）。`start.json.gz` の SHA-256 は `8bfd95b19b38120a52f2eb8be21d044e6c9b58dcdc81c29973612ac97f004160`。以後の測定から基準を書き直すCLIは設けていない。

### 変更段階と独立した変更後の判定

開始版では直接渡し8入力×2プロファイルの全16観測が、``expected `strview`, found `str` `` の型不一致1件だけで拒否された。リテラル、変数、戻り値、条件式、空、NULとUTF-8、元変数との可変参照併用、評価順を含む。同梱版公開の3入力×2プロファイルは、`string.cyt` の未配置診断1件のみ。構文や別の型エラーを混ぜていない（`preflight2.log/.exit`、30観測、終了値0）。最初の順序確認案では、開始版の完全式の可変参照競合を検出したため、基準採取前に独立したCの `mark` を使う入力へ直した。最初の失敗は `preflight.log/.exit`（終了値1）に保持した。

| 段階 | 変更を許す観測 | 変更後の判定 |
|---|---|---|
| `--through 1.2` | なし | 全記録の完全一致 |
| `--through 2.1` | 直接渡しの16観測のみ | 診断なしでC出力・ヘッダーなし。生成Cをビルドして長さ・値渡し・評価順を検査し、終了値0・出力なし |
| `--through 6.2` | 上記と同梱版公開の6観測 | 未使用importと未使用型は `owned/plain` の開始版Cに全バイト一致。使用例は固定領域の作成・追加・長さ・容量・添字・解放を実行して検査 |

2.1後から6.1までは `--through 2.1`、6.2以降は `--through 6.2` を使う。切替は群・入力・プロファイルごとの固定台帳だけで決まり、一覧にない差は許さない。既存名の例には変更段階を設けず、ローカル `string.cyt`・ローカル `alloc.cyt`、同名の `String` と関数の意味を全バイトで保つ。

直接渡しの固定例が調べるのは長さであり、渡したバイト列そのものの照合はタスク2.1の実行試験で行う。試験の判定自体も、直接渡し16構成は既存の `str` 値渡しで実行して成功を確認した。未使用import・型の4構成は通常のローカルの移動型を置き、`plain` と同じCになることを確認した（`oracle-source.log/.exit`・`oracle-source-summary.json`、終了値0）。これは assertion と既存の到達性の確認で、将来の直接渡しや同梱所有文字列の実装成功とは区別する。期待値は元ソースと独立したCの観測関数から決め、生成Cから期待値を作っていない。

### 両環境の固定比較と負対照

| 環境 | 比較観測数 | 差分 | 比較終了値 | 自己試験の負対照 | 自己試験終了値 |
|---|---:|---:|---:|---:|---:|
| Windows | 14,578 | 0 | 0 | 103,143 | 0 |
| WSL Ubuntu | 14,578 | 0 | 0 | 103,143 | 0 |

全記録に対する観測欠落・終了値変更・出力1バイト変更・ヘッダー有無の破壊に加え、余分な群と観測、段階外の変更、許可された観測とは別の入力の変更を検出した。段階外の自己試験は対象1件だけの差分で失敗することも検査し、他の遷移候補の失敗を誤って根拠にしない。独立実行 oracle に正常C、終了値7を返すC、余分な出力を出すCを通し、正常例だけを受理した。

全結果は `windows-compare/`・`wsl-compare/` の各 `*.observations.json`、全差分とバイナリハッシュは `summary.json`。標準出力と外側の終了値は `windows-compare.log/.exit`・`wsl-compare.log/.exit`、自己試験は `windows-self-test.log/.exit`・`wsl-self-test.log/.exit` とそれぞれの `self-test.json`・`oracle-controls/` にある。`wsl-run.sh` は比較と自己試験を直列に実行し、`wsl-launch.exit` は0。親側でも比較器とは別の実装で、両環境の全14,578記録と912ヘッダーを独立に照合し、全一致を確認した。

再現は `tests/owned_string/README.md` のコマンドで、必ず未作成の作業先を渡す。今回の実行は Windows で `~/.local/bin/python3.exe -X utf8 -u tests/owned_string/compat.py <t11/windows/cytlusc-start.exe> --through 1.2 --scratch <t12/windows-compare>`、続いて `--self-test --scratch <t12/windows-self-test>`。WSL は `wsl.exe -d Ubuntu -- bash -lc 'bash <t12の/mnt/cパス>/wsl-run.sh'` を実行した。両環境の基準は同じ固定物であり、環境別の観測から書き戻していない。

### 共通検証と制限

コンパイラのRustコードは変更していない。親担当の共通検証は同じ `dbafe1f` を対象とし、公開作業ツリーで `cargo fmt --check` と `cargo clippy --all-targets -- -D warnings` が終了値0。`cargo test` は既存の `move_types` の2試験で `.txt` 上書きが拒否され終了値101。当該時刻のNorton記録はなく、原因は確定していない。

同じコミットの `git archive` を別の作業先に展開した `rust12-clean/` の `cargo test --locked --no-fail-fast` は、この2試験を含む3,693試験が成功し、別のPython起動2試験が失敗して終了値101。実在するPythonのディレクトリをPATHの先頭にした同じ試験バイナリの該当2試験は2/2成功、終了値0。単一実行で全試験が成功したとはせず、作業ツリーの書き込み拒否が直ったとも扱わない。コマンド・対象版・終了値・失敗名・ログハッシュは `../rust12/summary.json`、全ログは `../rust12/` と `../rust12-clean/` にある。

変更した比較器は `cccc` 1.8.0 の `--no-cache --table` とJSONで確認し、両方終了値0、1ファイル11関数、解析エラー0。最大の認知的複雑度は `stage_controls` の14（循環9）、最大の循環的複雑度は `main` の10（認知10）。ログは `../cccc12-final/`。UTF-8・LF、変更範囲と参照先も確認した。`tests/run_compact.ps1` と機能全体のC構成・サニタイザーの検証は、このタスクの開始基準の検証とは別にタスク6.3で扱う。

## 2.1 値渡しの `strview` 仮引数（2026-12-25）

タスク開始版は `ee5b2a3`。要件 7.1〜7.4・8.3 と設計 StrViewCoercion の対象を確認した。ログは 1.1 の `t11/` と同じ親フォルダーの `t21/`、`q21/` に置いた。比較の開始版は引き続き `758979c`。

- 実装前の `cargo test --test owned_string_coercion -- --nocapture` は4試験失敗（`t21/red.log`、終了値101）。最初の修正後も、文書例の `byte_count(make())` が通常の引数検査を通らず、型不一致になった（`call-chain-red.log`、終了値101）。単一引数の列を反復処理する経路にも同じ変換を適用した。
- 最終版は専用6試験が成功（`green-final.log`、終了値0）。両プロファイルでリテラル、変数、関数戻り値、条件式、メソッド、汎用関数を検査した。独立した配列で NUL・結合文字・4バイト文字を含む11バイトを照合し、副作用の記録が1234になること、可変参照と同じ変数を前後どちらの順で渡しても元の値を読めることを確かめた。C11・O2 の GCC と Clang で合計8回実行した。保存・返却・型引数化・逆変換・明示参照・完全式の競合の診断も照合した。
- 文書から抽出した3例を GCC・Clang で実行し、拒否例1件の診断も一致した（`docs-final.stdout`、終了値0）。`str-operations` 要件5.1からの受理範囲の拡張は言語仕様に明記した。従来の禁止事項は維持した。
- Windows デバッグ版 CLI では、通常の `str` の呼び出しを128段重ねた対照が開始版・変更後ともスタック超過で終了した（`{start,current}-deep-str.*`、終了値3221225725）。変更後の `strview` 渡しでも同じ制限を観測した。32段での通常の `str` の生成 C は開始版と全バイト一致した。専用試験では128段をライブラリで生成し、32段は CLI の末尾改行を含めてライブラリ出力と照合した上で C を実行した。CLI の128段の問題は未解消。

`cccc` 1.8.0 の `--no-cache --table` と JSON は全て終了値0、解析エラー0。既存2ファイルは628→629関数、新規試験1ファイルは12関数（`baseline-cccc21/`、`after-cccc21/`、`new-cccc21/`）。認知的／循環的複雑度は `type_argument` が25/19→27/20、`type_direct_value_call_chain` が15/13のまま、追加した `coerce_strview_value_argument` が2/3。文書試験の `examples` は4/5、`main` は14/11のまま。新規試験の最大は `direct_strview_preserves_all_bytes_order_and_value_passing` の12/6。

タスク開始版の `git archive` へ変更4ファイルをそのまま重ねた別の作業先で、Windows の `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,701件）、両 OS の `cargo build --locked --bin cytlusc` と `python3 tests/owned_string/compat.py <compiler> --through 2.1 --scratch <新規フォルダー>` がすべて終了値0。1.2 で作業ツリーに起きた書き込み拒否の原因は未確定のまま。比較器とは別に各 OS の全14,578観測の一致を確認し、開始版との差は事前指定した8入力×2プロファイルの拒否から受理への変更だけだった。追加で汎用関数の推論・型指定、フィールド、条件式と汎用関数を組み合わせた4入力×2プロファイルも CLI で生成できた（`q21/extra/`、C 実行は対象外）。

対象ファイルとハッシュは `q21/manifest.json`、コマンド・終了値・ログのハッシュ・両 OS のコンパイラのハッシュは `q21/results.json`、完全な出力は同階層の `*.log` と `cmp/`・`wsl-cmp/`、差分の一覧は `transition-deltas.json` にある。所有文字列の移動と型境界（要件7.4の残り）は3.5で確認する。

## 2.2 試験用の同梱モジュール（2026-12-25）

タスク開始版は `0c201b0`。要件 1.7・8.1・8.3・8.4 のうち ModuleInput の範囲を確認した。ログの基点は 1.1 の `t11/` と同じ親フォルダー。

- 実装前の `cargo test --lib modules::owned_string_tests -- --nocapture` は1件実行し、`string.cyt` が見つからず位置7..13で失敗した（`t22/red.log`、終了値101）。初回のセットアップで0件だった実行は根拠から外した。途中で試験に使った `alloc.fixed(0)` は既存の規則が禁止するため、固定領域を1バイトに直した（`green-fixture-zero-capacity.log`）。所有文字列の初期容量0とは別の条件である。
- 同じコマンドで専用8試験が成功（`t22/green.log`、終了値0）。両プロファイルで試験宣言を読み込んで C を生成した。通常の経路で未配置時の拒否が続き、ローカル版を優先し、存在確認と読み込みの失敗で文言・位置・件数が変わらない。利用者の `alloc` と同梱の `alloc` を同時に読み込み、同梱の `string` はローカルの存在確認をせずに同梱版を参照した。
- `SourceMap` に内部のモジュール ID を記録した。既存の再解析処理がこれを引き継ぐため `iterator_syntax.rs` の変更は不要だった。反復構文で読み込みが2回以上起きることと各回の由来を確認した。表示パスを `<cytlus:string>` にした利用者モジュールには同梱版の ID が付かない。試験用の入口は `#[cfg(test)]` と `pub(crate)` に限定した。

`cccc` 1.8.0 の `--no-cache --table` と JSON は全て終了値0、解析エラー0。既存2ファイルは132→135関数、新規試験1ファイルは18関数（`baseline-cccc22/`、`after-cccc22/`、`new-cccc22/`）。認知的／循環的複雑度は `load_import` が2/8→5/12、`start_file` が10/13→11/15、`read_module_source` が8/13→8/14、`load_provisional_iterators_with_check` は3/4のまま。初期化と残りの入口は0/1、新しい `resolve_with_test_string` は0/1、追加試験の最大は `bundled_string_lookup_and_read_errors_preserve_diagnostics` の3/3。

タスク開始版の `git archive` に変更ファイルを重ね、Windows で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,709件）を実行した。Windows と WSL Ubuntu で `cargo build --locked --bin cytlusc` と `python3 tests/owned_string/compat.py <compiler> --through 2.1 --scratch <新規フォルダー>` を実行し、すべて終了値0。両環境の14,578観測を独立に突き合わせたところ全件一致し、開始版 `758979c` との差は指定済みの16件だけだった。対象・コマンド・終了値・ハッシュは `q22/manifest.json` と `q22/results.json`、ログ・全観測・差分一覧は同階層の `*.log`、`cmp/`、`wsl-cmp/`、`transition-deltas.json` にある。 さらに2.1の全観測ファイルと比較し、両環境とも3群全てがバイト単位で一致した（`q22/match-q21.json`）。

## 2.3 公開前の生成 C 実行試験（2026-12-25）

タスク開始版は `ab01ab5`。要件 1.4・5.4・6.1・8.1 を確認するための試験基盤（T2・T5・T6）を、固定領域の正常例と動的な範囲外添字で検証した。所有文字列そのものの実行は3.1以降で扱う。以下のログは 1.1 の `t11/` と同じ親フォルダーにある。

- 初めに停止を単なる異常終了とみなす判定を新しい評価器で試した。終了値2、印なしの98、時間切れ、起動失敗を見逃すため自己試験が失敗した（`t23/red.log`、終了値1）。また、初回の入力は `match` 式の腕にブロックを置けず拒否されたため、処理を関数に移した。既存の allocator の試験は変更していない。
- 試験専用の宣言と `tests/owned_string/runtime/entry.cyt` から生成した C に独立のドライバーをリンクした。4バイトの固定領域に A〜D を入れ、添字2を読み、解放と終了処理後に同じプロセスで添字0の操作を繰り返す。両プロファイルで出力は末尾空白を含む `4 67 9 4 65 9 `、終了値7。添字4では `4 ` の直後に停止し、hosted の SIGABRT は標準エラー `hosted-abort` と終了値98、freestanding のハンドラーは `freestanding-handler` と終了値99で区別できた。
- 期待値の改変、観測の欠落・追加、プロファイルや試験例の丸ごとの欠落、起動失敗、時間切れなどの負対照を検査した。Python の最適化モードの自己試験は成功し、存在しない CLI や C コンパイラ、使用済みの出力先は失敗した（`t23/optimized-self-test.log`、`cli-failure-refactor.log`、`bad-compiler.log`、`reuse-output.log`）。公開後の CLI とライブラリは同じ入力を使えるようにした。通常経路での受理の確認は6.2で行う。

`cccc` 1.8.0 の `--no-cache --table` と JSON は全て終了値0、解析エラー0。既存1ファイルは変更前後とも18関数、新規 Rust・Python・C の3ファイルは28関数（`baseline-cccc23/`、`after-cccc23/`、`new-cccc23/`）。認知的／循環的複雑度は Rust の追加試験が4/5、C の `main` が6/6。Python の CLI 変換、構成選択、試験実行と報告を分けた結果、`main` は2/3、`compiler_configurations` は16/10、`validate` は15/11。Cytlus の試験入力は計測対象外。

Windows と WSL Ubuntu の `cargo test --lib modules::owned_string_tests -- --nocapture` は各9件成功（`t23/green-refactor.log`、`q23/runtime-ubuntu.log`、終了値0）。両 OS でそれぞれ GCC・Clang の C99 × O0/O2 × 2プロファイルを8回ビルドし、正常例と範囲外の計16回を実行した。両方とも13件の負対照を検出した。全試験時の Windows と WSL の実測を独立の期待値で再照合した。観測ファイルのハッシュと保存先は `q23/runtime-audit.json`。通常の CLI を使った未公開時の実行も `entry.cyt` の1行8列で `string.cyt` 未配置の診断を出し終了値1となった（`q23/cli-unpublished/`）。

タスク開始版の `git archive` に変更ファイルを重ね、Windows で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,710件）を実行した。Windows と WSL Ubuntu で `cargo build --locked --bin cytlusc` と `python3 tests/owned_string/compat.py <compiler> --through 2.1 --scratch <新規フォルダー>` を実行し、すべて終了値0。両環境の14,578観測を独立に突き合わせたところ全件一致し、開始版 `758979c` との差は指定済みの16件だけだった。対象・コマンド・終了値・ハッシュは `q23/manifest.json` と `q23/results.json`、ログ・全観測・差分一覧は同階層の `*.log`、`cmp/`、`wsl-cmp/`、`transition-deltas.json` にある。 2.1からも全観測ファイルが変わっていない（`q23/match-q21.json`）。

## 3.1 所有文字列の作成・消去・解放（2026-12-25）

タスク開始版は `15177de`。要件 1.1〜1.5・1.7・5.3・5.4・6.1・8.1 のうち作成・消去・解放を確認した。以下のログは 1.1 の `t11/` と同じ親フォルダーにある。

- 実装前の専用試験は同梱ソースが未配置で失敗した（`t31/red.*`、終了値101）。実装後の負対照では、短い領域を検出する条件の削除、消去時の長さを1に変更、容量0の解放を省略、の3件を個別に試した。いずれも生成 C の実行結果の差で試験が失敗した（`mutation-{short-guard,clear,zero-free}.*`、各終了値101）。各変更を戻した。消去を空の関数にするだけでは C の未使用引数の警告で失敗したため、長さを1にする対照を採用した。
- 実際の `src/stdlib/string.cyt` の末尾に試験時だけ内容を設定・観測する関数を加え、`String` の外から表現を読み書きせずに検査した。長さ0・容量4から NUL を含む3バイトを入れ、消去後は長さ0・容量4、再利用後は1バイトを読めた。解放後に同じ4バイトの領域を再び確保できた。実際の `push` を通じた追加は3.3で扱う。
- 固定領域の9例は両プロファイル、ヒープを含む9例は hosted のみで実行した。通常・ラッパー経由の操作、空きのない固定領域での容量0、確保失敗、負の容量、要求より短い領域、生存数上限、容量0を含む異なる確保元への解放を区別した。固定領域の生存数上限は試験時に直接設定した。対象環境の上限は `SIZE_MAX` を `UINT32_MAX` に置き換えた模擬試験であり、32ビット実機の結果ではない。4,294,967,296バイトは確保関数を呼ばずに失敗し、4,294,967,295バイトは1回呼んで試験用の失敗を返した。
- `lifecycle` は内部観測用の関数を含むため、`--generated` だけで実行する。公開後の CLI と共用する `runtime` も引き続き検査した。プロファイルの選択は試験ドライバーに明示し、C コンパイラの既定値から推定しない。

`cccc` 1.8.0 の `--no-cache --table` と JSON は全て終了値0、解析エラー0。既存2ファイルは24→26関数、新規 C 3ファイルは8関数（`baseline-cccc31/`、`after-cccc31/`、`new-cccc31/`）。認知的／循環的複雑度は Rust の既存試験が4/5→0/1、追加試験が0/1、共通の `run_fixture` が11/9。Python の `input_directory` が4/4→6/6、`run_matrix` はプロファイル固有の試験と計測用 C の結合が加わり10/7→26/11。C のドライバーの `main` は11/8、`owned_malloc` は1/2。`preamble.c` は宣言とマクロのみ。Cytlus ソースは計測対象外。

Windows と WSL Ubuntu の `cargo test --lib modules::owned_string_tests -- --nocapture` は各10件成功した（`t31/green.*`、`q31/runtime-ubuntu.*`、終了値0）。GCC・Clang の C99 × O0/O2 で両 OS とも各108実行、同じ生成 C を MSVC x64 の C11・C17 × Od/O2 でも108実行した。3組それぞれ13件の負対照を検出し、全324実行の終了値と出力を入力から独立に算出した値で再照合した（`q31/lifecycle-audit.json`、`q31/msvc-life/`）。2.3の試験も両 OS とも各16実行・13件の負対照が成功した（`q31/runtime-audit.json`）。

タスク開始版の `git archive` に変更ファイルを重ね、Windows で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,711件）を実行した。Windows と WSL Ubuntu で `cargo build --locked --bin cytlusc` と `python3 tests/owned_string/compat.py <compiler> --through 2.1 --scratch <新規フォルダー>` を実行し、すべて終了値0。両環境の14,578観測を独立に突き合わせたところ全件一致し、開始版 `758979c` との差は指定済みの16件だけだった。対象・コマンド・終了値・ハッシュは `q31/manifest.json` と `q31/results.json`、ログ・全観測・差分一覧は同階層の `*.log`、`cmp/`、`wsl-cmp/`、`transition-deltas.json` にある。 2.1の全観測と一致した（`q31/match-q21.json`）。

## 3.2 現在の長さを基準にした容量の予約（2026-12-25）

タスク開始版は `9fd46d2`。要件 2.3・2.4・2.6〜2.9・5.4・6.1 のうち予約操作を検証した。ログは 1.1 の `t11/` と同じ親フォルダーにある。

- 実装前の専用試験は `reserve` 未定義で失敗した（`t32/red.*`、終了値101）。最初の実行では上限試験の5例が不一致だった（`green-1.*`）。巨大な要求を受けて32バイトだけ返す試験用の確保関数が初期化に必要な領域を用意できず3例が異常終了した。また、実行時変数でプリプロセッサの上限判定を切り替えようとし、既存の領域の伸長に使われる `realloc` の失敗を設定していなかった。この試験方法は廃止した。
- 最終版では倍増の計算を本体と共有する非公開関数 `reserve_target` で観測した。巨大な領域は確保しない。別の試験では `SIZE_MAX` をコンパイル時に `UINT32_MAX` とし、初回の確保後に `malloc` と `realloc` の失敗を設定した。4,294,967,296バイトへの伸長では再確保を呼ばず、4,294,967,295バイトへの伸長では1回呼んだ。どちらも失敗を返し、元の4バイトと容量10を維持した。32ビット上限は模擬である。
- 同長の照合を依頼した際に、ラッパーが容量10を既存長4まで縮めて `Err` を返すケースを追加した。必要量10に足りないのに予約成功を返す不具合を両プロファイルで再現した（`boundary-red-2.*`、終了値101）。同長の照合後にも必要量を再確認し、不足時に停止するよう修正した。
- 長さ4・容量10で増分0と6は容量10の照合だけ、増分7は20を試し、失敗したときだけ11で再試行した。必要量20が失敗した場合には20を繰り返さない。負、和が `i64` 上限ちょうどと上限超過、確保元の不一致、各試行での短い領域の返却を区別した。通常の確保失敗後に長さ・容量・内容を維持し、再利用・解放できた。
- `cargo test --lib modules::owned_string_tests -- --nocapture` は Windows で11件成功（`t32/green.*`、終了値0）。GCC・Clang × C99/C11/C17/C23 × O0/O2 の16構成で、48例・プロファイル別82件を計1,312回実行し、13件の負対照も検出した（`t32/direct-matrix.command.json`、`direct-matrix/`、終了値0）。最終版の LF 統一により当時の試験入力とは改行1か所が異なる。最終版からの生成 C、ドライバー、計測コード、固定期待値は全てバイト単位で一致し、1,312件の結果も入力から計算した値で再照合した（`q32/direct-matrix-audit.json`）。

`cccc` 1.8.0 の `--no-cache --table` と JSON は全て終了値0、解析エラー0。既存2ファイルは26→27関数、新規 C 3ファイルは8関数（`baseline-cccc32/`、`after-cccc32/`、`new-cccc32/`）。認知的／循環的複雑度は追加 Rust 試験が0/1、Python の `input_directory` は6/6、`options` は0/1のまま。C ドライバーの `main` は11/8、`owned_malloc` と `owned_realloc` は各1/2。`preamble.c` は宣言とマクロのみ。Cytlus ソースは計測対象外。

最終版の Windows と WSL Ubuntu の専用試験は各11件成功した（Windows の全 Rust 試験、`q32/runtime-ubuntu.*`）。GCC・Clang の C99 × O0/O2 は両 OS とも各328実行、MSVC x64 の C11・C17 × Od/O2 は328実行。各13件の負対照と全実行結果を確認した（`q32/reserve-audit.json`、`q32/msvc-reserve/`）。Windows の C99 は上記16構成と重複する。

タスク開始版の `git archive` に変更ファイルを重ね、Windows で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,712件）を実行した。Windows と WSL Ubuntu で `cargo build --locked --bin cytlusc` と `python3 tests/owned_string/compat.py <compiler> --through 2.1 --scratch <新規フォルダー>` を実行し、すべて終了値0。両環境の14,578観測を独立に突き合わせたところ全件一致し、開始版 `758979c` との差は指定済みの16件だけだった。対象・コマンド・終了値・ハッシュは `q32/manifest.json` と `q32/results.json`、ログ・全観測・差分一覧は同階層の `*.log`、`cmp/`、`wsl-cmp/`、`transition-deltas.json` にある。 2.1の全観測と一致した（`q32/match-q21.json`）。

## 3.3 文字列と1文字の追加（2026-12-25）

タスク開始版は `86422e1`。要件 2.1〜2.7・2.11・5.1・5.3・6.1 のうち `push` と `push_char` を検証した。所有文字列からの追加は 4.3 で検証する。ログは 1.1 の `t11/` と同じ親フォルダーにある。

- 実装前は `push` と `push_char` が未定義で失敗した（`t33/red2.log`、終了値101）。実装後の初回は確保元の違う固定領域を渡す4例で、試験側の記録条件から要求容量が漏れた（`green1.log`、終了値101）。繰り返し追加の2例だけ記録を省くように直した。期待値と同梱本体はそのままで `cargo test --lib modules::owned_string_tests -- --nocapture` が12件成功した（`green2.log`、終了値0）。
- 空、ASCII、NUL、結合文字、リテラル・通常の文字列・借用した部分文字列と、U+0000・007F・0080・07FF・0800・FFFF・10000・10FFFF の UTF-8 を照合した。24バイトの固定領域では長さ18から36への伸長に失敗後、22に伸ばして4バイトを追記した。続く2バイトで同様に44から24へ切り替えた。25バイト目は文字と文字列のどちらも失敗し、長さ・容量・内容を維持した。消去後も容量24で再使用でき、解放後に24バイトを再確保できた。
- 長さ4・容量10で増分6を予約した場合と、増分16を予約して容量20に伸ばした場合で、空追加を含めて予約分を使い切るまで同長の照合だけだった。容量0からの ASCII 1,024回追加は各操作とも伸長11回、同長照合1,013回、失敗0回。確保元の異なる場合は空追加や余裕のある追加でも停止し、同じ確保元を包み直すと成功した。
- GCC・Clang × C99/C11/C17/C23 × O0/O2 の16構成でプロファイル別35件を計560回実行し、13件の負対照を検出した。独立に入力から計算したバイト列・要求容量・終了値・停止経路と全件一致した（`t33/commands.txt`、`t33/direct-matrix/`、`q33/direct-matrix-audit.json`）。試験用観測を含む入力は通常 CLI の試験経路で拒否された。

`cccc` 1.8.0 の `--no-cache --table` と JSON は全て終了値0、解析エラー0。既存2ファイルは27→28関数、新規 C 1ファイルは4関数（`baseline-cccc33/`、`after-cccc33/`、`new-cccc33/`）。認知的／循環的複雑度は Rust の追加試験が0/1、Python の `options` は0/1のまま、C ドライバーの `main` は11/8。Cytlus ソースは計測対象外。

最終版の専用試験は Windows と WSL Ubuntu で各12件成功した（Windows の全 Rust 試験、`q33/runtime-ubuntu.*`）。GCC・Clang の C99 × O0/O2 は両 OS とも各140実行、MSVC x64 の C11・C17 × Od/O2 は140実行。各13件の負対照を検出し、全実行結果を照合した（`q33/append-audit.json`、`q33/msvc-append/`）。Windows の C99 は上記16構成と重複する。

タスク開始版の `git archive` に変更ファイルを重ね、Windows で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,713件）を実行した。Windows と WSL Ubuntu で `cargo build --locked --bin cytlusc` と `python3 tests/owned_string/compat.py <compiler> --through 2.1 --scratch <新規フォルダー>` を実行し、すべて終了値0。両環境の14,578観測を独立に突き合わせたところ全件一致し、開始版 `758979c` との差は指定済みの16件だけだった。対象・コマンド・終了値・ハッシュは `q33/manifest.json` と `q33/results.json`、ログ・全観測・差分一覧は同階層の `*.log`、`cmp/`、`wsl-cmp/`、`transition-deltas.json` にある。 2.1の全観測と一致した（`q33/match-q21.json`）。

## 3.4 同梱宣言の照合と内部表現の保護（2026-12-25）

タスク開始版は `2d251ed`。要件 1.1・1.5・1.7・5.1・5.2・8.4 のうち宣言と内部表現を検証した。ログは 1.1 の `t11/` と同じ親フォルダーにある。

- 変更前は未使用関数の `s.len` への代入で C を生成できた。移動属性を外した同梱宣言では利用側の未定義関数が先に報告された（`t34/red.log`、2件失敗、終了値101）。
- `StringBindings` は同梱元と型の識別子、移動属性、`alloc.Block` と `i64` のフィールド、公開6操作を照合する。汎用宣言は型引数と境界を、具体化した呼び出しは登録後の署名を確認する。実際の型情報・由来と6操作の戻り値、汎用5操作の引数・戻り値・型引数を変えた場合の拒否を検証した（`cargo test --lib semantic::owned_string -- --nocapture`、2件成功、`t34/direct-final.*`）。
- モジュール外での直接構築、パターン分解、内部領域へのアクセス、長さの代入・複合代入・共有参照・可変参照の診断を文言・位置・件数・順序で照合した。別名、型引数、結果の中身、無名関数、未使用関数も対象にした。同名の利用者型、所有文字列を包む構造体の分解、同梱内の観測は受理した。`cargo test --lib modules::owned_string_tests -- --nocapture` は19件成功した（`t34/owned-tests-final.*`、`runtime-final/`）。従来の試験用宣言だけでは実際の同梱契約を満たさないため、本体に試験用コードを追記する形に移し、実行試験の README も更新した。
- 独立の検査では型・属性・フィールド・引数や戻り値・型制約の不整合、各操作の欠落・非公開・重複など41通りを、読み込みのみと6操作の利用、両プロファイルで試した。164件すべてで `import string;` の `string` に `internal error: inconsistent bundled string declarations` の1件だけを返し、C は生成しなかった。正しい宣言と引数名を変えた対照は計8件とも生成できた。同一入力の別コピーに検査用 Rust モジュールを加えて実行した（`q34p/manifest.json`、`extra-34.rs`、`extra-q34p/{command.txt,test.log,test.exit}`、終了値0）。

`cccc` 1.8.0 の `--no-cache --table` と JSON は全て終了値0、解析エラー0。既存 Rust 12ファイルは1,963→1,964関数、新規2ファイルは37関数。Cytlus ソースは計測対象外（`baseline-cccc34/`、`after-cccc34/`、`new-cccc34/`）。認知的／循環的複雑度は `analyze_prepared_pipeline` 13/11→14/12、`analyze_generic_semantics` 11/8→13/11、`check_instances_with_context` 30/21→36/24、`resolve_traits` 6/5→9/7、`type_member_of` 21/17→23/19、`reference_place` 12/13→13/14、`report_unassignable_projection` 4/4→5/5。新規の `StringBindings::resolve` は2/2、`resolve_type` は4/11、`resolve_operation` は15/16、`signature` は1/7、`valid_instance` は0/1。

最終版の `cargo test --locked --lib owned_string -- --nocapture` は WSL Ubuntu で21件成功した（`q34/runtime-ubuntu.*`）。Windows と WSL Ubuntu の C99 実行結果を 3.3 と照合し、各 OS とも4グループの計592件（16・108・328・140件）で終了値・標準出力・標準エラーが一致した（`q34/runtime-vs-q33.json`）。実際の本体に切り替えた `runtime` の生成 C は一時変数の番号を初出順に正規化すると一致し、ほかの3グループはバイト単位で一致した。

タスク開始版の `git archive` に変更ファイルを重ね、Windows で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,722件）を実行した。Windows と WSL Ubuntu で `cargo build --locked --bin cytlusc` と `python3 tests/owned_string/compat.py <compiler> --through 2.1 --scratch <新規フォルダー>` を実行し、すべて終了値0。両環境の14,578観測を独立に突き合わせたところ全件一致し、開始版 `758979c` との差は指定済みの16件だけだった。対象・コマンド・終了値・ハッシュは `q34/manifest.json` と `q34/results.json`、ログ・全観測・差分一覧は同階層の `*.log`、`cmp/`、`wsl-cmp/`、`transition-deltas.json` にある。 2.1の全観測と一致した（`q34/match-q21.json`）。

## 3.5 所有の移動と既存の型規則（2026-12-25）

タスク開始版は `5294a91`。要件 1.6・1.7・5.2・5.5・7.4 のうち移動、後始末、型の制約を検証した。既存の規則で成立し、変更は試験とその実行手順に限る。ログは 1.1 の `t11/` と同じ親フォルダーにある。

- 同梱の宣言から得たサイズ下限は `String` が26バイト、`i64` を併せ持つ構造体とそれを包む構造体が各34バイトだった。タプルとその配列でも下限、移動規則、配列への格納禁止、サイズ上限超過の判定を検証した。これらの下限は対象環境の `sizeof` の実測値とは区別する。
- 汎用関数を通した移動後の使用、二重解放、解放後の変更、外側の構造体を移動した後の使用を拒否した。直接の型と入れ子の型で配列要素、C との入出力、`Copy`・`Eq`・`Ord` を拒否した。不変束縛と共有参照からの追加・予約・消去は拒否し、可変参照からは受理した。解放しないことだけでは拒否しなかった。両プロファイルで診断の文言・位置・件数・順序を照合した。
- 戻り式を `Ok(keep(s))` とした初期入力では、`errdefer` に保護された値の間接的な移動を拒否した（`t35/direct-3.log`）。既存の [結果型の後始末の規則](../result-errdefer/requirements.md) に沿って `Ok(s)` で値を返し、呼び出し側で単体と入れ子の値をそれぞれ汎用関数に渡した。成功時は内容 `A\0B` を保ち、明示的な失敗時には `errdefer`、通常の成功と予約失敗の伝播時には `defer` が解放した。どの経路でも4バイトを再確保して解放できた。
- `cargo test --lib owned_string -- --nocapture` は Windows で29件成功（`t35/final.*`）。`--cc "gcc -std=c11 -O2"` で12実行と負対照、`--self-test-only` でプロセスの負対照を確認し、試験専用の内部観測に対する `--compiler` は実行前に拒否した（`t35/explicit-cc.*`、`self-test-only.*`、`cli-refusal.*`、終了値は順に0・0・1）。

`cccc` 1.8.0 の `--no-cache --table` と JSON は全て終了値0、解析エラー0。既存5ファイル83→87関数、新規2ファイル13関数、Cytlus は計測対象外（`baseline-cccc35/`、`after-cccc35/`、`new-cccc35/`）。認知的／循環的複雑度は `with_globals`・`compile`・`options` が0/1のまま、サイズと移動の試験が1/2、実行試験の入口は0/1、可変性と組み込み境界の各試験は3/3、C ドライバーの `main` は5/5。

WSL Ubuntu の `cargo test --locked --lib owned_string -- --nocapture` も29件成功した（`q35/runtime-ubuntu.*`）。所有権の実行試験6例 × 2プロファイルを Windows・WSL Ubuntu の GCC/Clang C99 × O0/O2、MSVC x64 C11/C17 × Od/O2 で各48回実行した。各13件の負対照を検出し、全144実行の出力・終了値を入力と後始末の規則から独立に計算して照合した（`q35/ownership-audit.json`、`msvc-ownership/`）。既存4グループは両 OS とも3.4と生成 C が同一で、各592実行の結果も一致した（`q35/runtime-vs-q34.json`）。

タスク開始版の `git archive` に変更ファイルを重ね、Windows で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,730件）を実行した。Windows と WSL Ubuntu で `cargo build --locked --bin cytlusc` と `python3 tests/owned_string/compat.py <compiler> --through 2.1 --scratch <新規フォルダー>` を実行し、すべて終了値0。両環境の14,578観測を独立に突き合わせたところ全件一致し、開始版 `758979c` との差は指定済みの16件だけだった。対象・コマンド・終了値・ハッシュは `q35/manifest.json` と `q35/results.json`、ログ・全観測・差分一覧は同階層の `*.log`、`cmp/`、`wsl-cmp/`、`transition-deltas.json` にある。 2.1の全観測と一致した（`q35/match-q21.json`）。

## 4.1 長さと容量の読み取り（2026-12-25）

タスク開始版は `83aa423`。要件 1.6・3.3・3.4・3.9・5.2・5.3 のうち長さと容量の読み出しを検証した。ログは 1.1 の `t11/` と同じ親フォルダーにある。

- 実装前は容量を読み出せず、一時値の長さを読み出せた（`t41/red.*`、終了値101）。移動後の読み取りはアクセス式全体を指す既存の診断位置に合わせた。変数・フィールド・共有参照・可変参照からの読み取りを受理し、一時値と一時構造体のフィールド、直接代入・複合代入・共有参照と可変参照の取得を拒否した。利用者の同名フィールドの更新と参照は受理した。
- 本体と位置の組ごとに記録した長さと容量の読み出しを、構文木と解決済みの型から復元した計画と生成前に照合する。11通りの欠落・重複・型や本体の取り違えを両プロファイルで検出し、汎用関数の具体化2件とその無名関数2件の独立した記録を確認した。生成時は容量だけに実フィールド2段分の名前を組み立て、長さと従来のメンバー名には借用を使う。
- `aggregate_type` から容量の判定を外すと、拒否すべき入力で C が生成されて所有検査の試験が失敗した（`t41/aggregate-mutation.{json,log}`、終了値101、復元済み）。最終版は `cargo test --lib owned_string -- --nocapture` で38件成功（`t41/green.*`）。実行試験の初回はフィールドからの直接移動を既存規則が拒否したので、外側を分解してから解放する入力に直した。
- 独立の検査で、同じ式の後の引数に `&mut` を渡して消去する例を当初受理と想定したが、[同じ場所を参照するとき](../../../docs/LANGUAGE_SPEC.md#同じ場所を参照するとき) の規則により拒否が正しいと確認した（`extra-q41p/test.log`）。両プロファイルで読み取り2か所の競合診断を照合し、消去前に値を保存する例と後の引数で所有を渡して解放する例を実行した。GCC・Clang の C99 × O0/O2 × 2プロファイルの8実行で、消去前は長さ4・容量5、消去後は長さ0、解放前は長さ6・容量10を取得し、16バイトを再確保できた。変数とフィールドで各読み出しの後の二重解放・解放後の使用を個別に拒否した（`q41x/manifest.json`、`extra-41.rs`、`caller-41.{py,c}`、`extra-q41x/{test.log,test.exit,caller-results.json}`）。

`cccc` 1.8.0 の `--no-cache --table` と JSON は全て終了値0、解析エラー0。既存12ファイル2,243→2,243関数、新規6ファイル48関数、Cytlus は計測対象外（`baseline-cccc41/`、`after-cccc41/`、`new-cccc41/`）。認知的／循環的複雑度は `type_member_of` 23/19→30/24、`aggregate_type` 11/15→13/17、`member_name` 5/5→6/6。新規の `record_access` は5/4、`check_string_plans` は9/6、`planned_string_access` は3/5、`owned_string_member` は1/3、計画の破壊試験は6/14、C ドライバーの `main` は5/5。

WSL Ubuntu の `cargo test --locked --lib owned_string -- --nocapture` も38件成功した（`q41/runtime-ubuntu.*`）。作成・追加・消去・再使用の各時点で長さと容量は 0/4、4/4、7/8、0/8、2/8 になった。Windows・WSL Ubuntu の GCC/Clang C99 × O0/O2 と MSVC x64 C11/C17 × Od/O2 で各16実行と13件の負対照を確認し、出力・停止経路・終了値を独立に再照合した（`q41/access-audit.json`、`msvc-access/`）。既存5グループの生成 C と各 OS の640実行の観測は3.5と一致した（`q41/runtime-vs-q35.json`）。

タスク開始版の `git archive` に変更ファイルを重ね、Windows で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,739件）を実行した。Windows と WSL Ubuntu で `cargo build --locked --bin cytlusc` と `python3 tests/owned_string/compat.py <compiler> --through 2.1 --scratch <新規フォルダー>` を実行し、すべて終了値0。両環境の14,578観測を独立に突き合わせたところ全件一致し、開始版 `758979c` との差は指定済みの16件だけだった。対象・コマンド・終了値・ハッシュは `q41/manifest.json` と `q41/results.json`、ログ・全観測・差分一覧は同階層の `*.log`、`cmp/`、`wsl-cmp/`、`transition-deltas.json` にある。 2.1の全観測と一致した（`q41/match-q21.json`）。

## 4.2 文字走査への到達と UTF-8 の検査（2026-12-25）

タスク開始版は `0894b46`。要件 3.3・5.1・5.4・8.1・8.3・8.4 のうち、通常の文字列の走査と所有文字列の利用が共存する場合を検証した。所有文字列そのものを走査する構文は4.8で扱う。ログは 1.1 の `t11/` と同じ親フォルダーにある。

- 実装前の `cargo test --lib owned_string_decoder_requires_both_reachable_features -- --nocapture` は、所有文字列の作成と通常の文字走査が両方あっても先頭バイトの検査がなく失敗した（`t42/red.*`、終了値101）。到達した型、具体化した本体、無名関数、使用されない操作、新しい局所名と利用者の名前の衝突を検証した。最終版の Windows の `cargo test --lib owned_string -- --nocapture` は43件成功した（`t42/owned-string-final.*`）。
- 追加比較では同一の9入力 × 2プロファイルを前後の試験用読み込み経路で生成した。未使用、両操作とも到達しない、走査のみ、所有操作のみ、片方だけ到達しない2例の計12件は C 全体がバイト単位で一致した。両方に到達する通常例・入れ子の型・名前衝突の6件だけが変わった。旧版の最初の補助ビルドは別フォルダーの実装中ビルドと一部時間が重なったため、比較には単独で作り直した旧版を使用した（`extra-42.rs`、`extra-q41clean/`、`extra-q42p/reachability-diff.json`）。
- Windows で Python の UTF-8 符号化から全1,112,064個の Unicode スカラー値の入力を用意した。通常例から生成された検査付き復号処理を GCC・Clang × C99 × O0/O2 × 2プロファイルの8構成で実行した。各入力の ASCII 接頭辞、スカラー値、消費バイト数を全件照合した（`probe-42.c`、`compare-42.py`、`extra-q42p/scalar-matrix.json`）。

`cccc` 1.8.0 の `--no-cache --table` と JSON は全て終了値0、解析エラー0。既存5ファイル829→836関数、新規2ファイル13関数（`baseline-cccc42/`、`after-cccc42/`、`new-cccc42/`）。認知的／循環的複雑度は `build_with_entry_plan` 36/24→38/26、`generate` 18/27→18/28、`string_support` 7/8→9/9、`compute_for_entry` は28/21のまま。新規の `OwnedStringNeeds::collect` は2/3、`checked_next_char_helper` は0/1、境界の実行試験は16/8、C の検査用 `main` は37/25。生成する C の文字列内の分岐は Rust の指標に含まれない。

WSL Ubuntu の `cargo test --locked --lib owned_string -- --nocapture` は43件成功した（`q42/runtime-ubuntu.*`）。Windows と WSL Ubuntu で、読み取り禁止ページの直前に置いた正しい境界10件と不正な26件を GCC・Clang × C11 O2 × 2プロファイルで検証した。各 OS で正常40件、不正104件の計144件を観測し、入力を Python の UTF-8 復号でも照合した。停止は hosted の `SIGABRT` を終了値86、freestanding のハンドラーを87で識別した（`q42/decoder-audit.json`）。既存6グループの生成 C と各 OS の656実行の観測は4.1と一致した（`q42/runtime-vs-q41.json`）。

タスク開始版の `git archive` に変更ファイルを重ね、Windows で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,744件）を実行した。Windows と WSL Ubuntu で `cargo build --locked --bin cytlusc` と `python3 tests/owned_string/compat.py <compiler> --through 2.1 --scratch <新規フォルダー>` を実行し、すべて終了値0。両環境の14,578観測を独立に突き合わせたところ全件一致し、開始版 `758979c` との差は指定済みの16件だけだった。対象・コマンド・終了値・ハッシュは `q42/manifest.json` と `q42/results.json`、ログ・全観測・差分一覧は同階層の `*.log`、`cmp/`、`wsl-cmp/`、`transition-deltas.json` にある。 2.1の全観測と一致した（`q42/match-q21.json`）。

## 4.3 全体借用と別の所有文字列への追加（2026-12-25）

タスク開始版は `7290e67`。要件 2.1・2.10・3.1・3.7〜3.9・4.1・4.3・4.4・7.4・8.3・8.4 の全体借用を確認した。ログは 1.1 の `t11/` と同じ親フォルダーにある。設計の試験配置表に挙がる `owned_string/tests.rs` の役割には、これまでの `src/modules/owned_string_*_tests.rs` と `src/semantic/owned_string/access_tests.rs` を使用した。

- 実装前の `cargo test --lib owned_string_whole_view_accepts -- --nocapture` は共有参照4か所を拒否し終了値101（`t43/red.*`）。Windows の `cargo test --lib owned_string -- --nocapture` は54件成功した（`t43/green.*`）。値渡しの `strview` と通常の参照・型推論を区別し、裸の所有値、可変借用、一時値、親との競合、空での自己追加、移動・解放との競合を両プロファイルで診断と照合した。生成前の計画を壊す10通り、具体化・無名関数の本体ごとの区別、未到達と名前衝突も確かめた。
- 独立入力は最初、同じ初期化式で allocator を2回可変借用して両方の位置で拒否された。作成を2文に分け、汎用関数の未使用引数による C の警告はその引数を返して解消した（`extra-q43p/`、`extra-q43x/`）。最終入力は同一の汎用構造体内で別のフィールドへ追記し、NUL・結合文字・3バイト文字、戻り値の直接渡し、容量0と消去後の非 NULL、変更後も残る追加先の内容を照合した。Windows の GCC・Clang × C99 × O0/O2 × 2プロファイルの8実行で出力と終了値7が一致した（`extra-43.rs`、`caller-43.c`、`caller-43.py`、`extra-q43y/caller-results.json`、対象18ファイルは `q43/manifest.json` と一致）。

`cccc` 1.8.0 の `--no-cache --table` と JSON は全て終了値0、解析エラー0。既存15ファイル1,980→2,014関数、新規 C 1ファイル5関数（`baseline-cccc43/`、`after-cccc43/`、`new-cccc43/`）。認知的／循環的複雑度は `type_argument` 27/20→25/19、`type_direct_value_call_chain` 15/13→18/15、`validate_ordered_values` 16/7→17/8、`build_with_entry_plan` 38/26→39/27、`render_reference_value` 3/8→3/9。新規の `type_strview_argument` 13/8、`check_string_views` 15/9、`owned_string_view_helper` 1/2、C の `main` 5/5。Cytlus と JSON は計測対象外。

WSL Ubuntu の `cargo test --locked --lib owned_string -- --nocapture` は54件成功した（`q43/runtime-ubuntu.*`）。`view` の正常・停止例を Windows と WSL Ubuntu の各 GCC・Clang × C99 × O0/O2、Windows x64 の MSVC × C11/C17 × Od/O2 で実行した。各環境の8ビルド、16実行、負対照13件は全件成功。使用長と全バイト、後続引数の副作用と呼び出しの順序、停止の経路を独立に照合した（`q43/view-audit.json`、`q43/msvc-view/`）。既存6グループの生成 C と各 OS の656実行が4.2と一致し、復号の正常40件、不正104件の結果も再確認した（`q43/runtime-vs-q42.json`、`q43/decoder-audit.json`）。

タスク開始版の `git archive` に変更ファイルを重ね、Windows で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,755件）を実行した。Windows と WSL Ubuntu で `cargo build --locked --bin cytlusc` と `python3 tests/owned_string/compat.py <compiler> --through 2.1 --scratch <新規フォルダー>` を実行し、すべて終了値0。両環境の14,578観測を独立に突き合わせたところ全件一致し、開始版 `758979c` との差は指定済みの16件だけだった。対象・コマンド・終了値・ハッシュは `q43/manifest.json` と `q43/results.json`、ログ・全観測・差分一覧は同階層の `*.log`、`cmp/`、`wsl-cmp/`、`transition-deltas.json` にある。 2.1の全観測と一致した（`q43/match-q21.json`）。

## 4.4 1バイトの添字と評価順（2026-12-25）

タスク開始版は `ae0ca19`。要件 3.3・3.7・3.9・4.3・5.2 の添字に関する部分を検証した。ログは 1.1 の `t11/` と同じ親フォルダーにある。

- 実装前の `cargo test --lib owned_string_index_accepts -- --nocapture` は `String` の添字が拒否され終了値101（`t44/red.*`）。実装中に通常文字列もリテラルも使わず所有文字列の添字だけに到達する入力で、文字列名が未割り当てとなる失敗を再現した（`t44/index-tests2.log`）。文字列名と型を確保する条件を直し、未到達の場合と利用者名の衝突も検証した。初回の生成 C 試験で使っていなかった引数は入力側で使用し、警告設定を維持した。Windows の最終 `cargo test --lib owned_string -- --nocapture` は64件成功した（`t44/owned-string-green-final.*`）。
- 両プロファイルで整数8型、変数・フィールド・参照引数を受理し、代入・複合代入・参照・一時値とそのフィールド・負定数・解放後の使用と二重解放を診断と照合した。型と位置に結び付いた読み出し計画12通りと添字の補助計画4通りを壊し、生成前に検出した。

`cccc` 1.8.0 の `--no-cache --table` と JSON は全て終了値0、解析エラー0。既存12ファイル2,213→2,244関数、新規 Rust と C の2ファイル7関数（`baseline-cccc44/`、`after-cccc44/`、`new-cccc44/`）。認知的／循環的複雑度は `type_index_access` 24/24→30/30、`planned_string_access` 3/5→6/7、`EvaluationPlanner::access` 19/22→19/23、`OwnedStringNeeds::collect` 2/3→3/4、`string_index` 2/2→3/3、新規の補助計画の破損試験6/7、C の `main` 8/7。Cytlus と JSON は計測対象外。

WSL Ubuntu の `cargo test --locked --lib owned_string -- --nocapture` は64件成功した（`q44/runtime-ubuntu.*`）。Windows と WSL Ubuntu の各 GCC・Clang × C99 × O0/O2、Windows x64 の MSVC × C11/C17 × Od/O2 で `index` を実行した。固定領域10例 × 2プロファイルと hosted のヒープ1例を各4構成で実行し、各環境で8ビルド・84実行・負対照13件が成功した。NUL・結合文字・4バイト文字の各バイト、添字評価の副作用、失敗伝播を含む式、後続引数での解放より先に読み出す値を照合した。空（容量0・16）、消去後、使用長と等しい添字、動的負数、符号なし最大値で停止し、範囲外なら後続引数の副作用も起こらなかった（`q44/index-audit.json`、`q44/msvc-index/`）。既存7グループの生成 C と各 OS の672実行は4.3と一致し、復号試験も正常40件・不正104件を照合した（`q44/runtime-vs-q43.json`、`q44/decoder-audit.json`）。

設計の StringAccess 節には定数負数の拒否を `str` と同じと読める記述がある。実際には開始版の `str` と `strview` は `s[-1]` を受理し、生成 C の `cytlus_str_at_i64` が実行時に停止させる。通常の2型ではこの挙動を保ち、所有文字列で4.4と設計 T3 の要求どおり負の定数添字をコンパイル時に拒否した。Windows で各型の `-1`、`0`、`18446744073709551615u64`、`0 - 1`、`false` を両プロファイルで比較し、20観測の終了値・標準出力・診断・ヘッダーが開始版と一致した（`ordinary-check-44.py`、`q44/ordinary-index/results.json`）。

### 負の添字と v0.3 の公開条件

2026-12-25 の決定により、要件 3.3 との一時的な差を [v0.3 の残作業](../../steering/roadmap.md) に記録した。この PR では要件 8.3 の互換比較を維持する。別 PR で `str` と `strview` にも配列・スライスと同じ定数判定を適用し、所有文字列を含む 3 型で `s[-1]` と `s[-(1)]` の静的拒否、`s[0 - 1]` と変数による負の添字の実行時停止を確認する。それまで v0.3 の公開条件は満たさない。

タスク開始版の `git archive` に変更ファイルを重ね、Windows で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,765件）を実行した。Windows と WSL Ubuntu で `cargo build --locked --bin cytlusc` と `python3 tests/owned_string/compat.py <compiler> --through 2.1 --scratch <新規フォルダー>` を実行し、すべて終了値0。両環境の14,578観測を独立に突き合わせたところ全件一致し、開始版 `758979c` との差は指定済みの16件だけだった。対象・コマンド・終了値・ハッシュは `q44/manifest.json` と `q44/results.json`、ログ・全観測・差分一覧は同階層の `*.log`、`cmp/`、`wsl-cmp/`、`transition-deltas.json` にある。 2.1の全観測と一致した（`q44/match-q21.json`）。

## 4.5 バイト列全体と範囲の共有（2026-12-25）

タスク開始版は `e8ceca7`。要件 1.6・3.6・3.7・3.9・4.1・4.3・4.4・5.2 のバイト列について検証した。ログは 1.1 の `t11/` と同じ親フォルダーにある。

- 実装前の `cargo test --lib owned_string_bytes_accept_bound_places_and_references -- --nocapture` は `bytes` の読み出しを8か所で拒否し、終了値101（`t45/red.*`）。Windows の `cargo test --lib owned_string -- --nocapture` は77件成功した（`t45/green.*`、`t45/commands.json`）。通常の引数、型推論、外部 C、`strview::from_utf8` の入口で全体と範囲を検証した。両端の整数型64組、一時値・可変借用・重なる場所の変更・解放後の使用と二重解放の診断、実在する同名フィールド、他の文字列操作がない場合の名前と型を確認した。両プロファイル合計で、借用計画48件と範囲の評価計画14件を壊して生成前に検出した。
- `aggregate_type` は所有文字列の `bytes` を実フィールド探索より先に `Some(None)` と判定する。特別な判定を外す対照試験は5.1で行う。
- 独立入力には `Q`、NUL、`e`、結合アクセント、4バイトの絵文字、漢字の合計12バイトを使用した。全91範囲と消去後の空範囲の長さと各バイトを外部 C で照合し、非 NULL も検査した。各範囲を `strview::from_utf8` にも渡し、Python の厳密な UTF-8 復号から求めた成功35件と失敗57件に一致した。Windows の GCC・Clang × C99 × O0/O2 × 両プロファイルで全8実行の出力1,887バイトと終了値7を照合した。全体と空範囲で成功中の変更は拒否され、失敗側と分岐後には許された（`extra-45.rs`、`caller-45.c`、`caller-45.py`、`extra-q45p/test.log`、`extra-q45p/caller-results.json`、24ファイルは `q45/manifest.json` と一致）。

`cccc` 1.8.0 の `--no-cache --table` と JSON は全て終了値0、解析エラー0。既存15ファイル2,283→2,288関数、新規5ファイル44関数（`baseline-cccc45/`、`after-cccc45/`、`new-cccc45/`）。認知的／循環的複雑度は `type_str_bytes_argument` 12/11→24/16、`type_index_access` 30/30→31/31、`type_expression_inner` 30/51→31/52、`subslice_base_capture` 2/7→5/8、`aggregate_type` 13/17のまま。新規の `check_string_bytes` 22/10、借用計画破損試験21/18、C の `main` 8/7。Cytlus と JSON は計測対象外。

WSL Ubuntu の `cargo test --locked --lib owned_string -- --nocapture` は77件成功（`q45/runtime-ubuntu.*`）。Windows と WSL Ubuntu の各 GCC・Clang × C99 × O0/O2、Windows x64 の MSVC × C11/C17 × Od/O2 で `bytes` を実行した。各環境で8ビルド・84実行・負対照13件が成功した。容量0・末尾空範囲、消去後・使用長超過の停止、端点・後続引数の副作用順、外部 C の長さと内容、`io.write_bytes` と `io.print_bytes` の出力を確認した。初版の独立照合は最終入力に加わった `s.bytes[3..4]` を含まず不一致を検出した。入力の結合文字を含む文字列の UTF-8 符号化に同じ範囲を適用し、当該1バイトを含めて再照合した（`audit-45-initial.py`、`audit-45.py`、`q45/bytes-audit.json`、`q45/msvc-bytes/`）。既存8グループの生成 C と各 OS の756実行は4.4と一致し、復号試験も正常40件・不正104件を照合した（`q45/runtime-vs-q44.json`、`q45/decoder-audit.json`）。

タスク開始版の `git archive` に変更ファイルを重ね、Windows で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,778件）を実行した。Windows と WSL Ubuntu で `cargo build --locked --bin cytlusc` と `python3 tests/owned_string/compat.py <compiler> --through 2.1 --scratch <新規フォルダー>` を実行し、すべて終了値0。両環境の14,578観測を独立に突き合わせたところ全件一致し、開始版 `758979c` との差は指定済みの16件だけだった。対象・コマンド・終了値・ハッシュは `q45/manifest.json` と `q45/results.json`、ログ・全観測・差分一覧は同階層の `*.log`、`cmp/`、`wsl-cmp/`、`transition-deltas.json` にある。 2.1の全観測と一致した（`q45/match-q21.json`）。

## 4.6 部分文字列の分岐と借用期間（2026-12-25）

タスク開始版は `0751052`。要件 2.10・3.2・3.7〜3.9・4.1〜4.4・7.3 の部分文字列について検証した。ログは 1.1 の `t11/` と同じ親フォルダーにある。

- 実装前の `cargo test --lib owned_string_substring -- --nocapture` は所有文字列の基底が拒否され5件失敗、終了値101（`t46/red.*`）。端点から元を可変借用する例は、試験の初期想定より早い完全式の検査で拒否された。既存の `borrow_text_header_aliases_and_existing_input_bounds` と通常の `str` の対照で文言と基底の位置を確かめた。Windows の `cargo test --lib owned_string -- --nocapture` は88件成功（`t46/green-owned-string-final.*`）。借用中と後始末での競合、一時値、保存・返却・`str` 化、自己追加、解放後の使用と二重解放の診断を確認した。具体化・無名関数の本体を区別し、計画の破損16通りを両プロファイルで検出した。
- 同じ12バイトの文字列と消去後の空文字列について、左右の端点をそれぞれ −1 から使用長＋1 まで動かした。独立に求めた範囲と Unicode スカラー値ごとの UTF-8 長を使い、全234組で所有文字列のフィールドと通常の `str` を照合した。成功29組は全バイトと非 NULL を確かめた。範囲外142組、文字境界でない63組で理由も一致した。Windows の GCC・Clang × C99 × O0/O2 × 両プロファイルの8実行で出力2,233バイトと終了値7が一致した（`extra-46.rs`、`caller-45.c`、`caller-46.py`、`extra-q46p/caller-results.json`、17ファイルは `q46/manifest.json` と一致）。

`cccc` 1.8.0 の `--no-cache --table` と JSON は全て終了値0、解析エラー0。既存11ファイル1,367→1,372関数、新規4ファイル36関数（`baseline-cccc46/`、`after-cccc46/`、`new-cccc46/`）。認知的／循環的複雑度は `borrow_text::analyze` 18/13→35/19、`generate_borrow_text` 4/5→9/7、`OwnedStringNeeds::collect` 3/4のまま。新規の `check_string_substrings` 13/8、計画破損試験6/19、C の `main` 5/5。Cytlus と JSON は計測対象外。

WSL Ubuntu の `cargo test --locked --lib owned_string -- --nocapture` は88件成功（`q46/runtime-ubuntu.*`）。Windows と WSL Ubuntu の各 GCC・Clang × C99 × O0/O2、Windows x64 の MSVC × C11/C17 × Od/O2 で `substring` を実行した。各環境で8ビルド・16実行・負対照13件が成功した。端点の評価順と回数、別のフィールドの更新、同じ確保元の別の文字列への追加、入れ子の借用、失敗側の変更、分岐後の再借用を検証した。通常終了・continue・break・return・失敗伝播で後始末が実行されたことを出力と照合した（`q46/substring-audit.json`、`q46/msvc-substring/`）。既存9グループの生成 C と各 OS の840実行は4.5と一致し、復号試験も正常40件・不正104件を照合した（`q46/runtime-vs-q45.json`、`q46/decoder-audit.json`）。

タスク開始版の `git archive` に変更ファイルを重ね、Windows で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,789件）を実行した。Windows と WSL Ubuntu で `cargo build --locked --bin cytlusc` と `python3 tests/owned_string/compat.py <compiler> --through 2.1 --scratch <新規フォルダー>` を実行し、すべて終了値0。両環境の14,578観測を独立に突き合わせたところ全件一致し、開始版 `758979c` との差は指定済みの16件だけだった。対象・コマンド・終了値・ハッシュは `q46/manifest.json` と `q46/results.json`、ログ・全観測・差分一覧は同階層の `*.log`、`cmp/`、`wsl-cmp/`、`transition-deltas.json` にある。 2.1の全観測と一致した（`q46/match-q21.json`）。

## 4.7 所有を移動しない文字列比較（2026-12-25）

タスク開始版は `ebf0b98`。要件 1.6・3.5・3.7・3.9・4.3・7.4 の比較を検証した。ログは 1.1 の `t11/` と同じ親フォルダーにある。

- 実装前の `cargo test --lib owned_string_comparison_accepts -- --nocapture` は `String` の等値比較を拒否して終了値101（`t47/red.*`）。Windows の `cargo test --lib owned_string -- --nocapture` は98件成功（`t47/owned-string-green.*`）。変数、フィールド、共有・可変の参照仮引数を両辺で読み出し、比較後の利用、一時値とそのフィールド・解放後の使用・二重解放の拒否、汎用境界の維持、リテラルを使わない場合の名前確保を検証した。評価順を決めるときは現在の本体の比較候補と確定した左右の型を使う。具体化・無名関数と通常の比較を区別し、比較計画23通りと結果退避の計画5通りを両プロファイルで壊して検出した。
- 独立入力は空・NUL・共通接頭辞・結合文字・合成済み文字・ASCII 境界・最大スカラー値を含む13文字列の169組。左右の型9組、左右を入れ替えた3組、共有と可変の自己比較2組に6演算子を適用した。各組で比較後に両方の長さを読み、可変参照から消去した。初回はループ変数の既定型 `i32` と入力を選択する関数の `i64` が一致せず、入力側の引数を `i32` に直した（`extra-q47p/`）。Windows の GCC・Clang × C99 × O0/O2 × 両プロファイルで、各14,196件が Python の UTF-8 バイト列の比較に一致した。長さを含む出力29,068バイト、終了値7を全8実行で照合した（`extra-47.rs`、`caller-45.c`、`caller-47.py`、`extra-q47x/caller-results.json`、21ファイルは `q47/manifest.json` と一致）。

`cccc` 1.8.0 の `--no-cache --table` と JSON は全て終了値0、解析エラー0。既存12ファイル2,434→2,447関数、新規6ファイル51関数（`baseline-cccc47/`、`after-cccc47/`、`new-cccc47/`）。認知的／循環的複雑度は `finish_infix` 36/34→54/43、`intrinsic_sensitive` 4/15→4/16、`uses_strings` 1/4→1/5、新規の `check_string_comparisons` 16/10、比較計画の破損試験6/25。クロージャ内の分岐を含む `infix_operand_modes` は1/2、`render_infix` は9/10のままだった。Cytlus と JSON は計測対象外。

WSL Ubuntu の `cargo test --locked --lib owned_string -- --nocapture` は98件成功（`q47/runtime-ubuntu.*`）。Windows と WSL Ubuntu の各 GCC・Clang × C99 × O0/O2、Windows x64 の MSVC × C11/C17 × Od/O2 で `comparison` を実行した。各環境で8ビルド・20実行・負対照13件が成功した。通常時の4,890個の出力値、後続引数での解放、範囲外での停止を、生成 C と独立に求めた出力と終了値で照合した（`q47-comparison.py`、`q47/comparison-audit.json`、`q47/msvc-comparison/`）。既存10グループの生成 C と各 OS の856実行は4.6と一致し、復号試験も正常40件・不正104件を各 OS で照合した（`q47/runtime-vs-q46.json`、`q47/decoder-audit.json`）。

タスク開始版の `git archive` に変更ファイルを重ね、Windows で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,799件）を実行した。Windows と WSL Ubuntu で `cargo build --locked --bin cytlusc` と `python3 tests/owned_string/compat.py <compiler> --through 2.1 --scratch <新規フォルダー>` を実行し、すべて終了値0。両環境の14,578観測を独立に突き合わせたところ全件一致し、開始版 `758979c` との差は指定済みの16件だけだった。対象・コマンド・終了値・ハッシュは `q47/manifest.json` と `q47/results.json`、ログ・全観測・差分一覧は同階層の `*.log`、`cmp/`、`wsl-cmp/`、`transition-deltas.json` にある。2.1の全観測と一致した（`q47/match-q21.json`）。

## 4.8 所有文字列の文字走査とループの借用（2026-12-25）

タスク開始版は `e9504fb`。要件 3.3・3.7・3.9・4.1・4.2・4.4・5.4 の走査を検証した。記録の基点は 1.1 の `t11/` と同じ親フォルダー。

- 実装前の `cargo test --lib owned_string_foreach -- --nocapture` で、`string.String` に型関数 `next` を要求して失敗した（`t48/red.log`、終了値101）。実装中、文字から `i64` への変換例は `u32` を経由するよう修正し、生成時の走査元判定には宣言の型を引く処理を使わず本体と位置を照合した走査元の型を使った。Windows の `cargo test --lib owned_string -- --nocapture` は108件成功（`t48/owned-string.log`）。
- 変数・フィールド・共有参照・可変参照を受理し、一時値とそのフィールド、解放後の使用、二重解放を両プロファイルで拒否した。消去・解放・移動・上書き・予約の5操作を本体と後始末に置き、通常終了・continue・break・return・失敗伝播と組み合わせた50例の診断を照合した。親への可変借用、入れ子走査、別の文字列・フィールドへの操作、ループ後の再借用も確認した。評価計画10通り、走査元3通り、本体の型情報4通りを両プロファイルで壊して検出した。
- `cccc` 1.8.0 の `--no-cache --table` と JSON は全て終了値0、解析エラー0。既存14ファイル2,266→2,282関数、新規4ファイル26関数（`{baseline,after,new}-cccc48/`、`cccc-48.json`）。認知的／循環的複雑度は `check_statement` 51/39→54/41、`generate_range_foreach` 8/8→11/9、`classify_source` 5/7→6/8、`array_type` 5/5→8/7、`foreach_source_mode` 1/2→2/3、新規の `check_string_foreach` 7/5、出口ごとの保護試験22/8、計画破損試験16/22。Cytlus と JSON は計測対象外。

WSL Ubuntu の `cargo test --locked --lib owned_string -- --nocapture` は108件成功（`q48/runtime-ubuntu.*`）。Windows と WSL Ubuntu の各 GCC・Clang × C99 × O0/O2、Windows x64 の MSVC × C11/C17 × Od/O2 で `foreach` を実行した。各環境で8ビルド・16実行・負対照13件が成功した。空・NUL・結合文字・4バイト文字と消去後の走査結果、別のフィールドへの書き込み、5種類の制御経路を入力から求めた期待値と照合した。後始末と解放後の出力を区別し、40バイトの固定領域で解放後の再利用も確認した（`q48-foreach.py`、`q48/foreach-audit.json`、`q48/msvc-foreach/`）。既存11グループの生成 C と各 OS の876実行は4.7と一致し、復号試験も正常40件・不正104件を各 OS で照合した（`q48/runtime-vs-q47.json`、`q48/decoder-audit.json`）。

追加試験ではサロゲートを除く全1,112,064スカラー値を1,024個ずつ追加した。共有参照での走査、可変参照の入れ子走査と内側の break、消去後の空の走査、バイト長を確認した。生成器とは別の C ドライバーで入力順と UTF-8 幅から期待値を算出し、Windows の GCC・Clang × C99 × O0/O2 × 両プロファイルで各3,338,364個の値が一致し、いずれも終了値7だった。`q48/manifest.json` の20ファイルを複製後に照合し、試験用の入口だけをコピーの `src/lib.rs` に追記した（`extra.py q48 48`、`extra-48.rs`、`caller-48.c`、`caller-48.py q48`、`extra-q48/caller-results.json`）。

タスク開始版の `git archive` に変更ファイルを重ね、Windows で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,809件）を実行した。Windows と WSL Ubuntu で `cargo build --locked --bin cytlusc` と `python3 tests/owned_string/compat.py <compiler> --through 2.1 --scratch <新規フォルダー>` を実行し、すべて終了値0。両環境の14,578観測を独立に突き合わせたところ全件一致し、開始版 `758979c` との差は指定済みの16件だけだった。対象・コマンド・終了値・ハッシュは `q48/manifest.json` と `q48/results.json`、ログ・全観測・差分一覧は同階層の `*.log`、`cmp/`、`wsl-cmp/`、`transition-deltas.json` にある。2.1の全観測と一致した（`q48/match-q21.json`）。

## 5.1 読み出し後の所有検査と借用の範囲（2026-12-25）

タスク開始版は `1d0fc08`。要件 1.6・2.10・3.9・4.1〜4.4・5.2・5.5 を対象に試験を追加した。記録の基点は 1.1 の `t11/` と同じ親フォルダー。コンパイラ本体の変更はない。

- T4 の9種類の読み出しを一つずつ含む関数で、その後の二重解放と解放後の使用を別々に試し、両プロファイルで計36件の診断を照合した。`aggregate_type` の `capacity`・`bytes` の特例を片方ずつ外すと、両方とも生成 C が返って `cargo test --lib owned_string_protection_isolated_reads_keep_move_checks -- --nocapture` が失敗した（終了値101）。復元後は終了値0。変更前と復元後の `flow.rs` の SHA-256 は一致した（`t51/mutation-summary.json`、`t51/mutation-{capacity,bytes,restored-green}.log`）。
- 全体・部分・バイト列・走査で別名と親構造体を経由した変更を検査した。フィールドの直接移動は別の規則が先に拒否するため、親を受け取って分解し解放する関数でも移動を試した。参照引数を通した移動型の上書きは単独でも拒否されるため、関数内の診断と呼び出し側の完全式での競合を分けて位置・件数・順序まで照合した。部分文字列の失敗側、別のフィールド、後始末後の操作は受理した。`cargo test --lib owned_string -- --nocapture` は Windows で119件成功（`t51/owned-string-final.log`）。
- `cccc` 1.8.0 の `--no-cache --table` と JSON は全て終了値0、解析エラー0。既存3ファイル54→55関数、新規2ファイル18関数（`{baseline,after,new}-cccc51/`、`cccc-51.json`）。認知的／循環的複雑度は新規の `owned_string_protection_scoped_loans_reject_each_action_and_parent` 20/7、`owned_string_protection_call_loans_reject_each_change_and_move` 17/7、`owned_string_protection_isolated_reads_keep_move_checks` 3/3、C の `main` 8/7。既存関数は変化なし。Cytlus と JSON は計測対象外。

WSL Ubuntu の `cargo test --locked --lib owned_string -- --nocapture` は119件成功（`q51/runtime-ubuntu.*`）。`protection` で、比較 `s == "abc"` と添字 `s[0]` の値を同じ呼び出しの後続引数で解放する前に確定できることを検査した。Windows と WSL Ubuntu の各 GCC・Clang × C99 × O0/O2、Windows x64 の MSVC × C11/C17 × Od/O2 で各8ビルド・20実行・負対照13件が成功した。固定領域とヒープの結果、空と非空、失敗側、後始末、停止を入力から独立に求めた値と照合した（`q51-protection.py`、`q51/protection-audit.json`、`q51/msvc-protection/`）。既存12グループの生成 C と各 OS の892実行は4.8と一致し、復号試験も正常40件・不正104件を各 OS で照合した（`q51/runtime-vs-q48.json`、`q51/decoder-audit.json`）。

`python3 -B san-check.py q51 asan address protection` を Windows の clang64 と WSL Ubuntu の GCC・Clang で実行した。各 C99 × O0/O2、`-fsanitize=address -fno-sanitize-recover=all -fno-omit-frame-pointer`。Windows 4ビルド・10実行、Ubuntu 8ビルド・20実行の全件で、事前に定めた出力・終了値と一致し ASan の診断はなかった。うち6実行は hosted のヒープで実際に解放した。1.1 と同じくリーク検出は無効。両 OS で負対照各13件を検出。構成・コマンド・結果・ログは `q51/asan-{windows,ubuntu}/{plan.json,checked.json,protection.*}` と同階層の `protection/` にある。

タスク開始版の `git archive` に変更ファイルを重ね、Windows で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,820件）を実行した。Windows と WSL Ubuntu で `cargo build --locked --bin cytlusc` と `python3 tests/owned_string/compat.py <compiler> --through 2.1 --scratch <新規フォルダー>` を実行し、すべて終了値0。両環境の14,578観測を独立に突き合わせたところ全件一致し、開始版 `758979c` との差は指定済みの16件だけだった。対象・コマンド・終了値・ハッシュは `q51/manifest.json` と `q51/results.json`、ログ・全観測・差分一覧は同階層の `*.log`、`cmp/`、`wsl-cmp/`、`transition-deltas.json` にある。2.1の全観測と一致した（`q51/match-q21.json`）。

## 5.2 確保元の照合と契約に反するラッパー（2026-12-25）

タスク開始版は `2f0e7e7`。要件 1.5・1.7・2.4・2.5・2.8・2.9・5.4・6.1・6.2 の試験を追加した。記録の基点は 1.1 の `t11/` と同じ親フォルダー。コンパイラ本体の変更はない。Windows の `cargo test --lib owned_string -- --nocapture` と WSL Ubuntu の `cargo test --locked --lib owned_string -- --nocapture` は各120件成功（`t52/owned_string-final.*`、`q52/runtime-ubuntu.*`）。

- `contracts` は48ケース、1構成あたり hosted 48件・freestanding 27件。別固定領域・固定からヒープ・ヒープから固定の各10ケースで、確保元が異なるときの最初の照合要求と停止を確認した。長さ・容量全体のバイト列・固定領域の管理情報、hosted ではヒープ操作回数も停止前後で照合した。同期的な停止時に試験専用の観測関数で呼び出し元の値を読む。同じ固定領域を使う別ラッパーと、同じヒープの別の値は成功した。
- ラッパーが末尾を変更した後に実際の `for` で走査した。正しい最大スカラー値は完走し、不正な14種類では先頭の A だけを出力して停止した。停止印と終了値は hosted が `hosted-abort` と98、freestanding が `freestanding-handler` と99。共通試験の負対照用 `bounds` は不正先頭と同じ入力。Python で要求容量と内容を計算し、UTF-8 の復号結果も独立に照合した（`q52-contracts.py`、`q52/contracts-audit.json`）。
- Windows と WSL Ubuntu の各 GCC・Clang × C99 × O0/O2、Windows x64 の MSVC × C11/C17 × Od/O2 で、各8ビルド・300実行・負対照13件が成功した。試験追加なので既存処理の失敗は前提にせず、固定期待値の破損・記録欠落・偽停止・時間切れなどで検出を確認した。既存13グループの生成 C と各 OS の912実行は5.1と一致し、復号試験も正常40件・不正104件を各 OS で照合した（`q52/msvc-contracts/`、`q52/runtime-vs-q51.json`、`q52/decoder-audit.json`）。
- `python3 -B san-check.py q52 san both contracts lifecycle reserve` を Windows の clang64、WSL Ubuntu の GCC・Clang で実行した。各 C99 × O0/O2 × ASan・UBSan 別、`-fno-sanitize-recover=all -fno-omit-frame-pointer`。リーク検出は無効。Windows 24ビルド・736実行、Ubuntu 48ビルド・1,472実行の全件で予定どおりの出力と終了値になり、サニタイザーの検出はなかった。対象・構成・コマンド・ログ・全結果は `q52/san-{windows,ubuntu}/` の `plan.json`、`checked.json` と各試験のディレクトリにある。短い作成と同長・伸長・再試行の短縮など13ケースでは通常の GCC・Clang とサニタイザーを合わせた520実行の要求順と停止を別に照合した（`q52/short-audit.json`、[対応表](../../../tests/owned_string/contracts/README.md)）。
- `cccc` 1.8.0 の `--no-cache --table` と JSON は全て終了値0。既存2ファイル37→38関数、解析エラー0。新規 C 3ファイル9関数のうち `instrumentation.c` の配列内の条件分岐で解析エラー2件があり、単一ファイルとしての数値は採用しなかった。両プロファイルに分けて GCC の `-E -P` 出力が元のファイルと一致することを確認し、hosted 5関数・freestanding 2関数、各解析エラー0。認知的／循環的複雑度は `driver.c` の `main` が21/14、`remember` は両方3/8、`stopped_unchanged` は順に6/7と5/6（`{baseline,after,new}-cccc52/`、新規側の `profile-metrics.json`）。Cytlus・JSON・Markdown は対象外。

実行後、試験の README にあった操作数とプロファイルの説明を実際の内訳に合わせた（`q52/docs-only.json`）。入力・実装・試験・期待値は実行版と同一。

タスク開始版の `git archive` に変更ファイルを重ね、Windows で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,821件）を実行した。Windows と WSL Ubuntu で `cargo build --locked --bin cytlusc` と `python3 tests/owned_string/compat.py <compiler> --through 2.1 --scratch <新規フォルダー>` を実行し、すべて終了値0。両環境の14,578観測を独立に突き合わせたところ全件一致し、開始版 `758979c` との差は指定済みの16件だけだった。対象・コマンド・終了値・ハッシュは `q52/manifest.json` と `q52/results.json`、ログ・全観測・差分一覧は同階層の `*.log`、`cmp/`、`wsl-cmp/`、`transition-deltas.json` にある。2.1の全観測と一致した（`q52/match-q21.json`）。

## 6.1 文書から抽出した所有文字列の使用例（2026-12-25）

タスク開始版は `e521e0b`。要件 1.5・1.6・2.4・3.6・5.3・7.1・8.2・8.4 を対象に文書と試験を追加した。記録の基点は 1.1 の `t11/` と同じ親フォルダー。通常の読み込みは引き続き無効であることも検査した。

- 言語仕様書、標準ライブラリの手引き、日英 README から7例を抽出した。初回は空の所有文字列の例で固定領域自体に長さ0を指定してコンパイルに失敗した（`t61/docs-test.log`、終了値101）。1バイトの固定領域を別のブロックで使い切ってから容量0の文字列を作成・解放する例に直した。追加・変更した文書内リンク16か所を照合した（`q61/link-check.json`）。
- 作成・追加・予約・消去・解放、容量0、`defer` と `errdefer`、失敗からの回復、バイト列出力を2.2の試験入口で生成した。出力例は hosted、ほかは両プロファイル。正常13入力は同一プロセスで各2回実行し、終了値0、標準エラーなし、出力例は1回につき `41 00 C3 A9 0A C3 A9`、ほかは出力なし。個々の解放を1か所ずつ除いた15入力では、終了値98、停止印、停止までの出力を確認した。抽出漏れや結果の改変を含む抽出8件・実行結果9件の負対照も検出した。
- Windows と WSL Ubuntu の各 GCC・Clang × C99 × O0/O2、Windows x64 の MSVC × C11/C17 × Od/O2 で各112実行、計336実行が期待どおりだった（`q61/docs-audit.json`、`q61/msvc-docs/`）。Windows の `cargo test --lib owned_string -- --nocapture` と Ubuntu の `cargo test --locked --lib owned_string -- --nocapture` は各121件成功（`t61/owned-string-tests.log`、`q61/runtime-ubuntu.*`）。既存14グループの生成 C と各 OS の1,212実行は5.2と一致し、復号試験も正常40件・不正104件を各 OS で照合した（`q61/runtime-vs-q52.json`、`q61/decoder-audit.json`）。
- Windows の既存 CLI で `tests/allocator/docs.py` の22実行と拒否2件、`tests/str_operations/docs.py` の3例 × 2コンパイラと診断1件を照合し、いずれも終了値0（`t61/{allocator-docs,str-docs}-command.json` と同階層のログ）。同梱版を使う例の通常 CLI・ライブラリでの確認は6.2に分けた。
- `cccc` 1.8.0 の `--no-cache --table` と JSON は全て終了値0、解析エラー0。既存1ファイル18関数は変化なし、新規2ファイル23関数。認知的／循環的複雑度は `extract` 24/15、`validate` 13/10、`run_matrix` 9/8、Rust の `owned_string_documentation_examples_execute_before_publication` 3/3（`{baseline,after,new}-cccc61/`、`cccc-61.json`）。Markdown は対象外。

タスク開始版の `git archive` に変更ファイルを重ね、Windows で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,822件）を実行した。Windows と WSL Ubuntu で `cargo build --locked --bin cytlusc` と `python3 tests/owned_string/compat.py <compiler> --through 2.1 --scratch <新規フォルダー>` を実行し、すべて終了値0。両環境の14,578観測を独立に突き合わせたところ全件一致し、開始版 `758979c` との差は指定済みの16件だけだった。対象・コマンド・終了値・ハッシュは `q61/manifest.json` と `q61/results.json`、ログ・全観測・差分一覧は同階層の `*.log`、`cmp/`、`wsl-cmp/`、`transition-deltas.json` にある。2.1の全観測と一致した（`q61/match-q21.json`）。

## 6.2 通常の CLI・ライブラリへの公開

開始版 `f634525`。通常入口での `import string;` を先に試験し、同梱版を選択できず終了値101になった（`t62/red.log`）。ローカルのファイルが存在しない場合だけ同梱ソースを選ぶようにし、内部試験用の差し替えと読み込み失敗は区別した。修正後の `cargo test --test owned_string -- --nocapture` は8件、`cargo test --lib owned_string -- --nocapture` は120件成功（GCC C11 O0、`t62/{integration-final,lib-owned-string}.log`）。公開操作の判定処理整理後は下記の固定コピーで再検証した。

- Windows と WSL Ubuntu のそれぞれで、通常の CLI とライブラリの両方から C とヘッダーを生成。CLI の標準出力末尾の改行1つを除き同一である。T1 の拒否40入力 × 両プロファイルと freestanding のヒープ拒否、合計81件について、両入口とヘッダー指定の有無で診断の文言・位置・件数・順序を照合した。CLI はすべて終了値1、標準出力なし、ヘッダーなし。ローカル版と同名の型・関数、読み込み失敗、反復構文の再解析、未使用入力も確認した（`q62/public-t1-audit.json`、各環境の `public-*/`）。
- 各 OS で、文書の通常13件・解放を1箇所除く変異15件と、全操作の固定領域2件・ヒープ1件を両入口で生成した。GCC・Clang の C99 × O0/O2 で文書224実行、全操作24実行。固定領域は両プロファイルで直接利用とラッパーを同じ期待値で照合し、freestanding の生成 C にヒープ・標準入出力・ロケールの依存がないことも確認した。文書は通常例の終了値0・出力と変異例の停止位置を区別し、全操作は終了値0・出力なし（`q62/public-audit.json`）。既存14群の生成 C と各 OS の1,212実行、復号の正常40件・不正104件も照合した（`q62/runtime-vs-q61.json`、`q62/decoder-audit.json`）。
- `cccc` 1.8.0 の `--no-cache --table` と JSON は全て終了値0、解析エラー0。変更前4ファイル162関数、移設元を除く変更後3ファイル155関数、新規3ファイル23関数。認知的／循環的複雑度は `load_import` 5/12 → 4/11、`load_provisional_iterators_with_check` 3/4 → 4/5、`run.py` の `main` 16/12、`validate` 8/8、`compile_both` 5/5（`{baseline,after,new}-cccc62/`、`cccc-62.json`）。Markdown と Cytlus は計測対象外。追加行のローカルリンク10件を確認した（`q62/link-check.json`）。

開始版の `git archive` に変更と削除を反映し、Windows で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,829件）、WSL Ubuntu で `cargo test --locked --lib owned_string -- --nocapture`（120件）と `cargo test --locked --test owned_string -- --nocapture`（8件）を実行した。両環境で `cargo build --locked --bin cytlusc` と `python3 tests/owned_string/compat.py <compiler> --through 6.2 --scratch <新規フォルダー>` を実行し、すべて終了値0。両環境の14,578観測が一致した。開始版 `758979c` との差は2.1の16件と今回の6件のみ。6.1との差は `owned/missing-{unused,type,used}` の3入力 × 両プロファイルの拒否から受理への変化に限られ、未使用4件は通常例と全バイト一致、使用2件は生成 C の実行に成功した。対象・コマンド・終了値・ハッシュは `q62/manifest.json`、`q62/results.json`、`q62/{runtime,public}-ubuntu.*`、ログ・観測・差分一覧は同階層の `*.log`、`cmp/`、`wsl-cmp/`、`transition-deltas.json`、`publication-delta.json` にある。

## 6.3 全構成の照合と標準検証

開始版 `b1d721e8fefbae78195165200935401c54b7f73f`。同じ版のアーカイブに試験と手順の変更を重ねた。製品コードと固定物は変更していない。対象ファイルは `q63/manifest.json`、環境は1.1と同じで、版は `q63/{version-*,wsl-*}.log` と下表の各フォルダーの `run.json`、`*.version` に保存した。試験手順書の Ubuntu 欄に漏れていた GCC のサニタイザー4構成と、負対照の実行場所の説明だけを後で訂正した（`q63/doc-only.json`）。開発者向け資料の「所有文字列は Phase 4 待ち」という記述を、明示的に確保・解放する実装に合わせた。

### 通常の試験と固定比較

- 集約試験は追加前に `ModuleNotFoundError` で終了1。追加後の `python3 -B tests/owned_string/test_matrix.py` は通常時と `-O` の両方で11件成功した。GCC C99 O0 の代表3群61実行も終了0（`t63/{red,green,optimized,smoke}.log`）。CI の `cargo test` と標準検証の `cargo test --all-targets --no-fail-fast` が既存の統合試験を実行するため、軽量な集約試験をここに追加した。全構成の実行は別に行う。
- Windows で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked --no-fail-fast`（3,830件）、WSL Ubuntu で `cargo test --locked --lib owned_string -- --nocapture`（120件）と `cargo test --locked --test owned_string -- --nocapture`（9件）が終了0。両環境で、T1 の拒否81件をヘッダー有無で照合し、公開入口の248実行、内部14群の1,212実行と復号の境界・不正列も確認した（`q63/{public-audit,public-t1-audit,runtime-vs-q62,decoder-audit}.json`）。
- 両環境で `cargo build --locked --bin cytlusc`、`python3 tests/owned_string/compat.py <compiler> --through 6.2 --scratch <新規フォルダー>` が終了0。各7,289入力・14,578観測（ヘッダーあり912）。開始版 `758979c` から受理に変わったのは指定済みの22件のみ。残り14,556件と、6.2からの全14,578件が一致し、OS 間の差もない。対象・コマンド・終了値・完全ログは `q63/{manifest,results,transition-deltas,publication-delta,match-q62}.json`、同階層の `*.cmd.txt`、`*.exit`、`*.log`、`cmp/` と `wsl-cmp/`。6.2 の通常入口で既存の allocator 文書22実行と拒否2件、str-operations 文書3例 × 2コンパイラと診断1件も成功した（`q62/related-docs/result.json`）。
- `cccc` 1.8.0 の `--no-cache --table` と JSON はいずれも終了0・解析エラー0。既存 Rust 1ファイルは16関数から17関数、新規 Python 2ファイルは計24関数。認知的／循環的複雑度は `inventory` 53/23、`validate` 15/18、`validate_decode` 17/11、`run_group` 12/10。入力一覧を作る `inventory` は各群の固定値、生成元の一意性、入力ファイルの有無を確認する。実行と結果照合は別の関数で行う（`{baseline,after,new}-cccc63/`、`cccc-63.json`）。Markdown は対象外。

### 事前に定めた入力と全構成

内部14群の181入力を対象プロファイルに展開した303件、文書7例の通常・解放漏れ変異28件 × 2入口、公開操作3件 × 2入口、復号27件 × 2プロファイルが各構成の419実行である。復号は正常10件をまとめた1実行と不正26件の個別実行に分けた。CLI とライブラリの生成物は別々に実行した。全体の期待値を先に `q63-matrix-plan.json`（SHA-256 `acbb2f302295dc6450e64ccf34d8333838c397fa4a03676b8319d8921b418c4c`）に固定し、各環境でも実行前に明細を列挙した。

| 環境（`q63/` 以下） | 構成 | Cビルド | 予定実行 | 照合成功 | 終了値 |
|---|---:|---:|---:|---:|---:|
| `mg-win-ucrt` GCC・Clang | 16 | 1,472 | 6,704 | 6,704 | 0 |
| `mg-win-clang64` Clang | 8 | 736 | 3,352 | 3,352 | 0 |
| `mg-msvc` MSVC | 4 | 368 | 1,676 | 1,676 | 0 |
| `mg-win-san` clang64 ASan・UBSan | 4 | 368 | 1,676 | 1,676 | 0 |
| `mg-linux` Ubuntu GCC・Clang | 16 | 1,472 | 6,704 | 6,704 | 0 |
| `mg-linux-san` Ubuntu GCC・Clang ASan・UBSan | 8 | 736 | 3,352 | 3,352 | 0 |
| 合計 | 56 | 5,152 | 23,464 | 23,464 | 0 |

GCC・Clang は C99/C11/C17/C23 × O0/O2、MSVC は C11/C17 × Od/O2、サニタイザーは C99 × O0/O2 で ASan と UBSan を分けた。1.1で利用できなかった Windows のサニタイザー構成はこの56構成に含まない。ASan は `detect_leaks=0:abort_on_error=1`、UBSan は `halt_on_error=1:print_stacktrace=1`。リーク検出は対象外で、解放の確認には固定領域の終了検査と変異例を使った。期待した停止を含む終了値、標準出力と標準エラーを各行で照合した。欠落・重複・起動失敗・時間切れ・サニタイザー報告はいずれも0。

再現には [全構成の明示実行](../../../tests/owned_string/README.md#全構成の明示実行task-63) に従い、新しい生成先でライブラリ・統合試験を1回ずつ行い、同じ OS の生成物に対して `python3 -B tests/owned_string/matrix.py --generated <生成先> --output <新規出力先> --cc "<構成>"` に全対象の `--cc` を繰り返し指定する。各環境の `run.json` に実際の引数と入力ハッシュ、`log`・`exit` にログと終了値、`out/{plan,groups,observations,summary}.json` に計画・起動結果・観測・集計、群別ディレクトリにビルドと実行の全記録がある。独立に照合した結果は `q63/matrix-audit.json`。

### 標準検証

Windows で `pwsh -NoProfile -File tests/run_compact.ps1` を単独実行した。初回は27段成功、5段失敗で終了1（`q63/compact.log`、`compact.exit`、`compact-logs.json`）。アーカイブから展開した検証用コピーには Git の履歴がなく、`git rev-parse HEAD` が終了128になった。`float` 全18構成、`hosted-entry`、両コンパイラのコールバック試験がこの処理で失敗し、`float-release` は検証済みの入力を取得できなかった。初回のログ収集では試験固有のディレクトリも実行単位として数えたため、実行IDで絞り直して初回のログ一覧を保存した。

検証用コピーだけに開始コミットをローカルから取得し、同じ場所の `git rev-parse HEAD` が終了0で `b1d721e` を返すことを確認した。初回と再実行の前後でアーカイブと変更分の3,730ファイルを照合し、コンパイラ、テスト、期待値を変更していない。`float` の各測定のソースハッシュも同じで、以前は空だったコミット ID が全18件で記録された（`q63/git-preflight.json`、`q63/git-repair.json`）。再現時にはコミット ID を取得できる検証用リポジトリを使う。

再実行は **32段全成功、終了0**。Rust 3,830件・その他の各群の合計16,330件、失敗・無視・スキップ・未実施は0。上記の全構成試験とは別集計である。コマンドと集計は `q63/compactb.cmd.txt`、`compactb.log`、`compactb.exit`、`compactb-audit.json`、完全ログ2,709ファイルの一覧とハッシュは `q63/compactb-logs.json`、実体は `q63/s/target/test-logs/20261225T021830034Z-24ba0f93b36f4dfaa6f619bc9c8af073/` 以下にある。
