# Task 7.2 検証記録

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: 標準compactのC11四構成と既存Ubuntu CI/featureの全16構成を同じ直列dispatcherで実行し、欠落・失敗を成功扱いしないtask 7.2
- EVIDENCE: clean baseline `ad7641749f8c8b078a966d38a408ee41d437d225`、六ファイルの凍結hash/完全差分一致。実装担当READY_FOR_REVIEW、独立レビューAPPROVED
- GAPS: GitHub実サービスCIは公開後に確認。既知Linux float/release制約と最終feature検証は未完了
- NOTES: 文書/task状態更新は検証対象sourceを変えない。FEATURE_GOではない

## 実測

- 新dispatcherの実16構成で1,760観測・96変異成功。各lane117 command、計1,872 command/log対を照合
- 集約契約140/140、出力契約・PowerShell構文・CI配線・diff成功
- 最終compactのEO C11四構成と集約契約は成功。既存Rust879、snapshot91、arith3416、各通常E2E91、C23名前各1、出力契約も成功
- 旧compactの空case受理を新assertionがexit1で検出。test-only dispatcherコピーの境界拒否除去も`failure accepted`でexit1。GREENで双方を拒否
- full matrix後の差分はcommand件数/順序/開始状態の検証強化だけ。実行・選択・引数・timeoutは不変。最終gateで全16の原記録を再検証し、独立reviewerも同じ検査を実行して成功
- 既存Ubuntu job・従来step・always artifactを保持。新Windows lane、install、secret、権限変更なし

完全証拠: `target/task-evidence/task-7.2/` の `review-evidence.md`、`frozen.json`、`task.diff`、各実行directory。差分SHA-256 `33f381721150b803a362db37f41ac8033a436a0f4f55ae7dc337662a40f86542`。manifestの10,280 artifactを独立レビューで存在/サイズ/hashまで照合した。

## 正直な集約結果

compact全体はexit1。float18件は既存のLinux `.exe`固定とWindows PE限定runtime識別等で失敗/未検証、float-releaseは完全candidate不足で失敗。これを成功へ読み替えない。新EO群の成功は全suite成功やfloat正式認定を意味しない。
