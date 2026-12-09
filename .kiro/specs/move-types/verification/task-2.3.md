# Task 2.3: 分岐とループの所有状態

## 対象と結果

開始版はcleanな`8a311b9c6cbefdf478cd850153e4a77a5efc1fb8`。[タスク2.3](../tasks.md)のMoveFlow、要件4.1〜4.7・6.5を対象とした。正式承認は保留している。

ifの条件を評価してから両枝を同じ入口状態で解析し、後続へ到達する出口だけの共通部分を取る。returnで終わる経路を除き、両枝が終了する場合は後続の所有検査を行わない。短絡式も同じ状態合流を使い、literal条件や条件間の相関による推論は行わない。

whileとforは入口と反復後の状態の共通部分を、変化がなくなるまで解析する。forの初期化は一度だけ行い、条件、本体、本体のscope終了、更新の順を守る。本体から戻らない経路では更新を検査しない。反復localは次の反復へ持ち越さず、for初期化localはloopの出口で除く。loopを抜けた状態には初回の条件不成立と反復後の条件評価を反映する。

`while true`、条件なし・`true`条件のforだけは条件偽の出口を作らない。returnやこうした無限loopの後でも、既存の名前・型・戻り値検査は維持する。診断はspanと原因で重複を除き、反復解析でも同じ診断を増やさない。解決表が欠けた関数の所有結果だけを破棄し、独立した関数の検査を続ける。

**deferを含む関数はtask 3まで所有検査から除外する。** 入れ子のif・loop内にあるdeferも検出する。型付け・参照解決・codegenは変更していない。現行言語ではifは文の位置だけに置けるため、call引数内ifの新しい意味は追加せず、既存の型拒否を保持した。これは文書とコードの不一致ではなく、最初の作業briefの前提訂正である。

| file | 検証時の実bytesのSHA-256 |
|---|---|
| `src/semantic/moves/flow.rs` | `01538c34dc9e8f0b60ed5af0ea13fb2f63929cc7a1217b916ff5f0f7d5c7d27e` |
| `tests/move_types.rs` | `ed558a429b1b55432c1cb97b81391fd3029f3a08921abebe783f7136e248d327` |

`target/move-types/task-2.3/task-only.patch`のSHA-256は`bcbaeb9bcff3d7317cdc79b44c3367b85797ff2b2a170b55628294004ebc4971`。全Rust検証と一致する入力manifestは`c3245a9af90622085803fac8045f30f17ac3cbd71c4f2c87b587afaa798a5dd7`。

## 実行証拠

完全ログ・command・入力hash・終了コードは`target/move-types/task-2.3/`に保存した。既存のRust/Cargo 1.99.1、cccc 1.8.0環境を使用し、検証プロセスだけでPATH先頭に`C:/msys64/ucrt64/bin`を置いた。

| check | 結果 | 記録 |
|---|---|---|
| 初回RED: `cargo test --test move_types` | exit 101、45成功/11失敗 | `red/` |
| fixture修正後RED: 同上 | exit 101、47成功/9失敗。production編集前 | `red-corrected/` |
| 最終契約: 同上 | exit 0、57成功 | `targeted-final/` |
| `cargo test --all-targets` | exit 0、27群・1,348成功、失敗/無視0。flow unit 3件を含む | `all-targets/` |
| `cargo fmt --check` | exit 0 | `fmt/` |
| `cargo clippy --all-targets -- -D warnings` | exit 0 | `clippy/` |
| `git diff --check` | exit 0 | `diff-check/` |
| cccc `--no-cache --table`とJSON | 前後ともexit 0、2file、解析エラー0 | `cccc-before-*`, `cccc-after-*` |
| `cargo build --bin cytlusc` | exit 0 | `current-build/` |
| 通常C出力の比較 | 122例×両profileの244比較、終了コード・stdout・stderr不一致0 | `c-generation/`, `generation-comparison.json`, `generation/` |
| 親agentの証拠照合 | exit 0、516入力の不一致0、patch逆適用検査成功 | `parent-evidence-audit.json` |
| 独立reviewerのCLI確認 | 25入力の契約不一致0、受理14・拒否11。初回harnessの期待1件を訂正し、対の負例も確認 | `reviewer/probes.json`, `reviewer/probe-reassessment.json` |

初回REDでは一部のfixtureが現行文法で未対応の裸の`return;`を使っていた。戻り値付きの関数と`return 0;`へ修正し、production編集前にREDを再実行した。残る9失敗はいずれも所有違反を受理する失敗で、baselineのflow.rsとhashが一致する。初回のログも保持し、期待する所有規則は弱めていない。

ccccは同じ2file・版・設定で95→116関数、解析エラー0。`check_expression`の認知的/循環的複雑度は27/22→20/20、新規`check_statement`は16/15、`check_loop`は14/8。作業中の状態とstatementの出口状態の責務を確認し、数値だけのための分割は行っていない。

開始時に前taskの最終binaryと一致する実体を保存した。そのhashは`84650a0729d47a91ac903cc67a2dccef34b1d86da73009f9703973811017bd93`、今回のbinaryは`d4f414c32cb5cf6eaf796a126732fab61f85a30ff4dcd179e0ca91d3ef199b62`。244例はこの開始版との直接比較である。親は最終9チェックの全入力manifest、現在の516ファイル、比較binary、全入力・全生成出力の実データを照合した。

文書更新後は`final-doc-only-audit.json`でコード・テスト・binaryの不変と、独立CLIの元結果・期待訂正・対の負例の実データを確認した。仕様hash・リンク15項目も成功し、正式承認とFEATURE_GOの状態は変更していない。

## 独立レビュー

fresh native reviewerが固定差分・要件・設計・対象ログを読み、CLI入力25件で境界動作を追加確認した。分岐のreturn、両枝終了、入れ子loop、for本体終了後のscope、更新の抑制、shadowing、条件消費の出口は契約どおりだった。必須修正なし。原記録は`target/move-types/task-2.3/reviewer/review.md`。

初回の独立harnessは23/24期待一致・exit 1だった。残る1件は、内側の条件で消費した後に外側本体が必ずreturnするfixtureで、レビュー側が誤って拒否を期待していた。後続へ到達するのは外側loopのゼロ回経路だけなので、実際の受理が正しい。元の入力・結果を保持して理由を記録し、returnを除いた対の負例を追加した。負例では次の反復の条件とloop後の使用を各1件診断し、CLI exit 1・追加確認runner exit 0を確認した。製品や契約テストを変更して判定を合わせたものではない。

## Review Verdict
- VERDICT: APPROVED
- TASK: 2.3
- MECHANICAL_RESULTS:
  - Tests: PASS（最終ログを再利用、独立CLI入力25件の契約を確認）
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED
- FINDINGS: 必須修正なし。
- REMEDIATION: なし。
- SUMMARY: task 2.3の分岐・短絡・反復と到達性の範囲で独立レビューに合格した。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: move-types task 2.3のみ。
- EVIDENCE: 上表の実行結果、516入力と生成C比較の実データ照合、2ファイルのhash、task差分、fresh native独立レビュー。
- GAPS: deferはtask 3、discard出力と全回復/module統合は4。move実行matrix、標準14段、feature統合レビューは後続。
- NOTES: FEATURE_GOではない。正式承認・公開・merge・releaseは保留。次はtask 3。
