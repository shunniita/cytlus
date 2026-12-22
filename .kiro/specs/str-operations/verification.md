# str-operations 検証記録

## Task 1.1 — 環境と基準版の固定

2026-12-22 実測。対象 checkout は `7519e8c069cadc5a4e0a7194a73dfa6679229372`。
基準は統合版 `ffe4857075591a0a278b90d4c71b0c2bab48be9c` を `git archive` で独立展開したソースであり、checkout の `src/`・`Cargo.toml`・`Cargo.lock` との差分は空だった。
仕様承認や後続タスクの完了判定とは別の、挙動を変えない直接検証である。

証拠ルート（後続タスクでも保持）:
`%USERPROFILE%/AI-Temp/work/str-operations-1.1-20261222-173740/`

| 保存物 | SHA256 |
|---|---|
| `baseline/windows/cytlusc.exe` | `E4D77EC0D10BABFE7F2A7CF403400832B28CF3514C219D537FCE954EAC1EBD30` |
| `baseline/linux/cytlusc` | `7FB06B926A1351DD487AC5ADA70BD9AF210BE3EF8198583E241720CD4821B6F6` |
| `source.tar` | `28CA18D27BD333E58C6533A0213C359192DDC1BBBB169DF8B7E6BD9E6A3EF45A` |

両バイナリは `cargo build --release`（各終了値0）で別々に生成した。ビルド用 `source/target/` と上記保存コピーを区別し、比較では保存コピーを使う。完全ログは `windows-build.log`・`linux-build.log`、終了値は同名 `.exit` に保存した。WSL ではログインシェルで既存の Cargo PATH を取得する。

### 環境

| ツール | Windows | WSL Ubuntu 26.04.1 LTS / x86_64 |
|---|---|---|
| Rust / Cargo | 1.100.1 / 1.100.1、x86_64-pc-windows-msvc | 1.100.1 / 1.100.1、x86_64-unknown-linux-gnu |
| Python | `%USERPROFILE%/.local/bin/python3.exe` 3.14.7 | python3 3.14.4 |
| PowerShell | 7.7.1 | 7.7.0 |
| GCC | MSYS2 ucrt64 16.2.0 Rev7 | 15.2.0 |
| Clang | ucrt64 / clang64 とも23.1.6 | 未導入（command not found） |
| MSVC | cl 19.44.35230、ツールセット14.44.35207 | 対象外 |

詳細は `windows-tools.log`・`linux-tools.log`・`msvc-version.log`。Windows の検証PATHは `C:/msys64/ucrt64/bin;C:/msys64/clang64/bin` を先頭に追加した。Python の一般名は環境により実体が異なるため、Windowsケース実行は上記実体を明示する。

空の `int main(void) { return 0; }` を各サニタイザーでビルドし、成功時だけ実行した。

| 構成 | ASan build/run | UBSan build/run |
|---|---|---|
| Windows ucrt64 GCC | 1 / 未実行（libasan欠落） | 1 / 未実行（libubsan欠落） |
| Windows ucrt64 Clang | 1 / 未実行（runtime thunk欠落） | 0 / 0 |
| Windows clang64 Clang | 0 / 0 | 0 / 0 |
| Windows MSVC | 2 / 未実行（ASan runtime thunk lib欠落） | このツールでは試行対象外 |
| Linux GCC | 0 / 0 | 0 / 0 |
| Linux Clang | 127 / 未実行（コンパイラ未導入） | 127 / 未実行 |

完全ログは `*-address-build.log`・`*-undefined-build.log` と成功構成の `*-run.log`、Windows集計は `windows-sanitizers.json`。MSVCの実行試行は成果物がなく9009であり、サニタイザー実行成功には数えない。これは環境可用性の確認であり、文字列操作の境界検証や検出能力の検証は後続タスクで行う。

### 名前付き定数と移動検査

`cases.py` は基準CLIへ渡す入力、生成C、標準エラー、終了値を保存する。`const K: i32 = 1` を読む本体と、`let mut x: i32 = 0; x = K;` を行う本体について、通常関数・実体化した汎用関数・呼び出される無名関数の3種類を実行した。

各組合せで move 型 `Handle` を `eat(h); eat(h);` と二重消費する入力は終了値1かつ `use of moved value`、生成Cなし。2回目の消費だけを取り除いた正例は終了値0かつ生成Cあり。Windows・Linuxとも12/12成功した（各6拒否・6受理）。完全な入力は `regular-*.cyt`・`generic-*.cyt`・`closure-*.cyt`、診断とSHA256は `windows-cases.json`・`linux-cases.json`、生成結果は各プラットフォーム接頭辞の `.c`・`.stderr`。

既存の `tests/move_types.rs::named_constants_do_not_disable_ownership_checks` も Windows全試験およびLinux対象実行で成功した。同試験は定数の読み取り・直接代入を含む8本体×3種類について正例と拒否例を検査し、拒否診断の件数1と正確なspanを照合する。

### 品質ゲートと適用範囲

| コマンド | 対象 | 終了値 / 証拠 |
|---|---|---|
| `cargo fmt --check` | checkout 7519e8c / Windows | 0 / `windows-fmt.log`・`.exit` |
| `cargo clippy --all-targets -- -D warnings` | 同上 | 0 / `windows-clippy.log`・`.exit` |
| `cargo test` | 同上 | 0 / `windows-test.log`・`.exit` |
| `cargo test --test move_types named_constants_do_not_disable_ownership_checks -- --exact` | ffe4857 archive / Linux | 0、1 passed / `linux-targeted.log`・`.exit` |

