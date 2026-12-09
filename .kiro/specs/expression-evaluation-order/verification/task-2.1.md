# Task 2.1 検証記録

- Baseline: `3f2636761596b09225348fff5698ca5ac90915f4`、clean
- 独立レビュー: APPROVED
- 完了証拠: VERIFIED / TASK
- 対象: 必要型の候補と共有契約。感受性判定・完成計画・Codegen公開は後続2.2

## 実測

- cargo test: 818件成功、新規9件。失敗/ignoreなし
- snapshot: 86件成功、期待C更新なし
- fmt、clippy全target -D warnings、diff check: exit 0
- source snapshot各247ファイルを現行入力と照合。task-only patchと4ファイルhashも一致

ログ: 同一workspaceの `cyan-evaluation-baselines/task21-{cargo-03,snapshot-04,fmt-05,clippy-06,diff-07}/`。各command/result、完全stdout/stderr、当時source/hashを保持する。

REDはN/A（挙動維持のmetadata接続）。初回2件の試験失敗は、新規テストの曖昧なsubstringによるspan期待値の誤りであり、その算出だけを修正した。欠けていたproduction挙動のREDとは扱わない。

## 確認した契約

TempKeyのowner/role/ordinal、比較operand型とbool結果の区別、PendingFloatの最終FloatPlan参照、scalar/struct/array引数、記述順aggregate、添字の基底/添字/結果型、非配列代入。全式型表とscope再解決を追加せず、診断・生成C・既存array/call-result計画を維持する。
