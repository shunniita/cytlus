# 固定長配列パターンの要件案

```cytlus
fn select(values: [i32; 2]) -> i32 {
    return match (values) {
        [0, value] => value,
        [value, _] => value,
    };
}

fn main() -> i32 {
    return select([0, 42]);
}
```

## 適用範囲

[一般のパターン](../match-patterns/requirements.md) で見送った固定長配列のパターンと直接の所有対象を扱う。[配列値](../array-value-semantics/requirements.md) のコピー、[配列上限](../target-array-length-limits/requirements.md) の正の長さとサイズ制約、[ガード](../match-guards/requirements.md) の評価順を適用する。要素の省略、残りを取る `..`、スライス、配列の分割束縛宣言は対象外。

## 要件

### Requirement 1: 配列の形と型

1. When 所有の `match` の対象が既存の式の型規則で型付けできる固定長配列値である, the Cytlus compiler shall 式・文で対象を受理する。照合パターンから型を推論する規則は加えず、観察 `match` の起点は既存のenumに限る。
2. When 全要素を `[pattern, ...]` の形で指定する, the Cytlus compiler shall 記述順に各要素を位置へ対応させる。1要素、末尾カンマ、多次元配列、既存の候補や入れ子の位置を扱う。同一候補内の束縛名の重複と、`|` の候補間の名前・型の不一致には既存の束縛規則を適用する。
3. When 固定長配列パターンを型検査する, the Cytlus compiler shall 照合位置の配列型から各要素の型を決める。汎用宣言で既知の配列形状は、その宣言時の型情報で検査する。
4. If 配列パターンと照合位置の型・要素数が合わない, then the Cytlus compiler shall パターンの位置に診断を出してC出力を止める。要素数が違う場合は期待する個数と実際の個数を示す。型と要素数が一致する場合に、子パターンの型違いを該当する子の位置に示す。
5. If パターンに単一の構文違反がある, then the Cytlus compiler shall 原因の位置に診断を一件出してC出力を止め、回復できる後続宣言を保持する。要素のない `[]` は構文違反とする。

### Requirement 2: 照合・網羅性・所有

1. When 配列パターンを照合する, the Cytlus compiler shall 対応する各要素がすべて一致する場合にだけ一致とする。対象を一度評価し、arm、候補、ガードは既存の順序で処理する。
2. When 網羅性と到達性を判定する, the Cytlus compiler shall 要素ごとの条件の組み合わせを使う。覆われない入力またはパターンを診断に示し、ガード付きarmは網羅性に加えない。
3. When 要素を束縛する, the Cytlus compiler shall 位置の値を既存の値のコピー規則で扱う。配列を内包する対象の所有、観察、偽ガード以降の所有領域には既存の `match` の規則を適用する。
4. When 有効な配列型の位置が `_` または束縛だけで照合される, the Cytlus compiler shall 配列が何要素あってもその照合を受理する。配列上限に達する型はCytlus CLIの受理とC出力までを検証する。

### Requirement 3: 互換性と標準C

1. When 新しい配列のパターンや対象を使わないプログラムを処理する, the Cytlus compiler shall 従来の受理、拒否、診断、生成Cおよび実行結果を維持する。所有対象の型一覧を示す診断と、新たに解析される配列パターンの診断は更新できる。
2. When 有効な配列パターンからCを生成する, the Cytlus compiler shall hostedとfreestandingで配列の値としての意味と既存の標準Cの制約を満たす。Cのビルドと実行はターゲット上で表現・実行できるサイズで確認する。
3. The Cytlus project shall 配列を分類する受理例と長さ不一致の拒否例を文書に示し、終了値と診断を検証する。
