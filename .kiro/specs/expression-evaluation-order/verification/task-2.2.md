# Task 2.2 検証記録

- Baseline: `0ad37ef678a218acf4519fffe4297eebb708321a`、clean
- 独立レビュー: APPROVED
- 完了証拠: VERIFIED / TASK

## 実測

- focused: 23件成功
- cargo test --all-targets: 833件成功、失敗/skipなし
- snapshot: 86件成功、生成C不変
- fmt、clippy全target -D warnings、diff: exit 0
- RED: `take(a(), 2, b())` の完成計画欠落でassertion失敗、exit 101。その後GREEN

完全ログ・command・同時点source snapshot: 同一workspaceの `cyan-evaluation-baselines/task22-{red-01,focused-07,cargo-08,snapshot-09,fmt-10,clippy-11,diff-12}/`。差分と最終hash: `target/task-evidence/task-2.2/`。独立レビューでも実ファイルと一致を確認した。

## 契約

- 型確定・診断0件後に感受性を分類し、必要なcapture/aggregate/read/place計画を作る
- PendingFloat、cast全64整数型組と実helperの検査有無、最大chain、Legacy再利用、同一site別roleを確認
- 欠落、重複、Unknown/Unit、不適切なsource範囲のcaptureを検出
- 完成した計画と新規slot要求のみをValidatedProgramから公開

codegenとCNamesは未変更。生成Cの順序保証実装とfeature完了は後続task。
