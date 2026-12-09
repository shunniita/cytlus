# 2.2 全32構成と64ビットの追加照合を実行する

対象版は `1d226a4c`。専用suite、剰余だけの入力、64ビット追加照合に同じコンパイラを使った。

## Review Verdict

- VERDICT: APPROVED
- TASK: 2.2
- MECHANICAL_RESULTS:
  - Tests: PASS。gcc/clang × C99/C11/C17/C23 × O0/O2 × hosted/freestandingの32構成で544観測が成功し、終了0。各構成でi8/u8各65,536組も照合した。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。固定入力113件と補足2経路のハッシュを現物で照合した。Cドライバの複雑度はTask 2.1の記録を再利用した。
  - Boundary: WITHIN
  - Boundary audit: CLEAN。剰余だけを使う入力は全32構成でhandlerなしに実行し、終了42。生成Cに停止入口はなかった。
  - RED phase: VERIFIED。固定値・評価順・停止の対照試験はTask 2.1を参照。
- FINDINGS: 修正必須の指摘なし。公開名のi64 808件とu64 616件を、C99の8構成で数学的な期待値と照合した。
- REMEDIATION: なし。
- SUMMARY: 独立レビューで全原本、期待値と入力ハッシュを照合した。専用suiteは `target/test-logs/checked-remainder/matrix-20261120T213946594Z-8bde02159ba847de819b4e0725e574fc/`、補足は `target/checked-remainder/task-2.2/`。
