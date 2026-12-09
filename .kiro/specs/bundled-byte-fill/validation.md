# バイト列初期化 (`bytes.fill`) の実装・統合検証記録

## 対象と版

- **機能**: `bundled-byte-fill` (`bytes.fill(data: &mut [u8], value: u8)`)
- **開始版**: `1d2ed3b` (`origin/main`)
- **Task 1 コミット**: `8877725` (`src/stdlib/bytes.cyt`, `tests/e2e/cases/bytes_fill.cyt`, `tests/snapshot/expected/bytes_fill.c`, `.kiro/specs/bundled-byte-fill/tasks.md`)
- **Task 2 コミット**: `2ef42e0` (`tests/modules_cli.rs`, `docs/LANGUAGE_SPEC.md`, `README.md`, `README.ja.md`, `.kiro/specs/bundled-byte-fill/tasks.md`)
- **検証記録初版コミット**: `4e23c774`（`.kiro/specs/bundled-byte-fill/{spec.json,validation.md}`, `.kiro/steering/roadmap.md` のみ追加、ソース・テスト無変更）
- **検証用 CLI (`cytlusc.exe`) SHA-256**: `target/debug/cytlusc.exe` `cefd4cd4a0bde9eb059c8506acbc05a12d24e719f0cbaf63e84fe72d14d9c8fd`（`float` 検証時にビルドした `target/release/cytlusc.exe` は `65270fd96c818d92056d5cb0d489f18c7c2576d767eefdc6617af43b337404e4`）
- **Rust 本体と Cargo 定義**: `1d2ed3b` から `Cargo.toml`・`Cargo.lock`・`src/**/*.rs`（全 126 ファイル）への変更なし（`git diff 1d2ed3b -- Cargo.toml Cargo.lock "src/*.rs" "src/**/*.rs"` が空）。
- **承認状態**: `workflow-delegation.md` に基づく仮承認（`human_reviewed: false`）。正式承認・公開は保留。

## RED → GREEN 証跡

- **RED（実装前 `1d2ed3b`）**: `bytes.fill(&mut a, 9)` を含む入力を `cytlusc.exe` で変換すると、終了コード `1`、標準出力 0 バイト、標準エラー出力 `error: undefined function \`fill\``（4行11列）で失敗した（`target/baseline-byte-fill/red_fill.stderr`）。
- **GREEN（実装後）**: `src/stdlib/bytes.cyt` に `pub fn fill(data: &mut [u8], value: u8)` を追加後、スナップショット生成・32 構成実行・CLI 結合テストがすべて通過した。

## 互換比較（開始版 `1d2ed3b` との生成 C バイト完全一致）

`bytes.fill` を呼ばないプログラムで生成 C が変化しないことを、`1d2ed3b` 時点の保存出力（`target/baseline-byte-fill/`）と実装後出力（`target/baseline-byte-fill/compat_verify.log`）のバイト数・SHA-256 照合で確認した。

| 対象 | プロファイル | バイト数 | 開始版 / 実装後 SHA-256 | 一致 |
|---|---|---|---|---|
| `bytes.find` のみ (`tests/e2e/cases/bytes_find.cyt`) | hosted | 3730 | `9912322eac42ac02a10a15b4b176c766c6d34d4dad01ae252b5c11c4b0e3f19a` | 完全一致 |
| `bytes.find` のみ (`tests/e2e/cases/bytes_find.cyt`) | `--freestanding` | 3391 | `d59138bac3ed05903da60b307fc245b5b7551311dd8bacc624d0c8fa4007ede2` | 完全一致 |
| 未使用 `import bytes;` | hosted | 747 | `6638ef6e6de2c0b79e0fdb947b16932e50c8c7c12174e25848c1f85def98f967` | 完全一致 |
| 未使用 `import bytes;` | `--freestanding` | 350 | `6d20ee20801e2bebee2b44249cacb7b3888ea7c5336eddfa43a23a48117d2fa2` | 完全一致 |

## 32 構成マトリクスと実行検証

