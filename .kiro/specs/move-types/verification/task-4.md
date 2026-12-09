# Task 4: 診断回復・module・値の破棄の統合

## 対象と結果

開始版はcleanな`8928435843761c6eee2ccee8bb703263b9429bfb`。[タスク4](../tasks.md)のMoveDeclarations・MoveFlow・MoveReferences・MoveDefer・MoveValidation、要件2.6、6.1、6.2、6.4、6.5、7.3を対象とした。正式承認は保留している。

所有検査の到達性とは別に、関数の宣言・引数・本体の型と解決記録を事前確認する。return後、無限loop後、defer内も構文上すべて確認し、不完全な関数では暫定的な所有診断と値の破棄位置だけを取り消す。完全な独立関数の検査は継続する。呼び出し先の本体に誤りがあっても、完全なsignatureに基づく呼び出し元の検査を失わない。回復経路では既存のOptionを返す照会を使う。

move値を捨てる式文とfor更新位置を、到達不能部分も含めて意味解析に保存する。内部のValidatedProgram照会を通じ、codegenで一度評価して`(void)`へ変換する。move値以外の出力は維持する。公開API、依存ライブラリ、所有状態のruntime管理、自動解放は追加していない。

moduleの到達可能な非公開helper、未使用関数の生成除外、未使用のimport先関数でも所有診断を出すことを確認した。誤りのsource pathとspanを保持し、無効型・循環・重複・未解決callを含む入力で独立診断を残し、Cを出力しない。

| file | 検証時の実bytesのSHA-256 |
|---|---|
| `src/semantic/moves/flow.rs` | `73cebbd4bd7ea77b639b5b15cf9765b69add7c9efed96dd34ecc9c124fa2a473` |
| `src/semantic/moves.rs` | `5a828818324fb895a1904c7a0cbaeebb51bbe4d6c9230747f8eef6237a36c8ca` |
| `src/semantic.rs` | `d9c6c98c3699cf81baaf26fd6845dddd0d84259edc3869877402218779686fe2` |
| `src/validated.rs` | `d57c4749382472755acfe62c5ec20b0fc2459533ccbea8725a6d7809b764d05c` |
| `src/codegen.rs` | `a11ab264069a0bab001a30914b8d2fac76f462a8858d6a3a22b960da394e82c1` |
| `tests/move_types.rs` | `72e3b7a8f0f6b3999242f41adacf001d528df60642e4b4513d575482210b0791` |

`target/move-types/task-4/task-only.patch`のSHA-256は`8a4b17615abaaa033069aa575b4ce20d93d448e8252b5681ac80760b12cb6163`。最終12チェックと一致する518入力manifestは`08d347bb8e07678495c8093dab85339d16ce8ea5303349eab60c42744df18610`。

## 実行証拠

完全ログ・command・入力hash・終了コードは`target/move-types/task-4/`に保存した。Rust/Cargo 1.99.1、GCC 16.2、cccc 1.8.0を使用し、検証プロセス内でPATH先頭に`C:/msys64/ucrt64/bin`を置いた。

| check | 結果 | 記録 |
|---|---|---|
| production編集前RED: flow unit | exit 101、4成功/4失敗。到達不能部分のcall・local・参照引数・literalの記録欠落で余分な所有診断 | `red-flow/` |
| production編集前RED: 契約 | exit 101、70成功/1失敗。厳密C警告のunused-value | `red-contract/` |
| production編集前RED: C99別object方式 | exit 101、0成功/1失敗。同じunused-valueを確認 | `red-c99-object/` |
| `cargo test --test move_types` | exit 0、72成功 | `targeted-final/` |
| flow unit | exit 0、12成功 | `flow-unit-final/` |
| `cargo test --all-targets` | exit 0、27群・1,372成功、失敗/無視0 | `all-targets/` |
| `cargo fmt --check` | exit 0 | `fmt/` |
| `cargo clippy --all-targets -- -D warnings` | exit 0 | `clippy-final/` |
| `git diff --check` | exit 0 | `diff-check/` |
| cccc `--no-cache --table`とJSON | 前後ともexit 0、6file、解析エラー0 | `cccc-before-*`, `cccc-after-*` |
| `cargo build --bin cytlusc` | exit 0 | `current-build/` |
| 通常C出力の比較 | 122例×両profileの244比較、終了コード・stdout・stderr不一致0 | `c-generation/`, `generation-comparison.json`, `generation/` |
| 既存deferのC出力比較 | `tests/defer/defer.cyt`×両profileの別2比較、不一致0 | `defer-c-generation/`, `defer-generation-comparison.json`, `defer-generation/` |
| C99・O0代表実行 | hosted/freestandingとも生成・object・link・run成功 | `runtime-final/` |
| 親agentの証拠照合 | exit 0、518入力の不一致0、patch逆適用検査成功 | `parent-evidence-audit.json` |
| 独立reviewerのCLI確認 | 18/18一致、受理7・拒否11 | `reviewer/probes.py`, `reviewer/probe-results.json` |
| 独立reviewerのC99・O2実行 | 両profileの2/2成功。CLIと合わせ20/20一致 | `reviewer/runtime_hosted/`, `reviewer/runtime_freestanding/` |
| 独立reviewerのcccc | table/JSONともexit 0、6file・763関数・解析エラー0 | `reviewer/cccc-*`, `reviewer/mechanical.json` |

