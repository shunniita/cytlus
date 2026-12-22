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
