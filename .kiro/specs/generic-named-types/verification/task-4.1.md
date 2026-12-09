# Task 4.1: 全静的使用からの具体schema構築

## Scopeと原本

- 開始HEADは`f7d8e819c67e915e5df58b3d352a6315180fde25`、branchは`feat/generic-named-types`、事前clean。
- `target/generic-named-types/task-4.1/start/`にtracked.zip、HEAD/status/staged/unstagedの完全ログと73 Rust/Cargo入力のraw hashを保存した。73入力はTask 3.2のtested-inputs.zipとも一致した。
- 対象は`src/ast.rs`、`src/types.rs`、`src/semantic.rs`、`src/semantic/evaluation.rs`、`src/semantic/generic_types.rs`、追加の`generic_types/instances.rs`と`uses.rs`、`tests/generic_types_contract.rs`の8 Rustファイル。Cargo、既存fixture/期待C、要件・設計・tasks条項は不変。正式human承認は保留。

## 実装と次工程への境界

非generic singletonを先に従来順で予約し、宣言IDと順序付き具体型引数列をkeyに具体schemaを作る。phantom引数と配列長も同一性へ含める。HashMapは検索だけに使い、IDと状態の走査は挿入順のVecを使う。Expandingへの同key再訪は予約済みIDを返し、Failedを再展開しない。内側の型引数を解決してから外側を展開し、独立seedは続ける。

signature、非generic field/payload、閉じたtemplate型式、local注釈、struct/enum構築、cast先を収集する。既存のbody_expressionsの走査をwalk_bodyへ移し、文の通知を追加した。Forのinitializer→condition→update→bodyという従来順を保つ。未使用関数・短絡・return後・defer・if/while/for・式/文matchも走査し、pattern名は具体化seedにしない。Unit戻り値と参照parameterのreferent位置も扱う。

field/payloadを具体schemaへ置換し、元templateのSpanをsource使用表へ登録しない。同じfield Spanを持つi32/bool具体化を別schemaとして検査した。閉じた型式はresolved型・配列全体のSpan・TypePositionを別Vecへ保持し、Task 4.2が具体化を増やさず検査できるようにした。

再帰の途中でAが失敗した後、先に完成したBやphantom Ph<A>がReadyに残る例をREDで再現した。origin引数と実storageの依存へ失敗を固定点伝播し、該当source使用と閉じた型式をUnknownへ補正する。診断を重ねず、独立したHの具体schemaを維持する。

move分類・配列の所有制約・値包含循環・凍結はTask 4.2、global/公開型/ABIは4.3。本体型検査と生成Cへの統合は後続taskであり、公開genericのpending guardと成功期待のignored testを維持する。有限の同key値再帰がここでReadyになることは、値包含循環の受理を意味しない。

## 実行証拠

各labelは`target/generic-named-types/task-4.1/`配下。command.jsonにargv/cwd/時刻/timeout/exit/stream hash、stdout/stderrに完全raw logを保存した。最終入力は`tested-inputs-final.json`の525件。

| label | 結果 |
|---|---|
| red-static-uses | exit 101。未使用関数signatureのarity誤りがpending guardだけになる未実装を確認 |
| green-static-initial / green-static-fixed | 各exit 101。接続時のprivate可視性と戻り値位置のassertを修正。原ログ保持 |
| green-static-return-fixed | exit 0、公開契約18成功/1 ignored |
| red-late-failure / green-late-failure | exit 101でBが既知型に残る失敗を再現し、修正後exit 0 |
| unit-instances-initial | fixtureのmatch構文誤りでexit 101。括弧・空variant pattern・return値を既存文法へ直し、期待を維持 |
| unit-instances / unit-instances-closed | exit 0、初回7成功、closed-use修復後8成功 |
| clippy | exit 101。冗長field名・不要な再帰引数・unwrapを指摘。抑制せず修正 |
| clippy-reviewed | warnings-denied、exit 0 |
| rust-all-reviewed | `cargo test --locked --offline --all-targets`、exit 0、30群1,498成功/1 ignored |
| build-reviewed / fmt-check-reviewed | 各exit 0 |
| cccc-reviewed-json / cccc-reviewed-table | 各exit 0、8ファイル/809関数/parse error 0 |
| compatibility-reviewed | exit 0、既存636観測の生成C・診断・実行exit/出力が開始版と一致 |

