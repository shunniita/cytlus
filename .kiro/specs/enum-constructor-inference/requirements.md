# 列挙型の構築子で型引数を省略する要件

## はじめに

`std.Result` や `std.Option` の値を作るたびに、型引数をすべて書く必要がある。戻り値の型が `std.Result<Frame, FrameError>` と決まっている関数でも、`std.Result::<Frame, FrameError>::Err(...)` と書く。v0.4.0 で書いた2本の試作では21か所あり、すべて `return` の式か、`return match` の枝だった。

本仕様では、型引数付き列挙型の構築子で、期待型から決まる型引数を省略できるようにする。パターンではすでに `std.Result::Ok(x)` と書けるので、作るときと受け取るときの書き方がそろう。

次は実装後に動く例で、終了コードは0になる。現行版は、省略した構築子に「型引数が足りない」という診断を出す。

```cytlus
enum ParseError { Empty, TooLarge(i32) }

fn parse(n: i32) -> std.Result<u8, ParseError> {
    if n == 0 { return std.Result::Err(ParseError::Empty()); }
    if n > 255 { return std.Result::Err(ParseError::TooLarge(n)); }
    return std.Result::Ok(n as u8);
}

fn main() -> i32 {
    let limit: std.Option<u8> = std.Option::Some(9);
    return match (parse(9)) {
        std.Result::Ok(x) => x as i32 - std.unwrap_or(limit, 0) as i32,
        std.Result::Err(_) => 1,
    };
}
```

## 対象範囲

