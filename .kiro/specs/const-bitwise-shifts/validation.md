# 統合検証記録 (`const-bitwise-shifts`)

## 1. 検証対象と暫定承認状態

- **対象ブランチ**: `feat/const-bitwise-shifts`
- **基準ベースライン**: `1d2ed3b0` (`1d2ed3b00c85f772806dc24e3e63954eeec40bfb`)
- **検証済み実装 HEAD**: `877ed624`（`#[cfg(test)]` 配下の clippy 指摘修正を含め、実機計測・統合監査を実施した同一リビジョン）
- **実装コミット履歴**:
  - `ee515dca` — `docs(const-bitwise-shifts): 要件・設計・実装計画の仕様を追加`
  - `d2043f35` — `feat(const-bitwise-shifts): 定数評価へのビット演算・シフト対応と単体・結合テストを実装`
  - `d070b970` — `test(const-bitwise-shifts): 仕様書更新・32構成Cパリティ/ガイド/互換比較・CIを追加`
  - `877ed624` — `test(const-bitwise-shifts): evaluate_tests の clippy 指摘を修正`
- **凍結参照バイナリ**:
  - ベースライン CLI (`1d2ed3b0`): `target/const-bitwise-shifts/baseline-cytlusc.exe` (SHA-256: `2dd2dbfa91d3c1ae1011520864c78ce8d8eb890dcd7d701d990540905aa3ecb0`)
  - 現行 CLI (`877ed624`): `target/debug/cytlusc.exe` (SHA-256: `96bc9b4fc430fa0a6dbba8a1b126bb328e48746d403cc6cf5c0e1bfb827b7b12`)
- **承認状態**: 継続実施の委任に基づく暫定完了（`human_reviewed: false`）。正式な人間承認、リモートへの push、PR 作成、および `main` へのマージは保留中。

## 2. 変更概要と境界遵守

- **実装範囲**:
  - `src/semantic/const_eval/ir.rs`: 単項 `UnaryOp::BitwiseNot` および二項 `BinaryOp::{BitwiseAnd, BitwiseOr, BitwiseXor, ShiftLeft, ShiftRight}` を追加。
  - `src/semantic/const_eval/check.rs`: `check_syntax` で上記 6 演算子を許可（複合代入 `&=`/`<<=`/`>>=` や `as` 等の禁止構文は拒否維持）し、`lower` で `bitwise_plan_at` フォールバック解決を追加。
  - `src/semantic/const_eval/evaluate.rs`: 64 ビット境界まで安全な 2 の補数マスク（`bit_mask`, `to_bits`, `from_bits`）、ビット演算（`eval_bitwise`）、左折り返しシフト・符号付き算術/符号なし論理右シフト・`0 <= rhs < W` の事前範囲検査および評価時診断 `"constant evaluation shift count out of range"`（`eval_shift`, `shift_count_out_of_range`）、非短絡評価順を実装。
- **非変更境界の確認**:
  - `src/` 配下の変更は `src/semantic/const_eval/{ir.rs, check.rs, evaluate.rs}` とそのユニットテスト `src/semantic/const_eval/{check_tests.rs, evaluate_tests.rs, length_tests.rs}` に限定されており、`src/semantic/typing.rs`、`src/parser/`、`src/codegen/`、`tests/run_compact.ps1`、`tests/hosted_entry/`、`tests/float/` への変更はゼロ。
  - `docs/LANGUAGE_SPEC.md` では既存アンカー `<!-- ctfe-guide: shared -->` を 1 文字も変更せず保持し、新規アンカー `<!-- ctfe-bitwise-guide: registers -->` による実行可能例を追加済み。`.github/workflows/ci.yml` に `tests/const_bitwise_shifts/run_matrix.py` を組み込み済み。

## 3. 複雑度計測 (`cccc --no-cache`) 前後比較

計測対象: `src/semantic/const_eval/ir.rs`, `src/semantic/const_eval/check.rs`, `src/semantic/const_eval/evaluate.rs`（すべて `parse_error_count = 0`）。

