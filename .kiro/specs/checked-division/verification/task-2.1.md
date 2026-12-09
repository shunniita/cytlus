# 2.1 全整数型の固定値と副作用の入力を揃える

対象は `34461779` と専用fixture 4ファイル。固定値120件を0方向へ丸めた数学的な商と値域から照合した。i8/u8の全組合せを広い型で計算し、Cの除数0を回避する。i8の最小値÷−1も広い型で計算し、値域外と判定する。

## Review Verdict

- VERDICT: APPROVED
- TASK: 2.1
- MECHANICAL_RESULTS:
  - Tests: PASS。gcc/C99/O0/hostedの17観測が成功し、終了0。原本と不変入力64件を照合した。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。Cドライバのcccc 1.8.0は1ファイル・3関数・解析エラー0。最大は `exhaust_div_i8` の認知的13／循環的8。CytlusとPowerShellは計測対象外。
  - Boundary: WITHIN
  - Boundary audit: CLEAN。固定値とtraceは専用CSVで照合する。既存runnerとhandlerを再利用した。
  - RED phase: VERIFIED。コピーを改変し、i16の誤値と評価順の逆転をstdout、左引数の停止欠落を終了値の不一致として検出した。
- FINDINGS: 修正必須の指摘なし。リテラル・定数式・実行時の0、評価順、各1回の評価、破棄、左右停止、deferを固定した。通常関数 `div_i32`、内部 `cytlus_div_i32`、通常除算 `cytlus_checked_div_i32` を同じC出力で区別した。
- REMEDIATION: なし。
- SUMMARY: 独立Codexレビューで数学的な期待値と原本を照合した。原本は `target/checked-division/task-2.1/{probe,mutation}/`。