内部8テストはsingleton prefix、同一/異種instance、phantom、引数順、配列長、具体field/payload、宣言/使用module別名解決、有限7例、失敗cacheと独立seed、遅い失敗の伝播、全本体context、閉じた配列の保持を検査する。公開契約の追加1件は7使用位置でarityを確認する。

新CLIのrequest-probes 5入力も各10秒以内にexit 1・空Cとなった。未使用signature、同一/異種失敗key、遅い失敗、短絡内構築はgrowth診断1/2/1/1。未使用growthと有限phantom入替えはgrowth診断0で、現段階のpending guardだけで拒否した。最終binaryで`*-reviewed`を再実行した。

レビューではclosed-useのresolved結果を捨てていた点を修正した。配列全体・Span・TypePositionの保持と失敗補正を追加し、fieldの非登録assertも元field_type.spanを照会する形へ直した。修正前の全Rust/636比較も保存し、修正後の最終525入力で上記検証を取り直した。

ccccは同じ1.8.0・設定・`--no-cache`。前後表はcccc-comparison.json。collectは認知35→34/循環18→17、bindは37/21から共通のbind 7/6とbind_named 25/19へ移った。struct literalの借用viewからも同じbinderを使い、ASTの複製を避けるための分離である。新requestは11/7、settle_failuresは21/13。analyze_semanticsは8/8を維持した。

最終525入力のraw archive SHA-256は`a3e66bd2451c7e544bd848a46d283acaf9d8ae462fe8702cc17cf822a937543e`。全entryと作業ツリーを再照合した。最終互換ログは`target/generic-named-types/task-1/compare-20261116T183621678844Z/`、comparison.json SHA-256は`70aed3ab44cb2d9aafbd7183f6eae0d705e3b328e1d9e7edc7df80503e9dc3e0`。636全record、合計1,185 commandの全stream、固定入力/原本、cccc本体、比較compilerのhashを照合し不一致なし。evidence-check.jsonに記録した。Task 2.1の標準14段は当該版の証拠として保持し、最終feature標準suite/32構成へ流用しない。

graphはroot一致ready、最終coverage generation `2026-11-16T18:35:14Z`。関連pathはno_recorded_issueでもmetadata_changedなので実sourceを根拠とした。前回のwalker調査とそのcaller確認も再利用し、索引の完全性を主張しない。

既存コメントとコードの食い違いは2か所を整理した。ast.rsのcastは型注釈と同じ文法ではなく、Task 2.1で固定した旧cast文法を使う。struct literalのSpanは空構築の名前や最終fieldで終わらず、閉じbraceまで含む。誤ったコメントだけを削除し、実装の意味は変えていない。

## Review Verdict

- VERDICT: APPROVED
- TASK: generic-named-types Task 4.1
- MECHANICAL_RESULTS:
  - Tests: PASS。最終全Rust30群1,498成功/1 ignored、内部8成功、CLI 5対照、636観測の全record一致。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。最終clippy/build/fmt/ccccは各exit 0、8ファイル/809関数/parse error 0。
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED
- FINDINGS: closed-use引継ぎ不足は修正・再検証済み。未解決の必須指摘なし。
- REMEDIATION: なし。
- SUMMARY: Task 4.1の範囲を満たす。別担当も525入力、task内42 commandの全stream、比較SHAと636全recordを直接確認した。
- NOTES: `/root/generic_design_integration`による保持contextのread-only review。freshではなく、編集・重い検証・MCP照会を再実行していない。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 4.1の具体schema構築、全静的使用収集、失敗管理と後段への引継ぎ。
- EVIDENCE: 承認範囲に対応する実RED、内部8テスト、公開契約、CLI、最終全Rust/静的確認/636比較、525入力と完全ログ、別担当APPROVEDを直接確認した。
- GAPS: Task 4.1の範囲ではなし。4.2以降の制約・凍結・global/本体統合・公開成功は未達。
- NOTES: 技術的なtask完了であり、正式human承認・feature GO・公開は含まない。次はTask 4.2。
