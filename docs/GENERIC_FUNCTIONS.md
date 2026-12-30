# 汎用関数

Cytlusの汎用関数は、同じ処理を異なる型の値に適用できます。以下の例をそれぞれ `main.cyt` として保存し、`cytlusc main.cyt > main.c` でCへ変換してください。gccまたはclangで `main.c` をビルドして実行すると、各例に記載した終了コードを確認できます。

## 型を指定して呼び出す

`fn first<T>(a: T, b: T) -> T` はトップレベルで型仮引数 `T` を宣言します。呼び出しでは `first(40, 99)` のように実引数から型を推論させるか、`first::<i32>(40, 99)` のように全型引数を宣言順に指定します。置換後の仮引数型に従って値を検査し、値引数は左から右に1回ずつ評価します。この例の終了コードは42です。

<!-- gt-example: first -->
```cytlus
fn first<T>(a: T, b: T) -> T {
    let mut result = b;
    result = a;
    return result;
}

fn main() -> i32 {
    let n = first::<i32>(40, 99);
    if first::<bool>(true, false) {
        return n + 2;
    }
    return 1;
}
```

配列や `Box<i32>` のような具体化済みの型も指定できます。汎用関数の本体では `other::<T>(value)` のように型仮引数を渡せます。直接importしたモジュールの公開関数も `support.first(40, 99)` または `support.first::<i32>(40, 99)` で呼び出せます。型引数は全部省略するか、すべてを宣言順に指定します。一部だけの指定、推論用の `_`、既定値、const仮引数、関数値は使えません。

## 実引数から型を決める

