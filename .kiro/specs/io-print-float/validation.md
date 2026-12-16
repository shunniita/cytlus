# io-print-float 検証記録

対象は `087420dda32422d7f43dacb16045332665b99e8c`。Task 5.3 は検証と本記録だけを変更し、実装・試験コード・承認状態は変更しない。開始版は `84a3dbb228a7e65546b73c38133f190483a91a2f`。コンパイラ本体 `src/` は `b78fe77` 以降変更されていない。

承認済み契約は [requirements.md](requirements.md) の19基準と [design.md](design.md)。今回の実行コマンド、終了コード、実行環境、ハッシュは `target/test-logs/io-print-float/final53/` に保存する。

## 1. 既存の検証証拠

以下は各タスクで保存した証拠であり、今回の新規実測とは区別する。

| 検証 | 結果 | 保存先（`target/test-logs/io-print-float/` 以下） |
|---|---|---|
| 独立参照実装 | f32 固定82＋乱択10,000、f64 固定78＋乱択10,000。種 `74050945439059`。読み戻し・ASCII・最大長・同種再生成一致 | `ref12/corpus.log`、`f32.jsonl`、`f64.jsonl` |
| 桁生成・ビット分解 | 固定データ・乱択データを整数演算のランタイムへ渡して検証 | `digits21/`、`decode22/` |
| f32 全ビット列 | 512区間、4,294,967,296件。有限値4,278,190,080、NaN 16,777,214、無限大2、失敗0 | `all32/full-run-summary.json`、`full.log`、`review-checks.json` |
| 全探索の成立条件 | 読み戻しは glibc `strtof` と最近接偶数丸め。有限値の最短性は1桁少ない最近接2候補で検証。欠落・重複・古い指紋・失敗済み区間・件数違いを拒否 | `all32/additional-controls.json`、`commands.jsonl`、`manifest.json` |
| 公開 API の34構成 | 68ケース×34構成＝2,312ケース、差分0・構成欠落0。各構成で参照20,160入力を両出力先へ渡し、全関数・改行形式は固定160入力で確認 | `matrix41/summary.json`、`windows/`、`linux/` |
| 小数点カンマのロケール | Windows 18＋Linux 16構成、4ケース×34＝136件。ロケール欠落時の失敗も確認 | `locale42/summary.json`、`windows-full/`、`linux-full-current/`、`linux-missing-system-locale.log` |
| 開始版固定の自己診断 | 22入力で開始版同士は差分0。Cの1バイト破損・比較入力欠落・固定入力欠落を検出。CLIでも欠落・破損を終了コード1で拒否 | `start-selftest/summary.json`、`controls-cli.json` |

全探索の成功根拠は `all32/` の最終結果だけを採用する。`all32-first-run-log-race/` と `all32-initial-pilot/` は全探索成功の根拠に含めない。総当たりの実測経過時間は200.945秒、区間実行時間の合計は2,387.874秒（12並列）だった。

## 2. 19基準の対応

