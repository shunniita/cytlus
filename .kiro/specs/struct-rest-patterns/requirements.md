# 構造体の残りフィールドを省略するパターンの要件案

構造体の一部だけを使って照合するとき、残りのフィールドを `..` でまとめて省略する。

```cytlus
struct Reading { value: i32, valid: bool, channel: i32 }

fn score(reading: Reading) -> i32 {
    return match (reading) {
        Reading { valid: true, value: n, .. } => n,
        Reading { .. } => 0,
    };
}

fn main() -> i32 {
    return score(Reading { value: 42, valid: true, channel: 1 });
}
```

## 適用範囲

[構造体パターン](../struct-patterns/requirements.md) の全フィールド指定に、構造体パターン末尾の `..` を例外として加える。配列、タプル、enumのpayloadでの要素省略、残りの値の名前束縛、構造体の生成式、`let` と仮引数のパターンは対象外。

## 要件

### Requirement 1: 構文と診断

1. When 構造体パターンのフィールドの後に `..` を一度書く, the Cytlus compiler shall 未指定のフィールドをすべて省略できるようにする。`Type { .. }`、`..` の直後の末尾カンマ、空構造体での `..` も受理する。
2. If `..` を複数回書くか、その後にフィールドを書く場合, then the Cytlus compiler shall 違反箇所に構文診断を一件出してC出力を止める。構文上回復できる後続宣言を保持する。
3. When `..` を含む構造体パターンを型検査する, the Cytlus compiler shall 既存の型名とフィールド名の解決、重複、指定した値の型を検査する。`..` がないときの必須フィールドの診断を維持する。

### Requirement 2: 照合と所有

1. When 省略フィールドを含むパターンを照合する, the Cytlus compiler shall 省略した全フィールドに明示的に `_` を書いた場合と同じ照合結果、対象の単回評価、候補順、束縛、ガード順を保つ。
2. When 網羅性・到達性とガード後の所有領域を判定する, the Cytlus compiler shall 省略フィールドを無条件に一致するフィールドとして扱う。省略と明示的な `_` が表す同一条件の重複を既存規則で診断する。
3. When 所有または観察の構造体パターンでフィールドを省略する, the Cytlus compiler shall 省略フィールドから値を束縛せず、対象を消費するかどうか、観察時に明示的に束縛できる型、ガードから使える束縛を既存規則どおり扱う。

### Requirement 3: 互換性と利用例

1. When 新構文を使わない入力を処理する, the Cytlus compiler shall 受理・拒否、診断、生成Cと実行結果を維持する。構造体パターンの中にある新構文を従来拒否していた診断には適用しない。
2. When 有効な省略パターンからCを生成する, the Cytlus compiler shall hosted・freestandingで既存の標準Cの制約を満たす。
3. The Cytlus project shall 複数フィールドの省略を使う受理例と、`..` の後ろにフィールドを書いた拒否例を文書に示して検証する。
