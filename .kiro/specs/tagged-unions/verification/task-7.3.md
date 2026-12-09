# Task 7.3: 利用文書・実行可能な例・58基準の対応

開始版 `6be44d8bc51abfddf58059b1512617fdbe9ed984`。新しい利用ガイド `docs/TAGGED_UNIONS.md`、コードブロック自身をfixtureにする `tests/tagged_unions/docs.py`、固定期待値 `examples.json`、機械可読の58基準対応 `coverage.json` を追加した。LANGUAGE_SPEC・英日README・steering・handoffを同期し、非提供機能と正式承認・Task 8・feature GOの保留を明記した。要件と設計のhash、コンパイラと既存期待値・CSVは不変。

## 検証

`python tests/tagged_unions/docs.py`、`python -O ...`、`python -OO ...` は最終入力版で各exit **0**。各29 command、受理4例をgcc/clang C11 O2の厳格警告で実行し、固定終了値53/12/11/42を確認。拒否9例は各一診断・位置・C非出力を確認した。文書から書き出したfixtureと生成Cを原本で照合した。

outer command・UTC・exit・両streamは `target/tagged-unions/task-7.3/commands-repair2.json` と `repair2-{normal,O,OO}.stdout.log` / `stderr.log`。完全記録は次のdirectory。

- `target/test-logs/tagged-unions/docs-20261116T042002676657Z-3b162c0225494b7a9984fb7d623d83e5/`
- `target/test-logs/tagged-unions/docs-20261116T042003514435Z-e084957e1c1d44e395e3e705bdea634d/`
- `target/test-logs/tagged-unions/docs-20261116T042004257271Z-3f73a7c14b444b4ebfe3ee9df4c6fde7/`

checkerはassertを使わず明示raiseで失敗する。不変の `require(False)` による負対照は通常/-O/-OOで各exit 1（`guard-review-*.log`、`commands-review.json`）。初回の非公開型例にあった二つの不正使用は一つに分け、失敗ログも保持した。

## 独立レビューと修正

fresh native reviewer `/root/review_tagged_7_3` は最初の8行と追加3行に、必須条件を扱う既存testへの参照不足を指摘した。実装・期待値を変えず、JSONとMarkdownの完全なtest参照だけを2回補完した。修正前のdiff/input/reportは `repair-round-1/` と `repair-round-2/` に保持した。

最終判定 **APPROVED**、重大・必須指摘なし。58基準、60個の実在Rust test参照、44 matrix ID、13文書例、全command/stream/hashを独立照合した。Task 8の統合判定と対応の存在は区別している。Gemini/agyは未公開で、nativeレビューを使用した。

- task-only差分SHA-256: `96740fd55ccc14c9f84ff97c7c4b81545e6fc8610a58b3c2a9ee4d90f646341e`
- 入力manifest SHA-256: `8ced568595f53822655910c461ccb6605dcc5f1918a9bbb6c583527e592518e7`
- 最終review原本: `target/tagged-unions/task-7.3/review-verdict.md`、SHA-256 `5d0e21ea4b5f7a81c8db713356dc7c5f341af3f0bf6f831e13112b36e720fa5c`

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 7.3の利用文書・受理/拒否例・全58基準の実在する検証入口への対応。
- EVIDENCE: 3モード各exit 0、負対照各exit 1、全入力/fixture/commandの独立照合、F1/F2補完とAPPROVED。
- GAPS: Task 7.3内の未達なし。Task 8、Windows、feature全体の技術的GOは別ゲート。
- NOTES: REDは文書同期・検証のためN/A。正式承認・merge・releaseは保留。
