# Task 2.1: enum構文と回復処理

2026-11-12 JST。開始版`538ab2ebf9052a886b3937e2bc3966ef1c8d4de7`、branch `feat/tagged-unions`。開始時はcleanで、`target/tagged-unions/task-2.1/baseline/`に再構成可能な記録を保存した。独立レビューの指摘修正・再審査と完了確認を終え、Task 2.1に完了チェックを付けた。

## 実装と対象版

enum宣言、pub/move属性、連続した`::`と`=>`、通常callと区別したconstructor、共通pattern構文を位置付きASTへ追加した。module統合でenumを保持し、未接続の宣言とconstructorは公開compile入口で明示拒否する。matchの入口、enumの意味型、C出力は後続タスクで扱う。

- 対応要件: 1.1、1.4、2.1、2.2、3.2、3.5、9.1、9.6、10.1のTask 2.1構文部分。
- 最終task差分: `target/tagged-unions/task-2.1/review.diff`、SHA-256 `d7a902230ce93e56cf395ce1895ff4cb5129838e57e1c4bf5634629461b72e2a`。Rust 13ファイルを対象とする。
- 最終入力manifest: `c3d6bba2fd568a531bc48e451da0b0112c13fc29722e08d0facf122f09b84d63`。source・tests・Cargoの505入力。
- 候補compiler: `target/tagged-unions/task-2.1/build/debug/cytlusc.exe`、SHA-256 `6e8376254a7012eb7ff3f008dac0a81fc2ef744b8ff148c0bc8a93cc02f854f7`。
- 完全証拠一覧: 同ディレクトリの`final-evidence.json`。親は13 source、103 artifact、候補binaryのhashを照合した。

## 検証

実装担当がRust/Cargo 1.99.1、gcc 16.2.0、clang 23.1.3、cccc 1.8.0で直列実行した。プロセス限定で`CARGO_INCREMENTAL=0`とC compilerのPATHを設定している。各commandのJSONに実体、引数、環境、HEAD、入力hash、exitがあり、stdout/stderrの完全ログも保存した。

| 検証 | 結果 | ログ名 |
|---|---|---|
| `cargo test --all-targets` | exit 0、1,390 passed、failed/ignored/filtered各0 | `rust-verified.*` |
| `cargo clippy --all-targets -- -D warnings` | exit 0 | `clippy-final.*` |
| `cargo fmt -- --check` | exit 0 | `fmt-verified.*` |
| 候補compilerのbuild | exit 0 | `build-candidate.*` |
| 開始版との非enum互換比較 | exit 0、40観測のbyte/exit一致 | `compatibility.*` |
| cccc変更Rust | exit 0、13 files、1,656 functions、parse errors 0 | `cccc-changed-final.*`、`cccc-changed-table.*` |

互換比較はTask 1の203artifactを再読込し、正常7件・異常5件の生成C・診断・C compile・runtimeを照合した。結果は`target/tagged-unions/task-1/compare-2026-11-11T20-33-05-787Z/`。固定manifestのSHA-256は`8e6b36a8035e49c6ad54f40cdef2f8e075a617b8ac97f53043c4a477fa523324`のまま維持している。

ccccの同一version・設定によるsrc全域の前後は37→38 files、2,404→2,420 functions、parse errors 0→0。認知的複雑度合計3,126→3,220、循環的複雑度合計5,175→5,259。新parser moduleは70/45、`parse_enum_definition`は20/9、`parse_match_pattern`は23/9。最大循環的複雑度はlexerの51→53。数値だけを下げる分割はしていない。

親は全6最終commandの505入力を実ファイルと再照合し、共通hashとexit 0、Rust集計1,390件を確認した。監査結果は`controller-evidence-audit.json`。記録追加だけでは実測対象を変更していない。

## 独立レビューと修正

初回fresh-context native reviewerは**REJECTED**。必須指摘は1件で、`enum E { #[move] pub } fn after() {}`に禁止属性とpub誤用の2診断が出た。親も保存compilerで再現し、`review-probes/results.json`に入力・command・両stream・exitを保存した。その他の担当境界、未完了marker、秘密情報検索、RED、検証証拠の審査は通過した。

原因は`reject_variant_attributes`が裸のvariant名`pub`を独立宣言開始と誤認したことだった。修正は、直後がFunction/Struct/Enumの場合だけ独立宣言と判定する条件に限定した。回帰テストは単独診断、後続関数保持、bare pub variant、後続の属性付きpub fn/struct/enum保持を検査する。

修正前の新testは期待1件・実際2件でexit 101となり、`repair-1-red.*`に保存した。修正後はGREENと上記全検証が成功した。最初の構文REDと、共通Hash同期の変更が既存export回復2件を壊した失敗も保存している。共通Hash同期の変更は撤回済み。旧差分・全ログ・manifestは`repair-round-1/`へbyte単位で保持した。

同じreviewerの再開とfresh reviewerの起動はホストの`agent thread limit reached`で失敗した。代替の読み取り専用Codex CLIも当初は自動承認レビューで却下された。理由は「非公開ソースや証拠を送る外部処理になり得るが、具体的な送信データと宛先への明示承認が確認できないため」。この時点では処理を起動していない。

その後、利用者は「この資料の送信と再審査を承認する」と明示した。承認対象は`target/tagged-unions/task-2.1/external-review-packet.md`の修正前後の関数、追加test、担当契約と検証要約で、7,650 bytes、SHA-256 `5ddd8084716d3df7bd35c758de8ff3227d590e649e1f3326c0f9b620102a3ecb`。認証済みCodex CLIからOpenAIの`gpt-6.1-sol`（high）へ同資料を送り、**APPROVED**を得た。最初の返答は必須fieldの形式が不足したため、同じ資料と書式指示で一度だけ再取得し、parse可能な`- VERDICT: APPROVED`を保存した。元の返答も保持している。

再審査は新しい独立CLIセッションによる修正箇所のcode inspectionであり、全体の初回native reviewと組み合わせて判定した。再審査側のテスト実行はなく、実行証拠は親が原本を確認した要約を使用した。CLIは0.167.0-alpha.4.1、read-only、high、exit 0。ユーザー設定と追加文書読込を無効にし、tool・ファイル読込・再委譲を使わない閉じた資料審査とした。実際のログにもtool実行はない。`rereview-verdict.md`、`rereview-command.json`、両streamを保存した。親は再審査後も対象13 sourceのhashが変わっていないことを確認した。

## 表記差と未確認範囲

既存診断互換のため、moveの誤用診断は`struct`、pubの誤用診断は`fn or struct`、トップレベルの期待token列はenum追加前の文面を維持した。実際の受理対象より狭い列挙であり、parserの説明コメントはenumに同期済み。既存資料とコードのその他の差は[research.md](../research.md)に記録した。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: tagged-unions Task 2.1の構文追加と単独診断・回復。
- EVIDENCE: 最終入力hashに一致する1,390 Rust tests、静的検証、40観測比較、RED/GREEN、親の全入力監査、全体の初回独立レビューと修正箇所の独立再審査APPROVED。
- GAPS: Task 2.1の必須証拠に不足なし。全compact、32構成matrix、enumの最終受理は後続タスクで未確認。
- NOTES: 対象commit後、Task 2.2へ進む。正式承認・FEATURE_GO・push・merge・releaseは未実施。
