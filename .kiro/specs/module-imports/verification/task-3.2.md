# Task 3.2 moduleの実行検証の入口を追加するの完了検証

- STATUS: VERIFIED
- CLAIM:
  - `tests/modules/cases/<case>/` および `tests/modules/run_matrix.ps1` を追加し、16構成で `main.cyt`（複数モジュール）と `flat.cyt`（単一ファイル同等プログラム）の終了コードと標準出力が完全に一致することを検証した。
  - 要求された全ケースを含む計8ケースを配置：
    1. `same_named_decls`: 異なるモジュールで同名の関数および構造体を定義し、生成Cでの改名・名前空間分離を検証。
    2. `struct_cross_module`: モジュール間でstruct値を生成・渡し・更新・field参照する処理を検証。
    3. `diamond_import`: 共通ベースモジュールを複数モジュールがimportし、rootが統合して利用するひし形importを検証。
    4. `overflow_trap`: モジュール内でのchecked arithmeticオーバーフローによるトラップ（両ビルドともabortにより同一終了コードで停止）を検証。
    5. `merged_extern`: 2つのモジュールで同一シグネチャの `extern "C"` を宣言し、単一プロトタイプ出力およびsidecar C実装とのリンクを検証。
    6. `export_from_c_main`: sidecar C の `main` 関数からモジュールの `#[export]` 関数を呼び出す構成を検証。
    7. `c_name_corner_cases`: 呼び出すモジュール関数と同名のroot local、`geometry.Point`と同名のlocal、別モジュールの `#[export]` 関数や `#[repr(C)]` 構造体と同名のlocal（固定名保護によりlocal側が改名されること）を検証。
    8. `c_name_global_clash`: root通常関数・structと別モジュールの固定名（extern/export/repr(C)）が同名である場合の改名を検証。
  - `tests/modules/run_matrix.ps1` は `target/debug/cytlusc.exe` でトランスパイルし、gcc / clang × c99 / c11 / c17 / c23 × O0 / O2 の16構成（c23は `-include tests/e2e/c23_reserved_name_probe.h` 付き）で両ビルドを実行し、全ケース・全構成で終了コードおよび標準出力の一致を判定。
  - ログ・証拠を `target/test-logs/modules/<run-id>/` に保存し、`summary.json`、`input-hashes.json`、各コマンドの `.command.json`, `.stdout.log`, `.stderr.log` を記録。
  - `src/` 配下は一切変更せず、コンパイラバグの回避策も導入していない。
- EVIDENCE:
  - Run ID: `20261105T215934935Z-56708`
  - 記録先: `target/test-logs/modules/20261105T215934935Z-56708/summary.json`
  - 観測結果:
    - トランスパイル (main / flat): 16 件全 PASS (exit 0, stderr長 0)
    - 実行マトリクス (16構成 × 8ケース): 128 件全 PASS (exit code 一致, stdout 一致)
    - 失敗件数 (`failed`): 0 件
  - 負の制御（Negative Control）検証:
    - `pwsh -NoProfile -File tests/modules/run_matrix.ps1 -NegativeControl` を実行し、意図的に注入した出力不一致を正しく検出することを確認。
- NOTES（担当agent）:
  - `export_from_c_main` ケースでは、sidecar C に `int main(void)` を配置し、Cytlus 側（`main.cyt` / `flat.cyt`）は `#[export]` のエントリポイントを提供することで C 側の main との多重定義を回避しつつ、C main からの呼び出しを正しく検証した。

- EVIDENCE（担当agent）: `pwsh -NoProfile -File tests/modules/run_matrix.ps1`を再実行し、8 case×16構成がexit 0で成功した（`target/mod-task32-rerun.log`）。独立レビューは省いた。
