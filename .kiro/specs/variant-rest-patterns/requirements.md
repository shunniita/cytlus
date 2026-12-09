# enumペイロードの位置を省略するパターンの要件

```cytlus
enum Packet { Data(i32, bool, i32), Empty }

fn main() -> i32 {
    let packet = Packet::Data(1, true, 42);
    return match (packet) {
        Packet::Data(1, .., last) => last,
        _ => 0,
    };
}
```

## 適用範囲

[一般のパターン](../match-patterns/requirements.md)の位置指定variantに `..` を加える。既存のvariant名の解決、型制約、汎用enum、観察と所有matchの規則に従う。対象はmatchにおけるペイロード位置の省略。enumの宣言と構築式、名前付きペイロード、残りを値として束縛する構文、変数宣言と仮引数のパターンは対象外。

## 要件

### Requirement 1: 構文と型

1. When variantパターンの括弧内に単独の `..` を書く, the Cytlus compiler shall 先頭・中間・末尾のいずれか一箇所に許す。全省略、末尾カンマ、入れ子、`|` の候補にも許す。整数範囲パターンは従来どおり区別する。
2. When `..` を含むvariantパターンを型検査する, the Cytlus compiler shall そのvariantのペイロードの先頭から `..` の前の子を、末尾から後ろの子を対応させる。省略数は0個以上で、引数なしvariantの `Variant(..)` は `Variant()` と同じ意味を持つ。各子は照合位置の実際の型で検査する。
3. If 明示した子がvariantのペイロード数を超える, then the Cytlus compiler shall variant名の位置で最大数と明示数を示して診断し、子の型診断を重ねず、Cを出力しない。
4. If 同じvariantパターンに二つ目の単独の `..` がある, then the Cytlus compiler shall 二つ目の位置で一件診断し、Cを出力しない。回復可能な後続宣言を保持する。

### Requirement 2: 照合と互換性

1. When variantパターンでペイロード位置を省略する, the Cytlus compiler shall 省略位置を明示的な `_` に置き換えた場合と同じvariantの選択、子の束縛、候補順、ガードによる遷移、到達性、網羅性、所有状態を保つ。
2. When `..` で全ペイロードを省略する, the Cytlus compiler shall そのvariantのすべてのペイロード値に一致させる。他のvariantには一致しない。観察matchでは従来どおり、明示した束縛にcopyの制約を適用する。
3. When 新構文を使わないプログラムを処理する, the Cytlus compiler shall 既存の受理・拒否、診断、生成C、実行結果を維持する。構文の受理範囲の拡張に伴い、variantの括弧内で単独の `..` を拒否していた診断は適用対象から外す。
4. When 対応ターゲットで実行できるサイズのプログラムからCを生成する, the Cytlus compiler shall hostedとfreestandingの厳格C99で例をコンパイルして実行できるようにする。
5. The Cytlus project shall 先頭と末尾を照合する例、全省略の例、二つ目の `..` を拒否する例を文書で示し、受理例の実行結果と拒否例の診断を検証する。
