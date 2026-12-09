# Task 4.3: 具体型とglobal・公開型・ABI検査の統合

## Scopeと原本

- 開始HEAD: `64c60df915e6f16e0962259a6af56fcf43f0edbe`、branch `feat/generic-named-types`、事前clean。
- `target/generic-named-types/task-4.3/start/`へtracked.zipとGit原ログ、76 Rust/Cargo入力のraw hashを保存した。開始入力はTask 4.2のtested-inputs.zipと一致した。
- 対象は`src/semantic.rs`、`src/semantic/generic_types.rs`、`generic_types/instances.rs`、`instances/validation.rs`、追加の`generic_types/globals.rs`、`src/semantic/typing.rs`、`tests/generic_types_contract.rs`の7 Rustファイル。typingの変更は既存テストfixtureのmetadata補完。要件・設計・tasks条項、Cargo、既存fixture/期待Cは不変。

## 統合した境界

関数名・仮引数名・signature・固定名の既存収集をRawFunctionsへ分け、旧経路とgeneric経路で共有した。generic経路はtemplateを仮のStructIdへ割り当てず、宣言IDと具体schema IDを保つ。FunctionId、定義関数に続くexternの順序、同じexternのcanonical IDを維持する。

全静的使用の収集で解決したsignature型をSourceTypeUsesから取得し、参照引数のaccessとDeclarationTypesへ引き渡す。field/payloadは具体schemaだけに保持し、共通template Spanの表へ登録しない。ResolvedGlobalsは具体IDごとのorigin、module/name/public、source使用の具体型を受け取る。既存resolve_typeも同じsource型を再利用できる。

公開signatureは具体originと順序付き引数を再帰的に検査し、phantom引数の非公開型も拒否する。root moduleの既存免除は保つ。C ABIでは直接のgenericに加え、配列・非generic wrapperの実storageを介した使用も拒否する。元宣言のrepr(C)属性と固定名はorigin/singletonから参照し、元宣言添字と具体IDの一致へ依存しない。

独立した型エラーがあっても公開型・ABIの検査を続けるため、global診断は収集済みInstancesを読み取り、その後freezeの成功結果だけを消費してGlobalInputsを作る。後段へbuilder/cache/追加instance生成APIを渡さない。本体の構築・matchはTask 5、C名・保持・公開成功はTask 6。pending guardと公開成功期待のignored testを維持する。

## REDとレビュー修復

- `red-public-signatures`と`red-c-boundaries`はexit 101。private/ABIの理由がなくpending guardだけになる実失敗を保存した。
- repr(C)のfield型が不正なとき、空schemaとのzipで後続fieldのC名検査も消えていた。`red-repr-name-after-type-error`で再現し、field名を先に検査、対応する具体fieldがあるときだけ型を検査する形へ修復した。Unknownによる補完はしない。
- namespaceで拒否された重複repr(C)宣言が固定名の候補へ残り、別moduleへ余分な衝突を出していた。`red-rejected-repr`で再現し、名前表と同じ宣言IDだけをrepr viewへ渡した。
- 重複fieldの2件目にもC名理由を重ねていた。実CLIは3診断、開始版の非generic対照は2診断。`red-repr-duplicate`のexit 101を保存し、借用field viewを最初の同名fieldだけにした。重複fieldの型検査は既存binderに残す。
- `_x`の診断を「改名」に期待した初期テストは、開始版compilerの実診断と不一致だった。portable spellingの既存理由へ訂正し、診断欠落を検出する期待は維持した。初期テストcompile失敗とこの期待値失敗も原ログへ残す。

## 最終実行証拠

以下のlabelは`target/generic-named-types/task-4.3/`配下。command.jsonにargv/cwd/時刻/timeout/exit/stream hash、stdout/stderrに完全raw logを保存した。修復前の`*-reviewed`は履歴とし、以下の`*-final`だけを最終結果に用いる。

