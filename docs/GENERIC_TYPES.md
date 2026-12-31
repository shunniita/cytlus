# 型引数付きstructとenum

structとenumには1個以上の型仮引数を宣言できます。型の位置は`Pair<i32, bool>`、値の構築は`Pair::<i32, bool> { ... }`と書きます。enumの値は、型が決まっている場所なら`Maybe::Some(1)`のように[型引数を省略して作れます](#構築での型引数の省略)。structの値を作るときは、型引数をすべて書きます。型引数の順序と、fieldに使わない引数も型同一性の一部です。

以下のCytlusコードブロックはすべて完全な入力ファイルです。[文書テスト](../tests/generic_types/docs.py)が本文から抽出し、受理例の生成Cをgccとclangで実行します。リポジトリのrootで`cargo build`、`python -B tests/generic_types/docs.py`を実行してください。拒否例はCを出力せず、[固定oracle](../tests/generic_types/examples.json)のファイル・行・列と診断理由に一致する必要があります。

## Pair、Maybe、Outcomeと入れ子

`Maybe`と`Outcome`は利用者が定義した型です。[標準OptionとResult](LANGUAGE_SPEC.md#標準optionとresult)も同じジェネリックenumの規則で使えます。型引数付きstruct/enumを単相化し、通常関数はその具体型を受け渡します。`as`は既存の整数変換に限ります。汎用関数の本体や署名で使う例は[汎用関数の利用ガイド](GENERIC_FUNCTIONS.md)を参照してください。

[後置`?`](LANGUAGE_SPEC.md#後置によるresultの早期返却)は、同梱の`std.Result<T, E>`から成功値を取り出し、失敗ならその関数が直接返す同梱の`std.Result<U, E>`へ同じエラーを返します。成功型`T`と`U`は異なってもかまいませんが、エラー型`E`は一致する必要があります。同梱の `std.Option<T>` にも使えます。`Some(value)` なら値を取り出し、`None()` ならその関数から `std.Option<U>` の `None()` を返します。このガイドの `Outcome` などの利用者定義enumは対象外です。[Optionの実行例](LANGUAGE_SPEC.md#後置によるoptionの早期返却)

patternには型引数を書きません。`Maybe::Some(value)`の`value`の型はmatch対象から決まり、すべてのvariantを網羅します。有限の入れ子の閉じは`>>`と続けて書けます。

<!-- gt-example: values -->
```cytlus
struct Pair<A, B> { first: A, second: B }
enum Maybe<T> { None, Some(T) }
enum Outcome<T, E> { Ok(T), Err(E) }
fn score(value: Outcome<i32, bool>) -> i32 {
    return match(value) { Outcome::Ok(n) => n, Outcome::Err(_) => 0 };
}
fn main() -> i32 {
    let pair = Pair::<i32, bool> { first: 7, second: true };
    let nested = Maybe::<Pair<i32, bool>>::Some(pair);
    let n = match(nested) { Maybe::Some(p) => p.first, Maybe::None() => 0 };
    let empty = Maybe::<bool>::None();
    let failed = Outcome::<i32, bool>::Err(true);
    let ok = match(empty) { Maybe::Some(_) => 0, Maybe::None() => score(failed) };
    return n + score(Outcome::<i32, bool>::Ok(35)) + ok;
}
```

終了値は`7 + 35 + 0 = 42`です。`Pair<i32, bool>`と`Pair<bool, i32>`、`Maybe<i32>`と`Maybe<bool>`はそれぞれ別の型で、暗黙に変換できません。

## 構築での型引数の省略

enumの値を作る場所で型が決まっていれば、型引数を書かずに`std.Result::Ok(x)`や`std.Option::None()`と書けます。型は、戻り値の型、変数の型注釈、関数の仮引数、構造体のフィールドなどから決まります。使える場所は、配列リテラル`[1, 2]`を書ける場所と同じです。同梱の`std.Option`と`std.Result`、利用者が定義したenum、importしたモジュールの公開enumのどれにも使えます。

<!-- gt-example: omitted_return -->
```cytlus
enum ParseError { Empty, TooLarge(i32) }
fn parse(n: i32) -> std.Result<u8, ParseError> {
    if n == 0 { return std.Result::Err(ParseError::Empty()); }
    if n > 255 { return std.Result::Err(ParseError::TooLarge(n)); }
    return std.Result::Ok(n as u8);
}
fn main() -> i32 {
    return match (parse(9)) {
        std.Result::Ok(x) => x as i32,
        std.Result::Err(_) => 0,
    };
}
```

終了値は9です。`match`や`if`の枝、`let ... in`の本体にも、外側で決まった型が伝わります。次の例の終了値は`5 + 1 = 6`です。

<!-- gt-example: omitted_match -->
```cytlus
fn half(n: i32) -> std.Option<i32> {
    return match (n % 2) {
        0 => std.Option::Some(n / 2),
        _ => std.Option::None(),
    };
}
fn main() -> i32 { return std.unwrap_or(half(10), 0) + std.unwrap_or(half(11), 1); }
```

型注釈のある変数の初期値と、変数への代入でも省略できます。実引数は、決まった型で検査します。次の`200`は`u8`になり、終了値は202です。

<!-- gt-example: omitted_let -->
```cytlus
fn main() -> i32 {
    let limit: std.Option<u8> = std.Option::Some(200);
    let mut last: std.Option<u8> = std.Option::None();
    last = std.Option::Some(2);
    return (std.unwrap_or(limit, 0) as i32) + (std.unwrap_or(last, 0) as i32);
}
```

入れ子の内側でも省略できます。終了値は39です。

<!-- gt-example: omitted_nested -->
```cytlus
fn find(key: i32) -> std.Result<std.Option<i32>, i32> {
    if key < 0 { return std.Result::Err(2); }
    return std.Result::Ok(if key == 0 { std.Option::Some(39) } else { std.Option::None() });
}
fn main() -> i32 {
    return match (find(0)) {
        std.Result::Ok(std.Option::Some(n)) => n,
        std.Result::Ok(std.Option::None()) => 1,
        std.Result::Err(code) => code,
    };
}
```

利用者が定義したenumの例です。フィールドの型から型引数が決まり、終了値は43です。

<!-- gt-example: omitted_user -->
```cytlus
enum Maybe<T> { None, Some(T) }
struct Slot { value: Maybe<i32> }
fn read(slot: Slot) -> i32 {
    return match (slot.value) { Maybe::Some(n) => n, Maybe::None() => 3 };
}
fn main() -> i32 {
    let slots: [Slot; 2] = [Slot { value: Maybe::Some(4) }, Slot { value: Maybe::None() }];
    return read(slots[0]) * 10 + read(slots[1]);
}
```

汎用関数に渡した場合は、ほかの実引数か明示した型引数から関数の型引数が決まれば、その型を使います。省略した構築自体は、関数の型引数の推論に使いません。次の例では`limit`から`T = u8`と決まり、終了値は7です。

<!-- gt-example: omitted_inference -->
```cytlus
fn main() -> i32 {
    let limit: u8 = 7;
    return std.unwrap_or(std.Option::None(), limit) as i32;
}
```

型引数は、全部省略するか、全部書きます。`Maybe::<i32>::Some(1)`のように書いた場合は、書いた型引数を使います。型が決まらない場所では、[型引数か型注釈が必要です](#主要な拒否例)。

## module

次の2ファイルを同じディレクトリへ保存します。公開templateは`pub struct`/`pub enum`で宣言し、型位置では`support.Pair<i32, bool>`、構築では`support.Pair::<i32, bool>`と修飾します。固定の型名は宣言module、実際に渡す型引数の名前は利用moduleで解決します。非公開templateは外部から使えません。

`main.cyt`:

<!-- gt-example: modules -->
```cytlus
import support;
fn read(pair: support.Pair<i32, bool>) -> i32 {
    if pair.second { return pair.first; }
    return 0;
}
fn main() -> i32 {
    let pair = support.Pair::<i32, bool> { first: 19, second: true };
    return read(pair);
}
```

`support.cyt`:

<!-- gt-example: module_support -->
```cytlus
pub struct Pair<A, B> { first: A, second: B }
```

終了値は19です。公開signatureでは、fieldに使わない型引数を含めてprivate型を漏らせません。

## copy、move、観察とdefer

具体化したfield/payloadにmove型を含む場合、その具体化もmove型になります。以下の`Box<i32>`はcopy型、`Maybe<Owned>`はmove型です。template自体に`#[move]`を付ければ、型引数にかかわらずmove型になります。値渡し・代入・所有match・returnはmove値全体を消費し、その後の再使用を拒否します。部分moveや自動解放は提供しません。

通常関数の`&T`/`&mut T`には、既存の場所・権限・重複の制約が適用されます。観察matchではmove payloadの中もvariantやliteralで調べられます。元の値は消費せず、copy型の値だけを束縛できます。入れ子の照合は[観察matchの例](TAGGED_UNIONS.md#観察でmove-payloadの中を調べる)を参照してください。deferは登録時から値を保護し、block終了時とreturn前に逆順で実行します。

<!-- gt-example: ownership -->
```cytlus
extern "C" fn record(value: i32);
struct Box<T> { value: T }
#[move] struct Owned { value: i32 }
enum Maybe<T> { None, Some(T) }
fn inspect(value: &Maybe<Owned>) {
    match(value) { Maybe::Some(_) => { record(2); }, Maybe::None() => {} }
}
fn consume(value: Maybe<Owned>) {
    match(value) { Maybe::Some(v) => { record(v.value); }, Maybe::None() => {} }
}
fn main() -> i32 {
    let copy = Box::<i32> { value: 5 };
    let other = copy;
    let owned = Maybe::<Owned>::Some(Owned { value: 8 });
    defer consume(owned);
    defer inspect(&owned);
    record(1);
    return copy.value + other.value;
}
```

終了値は10です。外部C関数`record`は順に`1`、`2`、`8`を受け取ります。文書テストは次のCファイルをlinkして、この順序も検査します。手動実行では`cytlusc main.cyt > program.c`の後、`gcc -std=c11 program.c record.c -o example`とします。

```c
#include <stdint.h>
#include <stdio.h>
void record(int32_t value) { printf("%d\n", (int)value); }
```

## 有限の具体化と使われない型引数

使用側に書いた有限の入れ子は受理します。fieldに使わない型引数は型の区別に残りますが、その型引数だけを理由にmoveを伝播しません。

<!-- gt-example: finite -->
```cytlus
struct Holder<T> { value: T }
struct Phantom<T> { mark: i32 }
#[move] struct Owned { value: i32 }
fn main() -> i32 {
    let nested: Holder<Holder<i32>> = Holder::<Holder<i32>> { value: Holder::<i32> { value: 6 } };
    let phantom = Phantom::<Owned> { mark: 4 };
    let copied = phantom;
    return nested.value.value + phantom.mark + copied.mark;
}
```

終了値は`6 + 4 + 4 = 14`です。参照の型引数、参照の保存、move値を含む固定長配列は拒否します。copy型の具体化は配列要素に使え、配列は値コピーされます。

## Unit を格納する

`Box<Unit>` のフィールドには `()` を渡します。`Unit` は `Copy` を満たすので、この例の `Box<Unit>` はコピー後も元の値を使えます。2つのフィールドは等しく、終了値は1です。

<!-- gt-example: unit_box -->
```cytlus
struct Box<T> { value: T }
fn main() -> i32 {
    let cell = Box::<Unit> { value: () };
    let copy: Box<Unit> = cell;
    if cell.value == copy.value { return 1; }
    return 0;
}
```

## 主要な拒否例

型が決まらない場所では、enumの型引数を省略できません。payloadからは推論しないので、`let value: Maybe<i32>`のように型注釈を付けるか、`Maybe::<i32>::Some(1)`と書いてください。

<!-- gt-example: omitted -->
```cytlus
enum Maybe<T> { None, Some(T) }
fn main() { let value = Maybe::Some(1); }
```

異なる具体化の値を渡せません。

<!-- gt-example: mismatch -->
```cytlus
struct Box<T> { value: T }
fn take(value: Box<bool>) {}
fn main() { take(Box::<i32> { value: 1 }); }
```

patternの型引数は禁止です。

<!-- gt-example: pattern_arguments -->
```cytlus
enum Maybe<T> { None, Some(T) }
fn main() -> i32 {
    return match(Maybe::<i32>::Some(1)) { Maybe::<i32>::Some(n) => n, Maybe::None() => 0 };
}
```

move値は代入先へ移動し、元の変数は再使用できません。

<!-- gt-example: reused_move -->
```cytlus
#[move] struct Owned { value: i32 }
struct Box<T> { value: T }
fn main() -> i32 {
    let value = Box::<Owned> { value: Owned { value: 3 } };
    let moved = value;
    return value.value.value;
}
```

必要な型引数が増え続ける定義は、具体化を要求した時点で有限の診断により拒否します。値として直接・間接に自分自身を含む型も別の包含循環検査で拒否します。

<!-- gt-example: growth -->
```cytlus
struct Grow<T> { value: Grow<[T; 1]> }
fn take(value: Grow<i32>) {}
```

generic型のC ABI公開は未提供です。templateの`#[repr(C)]`、具体化を含む`#[repr(C)]` field、`extern "C"`/`#[export]`の直接・間接のsignatureは拒否します。以下はtemplate自体の拒否例です。

<!-- gt-example: abi -->
```cytlus
#[repr(C)] struct Box<T> { value: T }
fn main() {}
```

## 未提供のgeneric構文

[汎用関数の仕様](LANGUAGE_SPEC.md#汎用関数)に従い、関数への型仮引数を宣言できます。推論用 `_`、既定型引数、型仮引数を持つトレイト、struct/enumの境界、const generics、特殊化は未対応です。以下はそれぞれ独立した拒否入力です。

<!-- gt-example: inferred_argument -->
```cytlus
struct Box<T> { field: T } fn test(x: Box<_>) {}
```

<!-- gt-example: default_argument -->
```cytlus
struct Box<T = i32> { field: T }
```

<!-- gt-example: trait -->
```cytlus
trait Total<T> {}
```

<!-- gt-example: bound -->
```cytlus
struct Box<T: Total> { field: T }
```

<!-- gt-example: const_argument -->
```cytlus
struct Items<const N: i32> { value: i32 }
```

<!-- gt-example: specialization -->
```cytlus
struct Box<T> { field: T } impl Box<i32> {}
```

型の `impl` を書けるのは、型仮引数を持たないstructやenumです。この例では1行33列目からの `Box<i32>` 全体を指す診断が出ます。[型の関数とメソッド](TRAITS.md#型の関数とメソッド)

```text
error: type impl requires a non-generic struct or enum declared in the same module
```

`trait`を新たな予約語にはしません。通常の識別子として使う次のprogramは終了値4で受理します。既存のCキーワードなどの禁止名は引き続き使えません。

<!-- gt-example: identifiers -->
```cytlus
fn trait(constant: i32) -> i32 { return constant; }
fn main() -> i32 { return trait(4); }
```

## 検証状況

Task 7.2ではgcc/clang × C99/C11/C17/C23 × O0/O2 × hosted/freestandingの32構成で、固定oracleに832観測が一致しました。[実行記録](../.kiro/specs/generic-named-types/verification/task-7.2.md)と[42基準の検証入口](../.kiro/specs/generic-named-types/acceptance-tests.md)を参照してください。文書例はgcc/clangのC11/O2/hostedで検査します。統合回帰と最終審査の状態は[Task 9記録](../.kiro/specs/generic-named-types/verification/task-9.md)へ記載します。正式human承認・merge・releaseは保留です。
