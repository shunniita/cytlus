# Task 3.1: 宣言と型仮引数の束縛

## Scopeと原本

- 開始HEAD: `1ae5012c53198b1da22a3667840eb39234c58174`、branch `feat/generic-named-types`、事前clean。
- 固有原本: `target/generic-named-types/task-3.1/start/`のtracked.zip、HEAD/status/staged/unstaged原ログ、71 Rust/Cargo入力hash。開始版のraw byteはTask 2.2のtested-inputs.zipにも保存済み。
- Rust変更は`src/semantic.rs`、`src/semantic/tagged_unions.rs`、追加`src/semantic/generic_types.rs`、`tests/generic_types_contract.rs`の4ファイル。Cargo、既存fixtureと期待Cは不変。
- [段階の限定明確化](declaration-check-staging.md)だけtasksを変更し、別担当GO後に仮の進行許可を更新した。正規化tasks SHA-256は`3d3e182c1b01a5518c102110b1ed148f7e880fcdbfb9c7eef6d6d49a6b305103`。要件・設計は不変。正式human承認は保留。

## 実装と検査境界

元struct/enumの添字を持つNamedTypeDeclIdを用意し、具体StructId/EnumIdと分離した。templateに架空の具体IDを配らない。宣言順のVecと名前lookupを使い、mapの反復順で番号や診断を決めない。bodyの各型式はParameter/Primitive/Apply/Arrayへ束縛し、不正宣言は解決済みbodyを持たない。

無修飾の型仮引数は同moduleの型名より優先し、自己template名との衝突と重複・禁止名は拒否する。既存の名前検査を共有し、type parameterの検査位置を型名と同じFileScopeへ接続した。固定名は宣言module、使用側の型引数名は渡された使用moduleで解決する。fieldとvariantの名前規則は既存helperを共有する。

未使用templateでも名前・arity・固定型の可視性・重複・配列長・Unit/ref・generic repr(C)を検査する。公開検査は型引数も再帰的に調べ、型仮引数leafをprivate型と誤認せず、既存のroot免除を保つ。拒否済み名前への未定義型cascadeを抑え、重複fieldの型式を含む独立したエラーは検査する。返す診断はsource順へ安定整列する。

閉じた型式はArray全体とsource Span・TypePositionを保持する。未使用templateの固定move配列や、依存Apply内の閉じた配列型引数もTask 4.1/4.2へ渡せる。具体schemaを必要とするmove/配列の最終検査、全静的使用のseed収集、signature/本体への統合は後続taskであり、この完了に含めない。

generic宣言を含む場合だけ新しい宣言環境を検査し、現在は公開compileの未接続guardで止める。通常関数本体を二重解析せず、AST/Spanの書換えやtemplate複製もしていない。非generic経路の意味解析と具体schemaは既存の入口を使う。最終公開成功テストは成功期待を変えずTask 6.2までignored。

## 実行証拠

以下のlabelは`target/generic-named-types/task-3.1/`配下。各command.jsonにargv/cwd/時刻/timeout/exit/stream hash、対応stdout/stderrに完全なraw logを保存した。Windows/toolchainと固定互換corpusはTask 1と同じ。

| label | 結果 |
|---|---|
| red-declarations | exit 101。重複仮引数Tに旧pending guardしか出ない実際の未実装を確認 |
| green-declarations-initial | exit 0、14成功/1 ignored。宣言拒否17入力を含む |
| green-contracts | exit 0、16成功/1 ignored。独立エラー/公開型検査を追加した段階 |
| green-binding-unit | exit 0、内部3成功。shadow、module別固定名/使用名、閉じたArray全体と位置を直接照合 |
| clippy | exit 101。テストの`&format!`に不要なborrowが1件あり、借用だけを除いた。元ログを保持 |
| clippy-fixed | `cargo clippy --locked --offline --all-targets -- -D warnings`、exit 0 |
| rust-all | `cargo test --locked --offline --all-targets`、exit 0、30群1,485成功/1 ignored。修正後のprivate template外部使用も含む |
| build / fmt-check | cargo buildとcargo fmt --check、各exit 0 |
| cccc-json / cccc-table | 変更4ファイル、573関数、parse error 0、各exit 0 |
| compatibility | exit 0、開始版との既存636観測がraw byte/exit一致 |

ccccは同じ1.8.0の実体と設定探索、`--no-cache`で測定した。前後表はcccc-comparison.json。analyze_semanticsは認知6→8/循環7→8、declaration_positionは1/4を維持。追加collectは34/17、bindは37/21、check_parametersは5/4、collect_closed_usesは6/5。名称や数字のための機械的な関数分割は行っていない。

最終source/tests/Cargoは522入力をtested-inputs.jsonで固定した。Task 2.1の標準14段は当該版の証拠として保持し、本taskでは変更境界の全Rust・静的確認と旧版比較を実行する。feature全体の最終標準suiteと32構成はTask 9まで未達。

同じ522入力のraw byteをtested-inputs.zipへ保存し全entryを再照合した。zip SHA-256は`1887c1e3ab26dd4ce908c61af52870760fbed5b81a5155c245e52656e6f26204`。開始71入力もTask 2.2のraw archiveと一致した。互換原ログは`target/generic-named-types/task-1/compare-20261116T174648023301Z/`、comparison.json SHA-256は`020d674448a0f8fc06ec72511b14ee41bdc0f2085ff22e17c436bee7f3a2d8cc`。636観測の全列、互換と本taskの合計1,153 commandの全stream hash、固定入力と原本・cccc本体を再照合して不一致なし。evidence-check.jsonに記録した。

構造調査は登録CLIでroot一致readyを確認し、generation `2026-11-16T17:20:52Z`の関連6pathをcoverage照合した。no_recorded_issueでもmetadata_changedなので実ソースを根拠とした。collect_globalsの双方depth 1はcaller 33/callee 17、get_code_snippetでStructSchemaも確認した。未修飾methodに由来する誤対応は実ソースで除外した。新moduleは直接実ソースを読み、索引完全性は主張しない。

## Review Verdict

- VERDICT: APPROVED
- TASK: generic-named-types Task 3.1
- MECHANICAL_RESULTS:
  - Tests: PASS。保存済み全Rust 1,485成功/1 ignored、契約16成功、内部3成功、636観測を再利用し直接照合。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。clippy-fixed/build/fmt-check、cccc 4ファイル/573関数/parse error 0。
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED
- FINDINGS: 必須修正なし。宣言ID、仮引数scope、module束縛、公開型/root免除、拒否済み名の派生抑止、独立した型式検査は契約と整合。
- REMEDIATION: なし。
- SUMMARY: Task 3.1の範囲を満たす。対象522入力のhash不一致0、636観測の全record一致を別担当も直接確認した。
- NOTES: `/root/generic_design_integration`による保持contextのread-only review。freshではなく、編集・重い再実行・MCP再照会をしていない。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: generic-named-types Task 3.1の宣言ID・symbolic束縛・即時宣言検査と閉じた型式の保持。
- EVIDENCE: 上記の原本・実RED・契約と内部unit・全Rust・静的確認・522入力。
- GAPS: 具体化・全使用収集・公開受理・feature全体の検証は後続taskであり、本taskの完了に含めない。
- NOTES: 仕様hash/原本/522入力/完全ログと別担当APPROVEDを確認した。次はTask 3.2。正式human承認・feature GO・公開は未判定。