GCC 16.2.0 / Clang 23.1.6 × C99 / C11 / C17 / C23（`-include tests/e2e/c23_reserved_name_probe.h` 付き）× `-O0` / `-O2` × hosted / `--freestanding`（`-pedantic-errors -Wall -Wextra -Werror` 等、freestanding は `-ffreestanding -fno-builtin -c` の上で `cytlus_trap_handler` のみリンク）で以下を確認した。

- **`tests/e2e/cases/bytes_fill.cyt`**: 32/32 構成で警告 0・終了コード `0`。freestanding 出力の `#include` は `<stdint.h>` と `<stdbool.h>` のみ（`abort`・`<stdio.h>`・`<stdlib.h>`・`<limits.h>`・`malloc` なし）。
- **freestanding 停止契約 (`trap_fill.cyt`)**: 動的範囲外部分スライス `&mut frame[2..hi]`（`hi = 5`）を `--freestanding` で出力し、GCC・Clang とも `cytlus_trap_handler` 経由で終了コード `42`（通常終了 `0` と区別）で停止。
- **言語仕様掲載例 (`docs/LANGUAGE_SPEC.md` `<!-- byte-fill-example: guide -->`)**: 機械抽出したソース（SHA-256 `a18b8f4df33e4601b8a96eb5729c4406377e665f09b8a818efee2194b86447a0`）が 32/32 構成で警告 0・終了コード `0`（`target/baseline-byte-fill/docs_matrix.log`）。freestanding の `#include` は `<stdint.h>` と `<stdbool.h>` のみ。
- **ローカル `bytes.cyt` 上書きの実行確認**: 要素を `77` で埋めるローカル `bytes.cyt` を置き、hosted / `--freestanding` の両方を GCC (`-std=c99 -O2`) で実行して終了コード `0`（`77` が書き込まれること）を確認（`target/baseline-byte-fill/docs_matrix.log`）。

## 要件 1.1〜2.3 の対応表

| 要件 | 確認内容と根拠 |
|---|---|
| 1.1 | `src/stdlib/bytes.cyt` に `pub fn fill(data: &mut [u8], value: u8)` を定義。`bytes_fill.cyt` で配列全体・可変部分範囲・既存 `&mut [u8]` からの再借用/転送を実行し、`tests/modules_cli.rs`（`bundled_byte_fill_rejects_immutable_and_readonly_slice_arguments`）で不変配列（``cannot create mutable reference to immutable place `a` ``）および読み取り専用スライス（`reference argument access does not match the parameter`）の拒否を hosted/freestanding で確認。 |
| 1.2 | `bytes_fill.cyt` で `[90, 12, 34, 99]` の `&mut frame[1..3]` を `255` で埋めた後の両隣 `[0]=90`, `[3]=99` の保持と、`for v in 0..256` による `0..=255` 全 `u8` 値の書き込み・読み戻し・隣接保持を 32 構成で確認。 |
| 1.3 | `bytes_fill.cyt` および `docs/LANGUAGE_SPEC.md` 掲載例で先頭 `0..0`・中間 `2..2`・末尾 `4..4` および `&mut slice[slice.len..slice.len]` の長さ 0 有効範囲を実行し、トラップせず元要素が変わらないことを確認。 |
| 2.1 | `bytes_fill.cyt` と掲載例が hosted / `--freestanding` の全 32 構成でヒープ確保・追加外部関数なしに動作し、freestanding 出力の `#include` が `<stdint.h>` と `<stdbool.h>` のみであることを確認。範囲外スライス時の `cytlus_trap_handler` 停止（終了コード `42`）を GCC・Clang で確認。 |
| 2.2 | `tests/modules_cli.rs`（`bundled_byte_fill_respects_exact_case_local_override_and_missing_function`）で、`Bytes.cyt` 無視による同梱版利用、ローカル `bytes.cyt` に `fill` が無い場合の終了コード `1`（空標準出力・`fill` 診断、同梱版で補わない）、ローカル別実装 `fill` の生成 C 反映と実行結果（`docs_matrix.log`）を確認。 |
| 2.3 | `tests/modules_cli.rs`（`bundled_byte_fill_is_omitted_when_unused_or_only_find_is_called`）で未使用時と `bytes.find` のみ使用時に `fill` が出力されないことを確認し、さらに `compat_verify.log` で開始版 `1d2ed3b` と 4 通りすべてバイト・SHA-256 完全一致することを確認。 |

