# 浮動小数点リテラルパターン

Cytlusで浮動小数点の特定値を分類するときは、現在は等値比較を使った条件式やガードを書く。整数や文字列と同様に、式・文の `match` で浮動小数点リテラルを直接使えるようにする。

### Boundary Candidates

- パターンの構文と照合位置の型、既存のリテラルとしての丸め。
- 丸め後の数値による到達性・網羅性とガード中の所有解析。
- 評価済みの対象との等値比較と、既存ターゲットでの実行検証。

### 適用範囲

値として受け取る `f32`・`f64` と、既存のタプル・enum内の浮動小数点の位置を扱う。有限値のリテラルと既存の負号付き表記を使う。浮動小数点の範囲、近似一致、ビット列での照合、NaNや無限大を表すパターン用の構文は対象外。

### 既存仕様との接続

[一般のパターン](../match-patterns/requirements.md)、[ガード](../match-guards/requirements.md)、[浮動小数点の比較](../c-target-fidelity/requirements.md)、[数値リテラル](../numeric-literal-and-terminal-fidelity/requirements.md)。
