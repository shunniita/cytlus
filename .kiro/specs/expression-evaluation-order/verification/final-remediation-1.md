# Final remediation 1: 変異harnessの改行互換

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: FIX
- CLAIM: OrderValidationの追加値gateが、中央oracleの許容するCRLFを誤拒否するLOCAL不具合の修復
- EVIDENCE: clean baseline `58859a4b14dcf30ef575df4cbb61423f88c8467e`。2ファイルの固定hash/差分一致。実装担当READY_FOR_REVIEW、独立レビューAPPROVED
- GAPS: Windows実行・正式float認定・task8.2全体・FEATURE_GOは未確認のまま
- NOTES: 比較用局所値だけCRLF→LF。raw Result/JSON/log、厳密値/trace、変異/構造検査を維持し、productionやoracleは変更しない

同じ最終回帰をbaseline helperへ適用したREDは、slot13・共有21・共有31のCRLF3件だけがexit1。修復後は20 synthetic契約が成功し、bare CR・先頭末尾空白・余分な行・誤値を拒否する。共有21では追加の値破壊検査をLF/CRLFどちらも実行する。

実Test-OrderMutationsへ保存済み実artifactを再生し、binaryはcopyだけで追加実行しない。再生をWindows実行と主張せず、元のraw文字列とlog/JSONを保持する。

- unit32、matrix集約140、C11四構成、全16構成が成功
- 全16構成の実観測1,760・実変異96と、別枠のsynthetic契約320が成功。GCC167/Clang166 checks
- 最終compactは通常12段成功、既知float/releaseの2段失敗、timeoutなしexit1。全体成功へ読み替えない
- 独立レビューで全671 tracked freezeと7,814証拠hash、24 laneのartifact303件/raw stream7,632件を照合

完全証拠は `target/task-evidence/task-8.2-remediation-1/` の `remediation-report.md`、`sourcefreeze.json`、`task-only.patch`、`red-final/`、`green/`、`final-*/`、`evidence-manifest.json`。初回LOCAL反例と横断検証は `target/task-evidence/task-8.2/` に保存する。

本修復の完了は、残るUPSTREAM（c-target-fidelity）のWindows正式検証を免除しない。
