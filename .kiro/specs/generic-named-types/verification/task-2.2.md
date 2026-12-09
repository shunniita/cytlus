# Task 2.2: 型引数付き構築とpatternの区別

## 対象と原本

- 開始HEAD: `bc89d67cfad594c071e9323e3ae182509fb7295b`、branch `feat/generic-named-types`、事前差分なし。
- 固有原本: `target/generic-named-types/task-2.2/start-bc89d67/`のtracked.zip、HEAD/status/staged/unstagedの完全ログ、71 Rust/Cargo入力hash。
- 最初の`start/`はhostのPython importが作った`__pycache__`を検出して中止した記録。その自己生成fileだけ削除し、bytecode生成を止めてcleanから採り直した。既存変更を除外していない。
- 境界: GenericTypeSyntax。Rustは`src/ast.rs`、`src/parser.rs`、`src/parser/tagged_unions.rs`、`src/semantic/typing.rs`、`tests/generic_types_contract.rs`の5ファイル。Cargo、lexer、旧fixtureと期待Cは不変。
- 仕様hashと委任による仮の進行許可はspec.json。要件・設計・tasksの条項は変更せず、正式human承認は保留。

## 実装と契約

`Name::<A, B>{...}`と`Name::<A, B>::Variant(...)`をmodule修飾付きも含めて読む。StructLiteralには型引数列、Constructorには既存のTypeSyntaxを使う。名前pathとstruct field本体を共用し、非generic構築のexpect順・診断・Spanを保つ。patternは型引数なしの既存入口を使う。

入れ子の閉じ、複数型引数、配列型引数、空field/空payload、field式、条件式とmatch、moduleの絶対Spanを検査した。型位置と同じ表記の構築、generic関数呼出し、明示型引数付きpatternは拒否し、壊れた構築の後の独立関数を保持する。比較・通常call・contextual matchを再解釈しない。pendingを含む先読みで字句診断を重複・欠落させない。

未接続generic struct構築はtypingで専用診断に止める。enum構築は既存の型引数解決guardで止める。最終公開受理テストは成功期待のままTask 6.2までignored。構文を読めることと具体化の完成を区別する。

## 実行証拠

以下のlabelは`target/generic-named-types/task-2.2/`配下。各`*.command.json`はargv/cwd/時刻/timeout/exit/stream hashを持ち、対応raw stdout/stderrを保持する。toolchainはTask 1と同じWindows x64、cargo/rustc 1.99.1、gcc 16.2.0、clang 23.1.3、cccc 1.8.0。

| label | 結果 |
|---|---|
| red-constructions | exit 101。最初の`Pair::<...>`でvariant名を期待する実際の未実装を検出 |
| green-constructions | 12成功/1失敗/1 ignored。未知escapeのSpanを1 byteと誤ったテストが失敗。lexer既存仕様の`\q`2 byteへ期待を修正し、元ログを保持 |
| green-contracts | exit 0、13成功/1 ignored。構築・位置・回復・pattern境界とTask 2.1の既存契約を含む |
| rust-all | `cargo test --locked --offline --all-targets`、exit 0、30群1,479成功/1 ignored |
| clippy | `cargo clippy --locked --offline --all-targets -- -D warnings`、exit 0 |
| build | `cargo build --locked --offline --bin cytlusc`、exit 0 |
| fmt-check | `cargo fmt --check`、exit 0 |
| cccc-json / cccc-table | `cccc --no-cache`で変更5ファイル、600関数、parse error 0、exit 0 |
| compatibility | exit 0、開始compilerとの既存636観測がraw byte/exit一致 |

ccccの前後値は`cccc-comparison.json`。parse_constructorは認知9→12/循環5→7、共通parse_named_pathは1/2。parse_variant_pathは1/2→0/1、struct field本体は3/3を維持して共用し、wrapperは0/1。type_expression_innerは4/22→7/23。移動元のwrapper化を複雑度低下とは評価しない。typingの開始値はTask 1の原JSON（Task 2.1で未変更）、他はTask 2.1の最終原JSONから照合し、cccc本体hashと設定探索も一致した。

`static-guard-probes/{unused,branch,short-circuit,unreachable-value}`の4入力は、新compilerで専用診断・exit 1・空Cを確認した。最初の補助probe`unreachable.cyt`はhostが`return;`を誤入力してsyntaxで拒否されたため、この確認へ数えず原ログを保持した。正しい`return 0;`の別入力で確認し直した。

最終source/tests/Cargo 521入力を`tested-inputs.json`で固定し、検証後のraw byteを`tested-inputs.zip`へ保存して全entryを再照合した。zip SHA-256は`9f880d29f905eda7dd341dc7b5ed38dcebc9b8d0598c11fd91265ca401034549`。比較原ログは`target/generic-named-types/task-1/compare-20261116T172637089546Z/`、comparison.json SHA-256は`02cc89074e149fa70a49b74d612bdd5038c19034123748b2c520ac66c5300832`。636観測の列全体、1,138 commandの全stream hash、開始版の固定入力と原本を再照合して不一致なし。`evidence-check.json`に記録した。

Task 2.1の標準14段はその版の証拠として保持する。本taskでは変更境界に対応する全Rust・静的確認・636観測を実行し、float等の長い独立runnerの再実行は省略した。feature全体の最終標準検証と32構成はTask 9まで未達。

graphは登録CLIでroot一致readyを確認。generation `2026-11-16T17:20:52Z`。関連7pathのcoverageはno_recorded_issueだがmetadata_changedのため実ソースを根拠とした。該当4symbolの検索はtotal 4/has_more false。索引完全性は主張しない。

## Review Verdict

- VERDICT: APPROVED
- TASK: generic-named-types Task 2.2
- MECHANICAL_RESULTS:
  - Tests: PASS。専用13成功/1 ignored、全Rust 1,479成功/1 ignored、636観測、静的guard 4対照の原ログを再利用し直接照合。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。fmt/clippy/build、cccc 5ファイル/600関数/parse error 0、diff check。
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED
- FINDINGS: 必須指摘なし。
- REMEDIATION: なし。
- SUMMARY: 開始HEAD`bc89d67`からのTask 2.2差分は構築syntax・pattern境界・暫定拒否・既存互換を満たす。
- NOTES: 別担当`/root/generic_design_integration`は保持contextのread-only reviewで、freshではない。521入力と互換/本taskの合計1,149 commandのstream hashも直接照合し不一致なし。編集・重い再実行・MCP利用はしていない。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: generic-named-types Task 2.2の構築syntax・pattern境界と既存互換。
- EVIDENCE: 上記の原本、実RED、13契約、全Rust、静的確認、636観測と全streamの照合。
- GAPS: 具体化・公開受理・feature全体の検証は後続taskで、本taskの完了に含めない。
- NOTES: 要件/design/tasks hash、原本、521対象入力と完全ログ、別担当APPROVEDを確認した。次はTask 3.1。正式human承認・feature GO・公開は未判定。
