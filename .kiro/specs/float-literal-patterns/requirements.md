# 浮動小数点リテラルパターンの要件

式・文の `match` で `f32`・`f64` を照合できるようにする。パターンには既存の浮動小数点リテラルを使い、比較は既存の `==` と同じ規則に従う。

```cytlus
fn classify(value: f32) -> i32 {
    return match (value) {
        0.0 => 0,
        1.5 | -1.5 => 42,
        _ => 1,
    };
}

fn main() -> i32 { return classify(-1.5f32); }
```

## 適用範囲

- [一般のパターン](../match-patterns/requirements.md) の浮動小数点の対象値・リテラルパターンの拒否を置き換える。観察の対象型はenumに限る。
- [型検査](../core-type-checking-and-inference/requirements.md) のリテラルの型と値域と、[浮動小数点仕様](../c-target-fidelity/requirements.md) のゼロ・NaN・比較の規則を使用する。
- 部分的な精度での近似照合、範囲、任意の式、ビット列での照合、NaNや無限大専用のパターン構文は対象外。

## 要件

### Requirement 1: 構文と型

1. When 所有の `match` の対象が `f32` または `f64` である, the Cytlus compiler shall 式・文のどちらでも対象を受理する。対象を既存の規則で型付けする。
2. When 浮動小数点の照合位置にリテラルパターンを書く, the Cytlus compiler shall 既存のリテラル表記と先頭の負号を受理する。入れ子と候補 `|` の位置でも使用できる。
3. If リテラルの型・接尾辞・値域が照合位置に合わない, then the Cytlus compiler shall 該当箇所を診断し、Cを出力しない。接尾辞のないリテラルは照合位置の型で解釈する。
4. If 構文違反や型の違反が1件ある, then the Cytlus compiler shall 該当するソース位置に診断を1件出し、構文エラーから回復できる後続宣言を保持する。

### Requirement 2: 照合・網羅性・所有

1. When 浮動小数点リテラルパターンと値を照合する, the Cytlus compiler shall リテラルを照合位置の型に丸め、既存の `==` と同じ結果を返す。正負のゼロは一致し、NaNと無限大は有限値リテラルに一致しない。
2. When 到達性を判定する, the Cytlus compiler shall 丸め後に同じ値になるリテラルと正負のゼロを同一の照合値として扱う。同じarm内で優先される候補か、先行するガードなしarmで完全に覆われた候補を診断する。
3. When 網羅性を判定する, the Cytlus compiler shall リテラルで表せない値も対象とする。網羅していないときは既存の構造化診断で、覆われない値またはパターンを示す。
4. When 浮動小数点リテラルを含む `match` を実行する, the Cytlus compiler shall 対象を一度評価し、既存の候補・arm・ガードの順序に従う。所有検査でも同じ値の規則を使い、ガード評価経路の状態を値が重なる後続経路にだけ引き継ぐ。

### Requirement 3: 互換性と利用例

1. When 追加したパターンや照合対象を使わない既存のプログラムを処理する, the Cytlus compiler shall 従来の受理・拒否、生成C、実行結果、診断を維持する。対応する照合対象の型一覧を列挙する診断には `f32`・`f64` を加えられる。
2. When 有効なパターンのCを生成する, the Cytlus compiler shall 対応ターゲットのhostedとfreestandingで既存の浮動小数点の比較規則を満たす。
3. The Cytlus project shall 浮動小数点パターンの分類例、ゼロまたは丸め後の重複で拒否する例を文書で示し、実行結果と診断を検証する。
