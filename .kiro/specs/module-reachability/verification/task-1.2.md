# Task 1.2 保持の集合を計算するの完了検証

- STATUS: VERIFIED
- CLAIM: 新規`src/reachability.rs`の`KeepSet`（`All`・`Selected`）。起点はrootの関数定義と全moduleの`#[export]`。保持する本体の全式（既存の`body_expressions`を共有）を走査し、`wrapping_plan_at`のあるcallを除いて解決IDを必須とする。externは`canonical_function`で保持し、使用型は配列の要素とstructのfieldで閉包を取る。codegenには未接続。
- EVIDENCE: RED exit 101、GREENは新規test 10件（式の位置23パターン）、`cargo test` 1,175件成功、fmt・clippy exit 0、snapshot 120件成功、cccc exit 0（`KeepSet::compute` 26/15）。記録は`target/reach-task12/verification.md`。
- NOTES（担当agent）: 実装はCodex（`--fresh --write`）。Codex内の独立reviewerはAPPROVED。差分は担当agentが読んで確認した。
