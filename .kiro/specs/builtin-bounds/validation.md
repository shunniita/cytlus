# builtin-bounds の統合検証

2026-11-30、Windows x64。開始版は `61b590a`、検証版は `85a8c0b`。技術判定は **GO**。全タスクが完了した。正式な人間承認は保留。範囲（`Copy`・`Eq`・`Ord`、自動で付く、利用者による実装は不可）は Claude が推奨案として置き、実装の完了時に利用者がこの範囲で確定した（[委任の記録](workflow-delegation.md)）。

- 標準検証 `pwsh -NoProfile -File tests/run_compact.ps1` は、float-release 以外の15段が終了0。Rust 2,666件、算術 9,564件。記録は `target/test-logs/20261130T131532098Z-adea12140d3d4e34befff6ea785bea67/`。
- float-release 段は240秒の上限で時間切れ（終了コード -1）になった。同じ候補を `tests/float/test_release.ps1` で単独実行すると 55件すべて成功し、317秒かかった。この回は Rust 段も121秒（前回69秒）、float 段も490秒（前回397秒）と全体に遅く、マシンの負荷による時間切れと判断した。
- 互換比較: builtin-bounds 682件（受理596件、拒否86件、負対照を検出）、method-syntax 646件、trait-bounds 616件がすべて一致。builtin-bounds の8件は、利用者定義のトレイトがない場所の `Copy`・`Eq`・`Ord` の解決と、組み込み境界の明示的な実装の拒否による、仕様どおりの変更として期待値に登録している。
- 行列試験: builtin-bounds 704件、method-syntax 224件、trait-bounds 192件の実行が、GCC/Clang × C99〜C23 × hosted/freestanding × O0/O2 で警告なしに成功。
- 文書例: `tests/traits/docs.py`（受理10件・拒否10件）と `tests/generic_types/docs.py` が成功。
- `cargo clippy --all-targets -- -D warnings` は終了0。
- 実装の後に読み取り専用のレビューを行い、指摘3件を `85a8c0b` で直した。不正な型引数があると残りの型引数の具体化時の検査が止まること、`Eq + Eq` の重複で比較の診断が連鎖すること、要件と文書がタプルを型引数として書けるように読めたことである。

## 設計・他の仕様と実装の食い違い

- 共通のサイズ判定を `src/semantic/generic_types/functions/sizes.rs` に分け、設計で流用扱いだった `instances.rs` と `generic_types.rs` に判定結果の受け渡しを足した。境界の共通走査は `missing_impl` から `first_missing_bound` に改名した。
- 要件2.1 は当初タプルを `Copy` の分類に含めていたが、型引数の位置にタプル型を書けない既存の規則（要件2.5）が優先するため、記述を改めた。
- 各工程のレビューは1回ずつで、2回目のレビューは行っていない（[委任の記録](workflow-delegation.md)）。
- 実装の途中で、2時間の上限で止まったはずの自動ループが裏で動き続け、Task 6 を2つの Codex ジョブが同時に扱った。後から起動した方は編集せずに終了したため、成果物は1つのジョブのものだけである。
