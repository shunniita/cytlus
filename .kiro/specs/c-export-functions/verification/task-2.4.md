# Task 2.4 全体回帰・統合の引き継ぎ

## Status Report

- STATUS: READY_FOR_REVIEW
- TASK: 2.4
- TASK_BRIEF: 全40基準、設計上の境界、全体回帰、原本と現在のhashを照合し、feature判定の完全証拠を揃える。
- FILES_CHANGED: verification/coverage.md、verification/task-2.4.md。compilerとfixtureの変更はない。
- REQUIREMENTS_CHECKED: 全40基準。特に4.4–4.7、6.1–6.5の跨る契約。
- DESIGN_CHECKED: ExportSyntax→ExportContract→FixedNames→FunctionEmission→LinkExecution→UsageAndEvidenceの境界と依存方向。
- RED_PHASE_OUTPUT: N/A。実装済み機能の統合と証拠照合。上流readerの実RED/GREENは別の修正記録へ保存した。
- TESTS_RUN: 標準の初回13段が成功し、最後のfloat-releaseは修正後47/47成功。Rust1013、snapshot117、算術9564、C11全E2E117×4構成、C23名前probe、出力契約、matrix契約140、float候補18。評価順序は全16構成2208観測・契約2856、exportは全16構成80実行、非復帰は32実行、文書の3commandも成功。失敗・skipの残りなし。
- EVIDENCE: target/c-export-validation/{audit.json,scan.json,compact,order-rest}。338入力中、上流修正の2ファイル以外は標準/EO実測時と現在値が一致し、その2ファイルは修正後の実行証拠へ結合した。cyanc SHA-256は57005ba2f3cbcdfdb38d659aba9c315ad9dab62e566c0250d3658df3d1c8548e。
- CONCERNS: 新規native threadの上限により主担当がmanual fallbackで記録を作成した。別Codex CLIへの送信は、以前のextern送信承認では今回のexport payloadを含まないと自動審査が判断し、実行前に拒否した。最終レビューは本taskの作成に関与していない既存native reviewerで行い、contextを再利用した制約を残す。checkbox・feature GO・正式承認はまだ変更しない。

上流の失敗はc-target-fidelity Task10に属し、481c82dで修正・47件の再検証・独立nativeレビューを完了した。詳細は[修正記録](../../../../docs/float-compiler-path-20261101.md)。既存のraw record・source identity・configuration/較正hashは保持した。

## Integration evidence

LexerのHashと通常識別子exportから、Parserが通常FunctionDefへ属性Spanを渡す。semanticは既存signatureのABI検査だけを共有し、本体の型やcall plannerを分岐させない。CNamesは固定外部名がある場合の31文字モードを再利用する。生成器は従来の共通signature/body経路を使い、ゼロ引数void、固定scalar型、通常関数のlinkageと本体を保持する。別TUのC main、往復・再帰・評価順序・停止と専用非復帰probeで実際の生成物を検証した。

索引はcheckout一致・2026-11-01T14:03:58Z世代を確認し、parse_export_functionからparse_program/parse_functionの接続を辿った。根拠のcoverageはmetadata_changed、PowerShellの一部はpartialだったため実ソースで補った。CNamesのproduction callerも実ソースで確認し、グラフの網羅性は主張しない。

新しいheader/DLL/visibility/module/reachability/library CLI・予約名集合・dummy body・独立call plannerを導入していない。全40基準は[対応表](coverage.md)、各taskの独立レビューはtask-1.1〜task-2.3.mdを参照する。残る作業はこの統合レビューとcontrollerによる完了記録だけである。

## Controller completion

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: task2.4の全体回帰・統合・40/40基準の照合。
- EVIDENCE: 独立nativeレビューAPPROVED/GO、完全logと現在のhashをcontrollerも照合した。全7leaf taskとfeature判定はimplementation-validation.md、reviewerの対象版と制約はintegration-review.md。
- GAPS: 正式な利用者承認・merge・releaseは別工程。
- NOTES: 上記のStatus Reportはレビュー時点の引き継ぎを保持したもの。レビュー後は完了記録・checkbox・spec/steeringの状態だけを同期した。
