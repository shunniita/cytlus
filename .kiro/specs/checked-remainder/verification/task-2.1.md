# 2.1 全整数型の固定値と副作用の入力を揃える

対象は `a75e81ef` と専用fixture 4ファイル。120件の固定値を数学的な剰余から求め、MIN÷−1の失敗も区別した。i8/u8各65,536組はC側の広い型で照合する。

## Review Verdict

- VERDICT: APPROVED
- TASK: 2.1
- MECHANICAL_RESULTS:
  - Tests: PASS。gcc/C99/O0/hostedで17観測が成功し、終了0。原本と不変入力64件を再照合した。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。Cドライバのcccc 1.8.0は1ファイル・3関数、解析エラー0。最大は `exhaust_rem_i8` の認知的14／循環的8。
  - Boundary: WITHIN
  - Boundary audit: CLEAN。固定値とtraceを専用CSVで照合し、共有runnerとhandlerを使用した。
  - RED phase: VERIFIED。コピーを変え、i16の誤値と順序逆転をstdout、左側の停止欠落を終了値の不一致として検出した。
- FINDINGS: 修正必須の指摘なし。ゼロの各形式、引数の評価、副作用と停止、defer、旧演算と同名の利用者関数を照合した。
- REMEDIATION: なし。
- SUMMARY: 独立レビューの原本は `target/checked-remainder/task-2.1/`。
