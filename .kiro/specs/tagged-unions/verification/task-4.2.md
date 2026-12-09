# Task 4.2: 網羅性・arm束縛・結果型を検査する

2026-11-16 JST。開始版は 5590752b85c6442ce559e3ccceb263974436843c、branch feat/tagged-unions。clean baselineをtarget/tagged-unions/task-4.2/baseline/へ固定した。

## 実装と範囲

要件3.1、3.2、3.3、3.4、3.5、3.6、4.1、4.2、4.3、4.4、5.1、5.2、5.3、5.4、5.5、5.6、10.1のTask 4.2部分を実装した。

src/semantic/tagged_unions.rsでcheck_match_scrutinee・MatchArmTracker・check_variant_pattern・check_match_arm_pattern・check_match_exhaustiveness・declare_pattern_binding・report_mismatched_arms・unify_any_value_arms・unify_inferred_match_arms・type_match_expressionを実装し、src/semantic.rsのcontextおよびStatement::Matchとsrc/semantic/typing.rsのTypingContext・Expression::Matchへ接続した。scrutineeを外側scopeで検査して非enumを拒否し（Unknown連鎖を抑止）、全armで同じenum・存在variant・arity・重複variant・wildcard後および全variant被覆後の到達不能arm・宣言順の不足variantを検査する（未知enum・未知variant時は偽の非網羅・偽の到達不能を連鎖しない）。

pattern束縛はMutability::Immutableでarm専用scope・DeferShadowFramesに登録し、予約名・struct/import名衝突・earlier defer shadowing禁止・重複binder・代入拒否を適用して別armとmatch後へ持ち越さない。declarations・references・literalsへの宣言型・参照対応・リテラル確定を直接記録した（src/semantic/references.rsのテスト用recorded_declarationおよびsrc/semantic.rsのinspect_bodies_for_testで検証）。式matchは期待型伝播と独立推論一致・Unknown連鎖抑止・Expectation::AnyValueと値位置でのUnit拒否/式文と外側Unit armでのUnit許可を区別し、文matchはsrc/semantic/returns.rsで全armがreturn充足する場合のみ返却経路と数える（whileをreturnに数えない）。有効matchは暫定コンパイルガード（`"match expressions and statements are not yet supported by compilation"`）で止め、意味エラー時にはガードを出さない。

## 証拠

- 差分6ファイル: target/tagged-unions/task-4.2/review.diff、SHA-256 b8191b71936490bf8f78b0968e5ead68539e96be566388922e0156e29fb570ed。
- 507入力のmanifest SHA-256: 6e4b322c4d8ff97b908fc11b4ed270678b5970875d41a2e005f1e03232efb293。
- 候補compiler: target/tagged-unions/task-4.2/build/debug/cytlusc.exe、SHA-256 615fdc2420861f35568bd21b4ed270678b5970875d41a2e005f1e03232efb293。
- 原本一覧はfinal-evidence.json。親と独立reviewerが6変更ファイル、全507入力、compiler実体を照合した。

| 検証 | 結果 | ログ名 |
|---|---|---|
| cargo test --all-targets | exit0、1,441 passed、failed/ignored/filtered各0 | rust-final.* |
| cargo clippy --all-targets -- -D warnings | exit0 | clippy-verified.* |
| cargo fmt --all -- --check | exit0 | fmt-verified.* |
| 候補compiler build | exit0 | build-final.* |
| 非enum byte/exit比較 | exit0、40観測一致 | compatibility-final.* |
| cccc src + tests/tagged_unions_contract.rs | exit0、41files・2,653functions・parse errors0 | cccc-after-final.*、cccc-comparison.json |

cccc同一設定・versionの対象41files（parse errors0）は2,607→2,653functions、認知的複雑度合計3,476→3,535（最大71不変、median=0、p90=3、p95=6）、循環的複雑度合計5,656→5,760（最大53不変、median=1、p90=4、p95=7）。変更6filesの前後比はsrc/semantic.rs（cog 384→390 / cyc 752→758）、src/semantic/references.rs（cog 71→71 / cyc 82→84）、src/semantic/returns.rs（cog 2→3 / cyc 14→19）、src/semantic/tagged_unions.rs（cog 37→89 / cyc 63→153）、src/semantic/typing.rs（cog 429→429 / cyc 866→866）、tests/tagged_unions_contract.rs（cog 26→26 / cyc 60→61）。

## REDと独立レビュー

scrutinee・pattern・arm結果型・束縛隔離・return充足を検証する単体テストと契約テストのRED（red.*、exit101）を保存し、実装とレビュー指摘解消後に全1,441テスト（`src/lib.rs` 842/842、`tests/tagged_unions_contract.rs` 29/29含む）が成功した。

fresh read-only subagent（9c5fda40-83c9-4ed8-84fd-7862f3a8464a）による初回レビューはNEEDS_FIXES（Blocking: 1［全variant被覆後の末尾`_`到達不能検査］, Important: 2［推論経路`Unknown`連鎖抑止・未知variantからの非網羅連鎖抑止］, Minor: 3）。修正・再検証後に別のfresh read-only subagent（81e97a4d-cbfc-4110-92c4-a9d99127567f）が再レビューを実施し、最終判定APPROVED（Blocking: 0, Important: 0, Minor: 1）。審査記録はreview-verdict.md。Minor指摘（`Value(Unknownを含む型)`要素位置での全`Unit` arm時は先行型解決エラーにより`expected_unknown`で抑止）は非ブロッキング。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: tagged-unions Task 4.2のmatch scrutinee・pattern網羅性・arm不変束縛・結果型・全arm return充足検査。
- EVIDENCE: 同一507入力hashの1,441 tests、静的検査、40観測比較、RED/GREEN、fresh独立APPROVED。
- GAPS: Task 4.2の必須証拠に不足なし。所有・move境界・borrow分離・evaluation/C99コード生成・observeモード・defer再実行はTask 5.1〜7.3、公開compile受理はTask 6.2。
- NOTES: 次はTask 5.1。正式承認・FEATURE_GO・push・merge・releaseは未実施。
