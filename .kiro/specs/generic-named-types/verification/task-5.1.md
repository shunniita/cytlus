# Task 5.1: 構築・match・型表示を具体schemaへ接続

## Scopeと原本

- 開始HEAD: `eea235bdede3de077a45a84f0cfe551cafbd1087`、branch `feat/generic-named-types`、事前clean。
- `target/generic-named-types/task-5.1/start/`へtracked.zip、Git原ログ、77 Rust/Cargo入力のraw hashを保存した。開始入力はTask 4.3の最終archiveと一致した。
- 対象は`src/semantic.rs`、`src/semantic/generic_types.rs`、`generic_types/globals.rs`、`src/semantic/tagged_unions.rs`、`src/semantic/typing.rs`、`tests/generic_types_contract.rs`の6 Rustファイル。要件・設計・tasks条項、Cargo、既存fixture/期待Cは不変。

## 接続した処理

凍結したGlobalInputsを既存analyze_bodiesへ渡し、通常関数ごとに同じASTを一度だけ解析する。instanceごとの関数やASTの複製は作らない。struct構築は式全体のsource使用に記録された具体StructIdを使い、enum構築も既存resolve_typeからsource使用の具体EnumIdを取得する。field/payloadとliteralの期待型、projection、local注釈、関数の引数/戻り値は具体schemaで比較する。

未具体化templateのpatternやlocal名も解決するため、受理された全宣言のID・module・name・publicだけをowned metadataへ残す。patternはこの宣言IDをsubjectのoriginと照合し、同じ宣言ならsubjectの具体EnumIdを既存variant/payload/重複/網羅性処理へ渡す。別宣言ならpatternを診断し、payload不明の束縛として独立したarm内の検査を続ける。他templateの具体payloadを借りたり、patternからinstanceを作ったりしない。未使用struct templateの名前も従来のlocal禁止名集合へ含め、enum名の禁止へは広げない。

旧non-generic経路の宣言metadataは空のまま保ち、従来のpattern診断・派生診断を維持する。generic経路には必ず宣言がある。型表示の呼出しはGlobalsを受け取る一つの入口へ移行し、originの順序付き引数を再帰的に表示する。genericとその引数はrootからのimport pathで修飾する。pathは訪問済みmoduleを再追加しない幅優先走査で決める。従来のnon-generic表示とC名は変えない。

所有flow・参照の全式検査・deferはTask 5.2、C生成と公開成功はTask 6。本体の型検査を通った場合もpending guardで止め、公開成功期待のignored testを維持する。型収集を通らない旧経路の明示struct型引数のguardもTask 6.2まで残す。

## REDと修復

- `red-body-errors`はexit 101。具体fieldのi32/bool不一致がpending guardだけになる実失敗。
- `red-pattern-subject`はexit 101。先に登録したMaybe<i32>のpayloadをMaybe<bool>のpatternへ使い、同名同士の誤mismatchと誤った網羅性診断が出る実失敗。
- 別担当がcached source型のkind検査欠落を発見した。`E::<i32>{}`がEnum型を取得しても無診断でPoisonedとなっていた。実CLIと`red-enum-as-struct`のexit 101を保存し、Unknown以外の非Structに専用理由を出すよう修復した。field値の独立エラーは引き続き検査する。
- 初期のTypeSyntax String/Identifierの取り違えによるcompile失敗を修正した。内部テストの注釈なしmatch armの`0`は従来どおりi32なので、i8を意図したfixtureを`0i8`へ訂正した。言語の推論規則は広げていない。これらの失敗ログも保持する。

## 最終実行証拠

以下のlabelは`target/generic-named-types/task-5.1/`配下。command.jsonにargv/cwd/時刻/timeout/exit/stream hash、stdout/stderrに完全raw logを保存した。初版の結果は履歴とし、修復後の最終527入力に対応する以下の結果を用いる。

| label | 結果 |
|---|---|
| green-enum-as-struct | exit 0、kind拒否と独立エラーの回帰テスト成功 |
| clippy-final | warnings-denied、exit 0 |
| rust-all-final | locked/offline/all-targets、exit 0、30群1,525成功/1 ignored |
| build-final / fmt-check-final | 各exit 0 |
| cccc-final-json / cccc-final-table | 各exit 0、6ファイル/1,064関数/parse error 0 |
| compatibility-final | exit 0、既存636観測の生成C・診断・実行exit/出力が開始版と一致 |

