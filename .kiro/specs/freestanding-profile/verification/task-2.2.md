# Task 2.2 利用手順と前提の文書化の完了検証

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: AC 5.1–5.4。`docs/LANGUAGE_SPEC.md`へ「freestanding向けの出力」の節（指定・header・handlerの例・noreturnを付けない理由・compile command・前提・対象外）を加え、README 2本とsteering 3本の状態を同期した。
- EVIDENCE: 文書の例（`target/fs-task22/`）は、変換・生成Cの`-ffreestanding -c`・handlerのcompile・linkがgcc/clangともexit 0。実行は設計どおりhandlerが呼ばれて終了コード42（`record 1`の後に`cytlus_trap_handler called`、`record 2`は出ない）。
- EVIDENCE: 独立native reviewer（kiro-reviewer、opus）は、C23のnoreturn属性の節番号の誤り（6.7.12.7→6.7.13.7p3）とroadmapのtask範囲の2点でREJECTED。担当agentが2点とも修正した。規則の記述と実装の一致、5.1–5.4、例の一致と再実行、anchor、改行の維持は確認済み。
- GAPS: 修正後の再レビューは行っていない（1語ずつの修正）。READMEのRuntimeの行は、hostedで`abort()`を呼ぶことを限定なしに書いている（直下のfreestandingの行で補足されるため残した）。
- NOTES: tasks.md 2.2は「例の実行がexit 0」と書いたが、handlerの例を示すため例は意図的に停止し、終了コード42で終える。実装はsubagent（sonnet）。正式な利用者承認は保留。
