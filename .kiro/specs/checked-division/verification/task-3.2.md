# 3.2 CIへ専用matrixを接続する

開始版は `7914e585`。既存ジョブの乗算の直後に、引数なしの除算matrixを追加した。専用runnerは共有runnerの終了値を伝える。

## Review Verdict

- VERDICT: APPROVED
- TASK: 3.2
- MECHANICAL_RESULTS:
  - Tests: PASS。YAMLをUbuntuのPyYAMLで読み、追加1段を除いた構造が開始版と一致。欠落、部分実行、shell変更、失敗無視、位置変更、失敗時の証拠保存削除の6変異を拒否した。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。workflowのSHA-256と差分を照合。YAMLはccccの対象外。
  - Boundary: WITHIN
  - Boundary audit: CLEAN。失敗時も実行する圧縮・検証、成功時のarchive保存、圧縮失敗時の原本保存とジョブ失敗を確認した。
  - RED phase: VERIFIED。上記6変異を拒否した。
- FINDINGS: 修正必須の指摘なし。Task 2.2の544観測を再利用し、`2bf37857` のmatrix原本1,850ファイルをWSL Ubuntuで圧縮・復元した。pack、restoreとも終了0。独立レビューで現物と全件のSHA-256を照合した。
- REMEDIATION: なし。
- SUMMARY: 原本、archive、差分検証は `target/checked-division/task-3.2/`。この変更を登録したGitHub Actionsの実行は未確認。
