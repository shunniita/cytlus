# トレイト

トレイトは、型が実装する関数の署名をまとめたものです。以下の例を `main.cyt` として保存し、`cytlusc main.cyt > main.c` でCへ変換できます。受理例は `main.c` をGCCまたはClangでビルドして実行すると、記載した終了コードを返します。

## 宣言と実装

トップレベルの `trait` に、末尾が `;` の関数署名を並べます。署名は0個でも構いません。他のモジュールに公開するには `pub trait` と書きます。公開トレイトの署名で名前を参照する型も公開されている必要があります。`trait` と `impl` は関数名や変数名にも使えます。

署名では、引数型に `Self`、`&Self`、`&mut Self` を指定できます。戻り値型に実装対象の型を指定する場合は `Self` と書きます。`Self` を配列や名前付き型の型引数の内側に書くことはできません。

トップレベルの `impl TRAIT for TYPE` に、トレイトの各関数の本体を一つずつ定義します。関数名、引数の数、`Self` を `TYPE` に置き換えた後の引数型と戻り値型を署名に合わせます。引数名は実装側で選べます。トレイトの `impl` 内の関数に `pub`、`const`、`extern`、属性は付けられません。

`impl` の中では `Self` が実装対象の型を表し、型引数の内側など、その具体型を書ける型の位置で使えます。構造体を作るときは `Count { value: 40 }` のように構造体名を書きます。

実装対象には、固定幅整数、`bool`、`char`、`f32`、`f64`、型仮引数のないstructとenum、`Box<i32>` のように具体化した名前付き型、既存の要素型の規則を満たす固定長配列を指定できます。

実装はトレイトを宣言したモジュールか、実装対象の一番外側の名前付き型を宣言したモジュールに置きます。配列では要素型をたどって判定します。固定幅整数など宣言元を持たない型の実装は、トレイトを宣言したモジュールに置きます。同じトレイトと型の組み合わせにつき、プログラム全体で一つの実装を定義できます。

## 境界を付けて呼び出す

汎用関数の型仮引数に `T: Score` や `T: Score + Bonus` と書きます。`pub fn` の境界には公開トレイトを指定します。具体型を渡すと、その型が境界に列挙したすべてのトレイトを実装していることをコンパイラが検査します。別の汎用関数に型仮引数を渡すときは、呼び出し先が要求する境界を呼び出し元でも宣言します。

トレイト関数は `Score::<T>::score(a)` のように呼び出します。`::<型>` には、トレイトを実装する具体型か、そのトレイトを境界に持つ型仮引数を一つ指定します。値引数は左から右に各1回評価し、通常の関数呼び出しと同じ所有権と参照の規則を適用します。

<!-- traits-example: combined-bounds -->
```cytlus
trait Score { fn score(value: Self) -> i32; }
trait Bonus { fn bonus(value: Self) -> i32; }

impl Score for i32 {
    fn score(value: Self) -> i32 { return value * 2; }
}

impl Bonus for i32 {
    fn bonus(value: Self) -> i32 { return value + 2; }
}

fn total<T: Score + Bonus>(a: T, b: T) -> i32 {
    return Score::<T>::score(a) + Bonus::<T>::bonus(b);
}

fn main() -> i32 {
    return total::<i32>(15, 10);
}
```

終了コードは42です。

非修飾の組み込み境界名は、汎用関数の宣言モジュールに同名トレイトがあればそのトレイトを指し、可視性も通常どおり検査します。同名の型・関数・定数・importだけがある場合は組み込み境界を指します。`support.Copy` のような修飾名は、直接importしたモジュールの公開トレイトを指します。

