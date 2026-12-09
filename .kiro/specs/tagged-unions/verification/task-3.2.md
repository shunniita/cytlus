# Task 3.2: constructorの型と所有の検査を接続する

2026-11-16 JST。開始版は 382b29f1c3334ad2c96d8e69deeb7a70bbdbd6ef、branch feat/tagged-unions。clean baselineをtarget/tagged-unions/task-3.2/baseline/へ固定した。

## 実装と範囲

要件1.5、1.6、2.1、2.2、2.3、6.5、9.1、10.1のTask 3.2部分を実装した。

ConstructorSite（enum_id、variant_id）とEnumSchema::variantを追加し、ConstructorTable・SemanticModel::constructor_at・ValidatedProgram::constructor_atをValidatedBoundaryへ公開した。

type_constructorはresolve_type（LetAnnotation位置）でType::Variantとmodule.Type::Variantの型名空間を解決し、同名の値や仮引数によるシャドウイングを受けずに可視性・未定義型・struct/非enum誤用・未定義variant・payload個数不一致を1箇所1診断で報告する。完全なconstructorだけConstructorSite・used_types・AggregateCandidateを記録する。report_qualified_non_valueもlookup_named_typeでmodule.Enumの値位置使用を診断する。

moves/flow.rsはConstructorTableを受け取り、expression_uses・check_expression_inputs・aggregate_type・MoveFlow::check_expressionへExpression::Constructorを接続して左から右のmove消費・参照重複・defer捕捉を検査する。暫定compile拒否（`"enum constructors are not yet supported by compilation"`）は型・参照・所有検査の後でdiagnosticsが空のときだけ発火し、Task 3.3完了前にcodegenへ到達することを防ぐ。

## 証拠

- 差分7ファイル: target/tagged-unions/task-3.2/review.diff、SHA-256 635f8099891ee5d49b2e792e3a22cbcabcf6470dd972e2cf25176bff4b12a3b5。
- 507入力のmanifest SHA-256: 2c1fe4c3b82b7537f7ca81a3ecc3a9239cf00b5d5c7ee59a08070814bf4e1ff7。
- 候補compiler: target/tagged-unions/task-3.2/build/debug/cytlusc.exe、SHA-256 57f2614e2db607cb579abb6a0e68a7d768d90bfb231d9b3e2fa526f95a6fef18。
- 原本一覧はfinal-evidence.json。親と独立reviewerが7変更ファイル、全507入力、compiler実体を照合した。

| 検証 | 結果 | ログ名 |
|---|---|---|
| cargo test --all-targets | exit0、1,429 passed、failed/ignored/filtered各0 | rust-final.* |
| cargo clippy --all-targets -- -D warnings | exit0 | clippy-verified.* |
| cargo fmt --all -- --check | exit0 | fmt-verified.* |
| 候補compiler build | exit0 | build-final.* |
| 非enum byte/exit比較 | exit0、40観測一致 | compatibility-final.* |
| cccc変更7files | exit0、7files・1,088functions・parse errors0 | cccc-after-final.*、cccc-changed-table.* |

cccc同一設定・versionの変更7filesは1,070→1,088functions、parse errors0。認知的複雑度合計1,168→1,188（最大60不変、p90=2、p95=5）、循環的複雑度合計2,124→2,158（最大37不変、p90=3、p95=6）。新規type_constructorは認知7・循環5、resolve_constructor_enumは認知1・循環4。

## REDと独立レビュー

constructorの型解決・可視性・禁止操作・move/参照検査の4契約テストが失敗するRED（red.*、exit101、19 passed / 4 failed）を保存し、実装後に全1,429テストが成功した。

fresh read-only subagent（225fd03b-621f-401c-9be5-6431395a042b）が独立レビューを実施し、最終判定APPROVED、未解決の必須指摘なし。審査原文はreview-verdict.md。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: tagged-unions Task 3.2のconstructor型解決・所有/参照検査接続・ValidatedBoundary公開。
- EVIDENCE: 同一507入力hashの1,429 tests、静的検査、40観測比較、RED/GREEN、fresh独立APPROVED。
- GAPS: Task 3.2の必須証拠に不足なし。constructorの評価計画・C99描画はTask 3.3。
- NOTES: 次はTask 3.3。正式承認・FEATURE_GO・push・merge・releaseは未実施。
