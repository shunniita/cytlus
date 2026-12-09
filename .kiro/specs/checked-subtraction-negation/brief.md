# オーバーフローを値で扱う減算と符号反転

整数の差や符号を反転した値が型の範囲を超えるとき、呼び出し元で失敗を扱えるようにする。既存の `checked_add` と同じ使い方で、`checked_sub(a, b)` と `checked_neg(a)` の結果を標準 `std.Option<T>` として受け取る。

減算の対象は8つの固定幅整数型。符号反転は4つの符号付き整数型を対象とする。差または符号反転した値がその型に収まれば `Some(value)`、収まらなければ `None()` を返す。呼び出すファイルから同梱 `std` を直接importする。

この単位では減算と符号反転を扱う。乗算の移植可能な範囲検査、除算・剰余のゼロ除数の扱い、shiftとsaturating演算は個別の要件を決める。

## 開始点

- `feat/checked-addition` の `bd24f7b` は標準14段、専用32構成と独立統合レビューを完了した。[検証記録](../checked-addition/verification/task-3.3.md)
- 技術レビュー後の工程進行は既存の委任に従い、仕様と実装の正式承認は保留する。[工程進行の委任](../tagged-unions/workflow-delegation.md)
