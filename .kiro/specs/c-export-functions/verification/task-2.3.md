# Task 2.3 C組込みの利用手順

## Status Report

- STATUS: READY_FOR_REVIEW
- TASK: 2.3
- TASK_BRIEF: 全scalarの互換prototype、C main、生成/link/run手順、ABI・未定義動作・FP環境と機能範囲を利用文書へ反映する。
- FILES_CHANGED: README.md、README.ja.md、docs/LANGUAGE_SPEC.md、steeringのproduct.md・tech.md・roadmap.md。
- RED_PHASE_OUTPUT: N/A。文書変更と実行例の直接検証。
- TESTS_RUN: 掲載した3コマンドは全てexit 0。Cyan/Cの掲載コードは実行fixtureと一致し、追加15リンク/anchorも有効。
- CONCERNS: 標準14段の最後のfloat-releaseが失敗しており、feature GOは未判定。

## Review Verdict

- VERDICT: APPROVED
- TASK: 2.3 — UsageAndEvidence
- MECHANICAL_RESULTS: 文書例の全command・完全stream・入力/生成C/binary/snippet hash・gcc/Cargo/rustc/PowerShell versionを独立照合。baseline819ファイル中、所有6文書だけが変わり813ファイルは不変。diff-check、15リンク/anchor、全prototype、限定した未完了・credential検索は成功。MarkdownのみなのでccccはN/A。
- FINDINGS: 必須修正なし。要件5.3–5.6とdesign UsageAndEvidenceが一致する。外部TUの検証限界、未指定関数の扱い、未使用通常関数のextern link依存を確認した。
- REMEDIATION: なし。
- SUMMARY: 主担当が作成した文書を、作成に関与していないnative reviewerが承認した。ホストの新規thread上限によりtask2.2のreviewerを再利用した。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: AC 5.3–5.6の利用手順と信頼境界。
- EVIDENCE: clean baseline `8eb89af541ca236ccfce215287c9f36005138c62`。`target/c-export-task23/{baseline.json,task-only.diff,scope-audit.json,execution.json}`と各完全log・docs原本を保存した。task差分SHA-256は`19dca7751505273f8d5eab19762bd25c2b6338c593bbd9542ccae3d7e9d758b1`。
- EVIDENCE: PowerShell 7で、文書から抽出したcargo run・gccによる別TUのcompile/link・実行をそのまま行い、全てexit 0。全8整数端値、bool、明示/省略Unit、ゼロ引数とC mainを含む例である。
- EVIDENCE: 日本語の追加節はnatural-japanese quickで確認し、lintの指摘0件、全14段落を点検した。技術的事実と測定件数を変える箇所は、承認対象仕様と実測へ照合した。
- GAPS: feature全体の完了は2.4。float-releaseの失敗は別の上流検証基盤の問題として調査する。正式な利用者承認は保留。
- NOTES: 既存の「export未対応」記述と古いtest件数を実装・実測へ同期した。repr(C)等の後続範囲は維持した。