## 複雑度計測 (`cccc`)

- 対象: `tests/modules_cli.rs`（`cccc.exe --no-cache --table tests/modules_cli.rs`）
  - **変更前**: 1 file, 15 functions, parse errors = 0, cognitive sum = 23 (max = 15), cyclomatic sum = 24 (max = 6)
  - **変更後**: 1 file, 19 functions, parse errors = 0, cognitive sum = 30 (max = 15), cyclomatic sum = 34 (max = 6)
  - 新規追加テスト関数の個別値: `run_cytlusc_profile` (cog=2, cyc=2)、`bundled_byte_fill_respects_exact_case_local_override_and_missing_function` (cog=3, cyc=4)、`bundled_byte_fill_rejects_immutable_and_readonly_slice_arguments` (cog=1, cyc=2)、`bundled_byte_fill_is_omitted_when_unused_or_only_find_is_called` (cog=1, cyc=2)。
- **未計測対象**: Cytlus ソースファイル（`src/stdlib/bytes.cyt`, `tests/e2e/cases/bytes_fill.cyt`）は `cccc` 非対応拡張子のため未計測。

## 標準検証と単独完走・未確認範囲

- **標準検証 (`pwsh -NoProfile -File tests/run_compact.ps1`、`8877725` に Task 2 変更を適用した `2ef42e0` / `4e23c774` と同一ソース・テスト作業ツリー)**:
  - ログ: `target/test-logs/20261201T120846449Z-3fa0a50d43d8459ea1ead55f84ba29a6/`
  - **12/16 段が終了コード `0`**: `rust` (2,783 passed, 0 failed), `snapshot` (127/127), `arith` (9,564/9,564), `gcc-e2e` (127/127, `bytes_fill` 含む), `gcc-e2e-o2` (127/127), `clang-e2e-o2` (127/127), `gcc-e2e-c23` (1/1), `clang-e2e-c23` (1/1), `contract` (1/1), `order-contract` (142/142), `order` (4/4), `compile-time-functions` (32/32)。
  - 注記: テスト環境では `C:\Program Files\Tesseract-OCR` 等の先行 DLL が `gcc` (`cc1.exe`) と競合するため、これを除いたクリーン `PATH`（`C:\msys64\ucrt64\bin` 優先）で検証した。
- **単独実行で通過した残り 4 段（計 16/16 段確認、一括完走とは区別して記録）**:
  - `clang-e2e`（`2ef42e0` と同一内容作業ツリー）: `run_compact.ps1` 中は 126/127 PASS（`bytes_fill` は通過、`42_min_div_neg1_i8_trap_direct` が 5 秒で一過性タイムアウト）。クリーン `PATH` 下の単独再実行 `pwsh -NoProfile -File tests/e2e/run_e2e.ps1 -Compiler clang`（`target/baseline-byte-fill/clang_e2e_clean.log`）で **127/127 PASS（終了コード `0`）**。
  - `hosted-entry`（`2ef42e0` と同一内容作業ツリー）: `run_compact.ps1` 中は 56/58 PASS（`nonreturn/stop/gcc/c99/O0` と `clang/c23/O2` が既定 `-NonreturnTimeout 0.5` 秒を超過）。事前単体観察でも `abort()` によるプロセス終了まで約 `2.73` 秒（2,734 ms、`exit=-1073740791`）要し、`-NonreturnTimeout 5.0` を指定した単独再実行（`target/baseline-byte-fill/hosted_entry_clean.log`、ログ `target/hosted-entry-task6/20261201T130117495630Z/`）の保存ログ実測所要時間は `2.317` 秒 / `2.320` 秒（終了コード `3221226505` = `-1073740791`）で **58/58 PASS（終了コード `0`）** となった。
  - `float`（`4e23c774`）: 先行 `run_compact.ps1` 時は Antigravity の標準入力パイプ継承により子 `git rev-parse HEAD` が 180 秒タイムアウト（`run_compact.ps1` 内 `float` 上限 600 秒超過で終了コード `-1`）していたが、`4e23c774`（`2ef42e0` から文書・メタデータのみ変更、`Cargo.toml`・`Cargo.lock`・`src/**/*.rs` 変更なし）上で標準入力クローズ付きラッパー経由の単独実行 `tests/float/run_float.ps1` を完了し、`qualified float candidate cells=16 calibrations=2`（**18/18 PASS、終了コード `0`**、ログ `target/test-logs/float/candidate-20261202T010005699Z-38480/`、標準出力保存 `target/baseline-byte-fill/float-4e23c774.stdout.log`）を確認した。
  - `float-release`（`4e23c774`）: 上記候補ログを渡して標準入力クローズ付きラッパー経由で `tests/float/test_release.ps1 -CandidateLog target/baseline-byte-fill/float-4e23c774.stdout.log` を単独実行し、**55/55 PASS（終了コード `0`**、ログ `target/test-logs/float/release-tests-20261202T013557361Z-13736/`）を確認した。
