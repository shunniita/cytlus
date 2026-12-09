# Task 2.1 moduleごとの名前の表と修飾付きの名前の解決の完了検証

- STATUS: VERIFIED
- CLAIM: 関数・structの名前の表とstruct名の集合を`(ModuleId, 名前)`で管理し、修飾付きの呼び出し・型・structリテラルをimportしたmoduleで解決する（再公開なし、`m.wrapping_*`は組み込みにならない）。呼び出しごとの`FunctionId`とstructリテラルごとの`StructId`を記録し、`ValidatedProgram::call_function_at`・`struct_literal_at`で引ける。`compile_program`は修飾付きの呼び出しをcodegenの前で「未対応」として止める（2.5で外す）。
- EVIDENCE: REDは`target/mod-task21/red.log`（exit 101）、GREENは`green.log`（`tests/modules.rs` 41件）、全test・fmt・clippy・snapshot 120件がexit 0（`target/mod-task21/`）。
- EVIDENCE: Gemini reviewer（agy、job `review-mw3tee49-c394b7b6`）がapprove、指摘0件。reviewerが走らせた標準検証では、float段がtimeoutとなりfloat-releaseが失敗した（他の段は成功）。本taskの変更との関係は未確認で、最終の統合task（3.4）で標準検証を再実行する。
- NOTES: 実装はGemini（agy implementer）。正式な利用者承認は保留。
