# 構造体パターンの要件

構造体のフィールド名を使って値を照合し、同じarmで必要な値を束縛する。

```cytlus
struct Reading { value: i32, valid: bool }

fn score(reading: Reading) -> i32 {
    return match (reading) {
        Reading { valid: true, value: n } => n,
        Reading { valid: false, value: _ } => 0,
    };
}

fn main() -> i32 {
    return score(Reading { value: 42, valid: true });
}
```

## 適用範囲

[一般のパターン](../match-patterns/requirements.md) の構造体パターンと直接の所有対象の拒否を置き換える。既存のフィールド照合、[ガード](../match-guards/requirements.md)、[汎用関数](../generic-functions/requirements.md) の規則を引き継ぐ。フィールド名だけの束縛省略、`..` による省略、配列パターン、`let` と仮引数のパターンは対象外。

## 要件

### Requirement 1: 構文と型

1. When 所有の `match` の対象が構造体である, the Cytlus compiler shall 式・文のどちらでも対象を受理する。観察の対象は従来どおりenumに限る。
2. When `Type { field: pattern, ... }` を書く, the Cytlus compiler shall 名前でフィールドを対応づけ、宣言順と異なる記述順と末尾のカンマを許す。空構造体は `Type {}` で照合する。構造体パターンは既存の `|` の候補と入れ子の位置で使える。
3. When 構造体パターンの名前を解決する, the Cytlus compiler shall 現在のモジュールの型名または直接importしたモジュールの公開型名を使う。型引数を書かず、名前が指す宣言と照合位置の構造体が一致した場合に、その位置の型引数で各フィールドのパターンを型検査する。
4. If フィールド名の重複、不明なフィールド、必須フィールドの欠落、型名やフィールドのパターンの不一致がある, then the Cytlus compiler shall 原因の位置を診断し、Cを出力しない。未指定フィールドは型名の位置で一件にまとめて示す。
5. If 構造体パターンに単一の構文違反がある, then the Cytlus compiler shall 原因の位置を一件診断し、回復可能な後続宣言を保持する。

### Requirement 2: 照合・網羅性と所有

1. When 構造体パターンを照合する, the Cytlus compiler shall 対応する全フィールドが一致する場合にだけ一致とする。対象の単回評価、armと `|` の候補順、偽ガード後の次armへの進行は既存規則に従う。
2. When 網羅性と到達性を判定する, the Cytlus compiler shall フィールドの組み合わせを考慮し、記述順の違う同一条件も同じ範囲として扱う。網羅していない場合は、型名が見える範囲ではフィールド名付きの覆われない例を示す。ガード付きarmは網羅性に加えない。
3. When 所有の `match` で構造体または構造体を含む値を照合する, the Cytlus compiler shall 既存のcopy・moveの規則で対象全体と選択されたフィールド束縛を扱う。ガードから使える束縛はcopy型に限り、ガードが偽の場合もガードの副作用と、条件が重なる後続経路での所有状態を保持する。
4. When 観察 `match` のenumの中に構造体パターンを書く, the Cytlus compiler shall 構造体を消費せず子パターンを照合し、copy型の値だけを束縛できるようにする。

### Requirement 3: 互換性と利用例

1. When 新しいパターンや所有対象を使わないプログラムを処理する, the Cytlus compiler shall 従来の受理・拒否、生成C、実行結果、診断を維持する。所有の `match` の対象型一覧と、新たに型検査される構造体パターンの診断は更新できる。
2. When 有効な構造体パターンからCを生成する, the Cytlus compiler shall hosted・freestandingの両方で既存の標準Cの制約を満たす。
3. The Cytlus project shall フィールド名で分類する受理例とフィールド指定を理由に拒否される例を文書に示し、実行結果と診断を検証する。