| label | 結果 |
|---|---|
| unit-globals-final | exit 0、内部8成功 |
| clippy-final | warnings-denied、exit 0 |
| rust-all-final | locked/offline/all-targets、exit 0、30群1,518成功/1 ignored |
| build-final / fmt-check-final | 各exit 0 |
| cccc-final-json / cccc-final-table | 各exit 0、7ファイル/1,036関数/parse error 0 |
| compatibility-final | exit 0、既存636観測の生成C・診断・実行exit/出力が開始版と一致 |

公開契約は23成功/1 ignored。private型引数の4 module例、直接/間接のC境界7例、field型失敗時の名前検査を含む。内部8テストは具体IDと宣言添字のずれ、signature/参照表、fieldをSpan表へ登録しない境界、独立エラー、rootの免除、extern canonical、module間固定名、拒否済みreprと重複fieldを検査する。

ccccは同じ1.8.0・設定・`--no-cache`。同一関数の前後表はcccc-comparison.json。collect_globalsは認知35/循環24から14/9、抽出したcollect_functionsは22/17。repr validatorは既存19/13から共有20/13へ移り、field名6/6・field型6/8へ分かれた。新規check_globalsは27/14。数値だけを目的とする分割はしない。

最終527入力のraw archive SHA-256は`71e27b583dd90706b97799e8437ae5ca28eb65fc22466320faed9d144009b1e9`。archiveの全entryと現bytesを照合した。互換原ログは`target/generic-named-types/task-1/compare-20261116T192858013801Z/`、comparison.json SHA-256は`7f59237a68d55c37ab98aa5ab5585655ba83feb627aa2275152e9c84714f6601`。636全record、合計1,206 commandの全stream、固定入力/原本・cccc・比較compilerのhashに不一致なし。相対exe pathによる起動失敗1件も履歴に保持し、絶対pathで再実行した成功・拒否の証拠へ混ぜない。evidence-check.jsonへ記録した。

最終binaryでCLI 8対照を実行し、各10秒以内にexit 1・空C、指定の診断理由と数を確認した。直接/間接ABI、repr field、宣言添字のずれ、関数衝突と独立Missing、実importのprivate型、field型失敗時のC名、重複fieldを含む。添字のずれの合法signature例はglobal検査を通ってpending guardで止まるため、公開受理の成功には数えない。

Task 2.1の標準14段は当該版の証拠として保持し、最終feature標準suite/32構成はTask 7/9で検証する。

graphはroot一致ready、coverage generation `2026-11-16T19:19:14Z`。関連7pathはno_recorded_issueでもmetadata_changedのため実sourceを確認した。resolve_globalsのcalleeを確認し、truncatedのcallerから網羅性を主張しない。

新しい仕様とコードの食い違いは見つかっていない。正式human承認・feature GO・公開は保留。

## Review Verdict

- VERDICT: APPROVED
- TASK: generic-named-types Task 4.3
- MECHANICAL_RESULTS:
  - Tests: PASS。全Rust30群1,518成功/1 ignored、内部8成功、公開契約23成功、CLI 8対照、636全record一致。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。clippy/build/fmt/ccccは各exit 0、7ファイル/1,036関数/parse error 0。
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED
- FINDINGS: repr(C)の診断3件は修正・再検証済み。未解決の必須指摘なし。
- REMEDIATION: なし。
- SUMMARY: Task 4.3の範囲を満たす。別担当も最終527入力、task内63 commandの全stream、archive/比較SHA、CLI 8対照、636全recordを直接確認した。
- NOTES: `/root/generic_design_integration`による保持contextのread-only review。freshではなく、編集・重い検証・MCP照会を再実行していない。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 4.3の具体型とglobal・公開型・ABI検査の統合。
- EVIDENCE: 承認範囲に対応する実RED、内部8テスト、公開契約とCLI、全Rust/静的確認/636比較、527入力と完全ログ、別担当APPROVEDを直接確認した。
- GAPS: Task 4.3の範囲ではなし。本体の構築・match・所有はTask 5、C生成・公開成功はTask 6。
- NOTES: 技術的なtask完了であり、正式human承認・feature GO・公開は含まない。次はTask 5.1。
