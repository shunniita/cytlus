# 可変長の所有配列の検証記録

証拠の基点は作業用フォルダー `owned-array-20261228-a29d9d1c/` とし、以下の短いパスはここからの相対パスとする。

## 1.1 開始版と実行環境（2026-12-28）

開始版は `spec/owned-array` の `74a4926`。コンパイラのソースと試験は `main` の `a8ee9cc` と同じで、違いは仕様の文書と試作だけである。挙動の変更はないため RED は対象外とする。

`git archive` で開始版を保存し、Windows と WSL Ubuntu でそれぞれ展開して `cargo build --locked --offline --bin cytlusc` を実行した。保存したバイナリはビルド先の外にあり、以後のビルドでは上書きされない。

| 保存物 | SHA-256 |
|---|---|
| `t11b/windows/cytlusc-start.exe` | `05aab2edcba68948da572b182d967ebc89296c3378f541518a9350f3e53d5727` |
| `t11b/wsl-ubuntu/cytlusc-start` | `c63b2943fc1bb4093286eaa00f9f8f9af5a1afc08dd8dc3a14b98fe6db34aed4` |

### 使える構成

| ツール | Windows | WSL Ubuntu |
|---|---|---|
| Rust・Cargo | 1.100.1 | 1.100.1 |
| Python | 3.14.7 | 3.14.4 |
| GCC | MSYS2 ucrt64 16.2.0 | 14.3.0 |
| Clang | MSYS2 ucrt64・clang64 23.1.6 | 18.1.8 |
| MSVC | 19.44.35230（VsDevCmd の x64 環境） | 対象外 |
| AddressSanitizer・UndefinedBehaviorSanitizer | clang64 の Clang だけ利用可 | GCC・Clang とも利用可 |

サニタイザーは、正常例が終了値0、違反例が非0で対応する診断を出す構成だけを利用可とした。そのほかの版と経路は各環境の `*.stdout` と `tool-paths.json` にある。

### 既存の比較と試作

- 所有文字列の公開後の比較（`tests/owned_string/compat.py --through 6.2`）は、両環境とも14,578観測のうち1入力×2プロファイルだけが固定記録と違った。文字列の負の定数添字を拒否する修正（PR #24）より前に固定された入力で、開始版の拒否が正しい。最初の測定はこの差で止まったため（`t11/`、終了値1）、この2観測だけを許す形にして `t11b/` で最後まで測定した。
- 模擬版（hosted・freestanding）と実行時補助の試作を、Windows は GCC・Clang 2種の C99・C11・C17・C23 × O0・O2 と MSVC の C11・C17 × Od・O2、WSL は GCC・Clang の同じ8構成ずつで実行した。正常終了0、未解放での使用終了と確保元の不一致の停止77のいずれも期待どおりだった（Windows 140回、WSL 80回。出力は空）。

再現は、新しいフォルダーへ `t11b/measure.py`・`t11b/wsl-run.sh` と開始版のアーカイブ `source-74a4926.tar` を置き、Windows では `python3 -u measure.py`、WSL では `wsl-run.sh` を実行する。両環境の終了値は0（`t11b/windows-driver.exit`・`t11b/wsl-launch.exit`）。各コマンドと終了値は `commands.json` にある。

## 1.2 開始版と比べる入力と期待結果（2026-12-28）

固定物は `tests/owned_array/start.json.gz`（SHA-256 `d858aca7a35743660ff20f0d5fb89668eb94a85c421fa8409694669002c2614d`）。期待値は 1.1 の Windows 版から一度だけ採取した（`t12/freeze.py`、`t12/capture.log`）。内訳と段階は [README](../../../tests/owned_array/README.md) に記す。

- 既存の試験が実行時に組み立てる入力は、開始版の一時コピーで読み込み処理に書き出しを加えて採取した。単体試験237件と結合試験が成功し、重複を除いた3,297入力を加えた。ライブラリ専用の仮想パスを使う3入力は除いた。
- 公開で変わる3入力×2プロファイルは、開始版ではどれも `array.cyt` の未配置の診断1件だけで拒否される。
- `alloc.Block` の操作列（`t12/block.cyt`）は、生成 C を実行した出力を手計算と照合してから加えた。

| 環境 | 観測数 | 差分 | 自己試験の負対照 | 終了値（比較・自己試験） |
|---|---:|---:|---:|---|
| Windows | 21,758 | 0 | 153,415 | 0・0 |
| WSL Ubuntu | 21,758 | 0 | 153,415 | 0・0 |

自己試験は、観測の欠落・追加、終了値・出力・診断・ヘッダーの破壊、指定外の差、別の入力の差を検出した。ログは `t12/windows-*`・`t12/wsl-*`。Rust のコードは変更していない。