組み込み境界の充足はコンパイラが型ごとに判定します。`impl Copy for X` のように非修飾名で明示実装できるのは、`impl` を置いたモジュールに同名トレイトがある場合です。組み込み境界はトレイトパスやメソッドの探索には参加しません。たとえば同名トレイトのない `enum Copy<T> { Make(T) }` では、`Copy::<i32>::Make(42)` はenumのコンストラクタです。[組み込み境界の対象型と操作](GENERIC_FUNCTIONS.md#組み込み境界)

`char` は組み込み境界 `Copy`・`Eq`・`Ord` を満たします。`T: Copy + Ord` の汎用関数に `char` を渡せます。

## 別のモジュールのトレイトを使う

直接importしたモジュールの公開トレイトには、境界や実装でも `support.Counter` のようにモジュール名を付けます。呼び出しは `support.Counter::<Count>::get(&count)` と書きます。実装のための個別のimportは不要です。

次の二つのファイルを同じディレクトリに保存します。まず `support.cyt` を作ります。

<!-- traits-example: counter-trait -->
```cytlus
pub trait Counter {
    fn new(value: i32) -> Self;
    fn add(count: &mut Self, amount: i32);
    fn get(count: &Self) -> i32;
}
```

次に `main.cyt` を作ります。

<!-- traits-example: qualified-call -->
```cytlus
import support;

struct Count { value: i32 }

impl support.Counter for Count {
    fn new(value: i32) -> Self { return Count { value: value }; }
    fn add(count: &mut Self, amount: i32) { count.value += amount; }
    fn get(count: &Self) -> i32 { return count.value; }
}

fn main() -> i32 {
    let mut count = support.Counter::<Count>::new(40);
    support.Counter::<Count>::add(&mut count, 2);
    return support.Counter::<Count>::get(&count);
}
```

終了コードは42です。

## 型の関数とメソッド

型仮引数を持たないstructやenumには、型を宣言したモジュールのトップレベルで `impl TYPE { ... }` を書けます。空のブロックや複数のブロックも書けます。同じ型には同名の関数を一つだけ定義できます。

第1仮引数の型が `Self`、`&Self`、`&mut Self` なら、`p.shift(7)` のようにドットの左の式をレシーバとして渡せます。`Self` の位置には対象の型名も書けます。括弧の中には第2引数以降を書きます。生成関数など、レシーバを取らない関連関数も宣言できます。型の関数に `const`、`extern`、属性、型仮引数は付けられません。

<!-- traits-example: type_impl -->
```cytlus
struct Point { x: i32 }

impl Point {
    fn shift(point: Self, delta: i32) -> Self { return Point { x: point.x + delta }; }
    fn coordinate(point: Self) -> i32 { return point.x; }
}

fn make() -> Point { return Point { x: 35 }; }

fn main() -> i32 {
    return make().shift(7).coordinate();
}
```

終了コードは42です。

### 呼び出し先の選び方

レシーバの型で関数を探します。レシーバが `&T` や `&mut T` の参照仮引数なら、参照先の `T` で探します。

1. 型の `impl` に同名のレシーバ付き関数があれば、その関数を選びます。公開性や引数の検査で誤りが見つかれば、その関数について診断します。
2. レシーバ付きの型の関数がなければ、呼び出し元のモジュールが宣言したトレイトと、直接importしたモジュールの公開トレイトを調べます。同名の関数の第1引数が `Self`、`&Self`、`&mut Self` のいずれかで、レシーバの型が実装しているトレイトが候補になります。実装元のモジュールを直接importする必要はありません。候補が一つならその関数を選び、複数なら候補名を示す診断が出ます。使うトレイトを指定するには `Score::<Counter>::score(&c)` のように呼び出します。
3. 候補がなければ、structの同名フィールドがある場合はフィールドを呼び出したときと同じ診断が出ます。たとえばフィールドが `i32` なら `` `i32` is not callable `` と表示されます。同名フィールドもなければ、メソッドが見つからないという診断が出ます。

次の例では `c.add(5)` と `c.get()` が型の関数を呼び、`item.score()` がトレイトの関数を呼びます。

<!-- traits-example: introduction -->
```cytlus
trait Score { fn score(value: &Self) -> i32; }

struct Counter { value: i32 }

impl Counter {
    fn add(counter: &mut Self, amount: i32) { counter.value = counter.value + amount; }
    fn get(counter: &Self) -> i32 { return counter.value; }
}

impl Score for Counter {
    fn score(value: &Counter) -> i32 { return value.value * 2; }
}

fn double_score<T: Score>(item: &T) -> i32 { return item.score(); }

fn main() -> i32 {
    let mut c = Counter { value: 10 };
    c.add(5);
    c.add(1);
    return c.get() + double_score::<Counter>(&c) - 6;
}
```

終了コードは42です。

### モジュールをまたぐ呼び出し

型の関数を別のモジュールから呼ぶには `pub fn` と書きます。公開署名で名前を参照する型も公開する必要があります。次の3ファイルを同じディレクトリに保存します。

`east.cyt`

<!-- traits-example: module_names-east -->
```cytlus
pub struct Point { x: i32 }

impl Point {
    pub fn value(point: &Self) -> i32 { return point.x; }
    pub fn unused(point: &Self) -> i32 { return point.x; }
}

pub fn make() -> Point { return Point { x: 11 }; }
```

`west.cyt`

<!-- traits-example: module_names-west -->
```cytlus
pub struct Point { x: i32 }

impl Point {
    pub fn value(point: &Self) -> i32 { return point.x; }
}

pub fn make() -> Point { return Point { x: 17 }; }
```

`main.cyt`

<!-- traits-example: module_names -->
```cytlus
import east;
import west;

pub struct Point { x: i32 }

impl Point {
    pub fn unused(point: &Self) -> i32 { return point.x; }
}

fn value() -> i32 { return 3; }

fn main() -> i32 {
    let east_point = east.make();
    let west_point = west.make();
    return east_point.value() + east_point.value() + west_point.value() + value();
}
```

終了コードは42です。

### 値渡しと再借用

| 第1引数の型 | レシーバの渡し方 |
|---|---|
| `Self` | 値で渡します。copy型はコピーし、所有するmove型は消費します。関数の戻り値を受け取って `make().shift(7).coordinate()` のように続けて呼び出せます。参照仮引数から値で渡せるのは、参照先がcopy型の場合です。 |
| `&Self` | `&x` と同じ規則で共有借用します。`&T` と `&mut T` の参照仮引数は共有で再借用します。 |
| `&mut Self` | `&mut x` と同じ規則で可変借用します。参照仮引数を可変で再借用できるのは `&mut T` の場合です。 |

借用するレシーバには、変数や `a.b`、`xs[i]` など、明示的な参照引数で借用できる場所を指定します。`&Self` のメソッドに `make().get()` のような一時値を渡したり、`&mut Self` のメソッドに不変の変数や読み取り専用スライスの要素を渡したりすると診断されます。レシーバと明示引数にも通常の引数と同じ借用の重なりの規則が適用されます。

<!-- traits-example: reborrow -->
```cytlus
struct Counter { value: i32 }

impl Counter {
    fn bump(counter: &mut Self) { counter.value += 1; }
    fn read(counter: &Self) -> i32 { return counter.value; }
    fn copy_value(counter: Self) -> i32 { return counter.value; }
}

fn copy_through_reference(counter: &Counter) -> i32 { return counter.copy_value(); }

fn adjust(counter: &mut Counter) -> i32 {
    counter.bump();
    return counter.read() + copy_through_reference(&counter);
}

fn main() -> i32 {
    let mut counter = Counter { value: 20 };
    return adjust(&mut counter);
}
```

終了コードは42です。

レシーバを先に評価し、明示引数を左から右に各1回評価します。借用では添字を含めて場所を先に求めます。添字が範囲外になったり、`?` で早期返却したりすると、後続の引数は評価しません。

<!-- traits-example: indexed_option -->
```cytlus
struct Counter { value: i32 }
struct Row { counters: [Counter; 2] }

impl Counter {
    fn add(counter: &mut Self, amount: i32) { counter.value += amount; }
    fn get(counter: &Self) -> i32 { return counter.value; }
}

fn row() -> i32 { return 0; }
fn column() -> std.Option<i32> { return std.Option::<i32>::Some(1); }
fn amount() -> i32 { return 12; }

fn read() -> std.Option<i32> {
    let mut rows: [Row; 1] = [Row { counters: [Counter { value: 10 }, Counter { value: 30 }] }];
    rows[row()].counters[column()?].add(amount());
    return std.Option::<i32>::Some(rows[row()].counters[column()?].get());
}

fn main() -> i32 {
    return match (read()) {
        std.Option::Some(value) => value,
        std.Option::None() => 0
    };
}
```

終了コードは42です。

`defer` では、後始末を実行するときにレシーバと引数を評価します。実行までの間は、レシーバや添字、引数が使うmove型の値も通常の `defer` と同じ規則で保護します。

<!-- traits-example: deferred_index -->
```cytlus
struct Counter { value: i32 }

impl Counter {
    fn add(counter: &mut Self, amount: i32) { counter.value += amount; }
}

fn index(value: i32) -> i32 { return value; }
fn amount(value: i32) -> i32 { return value; }

fn main() -> i32 {
    let mut counters: [Counter; 2] = [Counter { value: 10 }, Counter { value: 20 }];
    let mut active = 0;
    let mut increment = 1;
    if true {
        defer counters[index(active)].add(amount(increment));
        active = 1;
        increment = 12;
        counters[1].value = 30;
    }
    return counters[1].value;
}
```

終了コードは42です。

### `next` で反復する

型仮引数を持たないstructやenumの `impl` に `fn next(receiver: &mut Self) -> std.Option<ITEM>` を定義すると、`for PATTERN in EXPR { ... }` でその型を走査できます。引数は可変参照一つで、`Self` の位置には型名も書けます。戻り値には同梱の `std.Option` を使います。`import std;` は不要です。別のモジュールから走査するには `next` を `pub fn` にします。

ループは反復元を開始時に一度評価し、各回の判定で `next` を直接呼び出します。反復元が可変な場所なら、借用は呼び出しが終わるまで続き、変更は元の場所に残ります。一時値はループ用の可変ローカルに保持します。`Some(item)` が返るたびに、反駁不能な `let` パターンと同じ規則で `item` を本体に束縛します。`None()` が返るとループを終了します。評価順や `break;`、`continue;` での後始末は[言語仕様のイテレータのfor-each](LANGUAGE_SPEC.md#イテレータのfor-each)を参照してください。

次の例では、`next` が13、14、15を順に返し、`counter.value` が16に達すると `None()` を返します。

<!-- traits-example: iterator-for-introduction -->
```cytlus
struct Counter { value: i32 }

impl Counter {
    fn next(counter: &mut Self) -> std.Option<i32> {
        if counter.value == 16 { return std.Option::<i32>::None(); }
        let value = counter.value;
        counter.value += 1;
        return std.Option::<i32>::Some(value);
    }
}

fn main() -> i32 {
    let mut counter = Counter { value: 13 };
    let mut total = 0;
    for n in counter {
        total += n;
    }
    if counter.value != 16 { return 1; }
    return total;
}
```

終了コードは42です。

#### イテレータの拒否例

型の `impl` に `next` がなければ、反復元を指す診断が出ます。

<!-- traits-example: iterator-for-missing-next -->
```cytlus
struct Cursor { value: i32 }

fn main() -> i32 {
    let mut cursor = Cursor { value: 0 };
    for _ in cursor {}
    return 0;
}
```

```text
error: `Cursor` has no type function `next`
 --> main.cyt:5:14
  |
5 |     for _ in cursor {}
  |              ^^^^^^
```

不変の変数からは `next` に渡す可変参照を作れません。

<!-- traits-example: iterator-for-immutable-source -->
```cytlus
struct Cursor { value: i32 }

impl Cursor {
    fn next(cursor: &mut Self) -> std.Option<bool> {
        return std.Option::<bool>::Some(cursor.value == 0);
    }
}

fn main() -> i32 {
    let cursor = Cursor { value: 0 };
    for _ in cursor {}
    return 0;
}
```

```text
error: cannot create mutable reference to immutable place `cursor`
  --> main.cyt:11:14
   |
11 |     for _ in cursor {}
   |              ^^^^^^
```

`true` だけにマッチするパターンでは、`false` の場合にマッチしないことを示す診断が出ます。

<!-- traits-example: iterator-for-refutable-pattern -->
```cytlus
struct Cursor { value: i32 }

impl Cursor {
    fn next(cursor: &mut Self) -> std.Option<bool> {
        return std.Option::<bool>::Some(cursor.value == 0);
    }
}

fn main() -> i32 {
    let mut cursor = Cursor { value: 0 };
    for true in cursor {}
    return 0;
}
```

```text
error: refutable pattern in `let` binding: `false` is not covered
  --> main.cyt:11:9
   |
11 |     for true in cursor {}
   |         ^^^^
```

### 境界付きの汎用関数から呼び出す

`T: Score` のような境界があれば、`T` の値や `&T`、`&mut T` の参照仮引数から `item.score()` と書けます。型仮引数に対しては、境界に含まれるトレイトの中から関数を宣言時に選びます。関数が一度も具体化されない場合も検査します。参照仮引数の参照先を第1引数 `Self` に値渡しするには、組み込みの `Copy` 境界が必要です。

次の例では `point.score(1)` が `impl Point` の関数を呼び、`score::<Point>(&point)` の中の `item.score(bonus())` が宣言時に選んだ `Score` の実装を呼びます。

<!-- traits-example: generic_selection -->
```cytlus
trait Score { fn score(item: &Self, bonus: i32) -> i32; }
struct Point { value: i32 }
enum Mark { Set(i32) }

impl Point {
    fn score(item: &Self, bonus: i32) -> i32 { return item.value + bonus; }
}

impl Score for Point {
    fn score(item: &Point, bonus: i32) -> i32 { return item.value * 2 + bonus; }
}

impl Score for Mark {
    fn score(item: &Mark, bonus: i32) -> i32 {
        return match (item) { Mark::Set(n) => n + bonus };
    }
}

fn bonus() -> i32 { return 2; }
fn score<T: Score>(item: &T) -> i32 { return item.score(bonus()); }

fn main() -> i32 {
    let point = Point { value: 10 };
    let mark = Mark::Set(7);
    return point.score(1) + score::<Point>(&point) + score::<Mark>(&mark);
}
```

終了コードは42です。

### 組み込み境界とトレイトを組み合わせる

`T: Copy + Score` は、コピー可能で `Score` を実装する型を受け取ります。`Score` の `score` は第1引数を `Self` で受け取ります。`Score::<T>::score(shared)` と `shared.score()` は `&T` の参照先をコピーし、`Score::<T>::score(unique)` と `unique.score()` は `&mut T` の参照先をコピーします。どの呼び出しも宣言時に `Score` を選び、`T` を `Point` に置き換えた後に `impl Score for Point` の関数を呼びます。

<!-- traits-example: builtin-bounds-mixed -->
```cytlus
trait Score { fn score(x: Self) -> i32; }
struct Point { value: i32 }
impl Point { fn score(x: Self) -> i32 { return x.value + 100; } }
impl Score for Point { fn score(x: Self) -> i32 { return x.value; } }
fn combined<T: Copy + Score>(shared: &T, unique: &mut T) -> i32 {
    return Score::<T>::score(shared) + shared.score() + Score::<T>::score(unique) + unique.score();
}
fn main() -> i32 {
    let shared = Point { value: 10 };
    let mut unique = Point { value: 11 };
    return combined::<Point>(&shared, &mut unique);
}
```

終了コードは42です。

## 算術境界

`scale_sum` は `Add` で2値を加え、`Mul` で合計に `factor` を掛けて格納します。`i32` は両方の境界を満たします。この例は[実行行列の `arithmetic-bounds-introduction`](../tests/arithmetic_bounds/matrix/inventory.json) でも検査します。

<!-- traits-example: arithmetic-bounds-introduction -->
```cytlus
fn scale_sum<T: Add + Mul>(x: T, y: T, factor: T) -> T {
    let mut total = x + y;
    total *= factor;
    return total;
}

fn main() -> i32 {
    return scale_sum::<i32>(10, 4, 3);
}
```

終了コードは42です。

`Add`、`Sub`、`Mul`、`Div` は固定幅整数8型と `f32`、`f64` が満たし、順に `+`、`-`、`*`、`/` と対応する複合代入を使えます。`Rem` の `%` と `%=` は整数8型、`Neg` の単項 `-` は符号付き整数4型と `f32`、`f64` で使えます。

直接オペランドにした所有変数は計算後も使えます。参照先・要素・フィールドから `T` を読み取る場合や、複合代入で更新する場合は `Copy` も必要です。複合代入は書き込み可能な場所に対して行い、式文とC形式 `for` の初期化節・更新節で使えます。

具体化後の二項演算は左辺、右辺の順に一度ずつ評価し、複合代入は場所の確定と検査、旧値の読み取り、右辺、演算、格納の順で実行します。整数の範囲外の結果・ゼロ除数・符号付き最小値と `-1` の除算と剰余、浮動小数点の正負ゼロによる除算では停止します。浮動小数点の丸めと特殊値は具体型の規則に従います。[型と評価の規則](LANGUAGE_SPEC.md#型仮引数に対する算術)

組み込み算術境界への `impl` や利用者定義型の演算子オーバーロードはできません。同名の利用者定義トレイトは、それ自身が宣言する関数に使えます。ビット演算、シフト、型変換、`wrapping_*`・`checked_*`・`saturating_*` は型仮引数に対して使えません。

### 算術境界の拒否例

`T` に組み込み `Add` がなければ、`twice` が呼ばれなくても `+` の左右の `x` に診断が1件ずつ出ます。

<!-- traits-example: arithmetic-bounds-missing-bound -->
```cytlus
fn twice<T>(x: T) -> T {
    return x + x;
}

fn main() -> i32 {
    return 0;
}
```

```text
error: `+` does not accept `T`
 --> main.cyt:2:12
  |
2 |     return x + x;
  |            ^

error: `+` does not accept `T`
 --> main.cyt:2:16
  |
2 |     return x + x;
  |                ^
```

`bool` は組み込み `Add` を満たさないため、`twice::<bool>(true)` の呼び出し箇所に診断が1件出ます。

<!-- traits-example: arithmetic-bounds-ineligible-type -->
```cytlus
fn twice<T: Add>(x: T) -> T {
    return x + x;
}

fn main() -> i32 {
    twice::<bool>(true);
    return 0;
}
```

```text
error: `bool` does not satisfy built-in bound `Add`
 --> main.cyt:6:5
  |
6 |     twice::<bool>(true);
  |     ^^^^^^^^^^^^^^^^^^^
```

## 関連関数の呼び出し例

型の `impl` にある関数は、レシーバの有無にかかわらず `TYPE::f(args)` で呼び出せます。パス呼び出しでは第1引数から明示します。第1仮引数が `&Self` なら、ローカル値 `p` を渡すときは `Point::read(&p)` と書きます。参照仮引数は通常の参照引数の規則で転送できます。引数は左から1回ずつ評価します。

`TYPE` が既存の規則でトレイト名として解決される場合は、トレイトのパス呼び出しが優先されます。型引数の個数が不正でも、トレイトの呼び出しとして診断します。型として解決した `E::V(args)` や `module.E::V(args)` は、`V` が列挙子ならコンストラクタになります。同じenumの型の `impl` には列挙子と同名の関数を宣言できません。

`Self::f(args)` は型またはトレイトの `impl` 内で、実装対象型自身の `impl` の関数を探します。呼び出し元のモジュールからアクセスできる関数を呼べます。

### 型名で呼び出す

`Point::new(42)` は座標42の点を作ります。`Point::origin()` は同じ実装ブロックの `Self::new(0)` を呼んで原点を作ります。`Point::coordinate(&p)` では参照を明示し、`origin.coordinate()` ではドット呼び出しで原点を共有借用します。

<!-- traits-example: associated-introduction -->
```cytlus
struct Point { x: i32 }

impl Point {
    fn new(x: i32) -> Self { return Point { x: x }; }
    fn origin() -> Self { return Self::new(0); }
    fn coordinate(point: &Self) -> i32 { return point.x; }
}

fn main() -> i32 {
    let p = Point::new(42);
    let origin = Point::origin();
    return Point::coordinate(&p) - origin.coordinate();
}
```

終了コードは42です。

### 直接importした型の関数を呼び出す

`support.Point::new(42)` で点を作り、`support.Point::read(&p)` で座標を読みます。`support.cyt` と `main.cyt` を同じディレクトリに保存します。

`support.cyt`

<!-- traits-example: associated-import-support -->
```cytlus
pub struct Point { x: i32 }

impl Point {
    pub fn new(x: i32) -> Self { return Point { x: x }; }
    pub fn read(point: &Self) -> i32 { return point.x; }
}
```

`main.cyt`

<!-- traits-example: associated-import -->
```cytlus
import support;

fn main() -> i32 {
    let p = support.Point::new(42);
    return support.Point::read(&p);
}
```

終了コードは42です。

### トレイトの実装から型の関数を呼び出す

`impl Answer for Point` の中の `Self::value()` は、`impl Point` に定義した関数を呼び出します。

<!-- traits-example: associated-trait-self -->
```cytlus
trait Answer { fn read() -> i32; }

struct Point {}

impl Point {
    fn value() -> i32 { return 42; }
}

impl Answer for Point {
    fn read() -> i32 { return Self::value(); }
}

fn main() -> i32 {
    return Answer::<Point>::read();
}
```

終了コードは42です。

### 列挙子を作り、型の関数で中の値を取り出す

`E::V(42)` で列挙子を作ります。`E::payload` は `E::V(n)` のパターンで中の値を取り出します。

<!-- traits-example: associated-enum -->
```cytlus
enum E { V(i32) }

impl E {
    fn payload(value: Self) -> i32 {
        return match (value) { E::V(n) => n };
    }
}

fn main() -> i32 {
    return E::payload(E::V(42));
}
```

終了コードは42です。

## 出力用トレイト `io.Print`

hostedの同梱モジュール `io` は、次の公開トレイトを持ちます。`io.print` などの出力操作の概要は[言語仕様](LANGUAGE_SPEC.md#標準出力と標準エラーへの出力)を参照してください。

`pub trait Print { fn write(value: &Self, dest: Stream) -> std.Result<Unit, Error>; }`

`f32`・`f64` の有限値は、同じ型へ読み戻せる最短表記で出力します。通常表記の整数値には `.0` が付き、最短表記の10進指数が `-5` 未満または `15` より大きければ指数表記になります。特殊値は `NaN`・`inf`・`-inf`・`0.0`・`-0.0` です。[整形規則と実行例](LANGUAGE_SPEC.md#出力できる値)を参照してください。

固定幅整数8型、`f32`、`f64`、`bool`、`char`、`str` の実装は `io` にあります。利用者のstructやenumを出力するには、その型を宣言したモジュールに `impl io.Print for TYPE` を書き、`fn write(value: &Self, dest: io.Stream) -> std.Result<Unit, io.Error>` を定義します。実装したstructとenumは、標準出力・標準エラーのどちらの出力操作にも渡せます。`str` を実装対象にできるのは同梱 `io` の `Print` だけで、利用者のトレイトを `str` に実装することはできません。

実装の中では、引数の `dest` に書きます。テキストの断片は `io.write_str(text, dest)`、バイト列は `io.write_bytes(&data, dest)`、出力できる型のフィールドは `io.Print::<i32>::write(&p.x, dest)` のように書けます。各出力の失敗は `?` で呼び出し元へ返します。出力操作は1回の呼び出しで実装を1回だけ呼び、`Err` が返っても再実行しません。改行付きの出力では、実装が成功した場合に限り改行を追加します。

汎用関数で出力するには、型仮引数に `T: io.Print` の境界を付け、`io.Print::<T>::write(&x, dest)` を呼びます。参照の仮引数を渡すときも `&x` と明示的に再借用します。境界を付けた汎用関数には、固定幅整数8型、`f32`、`f64`、`bool`、`char`、`str` と、`io.Print` を実装したstructとenumを渡せます。`&[u8]` は型引数に使えないので、`io.print_bytes` などで直接出力します。

<!-- io-example: io-traits-point -->
```cytlus
import io;

struct Point { name: [u8; 1], x: i32, y: i32 }
enum Color { Red, Blue }

impl io.Print for Point {
    fn write(p: &Self, dest: io.Stream) -> std.Result<Unit, io.Error> {
        io.write_bytes(&p.name, dest)?;
        io.write_str("(", dest)?;
        io.Print::<i32>::write(&p.x, dest)?;
        io.write_str(", ", dest)?;
        io.Print::<i32>::write(&p.y, dest)?;
        return io.write_str(")", dest);
    }
}

impl io.Print for Color {
    fn write(c: &Self, dest: io.Stream) -> std.Result<Unit, io.Error> {
        return match (c) {
            Color::Red() => io.write_str("red", dest),
            Color::Blue() => io.write_str("blue", dest),
        };
    }
}

fn labeled<T: io.Print>(label: str, x: &T) -> std.Result<Unit, io.Error> {
    io.print(label)?;
    io.Print::<T>::write(&x, io.Stream::Out())?;
    return io.println();
}

fn show() -> std.Result<Unit, io.Error> {
    let p = Point { name: [65], x: 3, y: -4 };
    let c = Color::Blue();
    let n: u8 = 255;
    labeled("point=", &p)?;
    labeled("color=", &c)?;
    labeled("count=", &n)?;
    let fraction: f32 = 0.1;
    let whole: f64 = 1.0;
    labeled("fraction=", &fraction)?;
    labeled("whole=", &whole)?;
    return io.eprintln(p);
}

fn main() -> i32 {
    return match (show()) {
        std.Result::Ok(_) => 0,
        std.Result::Err(_) => 1,
    };
}
```

終了コードは0です。標準出力は次のとおりです。行末は環境標準の改行です。

```text
point=A(3, -4)
color=blue
count=255
fraction=0.1
whole=1.0
```

標準エラーは次のとおりです。行末は環境標準の改行です。

```text
A(3, -4)
```

move型の値を出力した後も使うには、`io.print_ref(&item)` や `io.println_ref(&item, io.Newline::Native())` のように共有借用を渡します。`println_ref` 系は改行の指定を省略できないので、環境標準の改行も `io.Newline::Native()` と明示します。[言語仕様の例](LANGUAGE_SPEC.md#move型の値と借用)

`io.print_ref` などの出力操作は汎用関数です。ある型の `write` の中から、同じ出力操作を別の型で呼ぶと、既存の汎用関数の再入の規則により拒否されます。フィールドを出力するときは、出力操作を経由せず `io.Print::<T>::write` を直接呼び、渡された `dest` を使います。次の例は `io.print_ref::<Pair>` の実装から `io.print_ref::<i32>` を呼ぶため拒否されます。

<!-- io-example: io-traits-reentry -->
```cytlus
import io;

struct Pair { a: i32, b: i32 }

impl io.Print for Pair {
    fn write(p: &Self, dest: io.Stream) -> std.Result<Unit, io.Error> {
        io.print_ref(&p.a)?;
        io.write_str(",", dest)?;
        return io.Print::<i32>::write(&p.b, dest);
    }
}

fn main() -> i32 {
    let p = Pair { a: 1, b: 2 };
    return match (io.print_ref(&p)) {
        std.Result::Ok(_) => 0,
        std.Result::Err(_) => 1,
    };
}
```

```text
error: generic function re-entry with different type arguments: print_ref::<Pair> (requested at main.cyt:15:19) --[/stdlib/io.cyt:122:12] -> Print::<Pair>::write --[main.cyt:7:9] -> print_ref::<i32>
 --> main.cyt:7:9
  |
7 |         io.print_ref(&p.a)?;
  |         ^^^^^^^^^^^^^^^^^^
```

## 生成C

呼び出し先はコンパイル時に決まり、生成Cでは型やトレイトの実装にある関数を直接呼びます。`impl` の関数は、公開関数も含め、出力の起点から到達するものだけを一度ずつ出力します。本体は未使用でも検査されます。

## 未対応の構文と機能

- トレイト関数をパスで呼ぶときの型引数の推論や省略
- `where` 節、型引数付きstructやenumの型仮引数への境界
- 既定の関数本体、関連型、関連定数、トレイトの継承
- 型仮引数を持つトレイト、トレイト関数、`impl`
- `impl<T> Box<T> { }`、汎用型 `Box` や具体化した `Box<i32>`、`i32` や `[i32; 2]`、`str` などの組み込み型への型の `impl`、タプル型への `impl`
- 型の関数やメソッドの呼び出しでの型引数、`Box::<i32>::new()` のように具体化した汎用型へのパス呼び出し、`T::f()` による境界付き型仮引数からのトレイト呼び出し
- `const` 初期化子・配列長・`const fn` 本体での型の関数やメソッドの呼び出し
- `Box<T>` のように型仮引数を含む型に対する汎用本体でのメソッド呼び出し
- 参照を複数段たどるメソッドの探索、`Deref` 相当の仕組み
- トレイトオブジェクト、動的ディスパッチ
- トレイトのパスをパターンに使うこと

## 拒否例

同じモジュールに `Copy` トレイトがないため、`impl Copy for i32` は組み込み境界への明示実装として拒否されます。

<!-- traits-example: builtin-explicit-impl -->
```cytlus
impl Copy for i32 {}
fn main() {}
```

```text
error: cannot explicitly implement built-in bound `Copy`
 --> main.cyt:1:6
```

`T: Score` だけでは `T` のコピーが保証されないため、参照先を `Self` に値渡しする位置で拒否されます。

<!-- traits-example: builtin-missing-copy -->
```cytlus
trait Score { fn score(x: Self) -> i32; }
fn score_shared<T: Score>(x: &T) -> i32 {
    return Score::<T>::score(x);
}
fn main() {}
```

```text
error: cannot move a value through a reference parameter
 --> main.cyt:3:30
```

境界がない型仮引数でトレイト関数を呼び出すと、汎用関数が未使用でも診断されます。

<!-- traits-example: missing-bound -->
```cytlus
trait Score { fn score(value: Self) -> i32; }
fn read<T>(value: T) -> i32 { return Score::<T>::score(value); }
```

```text
error: type parameter `T` is missing trait bound `Score`
```

境界付き汎用関数に実装のない具体型を渡すと、呼び出し位置で診断されます。

<!-- traits-example: missing-impl -->
```cytlus
trait Score { fn score(value: Self) -> i32; }
fn read<T: Score>(value: T) -> i32 { return Score::<T>::score(value); }
fn main() -> i32 { return read::<i32>(42); }
```

```text
error: `i32` does not implement `Score`
```

実装がトレイトの署名と異なる型を使うと拒否されます。

<!-- traits-example: wrong-signature -->
```cytlus
trait Score { fn score(value: Self) -> i32; }
impl Score for i32 {
    fn score(value: bool) -> i32 { return 0; }
}
```

```text
error: impl function `score` does not match the trait signature
```

トレイト関数の呼び出しには型引数が必要です。

<!-- traits-example: omitted-type -->
```cytlus
trait Score { fn score(value: Self) -> i32; }
impl Score for i32 {
    fn score(value: Self) -> i32 { return value; }
}
fn main() -> i32 { return Score::score(42); }
```

```text
error: trait function call requires exactly one type argument
```

トレイト関数を値として取り出すことはできません。括弧なしでパスを書くと、呼び出しに必要な `(` を要求する診断が出ます。

<!-- traits-example: function-value -->
```cytlus
trait Score { fn score(value: Self); }
fn f<T: Score>() { Score::<T>::score; }
```

```text
error: expected `(` after the variant name, found `;`
```

`const` の初期化式では、トレイト関数を呼び出せません。

<!-- traits-example: const-call -->
```cytlus
trait Score { fn score(value: Self) -> i32; }
impl Score for i32 {
    fn score(value: Self) -> i32 { return value; }
}
const VALUE: i32 = Score::<i32>::score(42);
```

```text
error: constant expressions require a direct const function call
```

構造体の型仮引数には境界を付けられません。

<!-- traits-example: struct-bound -->
```cytlus
trait Score {}
struct Box<T: Score> { value: T }
```

```text
error: expected `>` after the type arguments, found `:`
```

型の `impl` の対象は、そのモジュールで宣言した型仮引数のないstructとenumです。具体化した汎用型に書くと、`Box<i32>` 全体を指す診断が出ます。

<!-- traits-example: inherent-impl -->
```cytlus
struct Box<T> { value: T }
impl Box<i32> {}
```

```text
error: type impl requires a non-generic struct or enum declared in the same module
```

### 型の関数の拒否例

列挙子 `Item` と同じ名前の関数を `impl E` に宣言すると、関数名を指す診断が出ます。

<!-- traits-example: associated-collision -->
```cytlus
enum E { Item }

impl E {
    fn Item(e: Self) {}
}

fn main() {}
```

```text
error: type function `Item` conflicts with variant of enum `E`
 --> main.cyt:4:8
  |
4 |     fn Item(e: Self) {}
  |        ^^^^
```

`Point::read` は共有参照を受け取ります。パス呼び出しでローカル値を渡すには `&p` と書きます。

<!-- traits-example: associated-explicit-reference -->
```cytlus
struct Point { x: i32 }

impl Point {
    fn read(point: &Self) -> i32 { return point.x; }
}

fn main() -> i32 {
    let p = Point { x: 42 };
    return Point::read(p);
}
```

```text
error: reference parameter requires an explicit reference argument with matching access
 --> main.cyt:9:24
  |
9 |     return Point::read(p);
  |                        ^
```

直接importした `support.Point` は公開型です。非公開の関数 `read` を呼び出した箇所と、未定義の引数 `missing` の両方に診断が出ます。

`support.cyt`

<!-- traits-example: associated-private-function-support -->
```cytlus
pub struct Point { x: i32 }

impl Point {
    fn read(point: &Self) -> i32 { return point.x; }
}
```

`main.cyt`

<!-- traits-example: associated-private-function -->
```cytlus
import support;

fn main() -> i32 {
    return support.Point::read(missing);
}
```

```text
error: function `read` is not public in module `support`
 --> main.cyt:4:27
  |
4 |     return support.Point::read(missing);
  |                           ^^^^

error: undefined variable `missing`
 --> main.cyt:4:32
  |
4 |     return support.Point::read(missing);
  |                                ^^^^^^^
```

実装対象の型に `missing` がないため、`Self::missing()` の `Self` に診断が出ます。

<!-- traits-example: associated-unmatched-self -->
```cytlus
struct Point { x: i32 }

impl Point {
    fn origin() -> Self { return Self::missing(); }
}

fn main() {}
```

```text
error: `Self` can only be used as a type here
 --> main.cyt:4:34
  |
4 |     fn origin() -> Self { return Self::missing(); }
  |                                  ^^^^
```

リポジトリのルートで `python3 tests/traits/docs.py` を実行すると、受理例の終了コードと拒否例の診断を確認できます。
