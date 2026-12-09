# 3.2 CIに専用matrixを接続する

開始版は `81d25ee`。Ubuntu 24.04の既存ジョブで、標準型matrix直後に `./tests/checked_addition/run_matrix.ps1` をPowerShellで起動する。runnerはgcc・clang、4規格、2最適化、2profileの32構成を要求する。終了値をworkflowへ返し、実行原本は `target/test-logs/checked-addition/` で既存の証拠保存に入る。

## Review Verdict

- VERDICT: APPROVED
- TASK: 3.2
- MECHANICAL_RESULTS:
  - Tests: PASS。WSL UbuntuのPyYAML 6.0.3で開始版と比較した。変更はこのstepの追加だけ。step削除、部分実行、shell誤り、失敗の無視、順序違い、失敗時の収集条件削除の6変異を拒否した。実行終了0。実matrixログを既存CIツールで圧縮・復元し、全1,658ファイルが元の相対パス・SHA-256と一致した。両コマンドは終了0。原本は `target/checked-addition/task-3.2/`。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。YAML構造と実行コマンド、`git diff --check` を確認した。ccccの対象言語にYAMLは含まれない。
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: N/A
- FINDINGS: 修正必須の指摘なし。
- REMEDIATION: なし。
- SUMMARY: 独立Codexレビューで32構成の呼び出し、失敗の伝達、保存条件を確認した。GitHub Actions上で新設定を実行した記録はない。