| 対象 | 変更前 (`1d2ed3b0`) Cognitive / Cyclomatic | 変更後 (`877ed624`) Cognitive / Cyclomatic | 備考 |
|---|---|---|---|
| `src/semantic/const_eval/ir.rs` | `2` / `18` | `2` / `23` | `BinaryOp::checked` の 5 分岐追加のみ |
| `src/semantic/const_eval/check.rs` | `65` / `85` (`lower`: `28`/`16`, `check_syntax`: `11`/`12`) | `64` / `90` (`lower`: `27`/`18`, `check_syntax`: `11`/`12`) | `lower` の整理により最大認知的複雑度・ファイル認知的複雑度は減少 |
| `src/semantic/const_eval/evaluate.rs` | `66` / `83` (`run`: `31`/`27`, `binary`: `17`/`15`) | `78` / `103` (`run`: `31`/`27`, `binary`: `17`/`17`, `eval_shift`: `6`/`6`, `eval_bitwise`: `1`/`4`) | ビット幅・シフト・ビット演算を小関数へ分離し、最大認知的複雑度 `31` / 循環的複雑度 `27` を維持 |
| **3 ファイル合計** | **55 関数** / sum `133` (max `31`) / sum `186` (max `27`) | **64 関数** / sum `144` (max `31`) / sum `216` (max `27`) | 異常な複雑度急増なし |

## 4. 検証結果一覧（HEAD `877ed624`）

| 検証項目 | コマンド | 終了コード | 結果概要 | ログ / 証跡パス |
|---|---|---|---|---|
| CLI ビルド | `cargo build --bin cytlusc --offline` | `0` | 成功 (`dev` profile) | `target/debug/cytlusc.exe` (`96bc9b4f...`) |
| 書式検査 | `cargo fmt --check` | `0` | 差分ゼロ | — |
| 静的解析 | `cargo clippy --all-targets --offline -- -D warnings` | `0` | 警告・エラーゼロ | — |
| 定数評価単体テスト | `cargo test --offline --lib const_eval` | `0` | **41 passed / 0 failed / 0 ignored** | — |
| 定数・ガイド・新規結合テスト | `cargo test --offline --test compile_time_functions --test compile_time_functions_guide --test const_bitwise_shifts` | `0` | **27 passed / 0 failed** (`22 + 2 + 3`) | — |
| 既存ガイド 32 構成検証 | `python tests/compile_time_functions/run_guide.py target/debug/cytlusc.exe` | `0` | **32/32 PASS** | `target/test-logs/compile-time-functions/guide-8zki1ssj` |
| 新規 32 構成 C パリティ/トラップ/ガイド検証 | `python tests/const_bitwise_shifts/run_matrix.py target/debug/cytlusc.exe` | `0` | **32/32 PASS**（hosted/`--freestanding` × GCC/Clang × C99/C11/C17/C23 × `-O0`/`-O2`、6 トラップ種・Unicode 診断位置・VLA 禁止含む） | `target/test-logs/const-bitwise-shifts/matrix-6ymtpts9/summary.json` |
| 負の対照 5 種 | `python tests/const_bitwise_shifts/run_matrix.py target/debug/cytlusc.exe --negative-control <mode>` | 各 `1` | **5/5 期待どおり失敗検出**（`value`, `vla`, `startup`, `trap`, `location`） | `matrix-ixfuofu0`, `matrix-ib54dm2z`, `matrix-rcnspslp`, `matrix-x5bgiobt`, `matrix-o0bqa553` |
| 開始版互換比較 | `python tests/const_bitwise_shifts/compat.py target/const-bitwise-shifts/baseline-cytlusc.exe target/debug/cytlusc.exe` | `0` | **370 エントリ × 2 プロファイル = 740 比較 (0 差分)**、負の対照 **2/2** 検出 | `target/test-logs/const-bitwise-shifts/compat/latest-run/summary.json` |
| 標準 16 レーン検証（一括実行） | `pwsh -NoProfile -File tests/run_compact.ps1` | `1`（注記） | **13/16 PASS** (`rust` 2788/0, `snapshot` 126/0, `arith` 9564/0, `gcc-e2e` 126/0, `clang-e2e` 126/0, `gcc-e2e-o2` 126/0, `clang-e2e-o2` 126/0, `gcc-e2e-c23` 1/0, `clang-e2e-c23` 1/0, `contract` 1/0, `order-contract` 142/0, `order` 4/0, `compile-time-functions` 32/0)。残り 3 レーンは環境遅延による固定タイムアウト超過（※1） | `target/test-logs/20261202T071833662Z-ea02878fa154422ba844550830d42287/` |
| `hosted-entry` 単独補完（※1） | `pwsh -NoProfile -File tests/hosted_entry/run.ps1 -Compact -NonreturnTimeout 5.0` | `0` | **58/58 PASS** (`nonreturn/stop` 2 件含め期待コード `3221226505` で終了確認) | `target/hosted-entry-task6/20261202T075752783048Z`, `target/test-logs/hosted-entry-const-bitwise-shifts.stdout.log` |
| `float` 単独補完（※1） | `pwsh -NoProfile -File tests/float/run_float.ps1 -CommandTimeoutMilliseconds 300000` | `0` | **18/18 PASS** (`16 matrix + 2 calibrations` すべて `qualified`) | `target/test-logs/float/candidate-20261202T075923772Z-23768`, `target/test-logs/float-const-bitwise-shifts.stdout.log` |
| `float-release` 単独補完（※1） | `pwsh -NoProfile -File tests/float/test_release.ps1 -CandidateLog target/test-logs/float-const-bitwise-shifts.stdout.log` | `0` | **55/55 PASS** | `target/test-logs/float/release-tests-20261202T083545512Z-33184`, `target/test-logs/float-release-const-bitwise-shifts.stdout.log` |

