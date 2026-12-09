# 評価順序matrixのtimeoutテスト修正

2026-11-01 JST。対象は`tests/evaluation_order/test_matrix.ps1`。コンパイラや`CapturedCommand`の実装は変更していない。

## 観測した失敗

文書更新HEAD `74b00e699bdd1234a3ff4026925d0dacf9156c4e`の[CI run 41309317595](https://github.com/shunniita/newlang_to_C/actions/runs/41309317595)が、`mid-process timeout or partial stdout lost`で失敗した。
build・fmt・clippy・Rustテストと証拠archiveの検証は成功していた。

保存された実結果は、Started=true、TimedOut=true、ExitCode=-1、DurationMs=1775、stdout/stderrとも空、StartErrorなしだった。
プロセス起動はできていても、PowerShellがfixtureの先頭の出力へ到達したとは限らない。
テストは実行全体の期限を1,500msにしており、出力が始まる前のtimeoutまで「途中出力を失った」と判定していた。

## 修正と再現

timeout用fixtureだけ、出力前に2秒待つようにした。同じ1,500msの期限では実際の契約テストが同じ理由でexit 1になった。
この遅延は、共有runnerでPowerShellの起動が遅い場合に相当する、出力開始前の時間を明示する回帰条件である。

期限は他のPowerShell probeと同じ10,000msへ揃えた。fixtureは出力後に30秒待つため、修正後も実際にtimeoutしなければ成功しない。
TimedOutとstdoutのsentinelに加え、stderrのsentinelも必須にした。完全ログとの一致、失敗の伝播、後続laneの継続も従来の検査を維持する。
10秒を超える極端な起動遅延まで保証する変更ではない。

`pwsh -NoProfile -File tests/evaluation_order/test_matrix.ps1`は、修正後にexit 0、140 PASS・0 FAIL・0 SKIP。
完全な再現コマンド、入力hash、終了値、stdout/stderrは`target/ci-matrix-timeout/{red,green}.json`と同名logへ保存した。
CIの原本archiveも同directoryの`artifact/`、検証して復元した結果は`restored/`にある。
archive SHA256は`ae22260a69c600f494fdd265821e1c02a8b3d5fab4b7941a48af0791398aa495`。

変更はテストfixtureとその期限・検査だけである。PowerShellはcccc未対応のため複雑度は未計測。
独立native reviewerはAPPROVED、必須指摘なし。RED/GREENの入力・stream hash、実際のtimeout結果、実運用側の差分なしを確認した。
審査したtest_matrix.ps1のSHA256は`ceeeb6deaa9ee117955b84c017c125107c699c67d8f0c8dfd7fb2ec49ebdb9a7`。
修正commit `52f3b46087b67baf1ad3955d72662c54daf92e33`はpush済み。
[GitHub CI run 41310301817](https://github.com/shunniita/newlang_to_C/actions/runs/41310301817)は同じHEADで全3jobがsuccessとなった。
問題のmatrix契約検査に加え、後続の評価順序行列・snapshot・算術・E2E・名前安全化検査も通過した。
完全なjob/step情報は`target/ci-matrix-timeout/github-success.json`。この結果はexportの実装・検証を含まない。
