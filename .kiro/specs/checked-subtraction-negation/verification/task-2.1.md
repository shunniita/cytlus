# 2.1 固定期待値と副作用の入力を揃える

開始版は `f5ea7ad`。減算8型の固定84件と、符号反転4型の固定24件を数学的な差と整数の値域から決めた。Cドライバーは32ビット整数を使って、8ビットの符号付き・符号なし減算各65,536組と、符号付き反転256値を全数照合する。副作用の順序、未使用の結果、引数側の停止、defer、3演算の共存も固定値とtraceで区別する。

## Review Verdict

- VERDICT: APPROVED
- TASK: 2.1
- MECHANICAL_RESULTS:
  - Tests: PASS。共用runnerのgcc・C99・O0・hostedのprobeは24/24で終了0。原本は `target/checked-subtraction/task-2.1/probe/`。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。`cccc 1.8.0 --no-cache` でCドライバー4関数、解析エラー0、終了0。最大値は `exhaust_sub_i8` の認知10、循環6。`git diff --check` も終了0。
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED。probeの隔離コピーで符号反転の期待値違い、減算のtrace逆転、符号反転の引数停止欠落を作り、固定CSVとrunnerは維持した。3件をそれぞれstdout、stdout、exitの不一致として検出し、runnerは終了1。原本は `task-2.1/mutation-record/`。
- FINDINGS: 修正必須の指摘なし。独立Codexレビューで固定108件を再計算し、すべて一致した。全数照合とC側の型・ABIも確認した。
- REMEDIATION: なし。
- SUMMARY: 数値、trace、停止を区別する24観測を一構成で確認した。全32構成は2.2で検査する。