REDのflow sourceは、production編集後に固定baselineと追加unit testから再構成した。保存済みの編集前manifestと全体hashが一致した（`75275c0d3ae4c685a45113aa3f3abd7d6dc06bd3786355cd2d1886685a55bad0`）。testより前のproduction部分もbaselineと一致した（`2bc44c03e8f52518a5a25c154aa5b608a45bccbf2383c413bff376dd3375daf5`）。これは編集前backupでもREDの再実行でもない。方法と照合結果は`reconstruct_red.py`と`red-source-audit.json`に残した。

中間のunit test構築でReferenceTableのprivate fieldをstruct updateに使い、E0451となった。既存のDefaultと公開parameter記録への代入へ修正した。productionの可視性や期待動作は弱めていない。既存unit helperにも本番と同じ参照引数記録を用意した。中間ログとRED時の生成物は保持した。

C99代表実行は生成Cを別objectとしてコンパイルしてからC harnessとlinkした。`-Wall -Wextra -Werror -pedantic-errors -Werror=implicit-function-declaration -Werror=unused-function`を使い、freestandingのobjectには`-ffreestanding -fno-builtin`を加えた。O0の両profileで`result=6 trace=1,2,3,4,4,6,5`と一致し、各phaseのstderrは空だった。再テストで更新される`runtime/`とは別に26生成物を`runtime-final/`へ固定し、manifestのhashは`cadc9ed119f5fff2c1282882d4fa9594d66d3babc78d1e43927121aa9efa7c90`。

ccccは同じ6file・版・設定で730→763関数、解析エラー0。認知的複雑度の合計861→921・最大50は不変、循環的複雑度の合計1,459→1,536・最大43は不変。`check`は認知的/循環的16/10→20/13、新規`check_expression_inputs`は27/19、`check_statement_inputs`は13/13、`generate_expression_statement`は2/2。既存`generate_statement`は11/12を維持した。数値だけのための分割は行っていない。

開始binaryのhashは`02bb5889420888f8a926b273ff1469a317db788ac8ac2629a2ca2b635604555f`、今回のbinaryは`603c79f04b62d4fb17295bfa8ff602f2a28f90c3944812d83540fee527f5c580`。親は518入力と12チェックのmanifest、6変更file、両binary、通常244比較とdefer2比較の全入力・全生成出力、固定したruntime26生成物の実データを照合した。

文書更新後は`final-doc-only-audit.json`でコード・テスト・binaryの不変、固定runtime26生成物、独立CLI18件とruntime2件の入力・出力・command・hashを照合した。仕様hash・リンク19項目も`target/move-types/check_spec_docs.py`で成功した。対象内で新しい文書とコードの不一致は確認されなかった。

## 独立レビュー

fresh native reviewerが固定差分・契約・ログを読み、到達不能部分のdiscard、型と解決記録の欠落、呼び出し先のbodyとsignatureの区別、循環・重複、module診断、copy型の出力維持をCLI18件で確認した。追加のC99・O2実行ではimplicit move wrapper、宣言順と異なるfieldの評価、再初期化、括弧付きdiscard、for更新、deferを確認した。両profileで`result=6 trace=11,1,3,4,15,5,6,12,2`と一致した。期待補正・harness失敗は0件。原記録は`target/move-types/task-4/reviewer/review.md`。重い全テストは同一入力の完全ログを再利用した。

## Review Verdict
- VERDICT: APPROVED
- TASK: 4
- MECHANICAL_RESULTS:
  - Tests: PASS（最終ログを再利用、独立CLI18件とC99・O2両profileが成功）
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED（flow sourceの保存方法は上記のとおり）
- FINDINGS: 必須修正なし。
- REMEDIATION: なし。
- SUMMARY: task 4の診断回復・module・値の破棄の統合で独立レビューに合格した。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: move-types task 4のみ。
- EVIDENCE: 上表の実行結果、518入力と生成Cの実データ照合、固定runtime生成物、6fileのhash、task差分、fresh native独立レビュー。
- GAPS: 完全なmove実行matrixはtask 5.1。文書と全44 AC対応はtask 5.2。標準14段・feature開始版との回帰比較・feature統合レビューはtask 6。
- NOTES: FEATURE_GOではない。正式承認・公開・merge・releaseは保留。次はtask 5.1。
