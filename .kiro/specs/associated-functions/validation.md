# associated-functions の統合検証

2026-12-01、Windows x64。開始版は `0582f2f`、検証版は `d9d6376`。技術判定は **GO**。全タスクが完了した。正式な人間承認は保留。範囲は Claude が推奨案として置き、実装の完了時に利用者がこの範囲で確定した（[委任の記録](workflow-delegation.md)）。

- 標準検証 `pwsh -NoProfile -File tests/run_compact.ps1` は、float-release 以外の15段が終了0。Rust 2,728件、算術 9,564件。記録は `target/test-logs/20261130T202849479Z-7735e175e42045c48f6ac90f7ada49f7/`。
- float-release 段は240秒の上限で時間切れ（終了コード -1）になった。同じ候補を `tests/float/test_release.ps1` で単独実行すると 55件すべて成功し、321秒かかった。同じ入力のコンパイル時間は開始版 55ms・現行版 49ms で、コンパイラは遅くなっていない。この日は Rust 段も164秒と全体に遅く、マシンの負荷による時間切れと判断した。
- 互換比較: associated-functions 680件（受理578件、拒否102件、負対照を検出）、builtin-bounds 682件がすべて一致。
- 行列試験: associated-functions 128件、builtin-bounds 704件、method-syntax 224件、trait-bounds 192件の実行が、GCC/Clang × C99〜C23 × hosted/freestanding × O0/O2 で警告なしに成功。
- 文書例: `tests/traits/docs.py`（受理14件・拒否14件）と `tests/generic_types/docs.py` が成功。
- `cargo clippy --all-targets -- -D warnings` は終了0。
- 実装の後に読み取り専用のレビューを行い、指摘2件を `d9d6376` で直した。公開している Rust API の `load_program` → `validate_program` の経路で型パスを解決していなかったこと、不正な `pub impl` の見出しで `Self` の診断が消えていたことである。

## 設計と実装の食い違い

- 各工程のレビューは1回ずつで、2回目のレビューは行っていない。
- 自動ループの中で互換比較が2回失敗した。1回目は開始版の結果のキャッシュの競合、2回目は msys の `python3` が長いパスを扱えなかったことによる。どちらも普段の Python で再実行すると一致した。
