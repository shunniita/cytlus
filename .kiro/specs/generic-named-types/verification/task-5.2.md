# Task 5.2: 具体型の消費・参照・deferの統合

## Scopeと原本

- 開始HEAD: `b89ccac545a6fda289aec7cdf0a60f951a9a3a0f`、branch `feat/generic-named-types`、事前clean。
- `target/generic-named-types/task-5.2/start/`へtracked.zip、Git原ログ、77 Rust/Cargo入力のraw hashを保存した。開始入力はTask 5.1の最終archiveと一致した。
- 変更は`src/semantic.rs`と`tests/generic_types_contract.rs`の2 Rustファイル。要件・設計・tasks条項、Cargo、既存fixture/期待C、MoveKinds・所有flow・参照/defer規則の実装は不変。

## 接続した境界

generic経路のanalyze_bodiesの結果を受け取り、既存と同じ順でReferenceTable::check_full_expressionsとmoves::checkを呼ぶ。凍結済みのMoveKinds、具体globals、DeclarationTypes、ReferenceTable、本体のcall/struct literal/constructor/match/arithmetic/used_typesの計10表を渡す。分類の再計算や新しいinstance生成は行わない。

全体の消費、分岐後の再使用、参照の場所・権限・競合、観察match、deferの登録時保護と逆順消費は既存処理が検査する。field/payloadだけのmoveは追加しない。型検査に失敗した関数への派生抑止と、独立した関数を検査する既存flowの事前条件を保つ。C出力と公開成功はTask 6で接続するため、成功期待のignored testとpending guardを維持する。

## REDと最終実行証拠

以下のlabelは`target/generic-named-types/task-5.2/`配下。command.jsonにargv/cwd/時刻/timeout/exit/stream hash、stdout/stderrに完全raw logを保存した。

| label | 結果 |
|---|---|
| red-ownership | exit 101。Box<Owned>の再使用がpending guardだけになる実失敗 |
| red-references | exit 101。可変参照後の同じ式内の読み取りがpending guardだけになる実失敗 |
| green-contracts | exit 0、公開契約31成功/1 ignored |
| clippy | warnings-denied、exit 0 |
| rust-all | locked/offline/all-targets、exit 0、30群1,528成功/1 ignored |
| build / fmt-check | 各exit 0 |
| cccc-json / cccc-table | 各exit 0、2ファイル/496関数/parse error 0 |
| compatibility | exit 0、既存636観測の生成C・診断・実行exit/出力が開始版と一致 |

追加3テストは所有11入力、参照5入力、合法8入力を検査する。値渡し・構築・代入・return・分岐・所有matchの消費、同じ関数でのcopy/move併用、phantom move引数のcopy、全体再初期化、観察payloadの束縛/ignore、参照経由の全体消費と部分moveの拒否、重複/同じfull expressionの競合、defer登録保護と逆順の可否を区別する。合法8入力は型/所有の検査を通ってpending guardへ達することを確認し、公開受理や実行成功には数えない。

最終binaryのCLI 8対照は各10秒以内にexit 1・空Cで、理由と診断数を確認した。再使用、copy/move同居、phantom、観察ignore/束縛、同じ式内の競合、deferの逆順/保護を含む。原本と結果はrequest-probes/results.jsonに保存した。

ccccは同じ1.8.0・設定・`--no-cache`。開始版2ファイルを前Taskのraw archiveから取り出し、77入力のhashと照合した。同じcwd/configで開始版2ファイル/493関数/parse error 0、最終2ファイル/496関数/parse error 0。analyze_semanticsは認知12/循環10を維持した。前後集約はcccc-comparison.json。

最終527入力のraw archive SHA-256は`ec8138b83d375e266faff7e2e57987431a2b6c0c5173bafdcc7894148a7bf056`。全entryと現bytesを照合した。互換原ログは`target/generic-named-types/task-1/compare-20261116T200734878031Z/`、comparison.json SHA-256は`4f383248ba099213187e16bbe6181d7ef63cb6e757664fefc443b59f7557b40b`。636全record、合計1,163 command（task内25件）の全stream、固定入力/原本・cccc・比較compilerのhashに不一致なし。evidence-check.jsonに保存した。

graphはroot一致ready、coverage generation `2026-11-16T20:01:26Z`。関連8pathはno_recorded_issueでもmetadata_changedのため実sourceを確認した。flow::checkと参照の入口をsnippetで読み、inbound 19結果はtruncatedなし。ただし同名解決の偽辺を含むため、callerの網羅性や正確性をそのまま主張せず、実再exportと呼出しを確認した。

新しい仕様とコードの食い違いは見つかっていない。正式human承認・feature GO・公開は保留。標準14段の最終適用、生成Cのgeneric実行と32構成は後続taskで確認する。

## Review Verdict

- VERDICT: APPROVED
- TASK: generic-named-types Task 5.2
- MECHANICAL_RESULTS:
  - Tests: PASS。全Rust30群1,528成功/1 ignored、公開契約31成功、CLI 8対照、636全record一致。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。clippy/build/fmt/ccccは各exit 0、2ファイル/496関数/parse error 0。
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED
- FINDINGS: 未解決の必須指摘なし。既存の順序と全10表の対応を確認した。
- REMEDIATION: なし。
- SUMMARY: Task 5.2の範囲を満たす。別担当も527入力、1,163 commandの全stream、archive/比較SHA、CLI 8対照、636全recordを直接確認した。
- NOTES: `/root/generic_design_integration`による保持contextのread-only review。freshではなく、編集・重い検証・MCP照会を再実行していない。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 5.2の具体型の消費・参照・deferの統合。
- EVIDENCE: 実RED、公開契約とCLI、全Rust/静的確認/636比較、527入力と完全ログ、別担当APPROVEDを直接確認した。
- GAPS: Task 5.2の範囲ではなし。C名/保持・C生成・公開成功はTask 6。
- NOTES: 技術的なtask完了であり、正式human承認・feature GO・公開は含まない。次はTask 6.1。
