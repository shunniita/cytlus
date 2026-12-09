# 2.2 生成Cを全32構成で実行する

対象は `89b1cf7`。PowerShell 7.7とMSYS2 UCRTで `pwsh -NoProfile -File tests/checked_addition/run_matrix.ps1` を実行した。gccとclang、C99・C11・C17・C23、O0とO2、hostedとfreestandingの全32構成で15件ずつ成功し、計480観測、終了0。各構成で `i8` と `u8` 各65,536組を独立した整数計算と照合した。原本は `target/test-logs/checked-addition/matrix-20261120T165440981Z-6cbba2061adc4f558a89796ab9b6d923/`。

引数側の除算が停止するケースは、左停止で `31`、右停止で `41;42` を観測した。hostedでは `CYTLUS_ABORT` と終了43、freestandingでは `CYTLUS_TRAP_HANDLER` と終了42を照合した。値域外の和のケースは通常の関数として戻り、`None()` を確認した。

同じ8型の境界検査から副作用と停止の入力を外した `guard_only.cyt` を、同じcompilerで変換した。全32構成で停止ハンドラーをリンクせずにビルドでき、全実行が終了42。両profileの生成Cに停止入口は無い。生成手順 `check_no_trap.py`、実コマンド、生成CとcompilerのSHA-256は `target/checked-addition/task-2.2/`。保存ログはCSVへの480観測、入力・生成物・実行物113件、停止入口を参照しない32構成を `audit.json` で照合した。

## Review Verdict

- VERDICT: APPROVED
- 独立Codexレビューで、固定値とtrace、各実行の終了、実行物のSHA-256、両profileの停止の経路を確認した。修正必須の指摘はなかった。GitHub Actionsと実機bare-metalは未確認。
