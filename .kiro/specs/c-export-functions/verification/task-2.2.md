# Task 2.2 別TUからの実行検証

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: AC 2.5、2.6、3.1、3.5–3.7、4.2–4.5、4.7、5.1、6.1、6.2、6.4、6.5のLinkExecution部分。別TUのC mainから未改変の生成Cを呼ぶ。
- EVIDENCE: clean baseline `42eb9e474d206b4f356e1a95cdc30baf65241143`。追加18ファイルのみ、全800既存ファイルは不変。`target/c-export-task22/{baseline.json,HANDOFF.md,scope-audit.json,handoff-hashes.json,task-only.diff}`を保存した。親担当のaudit再実行もexit 0。
- EVIDENCE: gcc/clang × C99/C11/C17/C23 × O0/O2の16構成、5ケース計80/80成功。全整数端値、bool、明示/省略Unit、ゼロ引数、往復・前方・直接/相互再帰、評価順序・短絡・loop・値保持、名前と未指定関数のlinkage、trap/exit後の不達を実測した。完全command・両stream・原本/生成C/binary/hashは`target/c-export-task22/matrix-20261101T135839640Z/`。
- EVIDENCE: 専用非復帰probeは原本16件が入口marker付きの実timeout、有限対照16件が後続marker付き正常終了。32/32成功、全記録は`target/test-logs/c-export-nonreturn/20261101T135917950Z-12068/`。通常E2Eのtimeout失敗条件は変えていない。
- EVIDENCE: focused E2E 5/5、snapshot 117/117、snapshot形式3/3、diff-check・scope auditはexit 0。既存112 goldenは不変。新規goldenだけ既存snapshot契約に従って末尾LFを1個にし、matrixではCLIの生Cを変更せずcompileした。
- EVIDENCE: cccc 1.8.0はC 11ファイル64関数、解析エラー0。手書きABI oracle mainは認知20/循環21、生成乗算helperは認知21/循環9。PowerShell/Cyanは対象0のため未計測。新規ファイルなので変更前値はない。
- EVIDENCE: 新規contextの独立native reviewerはAPPROVED。800 baseline hash、18 task hash、全241 command記録と867成果物を独立照合し、ccccも再測定した。task差分SHA-256は`1497e628d52146f3abbc631efc108c90357d3c122533cc9d64da179aecfd474d`、専用runnerは`4f3660678065847c0ed9eef0c1fd6e383baa158dbabc9d5dcbb78d4d596cb5f7`。必須指摘なし。
- GAPS: 利用文書は2.3、標準14段・EO全16構成とfeature判定は2.4。正式な利用者承認は保留。
- NOTES: REDはN/A。既存実装への実行検証であり、fixture構文・補助script作成時の失敗をbehavioral REDへ数えていない。
