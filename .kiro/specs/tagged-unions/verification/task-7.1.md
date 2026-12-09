# Task 7.1: 専用runner・fixture・固定oracle

開始版は `4fce3c153aa575581fcaecb52b3c1327dd0d46b4`。既存worktreeとPR #63を保持し、独立branch `test/tagged-unions-completion-20261116` に新規Validationファイル7件を追加した。コンパイラと既存期待値は変更していない。

`tests/tagged_unions/README.md` に再現command・44固定oracleと要件の対応・証拠形式を記載した。既存CapturedCommand、record、freestanding custom trap handlerを再利用する。driverの境界はscalar exportだけで、enumの実装は実生成Cで動作する。probeは全matrixと区別し、部分指定の通常実行は拒否する。

## 実測と対象版

- RED: runner未作成の状態で契約testを実行し、実際のexit 1を保存。`target/tagged-unions/task-7.1/red-contract.log`。
- 最終契約: `pwsh -NoProfile -File tests/tagged_unions/test_matrix.ps1`、exit 0、33件。実起動不能・timeout・exit 7、欠落/重複lane・case、値/順序違い、壊れたoracle、偽のPASSを拒否する。`contracts-final.stdout.log` / `stderr.log`。
- probe: `pwsh -NoProfile -File tests/tagged_unions/run_matrix.ps1 -Compiler gcc -Standard c11 -Optimization O0 -Profile hosted -Probe`、exit 0、44/44。完全な入力hash・50 commandと両stream・exitは `target/test-logs/tagged-unions/matrix-20261116T033238755Z-f5ee4a8f583a4643a5b09edb4ed91e31/`。
- 初回fixtureの配列型推論・int/float cast不正による拒否も保存した。既存の型規則へfixtureだけを合わせ、oracleは変更していない。
- outer command/exit対応は `target/tagged-unions/task-7.1/commands.json`。最初のRED/probeの未保存の開始時刻はnullのまま明示した。
- task-only差分SHA-256: `d8223fbf81548c985c84fb19f1b0b4a01544f03ee12b8a0678de9336778c01ba`。入力manifest: `43aa2cf963806eb263fedbfe4ca8d0294f5532be5de35f6711350a1f7d4cac22`。

fresh native reviewer `/root/review_tagged_7_1` が全入力・44ケースの固定値/trace・全command/streamを照合し、最終値違い＋偽PASSの独立反例も実行した。**APPROVED**、重大・必須指摘なし。原本 `target/tagged-unions/task-7.1/review-verdict.md`、SHA-256 `19eeb486131bd143861008ed7f7fbfd145412149c34e3d4988648366fdcb0698`。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 7.1 の実行入口・固定oracle・失敗検出契約・代表一構成を完了。
- EVIDENCE: 上記のRED、33契約、実生成C 44観測、入力/差分hash、独立APPROVED。
- GAPS: 全32構成と実freestandingはTask 7.2。Windows、標準全体、技術的GOは未確認。
- NOTES: 正式承認・feature_go・merge・releaseは保留のまま。