- **未確認範囲**:
  - Windows 上の標準検証 16 段のうち 4 段（`clang-e2e`・`hosted-entry`・`float`・`float-release`）は上記どおり単独実行での確認である（`hosted-entry` は `-NonreturnTimeout 5.0` 指定）。
  - Linux・macOS では実行していない。
  - 正式な人間承認・公開（`human_reviewed: false`）は保留。

## 仕様ハッシュと機械検査

- `requirements.md`: `e23c71a5ffb0304d6d7ed972ba74f3377962fd1d4c3876cadc34dbfeba0fcf54`（`spec.json` 一致）
- `design.md`: `0d00173caa6f81f03b3a5caec809a362736a51e28b2db2c5fe3ace89a65f0cb0`（`spec.json` 一致）
- `tasks.md`（完了チェックボックスを未完了へ正規化した UTF-8 LF）: `451f2795c83bfb409fc34016ce5eb56b23b08a05eaee1332e4ce1eec2d53bc29`（`spec.json` 一致）
- 追加・変更箇所に対する `TBD|TODO|FIXME|HACK|XXX` および機密情報パターン検索は 0 件。

## 独立統合検証 (`kiro-validate-impl`)

- **DECISION**: `GO`（`kiro-verify-completion` 判定: `VERIFIED`。ローカル技術統合検証の完了のみを示し、仮承認 `human_reviewed: false` に基づく正式人間承認・`main` マージ・リリース公開は別途保留）
- **要旨**:
  - 独立・読み取り専用検証エージェント（`Feature Integration Validator (bundled-byte-fill GO)`）にて、要件 6/6 項目（1.1〜2.3）の網羅、設計との整合、境界監査（`Cargo.toml`・`Cargo.lock`・`src/**/*.rs` 全 126 ファイル不変）、仕様 3 文書ハッシュ一致、`TBD|TODO|FIXME|HACK|XXX`・機密情報 0 件、`cccc` 実測値一致、スモーク実行・32 構成マトリクス・ガイド掲載例・開始版 `1d2ed3b` 互換バイト一致、および標準検証全 16/16 段のオンディスク証跡を照合・確認した。
  - 標準検証の内訳は、一括 `run_compact.ps1` の 12/16 段パス（`rust` 2,783 / `snapshot` 127 / `arith` 9,564 / `gcc-e2e` 127 / `gcc-e2e-o2` 127 / `clang-e2e-o2` 127 / C23 各1 / `contract` 1 / `order-contract` 142 / `order` 4 / `compile-time-functions` 32）と、単独実行の残り 4/16 段パス（`clang-e2e` 127/127、`hosted-entry` `-NonreturnTimeout 5.0` 58/58、`4e23c774` 上の `float` 18/18 `qualified`、`float-release` 55/55 PASS）。
  - `cargo fmt --check`・`cargo clippy --all-targets --offline -- -D warnings` とも終了コード `0`。技術的な未解決欠陥はない（Linux・macOS 未検証、正式な人間承認 `human_reviewed: false` は保留）。
