# タプルの位置を省略するパターンの要件案

```cytlus
fn main() -> i32 {
    return match ((true, 0, 42)) {
        (true, .., value) => value,
        _ => 1,
    };
}
```

## 適用範囲

[タプル値](../tuple-values/requirements.md) と [一般のパターン](../match-patterns/requirements.md) のタプルパターンに `..` を加える。タプルの要素型・最小要素数・候補・所有の既存規則を使う。配列やenumペイロードの直接の省略、残りをまとめた値の束縛、`let` と仮引数のパターンは対象外。

## 要件

### Requirement 1: 構文と型

1. When タプルパターンに `..` を書く, the Cytlus compiler shall 先頭・中間・末尾で一度だけ省略を許す。`(..)` は全位置を省略する。省略がないタプルパターンと同じく末尾のカンマを拒否する。
2. When タプルの位置を省略する, the Cytlus compiler shall `..` の前のパターンを先頭から、後ろのパターンを末尾から割り当てる。明示した数がタプルの要素数以下なら、残りを0個以上省略する。
3. If 照合位置がタプル型でないか、明示した数がタプルの要素数を超える, then the Cytlus compiler shall パターンの位置で診断し、Cを出力しない。個数違いは期待できる最大数と実際の数を示し、子の型違いは位置対応が確定した場合に子の位置で示す。
4. If `..` を複数回書くか、区切りに単一の構文違反がある, then the Cytlus compiler shall 違反位置に一件を診断し、Cを出力しない。回復可能な後続宣言を保持する。

### Requirement 2: 照合・所有と検証

1. When タプルで位置を省略する, the Cytlus compiler shall 同じ位置に明示的な `_` を書いた場合と同じ照合結果・束縛・候補順・ガード順・網羅性と所有判定を返す。観察の起点は既存のenumに限る。
2. When 新構文を使わない入力を処理する, the Cytlus compiler shall 受理・拒否、生成C、実行結果と診断を維持する。タプルパターン内の `..` を従来拒否していた場合は新しい規則で診断する。
3. When タプルの省略パターンからCを生成する, the Cytlus compiler shall 対応ターゲットのhosted・freestandingで既存の標準Cと照合の規則を満たす。
4. The Cytlus project shall 先頭と末尾を照合する実行例、二つ目の `..` を拒否する例を文書に示して検証する。
