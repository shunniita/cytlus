# 剰余の失敗を値で扱う演算

同じ固定幅整数型の2値を `checked_rem(a, b)` に渡し、標準 `std.Option<T>` で剰余を受け取る。剰余は被除数と0方向に丸めた商から求める。除数0、または符号付き最小値を `-1` で割って商を表現できない場合は `None()` になる。同梱 `std` の直接import、型決定、引数の評価には既存の検査付き演算と同じ規則を使う。

この範囲を仮選定した。通常の `%`、`wrapping_rem`、既存の検査付き演算の契約は維持する。[除算の要件](../checked-division/requirements.md)・[工程進行の委任](../tagged-unions/workflow-delegation.md)

開始版は `e586154`。[除算の統合検証](../checked-division/verification/task-3.3.md)