Windowsの3ゲートは直列実行。Linux対象試験はWindows完了後に直列で再確認した。Linux全標準検証と1,191入力×2環境の固定比較は本タスクでは実施せず、Task 1.2以降に残す。初回のPython呼出しとWSL非ログインシェル呼出しは環境PATHで失敗し、実体指定・ログインシェルで修正して上記成功を得た。

対応する契約は要件1.6・4.1・8.2、設計 Testing Strategy 1–2。本タスクは借用文字列の保護処理を実装せず、前提となる既存move検査と環境を固定する。変更はこの検証記録のみで、REDおよびコード複雑度測定は非挙動変更・コード変更なしのため対象外。

## Task 1.2 — 既存入力と段階別期待の固定（2026-12-22）

Task Brief: 内部リンケージ変更後の埋込入力・依存を復元して終了値・診断・生成C・ヘッダーの全バイトを照合し、Task 2.2 / 2.4 の許容変更と独立した新規受理の期待を先に固定する。対象は要件6.1・7.4・8.1・8.2・8.3、設計 Testing Strategy 1。

`tests/str_operations/compat.py` と同ディレクトリの README を追加した。基準 `tests/c_internal_linkage/compat/after.json.gz` の SHA256 は `b79831b797c478938c3eb132f3c8f286a4cf254e778cbde21176df1cdfdc6981`。1,196ファイル、1,191入力×hosted/freestandingの2,382観測、受理1,680件、ヘッダー319件を固定する。旧Runnerと同じ344観測でヘッダーを要求し、拒否25件でヘッダーが出ないことも比較する。復元は既存Runner、読み込みは `load_inventory(path=...)` を再利用し、実行結果は標準出力・診断・ヘッダーとも生バイトで取得する。既存scratchの古いヘッダーを実行前に除去する。

Task 1.2は全件不変。Task 2.2では `tests/char_type/compat/docs/blocks/STD/007.cyt` の両profileだけをOrd拒否から受理へ切り替え、残り2,380件を不変とする。Task 2.4は追加0件で同じ期待を維持する。基準の for-each 拒否は `Box<i32>` の走査のみで、設計が示す `range_foreach.rs` の文字列拒否はRust内部試験のため基準外。基準のファイルに `strview` の綴りはない。新規受理時のC内容制約と、元入力の終了値0および `selected == first` で「先」の選択を観測する追加プローブを実装した。文字列の新規受理そのものはTask 2.2以降の検証対象であり、今回の基準では拒否を維持する。

証拠フォルダーは `%USERPROFILE%/AI-Temp/work/str-operations-1.2-20261222-compat/`。保存コンパイラは Task 1.1 の `baseline/windows/cytlusc.exe` と `baseline/linux/cytlusc` を使用。WindowsはPython実体とUCRT64/Clang64のPATH、Linuxは `wsl -d Ubuntu bash -lc` を使い、全比較を直列実行した。

| 検証 | 結果とログ |
|---|---|
| `python3 tests/str_operations/compat.py <saved-compiler> --through 1.2 --scratch <evidence>/windows` | exit 0、2,382件、差分0。`windows.log`、`windows.exit`、`windows/{summary,observations}.json` |
| WSLの同じ比較（`run-linux.sh`） | exit 0、2,382件、差分0。`linux.log`、`linux.exit`、`linux/{summary,observations}.json` |
| `python3 tests/str_operations/compat.py --self-test --scratch <evidence>/self-test` | exit 0、正常2,382件受理、1バイト変更・観測欠落・終了値変更など9,847負例検出。`self-test.log`、`.exit` |
| `python3 -O ... --self-test ...` | 意図したexit 1。assert無効化による偽成功を明示的に拒否。`optimized-python.log`、`.exit` |
| `check_integer_oracle.py`（証拠フォルダー内） | exit 0。整数minの同形入力を両profileで生成し、C内容4tokenの実在と削除8件の検出、元入力と選択値プローブのC実行4件exit 0を確認。`integer-oracle.log`、`.exit`、`integer-oracle/*.run.json` |
| `cccc --no-cache --table tests/str_operations/compat.py` とJSON出力 | exit 0。file_count=1、function_count=10、parse_error_count=0。self_testは認知17/循環10、mainは認知14/循環12。`cccc-table.log`、`cccc.json`、各`.exit` |
| `git diff --check`、追加2ファイルのLF・末尾改行 | 成功 |

Rustソースの変更はなく、Task 1.1の同一Rustに対するWindows `cargo fmt --check`・`cargo clippy --all-targets -- -D warnings`・`cargo test` の完全ログを再利用する。言語動作を変えない比較ハーネスの追加のためコンパイラ挙動のREDは対象外。比較器の失敗側は上記の破損・欠落負例で確認した。基準版と内部リンケージ変更後記録との差は両OSで0件であり、PR #15に起因する追加差分はなかった。

ヘッダー要求条件を既存Runnerと一致させた後に全比較を再実行した。WSLの初回ラッパーでは終了値ファイルが空になる引用問題があったため、実ファイルの `run-linux.sh` で最終再実行し、明示的なexit 0を保存した。基準の再生成・tasks.mdの変更・コミット・承認状態の変更は行っていない。
