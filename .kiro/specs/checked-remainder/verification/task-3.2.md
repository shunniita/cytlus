# 3.2 CIへ専用matrixを接続する

対象版は `ab023207`。既存ジョブの除算の直後に、引数なしの剰余matrixを追加した。共有runnerの終了値を伝える。

## Review Verdict

- VERDICT: APPROVED
- TASK: 3.2
- MECHANICAL_RESULTS:
  - Tests: PASS。YAMLをUbuntuのPyYAMLで読み、追加1段を除いた構造が開始版と一致。欠落、部分実行、shell変更、失敗無視、位置変更、失敗時の証拠保存削除の6変異を拒否した。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。workflowのSHA-256と差分を確認した。YAMLはccccの対象外。
  - Boundary: WITHIN
  - Boundary audit: CLEAN。失敗時にも実行する圧縮・検証、成功時のarchive保存、圧縮失敗時の原本保存とジョブ失敗を維持した。
  - RED phase: VERIFIED。上記6変異を拒否した。
- FINDINGS: 修正必須の指摘なし。剰余のmatrix原本1,850ファイルをWSL Ubuntuで圧縮・復元した。pack、restoreとも終了0。独立レビューでarchiveと全件のハッシュを照合した。
- REMEDIATION: なし。
- SUMMARY: 原本は `target/checked-remainder/task-3.2/`。追加版でのGitHub Actions実行は未確認。
