# Task 5.1: move型の実行matrix

## 対象と成果

元の開始版は`ff7c31ae0d5989fd100208aabbc428d384a6e7aa`。[タスク5.1](../tasks.md)のMoveValidation、要件6.1、6.2、7.3、7.4を対象に、`tests/moves/`へfixture・CSV・C harness・runner・負対照・利用手順の8ファイルを追加した。既存参照matrixの形とCapturedCommandを再利用し、既存runnerと共有supportは変更していない。

28ケース・21入口はすべてi32引数/戻り値だけをCに公開し、move値を内部で構築する。構築、移動、再初期化、自己代入、copy field借用/再借用、field評価順、引数評価順、再帰、別module、分岐、短絡、while/for、defer、値の破棄、空move型、通常copy、trapと外部非復帰を値とtraceで確認する。caseごとの観測内容は`tests/moves/README.md`に記載した。

初回matrixはGCCの448実行が成功し、Clangは自己代入警告のため実行前に失敗した。ケースや警告を除かず、[task 4の補修](self-assignment-fix.md)へ戻して修正した。補修commitは`7bfe937ebc1eda8a0d4a8db2346f1bdafebaebcf`。8ファイルを凍結したまま、同じmatrixと負対照を実行して成功した。初回の失敗を896実行とは数えない。

## 実行と同一性

| check | 結果・記録 |
|---|---|
| `pwsh -NoProfile -File tests/moves/run_matrix.ps1` | exit0、GCC/Clang × C99/C11/C17/C23 × O0/O2 × 両profile。各28ケース、32laneで896 actual runs、hosted448/freestanding448 |
| 完全matrixログ | `target/test-logs/moves/20261110T202026219Z-9384/`。case表、環境、command、exit、stdout/stderr、入力/生成C/toolchain hashを保存 |
| `python tests/moves/negative.py --matrix-log <上記directory>` | exit0。`argument_order`の戻り値のみ+1、traceのみ+1を別々にbuild/runして検出。対照を含む5command成功 |
| 負対照の完全ログ | `target/test-logs/moves/negative-20261110T202127756905Z/` |
| cccc 1.8.0 `--no-cache --table` / JSON | exit0、C/Python 3file・5function・parseerror0。harness main認知13/循環15、negative run 2/2。新規fileの前値はN/A、PS/Cytlusは非対応で未計測 |
| 親の完全ログ照合 | `target/move-types/self-assignment-fix/parent-audit.json`で902観測、896実行のcommand・値・marker・stderrをCSVと照合 |
| 補修commitとの同一性 | `target/move-types/task-5.1/resume-audit.json`、exit0。8fileの実bytesを保持し、compiler sourceとbinaryが成功matrixに一致。検証後のspec/task/roadmap記録変更だけを別記 |

環境はWindows、PowerShell 7.6.9、GCC 16.2、Clang 23.1.3、Rust/Cargo 1.99.1。GCC DLL解決のため検証プロセスのPATH先頭へ`C:/msys64/ucrt64/bin`を置いた。ユーザー共通設定は変更していない。厳密警告とC23予約名probeを維持し、freestanding生成Cは別objectとしてcompile後にhostのharness/handlerとlinkした。

matrix summaryのSHA-256は`9dd003fd03e0ff41ab9487bf572923b28c2882cc2d7ad5f7b2ef5c9112b67746`、使用binaryは`10b0360423ccb53f48bf7d69672ea321740e82afd4099b56a8fd3b4d860b7fb0`。関連527入力manifestは`83167f3bab013f8bf6799d5c1ac5d3ff811f799620800d6ca961dcbdfe84035e`。

最終8fileだけの`task-only-final.patch`はSHA-256 `b60106fb4e7ef1d3c0344d007a8cdcdc3b2d8c370e5bce84c3726af121b54694`。元patchは保存時に全体CRLFへ変換されていたため、実bytesに一致するpatchを再採取し、`git -c core.autocrlf=false apply --reverse --check`を通した。元patchと全8fileのhashは履歴として保存しており、source・oracleを変更したものではない。

## Review Verdict
- VERDICT: APPROVED
- TASK: 5.1
- MECHANICAL_RESULTS:
  - Tests: PASS。上記matrix/負対照の完全ログを再利用。親が全896実行の期待stdout・exit・空stderr、48 build/compile/linkの成功を照合した。重複実行はしていない。
  - TBD/TODO grep: CLEAN。8fileのTODO/TBD/FIXME候補なし。
  - Secrets grep: CLEAN。8fileの鍵形式候補なし。
  - Static checks: PASS。原担当のcccc table/JSON・exitと凍結入力を照合。8fileの行末空白なし、patch逆適用成功。
  - Boundary: WITHIN。tests/moves/だけ。必要なcompiler修正は別task4でreview/commit済み。
  - Boundary audit: CLEAN。既存参照runner・shared support・公開ABI・依存を変更していない。C入口はscalarだけ。
  - RED phase: N/A。production挙動を変更しない実行coverage追加。値/trace別変異の負対照でoracleを確認。
- FINDINGS: 必須修正なし。copy fieldやhandleをCへ渡した後の責任、資源解放漏れ、実機freestanding起動はこのmatrixの検証外。
- REMEDIATION: なし。
- SUMMARY: task5.1が要求する所有型の値・順序・停止と全構成の実行証拠を揃えた。

親native actorが8fileの全文と参照runnerとの差分、要件/設計/CSVの期待値を直接読んだ。新規native reviewerと既存reviewerの起動がhost上限で失敗したためmanual fallbackを使用し、fresh contextではない。実装者とは別actorだが作業経緯を共有している。Gemini補助レビューの対象は先行する自己代入修正だけで、本taskの独立レビューとは主張しない。graph世代`2026-11-10T20:34:36Z`ではrunner84行がpartial、その他もmetadata_changed/not_trackedのため実sourceで補った。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: task5.1のmove実行matrix・固定oracle・完全証拠を実装し、必須32laneを通過した。
- EVIDENCE: 元baseline、補修commit、最終8file patch、実行binary、入力hashと上記全ログ。
- GAPS: fresh nativeレビューは未実施。全44AC対応と利用文書はtask5.2、標準14段・開始版との全回帰・feature独立統合レビューはtask6に残る。
- NOTES: 正式承認・FEATURE_GO・merge・releaseは保留。次はtask5.2。
