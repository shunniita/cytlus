# Task 2.2: 参照と所有値の消費

## 対象と結果

開始版はcleanな`0ded002ec05d5a2ac523b4a1c4058d842e73d2c0`。[タスク2.2](../tasks.md)のMoveReferences、要件3.5・3.6・3.7・6.5を対象とした。正式承認は保留している。

借用では所有値を消費せず、参照仮引数からのmove値全体の取り出しと置換を拒否する。copy可能なfieldの読み書きと、既存の権限内での再借用は許す。同じ呼び出しの直接の参照引数と、別の引数の評価が消費する所有値を比較し、既存の`ReferencePlacePath::overlaps`で重なりを判定する。引数の両順序、入れ子の呼び出し、短絡式内の消費を扱う。

呼び出しの競合を先に診断し、その呼び出し内の同じrootから派生する移動後使用を抑制する。別root、後続の式、独立関数の診断は保持する。内側の呼び出しで完了した読み取り借用は外側へ持ち越さない。可変参照については、既存second-class-references要件4.6のfull-expression制限を維持する。同じ呼び出しの可変参照とcopy field読取は従来どおり受理する。

task 2.2が短絡式内の消費を要求するため、設計にある`&&`・`||`の状態合流だけをtask 2.3より先に実装した。左辺後の状態と右辺後の状態の共通部分を取り、literal条件でも両経路を検査する。**if・loop・deferを含む関数の所有検査は引き続き未完成**で、関数単位の除外を維持する。task 2.3全体の完了は主張しない。参照の解決、型付け、意味解析の接続、codegenは変更していない。

| file | 検証時の実bytesのSHA-256 |
|---|---|
| `src/semantic/moves/flow.rs` | `95c255d7a20c64d9305bed6cfe86a3a19d2b2cbb84dfc86d305ac209af177a33` |
| `tests/move_types.rs` | `56539e606cb0189290d3e33757e64abd5f953ce4df36d09adecdc2c031c53c98` |

`target/move-types/task-2.2/task-only.patch`のSHA-256は`7a902689bc4111ebc039c45cb0980633af98ed6c91fa9fb6d6a13c1d3119baac`。全Rust検証と一致する入力manifestは`632e52a5b04f4cb0e86ee792b45976b685fc6ac2796afdd177b589251753292f`。

## 実行証拠

完全ログ・command・入力hash・終了コードは`target/move-types/task-2.2/`に保存した。既存のRust/Cargo 1.99.1、cccc 1.8.0環境を使用し、検証プロセスだけでPATH先頭に`C:/msys64/ucrt64/bin`を置いた。

| check | 結果 | 記録 |
|---|---|---|
| 初回RED: `cargo test --test move_types` | exit 101、35成功/7失敗 | `red/` |
| 契約前提修正後のbaseline RED再現 | exit 101、37成功/6失敗 | `red-contract-corrected/`, `replay_red.py` |
| 最終契約: `cargo test --test move_types` | exit 0、44成功 | `targeted-final/` |
| `cargo test --all-targets` | exit 0、27群・1,334成功、失敗/無視0 | `all-targets/` |
| `cargo fmt --check` | exit 0 | `fmt/` |
| `cargo clippy --all-targets -- -D warnings` | exit 0 | `clippy/` |
| `git diff --check` | exit 0 | `diff-check/` |
| cccc `--no-cache --table`とJSON | 前後ともexit 0、2file、解析エラー0 | `cccc-before-*`, `cccc-after-*` |
| `cargo build --bin cytlusc` | exit 0 | `current-build/` |
| 通常C出力の比較 | 122例×両profileの244比較、終了コード・stdout・stderr不一致0 | `c-generation/`, `generation-comparison.json`, `generation/` |
| 親agentの証拠照合 | exit 0、515入力の不一致0、patch逆適用検査成功 | `parent-evidence-audit.json` |
| 独立reviewerのCLI反例 | 24件成功。受理5件exit 0、拒否19件exit 1・期待診断一致・C不出力 | `reviewer/probes.json` |

初回REDの正常fixtureには、内側の可変借用とその引数外の使用を同一full expressionへ置く例があった。これは既存の参照要件4.6に反するため、読み取り借用の受理例と可変借用の既存拒否例に分けた。修正版REDはproduction編集開始後に、固定baselineのflow.rsを一時復元して再現したもので、編集前の実行とは主張しない。`finally`で実装を戻し、復元前後のhash一致とbaselineの実体一致を確認した。最初のログも保持し、期待する所有規則は弱めていない。

全Rust検証には既存の参照テスト31件を含む。ccccは同じ2file・版・設定で75→95関数、解析エラー0。`check_expression`の認知的/循環的複雑度は23/21→27/22、新規`consumed_roots`は25/18、`check_call`は8/7。式の走査と使用モードの責務を確認し、指標だけのための分割は行っていない。

C比較には保存済みの`3972d3a`版binaryを使用した。さらにtask 2.1の最終current出力244件について、入力・profile・実stdout/stderrファイルのhash・終了コードを今回と照合した。これにより`0ded002`へ記録したコードの出力とも一致を確認した。task 2.1のbinaryを再構成したとは主張しない。比較元binaryのhashは`d7a0424533cf4c13c5e1935b00fe11256717c8d952aa95d4f5c06f37db57f66e`、今回のbinaryは`84650a0729d47a91ac903cc67a2dccef34b1d86da73009f9703973811017bd93`。

親は最終9チェックの全入力manifest、現在の515ファイル、比較binary、今回と前taskの全生成出力の実データを照合した。文書更新後は`final-doc-only-audit.json`でコード・テスト・binaryの不変と、独立反例24件の実入力・出力・診断を確認した。仕様hash・リンク13項目も成功し、正式承認とFEATURE_GOの状態は変更していない。

## 独立レビュー

fresh native reviewerが固定差分・要件・設計・対象ログを読み、CLI反例24件を追加確認した。射影の両順序、参照引数の添字内消費、array/struct literalと一時値内の消費、入れ子、短絡、再借用、診断抑制の範囲は期待どおりだった。必須修正なし。原記録は`target/move-types/task-2.2/reviewer/review.md`。

## Review Verdict
- VERDICT: APPROVED
- TASK: 2.2
- MECHANICAL_RESULTS:
  - Tests: PASS（最終ログを再利用、独立CLI反例24件を追加）
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED（契約修正版は固定baselineでの再現）
- FINDINGS: 必須修正なし。
- REMEDIATION: なし。
- SUMMARY: task 2.2の参照・消費競合と、その前提となる短絡合流の範囲で独立レビューに合格した。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: move-types task 2.2のみ。短絡合流は同タスクの消費競合検査に必要な範囲で前倒しした。
- EVIDENCE: 上表の実行結果、515入力と生成C比較の実データ照合、2ファイルのhash、task差分、fresh native独立レビュー。
- GAPS: if/loopの合流はtask 2.3、deferは3、discard出力と全回復/module統合は4。move実行matrix、標準14段、feature統合レビューは後続。
- NOTES: FEATURE_GOではない。正式承認・公開・merge・releaseは保留。次はtask 2.3。
