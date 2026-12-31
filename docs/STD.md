# 標準ライブラリ

同梱の `std` は、値の比較と交換、`Option`・`Result` の判定と変換、`u32` から `char` への変換に使う関数を提供します。これらの関数は hosted と freestanding の両方で使えます。列挙型と列挙子の書き方は[言語仕様の標準OptionとResult](LANGUAGE_SPEC.md#標準optionとresult)を参照してください。

ヒープや固定領域からバイト列を確保する同梱モジュール `alloc` は、[メモリの確保](#メモリの確保)で説明します。文字列を組み立てるには[所有文字列](#所有文字列)、要素の個数が実行時に決まる列には[所有配列](#所有配列)を使います。

## 読み込みと呼び出し

標準関数は `import std;` を書かずに、どの `.cyt` ファイルからも呼び出せます。`import std;` を書いても動作は変わりません。

`std` はモジュール名として予約されています。コンパイルの入口となるrootファイルと同じディレクトリに大小文字まで一致する `std.cyt` があるとエラーになり、同梱版を置き換えることはできません。予約の詳細は[言語仕様の標準OptionとResult](LANGUAGE_SPEC.md#標準optionとresult)を参照してください。

関数は `std.min(a, b)` のように `std.` を付けて呼び出せます。型引数は実引数から推論するか、`std.min::<i32>(a, b)` のようにすべてを宣言順に指定します。一部だけの指定や推論用の `_` は使えません。次の例では、交換後の `value` が50になり、`clamp` が上限の42を返します。`unwrap_or` はその42を `Some` から取り出します。

<!-- traits-example: std-core-introduction -->
```cytlus
fn main() -> i32 {
    let mut value: i32 = 40;
    let mut limit: i32 = 50;
    std.swap(&mut value, &mut limit);
    let bounded = std.clamp::<i32>(value, 0, 42);
    let input = std.Option::<i32>::Some(bounded);
    return std.unwrap_or(input, 0);
}
```

終了コードは42です。

`&mut T` や `std.Option<T>` の内側からも型引数を決めます。同じ型仮引数に対応する実引数のうち、接尾辞なしの数値リテラル式は、ほかの実引数から決まった型で検査します。その型仮引数について推論に使う実引数がリテラル式だけなら、整数は `i32`、浮動小数点は `f64` です。

<!-- traits-example: std-core-inference -->
```cytlus
fn main() -> i32 {
    let x_u8: u8 = 40;
    let opt_u8 = std.Option::<u8>::Some(x_u8);
    let x_f32: f32 = 1.5;
    if std.min(1.5, 2.5) != 1.5 { return 1; }
    if std.max(x_f32, -0.5 * 2.0) != x_f32 { return 2; }
    return (std.min(x_u8, 2 * 50) as i32) + (std.unwrap_or(opt_u8, 2) as i32) - std.min(38, 99);
}
```

終了コードは42です。

`2 * 50`、`1 << 2`、`wrapping_add(1, 2)` や `-0.5 * 2.0` も接尾辞なしの数値リテラル式として扱います。`-(1 + 2)` と `-(1.5 + 2.0)` は含まず、推論時にはそれぞれ `i32`、`f64` になります。`if` 式も含みません。範囲外のリテラルは明示時と同じ位置で拒否し、`std.max(x_u8, 255 + 1)` の桁あふれは実行時に検査します。配列リテラル自体は推論に使いません。他の実引数から型が決まれば、その型で検査します。型仮引数の出現位置を含む仮引数に渡す値を持たない式と関数値も、推論に使わず、明示した場合と同じ診断で拒否します。具体的な関数型を宣言した仮引数へのコールバックは通常の規則に従います。[汎用関数ガイド](GENERIC_FUNCTIONS.md#実引数から型を決める)に配列を含む実行例があります。

代入先・戻り値の位置・外側の仮引数などの期待型は推論に使いません。戻り型だけに型仮引数がある関数も同じです。次の `empty()` は、代入先が `std.Option<u8>` でも `T` が決まらず、明示を求めます。構築子は別の規則で、`let value: std.Option<u8> = std.Option::None();` のように、[代入先や戻り値の型から型引数を決められます](GENERIC_TYPES.md#構築での型引数の省略)。トレイト関数のパス呼び出しでは省略できません。

掲載する診断は hosted と freestanding で共通です。ファイル名は `main.cyt` と表記します。

<!-- traits-example: std-core-unresolved-type-args -->
```cytlus
fn empty<T>() -> std.Option<T> { return std.Option::<T>::None(); }
fn main() { let value: std.Option<u8> = empty(); }
```

```text
error: cannot infer type argument `T` of `empty`; write them explicitly as `empty::<...>`
 --> main.cyt:2:41
  |
2 | fn main() { let value: std.Option<u8> = empty(); }
  |                                         ^^^^^
```

型引数を明示すると解消できます。

<!-- traits-example: std-core-explicit-return -->
```cytlus
fn empty<T>() -> std.Option<T> { return std.Option::<T>::None(); }
fn main() -> i32 {
    let value: std.Option<u8> = empty::<u8>();
    return std.unwrap_or(value, 42) as i32;
}
```

終了コードは42です。

`if` 式の枝は期待型なしで `i32` になります。次の呼び出しでは、もう一方の `u8` と矛盾します。`std.min::<u8>(x_u8, if b { 1 } else { 2 })` と明示すれば、枝を `u8` として検査できます。

<!-- traits-example: std-core-inference-conflict -->
```cytlus
fn main() {
    let x_u8: u8 = 1;
    let b = true;
    std.min(x_u8, if b { 1 } else { 2 });
}
```

```text
error: conflicting types for type parameter `T` of `min`: `u8` from argument 1, `i32` from argument 2
 --> main.cyt:4:19
  |
4 |     std.min(x_u8, if b { 1 } else { 2 });
  |                   ^^^^^^^^^^^^^^^^^^^^^
```

同じ型仮引数に対応する実引数が接尾辞なしの整数と浮動小数点だけなら、既定の `i32` と `f64` が矛盾します。

<!-- traits-example: std-core-numeric-conflict -->
```cytlus
fn main() { std.min(1, 1.5); }
```

```text
error: conflicting types for type parameter `T` of `min`: `i32` from argument 1, `f64` from argument 2
 --> main.cyt:1:24
  |
1 | fn main() { std.min(1, 1.5); }
  |                        ^^^
```

## 比較

`min`、`max`、`clamp` の型引数は、組み込み境界 `Copy` と `Ord` の両方を満たす必要があります。比較には型の `<` を使い、選んだ実引数の値を返します。

| 呼び出し | 戻り値 |
|---|---|
| `std.min::<T>(a, b)` | `b < a` なら `b`、それ以外は `a` |
| `std.max::<T>(a, b)` | `a < b` なら `b`、それ以外は `a` |
| `std.clamp::<T>(x, lo, hi)` | `hi < lo` または `x < lo` なら `lo`。どちらも成り立たず `hi < x` なら `hi`。それ以外は `x` |

`clamp` に境界を逆順で渡すと、`hi < lo` が成り立つため `lo` が返ります。`f32` と `f64` では、NaNを含む `<` は偽となり、正のゼロと負のゼロは等しく比較されます。たとえば `clamp` にNaN、`7.0`、`2.0` を渡すと `7.0` が返り、`min` に負のゼロ、正のゼロの順で渡すと負のゼロが返ります。

`str` は `Ord` を満たし、符号なしバイト列の辞書順で選びます。次の例では「先」が返ります。

<!-- traits-example: std-core-str-order -->
```cytlus
fn main() -> i32 {
    let first: str = "先";
    let selected = std.min::<str>(
        first,
        "後"
    );
    if selected != "先" { return 1; }
    return 0;
}
```

終了コードは0です。

`bool` は `Ord` を満たさないため、次の呼び出しはエラーになります。

<!-- traits-example: std-core-ord-bound -->
```cytlus
fn main() { std.min::<bool>(false, true); }
```

```text
error: `bool` does not satisfy built-in bound `Ord`
 --> main.cyt:1:13
  |
1 | fn main() { std.min::<bool>(false, true); }
  |             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

## 部分文字列の失敗理由

部分文字列の取得に失敗すると、`else` の後に書いた名前に `std.SubstrError` が入ります。範囲外なら `OutOfRange`、範囲内でも端点が UTF-8 の継続バイトの位置なら `NotBoundary` です。次の例では「あ」の途中から切り出そうとするため、`NotBoundary` に一致します。

<!-- traits-example: std-core-substring-error -->
```cytlus
fn main() -> i32 {
    let s = "AあB";
    if let part = s[2..4] {
        return 1;
    } else reason {
        return match (reason) {
            std.SubstrError::OutOfRange() => 2,
            std.SubstrError::NotBoundary() => 0,
        };
    }
}
```

終了コードは0です。

原因を区別しない場合は `else { ... }` と書きます。[`strview::from_utf8`](LANGUAGE_SPEC.md#借用文字列) の失敗は UTF-8 が不正な場合に限られ、失敗理由の名前は付けません。

## 交換

`std.swap::<T>(a, b)` は、二つの可変参照 `&mut T` が指す場所の値を交換します。呼び出し後、`a` の場所には呼び出し前の `b` の値が入り、`b` の場所には呼び出し前の `a` の値が入ります。戻り値はありません。

型引数 `T` は `Copy` を満たす必要があります。次の `Owned` はmove型なので、可変参照を作れる場所に値を置いても `swap` では交換できません。

<!-- traits-example: std-core-move-swap -->
```cytlus
#[move]
struct Owned { value: i32 }

fn main() -> i32 {
    let mut a = Owned { value: 1 };
    let mut b = Owned { value: 2 };
    std.swap::<Owned>(&mut a, &mut b);
    return 0;
}
```

```text
error: `Owned` does not satisfy built-in bound `Copy`
 --> main.cyt:7:5
  |
7 |     std.swap::<Owned>(&mut a, &mut b);
  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

両方の引数には、可変に借用できる場所を指定します。借用規則に従って、二つの場所が重ならないようにします。同じ変数を両方の引数で可変に借用するとエラーになります。

<!-- traits-example: std-core-overlapping-borrows -->
```cytlus
fn main() -> i32 {
    let mut value: i32 = 1;
    std.swap::<i32>(&mut value, &mut value);
    return value;
}
```

```text
error: overlapping reference arguments are not allowed when either is mutable
 --> main.cyt:3:33
  |
3 |     std.swap::<i32>(&mut value, &mut value);
  |                                 ^^^^^^^^^^
```

## 列挙子の判定

判定関数は `Option` または `Result` を共有参照で借り、対応する列挙子の場合にだけ `true` を返します。ペイロードがmove型でも、呼び出し後に元の値を使えます。

| 呼び出し | 引数の型 | `true` になる列挙子 |
|---|---|---|
| `std.is_some::<T>(&value)` | `&std.Option<T>` | `Some` |
| `std.is_none::<T>(&value)` | `&std.Option<T>` | `None` |
| `std.is_ok::<T, E>(&value)` | `&std.Result<T, E>` | `Ok` |
| `std.is_err::<T, E>(&value)` | `&std.Result<T, E>` | `Err` |

## 取り出しと変換

| 呼び出し | 入力の型 | 戻り値 |
|---|---|---|
| `std.unwrap_or::<T>(value, fallback)` | `std.Option<T>` | `Some` なら中の値、`None` なら `fallback`。型は `T` |
| `std.ok_or::<T, E>(value, error)` | `std.Option<T>` | `Some` なら中の値を包んだ `Ok`、`None` なら `Err(error)`。型は `std.Result<T, E>` |
| `std.ok::<T, E>(value)` | `std.Result<T, E>` | `Ok` なら中の値を包んだ `Some`、`Err` なら `None()`。型は `std.Option<T>` |

これらの関数には引数を値で渡します。引数がmove型なら所有権が関数へ移り、渡した値やペイロードが戻り値に使われない場合も、呼び出し元ではその引数を再利用できません。

実引数は左から右へ一度ずつ評価されます。前の引数の評価が正常に終わったときだけ次の引数を評価し、すべての引数の評価が終わってから関数本体を実行します。最初の引数が `Some` でも、`unwrap_or` の `fallback` や `ok_or` の `error` は評価されます。

## 文字への変換

`std.char_from_u32(value)` は `u32` の `value` を `char` に変換し、`std.Option<char>` で返します。`value` が有効なUnicodeスカラー値なら、その文字を包んだ `std.Option::Some` を返します。サロゲート（U+D800〜U+DFFF）と U+10FFFF 超では `std.Option::None()` を返します。この関数は停止しません。

範囲外なら実行を停止する変換が必要なときは `value as char` を使います。[文字と整数の変換](LANGUAGE_SPEC.md#文字と整数の変換)を参照してください。

次の例は、`0x3042`（`あ`）と `0x41`（`A`）を `Some` として、`0xD800` と `0x110000` を `None()` として受け取ります。

<!-- traits-example: std-core-char-from-u32 -->
```cytlus
fn classify(value: u32) -> i32 {
    return match (std.char_from_u32(value)) {
        std.Option::Some(c) => if (c == 'あ') { 1 } else { 2 },
        std.Option::None() => 0,
    };
}

fn main() -> i32 {
    return classify(0x3042) + classify(0x41) * 10 + classify(0xD800) + classify(0x110000);
}
```

終了コードは21です。

## 絶対値

`std.abs::<T>(x)` は `x` の絶対値を返します。`T` は符号付き整数4型と `f32`・`f64` です。符号なし整数は値が変わらないので対象外で、`u8` などを渡すと組込み境界 `Neg` を満たさないエラーになります。

- 符号付き整数型の最小値（`i32` の `-2147483648` など）では、単項 `-` と同じく実行を停止します。
- NaN には NaN、正負の無限大には正の無限大、正負のゼロにはゼロを返します。

## 浮動小数点の近似比較

`std.approx_eq::<T>(a, b, tolerance)` は、`a == b` のとき、または型 `T` で計算した `a - b` と `b - a` がどちらも `tolerance` 以下のときに `true` を返します。差は `T` の精度に丸められるので、`f32` では小さな差が消えることがあります。`T` は `f32` か `f64` です。許容誤差に既定値はないので、用途に合わせて呼び出し側で決めます。相対誤差で比べたいときは、[`std.abs`](#絶対値)で求めた値の大きさを掛けた許容誤差を渡します（下の例）。

| 入力 | 結果 |
|---|---|
| `a` か `b` が NaN | `false` |
| `tolerance` が NaN または負 | `a == b` のときだけ `true`。正負のゼロは等しい |
| 同符号の無限大どうし | `true` |
| 無限大と有限値、異符号の無限大どうし | `tolerance` が正の無限大のときだけ `true` |

次の例は、二つの値の絶対値のうち大きい方に `1e-9` を掛けて許容誤差にし、有限の値どうしを相対誤差で比べます。NaN を含まない組み合わせでどちらかが無限大なら、許容誤差が無限大になり、近いと判定されます。NaN を含む組み合わせでは `false` を返します。`1.0e12` と `1.0e12 + 1.0` は近いと判定され、`1.0` と `1.1` は近くないと判定されます。

<!-- traits-example: std-core-relative-tolerance -->
```cytlus
fn near(a: f64, b: f64) -> bool {
    let scale = std.max::<f64>(std.abs::<f64>(a), std.abs::<f64>(b));
    return std.approx_eq::<f64>(a, b, scale * 1e-9);
}

fn main() -> i32 {
    if !near(1.0e12, 1.0e12 + 1.0) { return 1; }
    if near(1.0, 1.1) { return 2; }
    return std.abs::<i32>(-42);
}
```

終了コードは42です。

match の pattern には浮動小数点のリテラルを書けないので、値を名前で受け取ってガードでこの関数を呼びます。例は[タグ付きunionの利用ガイド](TAGGED_UNIONS.md#浮動小数点の値)にあります。

次の例では `0.1 + 0.2` が `0.3` と `==` では一致しませんが、許容誤差 `1e-9` で近い値と判定されます。

<!-- traits-example: std-core-approx-eq -->
```cytlus
fn main() -> i32 {
    let sum: f64 = 0.1 + 0.2;
    if sum == 0.3 { return 1; }
    if !std.approx_eq::<f64>(sum, 0.3, 1e-9) { return 2; }
    return 42;
}
```

終了コードは42です。

型引数は組込み境界 `Float` を満たす必要があり、整数型は使えません。`Float` を満たすのは `f32` と `f64` だけで、利用者の汎用関数でも `T: Float` と書けます。

<!-- traits-example: std-core-approx-eq-float-bound -->
```cytlus
fn main() -> i32 {
    if std.approx_eq::<i32>(1, 2, 1) { return 1; }
    return 0;
}
```

```text
error: `i32` does not satisfy built-in bound `Float`
 --> main.cyt:2:8
  |
2 |     if std.approx_eq::<i32>(1, 2, 1) { return 1; }
  |        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

## メモリの確保

`import alloc;` を書くと、実行時に決まる長さのバイト列を確保できます。確保したバイト列を**ブロック**、確保元を表す値を **allocator** と呼びます。確保する関数には allocator を引数で渡します。渡していない確保元が暗黙に使われることはありません。

次の `checksum` は、固定領域とヒープのどちらでも使えます。`defer` で登録した解放は、正常に終わるときも、`resize` が失敗して `?` で抜けるときも実行されます。

<!-- allocator-example: repeat -->
```cytlus
import alloc;

fn checksum<A: alloc.Allocator>(a: &mut A, n: i64) -> std.Result<i64, alloc.Error> {
    let mut b = a.alloc(n)?;
    defer a.free(b);
    for i in 0..b.len { b[i] = 1; }
    a.resize(&mut b, n * 2)?;
    let mut sum = 0i64;
    for i in 0..b.len { sum += b[i] as i64; }
    return std.Result::<i64, alloc.Error>::Ok(sum);
}

#[export] fn handle(n: i64) -> i64 {
    let mut a = alloc.fixed(16);
    defer alloc.finish(a);
    return match (checksum(&mut a, n)) {
        std.Result::Ok(sum) => sum,
        std.Result::Err(_) => -1,
    };
}
```

C からは、`handle` を何度でも呼べます。

```c
#include <stdint.h>

int64_t handle(int64_t n);

int main(void) {
    if (handle(8) != 8) { return 1; }
    if (handle(12) != -1) { return 2; }
    if (handle(8) != 8) { return 3; }
    return 0;
}
```

この C ファイルを生成 C と一緒にビルドすると、終了コードは0です。`handle(12)` は12バイトを確保した後、24バイトへの伸長に失敗します。それでも解放と使用終了は済んでいるので、次の `handle(8)` は16バイト全体を使えます。

### 型と操作

| 名前・呼び出し | 内容 |
|---|---|
| `alloc.Allocator` | 確保元のトレイト。`a.alloc`、`a.resize`、`a.free` を持つ |
| `alloc.Block` | 確保したバイト列。[読み書きと借用](LANGUAGE_SPEC.md#確保したバイト列)は言語仕様で説明 |
| `alloc.Error` | 失敗の理由。列挙子は `OutOfMemory` だけ |
| `alloc.fixed(N)` | `N` バイトの固定領域を使い始め、`alloc.Fixed` を返す |
| `alloc.finish(a)` | `alloc.Fixed` を受け取り、固定領域の使用を終える |
| `alloc.heap()` | ヒープを使う `alloc.Heap` を返す。使用終了の操作は不要。hosted だけで使える |
| `a.alloc(n)` | `n` バイトを確保し、`std.Result<alloc.Block, alloc.Error>` を返す |
| `a.resize(&mut b, n)` | `b` の長さを `n` に変え、`std.Result<Unit, alloc.Error>` を返す |
| `a.free(b)` | `b` を解放する。以後 `b` は使えない |

長さは `i64` のバイト数です。0も指定できます。確保や伸長で増えたバイトはすべて0です。`resize` は、新旧の長さに共通する範囲の内容を保ちます。

確保や伸縮に必要な空きがなければ `Err` を返します。`resize` が失敗しても、元のブロックはそのまま使えます。次の2つは `Err` ではなく、[範囲外の添字と同じ経路](LANGUAGE_SPEC.md#実行時の検査と停止)でプログラムを停止します。

- 負の長さを指定した。
- 別の確保元で確保したブロックを `resize` か `free` に渡した。長さ0のブロックでも同じです。

`alloc.Fixed`、`alloc.Heap`、`alloc.Block` は[move型](LANGUAGE_SPEC.md#move型)です。直接組み立てたり分解したりはできません。複数のスレッドから同時に使うことはできません。

### 固定領域とヒープの選び方

| | `alloc.fixed(N)` | `alloc.heap()` |
|---|---|---|
| 使える出力 | hosted と freestanding | hosted だけ |
| 容量 | 定数 `N` で決める | 実行環境の空きによる |
| 使用終了 | `alloc.finish` が必要 | 不要 |
| C の標準ライブラリ | 使わない | `malloc`、`realloc`、`free` を使う |

hosted でヒープを使う例です。C のコードを追加する必要はありません。終了コードは0です。

<!-- allocator-example: heap -->
```cytlus
import alloc;

fn sum_to(a: &mut alloc.Heap, n: i64) -> std.Result<i64, alloc.Error> {
    let mut b = a.alloc(n)?;
    defer a.free(b);
    let mut sum = 0i64;
    for i in 0..b.len {
        b[i] = i as u8;
        sum += b[i] as i64;
    }
    return std.Result::<i64, alloc.Error>::Ok(sum);
}

fn main() -> i32 {
    let mut a = alloc.heap();
    return match (sum_to(&mut a, 100)) {
        std.Result::Ok(sum) => if sum == 4950 { 0 } else { 1 },
        std.Result::Err(_) => 2,
    };
}
```

freestanding で `alloc.heap` や `alloc.Heap` を参照すると、その位置で次のように診断します。

```text
error: `alloc.heap` is not available in freestanding output
```

ヒープでは、短くする `resize` も失敗することがあります。固定領域では、短くする操作は必ず成功します。

### 固定領域の使い方

固定領域は、`alloc.fixed(N)` を**書いた場所ごとに1つ**です。使用中の領域を `alloc.finish` の前にもう一度 `alloc.fixed` で使い始めると、プログラムは停止します。次の場合も同じ場所を通るので停止します。

- 初期化用の関数を2回呼び、2つの領域を同時に使おうとした。
- ループの次の回や再帰の内側で、同じ `alloc.fixed` に達した。
- 使用中に C を経由して同じ関数に再び入った。

2つの領域を同時に使うには、`alloc.fixed` を2か所に書きます。

- 容量 `N` には、配列長と同じく1以上の整数の[定数式](LANGUAGE_SPEC.md#配列長と文法)を書きます。実行時の値は使えません。
- `alloc.finish` の前に、すべてのブロックを解放します。長さ0のブロックも含め、1つでも残っていれば停止します。`defer alloc.finish(a);` を確保より先に登録すると、解放の後に実行されます。
- `alloc.finish` を呼ばなければ、スコープを抜けても領域は使用中のままです。
- 末尾のブロックを解放するか短くすると、その分をすぐに再利用できます。途中のブロックを解放した空きは、長さが正のブロックがすべてなくなるまで再利用しません。空きの合計が足りていても、確保や伸長に失敗することがあります。
- 途中のブロックを伸ばすには、末尾に新しい長さ以上の空きが必要です。
- 生成 C には、書いた場所ごとに `N` バイトと管理用の小さな領域が静的に置かれます。管理用の分は `N` に含みません。

### 秘密を扱うとき

`free`、`resize`、`finish` は、元の内容を消しません。固定領域でもヒープでも、`resize` で移動した後の古い場所や、短くして切り落とした部分には以前の内容が残ることがあります。その部分は後から上書きできません。

パスワードなどを入れたブロックは、解放する前に全体を上書きしてください。短くするときは、先に切り落とす部分を上書きします。伸ばすときは `resize` を使わず、新しいブロックに写してから、元のブロックを上書きして解放します。C コンパイラの最適化によって上書きが省かれる可能性があるため、確実な消去は保証しません。

### 確保元を包む

確保の回数を数えるような処理は、allocator を包む型に `alloc.Allocator` を実装して追加できます。各操作では、受け取った引数を変えずに中の allocator へ1回だけ渡し、結果をそのまま返します。実装は `Count<alloc.Fixed>` のような具体的な型ごとに書きます。`Count<alloc.Heap>` も使うなら、もう1つ書きます。

<!-- allocator-example: wrapper -->
```cytlus
import alloc;

struct Count<A> { inner: A, calls: i32 }

impl alloc.Allocator for Count<alloc.Fixed> {
    fn alloc(self: &mut Self, n: i64) -> std.Result<alloc.Block, alloc.Error> {
        self.calls += 1;
        return self.inner.alloc(n);
    }
    fn resize(self: &mut Self, b: &mut alloc.Block, n: i64) -> std.Result<Unit, alloc.Error> {
        self.calls += 1;
        return self.inner.resize(&mut b, n);
    }
    fn free(self: &mut Self, b: alloc.Block) {
        self.calls += 1;
        self.inner.free(b);
    }
}

fn grow<A: alloc.Allocator>(a: &mut A) -> std.Result<Unit, alloc.Error> {
    let mut b = a.alloc(8)?;
    defer a.free(b);
    return a.resize(&mut b, 16);
}

fn main() -> i32 {
    let mut counted = Count::<alloc.Fixed> { inner: alloc.fixed(16), calls: 0 };
    let grown = grow(&mut counted);
    let Count { inner: inner, calls: calls } = counted;
    alloc.finish(inner);
    if std.is_err(&grown) { return 1; }
    return calls - 3;
}
```

終了コードは0です。使い終えたら、`Count` を分解して中の固定領域を `alloc.finish` に渡します。

## 所有文字列

同梱 `string` は、確保した領域で UTF-8 の文字列を組み立てるモジュールです。通常の CLI・ライブラリで `import string;` から利用できます。以下は同梱 API です。[作成から解放・容量0・後始末・失敗回復の実行例](LANGUAGE_SPEC.md#所有文字列)も参照してください。

`import string;` と `import alloc;` を書きます。`string.String` は移動型で、内部の領域は直接組み立てたり変更したりできません。allocator は値の中に保存せず、操作ごとに渡します。

| 操作 | 結果と契約 |
|---|---|
| `string.create(&mut a, capacity)` | `std.Result<string.String, alloc.Error>`。長さ0、指定した容量を確保する。容量0も解放が必要。負の容量は停止する |
| `string.reserve(&mut a, &mut s, extra)` | `std.Result<Unit, alloc.Error>`。現在の長さ＋増分までの容量を用意する。負の増分は停止する |
| `string.push(&mut a, &mut s, text)` | `std.Result<Unit, alloc.Error>`。`strview` 仮引数としてリテラル・`str`・借用名・別の所有文字列の `&other` を受け取り、末尾へ追加する |
| `string.push_char(&mut a, &mut s, c)` | `std.Result<Unit, alloc.Error>`。1つの `char` を UTF-8 の1〜4バイトで追加する |
| `string.clear(&mut s)` | `Unit`。allocator なしで長さを0にし、容量を保つ |
| `string.free(&mut a, s)` | `Unit`。作成時の確保元へ返し、所有を終える |

`push` への `str`・リテラルの直接渡しは元の変数を借用しません。`&other` は元の所有文字列を呼び出し終了まで借りるため、その間の変更・移動を拒否します。自分自身や自分から借りた文字列の追加は拒否します。借用名を保存・返却したり型引数にしたりはできません。

確保できない場合や必要な長さを表せない場合、追加と容量拡張は `Err` を返し、内容・長さ・容量を保ちます。空の追加、容量内の追加、増分0の `reserve` でも、確保元の照合として現在の容量と同じ長さの `resize` を1回呼びます。伸長が必要なら拡大先で1回試し、失敗した場合に拡大先が必要長より大きければ必要長でもう1回試します。呼び出し回数を数えるラッパーでは、領域を増やさない場合の1回も数えてください。`push_char` も同じ経路です。

同梱 `string` の依存先は常に同梱 `alloc` です。利用者の `alloc.cyt` があっても置き換わりません。ローカル版の `alloc.Allocator`・`alloc.Fixed` などは同梱版とは別の型・trait なので、その allocator やラッパーは同梱 `string` の操作に渡せません。同梱版の `alloc.Allocator` を満たすラッパーは使えます。ローカルの `string.cyt` があるときはそちらが優先され、ここで説明する特別な読み出しの規則は付きません。

`clear` と `free` はゼロ消去を保証しません。`clear` 後の領域や解放後に再利用される領域に秘密の内容が残ることがあります。確実な秘密消去を必要とする用途向けの API は提供しません。生の容量残部や可変バイト列の取り出しもできません。

### 所有文字列を出力する

所有文字列は `io.Print` を実装せず、`io.print(s)` には直接渡せません。長さまでを `&[u8]` で借り、既存の出力関数へ渡します。次は hosted の例です。固定領域での文字列操作自体は freestanding でも使えますが、`io` は hosted 専用です。

<!-- owned-string-example: bytes -->
```cytlus
import alloc;
import string;
import io;

fn output(a: &mut alloc.Fixed) -> std.Result<Unit, io.Error> {
    match (string.create(&mut a, 8)) {
        std.Result::Ok(original) => {
            let mut s = original;
            defer string.free(&mut a, s);
            match (string.push(&mut a, &mut s, "A\0é\n")) {
                std.Result::Ok(_) => {},
                std.Result::Err(_) => { return std.Result::<Unit, io.Error>::Err(io.Error::Write()); },
            };
            io.print_bytes(&s.bytes)?;
            io.write_bytes(&s.bytes[2..4], io.Stream::Out())?;
        },
        std.Result::Err(_) => { return std.Result::<Unit, io.Error>::Err(io.Error::Write()); },
    };
    return std.Result::<Unit, io.Error>::Ok(());
}
fn main() -> i32 {
    let mut a = alloc.fixed(8);
    let result = output(&mut a);
    alloc.finish(a);
    return if std.is_ok(&result) { 0 } else { 1 };
}
```

<!-- owned-string-result: bytes -->
```json
{"profiles": ["hosted"], "exit": 0, "stdout": "A\u0000é\né", "stderr": ""}
```

標準出力は UTF-8 のバイト列 `41 00 C3 A9 0A C3 A9`、標準エラーは空、終了コードは0です。NUL も出力し、`print_bytes` は改行を加えません。範囲指定はバイト位置で、外部 C に渡す場合も長さを付けます。出力が失敗して `?` で戻っても `defer` で解放します。

## 所有配列

`import array;` を書くと、個数が実行時に決まる数値や構造体の列を持てます。型は `array.Array<T>`、確保元は `array.Source<T>` です。添字・スライス・`for` の書き方と、要素にできる型は[言語仕様の所有配列](LANGUAGE_SPEC.md#所有配列)で説明します。

確保元は所有配列の中に保存せず、操作ごとに引数で渡します。固定領域とヒープは同じ型なので、次の `middle` はどちらでも使えます。型引数を書くのは、確保元を作るときだけです。

<!-- owned-array-example: sources -->
```cytlus
import alloc;
import array;

fn sort<T: Copy + Ord>(xs: &mut array.Array<T>) {
    for i in 1i64..xs.len {
        let x = xs[i];
        let mut j = i;
        while j > 0 && x < xs[j - 1] {
            xs[j] = xs[j - 1];
            j -= 1;
        }
        xs[j] = x;
    }
}

fn middle<T: Copy + Ord>(a: &mut array.Source<T>, p: T, q: T, r: T) -> std.Result<T, alloc.Error> {
    let mut xs = array.create(&mut a, 3)?;
    defer array.free(&mut a, xs);
    array.push(&mut a, &mut xs, p)?;
    array.push(&mut a, &mut xs, q)?;
    array.push(&mut a, &mut xs, r)?;
    sort(&mut xs);
    return std.Result::<T, alloc.Error>::Ok(xs[1]);
}

fn main() -> i32 {
    let mut a = array.fixed::<i32>(3);
    defer array.finish(a);
    let mut h = array.heap::<i32>();
    defer array.finish(h);
    let x = std.unwrap_or(std.ok(middle(&mut a, 9, 2, 5)), 0);
    let y = std.unwrap_or(std.ok(middle(&mut h, 30, 10, 20)), 0);
    return x + y;
}
```

終了コードは25です。

### 確保元と操作

| 呼び出し | 内容 |
|---|---|
| `array.fixed::<T>(N)` | 最大 `N` 要素の固定領域を使い始める。hosted と freestanding で使える |
| `array.heap::<T>()` | ヒープを使う確保元を返す。hosted だけで使える |
| `array.finish(a)` | 確保元の使用を終える |
| `array.create(&mut a, capacity)` | 長さ0、指定した容量の所有配列を作り、`std.Result<array.Array<T>, alloc.Error>` を返す |
| `array.push(&mut a, &mut xs, value)` | 末尾に1つ追加し、`std.Result<Unit, alloc.Error>` を返す |
| `array.reserve(&mut a, &mut xs, extra)` | あと `extra` 個を追加できる容量を用意し、`std.Result<Unit, alloc.Error>` を返す |
| `array.pop(&mut xs)` | 末尾を取り出し、`std.Option<T>` を返す。空なら `None` |
| `array.clear(&mut xs)` | 長さを0にする。容量は変わらない |
| `array.free(&mut a, xs)` | 解放する。以後 `xs` は使えない |

長さと容量は `i64` の要素数です。どの確保元で作った所有配列かは型に現れないので、作成に使ったものと同じ確保元を渡します。次の場合は `Err` ではなく、[範囲外の添字と同じ経路](LANGUAGE_SPEC.md#実行時の検査と停止)でプログラムを停止します。

- 負の容量や増分を指定した。
- 作成時とは別の確保元を `push`、`reserve`、`free` に渡した。空きが足りている場合や、容量0の所有配列でも同じです。`array.heap::<T>()` で作った確保元は、`T` が同じなら互いに同じ確保元です。

`array.Source` と `array.Array` は[move型](LANGUAGE_SPEC.md#move型)です。複数のスレッドから同時に使うことはできません。

`array` は常に同梱の `alloc` を使います。ローカルに `alloc.cyt` があっても、失敗の型は同梱版の `alloc.Error` で、ローカル版の `alloc.Error` とは別の型です。`alloc.Fixed` や `alloc.Allocator` を実装したラッパーを `array` の操作に渡すこともできません。ローカルの `array.cyt` があれば、`import array;` はそちらを読みます。

### 容量と失敗

`push` は、容量が足りなければ倍に増やします。倍の容量を確保できなければ、必要な個数ちょうどで試します。それでも足りなければ `Err` を返し、内容・長さ・容量は変わりません。固定領域では、`N` を超えない限り追加は成功します。

<!-- owned-array-example: recover -->
```cytlus
import alloc;
import array;

fn fill(a: &mut array.Source<i32>) -> std.Result<i32, alloc.Error> {
    let mut xs = array.create(&mut a, 2)?;
    defer array.free(&mut a, xs);
    array.push(&mut a, &mut xs, 7)?;
    let widened = array.reserve(&mut a, &mut xs, 3);
    if std.is_ok(&widened) { return std.Result::<i32, alloc.Error>::Ok(0); }
    array.push(&mut a, &mut xs, 8)?;
    return std.Result::<i32, alloc.Error>::Ok(xs[0] * 10 + xs[1]);
}

fn main() -> i32 {
    let mut a = array.fixed::<i32>(3);
    defer array.finish(a);
    return std.unwrap_or(std.ok(fill(&mut a)), 1);
}
```

終了コードは78です。長さ1の配列にあと3個を入れる容量は、最大3要素の領域では用意できません。失敗した後も7は残り、続けて8を追加できます。

ヒープで容量を増やす間は、新旧両方の領域が必要です。新しい領域を確保してから要素を移し、古い領域を解放するためです。個数の見当がつくなら、`create` の容量か `reserve` で先に確保すると、移動の回数も減ります。

### 固定領域に置ける所有配列

`array.fixed` の `N` には、配列長と同じく1以上の整数の[定数式](LANGUAGE_SPEC.md#配列長と文法)を書きます。1つの固定領域に同時に置ける所有配列は1本です。解放する前に2本目を作ろうとすると、空きがあっても、容量0でも `Err` になります。同時に2本使うなら、`array.fixed` を2か所に書きます。

<!-- owned-array-example: regions -->
```cytlus
import alloc;
import array;

fn both(a: &mut array.Source<i32>, b: &mut array.Source<i32>) -> std.Result<i32, alloc.Error> {
    let mut xs = array.create(&mut a, 1)?;
    defer array.free(&mut a, xs);
    let second = array.create(&mut a, 1);
    if std.is_ok(&second) { return std.Result::<i32, alloc.Error>::Ok(0); }
    let mut ys = array.create(&mut b, 1)?;
    defer array.free(&mut b, ys);
    array.push(&mut a, &mut xs, 3)?;
    array.push(&mut b, &mut ys, 4)?;
    return std.Result::<i32, alloc.Error>::Ok(xs[0] * 10 + ys[0]);
}

fn main() -> i32 {
    let mut a = array.fixed::<i32>(4);
    defer array.finish(a);
    let mut b = array.fixed::<i32>(4);
    defer array.finish(b);
    return std.unwrap_or(std.ok(both(&mut a, &mut b)), 1);
}
```

終了コードは34です。

固定領域は、`array.fixed` を書いた場所と要素型の組ごとに1つです。`alloc.fixed` と同じく、使用中の領域を `array.finish` の前にもう一度使い始めると停止します。ループの次の回、再帰の内側、C を経由した再入でも同じです。所有配列を解放する前に `array.finish` を呼んだ場合も停止します。`array.finish` を呼ばなければ、スコープを抜けても使用中のままです。

`defer array.finish(a);` を作成より先に登録しておけば、途中で失敗しても解放の後に使用を終えます。C から同じ関数を繰り返し呼べます。

<!-- owned-array-example: handle -->
```cytlus
import alloc;
import array;

fn total(a: &mut array.Source<i32>, n: i32) -> std.Result<i32, alloc.Error> {
    let mut xs = array.create(&mut a, 0)?;
    defer array.free(&mut a, xs);
    for i in 0..n { array.push(&mut a, &mut xs, i)?; }
    let mut sum = 0;
    for x in xs { sum += x; }
    return std.Result::<i32, alloc.Error>::Ok(sum);
}

#[export] fn handle(n: i32) -> i32 {
    let mut a = array.fixed::<i32>(8);
    defer array.finish(a);
    return match (total(&mut a, n)) {
        std.Result::Ok(sum) => sum,
        std.Result::Err(_) => -1,
    };
}
```

```c
#include <stdint.h>

int32_t handle(int32_t n);

int main(void) {
    if (handle(8) != 28) { return 1; }
    if (handle(9) != -1) { return 2; }
    if (handle(8) != 28) { return 3; }
    return 0;
}
```

この C ファイルを生成 C と一緒にビルドすると、終了コードは0です。`handle(9)` は9個目の追加に失敗しますが、次の `handle(8)` は8要素すべてを使えます。

### 解放した後に残る内容

`array.pop`、`array.clear`、`array.free`、`array.finish` は、要素の内容を消しません。ヒープで容量を増やしたときの古い領域にも、以前の内容が残ることがあります。

秘密を入れるなら、必要な容量を最初に確保して伸長を避け、解放する前に全体を上書きします。`pop` や `clear` で長さを短くすると、その部分は上書きできなくなります。先に上書きしてください。

<!-- owned-array-example: wipe -->
```cytlus
import alloc;
import array;
import bytes;

fn checksum(a: &mut array.Source<u8>) -> std.Result<i32, alloc.Error> {
    let mut key = array.create(&mut a, 4)?;
    defer {
        bytes.fill(&mut key, 0);
        array.free(&mut a, key);
    }
    for i in 0u8..4 { array.push(&mut a, &mut key, i + 1)?; }
    let mut sum = 0;
    for k in key { sum += k as i32; }
    return std.Result::<i32, alloc.Error>::Ok(sum);
}

fn main() -> i32 {
    let mut a = array.fixed::<u8>(4);
    defer array.finish(a);
    return std.unwrap_or(std.ok(checksum(&mut a)), 1);
}
```

終了コードは10です。`bytes.fill` の行を消すと、解放して使用を終えた後も、固定領域に `1, 2, 3, 4` が残ります。C コンパイラの最適化によって上書きが省かれる可能性があるため、確実な消去は保証しません。
