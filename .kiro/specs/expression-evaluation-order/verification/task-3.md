# Task 3 検証記録

- Baseline: `8a8cdf1b39147bfbb84ad525ac5e03ce9db626ba`、clean
- 独立レビュー: APPROVED
- 完了証拠: VERIFIED / TASK
- 対象ファイル: `src/cnames.rs`

## 実測

- names試験54件、cargo全850件、snapshot86件が成功
- fmt、clippy全target -D warnings、diff check: exit 0
- RED: OperandValueの名前がない実際のpanic（exit101）を保存し、実装後GREEN
- 同一spanの複数role/型、70同時slot、完全式内分離/完全式間共有、関数所有、重複key、63文字と衝突回避を確認

完全ログ・command・source snapshotは同一workspaceの `cyan-evaluation-baselines/task3-{red-01,focused-11,cargo-12,snapshot-13,fmt-14,clippy-15,diff-16}/`。差分とhashは `target/task-evidence/task-3/`。独立レビューで現行sourceと一致を確認した。

## 後続接続

`temp_for(TempKey)` と `evaluation_temps_of(function)` を追加。`temps_of` はLegacy宣言のまま。追加poolはLegacyとは別に、型・Value/PlacePointerごとの完全式内最大要求数を上限として再利用する。生成器未接続のため追加declはまだCへ出さず、snapshotは不変。

生成器接続・全C行列・feature完了は後続task。
