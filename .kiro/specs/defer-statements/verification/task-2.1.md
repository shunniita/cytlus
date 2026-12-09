# Task 2.1 実行の順序・回数・停止の検証を追加するの完了検証

- STATUS: VERIFIED
- CLAIM: `tests/defer/`に、export関数だけの`defer.cyt`、argvで関数と`i32`の値を選ぶ`harness.c`（hostedの`SIGABRT`を印`CYTLUS_ABORT`とexit 43に変え、外部Cの非復帰用の`c_stop`が印`C_STOP`を出してexit 44）、hosted用の`record.c`、case表`cases.csv`（42件: 正常38、trap 2、stop 2）、`run_matrix.ps1`を置いた。runnerは`tests/array_bounds/run_matrix.ps1`の形（case数の定数、各profileの観測数の照合、stderrが空）で、hostedとfreestanding（`tests/freestanding/handler.c`）を16構成で`-Wall -Wextra -Werror -pedantic-errors`を付けて実行する。
- 要件の対応: 2.2（`same_block`の3つのdeferの逆順）、2.3（`nested_return`の入れ子のblockの`return`で内側から外側）、2.4（`return_value`の戻り値がdeferの変更より前の値）、2.5（`unreached`、`branches`の通らない枝）、2.6（`while_each`・`for_each`の反復ごと、forは更新より前、`return_while`・`return_for`の本体の`return`）、2.7（`late_value`のdefer文の後の変更）、3.1（`trap_after`）、3.2（`trap_deferred`: 先に実行したdeferとdeferの中の失敗より前の出力が残る）、3.3（`stop_after`・`stop_deferred`）、3.4（freestandingのexit 42と印1行）、6.2〜6.5。
- EVIDENCE: `pwsh -NoProfile -File tests/defer/run_matrix.ps1` exit 0、43秒。`PASS defer matrix: hosted 672, freestanding 672`（`target/test-logs/defer/20261108T190932182Z-50512/`、revision `754f827`に未追跡の`tests/defer/`を加えた作業ツリー。各ファイルのSHA256は`input-hashes.json`）。担当agentが`nested_return(2)`・`return_value(1)`・`late_value(0)`・`trap_deferred(2147483647)`・`return_for(2)`の期待値を`defer.cyt`から追って確かめた。
- 負対照: 生成Cから`record(90);`（関数本体の最初のdefer）の19か所を消した版では、`nested_return 2`・`branches 1`・`trap_after 0`の出力から`90`が抜ける（`target/defer-task21/mutation/run.log`）。runnerはstdoutを完全一致で照合するので、deferの抜けを検出できる。
- NOTES（担当agent）: 作成はCodex（pwshの無い環境で、変換とgcc C11 O2の代表8件まで確認）。16構成の実行と負対照は担当agent。
