# Task 6.1: C名と保持する具体型

## Scopeと原本

- 開始HEAD: `058c02b15cb6c1f4ab9aecdcb12761667f7c111e`、branch `feat/generic-named-types`、事前clean。
- `target/generic-named-types/task-6.1/start/`にtracked.zip、Git原ログ、77 Rust/Cargo入力のraw hashを保存。開始入力はTask 5.2の最終archiveと一致した。
- 変更は`src/semantic.rs`、`src/semantic/generic_types.rs`、`src/validated.rs`、`src/cnames.rs`、`src/reachability.rs`。要件・設計・tasks条項、Cargo、既存fixture/期待Cは不変。

## 接続した境界

SemanticModelへ具体型のoriginを渡し、元の宣言添字と非generic singletonを照合する。CNamesのstruct名、module内の通常名、repr(C)固定名、enumの元宣言参照をこの対応へ移した。非genericの割当て順を維持し、generic struct/enumは具体IDを含むbaseを既存NameRegistryへ渡す。型引数の表示名をC識別子へ展開しない。

KeepSetはgeneric宣言がある場合も保持集合を計算し、rootの非generic singleton、保持する関数とexportから必要な型を起点にする。閉包は具体field/payloadと配列storageだけを追う。未使用templateを定義にせず、phantom引数のorigin上の依存をstorageへ加えない。

legacyとgenericのモデル組立て・完成評価計画をfinish_modelへ集約した。generic経路は全診断が0件のときだけ実モデルを返す。Task 6.1の検査はvalidated.rs内のtestから同じ実解析を呼ぶ。公開constructorは追加せず、公開compileの暫定拒否はTask 6.2まで維持する。

## REDと最終実行証拠

以下は`target/generic-named-types/task-6.1/`配下。command.jsonはargv/cwd/時刻/timeout/exit/stream hashを保持し、stdout/stderrに完全raw logを保存した。

| label | 結果 |
|---|---|
| red-corrected-fixtures | exit 101。Plainの具体IDにBoxのC名が付く実失敗とphantom引数型の誤保持 |
| green-concrete-names | exit 0、追加3テスト成功 |
| green-output-corrected | exit 0、C名衝突・実生成Cの定義順/除外を加えた同じ3テスト成功 |
| clippy-final | warnings-denied、exit 0 |
| rust-all-final | locked/offline/all-targets、exit 0、30群1,531成功/1 ignored |
| build-final / fmt-check-final | 各exit 0 |
| cccc-json-final / cccc-table-final | 各exit 0、5ファイル/959関数/parse error 0 |
| compatibility-final | exit 0、既存636観測の生成C・診断・実行exit/出力が開始版と一致 |

追加テストはgeneric宣言より後の非generic struct/enum、同一関数での複数具体化、別moduleの同名template、空struct、未使用template/関数の具体化、phantom、repr(C)名、ユーザー関数との生成名衝突、入れ子型の定義順を確認する。公開compileと同じKeepSetを生成器へ渡し、必要/不要な各struct定義の有無を直接照合した。real解析はfield型不一致とmove後の再使用を拒否し、部分モデルを生成側へ渡さない。Cのbuild/実行と公開成功はTask 6.2の範囲。

初回REDのmodule関数呼出しとmove属性のfixture誤りは修正し、誤りを含むred-concrete-namesのログも保持した。実生成Cの追加assertも初回green-outputでは失敗した。生成器の既定KeepSet::Allとenumの匿名struct形式を誤認したため、公開経路と同じwith_keep_setを明示し、定義の閉じ名で順序を検査した。製品処理を変更してテストへ合わせてはいない。

ccccは同じ1.8.0・設定・`--no-cache`。開始版5ファイルを前Taskのraw archiveから取り出し、77入力のhashと照合した。同じcwd/configで開始版5ファイル/939関数/parse error 0、最終5ファイル/959関数/parse error 0。CNames::buildは認知35/循環21から40/24、KeepSet::computeは26/15から27/17。analyze_semanticsは12/10から6/7へ分かれ、analyze_generic_semanticsは6/5、finish_modelは0/1。他の既存割当てhelperの値は不変。前後集約はcccc-comparison.json。

最終527入力のraw archive SHA-256は`37297587893133533aeea56c383419f0eb377174b4a1fd92e60ec93466ef49ad`。全entryと現bytesを照合した。最終互換原ログは`target/generic-named-types/task-1/compare-20261116T203155957689Z/`、comparison.json SHA-256は`71329974c2b7d83dfc59afc76422405c5573734d2128c9cd58bfa56a140f5196`。636全record、初回比較も含めた合計2,304 command（task内28件）の全stream、固定入力/原本・42開始source・tool・最終比較compilerのhashに不一致なし。verify-evidence.pyのexit 0とevidence-check.jsonを保存した。

graphの初回generationは`2026-11-16T20:15:37Z`、最終coverageは`2026-11-16T20:25:35Z`。関連8pathはno_recorded_issueでもmetadata_changedのため実sourceを確認した。CNames検索は25+2件、reachability検索は22件でページ終端を確認した。索引だけによる網羅性の主張はしない。

レビューで、移動したqueryにtype_definitionsの依存順docが誤って付いていた点を修正した。新しい仕様とコードの食い違いは他に見つかっていない。正式human承認・feature GO・公開は保留。標準14段の最終適用、公開genericの実行と32構成は後続taskで確認する。

## Review Verdict

- VERDICT: APPROVED
- TASK: generic-named-types Task 6.1
- MECHANICAL_RESULTS:
  - Tests: PASS。全Rust30群1,531成功/1 ignored、追加3テスト、636全record一致。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。clippy/build/fmt/cccc各exit 0、5ファイル/959関数/parse error 0。
  - Boundary: WITHIN
  - Boundary audit: CLEAN。公開constructor追加なし、公開generic guard維持。
  - RED phase: VERIFIED
- FINDINGS: 未解決の必須指摘なし。doc誤付着の修復、実生成Cの定義順・不要型除外・名前衝突のassertも確認。
- REMEDIATION: なし。
- SUMMARY: Task 6.1の実装・最終証拠・検証文書は整合している。別担当も527入力、2,304 commandの全stream、archive/比較SHA、636全recordを直接確認した。
- NOTES: `/root/generic_design_integration`による保持contextのread-only review。freshではなく、編集・重い検証・MCP照会を再実行していない。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 6.1のC名と保持する具体型の限定完了。
- EVIDENCE: 実RED、実解析からのCNames/KeepSet/生成器、全Rust/静的確認/636比較、527入力と完全ログ、別担当APPROVEDを直接確認した。
- GAPS: Task 6.1の範囲ではなし。C実行・公開generic受理はTask 6.2。
- NOTES: 正式human承認・feature GO・公開は含まない。次はTask 6.2。
