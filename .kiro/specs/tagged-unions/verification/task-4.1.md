# Task 4.1: 既存の識別子を維持して式matchと文matchを解析する

2026-11-16 JST。開始版は 45f6627b5980598a064e51d7642bc2e9e256454b、branch feat/tagged-unions。clean baselineをtarget/tagged-unions/task-4.1/baseline/へ固定した。

## 実装と範囲

要件3.1、3.2、3.5、5.1、5.4、5.5、8.2、9.5、9.6、10.1のTask 4.1部分を実装した。

src/ast.rsに共有のMatchArm<B>、Statement::Match、Expression::MatchおよびExpression::span()を追加した。src/parser/tagged_unions.rsでTask 2.1のdead_code属性を外してparse_match_patternを本経路へ接続し、診断を発行しないLexer複製先読み（peek_match_opening_lbrace・skip_balanced_parens・peek_match_first_arm_body）とis_match_start・is_statement_match_start・parse_match_header・parse_match_arms・parse_match_expression・parse_match_statementを実装した。

src/parser.rsのparse_statement・parse_defer_statement・parse_prefixを文脈キーワードmatch入口へ接続し、変数名/型名/struct名/structリテラル/enum名/constructor/module修飾呼び出し/if・while・forでの既存match(...)呼び出しと空ブロックを維持しつつ、式match（閉じ`}`で停止）・文match（閉じ`}`の先へ前進）・bool条件式match・defer matchを解析する。全腕で`,`区切りを要求（末尾`,`のみ許容）し、空match・式match内のブロック腕・腕混在・不正patternを単一診断で拒否して後続の独立宣言を回復する。公開compile経路ではsrc/semantic.rs（Statement::Match）およびsrc/semantic/typing.rs（Expression::Match）に暫定コンパイルガード（`"match expressions and statements are not yet supported by compilation"`）を置き、全AST走査パス（cnames・codegen・evaluation・moves/flow・references・returns）へ分岐を接続した。

## 証拠

- 差分12ファイル: target/tagged-unions/task-4.1/review.diff、SHA-256 63aaa5c9fae80d58976fbce21483708438b9b5142e8b0c76814307809e0a54d1。
- 507入力のmanifest SHA-256: b414e1a09763afc685135f40159acebdc782b9778adbdb2b17ecab9e795a1869。
- 候補compiler: target/tagged-unions/task-4.1/build/debug/cytlusc.exe、SHA-256 cd89af7475fef8f84086dc62809c56dde58a056aca44424bee889cada520ba15。
- 原本一覧はfinal-evidence.json。親と独立reviewerが12変更ファイル、全507入力、compiler実体を照合した。

| 検証 | 結果 | ログ名 |
|---|---|---|
| cargo test --all-targets | exit0、1,434 passed、failed/ignored/filtered各0 | rust-final.* |
| cargo clippy --all-targets -- -D warnings | exit0 | clippy-verified.* |
| cargo fmt --all -- --check | exit0 | fmt-verified.* |
| 候補compiler build | exit0 | build-final.* |
| 非enum byte/exit比較 | exit0、40観測一致 | compatibility-final.* |
| cccc src + tests/tagged_unions_contract.rs | exit0、41files・2,607functions・parse errors0 | cccc-after-final.*、cccc-comparison.json |

cccc同一設定・versionの対象41files（parse errors0）は2,589→2,607functions、認知的複雑度合計3,410→3,476（最大71不変、p90=3、p95=6）、循環的複雑度合計5,578→5,656（最大53不変、p90=4、p95=7）。変更12filesの前後比はsrc/ast.rs（cog 14→14 / cyc 24→25）、src/cnames.rs（cog 291→299 / cyc 548→554）、src/codegen.rs（cog 158→159 / cyc 286→291）、src/parser.rs（cog 225→227 / cyc 384→387）、src/parser/tagged_unions.rs（cog 70→98 / cyc 45→83）、src/semantic.rs（cog 384→384 / cyc 751→752）、src/semantic/evaluation.rs（cog 238→250 / cyc 402→410）、src/semantic/moves/flow.rs（cog 233→239 / cyc 272→277）、src/semantic/references.rs（cog 64→71 / cyc 78→82）、src/semantic/returns.rs（cog 2→2 / cyc 14→14）、src/semantic/typing.rs（cog 429→429 / cyc 865→866）、tests/tagged_unions_contract.rs（cog 24→26 / cyc 54→60）。

## REDと独立レビュー

文脈キーワードmatch互換・式/文/条件/defer match AST・空match/混在/カンマ欠落/回復・暫定コンパイルガードを検証する契約テストのRED（red.*、exit101）を保存し、実装後に全1,434テスト（`tests/tagged_unions_contract.rs` 28/28含む）が成功した。

fresh read-only subagent（048d6113-40c6-4227-9abf-cb3b7ac6c8f8）が独立レビューを実施し、最終判定APPROVED（Blocking: 0, Important: 0, Minor: 1）。審査原文はreview-verdict.md。Minor指摘（`parsed_match_stops_at_task_4_1_compilation_guard`における`defer match`経由`compile(...)`の直接ケース追加余地）は非ブロッキングであり、Task 4.2〜6.2の型・所有・実行統合テストで網羅する。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: tagged-unions Task 4.1の文脈キーワードmatch構文解析・既存識別子互換・エラー回復・未検証match暫定ガード。
- EVIDENCE: 同一507入力hashの1,434 tests、静的検査、40観測比較、RED/GREEN、fresh独立APPROVED。
- GAPS: Task 4.1の必須証拠に不足なし。match型検査・網羅性・scope・所有・C99描画はTask 4.2〜6.2、有効matchの公開compile受理はTask 6.2。
- NOTES: 次はTask 4.2。正式承認・FEATURE_GO・push・merge・releaseは未実施。
