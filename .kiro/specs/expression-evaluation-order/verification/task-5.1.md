# Task 5.1 検証記録

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: 最大read chainのroot→必要な添字capture→projectionを、名前付きstorageと各1回の評価で生成するtask 5.1
- EVIDENCE: clean baseline `1499647211409bdb8923f63c2b34df7132d82f91`、現行5ファイルと固定hash/patch一致。実装担当READY_FOR_REVIEW、独立レビューAPPROVED
- GAPS: compactの既知Linux float/float-release制約が継続。place・while・最終feature検証は後続task
- NOTES: 文書・task状態更新は検証対象sourceを変えない。FEATURE_GOではない

## 実測

- Rust870件、snapshot89件、array生成C128件、stack69件、fmt/clippy/diff成功
- 実生成C272実行: C11 24ケースとC99 projection 10ケース × GCC/Clang × O0/O2 × trace/元C。正常232、期待trap32、entry marker付きtimeout8。固定oracleと7入口markerの一致件数を保持
- REDは未変更baseline生成器で構造3失敗・1成功、exit101。対応assertionはGREENでも保持した。baselineのruntime traceは偶然成功しており、runtime REDとは主張しない
- bindingの元storageを保持し、不要な全配列コピー/read pointerを追加しない。call/literal backing、member-only空indices、nested index内の独立plan、代入添字内の独立readを確認
- semantic/types/names/place/while、既存snapshot、array/stack期待値は変更なし

完全command・stdout/stderr・source copiesは同一workspaceの `cyan-evaluation-baselines/task5.1/`。主なGREENは `final-trace-command/`、`final-trace/`、`cargo-final/`、`snapshot-final/`、`fmt/`、`clippy/`、`array-generated/`、`array-stack/`。差分とhashは `target/task-evidence/task-5.1/`。patch SHA-256 `9b017b609214191b00e4d7c0e0cec7a2f30cfb502c0eac66d100a5334b659de5`。

## 標準検証の制約

compactは先頭10群成功、全体exit1。独立レビューでfloatの18 recordを照合し、16 matrixは各483測定qualifiedとparentheses関連2件の未検証/失敗、2 calibrationは各362測定qualifiedだがWindows PE限定runtime同定で全体unverifiedを確認した。`.exe`固定参照と完全candidate不足は既知制約であり、full passやtarget qualificationに読み替えない。
