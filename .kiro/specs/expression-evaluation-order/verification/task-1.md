# Task 1 検証記録

- Baseline: `9ca45213a1fe027b0da8fbc4a361ea48b37595e2`、clean
- 独立レビュー: APPROVED
- 完了証拠: VERIFIED / TASK
- 対象: 固定oracleと実生成Cによる順序検証基盤。feature全体の完成ではない

## 実測

- `test_order.ps1` の契約30件: exit 0
- gcc/clang × C11 × O0/O2、各4ケース×計測/原本の計32観測: 成功
- 独立レビューの追加UnitOnly契約25件: exit 0
- 元の生成Cへの変更が入口trace挿入だけであること、source/oracle/runner/helper/生成C/binaryとcaptured streamのhashを照合
- 起動失敗、値/traceの不一致、空oracle、入口の欠落/重複、単独のtimeoutを拒否

## 証拠の所在

`target/test-logs/evaluation-order/task1-green-final/`、`task1-gcc-c11-O0/`、`task1-clang-c11-O0/`、`task1-clang-c11-O2/`、`task1-review-targeted/`。各commandの完全stdout/stderrと終了コードを保持する。task-only差分と最終hashは `target/task-evidence/task-1/`。

REDでは空traceのtimeoutを初期比較器が受理し、`bare timeout was accepted`・exit 1を実測した。当時のstdout/stderr/exitは保存済み。commandと初期sourceは実行記録から事後復元したものと区別し、当時のsource hashを採取済みとは主張しない。以降はcommandとsource断面を実行時に保存する。

## 対象外

全EO fixture、全16構成、標準入口/CI統合、コンパイラ実装、feature検証は後続task。
