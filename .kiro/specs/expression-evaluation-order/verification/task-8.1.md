# Task 8.1 検証記録

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: 公開文書・steeringを実装済み評価順序へ同期し、既存snapshot・先行3修正との整合を確認するtask 8.1
- EVIDENCE: clean baseline `674358d15ed8f0fa61b572b9265979545ed9028e`、7文書の凍結hash/完全差分一致。実装担当READY_FOR_REVIEW、独立レビューAPPROVED
- GAPS: 最終feature判定と現sourceのWindows正式float認定は残る
- NOTES: 文書のみ、RED=N/A。production/runner/oracle/snapshot/CI設定を変えず、重いsuiteを再実行せず一致する完全証拠を再利用

## 検査結果

- 直接文書検査exit0、独立読み取り検査exit0、diff check成功
- 相対link44件、91 source/snapshot組と末尾改行、task6/7.2凍結source、10,280 artifact、10組の完全command/log/exitを照合
- 最終Rust生ログで879成功と先行のparser診断・overflow予約名・snapshot末尾改行修正を確認
- EO全16構成は1,760観測・96負対照、dispatcherの最終gate再検査も成功
- 旧「配列型代入だけ順序保証」の説明を撤去し、値/args/literal/read/place/短絡/loop/再帰を実sourceへ対応
- 旧specと人間承認記録は書き換えず、roadmapの所有境界で読み替えた。roadmap feature checkboxは最終判定待ちを保持
- 追加TODO/秘密値なし。既存README License TBDは対象外で保持

証拠: `target/task-evidence/task-8.1/` の `handoff.md`、`frozen.json`、`task-only.diff`、`direct-check-details.json`、完全command/stdout/stderr/exit。差分SHA-256 `baa3ea2b9ca80d0dbb28adecdea83bc136749b7bad24633b84e405f74aacdb2c`。

Windowsの環境・完全candidate・受入command、過去証拠の非流用、Linux `.exe`代用不可は `tests/float/README.md`へ集約。ローカルcompact先頭12成功/float2失敗/全体exit1を隠さず、EO成功やUbuntu CIをWindows正式認定・FEATURE_GOとしない。
