# ゼロ除算と商の値域を結果で扱う除算

同じ型の整数2値を `checked_div(a, b)` へ渡し、0方向へ丸めた商を標準 `std.Option<T>` で受け取る。8つの固定幅整数型を扱う。除数が0、または符号付き最小値を `-1` で割る場合は `None()` となる。同梱 `std` の直接import、型決定、引数の評価は既存の検査付き演算と同じ規則を使う。

言語に追加する名前は `checked_div`。通常の `/`、`wrapping_div` と `wrapping_rem` の契約を維持する。[乗算の要件](../checked-multiplication/requirements.md)・[標準型の契約](../standard-option-result/requirements.md)・[工程進行の委任](../tagged-unions/workflow-delegation.md)

この範囲を仮選定した。各工程の独立レビューを経て実装を進め、人による正式承認は保留する。

開始版は `5451c65`。[乗算の統合検証](../checked-multiplication/verification/task-3.3.md)
