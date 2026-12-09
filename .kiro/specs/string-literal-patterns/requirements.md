# 文字列リテラルパターンの要件

## 概要

Cytlusの利用者が決まった文字列を分類するとき、式・文の `match` にリテラルを直接書けるようにする。

```cytlus
fn classify(value: str) -> i32 {
    return match (value) {
        "" => 0,
        "ok" | "ready" => 42,
        _ => 1,
    };
}

fn main() -> i32 { return classify("ready"); }
```

## 適用範囲

- [一般のパターン](../match-patterns/requirements.md) 1.2の直接の `str` の拒否と、2.13・7.2の文字列リテラルパターンの拒否を置き換える。
- [文字列リテラル](../string-literals/requirements.md) のリテラル構文・値・等値規則と、[matchガード](../match-guards/requirements.md) の選択順・所有規則を使用する。
- 参照を直接照合する観察の対象は従来どおりenum。部分一致、パターンの中での式・正規表現・文字列の分割、Unicode正規化、文字列型そのものの変更は対象外。

## 要件

### Requirement 1: 構文と型

1. When 所有 `match` の対象式が `str` 型である, the Cytlus compiler shall その型を式・文の照合対象として受理する。対象の型は既存の式の規則で決める。
2. When 照合位置が `str` 型のパターンに二重引用符の文字列リテラルを書く, the Cytlus compiler shall 既存のエスケープ、UTF-8、空文字列、値0のバイトを含む文字列を受理する。armの先頭、タプルやenumの内側、候補 `|` の位置で使える。
3. If 文字列リテラルパターンの照合位置が `str` 型でないか、境界制約のない型仮引数である, then the Cytlus compiler shall パターンの位置に診断を出し、Cを出力しない。型仮引数の違反は具体化しない宣言でも診断する。
4. If 文字列リテラルやそのパターンに単独の構文違反がある, then the Cytlus compiler shall 元のソース位置に診断を一件出し、Cを出力しない。構文回復が可能な後続の独立宣言は保持する。

### Requirement 2: 照合と所有

1. When 対象の `str` 値を文字列リテラルパターンと照合する, the Cytlus compiler shall 長さとすべてのバイトが等しい場合にだけ一致させる。値0のバイトも比較し、Unicodeの符号化が異なる文字列は別の値として扱う。
2. When 文字列リテラルを含む `match` を実行する, the Cytlus compiler shall 対象を一度評価し、既存のarm、候補 `|`、ガードの選択順に従う。
3. When 文字列のパターンにガードを付ける, the Cytlus compiler shall ガードを評価した経路の所有状態を、その文字列に一致し得る後続経路だけに引き継ぐ。観察enumでの文字列の照合は元の値を消費しない。

### Requirement 3: 網羅性と到達性

1. When `str` の照合位置を網羅性の判定に使う, the Cytlus compiler shall 文字列リテラル群に現れない値も検査する。これらの値が網羅されるかは、ガードのないarmの束縛・ワイルドカードや、それを含む入れ子のパターンから判定する。
2. If 覆われない値がある, then the Cytlus compiler shall 既存の診断で、覆われない値の反例を示してCを出力しない。文字列の具体値は既存のリテラル構文で表示する。
3. When 文字列リテラルを含むarmまたは候補の到達性を判定する, the Cytlus compiler shall 一致するバイト列を1つの値として扱う。先行する候補やガードなしarmで完全に覆われたものを診断し、既存のガード規則を適用する。

### Requirement 4: 互換性と利用例

1. When この機能で追加した構文・型を使わない既存プログラムを処理する, the Cytlus compiler shall 受理・拒否、生成C、終了値、出力、停止、診断を維持する。変更が許される診断は、照合対象にできる型の一覧に `str` を加える場合に限る。
2. When 有効な文字列リテラルパターンを処理する, the Cytlus compiler shall hostedとfreestandingの両方でコンパイル可能な標準Cを出力する。
3. The Cytlus project shall 文字列の分類、値0のバイトを含む文字列、非網羅で拒否される例を文書に示し、受理例の実行結果と拒否例の診断を検証する。
