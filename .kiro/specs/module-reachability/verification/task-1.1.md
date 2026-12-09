# Task 1.1 関数ごとの使用型を記録するの完了検証

- STATUS: VERIFIED
- CLAIM: `analyze_bodies`が関数ごとの集合を持ち、`BodyOutputs`と各`TypingContext`へ可変参照を渡す。`type_expression`の`Known(ty)`と仮引数・戻り値・`let`の確定型を重複なく記録し、名前のspanをkeyに保存する。`ValidatedProgram::used_types_of`を加えた。出力は変えない。
- EVIDENCE: RED `target/reach-task11/red.log`（exit 101、APIなし）。GREENは`cargo test` 1,165件成功（新規8件）、fmt・clippy（`-D warnings`）exit 0、snapshot 120件成功、cccc exit 0（`analyze_bodies` 8/8で不変）。記録は`target/reach-task11/verification.md`。
- NOTES（担当agent）: 実装はCodex（`--fresh --write`）。差分は担当agentが読んで確認した。独立レビューはCodex内のreviewerのみ。
