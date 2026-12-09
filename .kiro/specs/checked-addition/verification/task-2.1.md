# 2.1 実行ケースと固定の期待値を揃える

開始版は `27e2b4c`。専用matrixはCytlusの整数範囲を根拠に、全8型の境界を56組、実行順・結果破棄・停止・deferを5件検査する。`i8` と `u8` はC側で引数を32ビットへ広げ、数学的な和および8ビットの値域を独立に求める。符号付き・符号なし各65,536組を生成Cの実行で照合する。型ごとの境界と観測を含む15件は `tests/checked_addition/cases.csv` にある。

- 共用runnerを `-Compiler gcc -Standard c99 -Optimization O0 -Profile hosted -Probe -SuiteDirectory ./tests/checked_addition -SuiteName checked-addition -SourceName matrix.cyt -ModuleInputs @() -CaseCount 15` で実行した。15/15観測、終了0。原本は `target/checked-addition/task-2.1/probe/`。
- CSVとrunnerを固定し、入力を隔離したコピーで変更した。i16の和の不一致、左右のtrace逆転、左で停止しない実行だけが検出され、runnerは終了1。原本は `task-2.1/mutation-record/`。
- `cccc 1.8.0 --no-cache tests/checked_addition/driver.c` は3関数、解析エラー0、終了0。認知の最大10、循環の最大6。原本は `task-2.1/cccc.json`。

## Review Verdict

- VERDICT: APPROVED
- 独立Codexレビューで全56組を `BigInteger` の和と値域から再計算し、固定値と一致した。CとのABI、8ビット全組合せ、traceと停止を区別する判定を確認した。修正必須の指摘はなかった。全32構成は2.2で検証する。
