# arithmetic-bounds の統合検証

2026-12-01、Windows x64。開始版は `0ef51c8`、検証版は `1f814e0`。技術判定は **GO**。全タスクが完了した。正式な人間承認は保留。範囲は Claude が推奨案として置いたもので、利用者には個別に確認していない（[委任の記録](workflow-delegation.md)）。

- 標準検証 `pwsh -NoProfile -File tests/run_compact.ps1` は、float-release 以外の15段が終了0。Rust 2,780件、算術 9,564件。記録は `target/test-logs/20261201T021542126Z-e1c5af6c8f60429a830658be7589fee7/`。
- float-release 段は240秒の上限で時間切れ（終了コード -1）になった。同じ候補を `tests/float/test_release.ps1` で単独実行すると 55件すべて成功した。この日はマシン全体が遅く、Rust 段は267秒（trait-bounds の検証時は69秒）、float 段は579秒だった。associated-functions の検証で、同じ入力のコンパイル時間が開始版より遅くなっていないことを確かめている。
- 互換比較: arithmetic-bounds 666件（受理582件、拒否84件、負対照を検出）、associated-functions 680件がすべて一致。
- 行列試験: arithmetic-bounds 2,240件（35組）、associated-functions 128件、builtin-bounds 704件、method-syntax 224件、trait-bounds 192件の実行が、GCC/Clang × C99〜C23 × hosted/freestanding × O0/O2 で警告なしに成功。arithmetic-bounds の行列は必須の `-Compiler target/debug/cytlusc.exe` を付けて実行した。
- 文書例: `tests/traits/docs.py`（受理15件・拒否16件）と `tests/generic_types/docs.py` が成功。
- `cargo clippy --all-targets -- -D warnings` は終了0。
- 実装の後に読み取り専用のレビューを行い、指摘1件を `1f814e0` で直した。算術の境界を満たさず拒否された呼び出しの内側で、別の境界違反の診断が出なくなっていたことである。

## 設計と実装の食い違い

- 各工程のレビューは1回ずつで、2回目のレビューは行っていない。
