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
