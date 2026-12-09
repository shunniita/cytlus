# 減算と符号反転の調査

## 次の単位の選定

Geminiの読み取り専用レビューでは、標準 `Option` を利用する残りの整数演算が既存の設計と型規則を使い回せると指摘された。今回はそのうち、同じ差の値域で定義できる減算と符号反転を選んだ。比較した早期伝播構文は `defer` と所有権の早期脱出規則にまたがり、target別の配列長上限はCのABIと対象機器の条件を先に決める必要がある。正式な範囲の承認は保留。

## 差の値域の試作

符号付きの差 `a - b` は、`b > 0` かつ `a < MIN + b`、または `b < 0` かつ `a > MAX + b` のとき値域を超える。符号なしは `a < b` のとき下限を割る。符号反転は同じ型で `0 - a` と考えられる。各符号条件の内側で使う境界の和は値域内にある。

`checked-addition` の検証済みcompilerを使い、境界の検査、既存 `wrapping_*`、標準型で書いた入力をコンパイルした。減算84件と符号反転24件の期待値は数学的な差と型の上下限から計算した。gcc・clang、C99、O0/O2、hosted/freestandingの8構成で全108件が一致し、全実行が終了200。生成Cは停止入口を要求しなかった。

- 入力、数値ごとの期待値、コマンド、生成CとcompilerのSHA-256は `target/checked-subtraction/discovery/receipt.json` と同じディレクトリに記録した。
- 変更前のCLIは新しい2名を未定義関数として診断し、終了1でCの出力は空だった。既存 `checked_add` の生成Cも両profileで保存した。原本、候補のcompilerと入力のSHA-256は `target/checked-subtraction/baseline/manifest.json` にある。

## 再利用する契約

同梱 `std` の出所、標準型の名前解決、実引数の評価順は `checked-addition` に揃える。通常の加算と減算の停止規則、明示的な `wrapping_*` には既存仕様を適用する。[加算の要件](../checked-addition/requirements.md)・[折り返し演算](../explicit-wrapping-operations/requirements.md)