`first(40, 99)` のように型引数を省略すると、実引数の型から型引数を決めます。変数や関数の戻り値のほか、`&T`、`&mut T`、`[T; N]`、`std.Option<T>` などの対応する位置も照合します。同じ型仮引数に異なる型が対応すると、矛盾として拒否します。推論後の型検査、境界、具体化、値の評価順は、型引数を明示した場合と同じです。本体で `other(value)` と呼ぶ場合も、`value` の型仮引数 `T` をそのまま推論し、[型引数を検査する時点](#型引数を検査する時点)に従います。

同じ型仮引数に対応する実引数のうち、接尾辞なしの数値リテラル式は、それ以外の実引数から決まった型で検査します。たとえば `std.min(x_u8, 0)` は `u8`、`std.unwrap_or(opt_u8, 0)` は `Option` の中の `u8` を使います。その型仮引数について推論に使う実引数が数値リテラル式だけなら、整数は `i32`、浮動小数点は `f64` になり、両者が混ざると矛盾になります。次の例の終了コードは42です。

<!-- gt-example: inferred -->
```cytlus
fn first<T>(a: T, b: T) -> T {
    let mut result = b;
    result = a;
    return result;
}
fn main() -> i32 {
    let x_u8: u8 = 40;
    let opt_u8 = std.Option::<u8>::None();
    let x_f32: f32 = 1.5;
    if first(1.5, 2.5) != 1.5 { return 1; }
    if std.max(x_f32, -0.5 * 2.0) != x_f32 { return 2; }
    if std.unwrap_or(opt_u8, 2 * 20) != x_u8 { return 3; }
    return (std.min(x_u8, 2 * 50) as i32) + first(2, 3);
}
```

ここでいう整数リテラル式には `42`、`-1`、`(300)`、`2 * 50`、`1 << 2`、`wrapping_add(1, 2)` を含み、浮動小数点では `1.5` や `-0.5 * 2.0` を含みます。`-(1 + 2)` と `-(1.5 + 2.0)` はこの扱いの対象ではなく、推論時にはそれぞれ `i32`、`f64` になります。`if b { 1 } else { 2 }` も対象ではなく、`i32` になります。推論した型の範囲外のリテラルは、明示した場合と同じ位置で拒否します。`std.max(x_u8, 255 + 1)` の加算は、明示した場合と同じく実行時に桁あふれを検査します。

配列リテラル自体からは型引数を決めません。別の実引数から型が決まれば、その型で配列リテラルを検査できます。型が決まっている配列変数からは要素型を推論します。次の例はこの二つと全型引数を明示する書き方を比べ、終了コード42を返します。

<!-- gt-example: array-inference -->
```cytlus
fn row<T: Copy>(values: [T; 2], seed: T) -> [T; 2] {
    return [values[0], seed];
}
fn main() -> i32 {
    let values: [i32; 2] = [40, 99];
    let inferred = row(values, 2);
    let literal = row([40, 99], 2i32);
    let explicit = row::<i32>([40, 99], 2);
    return inferred[0] + literal[1] + explicit[1] - 2;
}
```

型引数を省略したenumの構築も、推論には使いません。`std.unwrap_or(std.Option::None(), limit)` の `T` は、`limit` の型から決まります。[実行例](GENERIC_TYPES.md#構築での型引数の省略)は型引数付きstructとenumのガイドにあります。

型仮引数の出現位置を含む仮引数に渡す場合、値を持たない式や関数値も推論には使わず、型引数を明示した場合と同じ診断で拒否します。具体的な関数型を宣言した仮引数へのコールバックの受け渡しは、通常の規則に従います。代入先、戻り値の位置、外側の仮引数などの期待型は推論に使わず、内側の呼び出しも独立して型を決めます。戻り型にだけ現れる型仮引数は、次のように明示してください。この例の終了コードは42です。

<!-- gt-example: explicit-return -->
```cytlus
fn empty<T>() -> std.Option<T> { return std.Option::<T>::None(); }
fn main() -> i32 {
    let value: std.Option<u8> = empty::<u8>();
    return std.unwrap_or(value, 42) as i32;
}
```

[推論できない場合と矛盾する場合](#推論できない場合と矛盾する場合)に、期待型を使わない呼び出しを含む拒否例と診断を載せています。型引数付きenumの構築は別の規則で、`let value: std.Option<u8> = std.Option::None();` のように、[代入先や戻り値の型から型引数を決められます](GENERIC_TYPES.md#構築での型引数の省略)。型引数付きstructの構築には全型引数が必要です。トレイト関数のパス呼び出しも `Score::<T>::score(value)` の形式を使います。

## Unit を渡す

`id(())` と `id(u())` はどちらも `id::<Unit>(())` と同じ型で呼び出します。`u` は引数なしの関数で、正常に戻ると値は `()` です。`unwrap` では `std.Option<Unit>` の中身と第2引数がともに `T = Unit` を示します。`Unit` は `Copy` と `Eq` を満たすので、次の例の終了値は1です。

<!-- gt-example: unit_inference -->
```cytlus
fn id<T>(x: T) -> T { return x; }
fn u() {}
fn unwrap<T>(x: std.Option<T>, fallback: T) -> T {
    return match (x) { std.Option::Some(v) => v, std.Option::None() => fallback };
}
fn same<T: Copy + Eq>(x: T) -> bool { return x == x; }
fn main() -> i32 {
    let a = id(());
    let b = id(u());
    let c = id::<Unit>(());
    let d = unwrap(std.Option::<Unit>::Some(a), b);
    if same(d) && d == c { return 1; }
    return 0;
}
```

`Unit` は `Ord` を満たしません。次の例では2行13列の `less` に境界違反の診断が出ます。

<!-- gt-example: unit_ord -->
```cytlus
fn less<T: Ord>(a: T, b: T) -> bool { return a < b; }
fn main() { less((), ()); }
```

代入は値を生成しないため、`id(x = 1)` は拒否されます。同じ `T` に `()` と整数を渡すと型が矛盾します。実引数から型が決まらない場合は型引数を明示します。`&Unit` と `&mut Unit` は使えません。関数値 `u` 自体を渡す `id(u)` も拒否されます。

## 長さを固定して要素の型を変える

3列の行を扱うときは、列数を定数にして、要素の型だけを型引数にできます。`row::<i32>` の引数は `[i32; 3]` です。長さを `1 + 2` と書いた配列も渡せます。2要素の配列を渡すと、呼び出し箇所で長さの違いを診断します。

<!-- gt-example: fixed_row -->
```cytlus
const COLUMNS: i32 = 3;

struct Row<T> { values: [T; COLUMNS] }

fn row<T>(values: [T; COLUMNS]) -> Row<T> {
    return Row::<T> { values: values };
}

fn main() -> i32 {
    let readings: [i32; 1 + 2] = [4, 8, 9];
    let sample = row::<i32>(readings);
    return sample.values[0] + sample.values[2];
}
```

この例の終了コードは13です。長さの異なる配列を同じ関数で扱う場合は、仮引数を[`&[T]`や`&mut [T]`](LANGUAGE_SPEC.md#要素型によらない関数にスライスを渡す)にします。

## 標準Optionの値を取り出す

この例では `unwrap_or` を自分で定義します。同じ操作を行う同梱関数については[標準ライブラリの取り出しと変換](STD.md#取り出しと変換)を参照してください。

`unwrap_or` は `Some` の値を取り出し、`None` の場合は代わりの値を返します。所有matchでは、move型の値を格納したenum全体を消費します。この例は `i32` の `None` から2、move型 `Owned` の `Some` から40を得て、終了コード42を返します。

<!-- gt-example: unwrap_or -->
```cytlus
#[move]
struct Owned { value: i32 }

fn unwrap_or<T>(option: std.Option<T>, fallback: T) -> T {
    return match(option) {
        std.Option::Some(value) => value,
        std.Option::None() => fallback
    };
}

fn main() -> i32 {
    let n = unwrap_or::<i32>(std.Option::<i32>::None(), 2);
    let owned = unwrap_or::<Owned>(
        std.Option::<Owned>::Some(Owned { value: 40 }),
        Owned { value: 99 }
    );
    return n + owned.value;
}
```

## 本体で使える操作

本体は未使用でも検査されます。型仮引数 `T` の値は、束縛・代入・引数渡し・返却に使えます。算術や比較には対応する組み込み境界が必要です。変換、フィールドアクセス、添字、matchを `T` の値に直接適用することはできません。`Box<T>` の固定型フィールドなど、型や構造から利用できると分かる操作は使えます。

## 組み込み境界

`T: Copy + Ord` のように `+` で境界を組み合わせます。具体型は列挙したすべての境界を満たす必要があります。

| 境界 | 本体で使える操作 | 境界を満たす型引数 |
|---|---|---|
| `Copy` | 値のコピー | copy型。固定幅整数、`f32`、`f64`、`bool`、`char`、`str`、コピーできるstruct、enum、固定長配列 |
| `Eq` | `==`、`!=` | `i8`、`i16`、`i32`、`i64`、`u8`、`u16`、`u32`、`u64`、`f32`、`f64`、`bool`、`char`、`str` |
| `Ord` | `==`、`!=`、`<`、`<=`、`>`、`>=` | 8つの固定幅整数型、`f32`、`f64`、`char`、`str` |
| `Add`、`Sub`、`Mul`、`Div` | 順に `+` と `+=`、`-` と `-=`、`*` と `*=`、`/` と `/=` | 8つの固定幅整数型、`f32`、`f64` |
| `Rem` | `%`、`%=` | 8つの固定幅整数型 |
| `Neg` | 単項 `-` | `i8`、`i16`、`i32`、`i64`、`f32`、`f64` |
| `Float` | なし。型引数を浮動小数点型に限る。演算には上の境界を併記する | `f32`、`f64` |

非修飾の組み込み境界名は、関数を宣言するモジュールに同名トレイトがあれば、そのトレイトとして解決します。同名の型・関数・定数・importだけがある場合は組み込み境界になります。`module.Add` のような修飾名には、通常のトレイトの名前解決と可視性の規則を適用します。同じ境界を二度指定すると拒否されます。組み込み `Ord` は組み込み `Eq` を満たし、`Eq + Ord` と併記できます。

`Copy + Score` のようにトレイトとも組み合わせられます。この場合、具体型はコピー可能であり、`Score` を実装している必要があります。本体から `Score::<T>::score(x)` のようにトレイト関数を呼べます。[トレイトの利用ガイド](TRAITS.md#境界付きの汎用関数から呼び出す)

### 値をコピーして比較する

`select` は `Copy` を使って配列の両要素と `minimum` の参照先を読み取ります。`Ord` が許す `>=` と `!=` で、最初の値が下限以上で、かつ二つの値が異なるかを調べます。42は下限40以上で0とは異なるため、この例の終了コードは42です。

<!-- gt-example: builtin-bounds-select -->
```cytlus
fn select<T: Copy + Ord>(scores: [T; 2], minimum: &T) -> T {
    let first = scores[0];
    let second = scores[1];
    if first >= minimum && first != second {
        return first;
    }
    return second;
}

fn main() -> i32 {
    let minimum: i32 = 40;
    return select::<i32>([42, 0], &minimum);
}
```

`T: Copy` があれば、`T` の値を繰り返し使えます。固定長配列 `[T; N]` の全体をコピーし、要素を値として読み取れます。書き込み可能な配列では要素を置き換えられます。`&T` と `&mut T` の参照仮引数からは参照先をコピーでき、`&mut T` では参照先全体を置き換えられます。添字、可変性、借用には通常の規則が適用されます。

`#[move]` の付いた型やmove型を格納する集約は `Copy` を満たしません。具体化したstructやenumでは、置換後のフィールドやペイロードからcopy/moveを判定します。たとえば型仮引数を格納しない `Tag<Owned>` は、`Owned` がmove型でもコピーできます。汎用関数の本体では、copyの保証がない値にmove規則を適用します。観察matchで `T` のペイロードを値に束縛するには `Copy` が必要です。コピーできないペイロードは `_` で無視できます。

`defer` はスコープを出るときに登録と逆の順で実行され、戻り値の式はその前に評価されます。`defer` が参照する `T: Copy` の値は `return` からもコピーできます。`defer` がmoveしうる束縛のフィールドを参照する場合は、フィールドがcopy型でも元の束縛を実行前にmoveできません。

比較の両辺には同じ型仮引数の値を使い、結果は `bool` になります。利用可能な所有変数は比較の直接のオペランドに置いても消費されないので、`T: Eq` で `x == x` と書けます。参照先、配列要素、フィールドから `T` の値を読み取るには比較の中でも `Copy` が必要です。オペランドの中で関数に値を渡す場合も通常のmove規則に従います。比較は左辺から一度ずつ評価し、左辺で早期返却やtrapが起きれば右辺を評価しません。

`str` の等値比較では長さとすべてのバイトを照合します。順序比較は符号なしバイト列の辞書順で、接頭部分が等しい場合は短い方を先とします。NUL の後も比較し、正規化やロケールによる変換は行いません。浮動小数点では、どちらかがNaNなら `!=` だけが真です。正と負のゼロは等しく、無限大も具体型の比較規則に従います。

### 文字列を順序で比べる

`str` は `Ord` を満たします。次の例は、型引数を明示した呼び出しと推論した呼び出しの両方で、NUL の後のバイトまで比較します。終了コードは0です。

<!-- gt-example: str-order -->
```cytlus
fn before<T: Ord>(left: T, right: T) -> bool { return left < right; }

fn main() -> i32 {
    let a = "a\0b";
    let b = "a\0c";
    if before::<str>(a, b) && before(a, b) { return 0; }
    return 1;
}
```

[`strview`](LANGUAGE_SPEC.md#借用文字列) は型引数にできません。借りた範囲を比べるときは、仮引数の型に `strview` を直接書きます。

### 型仮引数の値で計算する

各算術境界で、同じ `T` の値どうしの二項演算または `T` の単項負号を使えます。結果も `T` です。数値リテラルには `T` の型を与えられないので、`T: Add` の `x` に `x + 1` や `x += 1` は書けません。右辺には引数として受け取った `T` の値などを使います。[加算と乗算を組み合わせる実行例](TRAITS.md#算術境界)

直接オペランドにした所有ローカル変数と値仮引数は、算術で読み取った後も使えます。参照先・配列要素・フィールドから `T` の値を読んだり、複合代入で更新したりするには `Copy` も必要です。オペランド内の関数への値渡しは通常のmove規則に従い、`defer` が読む束縛も通常どおり保護されます。

複合代入は式文、C形式 `for` の初期化節・更新節で使えます。代入先は書き込み可能で、右辺と同じ `T` が必要です。場所へのアクセスや借用の重なりは通常の規則に従います。

具体化後の二項演算は左辺、右辺の順にそれぞれ一度評価します。単項負号のオペランドも一度評価します。複合代入では場所を一度確定・検査し、旧値の読み取り、右辺の評価、演算、格納の順に進みます。整数では結果の範囲外、ゼロ除数、符号付き最小値と `-1` の除算・剰余で停止します。浮動小数点では具体型の丸めと特殊値の規則に従い、正負のゼロによる除算で停止します。早期返却や停止が起きれば残りの評価や格納は行いません。[評価順と後始末の規則](LANGUAGE_SPEC.md#型仮引数に対する算術)

利用者定義型への演算子の追加や組み込み境界の `impl` はできません。ビット演算、シフト、型変換、`wrapping_*`・`checked_*`・`saturating_*` は型仮引数に対して使えません。

### 所有配列を受け取る

[所有配列](STD.md#所有配列) `array.Array<T>` と確保元 `array.Source<T>` の要素には、`Copy` を満たす型だけを使えます。型仮引数を要素にする関数には `T: Copy` を書きます。

`fn count<T>(xs: &array.Array<T>)` のように境界のない宣言は、呼び出しがなくても拒否します。戻り値、本体、`struct Bag<T> { xs: array.Array<T> }` のような構造体を介した使用も同じです。構造体の宣言には境界を書けないので、`Bag<T>` を使う関数の側に `T: Copy` を書きます。`array.Array<[T; 2]>` のように `T` を含む型を要素にした場合は、具体化した後に検査します。

追加や容量の変更をしない関数なら、`&array.Array<T>` ではなく [`&[T]`](LANGUAGE_SPEC.md#要素型によらない関数にスライスを渡す) で受け取ると、固定長配列や範囲も渡せます。

要素を比べるなら `T: Copy + Ord` にします。[並べ替えと、確保元に依存しない関数の実行例](STD.md#所有配列)

### 型引数を検査する時点

呼び出し元か呼び出し先に組み込み境界があれば、型引数ごとに検査する時点を決めます。`other::<T>()` と型仮引数をそのまま渡す場合、呼び出し元の境界が呼び出し先の境界を満たすか宣言時に検査します。このとき、各組み込み算術境界が保証するのは自分自身だけです。`bool` のように型仮引数を含まない型引数は、ほかの引数が置換待ちでも宣言時に型形成、サイズ、境界を検査します。`Box<T>` や `[T; N]` は、置換後に得た具体型を検査してから呼び出し先を具体化します。

境界を判定する前に、型引数として有効かを検査します。参照、スライス、関数型、タプル型は型引数に指定できません。配列やタプルのmove要素も拒否されます。通常の値宣言など、タプル型を使える位置ではタプル値をコピーできます。`Copy` があっても、クロージャの捕捉・署名に具体型を求める規則は適用されます。スライスの要素には型仮引数を使えますが、置き換えた後の要素型そのものが `Unit` やmove型になる具体化は拒否します。

妥当な具体型が境界を満たさなければ、仮引数順と境界の記述順で最初の違反を呼び出し箇所に報告します。具体化中の診断には、直前の具体化とそれを要求した位置も含まれます。

## 拒否例

`Owned` は `#[move]` が付いているため `Copy` を満たしません。`main.cyt` の7行5列に診断が1件出ます。

<!-- gt-example: builtin_copy_move -->
```cytlus
#[move]
struct Owned { value: i32 }

fn accept<T: Copy>(value: T) {}

fn main() {
    accept::<Owned>(Owned { value: 42 });
}
```

```text
error: `Owned` does not satisfy built-in bound `Copy`
```

固定長配列は `Eq` を満たしません。`main.cyt` の5行5列に診断が1件出ます。

<!-- gt-example: builtin_eq_array -->
```cytlus
fn equal<T: Eq>(left: T, right: T) -> bool { return left == right; }

fn main() {
    let values: [i32; 1] = [42];
    equal::<[i32; 1]>(values, values);
}
```

```text
error: `[i32; 1]` does not satisfy built-in bound `Eq`
```

`bool` は `Eq` を満たします。順序比較に必要な `Ord` を満たさないため、`main.cyt` の4行5列に診断が1件出ます。

<!-- gt-example: builtin_ord_bool -->
```cytlus
fn before<T: Ord>(left: T, right: T) -> bool { return left < right; }

fn main() {
    before::<bool>(false, true);
}
```

```text
error: `bool` does not satisfy built-in bound `Ord`
```

### 推論できない場合と矛盾する場合

型引数が決まらなければ、その型仮引数を挙げて明示を求めます。矛盾する場合は、型仮引数と食い違う型を示します。以下の診断の位置と順序は、掲載例から検証しています。

戻り型の `T` は、代入先の `std.Option<u8>` からは決まりません。`empty::<u8>()` と明示すれば、上の実行例のように使えます。

<!-- gt-example: unresolved -->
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

配列リテラルだけでは `T` が決まりません。`row::<i32>([1, 2])` と明示すれば渡せます。

<!-- gt-example: array-unresolved -->
```cytlus
fn row<T>(values: [T; 2]) -> [T; 2] { return values; }
fn main() { let values = row([1, 2]); }
```

```text
error: cannot infer type argument `T` of `row`; write them explicitly as `row::<...>`
 --> main.cyt:2:26
  |
2 | fn main() { let values = row([1, 2]); }
  |                          ^^^
```

同じ `T` に `u8` と `i32` が対応すると、後の実引数に矛盾を診断します。

<!-- gt-example: inference-conflict -->
```cytlus
fn first<T>(a: T, b: T) -> T { return a; }
fn main() { first(1u8, 2i32); }
```

```text
error: conflicting types for type parameter `T` of `first`: `u8` from argument 1, `i32` from argument 2
 --> main.cyt:2:24
  |
2 | fn main() { first(1u8, 2i32); }
  |                        ^^^^
```

同じ型仮引数に対応する実引数で、接尾辞なしの整数と浮動小数点が混ざると、既定の `i32` と `f64` が矛盾します。

<!-- gt-example: numeric-conflict -->
```cytlus
fn first<T>(a: T, b: T) -> T { return a; }
fn main() { first(1, 1.5); }
```

```text
error: conflicting types for type parameter `T` of `first`: `i32` from argument 1, `f64` from argument 2
 --> main.cyt:2:22
  |
2 | fn main() { first(1, 1.5); }
  |                      ^^^
```

代入先が `u8` でも `id(1)` は `i32` です。`id::<u8>(1)` と明示すれば代入できます。

<!-- gt-example: expected-type -->
```cytlus
fn id<T>(value: T) -> T { return value; }
fn main() { let value: u8 = id(1); }
```

```text
error: expected `u8`, found `i32`
 --> main.cyt:2:29
  |
2 | fn main() { let value: u8 = id(1); }
  |                             ^^^^^
```

`if` の枝は期待型なしで `i32` になります。もう一方の `x_u8` に合わせて枝を検査し直さないので、`u8` と `i32` が矛盾します。`std.min::<u8>(x_u8, if b { 1 } else { 2 })` なら枝を `u8` として検査できます。

<!-- gt-example: branch-conflict -->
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

型引数の一部だけの指定は、型引数の個数の不一致になります。

<!-- gt-example: partial-type-args -->
```cytlus
fn first<T, U>(a: T, b: U) -> T { return a; }
fn main() { first::<i32>(1, true); }
```

```text
error: expected 2 type argument(s), found 1
 --> main.cyt:2:20
  |
2 | fn main() { first::<i32>(1, true); }
  |                    ^^^^^
```

`_` は推論を求める型引数として使えません。

<!-- gt-example: placeholder-type-arg -->
```cytlus
fn id<T>(value: T) -> T { return value; }
fn main() { id::<_>(1); }
```

```text
error: `_` is not allowed in explicit function type arguments
 --> main.cyt:2:18
  |
2 | fn main() { id::<_>(1); }
  |                  ^
```

配列リテラル、代入先の型、`if` の枝を型引数で指定した例です。終了コードは42です。

<!-- gt-example: explicit-resolution -->
```cytlus
fn id<T>(value: T) -> T { return value; }
fn row<T>(values: [T; 2]) -> [T; 2] { return values; }
fn main() -> i32 {
    let values = row::<i32>([40, 2]);
    let value: u8 = id::<u8>(1);
    let b = true;
    let bounded = std.min::<u8>(value, if b { 1 } else { 2 });
    return values[0] + values[1] + (bounded as i32) - 1;
}
```

同じ型引数のまま戻る自己再帰や相互再帰は使えます。同じ宣言へ異なる型引数で戻る静的な呼び出し経路は、通常関数を経由する場合や実行時に通らない分岐にある場合にも拒否されます。この例では `repeat::<i32>` から `repeat::<bool>` へ再入します。診断には再入を要求した位置と経路が含まれます。

<!-- gt-example: reentry -->
```cytlus
fn repeat<T>() {
    repeat::<bool>();
}

fn main() {
    repeat::<i32>();
}
```

## Cとの接続

必要な具体化ごとに標準C99以降の関数を一つ出力します。具体化の内部名はC ABIに含まれません。汎用関数には `#[export]` や `extern "C"` を指定できません。Cから呼び出す場合は、ABIに適合する具体的な署名を持つ通常関数を公開し、その本体から汎用関数を呼び出します。

[言語仕様](LANGUAGE_SPEC.md#汎用関数)と[型引数付きstructとenumのガイド](GENERIC_TYPES.md)も参照してください。リポジトリのルートでは `cargo build --locked` のあと、`python -B tests/generic_types/docs.py --generic-functions` で上記の受理例と拒否例を検証できます。
