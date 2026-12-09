# Task 7.2: 実生成Cの全32構成

開始版は `bc80a7eff0d26f22fbaf8e23d2de6b1fd3ad0b39`。Task 7.1で独立承認されたrunnerを使用した。初回全構成の成功を保存後、move型enumを再初期化するloopにarm内deferを加え、2ケースのtraceを固定契約から補強した。残り42行は不変。コンパイラ・driver・runnerに変更はない。REDは検証拡充のためN/A。

## 最終実測

`pwsh -NoProfile -File tests/tagged_unions/run_matrix.ps1`、exit **0**。

- gcc/clang × C99/C11/C17/C23 × O0/O2 × hosted/freestanding、32構成。
- 各44ケース、計1,408観測。hosted 704、freestanding 704。
- trap 96観測（hosted marker/43、freestanding custom handler/42）、外部非復帰64観測（C_STOP/44）を含む。
- 構築/subject一回・非選択arm、値copy/projection、観察後更新と添字/bounds、所有・loop・defer、再帰storage、非root payload型閉包と未使用extern除外を実生成Cで検査した。
- freestanding部分は `-ffreestanding -fno-builtin` の別objectにし、既存handlerとC driverへlinkした。

outer command・UTC・exit・両streamは `target/tagged-unions/task-7.2/command-final.json` と `matrix-final.stdout.log` / `stderr.log`。完全証拠は `target/test-logs/tagged-unions/matrix-20261116T034222530Z-b3a337c2462b4a509ab1cfc1adede765/`。

入力manifest SHA-256は `6012b8349b392b0c906bd415d14511a00a114171bdcc8efb9472bf68cd97bc1c`、summaryは `d6f65e73408222bcb8798cc4d342197fd838b8888385311d87aeb396d75a738d`。56入力hashと全caseを親の `audit.json` でも読み戻し照合した。task-only差分は2ファイル、SHA-256 `9a1fe8e651e6d1d40b7d9407b7653a7f365b0f0d059c1d52266ccb58d65aec6b`。

fresh native reviewer `/root/review_tagged_7_2` は全1,463 command記録・実stream・32lane・1,408観測とC生成/compile/linkを独立照合し、旧loop traceの偽PASS・停止後の余計なdefer出力を拒否した。**APPROVED**、重大・必須指摘なし。重いmatrixの重複実行なし。原本 `target/tagged-unions/task-7.2/review-verdict.md`、SHA-256 `2bddd732a5ab5ff7ec6d360a9fbdc40d3a3733ba46ff0c782fc860af46fb803a`。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 7.2の実生成C全32構成・固定oracle1,408観測。
- EVIDENCE: 最終command exit 0、全hash/command/streamの独立照合、負対照、APPROVED。
- GAPS: Task 7.2内の未達なし。Windows、Task 7.3/8、feature GOは未確認。
- NOTES: 仕様の正式承認・merge・releaseを保留し、次はTask 7.3。
