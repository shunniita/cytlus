# 文字列リテラルパターンの調査

基点は `8de05047bf356c8db637646ec1d856abb51d86a5` と、同じ作業ツリーにある一般パターン、ガード、整数範囲パターンの検証済み差分。後続仕様として進める根拠は [工程進行の記録](../match-patterns/workflow-delegation.md)。

## 既存の経路

- [文字列のC生成](../../../src/codegen/strings.rs) はバイトをCのリテラルへ変換し、比較ヘルパーは長さを比較してから `unsigned char` の各要素を比較する。新しい比較やライブラリは不要。
- [照合対象の型検査](../../../src/semantic/tagged_unions.rs) は所有と観察を分けている。[網羅性判定](../../../src/semantic/patterns/coverage.rs) の行列は点の構築子と既定行に分けており、文字列の値は既存の点の経路へ加えられる。ガードの領域交差もこの表現を使う。
- [パターン条件](../../../src/codegen/tagged_unions.rs) は最終armの網羅性と候補の全域化を利用して条件を省く。 [ヘルパー出力](../../../src/codegen.rs) で型検査済みリテラルの個数だけを見ると、生成Cの未使用関数警告を起こし得る。条件や束縛値の描画時に使用を確定し、既存の出力位置にヘルパーを置く。

コードグラフのcheckoutと索引世代を確認した。変更ありと報告された範囲、および索引から除かれていた網羅性診断は実ソースを確認した。

## 開始版

`cargo build --locked --offline --bin cytlusc` の終了コード0を確認し、開始版のコンパイラと差分を `target/test-logs/string-literal-patterns/` に保存した。普通の文字列式、整数範囲、範囲外の端点診断について、両プロファイルで計14件を保存した。開始版との再比較と、生成Cに差を与える対照確認は成功した。

開始版のSHA-256はコンパイラが `1a6fc124965af82c5ba0e4f60bf2a7244a27f48c4590b352942568425aee4fb8`、作業ツリー差分が `4ddd27140aa61db776d55ea1e0f238a30a258956f94310e41b8426c2c4978600`。保存したコンパイラを比較対象とし、以下はいずれも終了コード0だった。

```powershell
$logs = 'target/test-logs/string-literal-patterns'
$prior = 'target/wt-mp-base/target/debug/cytlusc.exe'
$compiler = "$logs/baseline-cytlusc.exe"
python -X utf8 -B tests/match_patterns/compat.py . $prior $compiler target/test-logs/match-patterns "$logs/prior-compat"
python -B tests/match_guards/compat.py $compiler
python -B target/test-logs/integer-range-patterns/guard-compat.py $compiler
python -B "$logs/compat.py" $compiler
```
