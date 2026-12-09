# Task 1.1 SourceMapとbase offset付きの字句解析の完了検証

- STATUS: VERIFIED
- CLAIM: `src/source_map.rs`（`SourceFile`・`SourceMap`・`locate`）、`Lexer::with_base`、`render_in`を追加した。
- EVIDENCE: REDは`target/mod-task11/red.log`（exit 101）。GREENは同directoryのbuild・test・fmt・clippy・cccc・snapshot（120件）がexit 0。
- EVIDENCE: 独立native reviewer（kiro-reviewer、opus）がAPPROVED。指摘に従い、`locate`の到達しないfallbackを除き、範囲外のspanを`debug_assert!`で検出する形にした（修正後に`source_map`のtest 5件とclippyを再実行）。
- NOTES: 実装はsubagent（sonnet）。正式な利用者承認は保留。
