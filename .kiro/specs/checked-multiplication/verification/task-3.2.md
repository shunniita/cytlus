# 3.2 CIへ専用matrixを接続する

開始版は `25c88d93`。既存ジョブの減算・符号反転の直後に、引数なしの乗算matrixを追加した。専用runnerは共有runnerの終了値をそのまま渡す。

## Review Verdict

- VERDICT: APPROVED
- TASK: 3.2
- MECHANICAL_RESULTS:
  - Tests: PASS。YAMLをUbuntuのPyYAMLで読み、対象1段を除いた構造が開始版と一致した。追加段の欠落、部分実行、shell変更、失敗無視、位置変更、失敗時の証拠保存削除の6変異を拒否した。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。workflow SHA-256を再照合した。YAMLはccccの対象外。
  - Boundary: WITHIN
  - Boundary audit: CLEAN。`always()` の圧縮・検証、成功時の検証済みarchiveのupload、圧縮失敗時の原本保存とジョブ失敗を維持した。
  - RED phase: VERIFIED。上記6変異を拒否した。
- FINDINGS: 修正必須の指摘なし。Task 2.2の512観測を再利用し、`f5c14fcd` の原本1,754ファイルをWSL Ubuntuで圧縮・復元した。pack、restoreとも終了0。独立レビューでarchiveと復元ファイル全件のSHA-256を照合した。
- REMEDIATION: なし。
- SUMMARY: `target/checked-multiplication/task-3.2/` に検証記録、原本と復元の照合結果、archiveを保存した。この変更を登録したGitHub Actionsの実行は未確認。
