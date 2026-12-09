# 外部レビュー後の検証証拠補修

対象実装: `b7467509ad8bf637bbfab5893045675fff8d49b0`。本補修は製品コード・既存テスト・承認済み要件を変更しない。
完全なコマンド、終了コード、stdout/stderr、元ログのSHA-256、再現スクリプトは [evidence-repair.json](evidence-repair.json) に収録する。
`target/` 内の一時成果物を失っても、記録と再現手順はリポジトリに残る。

## 外部指摘の確認結果

- `Precedence` は再開時に存在せず、`git status --short` も空だった。今回の削除操作はない。
- 2.2の元RED/GREENは `target/test-logs/task-2.2-{red,green}-20260918-01/` に存在した。タスク別manifestからの案内が欠けていた。
- 1.2の元RED生ログは未保存。既存manifestが明記する事後negative controlを、当時のTDD証拠へ読み替えない。
- 3.1〜4.2は製品コードを変更しないテスト追加コミットである。各コミットに先行する元REDログは確認できず、今回は事後にテストの検出能力を確かめた。

## 元ログと事後検証の区別

| タスク | 元の記録 | 今回の補修 |
|---|---|---|
| 1.2 | `task-1.2-evidence/manifest.json` は `original_tdd_raw_output_available: false` | 既存の事後検証という分類を維持 |
| 2.1 | `20260918-task-2-1/red-shift-token-test.log` に `Shl` / `Shr` 不在の E0599 | 元ログを同梱。単独の元終了コード記録は収録していない |
| 2.2 | `raw.log` に parser 未対応で対象1テスト失敗、終了コード101。semantic GREEN は160件成功、終了コード0 | 元ログを同梱し、保留量検査だけを無効にする検出能力検査も追加 |
| 3.1 | `1bdfac6` は診断テスト追加。元RED記録なし | 旧実装と保留量検査を欠く実装で失敗、現行実装で成功 |
| 3.2 | `062be01` は生成契約テスト追加。元RED記録なし | 旧実装と左右を逆転する生成器で失敗、現行実装で成功 |
| 4.1 | `a72b81a` は値fixture追加。元RED記録なし | 誤った値を返す生成Cでfixtureが非0終了、元Cは0終了 |
| 4.2 | `e67c006` は停止fixture追加。元RED記録なし | 停止欠落・右先行の生成Cを正常終了またはtimeoutとして拒否、元Cは停止 |

2.2の元REDは「shift構文が未接続」を検出した失敗であり、保留経路の量検査の欠落だけを識別した失敗ではない。
元ログに当時の作業ツリー全体のハッシュはないため、現在の証拠から当時の全編集順序までは証明しない。
今回の隔離コピーでは後者を直接検査する。

`tasks.md` 冒頭の「各挙動変更では実際のRED→GREENを記録」に対して、1.2などの元証拠不足は履歴上の不足として残る。
事後検証で当時の手順を実施済みに書き換えたり、承認済みの計画を緩めたりしない。
製品コードを変更しない3.1〜4.2についても、元REDを後付けしたという主張はしない。

## 事後negative controlの実測

全て `negative_control: true`、`not_original_tdd_run: true` として保存する。
製品の作業ツリーへ変異を適用せず、`git archive` から作った隔離コピーまたは生成Cだけを変える。

### 型検査と生成契約

1. `55ad1dc` の実装へ、現行の `tests/type_diagnostics.rs` と `tests/arithmetic_checks.rs` だけをコピーする。
   `pending_shift_counts_default_to_i32_before_range_diagnosis` と `shift_call_operands_are_lowered_left_to_right_exactly_once` は
   各1テストが構文未対応を理由に失敗（101）し、現行実装では各1件成功（0）した。0件実行やビルド失敗をREDに数えていない。
2. 現行版の隔離コピーで、`finalize` の保留群にある `report_shift_count` 条件の前へ `false &&` を挿入する。
   2.2の `an_unannotated_constant_shift_count_is_checked_after_defaulting_to_i32` は診断が0件となって失敗し、
   3.1の上記テストも失敗した（各101）。元のファイルへ戻すと各1件成功（0）。
3. 同じ隔離コピーで、生成器の `{temp} = {lhs}, {helper}({temp}, {rhs})` を
   `{temp} = {rhs}, {helper}({lhs}, {temp})` に変える。
   3.2の上記テストは生成return文の完全一致で失敗（101）。復元後は1件成功（0）。

変異の正確な置換文字列はJSONの `controls[].mutations`、実行引数は各 `records[].command` に収録する。

### 値、停止、評価順序

現行 `cyanc` で65〜73をCへ変換し、元Cと変異CをローカルGCCの `-std=c11 -O0` でコンパイルした。
全てコンパイル成功。実行開始失敗やコンパイル失敗はfixtureの検出成功に含めない。

| fixture | 変異 | 実測結果 |
|---|---|---|
| 65 | 左shift量を0へ固定 | 値の比較が失敗しexit 1。元Cは0 |
| 66 | 負数の算術右shiftを `lhs / 2` へ置換 | 負数の丸め比較が失敗しexit 1。元Cは0 |
| 67〜70、73 | 量の失敗時にtrapせず0を返す | mainが0で正常終了し、trap期待に反する。元Cは異常終了 |
| 71、72 | 量の失敗時にtrapせず0を返す | spinへ進んで5秒timeout。元Cは異常終了 |
| 71、72 | `boom()` より前に `spin()` を評価する | 5秒timeout。元Cは異常終了 |

この事後C検査は専用の記録スクリプトで実行した。既存E2E runnerを変異版で再実行したという意味ではない。
既存 `tests/e2e/run_e2e.ps1` はtimeoutを先にFAILとし、trap期待のexit 0もFAILとするため、上の観測はその判定で不合格になる。
元CのWindows終了コード `3221226505` は符号付き表記では `-1073740791`。コード値そのものを移植可能な契約にはしない。

## 再現と完了の範囲

新しいcheckoutを `b746750` に合わせ、JSONの `reproduction_scripts` の各 `content` を `path` の位置へ保存する。
リポジトリ直下から `python target/integer-shift-implementation/review-evidence-repair.py`、続いて
`python target/integer-shift-implementation/review-focused-controls.py` を実行する。Python、Rust、GCCを使うWindows向けの補助検証である。
出力先が既存ならスクリプトは停止する。既存証拠を上書きしない。

本補修は手順と証拠のレビューへの対応であり、task 5.2のUbuntu 24.04 / GCC 14 / Clang 18による8構成CIの代替ではない。
以下の未完了表示は、本補修を記録した `b746750` 時点の状態である。その後、5.2は
[指定8構成の検証証拠](task-5.2.md)を揃えて完了し、feature全体も
[統合検証](../implementation-validation.md)でGOとなった。省略した元TDD証拠は、GO後も履歴上の不足として明示する。

## 独立レビュー・完了確認

- VERDICT: APPROVED（今回の証拠補修のみ）
- STATUS: VERIFIED
- CLAIM_TYPE: FIX
- CLAIM: 元REDの所在と不足を調査し、事後検証の結果を区別して永続的に記録した。
- EVIDENCE: 独立レビュアーがJSON収録127件の元bytesのSHA-256と復号本文を照合し、不一致0。対象テストの失敗理由、復元後の成功、生成Cの正常復帰・異常終了・timeoutを確認した。
- GAPS: `b746750` 時点では、当時のTDD順序が部分的に未証明であり、指定環境のCI証拠とfeature GOも未完了だった。後二者は上記の後続記録で完了し、TDD順序の不足だけが残る。
- REMEDIATION: 本補修への必須追加修正なし。
