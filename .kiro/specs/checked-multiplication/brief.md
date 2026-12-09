# オーバーフローを値で扱う乗算

同じ型の整数2値を `checked_mul(a, b)` へ渡し、積がその型に収まれば標準 `std.Option<T>` の `Some(value)`、収まらなければ `None()` を受け取る。8つの固定幅整数型を扱い、呼び出すファイルから同梱 `std` を直接importする。

既に技術検証を終えた `checked_add`、`checked_sub`、`checked_neg` と、名前解決・型決定・値の評価を共有する。除算、剰余、shift、saturating演算の規則は別の作業単位で扱う。

## 開始点

開始版は `8a07a5b`。

- [減算・符号反転の要件](../checked-subtraction-negation/requirements.md)・[既存経路の統合検証](../checked-subtraction-negation/verification/task-3.3.md)
- [標準型の契約](../standard-option-result/requirements.md)・[工程進行の委任](../tagged-unions/workflow-delegation.md)

この範囲の選定は仮決定である。要件、設計、実装を段階ごとに確認し、人による正式承認は保留する。