- 順序と背景は[ロードマップのv0.5](../../steering/roadmap.md#v05-試作で見つかった不便の解消)に記録した。
- 「構築子」は、型引数付き列挙型の列挙子に、括弧と0個以上の実引数を付けて値を作る式を指す。`std.Option::None()` も含む。同梱の `std.Option`・`std.Result`、利用者が定義した列挙型、直接importしたモジュールの公開列挙型を同じ規則で扱う。
- 「期待型」は、式を置いた位置から決まる型を指す。期待型のある位置は、配列リテラル `[1, 2]` を受理する位置と同じとする。型注釈のある `let` の初期値、代入の右辺、`return` の式、関数・メソッド・型の関数・トレイト関数・構築子の実引数、構造体のフィールド、配列とタプルの要素、およびこれらの位置に置いた括弧、`if` と `match` の枝、`let ... in` の本体を含む。
- 汎用関数の呼び出しの型引数は、[2026-12-12の決定](../generic-type-argument-inference/requirements.md)のとおり、実引数だけから推論する。本仕様は、その仕様が対象外とした構築子に別の規則を設けるもので、関数の推論規則は変えない。
- 次の機能は対象外とする。
  - 実引数の型や、ほかの枝の型から構築子の型引数を決めること。`let x = std.Option::Some(1);` は拒否を続ける。
  - 型引数の一部だけの省略、`_`、既定の型引数。
  - 型引数付き構造体のリテラル（`Pair { a: 1, b: 2 }`）、汎用関数、トレイト関数での期待型による省略。
  - `Ok(x)` や `None` のように、列挙型の名前や括弧を省くこと。

## 要件

### 要件1 期待型から型引数を決める

**目的**　すでに決まっている型を繰り返さずに、成功・失敗・値なしを短く書けるようにする。

#### 受け入れ条件

1. When 期待型のある位置に型引数を省略した構築子を書き、期待型が同じ列挙型の具体化であるとき, the compiler shall 期待型の型引数を使って受理する。
2. When 実引数を検査するとき, the compiler shall 決まった型引数で置き換えた型を、実引数の期待型にする。`std.Option<u8>` が期待される位置の `std.Option::Some(9)` は、`9` を `u8` として扱う。
3. When 構築子の実引数に、型引数を省略した別の構築子を書いたとき, the compiler shall 外側で決まった型を期待型として、内側にも同じ規則を適用する。繰り返しリテラル `[std.Option::None(); 4]` の値でも同じとする。
4. When 汎用関数の本体で、期待型が `std.Result<T, E>` や `std.Option<[T; 2]>` のように型仮引数を含むとき, the compiler shall 期待型の型引数をそのまま使い、型引数を明示した場合と同じ時点で境界を検査する。
5. When 型引数を省略した構築子を受理したとき, the compiler shall 同じ型引数を明示した場合と同じ型検査、所有の検査、評価順序、生成Cにする。
6. When 汎用関数の実引数に、型引数を省略した構築子、または `if` と `match` の枝、`let ... in` の本体のように、期待型が伝わる結果の位置にその構築子がある式を渡すとき, the compiler shall その実引数の全体を関数の型引数の推論に使わない。`if` の一方の枝だけが型引数を明示していても同じとする。ほかの実引数または明示した型引数で関数の型引数が決まれば、置き換えた仮引数の型を期待型として検査する。
7. When 型引数を明示した構築子を書いたとき, the compiler shall 期待型の有無によらず、従来と同じ規則で検査する。

### 要件2 型引数を決められない場合の診断

**目的**　どこに型を書けばよいかを、診断だけで判断できるようにする。

#### 受け入れ条件

1. If 期待型のない位置で構築子の型引数を省略したとき, then the compiler shall 構築子の位置で拒否し、列挙型の名前と、型注釈または型引数を書けばよいことを示す。型注釈のない `let`、`match` の対象、`?` の対象、式文を含む。
2. If 型引数を省略した構築子を含む実引数のほかから、汎用関数の型引数が決まらないとき, then the compiler shall 決まらない型仮引数を示す既存の診断で関数の呼び出しを拒否し、構築子の型引数を求める診断は出さない。
3. If 期待型が別の型であるとき, then the compiler shall 期待する型と構築子の列挙型を示して、型の不一致として拒否する。
4. If 列挙子の名前、実引数の個数、または実引数の型が誤っているとき, then the compiler shall 型引数を明示した場合と同じ診断を出す。列挙子の名前と実引数の個数の誤りは、型引数を決められないことより優先して示す。
5. If 型引数の一部だけを書いたとき, then the compiler shall 既存の診断で拒否する。
6. When 1つの構築子で型引数を決められないとき, the compiler shall その原因に対する診断を1件だけ出し、構築子の結果の型に由来する診断を重ねない。
7. If 参照の仮引数に、`&std.Option::None()` または `&` のない構築子を渡したとき, then the compiler shall 型引数を明示した場合と同じ診断だけを出す。

代表的な入力の結果は次のとおりとする。`id` は `fn id<T>(x: T) -> T`、`take` は `fn take(x: &std.Option<u8>)` を指す。

| 入力 | 診断（各1件） |
|---|---|
| `let x = std.Option::Some(1);` | 構築子の型注釈または型引数を求める |
| `id(std.Option::None())` | `id` の型引数 `T` が決まらない |
| `id(std.Option::Unknown())` | 列挙子の名前が誤っている |
| `id::<std.Option<u8>>(std.Option::Some(300))` | `300` が `u8` の範囲に入らない |
| `take(&std.Option::None())` | 参照を渡せるのは変数などの場所だけである |

### 要件3 互換性・出力環境・文書

**目的**　既存のプログラムを変えずに、新しい書き方へ少しずつ移れるようにする。

#### 受け入れ条件

1. When 型引数を省略した構築子を含まないプログラムをコンパイルしたとき, the compiler shall 変更前と同じ生成Cまたは同じ診断を出力する。
2. The compiler shall Windows x64のGCC・Clang・MSVCとLinux x64のGCC・Clangの対応C規格で、hostedとfreestandingの両方について、未定義動作に依存せず要件1の結果を保つCを出力する。
3. The documentation shall `return`、`return match` の枝、型注釈のある `let`、入れ子の構築子、利用者が定義した列挙型の例、期待型がなく拒否される例、およびほかの実引数だけから関数の型引数が決まる例を示し、各例の結果または診断を実際の出力と照合する。
4. The documentation shall 構築子に型引数が必須であるとする既存の記述を、現行の仕様に改める。
