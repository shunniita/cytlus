# 文字列リテラルパターン

固定の `str` を分類するCytlusの利用者は、現在は複数の等値比較やガードを並べている。式・文の `match` に文字列リテラルを直接書けるようにする。

### Boundary Candidates

- 文字列リテラルの構文と照合位置の型を確認する。
- 文字列の値の等しさを、候補・armの選択、網羅性と所有経路に反映する。
- 評価済みの値を既存の文字列等値比較と同じ値の規則で照合する。

### 適用範囲

直接の `str` と、既存のタプル・enum内の `str` 位置を扱う。パターンに書けるのは既存の形式の文字列リテラル。文字列の部分照合、正規表現、文字単位の分割、Unicode正規化、照合対象の型の推論、観察 `match` の対象型追加は含めない。

### 関連仕様

[文字列リテラル](../string-literals/requirements.md)、[一般のパターン](../match-patterns/requirements.md)、[matchガード](../match-guards/requirements.md)、[整数の範囲パターン](../integer-range-patterns/requirements.md)。