公開契約は28成功/1 ignored。具体field/payload・literal範囲・異なる型引数/phantom/引数順の値受渡し、式/文match、入れ子、未具体化の別template、module/public/kind、未知variant・binding数・重複・wildcard後・網羅性、未使用struct名を検査する。globals内部10成功のうち新規2件は、field/payload/localの具体型とi8 literalの記録、関数数と本体出力、異なるconstructor ID、moduleを含む入れ子型表示を確認する。

ccccは同じ1.8.0・設定・`--no-cache`。開始版6ファイルをTask 4.3のraw archiveから取り出して77入力のhashと照合し、同じcwd/configで計測した。開始版6ファイル/1,049関数/parse error 0、最終6ファイル/1,064関数/parse error 0。cccc-comparison.jsonの認知/循環は、type_struct_literal 23/16→32/19、analyze_bodies 12/10→15/12、check_variant_pattern 10/9を維持。追加resolve_pattern_enum 8/8、display_type_in 11/15、display_module_path 13/6。型解決の責務と既存エラーの検査順を保ち、数値だけのために分割していない。

最終527入力のraw archive SHA-256は`6fd0b30fe3120f52d4cf919e515774dd117fddb71e83bdd6df44b96bdd7dc546`。archiveの全entryと現bytesを照合した。互換原ログは`target/generic-named-types/task-1/compare-20261116T195441878423Z/`、comparison.json SHA-256は`cf2fd123fe47a9e724480d05691d2693bb2d094d04e9d9ea8c86b2e26d2a617a`。636全record、合計1,193 command（task内55件）の全stream、固定入力/原本・cccc・比較compilerのhashに不一致なし。evidence-check.jsonに保存した。

最終binaryのCLI 9対照は各10秒以内にexit 1・空Cとなり、指定理由と診断数を確認した。field型、型引数の同一性、異なるsubject instance、未具体化の別template、literal範囲、入れ子の値、module間pattern、構築kindと独立エラーを含む。型検査の通るsubject/入れ子の値はpending guardで止まるため、公開受理の成功へ数えない。

graphはroot一致ready、最終coverage generation `2026-11-16T19:47:17Z`。関連7pathはno_recorded_issueでもmetadata_changedのため実sourceを確認した。display_typeのinbound 8結果はtruncatedなしだがfile集約を含み、全実呼出しの移行はrgと実sourceで補った。uses.rsも実読し、構築式・全本体のsource使用との接続を確認した。

新しい仕様とコードの食い違いは見つかっていない。正式human承認・feature GO・公開は保留。標準14段の最終適用と32構成は後続taskで確認する。

## Review Verdict

- VERDICT: APPROVED
- TASK: generic-named-types Task 5.1
- MECHANICAL_RESULTS:
  - Tests: PASS。全Rust30群1,525成功/1 ignored、公開契約28成功、globals内部10成功、CLI 9対照、636全record一致。
  - TBD/TODO grep: CLEAN。残存guardは後続Task用として範囲内。
  - Secrets grep: CLEAN
  - Static checks: PASS。clippy/build/fmt/ccccは各exit 0、6ファイル/1,064関数/parse error 0。
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED
- FINDINGS: 構築kindの診断欠落は修復済み。未解決の必須指摘なし。
- REMEDIATION: なし。
- SUMMARY: Task 5.1の範囲を満たす。別担当も最終527入力、1,193 commandの全stream、archive/比較SHA、CLI 9対照、636全recordを直接確認した。
- NOTES: `/root/generic_design_integration`による保持contextのread-only review。freshではなく、編集・重い検証・MCP照会を再実行していない。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 5.1の構築・match・型表示の具体schemaへの接続。
- EVIDENCE: 実RED、内部/公開契約とCLI、全Rust/静的確認/636比較、527入力と完全ログ、別担当APPROVEDを直接確認した。
- GAPS: Task 5.1の範囲ではなし。所有flow・参照/deferは5.2、C生成・公開成功はTask 6。
- NOTES: 技術的なtask完了であり、正式human承認・feature GO・公開は含まない。次はTask 5.2。
