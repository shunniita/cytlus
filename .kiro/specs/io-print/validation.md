# io-print 検証記録

- 対象リビジョン：`aadb235`（ブランチ `spec/io-print`。以降のコミットは `tasks.md` と `validation.md` の更新のみで、コード・テスト・ドキュメントの実行内容に差分なし）
- 比較開始版：`da9df16`（コンパイラ本体 `src/` は `main` `8a98cb2` と同一）
- 承認済み仕様：
  - [requirements.md](requirements.md)（7項目・32基準、SHA-256 `00fb5d3d82cd33e7fe22bfb7ac51daced9e277e0a391c844fc5cdc068eaff414`）
  - [design.md](design.md)（SHA-256 `d60adc4654758678e348d062a95b470ad59c27063baef9fabc0977f0f94f5614`）
  - [tasks.md](tasks.md)（8グループ・28タスク、承認版 `525f5a2` の SHA-256 `c70425a3783e888b6e241cccbaf4cef3a327b18731dd35501677b2c4ea843f4a`）

## 1. 全34構成マトリクス結果（同一版 `aadb235`）

| 環境 | 構成 | 結果 | 件数 | 証拠ログ |
|---|---|---|---:|---|
| Windows (GCC 16.2 / Clang 23.1 / MSVC 14.44) | 18/18 (`run_compact.ps1` `io-print` 段) | PASS (exit 0) | 18構成全件 PASS | `target/test-logs/20261216T000348375Z-8cea7a13928a48c1baec153a4ec6007d/io-print.stdout.log` |
| WSL Linux ネイティブ (GCC 15.2 / Clang 18.1.8) | 16/16 (`run.py suite`) | PASS (exit 0) | 13,280件 PASS (FAIL 0 / SKIP 0) | `target/test-logs/io-print/final-aadb235-linux/` |
| 合計 | **34/34 構成** | **PASS** | **失敗 0・スキップ 0** | GCC/Clang C99/C11/C17/C23 × O0/O2、MSVC C11 × Od/O2（すべて `-Wunused` 含む厳格警告付き） |

## 2. 開始版互換性・文書検査・単体試験

| 検証項目 | コマンド | 終了コード | 結果 |
|---|---|---:|---|
| 開始版比較（非利用・ヘッダー・ローカル優先・freestanding・`bytes`） | `python3.exe tests/io_print/run.py baseline-compare` | 0 | 7/7 ケースが開始版 `da9df166` とバイト一致 |
| 文書検査一括（`LANGUAGE_SPEC.md`, `TRAITS.md`, `examples/hello.cyt` 含む） | `python3.exe tests/run_docs.py` | 0 | 20/20 PASS（`io` 受理7例×14実行＋拒否3例＋`hello.cyt` 一致） |
| 出力契約テスト（`run_compact.ps1` 30段） | `pwsh -NoProfile -File tests/test_output_contract.ps1` | 0 | PASS |
| Rust 統合テスト (`io_print`) | `cargo test --test io_print` | 0 | 37/37 PASS（ログ：`target/test-logs/io-print/final-aadb235-rerun/io_print.log`） |
| ランタイム単体試験（タスク 5.1–5.4） | `python3.exe -B tests/io_print/verify_runtime.py` | 0 | 全34構成 3,008件 PASS |
| 公開前統合試験（タスク 6.2） | `python3.exe -B tests/io_print/verify_pre_release.py` | 0 | 全34構成 1,260件 PASS |
| Clippy / Format | `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` | 0 | 警告・差分なし（ログ：`target/test-logs/io-print/final-aadb235-rerun/clippy.log`, `fmt.log`） |

## 3. 性能計測（同一版 `aadb235`、GCC C11 `-O2`）

整数連続出力（`i32` 0..9999 を `io.println` で 10,000 回）と長文出力（1KB 文字列を `io.print` で 64 回＝64KB）を個別に計測した（単発計測）。

| 環境 | 整数10,000回連続 (`println`) | 長文64KB (`print`) |
|---|---:|---:|
| Windows (GCC 16.2 `-O2`) | 56.88 ms (58,890 バイト) | 9.37 ms (65,536 バイト) |
| WSL Linux (GCC 15.2 `-O2`) | 11.00 ms (48,890 バイト) | 3.63 ms (65,536 バイト) |

## 4. 標準検証（`tests/run_compact.ps1` 全30段）と環境要因の記録

実行ログ：`target/test-logs/20261216T000348375Z-8cea7a13928a48c1baec153a4ec6007d` および再実行ログ `target/test-logs/io-print/final-aadb235-rerun`