| 基準 | 確認する挙動 | 根拠 |
|---|---|---|
| 1.1 | 接尾辞なし `io.print(1.5)` をf64として受理・出力 | `tests/io_print.rs` の `io_print_float_unsuffixed_literal_uses_f64_and_freestanding_stays_unresolved`、公開API実行試験、文書例 |
| 1.2 | f32/f64、値・共有借用・全改行形式・両出力先 | `io_print_float_public_functions_accept_both_widths_and_generic_borrows`、`verify_float.py` の68ケース×34構成 |
| 1.3 | `T: io.Print` へ両型を渡す | `io_print_float_public_functions_accept_both_widths_and_generic_borrows` を含む標準検証Rust段 |
| 1.4 | 改行・出力先・評価順・成功失敗を維持 | `verify_float.py`、`test_public_float.c` の評価順・本文失敗時改行抑止・障害注入、既存io-print各段 |
| 2.1 | f64のビット一致読み戻し | `ref12` のf64独立参照10,078入力と全34構成の実出力比較 |
| 2.2 | f32精度での最短出力・ビット一致読み戻し | `ref12` の厳密有理数参照10,082入力、`all32` 全ビット列、全34構成 |
| 2.3 | 最少有効桁・最も近い候補 | 厳密丸め区間を求めるf32参照、CPython `repr` によるf64参照、`all32` の短い2候補検査、固定の同距離境界データ |
| 2.4 | 通常表記の整数値に `.0` | 参照固定データ・公開API全構成・言語仕様とtraitの実行例 |
| 2.5 | 通常範囲外で小文字e・正符号と先行ゼロなし | 指数境界前後の固定データ、全構成、文書検査 |
| 2.6 | 最短表記指数が-5以上15以下なら通常表記 | `0.00001`・境界前後・小数の固定データ、全構成、文書検査 |
| 2.7 | ASCII・不要な符号とゼロなし | 参照コーパス自己検査、公開APIの期待バイト列との完全一致 |
| 2.8 | 両型の最大・最小正規化・最小非正規化と符号反転 | 固定160入力に含め、全34構成とランタイム単体で検証 |
| 3.1 | 符号・ペイロードによらず `NaN` | 両型の固定NaN、全34構成、f32全16,777,214 NaNビット列 |
| 3.2 | 正負の無限大を `inf` / `-inf` | 両型固定データ、全34構成、f32全探索の2件 |
| 3.3 | 正負のゼロを `0.0` / `-0.0` | 固定データ、符号を含むf32全探索、全34構成 |
| 4.1 | 全対応OS・コンパイラ・規格・最適化で同じ本文 | Windows18＋WSL Linuxネイティブ16構成で期待バイト列比較。改行は各指定の期待値で比較 |
| 4.2 | 小数点カンマのロケールでも同じ表記 | `verify_float_locale.py`、Windows `German` とLinux `de_DE.UTF-8`、4ケース×34構成 |
| 5.1 | freestandingでは同梱io未解決 | `io_print_float_unsuffixed_literal_uses_f64_and_freestanding_stays_unresolved`、開始版拒否入力、文書拒否例 |
| 5.2 | 非利用時の生成C・依存を維持 | 開始版22入力比較（生成C18＋拒否4）、到達性と補助名のRust試験、固定証拠の破損検出 |

## 3. 今回の最終検証（同一版 `087420d`）

標準検証の前に、実体のCPythonをPATHの先頭へ置いた。`python3` で取得した実体は `C:\Users\Astromeda\AppData\Roaming\uv\python\cpython-3.14-windows-x86_64-none\python.exe`（3.14.7）。Windows Storeの `python` スタブを使わず、`PYTHONUTF8=1` とした。

```powershell
$env:PYTHONUTF8='1'
$py=python3 -c "import sys;print(sys.executable)"
$env:Path="$(Split-Path $py);C:\msys64\ucrt64\bin;$env:Path"
pwsh -NoProfile -File tests/run_compact.ps1
```

| 検証 | 終了コード | 結果・証拠 |
|---|---:|---|
| 標準検証30段 | 0 | 単独で1回実行し全段成功。Rust 3,359件、io-print Windows18構成を含む。`final53/compact.log`、`compact.exit` |
| Windowsの全構成 | 0 | GCC/Clang C99・C11・C17・C23×O0/O2、MSVC C11×Od/O2。18/18成功・欠測0。標準ログ内 `io-print/summary.json` |
| WSL Linuxネイティブの全構成 | 0 | WSL内で `cargo build --bin cytlusc` 後、GCC/Clang C99・C11・C17・C23×O0/O2。16/16成功・欠測0。`final53/linux.log`、`linux.exit`、`linux/summary.json` |
| 開始版比較 | 0 | 22入力、差分0（生成C18＋拒否4）。`final53/compare.log`、`compare/summary.json` |
| 文書チェッカー一括 | 0 | `python -B tests/run_docs.py`、20/20成功。`final53/docs.log`、`docs.exit`。詳細ログ先も同ログ内に保存 |
| Clippy | 0 | `cargo clippy --all-targets -- -D warnings`、警告なし。`final53/clippy.log`、`clippy.exit` |
| 整形 | 0 | `cargo fmt --check`、差分なし。`final53/fmt.log`、`fmt.exit` |
| 証拠の整合 | 0 | 30段・34構成を集計し、全探索の抽出ランタイム・ドライバー・検証器のSHA-256が現行ソースと一致。`final53/metadata.json`、`metadata.log` |

