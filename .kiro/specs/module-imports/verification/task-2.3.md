# Task 2.3 固定名の一意性とexternの統合の完了検証

- STATUS: VERIFIED
- CLAIM: 全moduleの固定名（`extern "C"`、`#[export]`、`#[repr(C)]`）を集めて検証し、同一シグネチャ（型解決後、structは`StructId`で比較）の`extern "C"`を統合（各宣言のFunctionIdを保持し統合関係を記録）、異なるシグネチャ・extern対export・export同士・repr(C)同士・repr(C)対extern/exportの固定名衝突を読み込み順で後の宣言に診断する処理を実装した。固定名は既存規則により31文字以下に制限されるため先頭31文字衝突検査は完全一致検査と等価であり、関数を小ヘルパーに分割して複雑度（Cognitive 87 -> 16, Cyclomatic 40 -> 7）を低減。単一ファイルの挙動は不変。
- EVIDENCE: RED/GREENログおよび終了コードを `target/mod-task23/`（red.log, red_exit_code.txt: 101, green.log, green_exit_code.txt: 0）に保存。
- EVIDENCE: 指摘反映後の検証ログを `target/mod-task23/`（fix-cargo-test.log, fix-cargo-fmt.log, fix-cargo-clippy.log, fix-snapshot.log, fix-cccc.log）に保存。
- EVIDENCE: `cargo test --all-targets`（全テスト成功、`tests/modules.rs` 60件）、`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`pwsh -NoProfile -File tests/snapshot/run_snapshot.ps1`（120件 PASS）、`cccc --no-cache --table src/semantic.rs`（最大Cognitive 32、validate_and_merge_fixed_names は Cognitive 16 / Cyclomatic 7）がすべて exit 0。