- **初回完走で PASS した 25 段**：
  `snapshot` (130), `arith` (9,564), `gcc-e2e` (130), `clang-e2e` (130), `gcc-e2e-o2` (130), `clang-e2e-o2` (130), `gcc-e2e-c23` (2), `clang-e2e-c23` (2), `contract` (1), `order-contract` (142), `order` (4), `c-interop` (40), `c-scalar-types` (328), `c-float-boundary` (64), `c-buffers-and-strings` (112), `c-callbacks` (72), `msvc-e2e` (130), `msvc-arith` (4,782), `msvc-float` (2), `msvc-c-interop` (10), `msvc-c-scalar-types` (70), `msvc-c-float-boundary` (32), `msvc-c-buffers-and-strings` (28), `msvc-c-callbacks` (18), **`io-print` (18/18)**
- **`python` PATH 修正後の再実行で PASS した 2 段**：
  - `rust`（`cargo test`）：単体 1,803 件＋統合テスト全ターゲット成功（初回ログ：`rust.stdout.log`）。初回に Windows Store スタブ（exit 9009）で失敗した `readonly_array_slices` もネイティブ Python シムで 9/9 PASS（再実行ログ：`target/test-logs/io-print/final-aadb235-rerun/readonly_array_slices.log`）。
  - `compile-time-functions`：32/32 PASS（再実行ログ：`target/test-logs/io-print/final-aadb235-rerun/compile-time-functions.log`）。
- **環境要因により未完走（タイムアウト）となった既存 3 段**：
  - `hosted-entry`：初回は Windows Store スタブで失敗。ネイティブ Python シムでの再実行（ログ：`target/hosted-entry-task6/20261216T005533470057Z/`）では 58件中 56 PASS、2 FAIL（`nonreturn/stop/gcc/c99/O0` および `clang/c23/O2` が `timeout=True`）。
  - `float` / `float-release`：再実行ログ（`target/test-logs/io-print/final-aadb235-rerun/float.stdout.log` および `target/test-logs/float/candidate-20261216T005619021Z-26740/`）では 18件中 16 PASS、2件（`matrix-clang-c11-O2`, `matrix-clang-c17-O0`）の `stop.hosted-left-nested-32` が `timeout=True`（これにより `float-release` は未実行）。
  - いずれも Windows 環境で `abort()` 異常終了プロセスがタイムアウトする既存テスト側の環境要因であり、`io-print` は浮動小数点・`hosted-entry` の生成 C に変更を加えていない（`baseline-compare` 7/7 バイト一致）。

## 5. 要件32基準の対応確認

| 要件 | 基準 | 検証根拠 |
|---|---|---|
| 1. 出力先と値 | 1.1–1.6 | `tests/io_print.rs` (37件), `verify_bytes.py` (756×34), `docs.py` (Hello World) |
| 2. 組み込み型変換 | 2.1–2.4 | `verify_bytes.py` (8整数端点・bool・NUL 含む str), `tests/io_print.rs` (非対応型診断) |
| 3. UTF-8 検証 | 3.1–3.3 | `utf8_fixtures.py` (82件), `verify_runtime.py`, `verify_bytes.py` (不正62件すべて `InvalidUtf8` かつ0バイト) |
| 4. 改行選択 | 4.1–4.4 | `verify_bytes.py` (改行なし・環境標準・LF/CRLF 固定・本文 `61 0A 62` 保持・固定後 Native) |
| 5. 出力用 trait | 5.1–5.5 | `verify_traits.py` (39×34、組み込み10型＋struct/enum・実装回数1回・move 再利用・失敗時改行なし), `tests/io_print.rs` |
| 6. 成功と失敗 | 6.1–6.6 | `verify_failures.py` (24×34、段階別障害・`?`/`errdefer`/`defer`・トラップ後全文残存), `verify_os_interop.py` (Linux SIGPIPE 既定/無視) |
| 7. 既存互換性 | 7.1–7.4 | `baseline-compare` (7/7 バイト一致), `tests/io_print.rs` (freestanding・ローカル優先・未使用 import 依存ゼロ), `verify_os_interop.py` (Windows 外部 C TEXT/BINARY 両モード維持) |

## 6. 未確認範囲・判定

- **未確認範囲**：
  - GitHub Actions 上の Linux / Windows 実機 CI（PR 作成・push 後に確認が必要）。
  - Windows 環境での `hosted-entry` `nonreturn/stop` および `float` `stop-suite` の `abort()` タイムアウト（`io-print` 非依存の環境要因）。
- **技術検証判定**：
  - `io-print` の全28タスク・全32基準・全34構成（Windows 18 + WSL Linux ネイティブ 16）・開始版互換性・文書検査はすべて合格。
  - 正式な人間承認・PR 作成・push・マージは未実施。