標準検証の完全なログは `target/test-logs/20261216T105204804Z-7fcd4ae0ae3f42eea3a0085fca0a7da1/`。各段の標準出力・標準エラーを保存した。今回の30段は再実行の寄せ集めではなく、上記1回の実行ですべて成功した。

Linuxの実行コマンドは次のとおり。各構成のコマンド・終了コード・生の出力バイトは `final53/linux/` 配下の `commands.jsonl`、件数は各 `results.json` に残す。

```powershell
wsl -e bash -lc 'cd /mnt/c/Users/Astromeda/Documents/GitFiles/cytlus && cargo build --bin cytlusc && python3 -B tests/io_print/run.py suite --evidence-dir target/test-logs/io-print-float/final53/linux'
```

Windowsコンパイラを同じ版で明示的にビルドしてから比較した。

```powershell
cargo build --bin cytlusc
python -B tests/io_print/float_baseline.py compare --baseline target/test-logs/io-print-float/start-84a3dbb --compiler target/debug/cytlusc.exe --output target/test-logs/io-print-float/final53/compare
```

標準検証のWindows18構成と今回のLinux16構成により、浮動小数点68ケース×34＝2,312ケースとロケール4ケース×34＝136ケースを含む全構成が成功した。全出力関数、両出力先、改行指定、評価順、本文失敗時の改行抑止も各構成で確認した。Linuxのロケールは `de_DE.UTF-8`、Windowsは `German` を実際に設定し、設定失敗をスキップ扱いにしない。

## 4. 性能計測

[io-print 検証記録の性能計測](../io-print/validation.md)と同じGCC C11・`-O2`、標準出力をパイプで捕捉する単発実行で計測した。整数は `i32` の0..9999、浮動小数点はf64の `1.5` を、それぞれ `io.println` で10,000回出力する。プロセス起動と出力捕捉を含み、変換・Cコンパイル・証拠ファイル保存は計測区間に含めない。目標値・合否のしきい値は設けない。

| 環境 | 整数10,000回 | f64 10,000回 | 出力バイト数（整数 / f64） |
|---|---:|---:|---:|
| Windows、GCC 16.2.0 | 57.04 ms | 55.78 ms | 58,890 / 50,000 |
| WSL Linuxネイティブ、GCC 15.2.0 | 11.60 ms | 14.85 ms | 48,890 / 40,000 |

全4実行で終了コード0、標準エラー0バイト、標準出力は独立に組み立てた期待バイト列と完全一致した。Windowsは環境標準CRLF、LinuxはLFなのでバイト数が異なる。これは単発かつ `1.5` 固定の測定であり、任意のf64値に対する性能の分布は測っていない。

再現入力・生成C・実行バイナリ・出力・入力と出力のSHA-256・正確な実行コマンド・終了コードは `final53/bench-windows/` と `final53/bench-linux/`。実行器は `final53/benchmark.py`、結果は各 `summary.json`、全コマンドは各 `commands.json` に保存した。両OSの入力ハッシュも一致する。

```powershell
python -B target/test-logs/io-print-float/final53/benchmark.py
wsl -e bash -lc 'cd /mnt/c/Users/Astromeda/Documents/GitFiles/cytlus && python3 -B target/test-logs/io-print-float/final53/benchmark.py'
```

## 5. 未確認範囲と判定の範囲

- GitHub Actions上のLinux・Windows実機CIは未確認。今回はpush・PR作成・リモートCIの起動を行っていない。WSLでのLinuxネイティブ実行とリモートCIは区別する。
- f32の全ビット列は既存の成功記録を再利用し、現行の抽出ランタイム・ドライバー・検証器との指紋一致を今回確認した。f64は固定・乱択・境界データと独立参照で検証しており、全2^64ビット列の総当たりは行っていない。
- Task 5.3の技術検証は全19基準に根拠を対応づけ、必要なローカル検証が成功した。本記録は正式承認・マージ・公開・feature全体の判定を代行しない。
