# 浮動小数点リテラルパターンの調査

基点は `8de05047bf356c8db637646ec1d856abb51d86a5` と、その上の一般パターン・ガード・整数範囲・文字列リテラルの検証済み差分。

- [型検査](../../../src/semantic/typing.rs) には十進の桁列を有限最大値と照合する処理がある。型への丸めとは別に再利用することで、最大値と同じ値に丸まっても、元の綴りが有限最大値を超える入力を拒否できる。
- [C出力](../../../src/codegen/floats.rs) は丸め済みビット列を16進定数へ変換している。既存の負号は式の外側で生成するため、パターン用の負の定数も既存式の出力を変えずに作る必要がある。
- [パターン行列](../../../src/semantic/patterns/coverage.rs) はリテラルの構築子と既定行を別に持つ。浮動小数点の等値は正負のゼロだけビット列の違いを同一視する。NaNを有限リテラルから到達できない値として、欠けた既定行の反例に使える。

索引のcheckoutと世代を確認し、変更ありのパスと索引外の診断ファイルは実ソースで照合した。既存の等値比較では符号の異なるゼロと `f32` への丸めで同値となる二つのリテラルを、GCCとClangの厳格C99、両プロファイルで確認した。結果は `target/test-logs/float-literal-patterns/equality-probe/`。

## 開始版の互換性

`cargo build --locked --offline --bin cytlusc` で開始版をビルドした。保存したコンパイラのSHA-256は `b1b403603d79efcf818fd45e591808a12fc21af0d6b60e7d065b9c2044cfcc29`、先行変更を含む作業ツリー差分は `7a6ffd87a556935ce9b41492bc6843f44ef7e581ac447219e56d67693e28d09a`。

開始版との互換比較は一般パターン608件、ガードなし48件、ガードあり14件、通常の文字列式と整数範囲14件が終了0。通常の浮動小数点式と値域診断についても、両プロファイルの8件が一致し、生成Cを改変した対照を検出した。結果、観測のハッシュ、比較スクリプトを `target/test-logs/float-literal-patterns/` に保存した。

```powershell
$logs = 'target/test-logs/float-literal-patterns'
$prior = 'target/wt-mp-base/target/debug/cytlusc.exe'
$compiler = "$logs/baseline-cytlusc.exe"
python -X utf8 -B tests/match_patterns/compat.py . $prior $compiler target/test-logs/match-patterns "$logs/prior-compat"
python -B tests/match_guards/compat.py $compiler
python -B target/test-logs/integer-range-patterns/guard-compat.py $compiler
python -B target/test-logs/string-literal-patterns/compat.py $compiler
python -B "$logs/float-compat.py" $compiler "$logs/baseline-observations"
```
