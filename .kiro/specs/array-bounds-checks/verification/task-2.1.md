# Task 2.1 検査helperと共有の型を準備するの完了検証

- STATUS: VERIFIED
- CLAIM: `CNames`が全programの`Runtime` siteから符号ごとに`cytlus_index_i64`・`cytlus_index_u64`の名前を割り当て（到達性に依存しない）、`src/codegen/bounds.rs`がhelperの本文を作る。評価計画の捕捉に`bounds_checked`（既存の捕捉はすべて`false`）を加えた。生成と評価計画には未接続で、出力は変わらない。
- EVIDENCE: RED exit 101（`target/abc-task21/red.log`）。`cargo test` 1,215件成功、fmt・clippy exit 0、cccc exit 0。変更前後の240出力と既存snapshot 120件がbyte一致。担当agentも`tests/snapshot/run_snapshot.ps1`を実行し成功。
- NOTES（担当agent）: 実装はCodex。未接続の6項目に`#[cfg_attr(not(test), allow(dead_code))]`を付けた（2.2の接続で外す）。task番号を含むコメントを担当agentが言い換えた。
