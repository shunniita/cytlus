# オーバーフローを値として扱う加算

整数を加算して範囲を超えたとき、Cytlusの通常の`+`は停止し、`wrapping_add`は値を折り返す。失敗を呼び出し元で処理したいときは、利用者が型の最小値と最大値を使って範囲を調べてから加算している。整数型ごとの検査を書かずに、`checked_add(a, b)`の結果を標準の`std.Option<T>`と`match`で扱えるようにする。

## 前提と選んだ範囲

同梱`std`を参照する通常関数で、符号の有無と4種類の幅を持つ8つの整数型の加算を提供する。数学的な和がその型に収まれば`Some(sum)`、収まらなければ`None()`を返す。減算、乗算、除算、剰余、符号反転、shift、`saturating_*`は後続に残す。既存の`+`と`wrapping_add`の選択は維持する。

標準型の導入前は`checked_add`が未定義だった。開始版 `30f70cd` の`cytlusc`にも、同梱`std`をimportした上でこの呼び出しを拒否することを確認した。同じバイナリで、8型の範囲を検査して`std.Option`を返す利用者関数をコンパイルできた。生成CをgccとclangのC99 `-O2` で実行し、正常値・最大値・最小値・範囲超過を含む固定36件が通った。これは既存の型と演算で意味を実現できることの確認である。入力とコマンドは `target/checked-addition/discovery/` にある。

`checked_add`から標準型を参照するには、呼び出すファイル自身が`import std;`を宣言する。同名のローカル`std.cyt`を優先する標準型の規則を保ち、その場合は呼び出しを診断する。独自の`Option`と標準型の同一性を混ぜない。

## 依存する仕様

- [標準OptionとResult](../standard-option-result/requirements.md)は標準型の型同一性、可視性、ローカル優先を定める。
- [整数演算](../checked-integer-arithmetic/requirements.md)と[折り返し演算](../explicit-wrapping-operations/requirements.md)は既存の整数型、診断、通常の`+`と`wrapping_*`の意味を定める。
- [評価順序](../expression-evaluation-order/requirements.md)は実引数の評価順と、評価中に停止する場合の規則を定める。
- 工程ごとの独立レビューと仮の進行は[既存の委任記録](../tagged-unions/workflow-delegation.md)に従う。人による正式承認は後続の判断とする。
