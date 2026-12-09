# 2.1 全整数型の固定値と副作用を検証する

対象は `3659b25` と専用fixture 4ファイル。固定値110件をBigIntegerによる積と型の値域から独立に照合した。i8/u8は各65,536組をCの広い型で検査し、範囲外の符号付き積を狭い型へ変換しない。

## Review Verdict

- VERDICT: APPROVED
- TASK: 2.1
- MECHANICAL_RESULTS:
  - Tests: PASS。gcc/C99/O0/hostedで16観測が成功し、終了0。ログのstdout、stderr、終了値、引数と不変入力64件を独立レビューで再照合した。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。Cドライバの `cccc 1.8.0 --no-cache` は1ファイル・3関数・解析エラー0。最大認知的10、循環的6。CytlusとPowerShellは計測対象外。
  - Boundary: WITHIN
  - Boundary audit: CLEAN。既存ランナーに16件を渡し、観測の期待値は専用CSVに置いた。
  - RED phase: VERIFIED。変更コピーでi16の誤値と左右順の逆転をstdout不一致、左引数の停止欠落を終了値不一致として検出し、終了1。
- FINDINGS: 修正必須の指摘なし。8整数型、各1回の評価、結果の破棄、左右の停止、defer、既存3演算との併用を確認した。
- REMEDIATION: 対照試験の初回はコピーにrunnerがなく失敗した。原本を別名で保存し、runnerを補った実行で3つの異常を検出した。
- SUMMARY: 独立Codexレビューで期待値と検出力を確認した。原本は `target/checked-multiplication/task-2.1/{probe,mutation,mutation-missing-runner}/`。