**※1 一括検証における 3 レーンの環境タイムアウト詳細と補完根拠**:
- 一括実行時、Windows ホスト上の `abort()` (`0xC0000409`) 異常終了処理に約 2.1〜2.8 秒（同じ時点で `main` 側の既存合格済みバイナリ `target/hosted-entry-task6/20261201T100523921593Z/nonreturn-stop-gcc-c99-O0.exe` でも `2440ms` を実測）および約 4〜5 倍のプロセス実行遅延が生じていたため、`hosted-entry` の既定 `0.5s` 制限で `nonreturn/stop` 2 件がタイムアウトし、`float` は 4 セル完了時点で `run_compact.ps1` の `600s` 上限に達して強制終了（`float-release` が連鎖失敗）した。
- いずれのテストスクリプト・ハーネスも無改変のまま、同一 HEAD `877ed624`・同一 CLI バイナリに対して公式スクリプト既存の許容タイムアウト引数で残り 3 レーンを単独実行し、全件 PASS を確認した。

## 5. 独立 2 観点統合監査 (`kiro-validate-impl`)

1. **Requirements & Evidence Integration Auditor**（会話 ID: `cdc2c6ed-b6f4-4227-82c4-86c90a9ca835`）:
   - 要件 `1.1`〜`4.4` 全 20 基準、実測ログ（`rust` 2788 件、`guide-8zki1ssj`、`matrix-6ymtpts9`、負の対照 5 種、`compat/latest-run/summary.json`、`run_compact.ps1` 13 レーン＋無改変単独補完 3 レーン）を実ファイルから突合し、Critical 0 件・Important 0 件で **`DECISION: GO`**。
   - Minor 2 件（`cargo clippy` 出力の個別ログファイル未保存、`-(~127i8)` の `const fn` 直接単体テスト未追加［評価器共有経路および `const` / 配列長テストで担保］）を記録。
2. **Design & Boundary Compliance Auditor**（会話 ID: `325bdb8f-eea6-426d-8588-f14ec8d856d3`）:
   - 変更境界（`src/semantic/const_eval/` 限定、`typing.rs`/`parser/`/`codegen/`/`tests/run_compact.ps1` 無変更）、`BitwiseNot` / 64 ビットマスク / シフト安全性 / 非短絡評価順、仕様書既存アンカー非破壊、`.github/workflows/ci.yml` 組み込み、および `cccc` 計測値を検証し、Critical 0 件・Important 0 件で **`DECISION: GO`**。
   - Minor 1 件（`src/semantic/const_eval/evaluate_tests.rs:814-818` にテスト要素スキップ分岐と英語コメントが 1 箇所残存；実装・網羅性への影響なし）を記録。
