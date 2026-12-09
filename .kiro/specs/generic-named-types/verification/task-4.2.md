# Task 4.2: 具体型の所有分類・位置制約・循環検査と凍結

## Scopeと原本

- 開始HEAD: `805d72fdae52b1cd220afd4db48d5a370d5d113c`、branch `feat/generic-named-types`、事前clean。
- `target/generic-named-types/task-4.2/start/`のtracked.zipとGit原ログ、75 Rust/Cargo入力のraw hashを保存した。75入力はTask 4.1のtested-inputs-final.zipと一致した。
- Rust対象は`src/semantic.rs`、`src/semantic/generic_types.rs`、`generic_types/instances.rs`、追加の`instances/validation.rs`、`src/semantic/moves.rs`、`tests/generic_types_contract.rs`の6ファイル。要件・設計・tasks条項、Cargo、既存fixture/期待Cは不変。

## 実装と検査の順序

既存MoveKinds::ofを再利用し、具体schemaのname_spanから元宣言の明示moveを読む。実field/payloadだけでmoveを固定点伝播するため、Ph<Owned>などのphantom引数はcopy分類を変えない。所有分類そのものは既存の処理を変更していない。

SymbolicArrayの解決結果と元の配列全体のSpanを保持する。同じSpan/同じ具体型は重ねず、同じtemplate Spanの別具体型は分ける。型引数からのArray置換、実field/payloadの配列、未使用template内の閉じた配列も検査し、入れ子の同じ禁止には最内側のArrayだけを診断する。Unit/refの直接・型引数経由の禁止は既存binderを通し、Unit戻り値だけを許す。

不正なorigin引数または実storageを持つentryだけをFailedへ変え、phantomを含む依存へ失敗を伝播する。診断Spanでtemplateの全具体化を無効にしない。既存MoveKinds::refresh_validityは従来のSpan規則でallowed maskを作る処理を保ち、葉から有効性を確定する固定点だけを共通helperへ移した。generic経路は具体entryの状態からmaskを作る。

循環の診断より先に葉からの有効性をFailedへ変換すると、自己辺が消えて循環を見逃す。そこで、builderや配列制約ですでにFailedとなったstorageだけを隔離し、StructGraph::buildで残る値包含循環を診断してから、有効性を確定する。その結果をoriginのphantom引数にも伝播し、source使用とclosed-useの失敗をUnknownへ補正する。元の展開失敗から派生する循環は重ねず、独立した循環は検査する。

検査後のInstancesを消費し、診断がない場合だけFrozenTypesを作る。Ready以外のentry、Unknownや無効なsource/closed型が残らないことを確認し、cache・予約状態・展開APIを渡さない。definition_orderへ渡すsource型は従来契約どおりSpan順に並べる。

global/公開型/ABIへの接続はTask 4.3、本体とC生成の統合は後続。公開genericのpending guardと成功期待のignored testは残す。型集合を凍結できた内部結果と、公開compileの成功を混同しない。

## 実行証拠

以下のlabelは`target/generic-named-types/task-4.2/`配下。command.jsonにargv/cwd/時刻/timeout/exit/stream hash、stdout/stderrに完全raw logを保存した。最終入力はtested-inputs.jsonの526件。

| label | 結果 |
|---|---|
| red-move-array | exit 101。置換後のmove配列がpending guardだけになる実失敗 |
| red-value-cycle | exit 101。同keyの値包含循環がpending guardだけになる実失敗 |
| green-contracts | exit 0、20成功/1 ignored。新規の配列6入力・値循環3入力を含む |
| unit-validation | exit 0、新規内部7成功 |
| clippy | warnings-denied、exit 0 |
| rust-all | `cargo test --locked --offline --all-targets`、exit 0、30群1,507成功/1 ignored |
| build / fmt-check | 各exit 0 |
| cccc-json / cccc-table | 各exit 0、6ファイル/601関数/parse error 0 |
| compatibility | exit 0、既存636観測の生成C・診断・実行exit/出力が開始版と一致 |

内部7テストは、copy/move/phantomと明示属性の同時使用、同じtemplate Spanの不正/合法具体化の分離、値循環からphantom引数への無効性伝播、展開失敗からの派生循環抑止、入れ子Arrayの最内Spanと独立した誤り、Array自己依存やphantomの失敗伝播でも診断が消えない例、有限phantomの凍結と配列定義の依存順を確認する。

CLIのrequest-probes 6入力は各10秒以内にexit 1・空Cとなった。置換後配列・入れ子配列・未使用closed配列は各1診断、cyclic-phantomは循環1診断。元growth失敗を持つA/B循環はgrowth1診断だけとなった。Ph<Owned>を要素にする配列は配列/循環診断0で、現段階のpending guardにより拒否した。この最後の例を公開受理の成功へ数えない。

ccccは同じ1.8.0・設定・`--no-cache`。前後表はcccc-comparison.json。MoveKinds::ofは認知21/循環12を維持。refresh_validityは15/11から共通helperの15/11へ移り、旧入口は0/1となった。元のmoveファイルがTask 1の測定対象とraw一致することも確認した。resolve_symbolicは7/7→10/8、追加validateは27/24、freezeは1/2。数値を下げる目的での分割はしていない。

最終526入力のraw archive SHA-256は`40265b5d29da3938ff56749de1f1b87cfc01263c9959c673b315a0cb932390ac`。

archiveの全entryと現bytesを照合した。互換原ログは`target/generic-named-types/task-1/compare-20261116T185340076198Z/`、comparison.json SHA-256は`4f822505f6c47b39e9a2fcb7ddc1b9ededf281dbab76be49e80b354492b988c0`。636全record、合計1,162 commandの全stream、固定入力/原本・cccc・比較compilerのhashに不一致なし。evidence-check.jsonへ記録した。Task 2.1の標準14段は当該版の証拠として保持し、最終feature標準suite/32構成は後続taskで検証する。

graphはroot一致ready、最終coverage generation `2026-11-16T18:51:04Z`。関連7pathはno_recorded_issueでもmetadata_changedなので実sourceを確認した。既存refresh_validityのcallerは索引9件とrgの該当呼出しを照合した。resolve_globalsの探索はcalleeを確認し、truncatedのcaller結果から網羅性を主張しない。

新しい仕様とコードの食い違いは見つかっていない。正式human承認・feature GO・公開は保留。

## Review Verdict

- VERDICT: APPROVED
- TASK: generic-named-types Task 4.2
- MECHANICAL_RESULTS:
  - Tests: PASS。全Rust30群1,507成功/1 ignored、内部7成功、公開契約20成功、CLI 6対照、636観測の全record一致。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。clippy/build/fmt/ccccは各exit 0、6ファイル/601関数/parse error 0。
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED
- FINDINGS: 未解決の必須指摘なし。
- REMEDIATION: なし。
- SUMMARY: Task 4.2の範囲を満たす。別担当も526入力、task内19 commandの全stream、636全recordとCLI 6対照を直接確認した。
- NOTES: `/root/generic_design_integration`による保持contextのread-only review。freshではなく、編集・重い検証・MCP照会を再実行していない。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 4.2の所有分類、配列制約、instance有効性、値包含循環、型集合の凍結。
- EVIDENCE: 承認範囲に対応する実RED、内部7テスト、公開契約とCLI、全Rust/静的確認/636比較、526入力と完全ログ、別担当APPROVEDを直接確認した。
- GAPS: Task 4.2の範囲ではなし。4.3のglobals/ABI接続、本体・公開generic成功は未達。
- NOTES: 技術的なtask完了であり、正式human承認・feature GO・公開は含まない。次はTask 4.3。
