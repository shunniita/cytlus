# Task 2.1 freestandingの検査・実行の入口の完了検証

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: AC 2.4、3.1・3.2・3.4、6.1–6.3。`tests/freestanding/run_matrix.ps1`と、case 4件・`handler.c`・`returning_handler.c`を追加した。
- EVIDENCE: 実装時の実行`target/test-logs/freestanding/20261104T185832154Z-43992/`は失敗0（変換5、形の検査120、構文960＝120入力×8構成、実行64＝16構成×4）。
- EVIDENCE: reviewer指摘（検査なしの入力で停止の入口が出ないことの確認、hostedの失敗前の記録を`10`・`20`に固定）を反映した後、`pwsh -NoProfile -File tests/freestanding/run_matrix.ps1 -NegativeControl`をexit 0で再実行した（`target/test-logs/freestanding/20261104T190500805Z-43200/`、`target/fs-task21-rerun.log`）。陰性対照（handlerの印を消した写し）では、16構成すべてで実際の検査が偽になることを確認した。
- EVIDENCE: 独立native reviewer（kiro-reviewer、opus）がAPPROVED。flag・期待値・失敗の伝わり方・証拠の網羅を確認した。
- GAPS: gcc/clangが見つからない場合はsummary.jsonを残さず失敗する。生成Cのcompileにはrun 2・3でも`-Werror=unused-function`を付けており、designより厳しい。
- NOTES: 実装はsubagent（sonnet）、軽微な修正は担当agent。正式な利用者承認は保留。
