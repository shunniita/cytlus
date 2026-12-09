# Task 7.1 検証記録

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: canonical評価順序harnessの固定fixture・oracle・負対照と全15要件対応を完成するtask 7.1
- EVIDENCE: clean baseline `cba08a4f7e460f5e2181e2585116dafe16a4f5d9`、対象7ファイルと凍結hash/完全差分一致。実装担当READY_FOR_REVIEW、独立レビューAPPROVED
- GAPS: 標準入口/CI統合、最終feature判定、既知Linux float正式認定の不足は後続または残課題
- NOTES: production/Rust/既存snapshotを変更せず、一致する完全証拠を再利用。FEATURE_GOではない

## 実測

- GCC/Clang × C99/C11/C17/C23 × O0/O2、全16構成成功
- 55ケース × trace/元C ×16＝1,760観測、正対照1,872 command/log対、6変異×16＝96拒否を原artifactから独立照合
- 境界契約はGCC39件、Clang38件。GCCだけに追加の再帰値破壊観測があるため差がある。UnitOnlyは27件
- 各ケースの到達call graphで異なる計測関数間のmarker衝突なし。57入口挿入を除去すると元Cへ完全復元
- RED→GREEN: 旧runnerのcompiled binary hash欠落、static再帰共有を旧構造oracleが受理する不足をそれぞれexit1→0で検出/修復
- 順序逆転・二重評価・短絡解除はtrace、slot衝突は同traceの12→13、保護前whileは構造oracleが拒否
- 再帰static共有はGCCで31→21だがClangで31のまま。結果を偽らず、automatic storage構造oracleで全構成拒否
- PowerShell構文、diff、全15要件対応、54既存Rust test参照の実在を確認

完全証拠: `target/task-evidence/task-7.1/{handoff.md,frozen.json,task-only.diff,final-*}` と同一workspace `cyan-evaluation-baselines/task7.1/final-*`。差分SHA-256 `472f45c1b0b364829cba7b4eb47e4233fe62d8c7460c6e4f9f19b042b07ca3e6`。

全15要件との対応、固定oracleと変異の読み方、既存数値/const/diagnostic/slot試験の対応は `tests/evaluation_order/README.md`。

既存compactのexit1とLinux float正式認定不足、未実施Windows laneは解消済みにしない。標準入口とCIへの接続は7.2。
