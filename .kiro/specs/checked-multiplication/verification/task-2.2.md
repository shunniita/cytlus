# 2.2 全32構成と64ビットの追加照合を実行する

検証した版は `f5c14fcd`。専用suite、乗算だけの入力、64ビット追加照合は同じ `cytlusc.exe` で実行した。

## Review Verdict

- VERDICT: APPROVED
- TASK: 2.2
- MECHANICAL_RESULTS:
  - Tests: PASS。gcc/clang × C99/C11/C17/C23 × O0/O2 × hosted/freestandingの32構成で512観測が成功し、終了0。各構成でi8/u8各65,536組を照合した。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。固定入力113件と、補足2経路の11ハッシュを原本で照合した。Task 2.1のCドライバの複雑度を再利用した。
  - Boundary: WITHIN
  - Boundary audit: CLEAN。乗算だけを使う入力は32構成すべてでhandlerなしにビルドし、終了42。両profileの出力に停止入口はなかった。
  - RED phase: VERIFIED。Task 2.1の固定値・順序・停止の対照試験を参照。
- FINDINGS: 修正必須の指摘なし。公開 `checked_mul` のi64 745件とu64 580件を合わせた1,325件を、C99の8構成すべてで照合した。期待値とドライバの配列は数学的な積と値域から独立に再確認した。
- REMEDIATION: なし。
- SUMMARY: 独立Codexレビューは全512観測の実コマンド、固定期待値、原本stdout・stderr、終了値を照合した。原本は `target/test-logs/checked-multiplication/matrix-20261120T190202893Z-1e370407c6bd418bbd9ede228c5a384d/`、補足と監査結果は `target/checked-multiplication/task-2.2/`。
