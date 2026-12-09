# Task 2.1 別TUのCとの往復caseの完了検証

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: AC 4.1・4.2・4.5・4.6と7.1のc11部分。`tests/e2e/cases/repr_c_{values,roundtrip,order}`の3組（Cytlusの`main`なし、C sidecarは`intN_t`・`uintN_t`・`bool`で同じtagを手書き）と、LF固定のsnapshot 3件を追加した。
- EVIDENCE: `target/repr-c-task21/`。実装時のgcc/clang×O0/O2（c11）とsnapshot（120件）はすべてexit 0（`exitcodes.txt`）。reviewer指摘を受けてextern戻り値のコピーの独立性の検査を`repr_c_order.cyt`へ追加し、snapshotを再生成して、4構成（`fix_{gcc,clang}_{O0,O2}.log`）とsnapshot（`fix_snapshot.log`、120件成功）を再実行し、すべてexit 0。
- EVIDENCE: 独立native reviewer（kiro-reviewer、opus）がAPPROVED。reviewerはscratchpadで各sidecarの手書きstructのfieldを入れ替えると、それぞれのcaseが非0（7・11・6）で失敗することを確認した。
- GAPS: C99・C17・C23と全16構成は2.2。`repr_c_roundtrip.c`の符号なしから`intN_t`への変換は処理系定義（gcc/clangは折り返す）。
- NOTES: tasks.md 2.1は「`run_snapshot.ps1`は期待ファイルがなければ自動作成する」と書いたが、現行のrunner（`tests/snapshot/run_snapshot.ps1`の118–124行）は期待ファイルの欠落をSKIPとして数え、exit 1になる。期待ファイルを先に置く手順はどちらでも有効。実装はsubagent（sonnet）。正式な利用者承認は保留。
