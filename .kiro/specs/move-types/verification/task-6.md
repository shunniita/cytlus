# Task 6: 全回帰と独立統合レビュー

開始版は`7d881ac2b042f58bde8e31f7fd2f5cf8df4f1212`、clean。MoveValidationの要件6.4、7.3、7.4、7.5を対象に、[全体検証](../implementation-validation.md)と[全44 ACの対応](../acceptance-coverage.md)を確定した。コンパイラ、テスト、設定に変更はない。REDはN/Aであり、元の実装のREDは各taskの記録で確認した。

## 対象と記録

完全なcommand、exit、stdout/stderr、環境、入力hashは`target/move-types/task-6/`。`baseline.json`の1,142追跡入力は検証終了まで不変で、`audit-final-evidence.py`がexit0として照合した。検証後の変更は利用者向け状態表記、対応表、全体検証、roadmap、task/specと本記録だけ。

レビュー対象の内容6ファイルはREADME両言語、product、tech、acceptance-coverage、implementation-validation。`task-only-review.patch`のSHA-256は`85581e11fb0913cdfadbde81ad173b06cb02cc677c5426085a9b97ca5a5ea705`。roadmap、tasks、spec、本記録はこの内容とレビュー判定を反映する管理記録として分ける。最終10ファイルの実bytes・正規化したcommit内容は`final-input-hashes.json`と`checkpoint.json`で対応付ける。

## 検証

| 確認 | 結果 |
|---|---|
| 標準14段 | exit0、全段成功、失敗/skipped/ignored 0。Rust 27群1,375件、snapshot122件、arith9,564件、E2E各122件、float18件、float-release47件。完全ログ`target/test-logs/20261110T210921110Z-7b5821e5cfbd4f32a5508bf257815b18/` |
| feature開始版の生成 | 122例×両profileの244比較。exit・C stdout・診断stderrの実bytesが全一致 |
| feature開始版の実行 | 244比較・488実行。exit/timeout/stdout/stderrが一致。C compileは生成sourceの実pathだけを正規化し、両版共通の既存警告1件も一致 |
| 関連8系統 | 現行binaryの343変換と239入力hashが一致。既存16,906 commandの実streamをmetadataと照合し、完全ログを再利用 |
| move実行 | 同一入力の28ケース×16構成×両profile=896実行と48 build、値/trace負対照を再利用 |
| 文書 | 同一sourceの16実行・16拒否検査、負対照2件、既存参照例2実行/2拒否を再利用 |
| fmt / clippy | 両exit0 |
| cccc 1.8.0 | table/JSONともexit0。既存7ファイル1,143→1,159関数、新規3ファイル185関数、解析エラー0。既存最大認知60/循環43は不変、新規最大30/22 |
| 固定仕様 | 要件・設計・元のレビュー対象task計画のhashを維持。完了checkbox/記録以外のtask計画変更なし |

初回監査helperの誤った仮定と訂正、既存Clang警告、過去tool SHAがない範囲、runnerが段ごとのcommand JSONを保存しない制約は[全体検証](../implementation-validation.md)へ明記した。これらを製品の失敗や取得済み証拠に読み替えていない。

## Review Verdict
- VERDICT: APPROVED
- TASK: 6
- MECHANICAL_RESULTS:
  - Tests: PASS。上表の完全ログ・exit・1,142入力を親と子が読み取りで照合した。
  - TBD/TODO grep: CLEAN。同一入力の先行レビューを再利用。
  - Secrets grep: CLEAN。先行レビューの対象パターンと同一入力に限定。
  - Static checks: PASS。fmt/clippy、cccc、全44 AC、契約参照先、実行sourceとhashが整合する。
  - Boundary: WITHIN。検証と完了状態の記録のみ。
  - Boundary audit: CLEAN。自己代入補修以外の実装・文書・task間契約を子が、補修hunkと直接callerを親が確認した。
  - RED phase: VERIFIED。実装taskの元REDを先行レビューで確認。task 6自体は挙動変更なし。
- FINDINGS: 必須指摘なし。AC 6.4/7.5の証拠不足は解消した。
- REMEDIATION: なし。
- SUMMARY: 新規native reviewerはhostのthread上限で起動できず、既存native childを再利用した。各担当が自作scopeを除外して相互にレビューし、双方APPROVED。子は最終証拠も独立監査した。一人のfresh reviewerによる全体審査とは主張しない。

返却されたレビューの全文は`independent-docs-matrix-review.md`、`independent-integration-review.md`、`parent-fix-boundary-review.md`、`final-evidence-review.md`に保存した。Geminiの文章補助レビューは、この独立統合レビューの代わりにはしていない。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: FEATURE_GO
- CLAIM: move-types task 6と全featureの技術的GO。全10 leaf task、7要件群44 AC。
- EVIDENCE: 標準14段、生成Cの実行、開始版比較、関連回帰の同一性確認、要件/設計/境界の照合、独立レビューと最終入力manifest。
- GAPS: 必須検証の不足なし。正式承認は保留、merge/releaseは未許可。
- NOTES: Windowsの記録された環境と本specの範囲に対する判定。一般の寿命推論、自動解放、部分move、move配列、Cへのmove値渡しを実装したとは主張しない。
