# Task 3.3: constructorの評価計画と描画を統合する

2026-11-16 JST。開始版は 2926aa69c8723f7a83405c8e74268997fdc62b12、branch feat/tagged-unions。clean baselineをtarget/tagged-unions/task-3.3/baseline/へ固定した。

## 実装と範囲

要件1.5、2.4、2.5、6.5、9.4、9.7のTask 3.3部分を実装した。

src/semantic/evaluation.rsでintrinsic_sensitive・EvaluationPlanner::expressionへExpression::Constructorを接続し、payloadを左から右へ走査してself.aggregateへ渡すようにした。またEvaluationTable::validateのOrderedAggregate型検証にResolvedType::Enum(_)を追加し、2個以上の順序感受引数を持つconstructorにOrderedAggregate計画が発行される契約を統合した。

src/codegen/tagged_unions.rsにrender_constructorとrender_ordered_constructorを追加し、src/codegen.rsとsrc/codegen/sequencing.rsへ接続した。順序化一時slotが不要な場合は選択variant（または引数なしvariantのcytlus_empty、payloadなしenumのtag単体）だけを初期化するC99複合リテラルを描画し、OrderedAggregate時は宣言順にpayloadへ書き込んだ後で最後にcytlus_tagを確定してPlanLedgerへ記録する。あわせてsrc/codegen.rsのgenerate_expression_statementで式文constructorを`(void)(...)`化し、C99の`-Wall -Wextra -Werror`におけるunused-value警告を回避した。src/semantic.rsの暫定compile拒否ガード（`"enum constructors are not yet supported by compilation"`）を撤去し、src/reachability.rsの単体テストにconstructor引数内の呼び出し保持を追加した。

## 証拠

- 差分7ファイル: target/tagged-unions/task-3.3/review.diff、SHA-256 62a203fd87ef430ff879a0f5c8d196207dcaae7b592c063d7b4b18c65a0b17de。
- 507入力のmanifest SHA-256: 7db5c5c41b2ade8b4479194f648b0cd01788d4176ac5dda26ff16d17a95cf94a。
- 候補compiler: target/tagged-unions/task-3.3/build/debug/cytlusc.exe、SHA-256 58aa9166a40ed2a9094339db84d39f79163c328e99428a986f66ce7b170063b6。
- 原本一覧はfinal-evidence.json。親と独立reviewerが7変更ファイル、全507入力、compiler実体を照合した。

| 検証 | 結果 | ログ名 |
|---|---|---|
| cargo test --all-targets | exit0、1,430 passed、failed/ignored/filtered各0 | rust-final.* |
| cargo clippy --all-targets -- -D warnings | exit0 | clippy-verified.* |
| cargo fmt --all -- --check | exit0 | fmt-verified.* |
| 候補compiler build | exit0 | build-final.* |
| 非enum byte/exit比較 | exit0、40観測一致 | compatibility-final.* |
| cccc 8files（変更7files含む） | exit0、8files・1,070functions・parse errors0 | cccc-after-final.*、cccc-comparison.json |

cccc同一設定・versionの対象8files（src/codegen/tests.rs含む、parse errors0）は1,060→1,070functions、認知的複雑度合計1,336→1,342（最大71不変、p90=2、p95=5）、循環的複雑度合計2,170→2,183（最大44不変、p90=3、p95=6）。変更7filesの前後比はsrc/semantic.rs（cog 386→384 / cyc 755→751）、src/semantic/evaluation.rs（cog 238→238 / cyc 401→402）、src/codegen.rs（cog 157→158 / cyc 285→286）、src/codegen/sequencing.rs（cog 34→34 / cyc 57→58）、src/codegen/tagged_unions.rs（cog 11→17 / cyc 8→15、新規render_constructor cog 5 / cyc 3、render_ordered_constructor cog 1 / cyc 2）、src/reachability.rs（cog 46→46 / cyc 73→73）、tests/tagged_unions_contract.rs（cog 23→24 / cyc 47→54）。

## REDと独立レビュー

constructorの暫定拒否ガード撤去・OrderedAggregate計画・C99複合リテラルおよび順次構築（gcc/clang `-std=c99 -Wall -Wextra -Werror -pedantic-errors`コンパイル＆実行）を検証する契約テストのRED（red.*、exit101、20 passed / 4 failed）を保存し、実装後に全1,430テスト（`tests/tagged_unions_contract.rs` 24/24含む）が成功した。

fresh read-only subagent（38e2d082-ce0e-46fb-ab95-b7cc3d81fb69）が独立レビューを実施し、最終判定APPROVED（Blocking: 0, Important: 0, Minor: 2）。審査原文はreview-verdict.md。Minor指摘（テスト名・アサーションメッセージの軽微な不整合、payload読み出しを含む完全実行検証はTask 4〜7）は非ブロッキングであり、match統合・32構成matrix時にあわせて整理する。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: tagged-unions Task 3.3のconstructor評価計画・C99描画統合・暫定拒否ガード撤去。
- EVIDENCE: 同一507入力hashの1,430 tests、静的検査、40観測比較、RED/GREEN、fresh独立APPROVED。
- GAPS: Task 3.3の必須証拠に不足なし。matchの構文・型・所有・描画はTask 4.1〜6.2、32構成実行matrixはTask 7.1〜7.2。
- NOTES: 次はTask 4.1（グループ3完了）。正式承認・FEATURE_GO・push・merge・releaseは未実施。
