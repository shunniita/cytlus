# 2.2 生成Cを全32構成で実行する

対象は `c6b350ff227420e0c3e40b94543166ef57cf3dd5`。WindowsのPowerShell 7.7とMSYS2 UCRTで `pwsh -NoProfile -File tests/checked_subtraction_negation/run_matrix.ps1` を実行した。gcc・clang、C99/C11/C17/C23、O0/O2、hosted/freestandingの全32構成で24件ずつ成功し、768観測、終了0。

## Review Verdict

- VERDICT: APPROVED
- TASK: 2.2
- MECHANICAL_RESULTS:
  - Tests: PASS。8ビット減算の全組合せとi8反転の全値を各構成で検査した。3つの引数停止例はtrace `31`、`41;42`、`71` の後、hostedの `CYTLUS_ABORT` と終了43、freestandingの `CYTLUS_TRAP_HANDLER` と終了42が固定値と一致。原本は `target/test-logs/checked-subtraction-negation/matrix-20261120T180200149Z-93a3bfda128a49f88eddecfee74c90a3/`。
  - 停止ハンドラー不要: PASS。減算8型と反転4型の境界入力を取り出し、単独で32構成のビルド・実行を確認した。全実行が終了42で、両生成Cに停止入口は無い。原本は `target/checked-subtraction/task-2.2/no-trap/`、再現手順は同階層の `check_no_trap.py`。
  - Static checks: PASS。両検証のcompiler SHA-256は `d6fb64a17c98dfda93f4627021c9547a225f0d9a4a8c38bc32ed463f550ba605`。768観測と113ファイルのハッシュを照合した。原本は `task-2.2/audit.json`。Cドライバー4関数のccccは変更のない2.1の原本を再利用した。
  - Boundary: WITHIN
  - Boundary audit: CLEAN
- FINDINGS: 修正必須の指摘なし。
- REMEDIATION: なし。
- SUMMARY: 独立Codexレビューは全構成の生ログとSHA-256、引数で停止するケース、停止入口を含まない別入力を確認した。GitHub Actionsおよび実機bare-metalは未確認。
