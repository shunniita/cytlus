# 3.2 CIへ接続する

開始版は `1ff2ef0`。Ubuntu 24.04の既存ジョブで、検査付き加算の直後に `./tests/checked_subtraction_negation/run_matrix.ps1` をPowerShellで実行する。全32構成を要求する既存runnerへ終了値を伝え、生成物と生ログを既存の `target/test-logs/` の保存へ入れる。

## Review Verdict

- VERDICT: APPROVED
- TASK: 3.2
- MECHANICAL_RESULTS:
  - Tests: PASS。WSL UbuntuでCIのYAMLを構造として比較し、step削除・部分実行・誤shell・失敗無視・順序違い・失敗時証拠の条件削除の6変異を拒否した。検証は終了0。
  - Evidence: PASS。手元の768観測を既存CIツールで `pack` と `restore` に通し、それぞれ終了0。復元した2,522ファイルの相対パスとSHA-256は原本に一致した。原本は `target/checked-subtraction/task-3.2/`。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。`git diff --check` とYAMLの構造検証は終了0。YAMLとPowerShellの複雑度はccccの対象外。
  - Boundary: WITHIN
  - Boundary audit: CLEAN。既存の保存条件、圧縮失敗時の生ログの保存、jobを失敗とする経路を維持した。
  - RED phase: N/A
- FINDINGS: 修正必須の指摘なし。
- REMEDIATION: なし。
- SUMMARY: 独立Codexレビューで専用step、全32構成、失敗の伝達、保存と復元を確認した。GitHub Actions上の実行とアップロードは未確認。
