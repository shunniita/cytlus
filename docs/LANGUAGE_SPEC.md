# Cytlus言語仕様書

## 概要

Cytlusは、C言語へトランスパイルされるシンプルで安全な手続き型プログラミング言語です。

## Unit の値と返却

`Unit` の値は `()` だけです。`f()` は引数なしの呼び出しで、`f(())` は引数を1個渡します。戻り型を省略した関数や `-> Unit` の関数が正常に戻ると、呼び出しの結果は `()` です。`return;`、`return ();`、本体の末尾への到達はいずれも同じ値を返します。`return f();` は `f()` を評価し、登録済みの後始末を実行してから戻ります。戻り型が `i32` や型仮引数 `T` の本体では `return;` を使えません。

通常の関数の引数、ローカル変数、構造体のフィールド、列挙子の中身、固定長配列やタプルの要素、型引数に `Unit` を使えます。`&Unit` と `&mut Unit` は使えません。C に公開する関数や外部関数では戻り型の `Unit` が `void` に対応します。引数や `#[repr(C)]` のフィールドには指定できません。

次の例では `if` の選ばれなかった枝は実行されず、タプルの第2要素でだけ `tick` が呼ばれるので終了値は1です。`Unit` 同士の `==` は真、`!=` は偽です。どちらも左辺、右辺の順に1回ずつ評価します。

<!-- tu-example: unit_value -->
```cytlus
fn tick(n: &mut i32) { n += 1; return; }
fn keep(x: Unit) -> Unit { return x; }
fn main() -> i32 {
    let mut n = 0;
    let x = if true { keep(()) } else { tick(&mut n) };
    let pair = (x, tick(&mut n));
    if pair.0 == pair.1 { return n; }
    return 9;
}
```

代入と複合代入は値を生成しません。次の初期値の `n += 1` は `assignment does not produce a value` と診断されます。

<!-- tu-example: unit_assignment -->
```cytlus
fn main() { let mut n = 0; let x = n += 1; }
```

## タグ付きunionとmatch

単相の `enum Read { End, Item(i32, bool) }`、`Read::End()` / `Read::Item(42, true)` による構築、網羅的な式match・文matchを実装しています。`match (value) { Read::Item(n, _) => n, Read::End() => 0 }` のように、対象の括弧とarm間commaを書きます。式armは同じ型の値を返し、文armはblockを実行します。

所有matchの対象にはenum、構造体、タプル、固定長配列、固定幅整数、`bool`、`char`、`str`、`f32`、`f64`を使えます。variant、構造体、タプル、配列、整数・bool・文字列・文字のliteral、整数と文字の範囲、`_`、名前束縛を組み合わせ、`|`で候補を並べられます。位置指定のvariantパターンでは `Type::Variant(先頭, .., 末尾)` でペイロードの位置を省略できます。`Type::Variant(..)` はそのvariantのすべてのペイロード値に一致します。構造体は `Type { field: pattern }` でフィールド名を指定して照合します。末尾に `..` を書くと残りのフィールドを省略できます。各フィールドの型は照合位置の構造体型から決まります。タプルの `(先頭, .., 末尾)` では両端から照合して中間の要素を省略できます。配列も `[先頭, .., 末尾]` で位置を省略できます。`[..]` は全位置に一致します。`..` がなければ、照合位置の長さと同じ数の要素パターンを指定します。整数の範囲 `a..b` は `b` を除き、`a..=b` は含みます。両端は照合位置の型に収まる整数リテラルです。文字列は長さとすべてのバイトが等しいときに一致します。浮動小数点のliteralはpatternに書けません。値を名前で受け取り、ガードで[`std.approx_eq`](STD.md#浮動小数点の近似比較)または`==`と比べます（[例](TAGGED_UNIONS.md#浮動小数点の値)）。ガードなしのarmですべての値を網羅します。

所有matchは対象全体をcopyまたはmoveします。観察matchはenumの場所を`&place`で指定するか、enumへの参照仮引数を対象にします。元の値は消費せず、move payloadの中もvariantやliteralで調べられます。名前で束縛できるのはcopy型の値です。完全なプログラム例と未提供のpatternは[利用ガイド](TAGGED_UNIONS.md#matchのpattern)を参照してください。

payloadの借用、enumのC ABI公開、自動解放は未提供です。タグ付きunionは2026-11-16にWindowsでの統合検証を含む技術的GOを記録し、11月22日にmainへ統合しました。一般のpatternは実装・ローカル検証済みです。正式承認とreleaseは保留中です。

## 型引数付きstructとenum

`struct Pair<A, B> { first: A, second: B }`と`enum Maybe<T> { None, Some(T) }`を宣言できます。型の位置は`Pair<i32, bool>`、structの構築は`Pair::<i32, bool> { first: 1, second: true }`です。enumの構築は、戻り値の型や型注釈などから型が決まる場所では`Maybe::Some(1)`、決まらない場所では`Maybe::<i32>::Some(1)`と書きます（[構築での型引数の省略](GENERIC_TYPES.md#構築での型引数の省略)）。payloadの型からは推論しません。matchのpatternには型引数を書かず、対象の具体型からpayload型を決めます。

型引数の順序と未使用の引数も型同一性に含まれ、異なる具体化は暗黙変換されません。有限の入れ子、module修飾、具体化後のcopy/move分類、通常関数の参照、観察matchとdeferを扱います。参照の型引数・参照保存・move配列は禁止し、無限展開と値包含循環は診断で拒否します。generic型の値表現は`#[repr(C)]`、`extern "C"`、`#[export]`のC ABIに公開できません。外部Cの戻り値には、不透明型を直接含む標準 `std.Option<T>` を指定できます。C側の戻り型は構造体へのポインターです。[不透明なCハンドル](#不透明なcハンドル)

Pair/Maybe/Outcome、moduleの補助ファイルを含む完全programと拒否例は[利用ガイド](GENERIC_TYPES.md)を参照してください。専用32構成の832観測は成功しました。統合検証と最終審査の状態は[Task 9記録](../.kiro/specs/generic-named-types/verification/task-9.md)を参照してください。正式承認・merge・releaseは保留中です。

## 汎用関数

トップレベルで `fn first<T>(a: T, b: T) -> T` のように宣言します。呼び出しでは `first(1, 2)` のように全型引数を省略するか、`first::<i32>(1, 2)` のようにすべてを宣言順に指定します。直接importしたモジュールの公開関数も `module.first(1, 2)` または `module.first::<i32>(1, 2)` で呼び出せます。型引数には値型、配列、名前付き型の具体化、本体の型仮引数を使えます。型引数には `Unit` も指定できます。参照型の型引数、関数値、ルートの `main` の型仮引数は使えません。値引数は置換済みの型に従って検査し、左から右に各1回評価します。

省略時は実引数の型と仮引数の型を照合し、`&T`、`&mut T`、`[T; N]`、型引数付きstruct・enumの内側も対応付けます。同じ型仮引数の出現位置はすべて同じ型を示す必要があります。型仮引数を含まない仮引数には通常の型検査を行います。推論した型引数も、明示した場合と同じ有効性・境界・具体化・評価順の規則に従い、本体の型仮引数 `T` も推論できます。

同じ型仮引数に対応する実引数のうち、接尾辞なしの数値リテラル式は、ほかの実引数から決まった型で検査します。`std.min(x_u8, 0)` は `u8`、`std.unwrap_or(opt_u8, 0)` は `Option` の中の `u8` を使います。その型仮引数について推論に使う実引数がリテラル式だけなら、整数は `i32`、浮動小数点は `f64` です。整数の `2 * 50`、`1 << 2`、`wrapping_add(1, 2)`、浮動小数点の `-0.5 * 2.0` も含みますが、`-(1 + 2)` と `-(1.5 + 2.0)` は含まず、推論時にはそれぞれ `i32`、`f64` になります。`if` 式も含みません。[実行例](GENERIC_FUNCTIONS.md#実引数から型を決める)の `first(1.5, 2.5)` は `f64` になり、`first(1, 1.5)` は `i32` と `f64` の矛盾です。範囲外などは明示した場合と同じ診断になり、`std.max(x_u8, 255 + 1)` の桁あふれは実行時に検査します。

配列リテラルと、型引数を省略したenumの構築（`std.Option::None()` など）は推論に使いません。`if`・`match` の枝にある場合も同じです。他の実引数で型が決まれば、その型を期待型として検査します。型仮引数の出現位置を含む仮引数に渡す値を持たない式と関数値も、推論に使わず、型引数を明示した場合と同じ診断で拒否します。具体的な関数型を宣言した仮引数へのコールバックは通常の規則に従います。型が決まっている配列変数は推論に使えます。[同じ実行例](GENERIC_FUNCTIONS.md#実引数から型を決める)の `row(values, 2)` と `row([40, 99], 2i32)`、全明示の `row::<i32>([40, 99], 2)` はいずれも使えます。

代入先・戻り値の位置・外側の仮引数などの期待型は推論に使わず、入れ子の呼び出しも独立して型を決めます。ガイドの[拒否例と診断](GENERIC_FUNCTIONS.md#推論できない場合と矛盾する場合)にある `let value: u8 = id(1);` は、`i32` の結果との型不一致になります。`std.min(x_u8, if b { 1 } else { 2 })` は `u8` と `i32` の矛盾です。戻り型にだけ `T` を持つ `empty()` と、配列リテラルだけを渡す `row([1, 2])` は `T` が決まらず、明示を求める診断になります。`empty::<u8>()` などと明示すれば解消できます。同じ節では、型引数の一部だけの指定と `_` の拒否も検証しています。型引数付きenumの構築は別の規則で、[期待型から型引数を決められます](GENERIC_TYPES.md#構築での型引数の省略)。型引数付きstructの構築とトレイト関数のパス呼び出しでは、型引数の省略はできません。

本体は呼び出しがなくても検査します。型仮引数の値は束縛・代入・引数渡し・返却に使えます。算術や比較には対応する組み込み境界が必要です。ビット・論理演算、シフト、条件、`wrapping_*`・`checked_*`・`saturating_*`、`as`、フィールドアクセスの基底、添字やその基底、matchの対象に型仮引数の値を使うことはできません。`as` の変換先にも型仮引数を指定できません。既知の型や構造が保証する操作は使えます。

型仮引数には `T: Copy + Ord` や `T: Copy + Score` のように境界を指定でき、型引数はすべての境界を満たす必要があります。非修飾の組み込み境界名は、汎用関数の宣言モジュールに同名トレイトがあればそのトレイトとして解決し、なければ組み込み境界として解決します。同名の型・関数・定数・importはこの選択に影響しません。修飾名には既存のトレイト探索と可視性の規則を適用します。解決後に同じ境界を二度指定すると拒否し、組み込み `Eq + Ord` は受理します。

`Copy` を満たすのは、有効な型引数のうち固定幅整数、`f32`、`f64`、`bool`、`char`、`str` と、既存の規則でコピー可能なstruct、enum、固定長配列です。具体化した名前付き型も、`#[move]` の有無と格納する型から分類します。`Unit` も `Copy` と `Eq` を満たします。参照、スライス、関数型、タプル型は型引数にできません。タプル型を使える位置ではタプル値をコピーできます。配列とタプルのmove要素は拒否します。

本体ではcopyが保証できない値にmove規則を適用します。`T: Copy` があれば `T` の値と `[T; N]` をコピーできます。観察matchのペイロードの値束縛、配列要素の値読み取りや代入、フィールドの置換にはcopyの保証が必要です。所有matchはmove型ならenum全体を消費します。参照仮引数 `&T` と `&mut T` からの値の取り出しや、可変参照先全体の置換にもcopyの保証が必要です。`defer` は脱出時に実行し、moveしうる束縛を保護します。`T: Copy` の値は `defer` が参照していても戻り値にコピーできます。

`Eq` は8つの固定幅整数型、`f32`、`f64`、`bool`、`char`、`str` が満たし、`Ord` は整数型、浮動小数点型、`char`、`str` が満たします。`Eq` または `Ord` で同じ型仮引数の両辺を `==` と `!=` で比較でき、`Ord` では `<`、`<=`、`>`、`>=` も使えます。結果は `bool` です。直接のオペランドである所有変数は消費せず、参照先や要素、フィールドから値を読み取る場合は `Copy` が必要です。比較は左辺、右辺の順に各一度評価し、左辺が早期返却またはtrapで止まれば右辺を評価しません。`str` の等値は長さと全バイトで判定します。順序比較は符号なしバイト列の辞書順で、共通の接頭部分の後は短い方が先です。NUL の後も比較し、ロケール、正規化、大文字小文字の変換は使いません。NaNを含む比較では `!=` だけが真になり、浮動小数点の正負のゼロは等しく、無限大は具体型の規則に従います。

トレイト境界の関数は `Score::<T>::score(x)` のように呼び出せます。組み込み `Copy` を併用すると、第1引数が `Self` の関数へ `&T` や `&mut T` の参照先をコピーして渡せます。トレイトのパスとメソッドのどちらで呼んでも、宣言時に選んだトレイトの実装を具体化後に直接呼び出します。[トレイトの利用ガイド](TRAITS.md#境界付きの汎用関数から呼び出す)

呼び出し元か呼び出し先に組み込み境界がある場合、型引数ごとに検査の時点を決めます。直接渡す型仮引数には宣言時に呼び出し先の境界を求め、組み込み `Ord` は組み込み `Eq` を満たします。型仮引数を含まない型引数は宣言時に、`Box<T>` など型仮引数に依存する型引数は置換後に、型形成とサイズの妥当性を確かめたうえで境界を検査します。無効な型引数があっても、ほかの妥当な型引数を検査します。具体型の境界違反は、検査段階ごとに仮引数順と境界の記述順で最初の1件を報告し、具体化中はその要求元の位置も示します。[コピーと比較の実行例](GENERIC_FUNCTIONS.md#値をコピーして比較する)

通常関数から静的に要求される具体化は、実行時に通らない分岐や生成Cに含まれない関数からでも検査します。同じ宣言と型引数列の具体化を共有し、同じ具体化に戻る再帰を許します。一つの静的経路上で同じ宣言に異なる型引数列で再入すると、途中に通常関数があっても拒否します。

出力起点から必要な具体化をそれぞれ1回、具体型の署名を持つ標準C99以降の関数に変換します。汎用関数に `#[export]` や `extern "C"` は指定できません。ABIに適合する通常関数から呼び出せます。生成される具体化の内部名は公開ABIに含まれません。

推論用の `_`、既定型引数、const generics、特殊化、型引数付きstructやenumの型仮引数への境界は使えません。[汎用関数の利用ガイド](GENERIC_FUNCTIONS.md)に実行例と拒否例があります。

### 型仮引数に対する算術

| 組み込み境界 | 演算 | 境界を満たす具体型 |
|---|---|---|
| `Add`、`Sub`、`Mul`、`Div` | 順に `+` と `+=`、`-` と `-=`、`*` と `*=`、`/` と `/=` | `i8`、`i16`、`i32`、`i64`、`u8`、`u16`、`u32`、`u64`、`f32`、`f64` |
| `Rem` | `%`、`%=` | 固定幅整数8型 |
| `Neg` | 単項 `-` | `i8`、`i16`、`i32`、`i64`、`f32`、`f64` |

型仮引数がオペランドの型になる算術は、宣言時に対応する組み込み境界を要求します。二項演算と複合代入の左右は同じ `T` が必要です。数値リテラルを `T` として扱うことはできません。二項と単項の結果の型は `T` です。型仮引数を直接転送する場合、算術境界が保証するのは同じ組み込み境界だけです。同名トレイトや `Copy` で算術境界を代用することはできません。

利用可能な所有ローカル変数と値仮引数を直接オペランドに置くと、束縛を消費せずに読み取ります。参照先・配列要素・フィールドから `T` を値として読むときは `Copy` が必要です。オペランド内で関数に値を渡すなど、内側の式には通常のmove規則を適用します。`defer` が読む束縛にも既存の移動保護を適用します。

複合代入は値を生成せず、式文とC形式 `for` の初期化節・更新節で使えます。可変性、場所へのアクセス、借用の重なりには既存の規則を適用します。旧値と右辺には算術オペランドの読み取り規則を適用し、参照先・要素・フィールドの更新には `Copy` が必要です。ローカル全体への格納が成功した経路では、右辺の評価中にそのローカルをmoveした場合でも、再び利用できます。

具体化後の二項演算は左、右の順に一度ずつ評価し、単項負号はオペランドを一度評価します。複合代入は場所を一度確定・検査してから、旧値の読み取り、右辺の評価、演算、格納の順に実行します。`?` が早期返却すると、残りの評価・演算・格納を飛ばし、登録済みの後始末を既存の順序で実行します。trap時は後続の処理へ進まず、待機中の後始末も開始しません。`defer` 内の算術は遅延本体が実行される時点で評価します。

演算の結果と停止条件には具体型の規則を適用します。整数では結果の範囲外、ゼロ除数、符号付き整数の `MIN / -1` と `MIN % -1` で停止します。商はゼロ方向に丸め、非ゼロの剰余の符号は被除数と同じです。`f32`・`f64` では丸め、符号付きゼロ、無限大、NaNの規則を引き継ぎ、`/` と `/=` は正負のゼロ除数で実行時に停止します。

算術境界の判定はコンパイル時に完了します。組み込み境界への明示 `impl`、演算子のオーバーロード、動的ディスパッチ、組み込み算術境界によるトレイト関数・メソッド・関連関数の追加は対象外です。[算術境界の実行例と拒否例](TRAITS.md#算術境界)

## 型の関数とメソッド

型仮引数を持たないstructやenumを宣言したモジュールのトップレベルに `impl TYPE { ... }` を書けます。第1仮引数の型が `Self`、`&Self`、`&mut Self` のいずれかなら、その引数はレシーバです。`Self` の位置には対象の型名も書けます。レシーバを取らない関連関数も宣言できます。公開関数の署名で名前を参照する型も公開する必要があります。

`TYPE::f(args)` は型の `impl` の関数を呼び出します。別モジュールの型の関数をパスで呼ぶには、そのモジュールを直接importして `module.TYPE::f(args)` と書きます。型と関数の両方が公開されている必要があります。型またはトレイトの `impl` 内での `Self::f(args)` は、実装対象型自身の `impl` の関数を探し、呼び出し元からの可視性を検査します。パス呼び出しでは第1引数から明示します。第1仮引数が `&Self` なら、ローカル値 `p` は `Point::read(&p)` のように渡します。

`TYPE` が既存の規則でトレイト名として解決される場合は、トレイトのパス呼び出しを優先します。型引数の個数が不正な場合もトレイト側で診断します。型として解決した `E::V(args)` などのパスは、`V` がそのenumの列挙子なら構築式になります。同じenumの型の `impl` で列挙子と同名の関数を宣言すると診断されます。

`x.f(args)` は `x` を第1引数に渡すメソッド呼び出しです。型の `impl` に同名のレシーバ付き関数があれば、その関数を選びます。見つからなければ、自モジュールのトレイトと直接importしたモジュールの公開トレイトを調べます。レシーバの型がトレイトを実装し、同名の関数の第1仮引数が `Self`、`&Self`、`&mut Self` のいずれかなら、そのトレイトが候補になります。候補が一つなら、その関数を選びます。境界付きの型仮引数に対しては、宣言時に境界からトレイトを選び、具体化時にそのトレイトの実装を呼びます。

ドット呼び出しでは、第1仮引数が参照なら通常の参照引数と同じ規則で借用または再借用します。値で受ける場合はcopy/moveの規則に従います。パス呼び出しとドット呼び出しのどちらでも、引数を左から右に1回ずつ評価します。

型の関数の宣言と呼び出しには型仮引数・型引数を指定できません。具体化した汎用型への `Box::<i32>::new()` や、境界付き型仮引数への `T::f()` は使えません。`const` 初期化子、配列長、`const fn` 本体では、型の関数やメソッドを呼び出せません。

[ドット呼び出しの実行例](TRAITS.md#型の関数とメソッド)、[パス呼び出しの受理例](TRAITS.md#関連関数の呼び出し例)、[型の関数の拒否例](TRAITS.md#型の関数の拒否例)

## タプル値

通常関数の引数・戻り値やローカル変数に、`(i32, bool)` のような2要素以上のタプル型を使えます。要素数と各位置の型がすべて一致すると同じ型です。`(i32, bool)` と `(bool, i32)` は異なる型です。

次の完全なプログラムは測定値と有効フラグを返し、終了値は42になります。

```cytlus
fn reading() -> (i32, bool) {
    return (42, true);
}

fn main() -> i32 {
    let p = reading();
    if p.1 { return p.0; }
    return 0;
}
```

`(42, true)` は2つの式を左から右へ各1回評価して、一つの値を作ります。先の要素の評価で停止した場合、後の要素は評価しません。戻り値型やローカルの型注釈があれば、対応する要素ごとに型を検査し、リテラルの型を推論します。例えば `let p: (u8, bool) = (42, true);` は使えますが、同じ注釈に対する `(42i32, true)` と `(42, true, false)` は型不一致です。注釈を省略すると各要素の式から型を決めます。

束縛した変数の後に、ドットと0始まりの十進の位置番号を書いて読み出します。上の `p.0` は `i32`、`p.1` は `bool` です。`let p = (10, false, 30);` なら `p.2` は30になります。番号には基数プレフィックスや整数型の接尾辞を付けません。要素数以上の番号や巨大な番号、タプル以外への位置指定はコンパイル時に診断し、Cを出力しません。上の `reading()` の戻り値に `p.2` は使えません。

位置番号を続けると、左から順に内側のタプルを読み出します。`p.0.1` は `let inner = p.0;` に続けて `inner.1` を読む場合と同じ型・値になります。次の完全なプログラムでは、`p.0` は `(i32, bool)`、`p.0.0` は `i32`、`p.0.1` は `bool` で、終了値は42になります。

```cytlus
fn main() -> i32 {
    let p = ((42, true), 7);
    let inner: (i32, bool) = p.0;
    let value: i32 = p.0.0;
    if p.0.1 && inner.1 && value == inner.0 { return value; }
    return 0;
}
```

各段の番号には複数桁と先頭のゼロを使えます。`p.00.01` は `p.0.1` と同じです。番号の間に空白やコメントを挟めます。途中や最後に選ぶ値がタプルでも構いません。範囲外やタプル以外への位置指定は、最初に失敗した番号で診断します。関数呼び出し・タプル構築式・添字アクセス・名前付きフィールドから直接位置読み出しを始めることはできません。結果を変数に束縛してから読み出します。選んだ要素が構造体・配列・文字列なら、`p.0.0.n`、`p.0.1[0]`、`p.1.0.len` のように、その値に使えるメンバや添字を続けられます。

`(x)` は従来どおり式 `x` のグループ化、`f(a, b)` は2引数の呼び出しです。タプルは2要素以上です。式位置の `()` は `Unit` の値です。型位置の `()` と `(i32,)`、式位置の `(x,)` は診断します。

要素として格納できるのは既存のcopy値です。`Unit` も格納できます。参照・move値の格納、タプルのC ABI公開は診断します。各要素に名前を付けるには[タプルの分割宣言](#タプルの分割宣言)を使えます。既存の可変変数を更新するには[タプルの分割代入](#タプルの分割代入)を使えます。連続した位置読み出しを含め、要素への書き込みや借用はできません。所有権・ジェネリクスとの追加の組み合わせは本仕様の保証範囲に含めません。[検証記録](../.kiro/specs/tuple-values/verification/task-4.md)にタプル値の実行例と診断の確認範囲を記載しています。

### タプルの分割宣言

通常関数のブロック内では、`let (a, b) = expr;` と書いてタプルの各要素を新しい不変のローカル変数に束縛できます。名前を2個以上、括弧内にカンマで区切って並べます。右辺には、名前の個数と同じ要素数のタプルを返す式を指定します。

次の完全なプログラムは測定値と有効フラグを受け取り、終了値は42になります。

```cytlus
fn reading() -> (i32, bool) {
    return (42, true);
}

fn main() -> i32 {
    let (value, valid) = reading();
    if valid { return value; }
    return 0;
}
```

各名前は左から順に対応する要素の型と値を受け取ります。`let (first, ok, last) = (1u8, true, 30);` なら、`first` は `u8`、`ok` は `bool`、`last` は `i32` です。右辺全体は1回だけ評価し、その結果をすべての名前に使います。右辺の関数が文字を出力しても、名前ごとに呼び直すことはありません。右辺で停止した場合は、宣言に続く文も実行しません。

各名前には通常の不変な `let` と同じブロックスコープ・初期化・再代入の規則を適用します。右辺の評価中は新しい名前がすべて初期化前なので、外側に `x` があっても `let (x, ok) = (x, true);` は初期化前の読み取りとして診断します。同じ左辺内の重複名や同じブロックの既存名の再宣言、束縛後の再代入も診断します。

左辺での末尾カンマや `let mut (a, b)` は使えません。例えば `let (a, b,) = (1, 2);` や `let mut (a, b) = (1, 2);` は診断します。空や1名のタプル左辺、タプル以外の右辺、要素数の不一致も診断し、Cを出力しません。入れ子のタプル分解や型注釈、`_` による要素の読み捨てなどの一般の反駁不能パターンは[パターンによる束縛](#パターンによる束縛)を参照してください。C形式の `for` の初期化節には分割宣言を書けません。既存の可変変数に値を戻すときは[タプルの分割代入](#タプルの分割代入)を使います。

公開例と診断・互換性の確認範囲は[分割宣言の検証記録](../.kiro/specs/tuple-let-bindings/verification/task-4.md)を参照してください。

### タプルの分割代入

通常関数のブロック内で、既存の可変ローカル変数にタプルの各要素を代入できます。次の例は2つの値を交換し、42を返します。

```cytlus
fn main() -> i32 {
    let mut a = 2;
    let mut b = 4;
    (a, b) = (b, a);
    return 10 * a + b;
}
```

左辺には、その場所で有効な `let mut` の名前を2個以上、異なる変数を指すように並べます。`(a, a) = (1, 2);` は2番目の `a` でコンパイルエラーになり、Cを出力しません。不変の変数や仮引数、フィールド・添字・入れ子のタプルも代入先には使えません。`_` は通常の名前として扱い、`let mut _` で宣言してあればその変数を更新します。

右辺には左辺と要素数・各位置の型が一致するタプルを使います。変数や関数の戻り値も使えます。構築式では左辺の型から要素の型を推論するため、`a: u8` と `ok: bool` に対して `(a, ok) = (42, true);` と書けます。

右辺全体を一度だけ評価し、その結果を左から順に書き戻します。右辺の評価中に起きた変数の更新は、後続の要素から見えます。評価の途中で停止したときは、それまでの副作用は残り、分割代入による書き戻しは行いません。

分割代入は独立した文として書きます。値を求める式の中、C形式の `for` の節、`defer` の直後の単文には書けません。`defer { ... }` のブロック内には書けます。空や1名の左辺、末尾カンマは使えません。`(a) = v;` は単一変数への代入です。実行結果と診断例は[分割代入の検証記録](../.kiro/specs/tuple-assignment/verification/task-3.md)にまとめています。

## 標準OptionとResult

`std.Option<T>`は値がある場合を`Some(T)`、無い場合を`None`で表します。`std.Result<T, E>`は成功を`Ok(T)`、失敗を`Err(E)`で表します。

同梱の`std`は、どの`.cyt`ファイルからも`import std;`なしで`std.`を付けて参照できます。`import std;`は書いても動作が変わらず、旧版のソースとの互換のために受け付けます。同じファイルで2回書くと`duplicate import`になり、ほかの宣言より後に書くと構文エラーになります。`Some(1)`、`Option<i32>`、`min::<i32>`のように`std.`を省いた名前は使えません。

`std`はモジュール名として予約されています。rootと同じディレクトリに大小文字まで一致する`std.cyt`があると、ソースが`std`を使っていなくてもエラーになります。ファイルに限らず、ディレクトリや読み込めない項目でも同じです。`Std.cyt`のように大小文字が異なる名前は`std.cyt`と見なさず、同梱版を使います。関数・`extern "C"`関数・`struct`・`enum`・`trait`・定数の名前、関数とクロージャの仮引数、`let`・パターン・`for`の束縛、汎用関数の型仮引数にも`std`は使えません。`struct`のフィールド名、`enum`の列挙子名、`trait`のメソッド名と仮引数名には使えます。

次の例は`import std;`を書かずに標準型と`checked_add`を使います。終了コードは42です。

```cytlus
fn half(value: i32) -> std.Option<i32> {
    if value % 2 != 0 { return std.Option::<i32>::None(); }
    return checked_add(value / 2, 0);
}

fn main() -> i32 {
    return match (half(84)) {
        std.Option::Some(n) => n,
        std.Option::None() => 0,
    };
}
```

次の例は関数名に`std`を使うため拒否されます。

```cytlus
fn std() {}

fn main() {}
```

```text
error: function name `std` conflicts with imported module `std`
```

`Option`と`Result`の判定・変換関数は[標準ライブラリの利用ガイド](STD.md)を参照してください。

次の例は、負のキーを失敗、0を値あり、正のキーを値なしとして扱います。

```cytlus
fn lookup(key: i32) -> std.Result<std.Option<i32>, i32> {
    if key < 0 { return std.Result::<std.Option<i32>, i32>::Err(2); }
    if key == 0 {
        return std.Result::<std.Option<i32>, i32>::Ok(std.Option::<i32>::Some(39));
    }
    return std.Result::<std.Option<i32>, i32>::Ok(std.Option::<i32>::None());
}

fn score(key: i32) -> i32 {
    return match(lookup(key)) {
        std.Result::Ok(value) => match(value) {
            std.Option::Some(n) => n,
            std.Option::None() => 1
        },
        std.Result::Err(code) => code
    };
}

fn main() -> i32 { return score(0) + score(1) + score(-1); }
```

この例を変換して生成Cをビルドすると、実行時の終了値は39 + 1 + 2で42です。構築は、型が決まっている場所では[型引数を省略して](GENERIC_TYPES.md#構築での型引数の省略)`std.Option::Some(value)`や`std.Option::None()`と書けます。この例のように`std.Option::<T>::Some(value)`と明示することもでき、型が決まらない場所では明示が必要です。matchのpatternには型引数を書きません。payload型はmatch対象から決まり、`None()`には構築時もpatternでも括弧が必要です。通常の関数で受け渡せます。copy/moveや観察matchには他のenumと同じ規則が適用されます。標準Result・Optionの早期返却には後置の`?`を使えます。

## 後置`?`によるResultの早期返却

式`r?`は`r`をその場で一度だけ評価し、`Ok(value)`なら`value`を取り出します。`Err(error)`なら、その式が書かれた関数から同じ`error`を`Err`として返します。無名関数内では、その無名関数から返します。

入力が同梱の`std.Result<T, E>`で、その関数が同梱の`std.Result<U, E>`を直接返す場合に使えます。成功型の`T`と`U`は異なってもかまいません。エラー型`E`は一致する必要があり、暗黙変換しません。汎用関数でも、宣言からこの条件を確認できれば型仮引数を使えます。利用者定義の同形enumや、Resultを包んだ別の型には使えません。

次の例は、負の個数をエラー、0を在庫なし、正の個数を在庫ありとして返します。

<!-- postfix-example: available -->
```cytlus
fn count(raw: i32) -> std.Result<i32, i32> {
    if raw < 0 { return std.Result::<i32, i32>::Err(2); }
    return std.Result::<i32, i32>::Ok(raw);
}

fn in_stock(raw: i32) -> std.Result<bool, i32> {
    let n = count(raw)?;
    return std.Result::<bool, i32>::Ok(n > 0);
}

fn main() -> i32 {
    return match(in_stock(3)) {
        std.Result::Ok(true) => 0,
        std.Result::Ok(false) => 1,
        std.Result::Err(code) => code
    };
}
```

終了値は0です。`main`の`in_stock(3)`を`in_stock(0)`にすると1、`in_stock(-1)`にすると2になります。

`?`は呼び出し・メンバアクセス・添字と同じ後置の優先順位で、左から順に適用します。`f()?.field`は成功値のfield参照、`xs[i]?`は添字で得たResultの展開、`r??`は入れ子のResultの展開です。`a + f()?`は`a + (f()?)`と読みます。`?`の結果は値であり、それ自体を代入先や借用元には使えません。

短絡で飛ばした式や選ばれなかった分岐では、入力を評価しません。式の途中で`Err`を返すと、それまでの副作用は残り、未評価の部分・代入先への未実行の書込み・以降の文は実行しません。到達済みの`defer`と`errdefer`は、同じ`Err`を明示的にreturnした場合と同じ順序で実行します。`Ok`で評価を続けるときは、その位置で後始末を実行しません。move値には所有matchと同じ移動・借用規則を適用し、後始末が保護する値の移動も拒否します。入力の評価がtrapや非復帰呼び出しで停止した場合は、その停止規則に従い、`Err`としての後始末を開始しません。

次はエラー型が`u8`と`i32`で異なるため、4行40列の`?`で拒否します。Cは出力しません。

<!-- postfix-example: mismatch -->
```cytlus
fn convert(r: std.Result<i32, u8>) -> std.Result<i32, i32> {
    return std.Result::<i32, i32>::Ok(r?);
}
```

同じ関数の`defer`や`errdefer`の後始末内には`?`を書けません。未到達の式や、入力が既知の`Ok`でも静的に拒否します。後始末内で定義する無名関数の本体は、独立した関数として検査します。次は4行14列の`?`で拒否し、Cを出力しません。

<!-- postfix-example: cleanup -->
```cytlus
fn finish(r: std.Result<i32, i32>) -> std.Result<i32, i32> {
    defer { r?; }
    return r;
}
```

[文書テスト](../tests/postfix_propagation/docs.py)はこれらのコードを本文から抽出し、通常のCLIで両出力profileの受理・診断位置を確認します。成功例はGCCとClangで生成Cをビルドし、上の3通りの終了値を検査します。リポジトリのrootで`cargo build`後に`python -B tests/postfix_propagation/docs.py target/debug/cytlusc.exe`を実行してください。

## 後置`?`によるOptionの早期返却

`option?` は入力を一度だけ評価します。`Some(value)` なら `value` を取り出し、`None()` ならその場で現在の関数から `None()` を返します。入力が同梱の `std.Option<T>` で、関数の戻り型が同梱の `std.Option<U>` のときに使えます。

次の例は在庫数を調べます。個数が分かれば在庫の有無を返し、記録が欠けていれば呼び出し元にそのまま伝えます。

<!-- postfix-example: inventory -->
```cytlus
fn in_stock(count: std.Option<i32>) -> std.Option<bool> {
    let n = count?;
    return std.Option::<bool>::Some(n > 0);
}

fn main() -> i32 {
    let count = std.Option::<i32>::Some(3);
    return match(in_stock(count)) {
        std.Option::Some(true) => 0,
        std.Option::Some(false) => 1,
        std.Option::None() => 2
    };
}
```

この例の終了値は0です。個数を `Some(0)` にすると1、`None()` にすると2になります。`None()` で抜けると、明示的に返した場合と同じ順序で登録済みの `defer` が実行されます。無名関数内の `?` はその無名関数から返ります。`errdefer` を登録できるのは標準Resultを返す関数です。

OptionとResultの間で伝播したいときは、`match` で値がない場合に返すエラーや、エラーを受け取ったときの値を選びます。

## オーバーフローを値で扱う加算

通常の `+` は整数の和が値域を超えると停止します。`wrapping_add(a, b)` は折り返した値を返します。`checked_add(a, b)` は和が値域内なら `std.Option<T>` の `Some(sum)`、範囲外なら `None()` を返します。

`import std;` は不要です。同梱 `std` の扱いは[標準OptionとResult](#標準optionとresult)を参照してください。

引数は同じ整数型の2値です。対象は `i8`、`i16`、`i32`、`i64`、`u8`、`u16`、`u32`、`u64` です。片方の型が確定していれば、型が未確定の整数式はその型に合わせます。両方が未確定なら、型注釈や仮引数が要求する標準 `std.Option<T>` の整数型 `T` を使います。そのような型が求められなければ `i32` を使います。引数は左から右へ各1回評価されます。引数の計算でゼロ除算などが起きたときは、その演算の規則に従って停止します。

```cytlus
fn add_or_fallback(a: u8, b: u8, fallback: i32) -> i32 {
    return match(checked_add(a, b)) {
        std.Option::Some(sum) => sum as i32,
        std.Option::None() => fallback
    };
}

fn main() -> i32 {
    let overflow: std.Option<u8> = checked_add(250, 6);
    return match(overflow) {
        std.Option::Some(_) => 1,
        std.Option::None() => add_or_fallback(40, 2, 7)
    };
}
```

この例の終了値は42です。`250 + 6` は `u8` の値域を超えるため `None()` になり、次の加算 `40 + 2` から42を受け取ります。

## オーバーフローを値で扱う減算と符号反転

`checked_sub(a, b)` は同じ型の整数2値の差を返します。8つの固定幅整数型を使えます。たとえば `checked_sub(0u8, 1)` は `u8` の下限を割るため `None()` になります。

`checked_neg(a)` は `i8`、`i16`、`i32`、`i64` の符号を反転します。各型の最小値を正にするとその型に収まらないため、結果は `None()` です。符号なし整数の引数には診断が出ます。

どちらも `std.Option<T>` を返します。値域内の結果は `Some(value)`、範囲外は `None()` です。`import std;` は不要です。型が未確定の引数は、減算ならもう一方の確定済み整数型を使います。どの引数も確定していなければ、要求される標準 `std.Option<T>` の整数型 `T` を使い、その指定も無ければ `i32` にします。引数の計算は左から右へ各1回行い、その途中で停止する場合は通常の規則に従います。

```cytlus
fn main() -> i32 {
    let reflected: std.Option<i8> = checked_neg(-128);
    return match(reflected) {
        std.Option::Some(_) => 1,
        std.Option::None() => match(checked_sub(50, 8)) {
            std.Option::Some(difference) => difference,
            std.Option::None() => 2
        }
    };
}
```

この例では最小値の符号反転が `None()` になり、続く減算が `Some(42)` を返すため、実行時の終了値は42です。

## オーバーフローを値で扱う乗算

`checked_mul(a, b)` は同じ固定幅整数型の2値を掛けます。積が型の範囲内なら `std.Option<T>` の `Some(product)`、符号付きの上下限や符号なしの上限を超えると `None()` を返します。

`import std;` は不要です。型が未確定の引数には、もう一方の確定した整数型、呼び出し位置が求める標準 `std.Option<T>` の `T`、`i32` の順に型が決まります。引数は左から右へ各1回評価され、引数の計算で停止する場合は通常の規則に従います。

```cytlus
fn main() -> i32 {
    let product: std.Option<u8> = checked_mul(100, 3);
    return match(product) {
        std.Option::Some(_) => 1,
        std.Option::None() => match(checked_mul(6, 7)) {
            std.Option::Some(value) => value,
            std.Option::None() => 2
        }
    };
}
```

この例では `100 × 3` が `u8` の上限255を超えるため、二つ目の積42を終了値として返します。

## 検査付き除算

`checked_div(a, b)` は同じ固定幅整数型の2値から、0方向へ丸めた商を求めます。たとえば `checked_div(-85, 2)` の結果は `std.Option<i32>` の `Some(-42)` です。除数が0の場合と、符号付き整数の最小値を `-1` で割る場合は `None()` を返します。除数の0は、リテラル、定数式、実行時に求めた値のいずれでも扱えます。

`import std;` は不要です。型が未確定の引数は、もう一方の確定した整数型、呼び出し位置が求める標準 `std.Option<T>` の `T`、`i32` の順に決まります。引数を左から右へ各1回評価し、その計算中に停止する場合は通常の規則に従います。

```cytlus
fn main() -> i32 {
    let zero: std.Option<i32> = checked_div(84, 0);
    return match(zero) {
        std.Option::Some(_) => 1,
        std.Option::None() => match(checked_div(85, 2)) {
            std.Option::Some(quotient) => quotient,
            std.Option::None() => 2
        }
    };
}
```

この例の終了値は42です。

## 検査付き剰余

`checked_rem(a, b)` は同じ固定幅整数型の2値から剰余を求めます。0方向に丸めた商を `q` とすると、剰余は `a − q × b` です。たとえば `checked_rem(-7, 2)` は `std.Option<i32>` の `Some(-1)` を返します。

除数が0の場合と、符号付き整数の最小値を `-1` で割って商が型の範囲を超える場合は `None()` を返します。除数の0は、リテラル、定数式、実行時に求めた値のいずれでも扱えます。

`import std;` は不要です。型が未確定の引数は、もう一方の確定した型、呼び出し位置が求める標準 `std.Option<T>` の `T`、`i32` の順で決まります。引数は左から右へ各1回評価します。引数の計算中に停止する場合は通常の規則に従います。

```cytlus
fn main() -> i32 {
    let zero: std.Option<i32> = checked_rem(85, 0);
    return match(zero) {
        std.Option::Some(_) => 1,
        std.Option::None() => match(checked_rem(85, 43)) {
            std.Option::Some(value) => value,
            std.Option::None() => 2
        }
    };
}
```

この例の終了値は42です。

## 検査付きシフト

`checked_shl(a, b)` と `checked_shr(a, b)` は、同じ固定幅整数型 `T` の値 `a` とシフト量 `b` を受け取り、`std.Option<T>` を返します。`T` は `i8`、`i16`、`i32`、`i64`、`u8`、`u16`、`u32`、`u64` のいずれかです。`import std;` は不要です。

`b` が負、または `T` のビット幅以上なら `None()` を返します。この条件はリテラル、定数式、実行時に求めた値のいずれにも適用します。リテラル自体が `T` の表現範囲を超える場合は診断されます。範囲内のシフト量では次の値を `Some` で返します。

- `checked_shl` は `a` のビットを左にずらし、`T` のビット幅に収まる下位ビットを `T` の値として返します。ずらす前の値が負でも受理し、押し出された上位ビットは捨てます。たとえば `checked_shl(1i8, 7)` は `Some(-128i8)` になります。
- `checked_shr` は `a` のビットを右にずらします。符号なし型では上位に0を詰めます。符号付き型では符号ビットを複製し、`a` を `2` の `b` 乗で割って負の無限大方向に丸めた値になります。たとえば `checked_shr(-5i8, 1)` は `Some(-3i8)` になります。

引数は左から右へ各1回評価します。引数の評価が停止や `?` による早期返却で中断した場合は、残りの引数とシフトを評価しません。シフト量の検査とシフト計算に停止入口は不要です。プログラム全体で停止入口が不要であれば、`--freestanding` でも `cytlus_trap_handler` の実装は不要です。

<!-- checked-shifts-guide: example -->
```cytlus
fn main() -> i32 {
    let left = match(checked_shl(1i8, 7)) {
        std.Option::Some(value) => value == -128i8,
        std.Option::None() => false
    };
    let right = match(checked_shr(-5i8, 1)) {
        std.Option::Some(value) => value == -3i8,
        std.Option::None() => false
    };
    let too_wide = match(checked_shl(1i8, 8)) {
        std.Option::Some(_) => false,
        std.Option::None() => true
    };
    let negative = match(checked_shr(-5i8, -1)) {
        std.Option::Some(_) => false,
        std.Option::None() => true
    };
    return if left && right && too_wide && negative { 42 } else { 1 };
}
```

この例の終了値は42です。

## 宣言名の予約

`wrapping_`、`checked_`、`saturating_`で始まる名前は、明示的なオーバーフロー演算のために予約されています。関数・構造体・仮引数・ローカル変数・フィールドの宣言には使えず、宣言位置に診断が出ます。これはCytlusの予約規則で、Cの予約名を避けるための改名とは別です。

`wrapping_add`、`wrapping_sub`、`wrapping_mul`、`wrapping_neg`、`wrapping_div`、`wrapping_rem`、[`checked_add`](#オーバーフローを値で扱う加算)、[`checked_sub` と `checked_neg`](#オーバーフローを値で扱う減算と符号反転)、[`checked_mul`](#オーバーフローを値で扱う乗算)、[`checked_div`](#検査付き除算)、[`checked_rem`](#検査付き剰余)、[`checked_shl` と `checked_shr`](#検査付きシフト)、[`saturating_add` と `saturating_sub`](#上下限で止める飽和加減算)は実装済みです。ほかの `checked_*`・`saturating_*` と、`wrapping_shl`、`wrapping_shr` は未実装です。

`str`、`strview`、`char` は型名として予約されています。関数・trait・struct・enum・列挙子・不透明型（`extern "C" type`）・仮引数・型仮引数・定数・局所変数の名前には使えず、`` reserved type name `char` cannot be used as a variable name `` のように診断します。fieldの名前には `str` と `strview` を使えます。`char` はCのキーワードなので、fieldの名前に使うと `` `char` is a C keyword and cannot be used as a field name `` で拒否します。

## 基本型

### プリミティブ型

| 型     | C言語型    | 説明                      |
| ------ | ---------- | ------------------------- |
| `i8`   | `int8_t`   | 8ビット符号付き整数       |
| `i16`  | `int16_t`  | 16ビット符号付き整数      |
| `i32`  | `int32_t`  | 32ビット符号付き整数      |
| `i64`  | `int64_t`  | 64ビット符号付き整数      |
| `u8`   | `uint8_t`  | 8ビット符号なし整数       |
| `u16`  | `uint16_t` | 16ビット符号なし整数      |
| `u32`  | `uint32_t` | 32ビット符号なし整数      |
| `u64`  | `uint64_t` | 64ビット符号なし整数      |
| `f32`  | `float`    | 32ビット浮動小数点数      |
| `f64`  | `double`   | 64ビット浮動小数点数      |
| `bool` | `bool`     | 真偽値 (`true` / `false`) |
| `char` | `uint32_t` | Unicodeスカラー値（[文字型](#文字型-char)） |
| `str`  | 生成する構造体（[文字列](#文字列)） | 不変のUTF-8テキスト |
| `strview` | `str` と同じ構造体（[借用文字列](#借用文字列)） | 借用中に読み取れるUTF-8テキスト |

### リテラル

```cytlus
// 整数リテラル
let x: i32 = 42;
let y: i64 = -100;

// 浮動小数点リテラル
let pi: f32 = 3.14;
let e: f64 = 2.71828;

// 真偽値リテラル
let flag: bool = true;
let done: bool = false;

// 文字列リテラル
let name: str = "Cytlus";

// バイトリテラル
let initial: u8 = b'C';

// 文字リテラル
let letter: char = 'あ';
```

バイトリテラルの型は`u8`です。`b'A'`の値は65になります。印字可能なASCII文字から `\` と `'` を除いた1文字か、`\\`、`\'`、`\n`、`\r`、`\t`、`\0`のいずれかを書きます。空、複数文字、非ASCII、未知のエスケープや閉じていないリテラルはコンパイルエラーになります。整数型として使うときも暗黙の型変換はありません。

文字リテラルの型は`char`です。[文字型 `char`](#文字型-char)を参照してください。

### 文字型 `char`

`char` は1つのUnicodeスカラー値を表す型です。値は U+0000〜U+D7FF と U+E000〜U+10FFFF のいずれかで、サロゲート（U+D800〜U+DFFF）は値にできません。生成Cでは `uint32_t` です。

`char` はコピーできる型で、組み込みの境界 `Copy`・`Eq`・`Ord` を満たします。変数（`let mut` への再代入を含む）、仮引数、戻り値、structのfield、enumのpayload、固定長配列とタプルの要素、汎用関数・汎用型の型引数に使えます。`&char`、`&mut char`、`&[char]`、`&mut [char]` の関数引数も、整数と同じ規則で使えます。freestandingでもhostedと同じ規則で使えます。

次の位置に `char` を含む型を書くと、コンパイルエラーになります。

- 外部C関数の仮引数と戻り値、`#[export]` 関数の仮引数と戻り値、`#[repr(C)]` structのfield。Cとの受け渡しに使えない型として拒否します。Cの `char` は `c_char` か `u8` で扱います。
- トップレベルの `const` の型、`const fn` の仮引数と戻り値。`const fn` の本体で文字リテラルを評価する場合も、未対応のエラーになります。

`char` は型名として予約されています。名前の規則は[宣言名の予約](#宣言名の予約)を参照してください。

#### 文字リテラル

`'` で囲んだ1つのスカラー値を書くと、`char` の値になります。`'a'`、`'あ'`、`'😀'` のように、ASCII以外もそのまま書けます。次のエスケープも使えます。

| 書き方 | 値 |
| --- | --- |
| `\n`、`\r`、`\t` | 改行、復帰、タブ |
| `\\`、`\'`、`\"` | `\`、`'`、`"` |
| `\0` | U+0000 |
| `\u{...}` | 1〜6桁の16進数字（大文字・小文字可）で書いたスカラー値。`'\u{3042}'` は `'あ'` |

`\u{...}` は文字列リテラルでも使えます。そのスカラー値をUTF-8で表したバイト列が、その位置に入ります。`"\u{0}"` は `"\0"` と同じく、埋め込みNULを含む長さ1の `str` です。バイトリテラル `b'A'` は `u8` です。バイトリテラルでは `\u{...}` を書けず、`b'\u{41}'` はバイトリテラルの誤りとして拒否します。

次の場合は、文字リテラルの位置を示してコンパイルエラーになります。

- 空のリテラル、2つ以上のスカラー値を含むリテラル。結合文字を後ろに付けた `'é'` も含みます。
- エスケープしていない `'` と `\`、改行、制御文字（U+0000〜U+001F、U+007F）を含むリテラル
- 未知のエスケープを含むリテラル、閉じる `'` のないリテラル

次の `\u{...}` は、エスケープの位置を示してコンパイルエラーになります。

- `{}` の中が空、7桁以上、または16進数字以外を含む
- `\u` の後に `{` か `}` がない
- 数値がサロゲートか U+10FFFF を超える

次の例は `'\u{D800}'` を拒否します。

<!-- io-example: char-surrogate-escape -->
```cytlus
fn main() -> i32 {
    let c = '\u{D800}';
    return 0;
}
```

```text
error: invalid unicode escape `\u{D800}`: surrogate code points are not characters
 --> main.cyt:2:14
  |
2 |     let c = '\u{D800}';
  |              ^^^^^^^^
```

#### 文字の比較

`char` どうしは `==`、`!=`、`<`、`<=`、`>`、`>=` で比べられ、スカラー値の大小で判定した `bool` を返します。`'a' < 'あ'` は `true` です。整数や `str` など別の型との比較は、暗黙の変換をせずにコンパイルエラーになります。算術・ビット・シフト・論理の演算子、単項の `-` `!` `~`、複合代入も使えません。

<!-- io-example: char-arithmetic -->
```cytlus
fn main() -> i32 {
    let c = 'a';
    let next = c + 1;
    return 0;
}
```

```text
error: `+` does not accept `char`
 --> main.cyt:3:16
  |
3 |     let next = c + 1;
  |                ^
```

#### 文字の `match`

`char` を `match` の対象にするとき、patternには文字リテラル、両端が文字リテラルの範囲（`'a'..'z'` は終点を含まず、`'a'..='z'` は含む）、`_`、名前束縛を書けます。`|` で並べることもできます。範囲の意味は整数の範囲patternと同じです。enum・タプル・struct・固定長配列のpatternの中、`let` と `let else` のpattern、ガード付きの腕でも、整数と同じ規則で使えます。

範囲がサロゲートの領域をまたぐときは、範囲内の有効なスカラー値だけに一致します。`'\u{0}'..='\u{10FFFF}'` は `char` の全値を覆います。網羅性の検査はサロゲートを除く全スカラー値が対象で、サロゲートの範囲を覆う腕は要りません。覆われない値があると、整数の `match` と同じ形式の診断で拒否し、反例を文字リテラルの形で示します。印字可能なASCII文字はそのまま、`'` と `\` は `'\''` と `'\\'`、それ以外は `'\u{80}'` のように `\u{...}` で書きます。

範囲の始点が終点より後にある場合と、範囲がスカラー値を1つも含まない場合は、整数の範囲patternと同じくコンパイルエラーです。`char` を照合する位置に整数・バイトリテラル・文字列のpatternを書いた場合と、整数を照合する位置に文字リテラルを書いた場合は、型の不一致で拒否します。

次の例は、文字リテラル・比較・`match`・出力をまとめて使います。`kind('Z')` は `letter`、`kind('あ')` は `other` です。`%3c` は `%s` と同じくバイト数を単位に空白で埋めるので、`'a'` には空白が2つ付き、3バイトの `'あ'` は埋めずに全バイトを書きます。

<!-- io-example: char-values -->
```cytlus
import io;

fn kind(c: char) -> str {
    return match (c) {
        'a'..='z' | 'A'..='Z' => "letter",
        '0'..='9' => "digit",
        ' ' | '\t' | '\n' => "space",
        '\u{80}'..='\u{10FFFF}' => "other",
        _ => "ascii",
    };
}

fn report() -> std.Result<Unit, io.Error> {
    let a = 'a';
    let wide = 'あ';
    io.println(a)?;
    io.println(wide)?;
    io.println('\u{1F600}')?;
    io.println(wide as u32)?;
    io.println(a < wide)?;
    io.println(kind('Z'))?;
    io.println(kind('7'))?;
    io.println(kind(wide))?;
    io.println(kind('#'))?;
    io.printf("[%c|%-3c|%3c|%3c]", a, a, a, wide)?;
    io.println()?;
    return io.println("\u{3042}\u{0}".len);
}

fn main() -> i32 {
    return match (report()) {
        std.Result::Ok(_) => 0,
        std.Result::Err(_) => 1,
    };
}
```

終了コードは0です。標準出力は次のとおりです。行末は環境標準の改行です。

```text
a
あ
😀
12354
true
letter
digit
other
ascii
[a|a  |  a|あ]
4
```

次の例は、`'\u{0}'..='\u{7F}'` までしか覆っていない `match` を拒否し、反例として `'\u{80}'` を示します。

<!-- io-example: char-match-witness -->
```cytlus
fn class(c: char) -> i32 {
    return match (c) {
        'a'..='z' => 1,
        '\u{0}'..='\u{7F}' => 2,
    };
}

fn main() -> i32 {
    return class('a');
}
```

```text
error: non-exhaustive `match`: `'\u{80}'` is not covered
 --> main.cyt:2:12
  |
2 |     return match (c) {
  |            ^^^^^^^^^^^
```

#### 文字と整数の変換

`as` で `char` と `u32`・`u8` の間を変換できます。

| 式 | 結果 |
| --- | --- |
| `c as u32` | `char` の値 `c` のスカラー値 |
| `b as char`（`b` は `u8`） | スカラー値が `b` と等しい文字（U+0000〜U+00FF）。常に成功します |
| `n as char`（`n` は `u32`） | `n` が有効なスカラー値ならその文字 |

接尾辞のない整数リテラル（`65 as char`、`0x3042 as char`）は `as` の変換元として受け付け、`u32` の値として扱います。`c as u8`、`u32`・`u8` 以外の整数型との変換、`c as char` は未対応の変換としてコンパイルエラーになります。

`n as char` の `n` がスカラー値の範囲外（サロゲートまたは U+10FFFF 超）のとき、`n` が定数として扱われる式（`0xD800`、`0xD800u32` など）ならコンパイルエラーです。実行時にその値になった場合は、ほかの `as` の範囲外と同じく実行を停止します（hostedでは `abort()`、freestandingでは `cytlus_trap_handler`）。負の整数リテラルは `` `-1` does not fit in `u32` `` のようなコンパイルエラーになり、`-0 as char` は `0 as char` として受け付けます。

停止させずに範囲外を扱うには、標準関数[`std.char_from_u32`](STD.md#文字への変換)を使います。`std.Option<char>` を返し、範囲外なら `None()` です。

次の例は、`char` と `u32`・`u8` を相互に変換し、`std.char_from_u32` が `0xD800` と `0x110000` で `None()` を返すことを示します。

<!-- io-example: char-conversion -->
```cytlus
import io;

fn code_of(c: char) -> u32 {
    return c as u32;
}

fn show(n: u32) -> std.Result<Unit, io.Error> {
    return match (std.char_from_u32(n)) {
        std.Option::Some(c) => io.println(c),
        std.Option::None() => io.println("none"),
    };
}

fn report() -> std.Result<Unit, io.Error> {
    io.println(code_of('A'))?;
    io.println(code_of('😀'))?;
    io.println(65 as char)?;
    io.println(0xE9u8 as char)?;
    show(0x3042)?;
    show(0xD800)?;
    show(0x110000)?;
    return show(0x41);
}

fn main() -> i32 {
    return match (report()) {
        std.Result::Ok(_) => 0,
        std.Result::Err(_) => 1,
    };
}
```

終了コードは0です。標準出力は次のとおりです。行末は環境標準の改行です。

```text
65
128512
A
é
あ
none
none
A
```

次の例は、定数 `0xD800` を `char` に変換するのでコンパイルエラーになります。

<!-- io-example: char-constant-out-of-range -->
```cytlus
fn main() -> i32 {
    let c = 0xD800 as char;
    return 0;
}
```

```text
error: `55296` is not a valid `char`
 --> main.cyt:2:13
  |
2 |     let c = 0xD800 as char;
  |             ^^^^^^^^^^^^^^
```

文字の出力は[出力できる値](#出力できる値)と[書式付きの出力](#書式付きの出力)を参照してください。

## 変数宣言

### let文

```cytlus
// 型注釈あり
let x: i32 = 10;
let name: i32 = 42;

// 型注釈なし（初期値から型を推論）
let y = 20; // 接尾辞のない整数リテラルはi32
```

型注釈のないlocalは、初期値の型をそのまま使います。期待型のない接尾辞なし整数リテラルは`i32`になります。配列リテラルは要素型と長さを決める期待型が必要なため、`let xs = [1, 2];`は未対応です。一方、型が決まっている配列式からは配列型を推論できます。

```cytlus
let source: [i32; 2] = [1, 2];
let copy = source; // copyも[i32; 2]
```

#### パターンによる束縛

`let` 宣言の左辺では、識別子だけでなく反駁不能（irrefutable）なパターンを指定して値を分解できます。

- タプルパターン: `let (a, (b, c)) = expr;`
- 構造体パターン: `let Point { x: a, .. } = expr;`（`..` による残余フィールドの省略を含む）
- 固定長配列パターン: `let [first, .., last]: [i32; 4] = expr;`（`..` による要素省略を含む）
- 単一variantのenumパターン: `let Wrapper::Value(x) = expr;`（子パターンがすべて反駁不能なもの）
- ワイルドカード: `let _ = expr;`、タプルや配列内の `_`
- 候補パターン: `let (x, _) | (_, x) = expr;`（各候補が同じ名前と型を束縛し、全体として反駁不能なもの）
- 型注釈付きの宣言: `let P: T = expr;`

次の完全なプログラムは構造体・タプル・固定長配列・単一variantのenumを分解し、終了コード0で正常終了します。

<!-- let-pattern-example: pattern-let-accepted -->
```cytlus
struct Point { x: i32, y: i32 }
enum Pack { Val(i32) }

fn sum((a, b): (i32, i32)) -> i32 {
    return a + b;
}

fn main() -> i32 {
    let (p, (q, _)) = (Point { x: 30, y: 2 }, (8, true));
    let Point { x: x, .. } = p;
    let [first, .., last]: [i32; 4] = [1, 0, 0, 1];
    let Pack::Val(v) = Pack::Val(10);
    let result = sum((x, q)) + first + last + v;
    if result != 50 { return 1; }
    return 0;
}
```

##### 反駁不能性の要件

`let` 宣言および仮引数のパターンは、対象の型に対して反駁不能でなければなりません。整数・文字列・bool・文字のリテラルや範囲、2つ以上のvariantを持つenumのパターンなど、マッチしない値が存在しうる反駁可能なパターンはコンパイル時に拒否され、マッチしない値の反例（witness）が出力されます。

<!-- let-pattern-example: pattern-let-refutable -->
```cytlus
fn main() -> i32 {
    let 1 = 0;
    return 0;
}
```

```text
error: refutable pattern in `let` binding: `0` is not covered
```

##### 評価順序と可変性・所有権

- 右辺の式は厳密に1度だけ評価され、その結果がすべての束縛変数に使われます。右辺の評価で停止した場合、後続の文は実行されません。
- パターンが束縛する変数は右辺の評価中は初期化前として扱われ、右辺の式の中から参照することはできません。
- パターンによって束縛された変数は通常の `let` と同様に不変（immutable）です。
- 右辺がmove型の値を含む場合、右辺全体が消費され、各束縛変数は移動可能な値として扱われます。束縛後の利用・再移動・未使用の規則は通常の `let` と同様です。また、右辺の構造体フィールドから部分移動することは通常の `let` と同様に拒否されます。

##### 対象外の構文位置

次の位置や構文にパターンを書くと、該当箇所に診断が出ます。

- `mut`・`ref`・参照の束縛（`let mut (a, b)` や仮引数の `mut (a, b)`）
- 右辺に `&place` と書く借用観察
- C形式 `for (let ..; ..; ..)` の初期化節
- `#[export]` 関数および外部関数（`extern`）の仮引数
- 参照型 `&T`・`&mut T` の仮引数
- `for x in` のループ変数位置
- 分割代入 `(a, b) = rhs;` の左辺（分割代入は平坦な可変変数名のみ）

<!-- let-pattern-example: pattern-let-parameter -->
```cytlus
struct Pair { left: i32, right: i32 }
fn pair((a, b): &mut Pair) {}
```
```text
error: patterns are not supported in reference parameters
```

<!-- let-pattern-example: pattern-let-mutable -->
```cytlus
fn main() { let (mut a, b) = (1, 2); }
```
```text
error: `mut`, `ref`, and reference patterns are not supported
```

<!-- let-pattern-example: pattern-let-reference -->
```cytlus
fn main() { let &x = 1; }
```
```text
error: `mut`, `ref`, and reference patterns are not supported
```

#### let-else

反駁可能なパターンに対してマッチを判定し、マッチしなければ `else` ブロックを実行して現在の関数やループを抜ける文です。

```cytlus
// 型注釈なし
let P = expr else { block };

// 型注釈あり
let P: T = expr else { block };
```

右辺の式 `expr` は厳密に1度だけ評価され、その値に対してパターン `P` のマッチを判定します。値がマッチした場合、パターンが導入する束縛変数が初期化され、`else` ブロックは実行されずに後続の文へ進みます。値がマッチしなかった場合、`else` ブロックを実行します。

##### 導入例

次の完全なプログラムは、`std.Option` の中身を取り出して早期脱出し、終了コード0で正常終了します。

<!-- let-else-example: let-else-intro -->
```cytlus
fn first_positive(xs: [std.Option<i32>; 3]) -> i32 {
    for i in 0..3 {
        let std.Option::Some(v) = xs[i] else { continue; };
        if v > 0 { return v; }
    }
    return -1;
}

fn main() -> i32 {
    let o: std.Option<i32> = std.Option::<i32>::Some(7);
    let std.Option::Some(seven) = o else { return 1; };
    let xs: [std.Option<i32>; 3] = [
        std.Option::<i32>::None(),
        std.Option::<i32>::Some(-2),
        std.Option::<i32>::Some(5)
    ];
    if seven + first_positive(xs) != 12 { return 2; }
    return 0;
}
```

ループ内では、`else` ブロックから `continue` だけでなく `break` でループ全体を抜けることもできます。

<!-- let-else-example: let-else-loop -->
```cytlus
fn sum_until_none(items: [std.Option<i32>; 5]) -> i32 {
    let mut sum = 0;
    for i in 0..5 {
        let std.Option::Some(v) = items[i] else { break; };
        if v <= 0 { continue; }
        sum += v;
    }
    return sum;
}

fn main() -> i32 {
    let xs: [std.Option<i32>; 5] = [
        std.Option::<i32>::Some(10),
        std.Option::<i32>::Some(-5),
        std.Option::<i32>::Some(20),
        std.Option::<i32>::None(),
        std.Option::<i32>::Some(30)
    ];
    if sum_until_none(xs) != 30 { return 1; }
    return 0;
}
```

##### パターンの反駁性要件

`let`-`else` のパターンは、パターンによる通常の `let` 宣言と同じ型規則で検査されますが、**反駁可能（refutable）**でなければなりません。

- 対象の型に対してすべての値を網羅している反駁不能なパターンを指定することはできません。マッチしない値が存在しない場合、`else` ブロックが実行されることはないためコンパイル時に拒否されます。

<!-- let-else-example: let-else-irrefutable -->
```cytlus
enum Boxed {
    Item(i32)
}

fn main() -> i32 {
    let Boxed::Item(x) = Boxed::Item(42) else { return 0; };
    return x;
}
```

```text
error: irrefutable pattern in `let`-`else`: the `else` block can never run
```

- `let x`、`let mut x`、名前だけを並べた `let (a, b)` は常に一致します。型注釈の有無にかかわらず、`else` を続けると、その `else` の位置に次の診断が出ます。

<!-- let-else-example: let-else-plain-binding -->
```cytlus
fn main() -> i32 {
    let x = 1 else { return 0; };
    return x;
}
```

```text
error: `let`-`else` requires a refutable pattern
```

<!-- let-else-example: let-else-let-mut -->
```cytlus
fn main() -> i32 {
    let mut x = 1 else { return 0; };
    return x;
}
```

```text
error: `let`-`else` requires a refutable pattern
```

<!-- let-else-example: let-else-flat-tuple -->
```cytlus
fn main() -> i32 {
    let (a, b): (i32, i32) = (1, 2) else { return 0; };
    return a + b;
}
```

```text
error: `let`-`else` requires a refutable pattern
```

##### elseブロックの脱出要件

`let`-`else` の `else` ブロックは、必ず `return`、`break`、または `continue` で外側へ抜けなければなりません。マッチしなかった場合に未初期化の束縛変数のまま後続の文へ進むことを防ぐためです。

- 脱出の判定は構文規則によって行われます。ブロック直下の文に `return`、`break`、`continue` のいずれかがあるか、両分岐が抜ける `if`/`else`、または全腕が抜ける `match` が必要です。
- `else` ブロック内にネストしたループの中にある `break` や `continue` は、その内側ループの制御であるため `else` ブロックからの脱出とはみなされません。
- 抜けずにブロック末尾へ到達しうる（fall-through する）`else` ブロックはコンパイル時に拒否されます。

<!-- let-else-example: let-else-fall-through -->
```cytlus
fn main() -> i32 {
    let o = std.Option::<i32>::None();
    let std.Option::Some(x) = o else {};
    return x;
}
```

```text
error: the `else` block of `let`-`else` must end with `return`, `break`, or `continue`
```

- `else` の直後は `{` でなければならず、`else if` を続けることはできません。

<!-- let-else-example: let-else-if -->
```cytlus
fn main() -> i32 {
    let o = std.Option::<i32>::None();
    let std.Option::Some(x) = o else if true { return 0; } else { return 1; };
    return x;
}
```

```text
error: expected `{` after `else`, found `if`
```

- C形式 `for` の初期化節に `let`-`else` を書くことはできません。

<!-- let-else-example: let-else-for-initializer -->
```cytlus
fn main() -> i32 {
    for (let x = 0 else { return 0; }; x < 10; x += 1) {}
    return 0;
}
```

```text
error: expected `;` after the let statement, found `else`
```

`else` ブロックを閉じた後に `;` が必要です。省くと次の文の先頭で診断されます。

<!-- let-else-example: let-else-semicolon -->
```cytlus
enum E { Hit(i32), Miss }
fn main() -> i32 {
    let E::Hit(x) = E::Hit(1) else { return 0; }
    return x;
}
```
```text
error: expected `;` after the let statement, found `return`
```

この宣言で束縛する `x` は、右辺を評価している間はまだ使えません。

<!-- let-else-example: let-else-rhs -->
```cytlus
enum E { Hit(i32), Miss }
fn main() -> i32 {
    let E::Hit(x) = E::Hit(x) else { return 0; };
    return 0;
}
```
```text
error: `x` is used before it is initialized
```

マッチに失敗して入った `else` ブロックでも、束縛名 `x` は使えません。

<!-- let-else-example: let-else-scope -->
```cytlus
enum E { Hit(i32), Miss }
fn main() -> i32 {
    let E::Hit(x) = E::Miss() else { return x; };
    return 0;
}
```
```text
error: `x` is used before it is initialized
```

##### 評価順序と可変性・所有権・スコープ

- 右辺の式は厳密に1度だけ評価されます。右辺の評価で停止（trap）した場合、パターンの検査や `else` ブロックの実行には進まずに処理が停止します。
- `else` ブロックが実行されて `return`、`break`、または `continue` で抜ける際、`let`-`else` より前に登録された `defer` および `else` ブロック内で登録された `defer` は通常のスコープ脱出規則に従って LIFO 順で実行されます。
- パターンによって導入された束縛変数は不変（immutable）であり、`let`-`else` 文の直後からその文を囲むスコープの末尾まで参照可能です。
- 束縛変数の名前は、右辺の式および `else` ブロックの中からは初期化前として扱われ、参照することはできません（外側に同名の変数が存在する場合でも未初期化エラーになります）。
- 右辺の move 型の値は、マッチの成否にかかわらず消費されます。成功した場合は、束縛した値を後続の文で使えます。

### 可変性

`let`で宣言した変数は不変です。宣言後に値を変えるには`let mut`で宣言します。

```cytlus
let x = 1;
x = 2;          // エラー: cannot assign to immutable variable `x`

let mut y = 1;
y = 2;          // OK
```

fieldや配列要素の更新も、最初の変数（root）の宣言に従います。`p.pos.x = 1`や`grid[0][1] = 1`は、`p`や`grid`が`let mut`のときだけ書けます。

```cytlus
let p = Point { x: 1, y: 2 };
p.x = 3;        // エラー: cannot assign to a field or element of immutable variable `p`

let mut q = Point { x: 1, y: 2 };
q.x = 3;        // OK
```

- 値の仮引数は不変です。例外として、`p: &mut T`は参照先を更新できます。`mut p: T`という仮引数の宣言は使えません（`mutable parameter is unsupported`）。詳しくは[関数引数の参照](#関数引数の参照)を参照してください。
- 単一代入の左辺は変数、field、配列要素のいずれかです。`f() = 1`や`(x + 1) = 2`は`invalid left-hand side of assignment`になります。
- 配列全体の代入も、代入先のrootが`let mut`なら書けます。binding自身、配列型field、多次元配列の行に同じ規則を適用します。
- 生成Cでは、不変の変数を`const`付きで宣言します（`let x: i32 = 1;` → `const i32 x = 1;`）。例外として、[繰り返しリテラル](#同じ値の配列を作る)を直接の初期値にし、宣言した変数を関数で埋める場合は、`const`が付きません。Cytlusの中で不変であることは変わりません。

## 関数

### 関数定義

```cytlus
// 戻り値なし
fn greet() {
    // ...
}

// 戻り値あり
fn add(a: i32, b: i32) -> i32 {
    return a + b;
}

// パラメータなし
fn main() -> i32 {
    return 0;
}
```

通常関数および[汎用関数](#汎用関数)の仮引数には、識別子だけでなく `P: T` の形式で反駁不能なパターンを指定できます。実引数の評価順や呼び出し側の規則、型検査は通常の名前仮引数と同じです。束縛された変数は関数本体の中で不変な仮引数として扱われます。同じ関数の仮引数間でパターンが束縛する名前が重複することはできません。`#[export]` 関数、外部関数、参照型（`&T`、`&mut T`）の仮引数にはパターンを指定できません。

### 関数呼び出し

上の例の `greet` と `add` を使います。`main` を次の定義に置き換えると、終了値は8になります。

```cytlus
fn main() -> i32 {
    let result = add(5, 3);
    greet();
    return result;
}
```

### 呼び出し中に使う無名関数

通常のCytlus関数の仮引数に`fn(i32) -> bool`のような型を書くと、呼び出し元から判定を渡せます。`fn(x: i32) -> bool { ... }`で無名関数を作り、不変の`let`で名前を付けるか、引数に直接書きます。

無名関数は、外側のローカルや値渡し仮引数のうち、本体で読む値を作成時にコピーします。元の変数を後で変更しても、無名関数が読むコピーは変わりません。このように外側の値を記憶することを捕捉と呼びます。作成しただけでは本体を実行しません。

無名関数の仮引数には名前と型を指定します。タプルなどを受け取って分解するには、本体で `let` パターンを使います。

#### 作成時の値を使う

次のプログラムの終了値は29です。`above`が覚える`limit`は3なので、5と7の判定は両方とも真になり、`count`は2を返します。最後に`main`が読む元の`limit`は9です。

<!-- closure-example: snapshot -->
```cytlus
fn count(f: fn(i32) -> bool, x: i32) -> i32 {
    let mut n = 0;
    if f(x) { n = n + 1; }
    if f(x + 2) { n = n + 1; }
    return n;
}
fn main() -> i32 {
    let mut limit = 3;
    let above = fn(x: i32) -> bool { return x > limit; };
    limit = 9;
    return 10 * count(above, 5) + limit;
}
```

#### 同期的に渡して呼ぶ

受け取り側は、その呼び出し中に無名関数を何度でも呼べます。同じ型を受け取る別の通常関数へ渡しても、同じ本体と捕捉値を使います。次の`relay`は`twice`へ転送します。コピーした`base`は3なので、終了値は7 + 8 = 15です。

<!-- closure-example: forward -->
```cytlus
fn twice(f: fn(i32) -> i32) -> i32 {
    return f(4) + f(5);
}
fn relay(f: fn(i32) -> i32) -> i32 {
    return twice(f);
}
fn main() -> i32 {
    let mut base = 3;
    let add_base = fn(x: i32) -> i32 { return x + base; };
    base = 9;
    return relay(add_base);
}
```

引数は左から右へそれぞれ1回評価し、呼ぶたびに本体を1回実行します。本体の`return`はその無名関数だけを終了し、本体内の`defer`も通常関数と同じ順で実行します。先に作った無名関数は、同じブロックの`defer`からも呼べます。

#### 使える型と保存の制限

関数型は引数の型と順序、戻り型で照合します。引数は0個以上で、具体的なコピー可能な値型を使えます。整数・`bool`・浮動小数・`str`に加え、コピー可能な配列・タプル・struct・enumも使えます。戻り型にはこれらと`Unit`を使えます。`Unit`の引数、参照・スライス・move型・無名関数型・未確定の型仮引数を含む署名は使えません。

捕捉できるのは、初期化済みでコピー可能な具体型の束縛です。配列・タプル・struct・enumも束縛全体がコピー可能なら捕捉できます。元の変数が`let mut`でも、そのコピーへの代入、要素やfieldの更新、可変借用はできません。参照・スライス・move型・別の無名関数・未確定の型仮引数を含む束縛は捕捉できません。move型のコピー可能なfieldや参照先の値を使う場合は、無名関数を作る前に独立した値へ読み出します。

無名関数は、不変のローカルに作成してそのブロック内で使うか、通常関数の対応する仮引数へ渡します。戻り値、配列・タプル・struct・enumの中には保存できません。可変ローカルでの保持や再代入、別のローカルへのコピー、比較・演算、型引数への指定もできません。

たとえば、無名関数を返す次の宣言は拒否されます。

<!-- closure-example: return -->
```cytlus
fn make() -> fn(i32) -> i32 {
    return fn(x: i32) -> i32 { return x; };
}
```

1行14列の戻り型と2行12列のリテラルに、それぞれ次の診断が出ます。

```text
error: function types are only allowed as ordinary named function parameter types
error: function literals are only allowed in immutable let bindings or matching call arguments
```

配列に保存する次の使い方も拒否されます。

<!-- closure-example: store -->
```cytlus
fn main() -> i32 {
    let f = fn(x: i32) -> i32 { return x; };
    let saved = [f];
    return 0;
}
```

3行18列の`f`に次の診断が出ます。

```text
error: callable bindings are only allowed as callees or matching call arguments
```

通常の`pub fn`にも渡せますが、`#[export]`関数の署名には無名関数の型を書けません。次の公開関数は拒否されます。`#[export]`関数の本体から内部のCytlus関数に渡すことはできます。`extern "C"`宣言の関数型は[Cコールバック](#cコールバック)を表し、無名関数は渡せません。

<!-- closure-example: external -->
```cytlus
#[export] fn attach_predicate(f: fn(i32) -> bool) {}
```

1行34列の関数型に次の診断が出ます。

```text
error: function types cannot be used in exported function signatures at the external C boundary
```

通常の関数名の一般の値化は提供しません。Cへ関数を渡す場合は、[Cコールバック](#cコールバック)の規則に従って`#[callback]`付きの関数名を指定します。無名関数の作成・転送・呼び出しはヒープ確保やOSサービスを必要とせず、hostedとfreestandingで同じ値を返します。

掲載例の検証は、リポジトリのrootで`cargo build --locked --offline`を実行してから`python tests/nonescaping_closures/docs.py --compiler target/debug/cytlusc.exe --output target/closure-docs`を実行します。出力先には未作成のディレクトリを指定してください。Windows以外では実行ファイル名の`.exe`を外してください。本文からコードを抽出し、両プロファイルの受理・拒否と、GCC・Clangでの終了値を照合します。

### 関数引数の参照

通常の関数と[汎用関数](#汎用関数)では、仮引数の型を`&T`（読み取り専用）または`&mut T`（更新可能）にすると、呼び出し元の変数・field・固定長配列の要素を参照できます。整数、bool、浮動小数、`str`、struct、固定長配列を参照先にできます。関数を呼ぶ側にも、対応する`&場所`または`&mut 場所`を書きます。

```cytlus
struct Pair { left: i32, right: i32 }
fn read(value: &i32) -> i32 { return value; }
fn write(value: &mut i32, replacement: i32) { value = replacement; }
fn read_parameter(value: i32) -> i32 { return read(&value); }
fn sum(first: &i32, second: &i32) -> i32 { return first + second; }
fn copy_field(destination: &mut i32, source: &i32) { destination = source; }
fn forward(value: &mut i32) -> i32 {
    write(&mut value, 7);
    return read(&value);
}
fn main() -> i32 {
    let mut number = 1;
    let result = forward(&mut number);
    let copy = read(&number);
    write(&mut number, 9);
    if result != 7 { return 1; }
    if copy != 7 { return 2; }
    if number != 9 { return 3; }
    if read_parameter(number) != 9 { return 4; }
    if sum(&number, &number) != 18 { return 5; }
    let mut pair = Pair { left: 1, right: 9 };
    copy_field(&mut pair.left, &pair.right);
    if pair.left != 9 { return 6; }
    if pair.right != 9 { return 7; }
    return 0;
}
```

この例の終了コードは0です。呼び出し先では`*value`のような間接参照の構文は不要です。copy可能な型では、仮引数を読むとその時点の参照先の値が得られ、`&mut T`の仮引数へ代入すると呼び出し元が更新されます。`let`の初期値・戻り値・値の実引数として使えば、値をコピーします。[move型](#move型)の参照先は値全体の取り出し・置き換えを拒否し、copy可能なfieldの読み書きと再借用を許します。参照の仮引数が別の場所を指すように変更することはできません。

- `&mut`を作れるのは、`let mut`の変数か、`&mut T`の仮引数をrootとする場所だけです。`&T`は不変の変数や値の仮引数からも作れます。
- `&mut T`の仮引数は、`&mut value`でも`&value`でも別の関数へ渡せます。`&T`から`&mut`は作れません。受け取る型と渡す構文は一致させます。`&T`を受け取る関数へは`&value`と書き、`&mut value`を暗黙に弱めることはありません。
- `&x.field[i]`は`x.field[i]`全体への参照です。呼び出し結果・リテラル・演算結果・`str`の個別のbyteや長さは参照できません。`str`全体の読み出しや置き換えはできます。[文字列のバイト列](#文字列)は共有スライスとして借りられます。
- 添字は呼び出し時に左から各1回評価し、各段の境界を検査します。範囲外なら、その後の添字・実引数・呼び出し先を実行せずに停止します。`defer`の中では、その処理を実行するときに場所を評価します。

#### 同じ場所を参照するとき

同じ呼び出しに渡す参照の場所が重なり、どちらかが`&mut`ならコンパイルエラーです。`&`どうしは重なってもかまいません。上の`sum(&number, &number)`は同じ場所を読むだけなので受理され、`copy_field(&mut pair.left, &pair.right)`は異なるfieldなので受理されます。copy可能な値の実引数は呼び出し前にコピーされるため、同じ呼び出しの`&mut`と重なっても渡せます。例えば`write(&mut number, number)`も受理されます。move値の消費と参照の場所が重なる場合は、実引数の順序にかかわらず拒否します。

別の変数をrootとする場所は重なりません。同じrootの場合はfieldと添字を順に比べ、どこかで異なるfield、または値の異なる整数定数式の添字があれば重なりません。定数として扱う式は整数リテラル・括弧・単項の`-`だけです。それ以外の添字は実行時に同じ値になる可能性を残して比較します。一方の経路がもう一方の先頭部分なら重なります。

| 場所の組 | 判定 |
|---|---|
| `point.x`と`point.y`、`a[0]`と`a[1]` | 重ならない |
| `a[i].x`と`a[0].y`、`matrix[i][0]`と`matrix[0][1]` | 後の段で分離できるので重ならない |
| スライスの`xs[i]`と`xs.len` | 要素を更新しても長さは変わらないので重ならない |
| `a[i]`と`a[0]`、`a`と`a[1]`、スライスの`xs`と`xs.len` | 重なる |

次の例は、同じ呼び出しへ競合する参照を渡すため拒否されます。

```cytlus
fn pair(first: &mut i32, second: &i32) { first = second; }
fn main() -> i32 {
    let mut value = 1;
    pair(&mut value, &value);
    return 0;
}
```

さらに、`&mut`を渡した呼び出しの実引数の外で、重なる場所を同じ完全式の中に使うこともできません。完全式は、初期値・戻り値・条件・式文・forの各節・代入の左辺と右辺を含む単位です。次の例は`update`の外にある`value`の読み出しが重なるため拒否されます。必要なら呼び出し結果を別の`let`に保存して式を分けます。

```cytlus
fn update(value: &mut i32) -> i32 { value = 2; return value; }
fn main() -> i32 {
    let mut value = 1;
    return update(&mut value) + value;
}
```

この規則は、入れ子の呼び出しでも適用されます。`f(value, update(&mut value))`や`value = update(&mut value)`も拒否します。参照どうしの比較は呼び出しごとに行いますが、入れ子の呼び出しがあることで完全式の検査を省くことはありません。

診断は、その呼び出しの外で重なる場所を使った位置に出ます。例えば`f(&mut value, update(&mut value))`では、`update`の外にある先頭の`&mut value`が対象です。

#### 参照を書けない位置

参照は通常の関数・汎用関数の仮引数と、その呼び出しの実引数に使えます。外部C関数と`#[export]`関数の仮引数では、8つの固定幅整数型、[Cの整数型](#cの整数型)、`#[repr(C)]` struct、[不透明なCハンドル](#不透明なcハンドル)への参照を使えます。[Cコールバックの状態](#呼び出し中に状態を借りるコールバック)には、通常の可変参照の型規則を使えます。変数に保存したり、戻り値・structのfield・配列要素の型にしたり、参照の参照を作ったりはできません。参照が呼び出しの外へ持ち出されないようにするための制限です。

`extern "C"`で使える参照とC側の契約は[整数を参照で渡す](#整数を参照で渡す)、[構造体を参照で渡す](#構造体を参照で渡す)、[不透明なCハンドル](#不透明なcハンドル)を参照してください。`#[export]`関数がCから受け取る参照は[Cからバッファと参照を受け取る](#cからバッファと参照を受け取る)で説明します。

### 外部C関数の呼び出し

トップレベルの`extern "C" fn`宣言で、C側に実装した関数を呼べます。本体は書かず、`;`で終えます。戻り値を省略すると`Unit`です。

```cytlus
extern "C" fn c_i32(value: i32) -> i32;
extern "C" fn c_ping();
```

C側は同じtarget ABIで、次の型と互換なprototypeを使います。同じサイズの型というだけではABIの一致を保証できません。

| Cytlus | C側の型 |
|---|---|
| `i8`, `i16`, `i32`, `i64` | `int8_t`, `int16_t`, `int32_t`, `int64_t` |
| `u8`, `u16`, `u32`, `u64` | `uint8_t`, `uint16_t`, `uint32_t`, `uint64_t` |
| [Cの整数型](#cの整数型)（`c_char`〜`c_ulonglong`、`size_t`） | 対応するCの整数型（`char`〜`unsigned long long`、`size_t`） |
| `f32` | `float`（IEEE 754 binary32） |
| `f64` | `double`（IEEE 754 binary64） |
| `bool` | `bool`（`<stdbool.h>`） |
| `#[repr(C)]` struct | 同じtag名・member名・順序のstruct（[`#[repr(C)]`構造体](#reprc構造体)） |
| [不透明なCハンドル](#不透明なcハンドル) | 所有と借用の区分に対応する、前方宣言したstructへのポインター |
| 仮引数の`&[T]`と長さ | `const T *`と宣言した整数型 |
| 仮引数の`&mut [T]`と長さ | `T *`と宣言した整数型 |
| 仮引数の`str` | `const char *` |
| 戻り値の`Unit` | `void` |

上の宣言に対応するC prototypeは次のとおりです。ゼロ引数には`void`を使います。

```c
#include <stdint.h>
int32_t c_i32(int32_t value);
void c_ping(void);
```

外部関数名はASCII英字で始まる英数字とunderscoreの31文字以内で、Cへそのまま出力します。既存のC名前安全化で拒否または改名する名前（`printf`など）は、外部宣言では拒否します。標準ライブラリを使う場合は、受理される名前のC関数で包んで呼びます。通常関数名と先頭31文字で衝突する外部名も拒否し、compilerが導入・改名する名前は固定の外部名を避けます。

呼び出しの型検査・名前解決・評価順序は通常関数と共通です。`f32`・`f64`・`#[repr(C)]` structは仮引数と戻り値で値渡しできます。`f32`と`f64`は別の型です。実引数と返す値の型は宣言した幅に一致させる必要があり、不一致はコンパイルエラーになります。8つの固定幅整数型、[Cの整数型](#cの整数型)、`#[repr(C)]` structは仮引数で参照渡しもできます。不透明型の所有値と借用の対応は[不透明なCハンドル](#不透明なcハンドル)を参照してください。スライスと文字列は[バッファと文字列を渡す](#バッファと文字列を渡す)、関数ポインターは[Cコールバック](#cコールバック)の規則に従います。`Unit`の仮引数、`str`の戻り値、`&str`、固定長配列・`#[repr(C)]`のない通常struct・生ポインターの受け渡し、可変長引数、外部変数は未対応です。浮動小数点数の形式と制限は[浮動小数点数の形式の検査](#c-float-format)、CからCytlusを呼ぶ方法は[関数の公開](#cからcytlus関数を呼ぶ)を参照してください。

外部Cの定義との型一致やメモリ安全性は、Cytlus compilerだけでは検証できません。`#[repr(C)]` structを渡す場合のC側の条件は[C側で満たす条件](#c側で満たす条件)を参照してください。外部実装はCの未定義動作を避け、正常復帰時には浮動小数の丸め環境を含むCytlusの実行前提を保つ必要があります。外部Cの終了・異常停止・非終了はそのまま伝わり、後続のCytlus処理へは進みません。

#### バッファと文字列を渡す

外部C関数がポインターと要素数を取る場合は、ポインターに対応する仮引数を`&[T]`または`&mut [T]`と宣言し、要素数の仮引数に`#[length_of(引数名)]`を付けます。外部C関数へ渡せるスライスの要素型は、8つの固定幅整数型、`c_char`、[`#[repr(C)]` struct](#構造体の配列をcと受け渡す)です。たとえば`&[u8]`はC側で`const uint8_t *`、`&mut [c_char]`は`char *`になります。

スライス1つにつき同じ宣言内の長さの仮引数を1つ指定します。長さの型は固定幅整数型または[Cの整数型](#cの整数型)です。C側の引数の順序に合わせて長さをスライスの前にも後ろにも置けます。呼び出しでは長さの位置を除いた順に、スライスとほかの実引数を渡します。長さの指定漏れや重複、同じ宣言内のスライス以外への指定、整数以外の長さ型、呼び出しでの長さの明示はコンパイルエラーになります。`#[length_of]`は、外部C宣言と[`#[export]`関数](#cからバッファと参照を受け取る)の仮引数に書けます。

`str`の値は末尾にNULがあるUTF-8の記憶域を指します。長さに末尾のNULを含めません。外部Cの`str`仮引数には`const char *`を渡します。`str`には`#[length_of]`を付けません。`str`の中に0のバイトがある場合や、スライスの要素数が宣言した長さの型に収まらない場合は、その実引数の評価中に停止します。実引数は書いた順に1回ずつ評価し、停止後は後続の実引数を評価せず、外部C関数も呼びません。

C側はスライスの要素数の範囲だけにアクセスします。長さ0でも非NULLのポインターが渡り、空の部分範囲では基底の該当位置を指します。C側は共有スライスや`str`の記憶域に書き込んではいけません。可変スライスのポインターを含め、渡されたポインターを使える期間は呼び出し中だけで、解放してはいけません。

C側の宣言を次のように書く場合の例です。

```c
#include <stddef.h>
#include <stdint.h>
int cbs_read(const uint8_t *data, size_t length, int first, int expected_length);
int cbs_text(const char *text, int example);
```

```cytlus
extern "C" fn cbs_read(data: &[u8], #[length_of(data)] length: size_t, first: c_int, expected_length: c_int) -> c_int;
extern "C" fn cbs_text(text: str, example: c_int) -> c_int;

#[export] fn cbs_run() -> i32 {
    let letters = "ABC";
    if cbs_read(&letters.bytes[1..3], b'B' as c_int, 2 as c_int) as i32 != 1 { return 1; }
    if cbs_text("Cytlus", 0 as c_int) as i32 != 1 { return 2; }
    return 0;
}
```

#### 整数を参照で渡す

`extern "C" fn`の仮引数には、8つの固定幅整数型と[Cの整数型](#cの整数型)の`&T`と`&mut T`を使えます。`&T`は対応するCの型への`const`ポインター（`const intN_t *`、`const int *`など）、`&mut T`は対応するCの型へのポインター（`intN_t *`、`int *`など）に対応します。型・符号・指す型の`const`をC宣言と一致させてください。値渡し引数とも併用できます。

次の3ファイルを同じディレクトリに保存します。`n`を7で初期化し、C関数で5を加え、読み取り用のC関数を通じて12を返す例です。

`guide.h`:

```c
#ifndef GUIDE_H
#define GUIDE_H
#include <stdint.h>
void guide_update(int32_t *value);
int32_t guide_read(const int32_t *value);
#endif
```

`guide.c`:

```c
#include "guide.h"
void guide_update(int32_t *value) {
    *value += 5;
}
int32_t guide_read(const int32_t *value) {
    return *value;
}
```

`guide.cyt`:

```cytlus
extern "C" fn guide_update(value: &mut i32);
extern "C" fn guide_read(value: &i32) -> i32;
fn main() -> i32 {
    let mut n: i32 = 7;
    guide_update(&mut n);
    return guide_read(&n);
}
```

リポジトリでビルドした`cytlusc`を使い、ファイルを保存したディレクトリで次を実行します。PowerShell 7の例です。`gcc`を`clang`に置き換えても実行できます。

```powershell
cytlusc guide.cyt > guide.generated.c
gcc -std=c11 -Wall -Wextra -Werror -pedantic-errors -c guide.c -o guide.o
gcc -std=c11 -Wall -Wextra -Werror -pedantic-errors -include guide.h -c guide.generated.c -o guide.generated.o
gcc guide.generated.o guide.o -o guide.exe
./guide.exe
$LASTEXITCODE # 12
```

生成CとC実装は別々にコンパイルします。`-include guide.h`は、独立したC宣言と生成Cのprototypeの型一致をCコンパイラで検査するための指定です。freestandingでは`cytlusc --freestanding guide.cyt`で生成し、生成Cのコンパイルに`-ffreestanding -fno-builtin`を加えます。ここでのfreestanding実行確認もホスト上で行い、実機の起動処理は扱いません。リポジトリの[掲載例の検証](../tests/extern_scalar_references/run_guide.py)は、この節からコードを抽出してGCC・Clangと両profileで実行します。

借用先は初期化済みの局所変数、借用できる整数field・配列要素、既存の参照仮引数からの再借用です。配列要素の添字はCを呼ぶ前に境界検査されます。引数は左から一度ずつ評価し、検査で停止すれば後続引数とC関数を実行しません。

同じ場所への読み取り参照を複数渡せます。可変参照は、同じ呼び出しの他の参照と重なってはいけません。重ならない場所への可変参照は併用できます。値引数での読み取りは許されるため、`update(n, &mut n)`も使えます。同じ完全式で可変借用の呼び出しの外にある重なる使用には、通常関数と同じ競合検査を適用します。

C側は次の契約を守る必要があります。CytlusコンパイラはC実装の遵守を検査しません。

- ポインターは呼び出し中に生存する初期化済みの整数を指し、`NULL`ではありません。ただし、`#[export]`関数がCから借りた領域を貸し直す場合は、[値を読む時点までに初期化されていれば](#cからバッファと参照を受け取る)十分です。対応する整数型で、その1個だけにアクセスしてください。配列要素を渡した場合も隣の要素へのアクセスは禁止です。
- 読み取り参照を通じて書き込まず、可変参照の排他性を守ってください。符号付き整数のオーバーフローなど、Cの未定義動作を起こしてはいけません。
- ポインターを解放したり、呼び出し後の利用のために保存したりしてはいけません。呼び出し終了後はポインターを使えません。

外部関数の参照引数に使える型は、8つの固定幅整数型、[Cの整数型](#cの整数型)、[`#[repr(C)]` struct](#構造体を参照で渡す)、[不透明なCハンドル](#不透明なcハンドル)です。スライス引数は[バッファと文字列を渡す](#バッファと文字列を渡す)の規則に従います。`bool`・float・固定長配列への参照、参照の戻り値・保存、生ポインター、`NULL`を渡す引数は使えません。Cytlusのローカル変数は、出力先として貸す場合も、先に初期化します。`#[export]`関数がCから借りた領域は、未初期化のまま[出力先として貸し直せます](#cからバッファと参照を受け取る)。

#### C実装とリンクする

[実行例のCytlus](../tests/e2e/cases/extern_scalars.cyt)と[対応するC実装](../tests/e2e/cases/extern_scalars.c)を使うPowerShell 7の例です。リポジトリのrootで実行すると終了コード0になります。

```powershell
New-Item -ItemType Directory -Force target | Out-Null
cargo run --quiet --bin cytlusc -- tests/e2e/cases/extern_scalars.cyt > target/extern_scalars.generated.c
gcc -std=c11 target/extern_scalars.generated.c tests/e2e/cases/extern_scalars.c -o target/extern_scalars.exe
./target/extern_scalars.exe
```

生成CとC実装は別のtranslation unitとして渡します。Cytlus CLIはCソースを生成し、Cコンパイラがコンパイルとリンクを行います。外部関数の宣言だけなら、そのC実装は不要です。生成Cに残る関数（`#[export]`関数、公開の`main`、そこから呼ばれる関数）が呼ぶ外部関数にはC実装が必要です。生成Cに残らない関数だけが呼ぶ外部関数のC実装は不要です。[生成Cに含まれる宣言](#生成cに含まれる宣言)

#### 構造体を参照で渡す

`extern "C" fn`の仮引数には、`#[repr(C)]` structの共有参照`&S`と可変参照`&mut S`を使えます。C側の仮引数はそれぞれ`const struct S *`と`struct S *`です。生成Cでは構造体を`typedef struct S { ... } S;`と定義するため、prototypeでは`const S *`と`S *`を使います。参照先のstructは型引数や`#[move]`を持てません。別のモジュールから使う型は`#[repr(C)] pub struct`の順に定義し、`&module.S`や`&mut module.S`と書きます。

局所変数、構造体のfield、固定長配列の要素を借用できます。参照仮引数からの再借用も、[通常の関数と同じ規則](#関数引数の参照)に従います。Cには借用した場所のアドレスを渡すので、可変参照を通じた更新は同じ場所に反映されます。

C実装は次の契約を守る必要があります。CytlusコンパイラはC実装の契約遵守を検査しません。

- 生成Cと同じtarget ABIでコンパイルします。structのtag名、member名、宣言順を合わせ、入れ子のstructも含めて各memberを互換なC型にします。アライメントとパディングを含むレイアウト、関数の仮引数と戻り値の型、参照先の`const`を一致させます。
- ポインターは`NULL`ではなく、呼び出し中ずっと生存する初期化済みの構造体を指します。ただし、`#[export]`関数がCから借りた領域を貸し直す場合は、[値を読む時点までに初期化されていれば](#cからバッファと参照を受け取る)十分です。借用は呼び出し中に限ります。ポインターを解放したり、後で使うために保持したり、渡された範囲の外へアクセスしたりしてはいけません。`bool`のmemberは0か1に保ちます。
- 共有借用中は、別のポインターなど他の経路からも借用範囲に書き込んではいけません。可変借用中は、借用範囲と重なる部分の読み書きを、渡されたポインターか、そこから導出したポインターに限ります。重ならない兄弟fieldや配列要素はそれぞれ独立した借用範囲です。配列要素を1つ渡しても、そのポインターから隣の要素にはアクセスできません。

次の3ファイルを同じディレクトリに保存します。`Point`の`x`を7、`y`を3で初期化し、C関数で`x`に5を加えます。Cytlus側で更新を確認してから、読み取り用のC関数で`x`を取得し、終了コード12を返します。

`guide.h`

```c
#ifndef GUIDE_H
#define GUIDE_H
#include <stdint.h>
struct Point {
    int32_t x;
    int32_t y;
};
void guide_shift(struct Point *point, int32_t dx);
int32_t guide_read(const struct Point *point);
#endif
```

`guide.c`

```c
#include "guide.h"
void guide_shift(struct Point *point, int32_t dx) {
    point->x += dx;
}
int32_t guide_read(const struct Point *point) {
    return point->x;
}
```

`guide.cyt`

```cytlus
#[repr(C)] pub struct Point { x: i32, y: i32 }
extern "C" fn guide_shift(point: &mut Point, dx: i32);
extern "C" fn guide_read(point: &Point) -> i32;

fn main() -> i32 {
    let mut point = Point { x: 7, y: 3 };
    guide_shift(&mut point, 5);
    if point.x != 12 || point.y != 3 { return 1; }
    return guide_read(&point);
}
```

ファイルを保存したディレクトリで次を実行します。PowerShell 7の例です。`gcc`は`clang`にも置き換えられます。

```powershell
cytlusc guide.cyt > guide.generated.c
gcc -std=c11 -Wall -Wextra -Werror -pedantic-errors -c guide.c -o guide.o
gcc -std=c11 -Wall -Wextra -Werror -pedantic-errors -c guide.generated.c -o guide.generated.o
gcc guide.generated.o guide.o -o guide.exe
./guide.exe
$LASTEXITCODE # 12
```

生成Cにも`struct Point`の完全定義があるため、`guide.h`を読み込むのは`guide.c`だけです。2つのCソースを別の翻訳単位としてコンパイルし、できたオブジェクトをリンクします。freestandingでは`cytlusc --freestanding guide.cyt`で生成し、生成Cのコンパイルに`-ffreestanding -fno-builtin`を加えます。[掲載例の検証](../tests/extern_repr_c_references/run_guide.py)は、この節の3ファイルを抽出し、GCC・Clangと両profileでホスト上の終了コードを確かめます。

### Cコールバック

外部C関数の関数ポインター仮引数には、`#[callback]`を付けた名前付きトップレベルの非汎用関数を渡せます。外部C宣言では仮引数の型に`fn(引数型, ...) -> 戻り型`を書き、呼び出しでは型が一致する関数名を指定します。モジュールの可視性と同名ローカルによる隠蔽は通常の名前解決に従います。

値渡しの引数と戻り値には、8つの固定幅整数型、[Cの整数型](#cの整数型)、`bool`、`f32`、`f64`、[C互換構造体](#reprc構造体)を使えます。戻り値を省略した場合と`Unit`はCの`void`に対応します。引数のない関数型はCの`(void)`に対応します。値のC型は[外部C関数の型対応表](#外部c関数の呼び出し)と同じです。

`#[callback]`は引数を取らず、重複や`#[export]`との併用はできません。この属性は固定のCシンボルを公開しません。無名関数、メソッド、汎用関数の具体化、外部C関数名はコールバックの実引数に使えません。一般の関数値への変換、生ポインターやNULLの受け渡し、Cから返る関数ポインター、関数ポインターを含む構造体は提供しません。生成ヘッダーにはコールバックの入口を含めません。

#### 呼び出し中に状態を借りるコールバック

[固定Cライブラリのヘッダー](../tests/c_interop/library/cia.h)は、次の宣言を持ちます。

```c
typedef int (*cia_visit_fn)(int value, void *user_data);
int cia_count_up(int from, int to, cia_visit_fn visit, void *user_data);
```

対応するCytlusの宣言と実行例を`callback_during_call.cyt`として保存します。

<!-- c-callback-example: callback_during_call -->
```cytlus
struct VisitState { digits: i32 }

extern "C" fn cia_count_up(from: c_int, to: c_int, visit: fn(c_int, &mut VisitState) -> c_int, #[callback_data(visit)] user_data: &mut VisitState) -> c_int;

#[callback]
fn visit(value: c_int, state: &mut VisitState) -> c_int {
    let digit = value as i32;
    state.digits = state.digits * 10 + digit;
    if digit == 4 { return 1 as c_int; }
    return 0 as c_int;
}

fn main() -> i32 {
    let mut state = VisitState { digits: 0 };
    if cia_count_up(2 as c_int, 7 as c_int, visit, &mut state) as i32 != 3 { return 1; }
    if state.digits != 234 { return 2; }
    if cia_count_up(2 as c_int, 4 as c_int, visit, &mut state) as i32 != 2 { return 3; }
    if state.digits != 23423 { return 4; }
    if cia_count_up(4 as c_int, 4 as c_int, visit, &mut state) as i32 != 0 { return 5; }
    if state.digits != 23423 { return 6; }
    return 0;
}
```

| Cytlusの位置 | Cの位置と役割 |
|---|---|
| `from: c_int`、`to: c_int` | `int from`、`int to` |
| `visit: fn(c_int, &mut VisitState) -> c_int` | `cia_visit_fn visit`。`int (*)(int, void *)`で呼べる関数ポインター |
| `#[callback_data(visit)] user_data: &mut VisitState` | `void *user_data`。`visit`が借りる状態のアドレス |
| `visit`の`state: &mut VisitState` | Cがコールバックの第2引数に渡す同じ`void *`が指す記憶場所 |

`#[callback_data(visit)]`は、同じ外部C宣言内のコールバック仮引数名を指定します。コールバック型に可変参照が1つある場合、同じ参照先の型の状態仮引数をちょうど1つ対応させます。可変参照の位置は関数型に書いた順です。状態の参照先には通常の可変参照の型規則を使い、Cの値渡しの型制限は適用しません。この例の`VisitState`に`#[repr(C)]`は不要です。

状態への共有参照、複数の参照、スライスを状態とする宣言は使えません。`#[callback_data]`は外部C宣言の状態仮引数にだけ書けます。同じ仮引数に`#[length_of]`を併用できません。状態の借用には既存の[参照の競合規則](#関数引数の参照)とmoveの規則が適用されます。

Cライブラリの提供者は次の条件を守ります。コンパイラはC実装が守っているかを検査できません。

- 状態のアドレスは外部C関数の呼び出し中だけ有効です。C側はそのアドレスを変更せずに対応するコールバックへ渡し、状態を直接読み書きしません。
- 状態へのアクセスは排他的です。同じ状態を使うコールバックを同時に実行せず、各回の呼び出しを順に完了させます。
- 状態を借りるコールバックは外部C関数から戻る前にすべて終了させます。戻った時点で、C側は状態のアドレスの保持・利用を終えます。

各回のコールバックは同じ記憶場所を更新します。外部C関数から戻ると可変借用が終了し、呼び出し側は更新後の状態を読んだり、再び借りたりできます。

`cia_count_up`は`from`以上`to`未満の値を順に渡し、コールバックが最初に非0を返した回で停止します。戻り値は呼んだ回数です。この例は、2・3・4の3回で停止して`digits`が234になること、続く2・3の2回で23423になること、空の範囲では0回で状態が変わらないことを確かめ、終了コード0を返します。

#### 状態を持たないコールバックを保存する

同じ固定ヘッダーの保存型APIは次の宣言を持ちます。

```c
typedef int (*cia_handler_fn)(int event);
void cia_set_handler(cia_handler_fn handler);
int cia_dispatch(int event);
```

次を`callback_stored.cyt`として保存します。

<!-- c-callback-example: callback_stored -->
```cytlus
extern "C" fn cia_set_handler(handler: fn(c_int) -> c_int);
extern "C" fn cia_dispatch(event: c_int) -> c_int;

#[callback]
fn handler(event: c_int) -> c_int {
    return ((event as i32) * 2 + 3) as c_int;
}

fn main() -> i32 {
    if cia_dispatch(5 as c_int) as i32 != -1 { return 1; }
    cia_set_handler(handler);
    if cia_dispatch(7 as c_int) as i32 != 17 { return 2; }
    if cia_dispatch(9 as c_int) as i32 != 21 { return 3; }
    return 0;
}
```

`handler: fn(c_int) -> c_int`は`cia_handler_fn`に対応し、`event: c_int`と戻り値はCの`int`です。保存する関数は外側の値を捕捉せず、借用した状態を受け取りません。参照のないコールバック型に`#[callback_data]`で状態を対応させることはできません。C側は登録呼び出しから戻った後も関数ポインターを保存し、宣言に従って呼べます。

登録・置き換え・登録解除の条件は、利用するC APIの契約に従ってください。[固定C実装](../tests/c_interop/library/cia.c)では、`cia_set_handler(handler)`が現在の登録を置き換えます。未登録の`cia_dispatch`は-1を返し、登録後は保存した関数にイベントを渡して、その戻り値を返します。この例は登録前の-1と、登録から戻った後の2回の結果17・21を確認し、終了コード0を返します。

固定C APIはC側からの`cia_set_handler(NULL)`による登録解除に対応し、解除後の`cia_dispatch`は再び-1を返します。Cytlusから渡せるのは`#[callback]`付きの関数名で、NULLを渡す構文は提供しません。別のC APIを使うときも、そのAPIが定める保存期間と解除方法を確認してください。

#### 固定Cライブラリとビルドする

リポジトリのrootで、上の2つのソースをそれぞれ次の手順でビルドします。`cia.h`と`cia.c`は掲載のリンク先にある固定ファイルをそのまま使います。生成Cにヘッダーを強制的に読み込ませて宣言を照合し、Cライブラリは別の翻訳単位でコンパイルします。

```sh
cargo build --locked --offline
target/debug/cytlusc callback_during_call.cyt > callback_during_call.c
gcc -std=c11 -O0 -pedantic-errors -Werror=incompatible-pointer-types -include tests/c_interop/library/cia.h -c callback_during_call.c -o callback_during_call.o
gcc -std=c11 -O0 -pedantic-errors -c tests/c_interop/library/cia.c -o cia.o
gcc callback_during_call.o cia.o -o callback_during_call
./callback_during_call
target/debug/cytlusc callback_stored.cyt > callback_stored.c
gcc -std=c11 -O0 -pedantic-errors -Werror=incompatible-pointer-types -include tests/c_interop/library/cia.h -c callback_stored.c -o callback_stored.o
gcc callback_stored.o cia.o -o callback_stored
./callback_stored
```

Windowsでは実行ファイル名に`.exe`を付けます。freestandingでも同じ結果を返します。生成時に`--freestanding`を付け、生成Cのコンパイルに`-ffreestanding -fno-builtin`を加え、[停止ハンドラー](#freestanding向けの出力)を別の翻訳単位で用意してリンクしてください。

既存ランナーでの検証は`pwsh -NoProfile -File tests/c_callbacks/run_runtime.ps1 -Compiler gcc -Std c11 -Opt O0 -Profile hosted,freestanding`です。掲載した2つの例と同じソースに加え、ABI型や評価順のケースも実行します。C側の振る舞いの詳細は[C連携の合格条件](C_INTEROP_ACCEPTANCE.md)を参照してください。

### CからCytlus関数を呼ぶ

トップレベルの通常関数の直前に`#[export]`を書くと、関数名を固定のC symbolとして公開します。公開signatureは外部C呼び出しと同じ8つの固定幅整数型、[Cの整数型](#cの整数型)、`f32`、`f64`、`bool`、`#[repr(C)]` structの値渡し（仮引数・戻り値）と、`Unit`戻り値を扱います。`f32`はCの`float`、`f64`はCの`double`に対応します。戻り値を省略した関数も`Unit`です。仮引数では、[スライスと参照](#cからバッファと参照を受け取る)も受け取れます。公開signatureの制限は、本体のlocal変数や通常のcalleeの型を制限しません。

公開名はASCII英字で始まる英数字とunderscoreの31文字以内です。既存のC名前安全化で拒否・改名する名前や、別の固定名・通常関数名との先頭31文字の衝突を拒否します。短い名前がprefixであるだけなら衝突にはなりません。`#[export] fn main`は初版の対象外です。属性はトップレベルの通常関数にだけ付けられ、属性外の`export`は通常の識別子です。

#### Cytlus側にmainを書かない

[実行例のCytlus](../tests/e2e/cases/export_abi.cyt)は次のとおりです。

```cytlus
extern "C" fn c_unit_mark(value: i32);
#[export] fn export_i8(value: i8) -> i8 { return value; }
#[export] fn export_i16(value: i16) -> i16 { return value; }
#[export] fn export_i32(value: i32) -> i32 { return value; }
#[export] fn export_i64(value: i64) -> i64 { return value; }
#[export] fn export_u8(value: u8) -> u8 { return value; }
#[export] fn export_u16(value: u16) -> u16 { return value; }
#[export] fn export_u32(value: u32) -> u32 { return value; }
#[export] fn export_u64(value: u64) -> u64 { return value; }
#[export] fn export_bool(value: bool) -> bool { return !value; }
#[export] fn export_explicit_unit() -> Unit { c_unit_mark(1); }
#[export] fn export_omitted_unit() { c_unit_mark(2); }
#[export] fn export_zero() -> i32 { return 42; }
```

#### C側にprototypeとmainを書く

[対応するC caller](../tests/e2e/cases/export_abi.c)では、8整数・`bool`・`Unit`の互換prototypeを手書きします。ゼロ引数には`void`を使います。

```c
#include <stdint.h>
#include <stdbool.h>

int8_t export_i8(int8_t value);
int16_t export_i16(int16_t value);
int32_t export_i32(int32_t value);
int64_t export_i64(int64_t value);
uint8_t export_u8(uint8_t value);
uint16_t export_u16(uint16_t value);
uint32_t export_u32(uint32_t value);
uint64_t export_u64(uint64_t value);
bool export_bool(bool value);
void export_explicit_unit(void);
void export_omitted_unit(void);
int32_t export_zero(void);

static int32_t marks;
void c_unit_mark(int32_t value) { marks = marks * 10 + value; }

int main(void) {
    if (export_i8(INT8_MIN) != INT8_MIN || export_i8(INT8_MAX) != INT8_MAX) return 1;
    if (export_i16(INT16_MIN) != INT16_MIN || export_i16(INT16_MAX) != INT16_MAX) return 2;
    if (export_i32(INT32_MIN) != INT32_MIN || export_i32(INT32_MAX) != INT32_MAX) return 3;
    if (export_i64(INT64_MIN) != INT64_MIN || export_i64(INT64_MAX) != INT64_MAX) return 4;
    if (export_u8(0) != 0 || export_u8(UINT8_MAX) != UINT8_MAX) return 5;
    if (export_u16(0) != 0 || export_u16(UINT16_MAX) != UINT16_MAX) return 6;
    if (export_u32(0) != 0 || export_u32(UINT32_MAX) != UINT32_MAX) return 7;
    if (export_u64(0) != 0 || export_u64(UINT64_MAX) != UINT64_MAX) return 8;
    if (!export_bool(false) || export_bool(true)) return 9;
    export_explicit_unit();
    export_omitted_unit();
    if (marks != 12 || export_zero() != 42) return 10;
    return 0;
}
```

#### 生成・compile・link・実行

PowerShell 7でリポジトリのrootから実行します。生成CとC callerを別translation unitとして渡し、終了コード0を確認します。

```powershell
New-Item -ItemType Directory -Force target | Out-Null
cargo run --quiet --bin cytlusc -- tests/e2e/cases/export_abi.cyt > target/export_abi.generated.c
gcc -std=c11 target/export_abi.generated.c tests/e2e/cases/export_abi.c -o target/export_abi.exe
./target/export_abi.exe
```

CLIは通常どおりCソースを出力します。Cytlus側の`main`もC callerも、C生成時には不要です。

#### C側で満たす条件と公開指定の範囲

生成Cとcallerは同じtarget ABIと互換なprototypeでcompileします。同じサイズの型だけでは互換性を保証できません。C側は未定義動作を避け、実行するCytlus処理に必要なtargetと実行環境を保つ必要があります。本体で浮動小数演算を使う場合は、既存の形式・丸め環境等の前提も適用されます。外部translation unitの型不一致やメモリ安全性はCytlus compilerだけでは検証できません。`#[repr(C)]` structを受け渡す場合のtag名・member名・順序・C型の一致と`bool` memberの値の条件は[C側で満たす条件](#c側で満たす条件)を参照してください。

公開関数の本体も通常の型検査・評価順序・停止規則に従います。検査違反、外部Cによる終了、非復帰に達した場合は、成功値を返してcallerの後続処理へ進みません。

`#[export]`は固定名と公開signatureの型を検証する指定です。Cの宣言も生成するには、次の節のCLIオプションを指定します。DLL visibility、新しいlibrary mode、`#[export]`以外の出力を強制する指定は提供しません。`#[export]`を付けない関数は内部リンケージ（`static`）で出力され、別のC翻訳単位からは参照できません。[リンケージ](#リンケージ)に規則を、[移行](#内部リンケージへの移行)に旧版からの変更をまとめています。保持する関数だけが生成Cに残るので、その中のextern参照がlink依存になります。

#### Cヘッダーを生成して別翻訳単位から呼ぶ

`--emit-header <path>`を指定すると、通常の生成Cを標準出力へ出し、指定したパスへCヘッダーを作成します。hostedでは`cytlusc <source_file> --emit-header <path>`、freestandingでは`cytlusc --freestanding <source_file> --emit-header <path>`を使います。ヘッダーを指定しない従来の呼び出し方も使えます。同じプログラムとプロファイルから生成するヘッダーは、出力先や実行時刻によらず同じ内容になり、同じtranslation unitで複数回includeできます。

ヘッダーは、公開する`#[export]`関数とそのsignatureに必要な公開型だけを宣言します。8つの固定幅整数型は`<stdint.h>`、`bool`は`<stdbool.h>`、`size_t`は`<stddef.h>`から取り込みます。Cの整数型は対応するC型名で宣言します。`f32`と`f64`はそれぞれ`float`と`double`です。戻り値を省略した関数または`Unit`戻り値は`void`、引数のない関数は`(void)`になります。`#[repr(C)]`構造体は元のtag名・member名・型・順序を使った完全定義を出し、入れ子の構造体は依存先を先に定義します。スライスと参照はポインターとして宣言し、要素・参照先・長さの型に必要な定義と標準ヘッダーも含めます。不透明型は`struct T;`とタグだけを宣言するので、`typedef struct T T;`のような別名を宣言した利用者のヘッダーとも、順序によらず一緒に取り込めます。

次の例はリポジトリrootからPowerShell 7で実行します。固定の`export_generated.cyt`は`cia_apply_transform(7)`が20、`cia_apply_transform(-4)`が-13になることを検証します。生成CとC callerを別々のC11 objectにし、生成ヘッダーのあるディレクトリだけを追加include先にしてリンクします。

```powershell
$ErrorActionPreference = 'Stop'
$work = 'target/export-header-example'
$generated = Join-Path $work 'generated'
New-Item -ItemType Directory -Force $generated | Out-Null
cargo run --quiet --bin cytlusc -- tests/c_interop/scenarios/export_generated.cyt --emit-header (Join-Path $generated 'cytlus_exports.h') > (Join-Path $work 'export_generated.c')
if ($LASTEXITCODE -ne 0) { throw "cytlusc failed: $LASTEXITCODE" }
gcc -std=c11 -I $generated -c tests/c_interop/library/cia_export.c -o (Join-Path $work 'cia_export.o')
if ($LASTEXITCODE -ne 0) { throw "gcc caller compile failed: $LASTEXITCODE" }
gcc -std=c11 -c (Join-Path $work 'export_generated.c') -o (Join-Path $work 'export_generated.o')
if ($LASTEXITCODE -ne 0) { throw "gcc generated C compile failed: $LASTEXITCODE" }
gcc (Join-Path $work 'cia_export.o') (Join-Path $work 'export_generated.o') -o (Join-Path $work 'export_generated.exe')
if ($LASTEXITCODE -ne 0) { throw "gcc link failed: $LASTEXITCODE" }
& (Join-Path $work 'export_generated.exe')
if ($LASTEXITCODE -ne 0) { throw "export_generated failed: $LASTEXITCODE" }
```

`cia_export.c`は既存の`cia_export.h`を自身のディレクトリから読み込み、`cytlus_exports.h`は生成用includeディレクトリから読み込みます。互換プロトタイプをCの呼び出し元に直接書く例は[既存ABIのC caller例](#c側にprototypeとmainを書く)を参照してください。freestanding出力をCから呼ぶ場合も同じCLI形式でヘッダーを生成できます。プログラムがtrap検査を使う場合や、スライスか参照を受け取る`#[export]`関数がある場合は、C側で`void cytlus_trap_handler(void)`を定義します。

#### Cからバッファと参照を受け取る

`#[export]`関数の仮引数には、外部C関数と同じ書き方でスライスと参照を宣言できます。Cからは、ポインターと長さを受け取る普通のC関数として呼べます。

<!-- export-buffers-example: summary -->
```cytlus
#[repr(C)]
struct Summary { count: i32, highest: i32 }

#[export]
fn checksum(frame: &[u8], #[length_of(frame)] n: size_t) -> u32 {
    let mut sum: u32 = 0;
    for byte in frame { sum += byte as u32; }
    return sum;
}

#[export]
fn summarize(samples: &[i32], #[length_of(samples)] n: size_t, out: &mut Summary) -> bool {
    if samples.len == 0 { return false; }
    out = Summary { count: 0, highest: samples[0] };
    for x in samples {
        out.count += 1;
        if x > out.highest { out.highest = x; }
    }
    return true;
}
```

生成されるヘッダーの宣言は次のとおりです。

<!-- export-buffers-example: declarations -->
```c
uint32_t checksum(const uint8_t *frame, size_t n);
bool summarize(const int32_t *samples, size_t n, Summary *out);
```

C側では、受信したバッファと、結果を書き込む変数を渡します。結果の変数は初期化せずに渡せます。`summarize`が`false`を返したときは何も書き込まれていないので、読んではいけません。長さが0なら、ポインターは`NULL`でも構いません。

<!-- export-buffers-example: caller -->
```c
#include <stdio.h>
#include "cytlus_exports.h"

int main(void) {
    uint8_t frame[4] = {1, 2, 3, 250};
    int32_t samples[3] = {4, 9, 2};
    Summary summary, unused;

    printf("%u\n", (unsigned)checksum(frame, 4));
    if (summarize(samples, 3, &summary)) {
        printf("%d %d\n", (int)summary.count, (int)summary.highest);
    }
    if (!summarize(NULL, 0, &unused)) {
        printf("empty\n");
    }
    return 0;
}
```

出力は次のとおりです。ビルド手順は[Cヘッダーを生成して別翻訳単位から呼ぶ](#cヘッダーを生成して別翻訳単位から呼ぶ)と同じです。

<!-- export-buffers-example: output -->
```text
256
3 9
empty
```

次の呼び出しは、`NULL`なのに長さが4なので、`checksum`の本体に入る前に停止します。`after`は出力されません。

<!-- export-buffers-example: stop -->
```c
#include <stdio.h>
#include "cytlus_exports.h"

int main(void) {
    printf("before\n");
    fflush(stdout);
    checksum(NULL, 4);
    printf("after\n");
    return 0;
}
```

停止の経路は範囲外の添字と同じです。hostedでは`abort()`を呼びます。freestandingでは`cytlus_trap_handler`を呼びます。スライスか参照を受け取る`#[export]`関数があると、本体に停止する処理がなくても、C側に`cytlus_trap_handler`の定義が必要です。

使える型と長さの規則は、外部C関数の仮引数と同じです。

- スライスの要素は、8つの固定幅整数型、`c_char`、[`#[repr(C)]` struct](#構造体の配列をcと受け渡す)です。スライス1つにつき、`#[length_of(引数名)]`を付けた長さの仮引数が1つ必要です。
- 参照先は、8つの固定幅整数型、[Cの整数型](#cの整数型)、`#[repr(C)]` struct、[不透明なCハンドル](#不透明なcハンドル)です。
- `str`、コールバック、不透明型の所有値は受け取れません。Cの文字列は`&[u8]`か`&[c_char]`で受け取ります。

本体では、長さの仮引数を変更できない変数として読めます。値はスライスの`len`と同じです。Cytlusからこの関数を呼ぶときは、長さを書かずに`checksum(&frame)`とします。要素数が長さの型に収まらなければ、本体に書いた処理より前に停止します。

次の表で「停止する」とした条件は、すべての仮引数について、本体に入る前に検査します。「C側の責任」とした条件はCytlusには調べられず、守らなければCの未定義動作になります。「借用した領域」は、参照が指す変数と、長さ1以上のスライスの要素が占める領域を指します。

| 内容 | 扱い |
|---|---|
| 長さが0 | ポインターが`NULL`でも、空のスライスとして受け取る |
| スライスのポインターが`NULL`で、長さが0以外 | 停止する |
| 長さが負、または`i64`の範囲を超える | 停止する |
| 参照のポインターが`NULL` | 停止する |
| ポインターが指す先に、長さ分の有効な要素がある | C側の責任 |
| 長さが0のとき、ポインターが`NULL`か、有効な値（配列の末尾の次を含む）である。解放済みの領域のポインターは渡せない | C側の責任 |
| 借用した領域のアラインメントが正しく、呼び出し中は生存する | C側の責任 |
| `&mut`で借用した領域に書き込める | C側の責任 |
| 本体や、本体が再び貸した外部C関数が値を読む時点までに、その値が初期化されている。`bool`は0か1である | C側の責任 |
| `&mut`で借用した領域が、ほかの仮引数で借用した領域と重ならない | C側の責任 |
| 呼び出し中に、借用した領域をほかの経路から書き換えない。`&mut`で借用した領域は読みもしない。別のスレッド、割り込み、本体から呼んだ外部C関数、再入した公開関数も含む | C側の責任 |
| ポインターをCytlusが保持するのは呼び出しの間だけである | Cytlusが守る |

#### 構造体の配列をCと受け渡す

外部C関数と`#[export]`関数のスライスでは、要素に[`#[repr(C)]`構造体](#reprc構造体)を使えます。C側の仮引数は、`&[S]`なら`const S *`、`&mut [S]`なら`S *`です。長さの仮引数、借用、停止の規則は、整数のスライスと同じです。

次の例では、Cが2台分の状態を配列で保持し、受信のたびに`track`へ貸します。`show_defaults`は反対に、Cytlusの配列を外部C関数`show_states`へ貸します。

<!-- repr-c-slices-example: source -->
```cytlus
#[repr(C)]
struct NodeState { seen: bool, last_seq: u8, baseline: i32 }

extern "C" fn show_states(states: &[NodeState], #[length_of(states)] n: size_t);

#[export]
fn track(states: &mut [NodeState], #[length_of(states)] n: size_t, node: u8, seq: u8) -> i32 {
    let slot = node as i64;
    if slot >= states.len { return -1; }
    let mut lost = 0;
    if states[slot].seen {
        lost = (seq as i32 - states[slot].last_seq as i32 + 255) % 256;
    }
    states[slot].seen = true;
    states[slot].last_seq = seq;
    return lost;
}

#[export]
fn show_defaults() {
    let states: [NodeState; 3] = [NodeState { seen: false, last_seq: 0, baseline: 20 }; 3];
    show_states(&states[0..1]);
}
```

生成されるヘッダーには、構造体の定義と宣言が入ります。

<!-- repr-c-slices-example: declarations -->
```c
typedef struct NodeState {
    bool seen;
    uint8_t last_seq;
    int32_t baseline;
} NodeState;

int32_t track(NodeState *states, size_t n, uint8_t node, uint8_t seq);
void show_defaults(void);
```

C側は、ヘッダーの定義で配列を宣言します。外部C関数`show_states`の宣言はヘッダーに含まれないので、C側で書きます。

<!-- repr-c-slices-example: caller -->
```c
#include <stdio.h>
#include "cytlus_exports.h"

void show_states(const NodeState *states, size_t n);

void show_states(const NodeState *states, size_t n) {
    for (size_t i = 0; i < n; i++) {
        printf("%d %u %d\n", (int)states[i].seen, (unsigned)states[i].last_seq, (int)states[i].baseline);
    }
}

int main(void) {
    static NodeState states[2];

    printf("%d\n", (int)track(states, 2, 1, 254));
    states[1].baseline = 70;
    printf("%d\n", (int)track(states, 2, 1, 1));
    show_states(states, 2);
    show_defaults();
    return 0;
}
```

2回目の`track`は、1回目に書いた連番254を読み、255と0の2件が抜けたことを返します。Cが書いた`baseline`も残っています。

<!-- repr-c-slices-example: output -->
```text
0
2
0 0 0
1 1 70
0 0 20
```

要素が構造体のときは、[前の節の表](#cからバッファと参照を受け取る)に加えて次の条件を守ります。どれもCytlusには調べられず、守らなければCの未定義動作になります。

- 構造体の定義は、タグ名、フィールドの名前・順序・型を一致させます。生成ヘッダーの定義を使えば一致します。外部C関数だけが使う構造体はヘッダーに出ないので、C側で[同じ定義を書きます](#c側で満たす条件)。
- 両側を同じtarget ABIでコンパイルします。`#pragma pack`やコンパイラの指定で、構造体の配置を変えてはいけません。生成ヘッダーを使う場合も同じです。
- Cから渡す長さが1以上なら、ポインターから長さ分の範囲が、同じ配列の要素でなければなりません。構造体1個は、長さ1の配列として渡せます。隣り合う別々の変数や、受信したバイト列を型変換しただけの領域は渡せません。
- 読まれるフィールドは、その時点までに初期化しておきます。`bool`は0か1です。外部C関数が`&mut [S]`に書き込む値も同じです。

`states[i].seen`のようなフィールドの読み書きは、ほかのフィールドを読みません。`let s = states[i];`、`for s in states`、要素の値渡しと返却は要素全体を読むので、入れ子の構造体の中身も含めて、すべてのフィールドの初期化が必要です。入れ子の構造体だけを値として読む場合は、その中のすべてのフィールドが対象で、外側のほかのフィールドは読みません。パディングは初期化しなくても構いませんが、その値がコピーで保たれるとは限りません。

`#[export]`関数は、構造体のスライスの仮引数ごとに、要素1個分のスタックを使います。長さ0で呼ばれたときに、`NULL`の代わりに使う場所です。スタックの小さい環境で大きな構造体を1個ずつ処理するなら、`&S`か`&mut S`で受け取ればこの場所は要りません。配列をまとめて受け取る場合は、対象の環境でスタックの使用量を確かめてください。

## 不透明なCハンドル

Cライブラリが内部表現を公開しない資源は、トップレベルの `extern "C" type T;` で宣言します。別々のモジュールで同じCタグを宣言すると同じ型になり、異なるタグは別の型になります。次の例は、固定ヘッダーの `typedef struct cia_counter cia_counter;` に対応します。

```cytlus
import std;

extern "C" type cia_counter;
extern "C" fn cia_counter_new(initial: c_int) -> std.Option<cia_counter>;
extern "C" fn cia_counter_add(counter: &mut cia_counter, delta: c_int) -> c_int;
extern "C" fn cia_counter_get(counter: &cia_counter) -> c_int;
extern "C" fn cia_counter_free(counter: cia_counter);
```

外部C関数では、次の型と互換なプロトタイプをC側で使います。

| Cytlusの型と位置 | C側の型 | 契約 |
|---|---|---|
| 所有値 `T` の引数・戻り値 | `struct T *` | 有効な非NULLポインターで所有を移す |
| 共有借用 `&T` の引数 | `const struct T *` | 呼び出し中だけ読み取る |
| 可変借用 `&mut T` の引数 | `struct T *` | 呼び出し中だけ排他的にアクセスする |
| 標準 `std.Option<T>` の戻り値 | `struct T *` | NULLを `None`、有効な非NULLポインターを所有値を含む `Some` として受け取る |

ローカル変数と通常関数では、ハンドルを既存のmove型として扱います。所有を移した値の再利用はコンパイルエラーです。スコープ終了や上書きで自動解放は行いません。Cの解放関数へ明示的に渡すか、`defer` で渡します。C実装は、借りたポインターを呼び出し後まで保持せず、有効性と共有・排他の条件を守ってください。

不透明型の直接構築、フィールドアクセス、比較、整数変換、参照外し、ポインター演算はコンパイルエラーです。配列要素と構造体フィールドへの格納も、直接の格納と間接の格納の両方で拒否されます。例えば、`H` が不透明型で `Box<U>` が `U` のフィールドを持つとき、`Box<H>` は使えません。`[std.Option<H>; 1]` や `struct S { slot: std.Option<H> }` も拒否されます。ローカル変数と通常関数では、`std.Option<H>`や独自の列挙型のペイロードに不透明型を保持できます。その列挙型にもmove型の規則が適用されます。

不透明型を含む標準 `Option` を外部C関数で使える位置は、`std.Option<T>` の戻り値です。外部C関数の `Option` 引数と、入れ子や独自の `Option` の戻り値はコンパイルエラーです。`#[export]` の引数には[不透明型への参照](#cからバッファと参照を受け取る)を使えます。所有値の引数と戻り値、不透明型を含む `Option` は拒否されます。

実行可能なC連携例は[`handle_lifecycle.cyt`](../tests/c_interop/scenarios/handle_lifecycle.cyt)と[`handle_create_failure.cyt`](../tests/c_interop/scenarios/handle_create_failure.cyt)です。固定ヘッダー[`cia.h`](../tests/c_interop/library/cia.h)と実装[`cia.c`](../tests/c_interop/library/cia.c)を使い、前者は作成・共有借用・可変借用・明示的解放と解放後の生存数0を、後者はNULLを`None`として扱い生存数0を確認します。C連携の合格条件は[シナリオ一覧](C_INTEROP_ACCEPTANCE.md#シナリオの状態)にあります。

## Cの整数型

Cライブラリの`int`や`size_t`のように、幅がC処理系で決まる整数型をやりとりするための組み込み型です。次の12の型があります。

| Cytlus | C言語型 | 符号 |
| --- | --- | --- |
| `c_char` | `char` | 処理系依存 |
| `c_schar` | `signed char` | 符号あり |
| `c_uchar` | `unsigned char` | 符号なし |
| `c_short` | `short` | 符号あり |
| `c_ushort` | `unsigned short` | 符号なし |
| `c_int` | `int` | 符号あり |
| `c_uint` | `unsigned int` | 符号なし |
| `c_long` | `long` | 符号あり |
| `c_ulong` | `unsigned long` | 符号なし |
| `c_longlong` | `long long` | 符号あり |
| `c_ulonglong` | `unsigned long long` | 符号なし |
| `size_t` | `size_t` | 符号なし |

各型の幅と`c_char`の符号の有無は、生成したCをコンパイルするC処理系が決めます。Cの整数型はどの固定幅整数（`i8`〜`i64`、`u8`〜`u64`）とも別の型であり、Cの整数型どうしも互いに別の型です。暗黙の変換はありません。汎用の`usize`・`isize`は提供しません。

### 使える場所と制限

Cの整数型は、Cとのやりとりと受け渡しの直前・直後にだけ使えます。

- 使える場所:
  - `extern "C" fn`、`#[export]`関数、[`#[callback]`関数](#cコールバック)と外部C宣言内のコールバック型の仮引数と戻り値（値渡し）
  - `extern "C" fn`と`#[export]`関数の仮引数での参照（`&T`は対応するC型への`const`ポインター、`&mut T`はポインター）。借用の検査とC側の契約は[整数を参照で渡す](#整数を参照で渡す)と同じです。Cから受け取る場合の契約は[Cからバッファと参照を受け取る](#cからバッファと参照を受け取る)にあります。戻り値には参照を使えません
  - ローカル変数の宣言（型注釈・初期化式からの型推論）、代入、別の変数へのコピー
  - `c_char`に限り、ローカル変数の型注釈にある配列の要素と、読み取り専用・可変スライスの要素
  - `as`による型変換の変換元と変換先
- 使えない場所:
  - 通常関数や汎用関数の仮引数と戻り値（上記のコールバックとスライス引数を除く）、structのfield（`#[repr(C)]` structを含む）、enumのペイロード、許可された位置以外の配列・スライスの要素、タプルの要素、型引数（`Option`・`Result`など）、無名関数での捕捉、定数（`const`）の型
  - これらに書いたり推論で入ったりするとコンパイルエラーになります（`` C integer type ... can only be used at the C boundary and in local variables; convert with `as` ``）
- 演算子と制御構文:
  - 算術・比較・ビットの演算子、複合代入、`checked_*`・`wrapping_*`・`saturating_*`は使えません。先に`as`で固定幅整数へ変換してから計算します（`` C integer type ... does not support ...; convert to a fixed-width integer with `as` first ``）
  - `!`・`&&`・`||`にも同じ診断が出ます。固定幅整数へ変換しても使えないので、比較で`bool`にしてから使います
  - `match`の対象にもできません。先に`as`で固定幅整数へ変換します（`` `match` cannot inspect C integer type ...; convert to a fixed-width integer with `as` first ``）
  - `c_char`の要素を含む配列は`match`の対象と`for ... in`の反復元にできません
  - リテラルの接尾辞はありません。整数リテラルから値を作るには`0 as c_int`のように`as`を使います
- 名前の予約:
  - 12の名前はstruct・enum・trait・型仮引数の名前には使えません。変数・関数・仮引数の名前としては使えます

Cの整数型のfieldを持つ`#[repr(C)]` structはまだ書けません。`int`や`long`の幅はC処理系によって異なるため、固定幅整数（`i32`など）で代用すると移植先でC側とレイアウトや型が食い違います。固定幅整数での代用は勧めません。

### 変換と実行時停止（trap）

`as`で、固定幅整数とCの整数型の間、およびCの整数型どうしを変換できます。値が変換先の型の範囲に収まればそのまま変換し、実行時に収まらなければtrapします（hostedでは`abort()`、freestandingでは`cytlus_trap_handler`を呼びます）。

範囲は、生成CをコンパイルしたC処理系の幅と符号の有無（`<limits.h>`の境界と`SIZE_MAX`など）で判定します。`c_char`の符号の有無もその処理系に従います。

定数（整数リテラル、単項`-`の適用、評価済みの整数定数）を符号なしのCの整数型へ変換するとき、負の値のようにどのC処理系でも収まらない値はコンパイルエラーになります（`` `...` does not fit in `...` on any C implementation ``）。C規格の最小範囲の外であっても処理系によっては収まる定数はコンパイル時に受理し、実行時にその処理系の範囲で検査します。

### 生成Cのヘッダーと名前の衝突

Cの整数型を使うプログラムでは、生成Cはhosted・freestandingの両方で`<stddef.h>`と`<limits.h>`を取り込みます。`<limits.h>`は、Cの整数型を使わない場合も、hostedの`i32`起動関数や固定名と整数限界マクロの衝突検査で必要になることがあります。

Cの整数型を使うプログラムでは、固定名（`extern "C" fn`・`#[export]`関数名と`#[repr(C)]` struct名）が`<stddef.h>`の名前（`size_t`・`ptrdiff_t`・`wchar_t`・`max_align_t`・`nullptr_t`・`NULL`・`offsetof`・`unreachable`）と衝突するとコンパイルエラーになります（`` fixed C name `...` conflicts with a <stddef.h> name ``）。`<limits.h>`のマクロとの衝突も、プロファイルによらず既存の規則で保護されます。

### 出力引数の例

Cライブラリに`int`の出力引数を持つ関数がある場合の例です。

C側の宣言:

```c
int get_value(int *out);
```

Cytlus側:

```cytlus
// exit: 0

extern "C" fn get_value(out: &mut c_int) -> c_int;

#[export]
fn cst_run() -> i32 {
    let mut value: c_int = 0 as c_int;
    let status: c_int = get_value(&mut value);
    if status as i32 != 0 {
        return 1;
    }
    if value as i32 != 42 {
        return 2;
    }
    return 0;
}
```

`value`を`0 as c_int`で初期化して`&mut value`（`int *`）として渡し、戻った`status`と`value`を`as i32`で固定幅整数へ変換してから比較しています。

## hostedの起動関数

通常のコンパイルでは、rootファイルの `main` がプログラムの起動関数です。引数は取らず、戻り型には `Unit` または `i32` を指定できます。戻り型を省略すると `Unit` になります。`Unit` の起動関数は `return;`、`return ();`、末尾への到達のいずれでも、正常終了するとCランタイムに0を返します。

```cytlus
fn main() {}
```

`i32` の場合、本体と登録済みの `defer` が正常に完了した後、結果が対象Cの `int` に収まればその値を返し、範囲外ならその環境の `EXIT_FAILURE` を返します。たとえば次のプログラムの起動時の戻り値は、16ビットの `int` を持つ環境では `EXIT_FAILURE`、32ビットの `int` を持つ環境では65536です。親プロセスやシェルから観測できる終了ステータスの幅は環境によります。

```cytlus
fn main() -> i32 { return 65536; }
```

Cytlusからこの `main()` を呼ぶと、どちらの環境でも呼び出し元には `i32` の65536が返ります。ライブラリを作る場合はrootの `main` を省き、C側の起動関数から [`#[export]` 関数](#cからcytlus関数を呼ぶ)を呼べます。

`i32` の起動関数には `<limits.h>` を使います。処理系によっては、生成Cが読み込む `<stdlib.h>` も `<limits.h>` のマクロを定義します。Cytlusは起動関数の有無や戻り値にかかわらず、整数限界マクロと同名の局所変数、仮引数、内部関数、`#[repr(C)]` を指定していない構造体とそのフィールドを生成時に改名します。freestanding出力でもこれらの名前を改名します。

hosted出力に残る `extern "C"` 関数や `#[export]` 関数が `CHAR_BIT` のような全対応規格に共通する整数限界マクロと同名なら、Cytlusが宣言位置を報告します。`LONG_WIDTH` のように規格や対象ヘッダーに依存する名前があれば、生成Cは `<limits.h>` を読み込みます。そのマクロが定義されている環境でCをコンパイルすると元の宣言位置に診断が出ます。この検査は `Unit` の起動関数を持つプログラムや起動関数のないライブラリにも適用します。

<a id="c-float-format"></a>

## 浮動小数点数の形式の検査

`f32`はIEEE 754 binary32、`f64`はIEEE 754 binary64を表し、生成Cではそれぞれ`float`・`double`を使います。C境界に限らず、ローカル変数、演算、リテラル、構造体のfieldなどで生成Cに出力する幅ごとに、次の`<float.h>`のマクロを検査します。hosted・freestandingの両方で同じ検査を行います。

| Cytlus / C | 満たす必要がある条件 |
|---|---|
| `f32` / `float` | `FLT_RADIX == 2`、`FLT_MANT_DIG == 24`、`FLT_MIN_EXP == -125`、`FLT_MAX_EXP == 128` |
| `f64` / `double` | `FLT_RADIX == 2`、`DBL_MANT_DIG == 53`、`DBL_MIN_EXP == -1021`、`DBL_MAX_EXP == 1024` |

幅を1つ以上出力するときだけ`<float.h>`を1回取り込み、出力する幅の条件だけを検査します。たとえば`f32`だけを出力するプログラムでは、`double`の形式は検査しません。どちらも出力しなければ`<float.h>`も形式の検査も追加しません。この検査は形式の基数・仮数精度・指数範囲を対象とし、丸めモードや`FLT_EVAL_METHOD`などの実行環境は検査しません。

条件を満たさないと、生成Cの`#error`によりCコンパイラがコンパイルを停止します。診断には満たさない型と、この節への場所が含まれます。

```text
Cytlus f32 requires C float to be IEEE 754 binary32; see docs/LANGUAGE_SPEC.md#c-float-format
Cytlus f64 requires C double to be IEEE 754 binary64; see docs/LANGUAGE_SPEC.md#c-float-format
```

診断が出た場合は、対象処理系の`float`・`double`の形式とコンパイル設定を確認してください。たとえばAVR向けGCCで`double`が32ビットの場合、64ビットの`double`を利用できる構成なら、生成Cと連携するCコードのコンパイルに`-mdouble=64`を指定します。この設定を指定できるか、また既定値が何かは、GCCのビルド時の`--with-double=`などの構成に依存します。[GCCのAVR Options](https://gcc.gnu.org/onlinedocs/gcc/AVR-Options.html#mdouble_003d)を確認し、連携するライブラリも同じABIに合わせてください。条件を満たす設定を選べない処理系向けの代替実装は提供しません。

C境界では、NaN以外の値は負のゼロ、正負の無限大、非正規化数を含めてビット列を保って受け渡します。NaNは受け取った側でもNaNとして扱えますが、符号・payload・具体的なビット列の保持は保証しません。Cの`long double`に対応する型は提供しません。外部C関数への`f32`・`f64`の型付きポインターやスライスの受け渡しは提供しません。[コールバックの状態](#呼び出し中に状態を借りるコールバック)には`&mut f32`・`&mut f64`を使えます。Cには状態のアドレスを`void *`として渡します。これらのfieldを持つ`#[repr(C)]` structへの参照とスライスは、[構造体の参照渡し](#構造体を参照で渡す)と[構造体の配列](#構造体の配列をcと受け渡す)の規則に従って使えます。

## freestanding向けの出力

`cytlusc --freestanding <source>`は、標準ライブラリのない環境向けのCを出力します。`--freestanding`は先頭に置き、その後にrootファイルを1つ指定します。ヘッダーも出力するときは、続けて`--emit-header <path>`を指定します。この形式に合わない場合は、標準エラーに使い方を表示し、標準出力を空のまま終了コード1を返します。[ヘッダー生成の例](#cヘッダーを生成して別翻訳単位から呼ぶ)

hostedでは最初の引数がrootファイルです。ヘッダー生成を指定しない場合、rootの後ろに書いた別のファイル名は無視されます。複数ファイルを一緒に変換するには、rootから必要なモジュールを`import`します。

生成Cは`<stdint.h>`と`<stdbool.h>`を常に取り込みます。Cの整数型を使う場合は`<stddef.h>`と`<limits.h>`、固定名と整数限界マクロの衝突検査が必要な場合は`<limits.h>`も取り込みます。`f32`・`f64`を出力する場合は、[形式の検査](#c-float-format)のために`<float.h>`を取り込みます。標準libraryの関数は呼びません。型・struct・評価順序・実行時検査の意味はhosted向けと共通です。freestandingでは起動処理を対象環境が用意するため、公開の`main`（rootの`main`）は、宣言どおりの引数と戻り型を持つ外部リンケージの関数として出力され、保持の起点になります。

停止を伴う実行時検査（通常の整数演算子でのオーバーフローやゼロ除数、範囲外のshift量・変換・添字、浮動小数のゼロ除算など）に失敗すると、生成Cは後続の処理より前に、利用者が定義する`void cytlus_trap_handler(void)`を1回呼びます。handlerが戻った場合は、検査に失敗した処理の後続を実行せず、無限loopで止まり続けます。停止処理を使わない入力には、handlerの宣言も出力されません。

メモリは、[`alloc.fixed`](STD.md#固定領域の使い方)で決まった大きさの領域から確保できます。ヒープを使う`alloc.heap`は提供しません。

### 利用例

Cytlusのソースです。`a + b`がオーバーフローするので、`record(2)`には達せず、handlerが呼ばれます。

```cytlus
extern "C" fn record(value: i32);

fn main() -> i32 {
    record(1);
    let a: i32 = 2147483647;
    let b: i32 = 1;
    let sum: i32 = a + b;
    record(2);
    return sum;
}
```

handlerと`record`を定義するCです。`record`は外部C関数の例で、handlerは確認用に印を出力して終了コード42で終えます。

```c
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

void record(int32_t value) {
    printf("record %d\n", (int)value);
    fflush(stdout);
}

void cytlus_trap_handler(void) {
    puts("cytlus_trap_handler called");
    fflush(stdout);
    exit(42);
}
```

handlerには`[[noreturn]]`も`_Noreturn`も付けません。生成Cの宣言は属性のない`void cytlus_trap_handler(void);`で、別のtranslation unitで`noreturn`の有無が食い違う宣言はC23の6.7.13.7p3で未定義動作になります。handlerの宣言は生成Cの宣言と同じ形に保ち、停止は本体の中（`exit`、reset、無限loopなど）で行ってください。

#### 生成・compile・link・実行

リポジトリのrootに`target`ディレクトリがなければ作成します。上の2つを`target/trap_example.cyt`と`target/trap_handler.c`として保存し、PowerShell 7でリポジトリのrootから実行します。生成Cは`-ffreestanding`でcompileし、handlerは通常のhostedのCとしてcompileして、linkします。

```powershell
cargo run --quiet --bin cytlusc -- --freestanding target/trap_example.cyt > target/trap_example.generated.c
gcc -std=c11 -ffreestanding -c target/trap_example.generated.c -o target/trap_example.o
gcc -std=c11 -c target/trap_handler.c -o target/trap_handler.o
gcc target/trap_example.o target/trap_handler.o -o target/trap_example.exe
./target/trap_example.exe
```

実行すると`record 1`、`cytlus_trap_handler called`の順に出力され、終了コードは42です。`record 2`は出力されません。clangでも`gcc`を`clang`に替えて同じ結果になります。

### 利用の前提

- handlerの定義と、停止・reset・記録などの処置は利用者の責任です。`void cytlus_trap_handler(void)`を、上のとおり属性なしでCに定義してlinkします。
- `cytlus_trap_handler`はCytlusからは宣言・定義・呼び出しできません。通常の関数・struct等の宣言がこの名前を持つと、生成C上で別の名前へ改名されます。`extern "C" fn`・`#[export]`関数・`#[repr(C)]` structの名前にすると、他の改名対象の名前と同じく診断が出てCは出力されません。
- handlerから生成Cの関数を再び呼ぶことは、利用者の責任です。
- handlerが戻ると、生成Cは無限loopで止まり続けます。利用環境の電力消費やwatchdogに影響しうるので、handlerの中で止めるかresetしてください。
- 構造体のコピーや初期化に使われる`memcpy`・`memset`のようなcompilerが生成するobject上の補助関数や、64bit除算などの`libgcc`・`compiler-rt`の関数は、利用者のtoolchainが提供します。標準libraryを呼ばないという保証は、生成Cのソースの上でのものです。
- `main`の有無とstartupは、利用者のtoolchainに従います。Cytlus側に`main`を書かず、利用者のstartupから[`#[export]`関数](#cからcytlus関数を呼ぶ)を呼ぶこともできます。
- `<stdio.h>`・`<stdlib.h>`に由来する予約名（`EOF`、`abort`など）は、freestanding向けでもhostedと同じく拒否・改名されます。整数限界マクロと同名の内部名も改名します。整数限界マクロとの衝突に対する `extern "C"` 関数と `#[export]` 関数の検査は、hosted出力に限ります。

### 対象外

debug/releaseのビルドprofile、freestanding向けのlibrary、handlerのheader生成は提供しません。

## 評価順序

必要な部分式を、ソースに書いた順に左から右へ各1回評価します。先の部分式が正常に完了してから次へ進み、値が揃ってから外側の演算を行います。

- 二項演算と受理される比較は左operand→右operand→演算の順です。浮動小数の`+`・`-`・`*`にも適用し、既存の整数算術・shift・bitwise・浮動小数除算の検査と数値規則を維持します。
- 関数の実引数を記述順に評価し、すべてが完成してから関数本体へ進みます。
- 配列リテラルの要素とstructリテラルのfield値を記述順に評価します。`Point { y: f(), x: g() }`なら、型宣言のfield順によらず`f()`が先です。
- 添字アクセスは配列を表す式→添字の順です。`make()[i()][j()]`なら`make()`→`i()`→`j()`となります。代入先に複数の添字がある場合も左から順に評価します。
- 代入は、添字を含む左辺の場所を確定→右辺の値を完成→確定済みの場所へ格納、の順です。scalar・struct・配列のいずれも、右辺が完成する前に格納先を書き換えません。

入れ子、初期値、実引数、戻り値、条件式、式文の各段にも適用します。`&&`と`||`は左辺を先に評価し、必要な場合だけ右辺を評価します。選ばれない分岐へは進まず、`while`条件は各判定時に1回評価します。再帰呼出しは呼出しごとの一時値を保持します。部分式が既存の実行時検査で停止するか、正常に戻らない場合は、後続の部分式と外側の演算・呼出し・格納へ進みません。

順序保証のための新構文、型規則、診断は追加していません。C生成器は必要な箇所だけ標準Cの一時領域とコンマ式で順序を固定するため、生成Cの全operandに一時変数が現れるわけではありません。

## 演算子

### 算術演算子

| 演算子 | 説明 | 例      |
| ------ | ---- | ------- |
| `+`    | 加算 | `a + b` |
| `-`    | 減算 | `a - b` |
| `*`    | 乗算 | `a * b` |
| `/`    | 除算 | `a / b` |
| `%`    | 剰余 | `a % b` |

通常の式における整数の `/` と `%` では、除数が整数ゼロリテラルならコンパイル時に診断します。`(0)` や `-(0)` も対象です。除数の `1 - 1` は実行時に評価し、ゼロ除数の検査で停止します。

### 明示的な折り返し演算

整数の桁あふれを意図するときは、次の演算を関数呼び出しの構文で書きます。bareな算術演算は、引き続き桁あふれで停止します。折り返し演算の結果はビルドprofileに依存しません。

| 名前 | 引数 | 結果 |
|---|---|---|
| `wrapping_add(a, b)` | 同じ整数型の2値 | 加算を型の幅で折り返す |
| `wrapping_sub(a, b)` | 同じ整数型の2値 | 減算を型の幅で折り返す |
| `wrapping_mul(a, b)` | 同じ整数型の2値 | 乗算を型の幅で折り返す |
| `wrapping_neg(a)` | 符号付き整数の1値 | 符号反転を型の幅で折り返す |
| `wrapping_div(a, b)` | 同じ整数型の2値 | 0方向へ丸めた商。符号付きの最小値と−1では最小値 |
| `wrapping_rem(a, b)` | 同じ整数型の2値 | 通常の剰余。符号付きの最小値と−1では0 |

二項演算は `i8`、`i16`、`i32`、`i64`、`u8`、`u16`、`u32`、`u64` を受け付け、結果も引数と同じ型です。`wrapping_neg` は符号付き4型だけを受け付けます。整数以外、異なる整数型、引数個数の誤りは診断され、Cは生成されません。暗黙変換はありません。

サフィックスのない整数リテラルは、文脈またはもう一方の引数から型が決まり、どちらからも決まらなければ `i32` になります。リテラル自身は決まった型に収まる必要があります。たとえば `wrapping_add(300u8, 1u8)` は、加算前に `300u8` が拒否されます。

`wrapping_add(2147483647, 1)` は `-2147483648`、`wrapping_sub(0u8, 1u8)` は `255u8`、`wrapping_mul(200u8, 2u8)` は `144u8` になります。`wrapping_neg(-128i8)` は `-128i8` です。

`wrapping_div` と `wrapping_rem` は、除数が整数ゼロリテラルならコンパイル時に診断します。`(0)` や `-(0)` も対象です。`1 - 1` のような除数は実行時に評価し、結果が0なら停止します。通常の除算は0方向に丸めるため、`wrapping_div(-7, 2)` は `-3`、`wrapping_rem(-7, 2)` は `-1` です。

実引数は[評価順序](#評価順序)に従い、左から各1回、入れ子でも同じ順で評価します。左引数の評価が停止すれば右引数は評価されません。除算・剰余のゼロ除数の検査は両引数の評価後です。演算名を値として参照したり、利用者が同名の関数を定義したりすることはできません。

### 上下限で止める飽和加減算

`saturating_add(a, b)`と`saturating_sub(a, b)`は、和や差が型の最大値を超えると最大値、最小値を下回ると最小値を返します。範囲内なら正確な和や差を返します。照明の明るさを消灯から最大出力までに収めたり、センサー補正を正負の上下限で止めたりするときに使います。

同じ固定幅整数型の2値を受け取り、同じ型の値を返します。対象は`i8`、`u8`、`i16`、`u16`、`i32`、`u32`、`i64`、`u64`です。importは不要です。型は期待型、もう一方の引数、周囲の式から決まり、制約がなければ`i32`になります。異なる型、非整数、範囲外リテラル、引数の過不足、明示型引数は診断します。名前を関数値として使うことや、修飾名で組み込みを呼ぶことはできません。

次の表は、同じ引数で4種類の加減算を実行した結果です。`checked_add`・`checked_sub`は`import std;`なしで使えます。

| 型と計算 | 通常の`+`・`-` | `wrapping_add`・`wrapping_sub` | `checked_add`・`checked_sub` | `saturating_add`・`saturating_sub` |
| --- | --- | --- | --- | --- |
| `u8`で`250 + 10` | 停止 | 4 | `None()` | 255 |
| `u8`で`3 - 7` | 停止 | 252 | `None()` | 0 |
| `i8`で`-125 + -10` | 停止 | 121 | `None()` | −128 |
| `i8`で`124 - -10` | 停止 | −122 | `None()` | 127 |

飽和加減算は、[名前付き定数・`const fn`・配列長](#名前付き定数とコンパイル時関数)でも同じ型と値を使います。裸の加減算が必須の定数式であふれる場合は診断します。`wrapping_*`と`checked_*`は定数式では使えません。飽和計算で0や負数になっても定数の値には使えますが、配列長には既存の正の長さとサイズ制限を適用します。

<!-- saturating-guide: lighting-sensor -->
```cytlus
const fn brighten(level: u8, step: u8) -> u8 {
    return saturating_add(level, step);
}

const fn dim(level: u8, step: u8) -> u8 {
    return saturating_sub(level, step);
}

const fn calibrate(raw: i8, offset: i8) -> i8 {
    return saturating_add(raw, offset);
}

const START_LEVEL: u8 = brighten(250, 10);
const START_SENSOR: i8 = calibrate(-125, -10);
const SAMPLE_COUNT: i32 = saturating_add(2, 1);

fn main() -> i32 {
    let level: u8 = brighten(200, 10);
    let dimmed: u8 = dim(3, 7);
    let low: i8 = calibrate(-125, -10);
    let high: i8 = saturating_sub(124i8, -10);
    let samples: [i8; SAMPLE_COUNT] = [low, 0, high];
    if START_LEVEL != 255u8 || level != 210u8 || dimmed != 0u8 { return 1; }
    if START_SENSOR != -128i8 || samples[0] != -128i8 || samples[2] != 127i8 { return 2; }
    return 0;
}
```

`START_LEVEL`は255、`START_SENSOR`は−128です。実行時の`brighten(200, 10)`は210、`dim(3, 7)`は0を返し、センサーの値は−128と127になります。この例は成功すると終了コード0を返します。[検証手順](../tests/saturating/README.md)は、掲載コードを直接抽出して実行します。

引数は左から右へ各1回評価します。引数内の通常の計算が停止したり、`?`が早期返却したりすると、残りの引数と飽和演算を実行しません。短絡や分岐で飛ばした呼び出しの引数も評価しません。飽和乗算・除算・符号反転は未実装です。

### 比較演算子

| 演算子 | 説明       | 例       |
| ------ | ---------- | -------- |
| `==`   | 等しい     | `a == b` |
| `!=`   | 等しくない | `a != b` |
| `<`    | より小さい | `a < b`  |
| `>`    | より大きい | `a > b`  |
| `<=`   | 以下       | `a <= b` |
| `>=`   | 以上       | `a >= b` |

`char` どうしも6つの演算子で比べられ、スカラー値の大小で判定します。[文字の比較](#文字の比較)を参照してください。

### 論理演算子

| 演算子             | 説明    | 例       |
| ------------------ | ------- | -------- |
| `&&`               | 論理AND | `a && b` |
| `｜｜`(実際は半角) | 論理OR  | `a｜｜b` |
| `!`                | 論理NOT | `!a`     |

### ビット演算子

同じ整数型どうしにのみ適用できる。結果はその型の幅で決まり、短絡しない（両オペランドを必ず評価する）。

| 演算子 | 説明        | 例      |
| ------ | ----------- | ------- |
| `&`    | ビットAND   | `a & b` |
| `\|`   | ビットOR    | `a \| b` |
| `^`    | ビットXOR   | `a ^ b` |

### 前置演算子

| 演算子 | 説明       | 例      |
| ------ | ---------- | ------- |
| `-`    | 符号反転   | `-x`    |
| `!`    | 論理否定   | `!flag` |
| `~`    | ビット反転（整数専用） | `~x`    |

### 複合代入

変数の加減算、ビット演算、カウンタの更新などを簡潔に記述するため、10種類の二項複合代入演算子を使用できます。

| 演算子 | 説明 | 対応する通常代入の演算 |
| ------ | ---- | ---------------------- |
| `+=` | 加算代入 | `place = place + e;` |
| `-=` | 減算代入 | `place = place - e;` |
| `*=` | 乗算代入 | `place = place * e;` |
| `/=` | 除算代入 | `place = place / e;` |
| `%=` | 剰余代入 | `place = place % e;` |
| `<<=` | 左シフト代入 | `place = place << e;` |
| `>>=` | 右シフト代入 | `place = place >> e;` |
| `&=` | ビットAND代入 | `place = place & e;` |
| `\|=` | ビットOR代入 | `place = place \| e;` |
| `^=` | ビットXOR代入 | `place = place ^ e;` |

#### 代入先の場所（Place）と可変性

複合代入の左辺には、更新可能な場所（Place）を指定します。

- **可変ローカル変数**: `let mut` で宣言されたローカル変数を指定できます。不変な `let` 変数は拒否されます。
- **可変参照仮引数**: `&mut T` 型の仮引数を間接参照構文 `*` なしで指定できます（参照先の値が更新されます）。値仮引数や不変参照 `&T` は拒否されます。
- **構造体フィールド**: 可変な場所の構造体フィールド `place.field` を指定できます。
- **配列要素**: 可変な場所の配列要素 `place[index]` を指定できます。
- **括弧付きの場所**: `(x) += 1` のように括弧で囲まれた場所も指定できます。リテラルなどの非場所 `(1) += 1` は拒否されます。

#### 型規則と実行時停止（trap）

複合代入は、`place = place op e;` と完全に同一の型検査規則、暗黙変換の不在、演算意味論、および停止規則に従います。

- **左右の型の一致**: 左右両オペランドは同一の型でなければなりません。暗黙の型変換はありません。
- **対応型**:
  - `+=`, `-=`, `*=`, `/=`: 8種類の整数型（`i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`）および浮動小数型（`f32`, `f64`）。
  - `%=`, `<<=`, `>>=`, `&=`, `|=`, `^=`: 8種類の整数型のみ。浮動小数型、`bool` 型、`str` 型は拒否されます。
- **実行時停止（trap）**: 整数オーバーフロー、整数・浮動小数のゼロ除算、符号付き整数の最小値に対する `MIN % -1`、負のシフト量および型幅以上のシフト量は、代入先への書き込みを行わずに直ちに停止（trap）します。
- 整数の `/=` と `%=` は、右辺が整数ゼロリテラルならコンパイル時に拒否します。括弧や単項 `-` を伴う形も対象です。`1 - 1` のような右辺は実行時に評価し、結果が0なら停止します。定数式の範囲外シフト量もコンパイル時に拒否されます。

#### 評価順序と左辺場所の1回評価保証

複合代入文 `place op= e;` は、言語の評価順序（`EO-POLICY` および `EO-ASSIGN-ORDER`）に従い、以下の厳密な順序で実行されます。

1. **左辺場所の確定**: 左辺の場所を構成する部分式（添字式を含む）を左から右へ評価し、配列添字の境界検査を行って代入先の場所を固定します。
2. **古い値の読み出し**: 固定された代入先から現在の値（古い値）を読み出します。
3. **右辺式の評価**: 右辺式 `e` を評価します。
4. **二項演算と停止検査**: 二項演算と停止検査（オーバーフロー・ゼロ除算等）を実行します。失敗した場合は代入先への書き込みを行わずに直ちに停止します。
5. **書き込み**: 演算結果を確定済みの代入先へ書き込みます。

配列添字アクセス `arr[index()] += 1` において、添字式 `index()` およびその境界検査は**厳密に1回だけ評価**されます。右辺の評価時や書き込み時に添字式が再評価されることはありません。

#### 構文上の規則と制約

- **演算子と等号の間の空白禁止**: 複合代入として読むのは、演算子の直後に空白を挟まず `=` が続く場合だけです。`+ =` や `>> =` のように演算子と `=` の間に空白を挟むと構文エラーとなります。
- **値の位置での使用禁止**: 複合代入は値を生成しません。使える位置は通常の代入と同じです。単独の式文や、C形式 `for (init; cond; update)` の初期化節・更新節に書けます。変数束縛の初期値、関数実引数、条件式、二項演算子のオペランドなどの値の位置に書くことはできません。
- **対象外の構文**: 単項インクリメント・デクリメント（`++`, `--`）、論理短絡演算子の複合代入（`&&=`, `||=`）、タプル全体の複合代入、およびタプル要素アクセス（`t.0 += 1`）は未対応であり、コンパイルエラーとなります。

#### 受理されるコード例

<!-- compound-assignment-example: compound-assignment-accepted -->
```cytlus
struct Counter {
    value: i32,
}

fn bump(r: &mut i32) {
    r += 1;
}

fn index_fn(count: &mut i32) -> i32 {
    count += 1;
    return 1;
}

fn main() -> i32 {
    let mut a: i32 = 10;
    a += 5;
    a -= 3;
    a *= 2;
    a /= 4;
    a %= 4;
    a |= 8;
    a &= 11;
    a ^= 6;
    a <<= 2;
    a >>= 1;

    let mut f: f64 = 1.5;
    f += 2.5;
    f -= 1.0;
    f *= 3.0;
    f /= 2.0;

    let mut c = Counter { value: 10 };
    c.value += 5;
    bump(&mut c.value);

    (a) += 1;

    let mut arr: [i32; 3] = [10, 20, 30];
    let mut eval_count: i32 = 0;
    arr[index_fn(&mut eval_count)] += 5;

    let mut sum: i32 = 0;
    for (let mut i: i32 = 0; i < 4; i += 1) {
        sum += i;
    }

    if a != 25 { return 1; }
    if f < 4.49 || f > 4.51 { return 2; }
    if c.value != 16 { return 3; }
    if arr[1] != 25 || eval_count != 1 { return 4; }
    if sum != 6 { return 5; }

    return 0;
}
```

#### 拒否されるコード例と診断

##### 不変変数への複合代入

<!-- compound-assignment-example: compound-assignment-immutable-local -->
```cytlus
fn main() -> i32 {
    let x = 1;
    x += 1;
    return 0;
}
```

```text
error: cannot assign to immutable variable `x`
```

##### 非場所への複合代入

<!-- compound-assignment-example: compound-assignment-non-place -->
```cytlus
fn main() -> i32 {
    (1) += 1;
    return 0;
}
```

```text
error: invalid left-hand side of assignment
```

##### 演算子と等号の間の空白

<!-- compound-assignment-example: compound-assignment-whitespace -->
```cytlus
fn main() -> i32 {
    let mut x = 1;
    x + = 1;
    return 0;
}
```

```text
error: expected an expression, found `=`
```

##### 単項インクリメント演算子（未対応）

<!-- compound-assignment-example: compound-assignment-unsupported-inc -->
```cytlus
fn main() -> i32 {
    let mut x = 1;
    x++;
    return 0;
}
```

```text
error: expected an expression, found `+`
```

##### 論理短絡複合代入（未対応）

<!-- compound-assignment-example: compound-assignment-unsupported-logical -->
```cytlus
fn main() -> i32 {
    let mut b = true;
    b &&= true;
    return 0;
}
```

```text
error: expected an expression, found `=`
```

##### 値の位置での複合代入

<!-- compound-assignment-example: compound-assignment-value-position -->
```cytlus
fn main() -> i32 {
    let mut x = 1;
    let y = (x += 1);
    return 0;
}
```

```text
error: assignment does not produce a value
```

比較の右オペランドに複合代入が入る場合も、値として使用できません。

<!-- compound-assignment-example: compound-assignment-comparison -->
```cytlus
fn main() {
    let a = 2;
    let mut x = 3;
    a == x += 1;
}
```
```text
error: assignment does not produce a value
```

##### タプル添字への代入（未対応）

<!-- compound-assignment-example: compound-assignment-tuple -->
```cytlus
fn main() -> i32 {
    let mut t = (1, 2);
    t.0 += 1;
    return 0;
}
```

```text
error: invalid left-hand side of assignment
```

##### 整数ゼロリテラルによる除算代入

<!-- compound-assignment-example: compound-assignment-div-zero -->
```cytlus
fn main() -> i32 {
    let mut x = 10;
    x /= 0;
    return 0;
}
```

```text
error: division by zero
```

##### 定数シフト量範囲外

<!-- compound-assignment-example: compound-assignment-shift-out-of-range -->
```cytlus
fn main() -> i32 {
    let mut x = 1;
    x <<= 32;
    return 0;
}
```

```text
error: shift count `32` is out of range for `i32`: expected 0 to 31
```

##### オペランド型不一致

<!-- compound-assignment-example: compound-assignment-type-mismatch -->
```cytlus
fn main() -> i32 {
    let mut x = 1;
    x += 1u8;
    return 0;
}
```

```text
error: expected `i32`, found `u8`
```

## 制御フロー

### if式

```cytlus
// if-else
if (x > 0) {
    return 1;
} else {
    return 0;
}

// ifのみ
if (flag) {
    do_something();
}
```

**注意**: 
- if/whileの条件式を囲む括弧 `()` は任意です
- ブロックは必ず中括弧 `{}` が必要です

### whileループ

```cytlus
while (i < 10) {
    i = i + 1;
}
```


### forループ

```cytlus
let mut total = 0;
for (let mut i = 0; i < 4; i = i + 1) {
    total = total + i;
}
```

C形式ではヘッダの括弧と2つのセミコロン、本体の波括弧は必須です。初期化にはlet宣言または式、
更新には式を書けます。3節はそれぞれ省略でき、条件省略はtrueとして扱います。
初期化は1回実行し、条件→本体→更新の順で反復します。falseなら本体と更新を実行しません。
本体からreturnした場合も更新を実行しません。

初期化の変数は条件・更新・本体で参照でき、forの後では参照できません。
本体はさらに内側のscopeです。本体内の宣言は更新から見えず、同名の局所変数も更新先を変えません。
条件のbool型、let mut、数値trap、左から右への評価は既存の規則に従います。
`++`、`--`は未対応です。更新節には複合代入（`i += 1`など）も書けます。

仕様と検証は[for-statements](../.kiro/specs/for-statements/implementation-validation.md)を参照してください。
人間による正式承認は保留です。

### 範囲と固定長配列のfor-each

`for 変数 in 開始値..終了値 { ... }`、`for 変数 in 開始値..終了値 step 刻み幅 { ... }`、
`for 変数 in 開始値..=終了値 { ... }`、`for 変数 in 開始値..=終了値 step 刻み幅 { ... }`、
`for 変数 in 配列式 { ... }`で反復できます。これらのヘッダ全体を括弧では囲みません。
本体の波括弧は必須で、空の本体も書けます。
どちらも一つの識別子で値を受け取ります。`_` もこの場合は変数名です。
`str` と [`strview`](#借用文字列) も `for c in text { ... }` で走査できます。`str` の式または借用名を1回だけ評価し、各 Unicode スカラー値を不変の `char` として順に渡します。空なら本体を実行せず、NUL の後も続きます。結合文字と4バイト文字もそれぞれ1文字です。`continue`・`break` は本体の `defer` を実行してから次の文字へ進むか終了します。
[スライス引数](#スライスを走査する)と[所有配列](#所有配列)も `for x in xs { ... }` で走査できます。固定長配列と違い、[走査中は元の要素を変更できません](#走査中の書き換え)。

<!-- str-iteration-example -->
```cyt
fn main() -> i32 {
    let mut count = 0;
    for c in "A\0e\u{301}😀" {
        if c == '\0' { continue; }
        count += 1;
    }
    if count == 4 { return 0; }
    return 1;
}
```

構造体や列挙型を走査する場合は[イテレータのfor-each](#イテレータのfor-each)を使います。

#### 整数範囲

`開始値..終了値`は終了値を含まない半開区間、`開始値..=終了値`は終了値を含む閉区間です。
どちらも刻み幅を省略すると、その整数型の1ずつ進みます。
正の刻み幅では半開区間は終了値未満、閉区間は終了値以下の値を順に渡します。
負の刻み幅では半開区間は終了値より大きい値、閉区間は終了値以上の値を順に渡します。
開始値と終了値が等しい場合、半開区間の本体は0回、閉区間は正負どちらの非ゼロ刻み幅でも1回です。
刻みの方向と範囲の向きが逆の場合は、どちらも0回です。
閉区間でも、刻み幅ずつ進んで終了値に届かなければ、その手前の値が最後になります。
次の値が整数型の表現範囲を超える場合は、加算する前に反復を正常終了します。
例えば`126i8..127i8 step 2i8`は126だけを渡し、`1i8..-128i8 step -128i8`は1、-127を渡します。
閉区間の`126i8..=127i8 step 2i8`も126だけを渡し、`0i8..=-128i8 step -128i8`は0、-128を渡します。
整数型の最大値・最小値を終了値にそのまま指定でき、更新できない場合も折り返しや停止を起こさず正常終了します。

| 入力 | 本体が受け取る値 |
|---|---|
| `1..5 step 2` | 1, 3 |
| `1..=5 step 2` | 1, 3, 5 |
| `1..=6 step 2` | 1, 3, 5 |
| `5..1 step -2` | 5, 3 |
| `5..=1 step -2` | 5, 3, 1 |
| `5..=0 step -2` | 5, 3, 1 |
| `3..=3 step -2` | 3 |
| `5..=1` | なし |
| `126i8..=127i8 step 2i8` | 126 |
| `0i8..=-128i8 step -128i8` | 0, -128 |
| `18446744073709551615u64..=18446744073709551615u64` | u64最大値1回 |
| `-9223372036854775808i64..=-9223372036854775808i64 step -1i64` | i64最小値1回 |

開始値、終了値、明示した刻み幅は、最初の終了判定より前に左から順に各1回評価します。
3式は同じ整数型にそろえる必要があります。整数リテラルは他の式の型から推論し、
どの式からも整数型が定まらない場合はi32になります。符号なし型に負の刻み幅は指定できません。
刻み幅が整数定数式で0ならコンパイルエラーです。ここでの整数定数式は、整数リテラル、
その周りの括弧、単項の`-`だけでできた式です。
実行時に刻み幅が0と判明した場合は、半開・閉のどちらも本体に入る前に停止します。
開始値と終了値が等しい場合や、刻みの方向と範囲の向きが逆の場合も、この検査を省略しません。
hostedでは`abort()`を呼び、`--freestanding`では`cytlus_trap_handler`を1回呼びます。
handlerが戻っても後続の処理は実行せず、停止し続けます。

次の独立したプログラムの終了コードは0です。最初の範囲は0、2、4、次は5、3、1、
最後は1、2、3を渡すため、合計は21になります。

```cytlus
fn main() -> i32 {
    let mut total = 0;
    for i in 0..6 step 2 {
        total = total + i;
    }
    for i in 5..0 step -2 {
        total = total + i;
    }
    for i in 1..4 {
        total = total + i;
    }
    if total == 21 { return 0; }
    return 1;
}
```

`step`はこのヘッダ内の区切りとして使います。通常の変数名にも使えるので、
`let step = 2; for i in 0..step step step { ... }`では終了値も刻み幅も2です。
`let range = 0..3;` や `let range = 0..=3;` のように範囲式を単独の値にはできません。
関数のスライス実引数には `&a[lo..hi]` や `&mut a[lo..hi]` と書けます。スライスの区切りは `..` です。
閉区間の区切りは連続する3文字の`..=`で、`.. =`のように分けて書けません。

次の独立したプログラムは、半開区間と閉区間の値列を十進数の各桁に保存して比較します。
正の刻みでは13と135、負の刻みでは53と531となり、終了コードは0です。

```cytlus
fn main() -> i32 {
    let mut open_up = 0;
    let mut closed_up = 0;
    let mut open_down = 0;
    let mut closed_down = 0;
    for i in 1..5 step 2 { open_up = open_up * 10 + i; }
    for i in 1..=5 step 2 { closed_up = closed_up * 10 + i; }
    for i in 5..1 step -2 { open_down = open_down * 10 + i; }
    for i in 5..=1 step -2 { closed_down = closed_down * 10 + i; }
    if open_up != 13 { return 1; }
    if closed_up != 135 { return 2; }
    if open_down != 53 { return 3; }
    if closed_down != 531 { return 4; }
    return 0;
}
```

閉区間の検証結果と承認状況は[Task 2の記録](../.kiro/specs/inclusive-range-foreach/verification/task-2.md)を参照してください。

#### 固定長配列

配列式はループ開始時に1回評価し、得られた配列値を保存します。その値の要素を添字順に
1回ずつ渡すため、本体で元の配列を書き換えても、後の反復で渡す値は変化しません。
配列を返す関数や多次元配列も使えます。多次元配列では内側の配列値が一要素になります。
保存には配列値一つ分の領域を使い、既存の配列サイズ・要素のcopy制約に従います。
配列には `step` を指定できません。`c_char`を含む配列の反復はコンパイルエラーになります。

次の独立したプログラムの終了コードは0です。元の配列の2番目の要素を99に変更しても、
反復変数には開始時の4、5、6が渡るため、合計は15になります。

```cytlus
fn main() -> i32 {
    let mut items: [i32; 3] = [4, 5, 6];
    let mut total = 0;
    for item in items {
        items[1] = 99;
        total = total + item;
    }
    if total == 15 && items[1] == 99 { return 0; }
    return 1;
}
```

#### 反復変数とスコープ

反復変数は各回の値を受け取る不変束縛です。型は範囲の整数型、または配列の要素型になります。
スコープは本体だけなので、ループの後では参照できません。ヘッダに同名の外側変数があれば、
ヘッダは外側の変数を参照します。例えば`for items in items { ... }`の右辺は外側の配列です。
本体の`defer`は各回の本体終了時に実行し、範囲の更新より先に終わります。
本体の`return`は関数から抜けます。

用例は`cytlusc example.cyt > example.c`で変換し、`gcc -std=c11 example.c -o example`でビルドします。
生成した実行ファイルを起動し、終了コードが0になることを確認できます。
要件と検証は[range-foreach](../.kiro/specs/range-foreach/verification/task-6.md)を参照してください。
設計とタスクの正式承認は保留です。

### イテレータのfor-each

`for PATTERN in EXPR { ... }` で、型仮引数を持たない構造体や列挙型を走査できます。反復元の型の `impl` に、`&mut Self` または `&mut 型名` の仮引数一つを取り、同梱の `std.Option<ITEM>` を返す `next` を定義します。別のモジュールから使う場合は `pub fn next` と書きます。`step` を指定できるのは整数範囲です。

`EXPR` は外側のスコープでループ開始時に一度評価します。変数、フィールド、配列要素などの場所を指定するときは、可変借用できる場所が必要です。`&mut` の参照仮引数からは参照先を再借用できます。多段の添字は基底から順に、一段ごとに添字を一度評価して境界を検査し、その要素を選んでから次の段に進みます。選んだ場所は反復中固定され、添字変数を書き換えても変わりません。場所を持たない関数の戻り値などは、通常の値渡しとmoveの規則でループ用の可変ローカルに一度格納します。

反復の判定ごとに、その場所の現在の値を可変借用して `next` を一度呼びます。借用は呼び出しが終わるまで続き、`next` が元の場所に加えた変更は本体やループ後から参照できます。本体でその場所や基底に代入すると、次の呼び出しは代入後の値を使います。次の判定に進む経路では、後始末が終わった時点で同じ場所を再び可変借用できる必要があります。

`Some(item)` が返ると、`item` を所有する反駁不能な [`let` パターン](#パターンによる束縛)と同じ規則で、本体だけに有効な不変束縛を作ります。`_` はワイルドカードです。`None()` が返ると、初回でも本体に入らずループを終了します。

本体の末尾や `continue;` からは、離れるスコープの後始末を終えて次の `next` へ進みます。`break;` は後始末の後でループを抜けます。入れ子では最内側のループが対象です。`return` や `?` による早期返却は通常の返却時の後始末に従います。反復元の評価中に早期返却やtrapに至ると `next` は呼ばれません。trapでは保留中の後始末を開始しません。

実行例と診断例は[型の関数とメソッドのイテレータ節](TRAITS.md#next-で反復する)を参照してください。

### 反復の制御（breakとcontinue）

ループ処理の途中で反復を終了するラベルなしの `break;` 文と、現在の反復の残りの処理をスキップして次の反復へ進むラベルなしの `continue;` 文を使用できます。

#### 構文と各ループにおける制御移行

`break;` および `continue;` はいずれも式やラベルを取らず、単独のセミコロン `;` で終わる文として記述します。

- **`while` ループ**:
  - `break;`: ループの実行を直ちに終了し、ループ直後の文へ制御を移行します。
  - `continue;`: 現在の反復の残りを中断し、条件式の再評価と次の反復判定へ移行します。
- **C形式 `for (init; cond; update)` ループ**:
  - `break;`: ループを終了し、直後の文へ進みます（更新式 `update` は実行されません）。
  - `continue;`: 現在の反復の残りを中断し、更新式 `update` を実行した上で条件式の再評価へ移行します。
- **整数範囲の `for-each` ループ（`lo..hi`、`lo..=hi`）**:
  - `break;`: ループを終了し、直後の文へ進みます。
  - `continue;`: 現在の反復の残りを中断し、刻み幅によるカウンタ更新と範囲の境界検査を実行して次の反復へ進みます。
- **固定長配列の `for-each` ループ**:
  - `break;`: ループを終了し、直後の文へ進みます。
  - `continue;`: 現在の反復の残りを中断し、配列要素の添字を進めて次の要素の反復へ進みます。
- **ループ内の `match` 文**:
  - ループ内の `match` 文の arm 内で `break;` や `continue;` を記述した場合、`match` 自身ではなく `match` を囲む直近のループを対象として脱出または次反復へ移行します。
- **多重ループ**:
  - ネストしたループの内側で実行された `break;` および `continue;` は、それが記述された最も内側のループのみに作用し、外側のループの反復には影響を与えません。

#### `defer` との実行順序

- **LIFO逆順実行**: ループ本体またはその内側のブロックから `break;` や `continue;` により脱出する場合、脱出位置から対象ループ境界までに存在する各ブロックで登録された `defer` 処理が、内側のブロックから順に、かつ同一ブロック内では登録の逆順（LIFO）で確実に実行されます。
- **更新式の評価タイミング**: C形式 `for` ループおよび範囲 `for-each` ループにおいて `continue;` が実行された場合、ループ本体スコープに登録されたすべての `defer` 処理が完了した後に、更新式や刻み幅加算が評価されます。
- **`defer` 内での使用禁止**: `defer` の本体（式文、`if`、ブロック）の内部に直接 `break;` や `continue;` を書くこと、および `defer` 内にネストされたループの中で `break;` や `continue;` を書くことは禁止されています。

#### 所有権とmove型のデータフロー

- **脱出後の使用拒否**: ループ内で `break;` により脱出する経路においてmove型の値が消費（移動）された場合、ループ直後の合流点においてその値は移動済みと判定されます。脱出後にその値を使用すると `use of moved value` として拒否されます。
- **戻り辺での再使用拒否**: ループ本体内でmove型の値を移動した後に `continue;` でループ先頭へ戻る場合、戻り辺（back-edge）の入力状態に移動済み状態が反映されます。後続の反復で同じ変数を再使用すると `use of moved value` として拒否されます。
- **`defer` 保護違反の拒否**: `break;` または `continue;` による脱出経路上で実行される `defer` が参照または移動する変数を、脱出より前に移動することは `cannot move a value protected by defer` として拒否されます。
- **戻り値解析**: ループはどれも、戻り値を保証しないものとして扱います。`break;` の有無や、`while (true)` かどうかは関係しません。ループの中に `return` があっても同じです。関数の戻り値型が `Unit` 以外の場合、ループの後に `return` がなければ戻り値欠落として診断されます。

#### 受理されるコード例

次のコード例は、各種ループにおける `break` / `continue`、`match` arm 内での制御移行、`defer` のLIFO実行順序、および C形式 `for` の更新式評価前の `defer` 実行をすべて満たし、終了コード0で正常終了します。

<!-- loop-control-example: loop-control-accepted -->
```cytlus
enum Action {
    Step(i32),
    Skip,
    Stop,
}

fn update_helper(defer_val: i32) -> i32 {
    if defer_val == 100 {
        return 1;
    }
    return 999;
}

fn main() -> i32 {
    let mut sum: i32 = 0;

    // 1. while with continue and break
    let mut i: i32 = 0;
    while (true) {
        i = i + 1;
        if (i == 2) {
            continue;
        }
        if (i > 4) {
            break;
        }
        sum = sum + i; // 1 + 3 + 4 = 8
    }

    // 2. C-style for with continue (update runs on continue) and break
    for (let mut j: i32 = 0; j < 5; j = j + 1) {
        if (j % 2 == 1) {
            continue;
        }
        if (j == 4) {
            break;
        }
        sum = sum + j; // 0 + 2 = 2 -> sum = 10
    }

    // 3. for-each range with break and continue
    for k in 0..10 {
        if (k == 1) {
            continue;
        }
        if (k == 4) {
            break;
        }
        sum = sum + k; // 0 + 2 + 3 = 5 -> sum = 15
    }

    // 4. for-each array with continue and break
    let arr: [i32; 4] = [10, 99, 15, 20];
    for x in arr {
        if (x == 99) {
            continue;
        }
        if (x == 20) {
            break;
        }
        sum = sum + x; // 10 + 15 = 25 -> sum = 40
    }

    // 5. match statement arms with break and continue
    let actions: [Action; 4] = [
        Action::Step(2),
        Action::Skip(),
        Action::Step(100),
        Action::Stop()
    ];
    for act in actions {
        match (act) {
            Action::Step(val) => {
                sum = sum + val; // 40 + 2 = 42
                break;
            },
            Action::Skip() => {
                continue;
            },
            Action::Stop() => {
                break;
            },
        }
    }

    // 6. defer execution order (LIFO) and defer before for-update
    let mut defer_order: i32 = 0;
    while (true) {
        defer defer_order = defer_order + 1;
        if (true) {
            defer defer_order = defer_order * 10;
            break;
        }
    }
    // Innermost defer runs first: (0 * 10) + 1 = 1

    let mut defer_flag: i32 = 0;
    for (let mut c: i32 = 0; c < 1; c = c + update_helper(defer_flag)) {
        defer defer_flag = 100;
        continue;
    }

    if sum != 42 {
        return 1;
    }
    if defer_order != 1 {
        return 2;
    }
    if defer_flag != 100 {
        return 3;
    }
    return 0;
}
```

#### 拒否されるコード例と診断

##### ループ外でのbreak

ループの外側で `break;` を記述することはできません。

<!-- loop-control-example: loop-control-break-outside-loop -->
```cytlus
fn main() -> i32 {
    break;
    return 0;
}
```

```text
error: `break` outside of a loop
```

##### ループ外でのcontinue

ループの外側で `continue;` を記述することはできません。

<!-- loop-control-example: loop-control-continue-outside-loop -->
```cytlus
fn main() -> i32 {
    continue;
    return 0;
}
```

```text
error: `continue` outside of a loop
```

##### defer内でのbreak

`defer` の処理内では `break;` を記述することはできません。

<!-- loop-control-example: loop-control-break-inside-defer -->
```cytlus
fn main() -> i32 {
    while (true) {
        defer break;
    }
    return 0;
}
```

```text
error: `break` is not allowed inside `defer`
```

##### defer内でのcontinue

`defer` の処理内では `continue;` を記述することはできません。

<!-- loop-control-example: loop-control-continue-inside-defer -->
```cytlus
fn main() -> i32 {
    while (true) {
        defer continue;
    }
    return 0;
}
```

```text
error: `continue` is not allowed inside `defer`
```

##### break脱出後の移動済み変数の使用

ループ内で `break;` により脱出する際に移動された変数を、ループ後に使用することはできません。

<!-- loop-control-example: loop-control-moved-after-break -->
```cytlus
#[move]
struct Resource { id: i32 }

fn consume(r: Resource) {}

fn main() -> i32 {
    let r = Resource { id: 1 };
    while (true) {
        consume(r);
        break;
    }
    consume(r);
    return 0;
}
```

```text
error: use of moved value
```

##### continueで次の反復に進む場合

ループの外で作った `r` は、最初の `consume(r)` で移動します。`continue;` で次の反復に進むと、同じ行が移動済みの `r` をもう一度使うため、コンパイル時に診断されます。

<!-- loop-control-example: loop-control-moved-after-continue -->
```cytlus
#[move]
struct Resource { id: i32 }
fn consume(r: Resource) {}

fn main() -> i32 {
    let r = Resource { id: 1 };
    for i in 0..2 {
        consume(r);
        continue;
    }
    return 0;
}
```

```text
error: use of moved value
```

##### deferにより保護された変数の移動

脱出時に実行される `defer` が参照または消費する変数を、脱出前に移動することはできません。

<!-- loop-control-example: loop-control-defer-protection -->
```cytlus
#[move]
struct Resource { id: i32 }

fn consume(r: Resource) {}

fn main() -> i32 {
    let r = Resource { id: 1 };
    while (true) {
        defer consume(r);
        consume(r);
        break;
    }
    return 0;
}
```

```text
error: cannot move a value protected by defer
```

### defer文

スコープを抜けるときに実行する処理を登録します。

#### 構文

`defer`に続けて、セミコロン`;`で終わる式文（呼び出しや代入）、文の位置の`if`（末尾に`;`は不要）、またはブロック`{ ... }`を書きます。

```cytlus
defer close(fd);
defer if (opened) { close(fd); }
defer { a(); b(); }
```

`defer`の直後に`let`、`while`、`for`、`return`を書く形は誤りで、構文エラー（``expected an expression, `if`, or block after `defer`, found …``）になります。`let`、`while`、`for`はブロックの中には書けます。`return`はブロックの中にも書けません（下の制限事項）。

`defer`は予約語です。関数・構造体・フィールド・仮引数・ローカル変数の名前に使うとエラーになります。

#### 実行の時点と順序

deferした処理は、そのdefer文が置かれたブロック（関数本体、`if`・`else`の枝、`while`・`for`の本体）を抜けるときに実行します。ブロックの終わりに達したときと、`return`で抜けるときの両方です。

同じブロックに複数のdeferがある場合は、到達した順の逆順（LIFO: 後から登録した順）に1回ずつ実行します。実行がdefer文に到達しなかったもの（条件分岐で選ばれなかった枝や、`return`の後に書かれた文など）は実行しません。

#### returnとの順序

`return`では、まず戻り値の式を評価して結果の値を確定させます。次に、`return`を含む最も内側のブロックから関数本体のブロックまで内側から順に、各ブロックに登録されたdeferを逆順に実行し、その後で呼び出し元へ戻ります。

deferした処理の中でローカル変数を書き換えても、返される値は先に評価された値のまま変わりません。

#### ループ

`while`や`for`の本体の中に書いたdeferは、反復ごとにそのブロックを抜けるときに実行します。`for`ループでは、更新式の評価より前に実行されます。

#### 実行時の評価

deferした処理の中の式は、defer文の登録時ではなく、実際に脱出点で実行される時点で評価します（defer文の後で変更された変数の値を使います）。式の中の名前は、defer文が書かれた位置で見える束縛を指します。

#### 制限事項

- deferした処理の中に`return`や`defer`を書くことはできません（``error: `return` is not allowed inside `defer` ``、``error: `defer` is not allowed inside `defer` ``）。
- deferした処理が外側の束縛として参照する名前（変数・仮引数）や呼び出す関数の名前と同じ名前を、そのブロックの中でdefer文より後に宣言するとエラーになります（``error: `x` is used by an earlier `defer` in this block and cannot be declared again``）。生成Cはdeferした処理を各脱出点へそのまま複製し、名前を変えずにCへ写すため、後の宣言があると別の束縛を指してしまうためです。ただし、deferした処理の中で宣言した名前や、修飾付きの呼び出し（`util.cleanup()`）は対象外です。

#### 停止と非復帰

検査の失敗（整数のオーバーフローや配列の境界外など）による停止や、外部C関数から戻らない場合（`exit`や`abort`など）は、それより後のdeferを実行しません。停止より前に実行済みのdeferの効果は残ります。hostedでは`abort`、`--freestanding`では`cytlus_trap_handler`を1回呼ぶ既存の規則のままであり、スタックの巻き戻しは行いません。

#### 生成Cコード

生成Cでは、通常のブロック終端で、そのブロックの `defer` を登録の逆順に実行します。`break`・`continue` では抜けるブロックの分を実行してからジャンプします。値付きの `return` では戻り値を一度評価して退避し、内側から順に各ブロックの `defer` を実行してから、その値を返します。

#### 対象外事項 (Non-Goals)

- 関数の終わりまでdeferを溜める形（Go言語方式）
- defer文の時点での引数の退避・保存

#### 利用例

##### 例1: 逆順実行とreturnとの順序

外部C関数の`record`を使って実行順序を確認する例です。

```cytlus
extern "C" fn record(value: i32);

fn process(flag: bool) -> i32 {
    let mut x: i32 = 10;
    defer record(1);
    defer record(2);
    defer x = 99; // 戻り値の評価後に実行されるため、戻り値には影響しません

    if (flag) {
        defer record(3); // ifブロックを抜けるときに実行されます
        record(4);
    }

    record(5);
    return x; // 戻り値10が確定した後に外側のdeferが逆順で実行されます
}

fn main() -> i32 {
    let result = process(true);
    record(result);
    return 0;
}
```

C側の実装（`record.c`）:
```c
#include <stdint.h>
#include <stdio.h>

void record(int32_t value) {
    printf("%d\n", (int)value);
}
```

コンパイルと実行コマンド:
```powershell
cytlusc example.cyt > example.c
gcc -std=c11 example.c record.c -o example.exe
./example.exe
```

出力結果:
```text
4
3
5
2
1
10
```

`if`ブロックを抜ける際に`record(3)`が実行され、関数を`return`で抜ける際に`x = 99`、`record(2)`、`record(1)`の順で実行されます。呼び出し元が受け取る戻り値は、代入前の`10`です。

##### 例2: 構文とループ反復

式文、文の位置の`if`、ブロック、および`for`ループでの反復ごとの実行例です。

```cytlus
extern "C" fn record(value: i32);

fn test_syntax() {
    let opened = true;

    // 1. 式文（末尾にセミコロンが必要）
    defer record(1);

    // 2. 文の位置のif（末尾にセミコロンは不要）
    defer if (opened) {
        record(2);
    }

    // 3. ブロック
    defer {
        let val: i32 = 3;
        record(val);
    }

    // ループ本体のdeferは反復ごとに実行されます（更新式より前）
    for (let mut i: i32 = 0; i < 2; i = i + 1) {
        defer record(10 + i);
        record(i);
    }
}

fn main() -> i32 {
    test_syntax();
    return 0;
}
```

出力結果:
```text
0
10
1
11
3
2
1
```

##### 例3: コンパイルエラーになる例

```cytlus
fn bad_syntax() {
    // 誤り: deferの直後にletやwhile、for、returnは書けません
    // defer let x = 1;

    // 誤り: deferした処理の中にreturnやdeferは書けません
    // defer { return 0; }
    // defer { defer 1; }

    // 誤り: deferで参照した名前を同じブロックのdeferより後で再宣言できません
    // let mut a = 1;
    // defer record(a);
    // let a = 2;
}
```

### errdefer文

同梱の `std.Result<T, E>` を直接返す関数で、`Err` を返すときだけ実行する後始末を登録します。関数本体の直下に置き、式文、文の `if`・`match`、ブロックを続けます。`errdefer` は予約語です。利用者定義の同形のenumには使えません。

無名関数にも同じ規則が適用されます。無名関数が `Err` を返し、呼び出し元がその値を処理して `Ok` を返すと、無名関数では `defer` と `errdefer` が動き、呼び出し元では通常の `defer` だけが動きます。

登録に到達した後、戻り式を一度だけ評価して値を確定し、その値が `Err` なら通常の `defer` と合わせて登録の逆順に実行します。内側のブロックの通常 `defer` が先です。`Ok` なら通常の `defer` だけを実行します。登録前の返却では実行せず、内側のブロックの通常終了・`break`・`continue` では関数本体の登録を残します。後始末の式は登録時には評価しません。

`Err` の返却と、検査の失敗によるtrapは別です。戻り式の評価中や後始末中にtrapが起きると、それ以降の後始末は実行しません。外部Cが戻らない場合も同じです。停止前に生じた効果は取り消しません。

#### 成功時に所有権を渡し、失敗時だけ閉じる

`errdefer` が使うmove型の変数は、登録後の移動から保護されます。例外として、直接の標準 `Ok` の唯一の引数がその変数全体なら、呼び出し元へ所有権を渡せます。変数や戻り式の括弧は判定に影響しません。通常の `defer` も同じ変数を保護している場合は、この例外を使えません。

次のHandleは資源を模した値です。`acquire` が10、呼び出し元の受取が30、`close` が27を記録します。`proc` の成功時は呼び出し元の `finish` が一度閉じ、失敗時は `errdefer` が一度閉じます。

<!-- errdefer-example: ownership -->
```cytlus
extern "C" fn record(value: i32);

#[move]
struct Handle { id: i32 }

fn acquire() -> Handle {
    record(10);
    return Handle { id: 7 };
}

fn close(h: Handle) { record(20 + h.id); }

fn proc(fail: bool) -> std.Result<Handle, i32> {
    let h = acquire();
    errdefer close(h);
    if fail { return std.Result::<Handle, i32>::Err(9); }
    return std.Result::<Handle, i32>::Ok(h);
}

fn finish(h: Handle) -> i32 {
    record(30);
    let id = h.id;
    close(h);
    return id;
}

fn other_success() -> std.Result<i32, i32> {
    let h = acquire();
    errdefer close(h);
    return std.Result::<i32, i32>::Ok(42);
}

#[export]
fn run_example(mode: i32) -> i32 {
    if mode == 2 {
        return match(other_success()) {
            std.Result::Ok(value) => value,
            std.Result::Err(code) => -code
        };
    }
    return match(proc(mode != 0)) {
        std.Result::Ok(h) => finish(h),
        std.Result::Err(code) => -code
    };
}
```

`other_success` は解放漏れを示す例です。`Ok(42)` の成功時には、捕捉した `h` が未消費でも `errdefer` は動きません。暗黙の自動解放はありません。実際の資源を扱う設計では、成功時にも所有者が明確になるようにしてください。登録後に同じ関数で `close(h)` を追加すると、保護された値の移動として拒否されます。無条件の `defer close(h)` を重ねても、直接 `Ok(h)` で返せなくなります。

実行を観測するC側の `observe.c` です。各プロセスが1回だけ呼び出し、記録と返却値を表示します。

<!-- errdefer-example: observer -->
```c
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static int acquired, received, closed;
void record(int32_t value) {
    if (value == 10) acquired++;
    if (value == 30) received++;
    if (value == 27) closed++;
    printf("%d ", (int)value);
}
void cytlus_trap_handler(void) { abort(); }
int32_t run_example(int32_t mode);
int main(int argc, char **argv) {
    int32_t result = run_example(argc > 1 ? (int32_t)atoi(argv[1]) : 0);
    printf("=> %d; acquired=%d received=%d closed=%d\n",
           (int)result, acquired, received, closed);
    return 0;
}
```

Cytlus例を `ownership.cyt`、C例を `observe.c` として保存します。次のコマンドはPowerShell 7で実行してください。Windows PowerShell 5.1の `>` は生成CをUTF-16に変換するため、この手順では使いません。

```powershell
cytlusc ownership.cyt > ownership.c
gcc -std=c11 -O2 ownership.c observe.c -o ownership.exe
./ownership.exe 0
./ownership.exe 1
./ownership.exe 2
```

順に次を出力し、各プロセスは終了値0で終わります。Clangでも同じです。

<!-- errdefer-example: expected -->
```text
10 30 27 => 7; acquired=1 received=1 closed=1
10 27 => -9; acquired=1 received=0 closed=1
10 => 42; acquired=1 received=0 closed=0
```

#### 登録場所と所有権移動の制限

枝・ループ・内側のブロックには登録できません。次の完全な入力は、内側の `errdefer` の位置で拒否されます。

<!-- errdefer-example: nested -->
```cytlus
#[move] struct Handle { id: i32 }
fn close(h: Handle) {}
fn invalid(fail: bool) -> std.Result<Handle, i32> {
    let h = Handle { id: 7 };
    if fail {
        errdefer close(h);
        return std.Result::<Handle, i32>::Err(9);
    }
    return std.Result::<Handle, i32>::Ok(h);
}
```

診断は ``error: `errdefer` is only allowed directly in a function body`` です。上の入力をそのまま抽出すると、7行9列の `errdefer` 全体を指します。

捕捉した所有変数をhelperの引数へ移動して、動的にResultを返す形も使えません。次は `helper(h)` の `h` で拒否されます。`Ok(helper(h))`、`Err(h)`、式 `match` の腕での移動にも例外は適用されません。捕捉した変数を移動しない動的なResultの返却は使えます。

<!-- errdefer-example: dynamic_move -->
```cytlus
#[move] struct Handle { id: i32 }
fn close(h: Handle) {}
fn helper(h: Handle) -> std.Result<Handle, i32> {
    return std.Result::<Handle, i32>::Ok(h);
}
fn invalid() -> std.Result<Handle, i32> {
    let h = Handle { id: 7 };
    errdefer close(h);
    return helper(h);
}
```

診断は `error: cannot move a value protected by errdefer` です。上の入力では10行19列の `h` を指します。両方の拒否例で終了値は1となり、Cは出力されません。

遅延処理の中の `return`・`break`・`continue`・`defer`・`errdefer`、通常の `defer` 内の `errdefer` も禁止です。既移動値、借用の競合、部分moveの禁止は、直接 `Ok(h)` で返す場合も維持されます。

文書の正例と拒否例は、[Task 5.1の検証記録](../.kiro/specs/result-errdefer/verification/task-5.1.md)に従って本文から抽出できます。実装と掲載例の検証は済んでいます。feature全体の検証と正式承認は別に管理します。

## 構造体

### 構造体定義

```cytlus
struct Point {
    x: i32,
    y: i32,
}

struct Person {
    age: i32,
    height: f32,
}
```

### 構造体リテラル

```cytlus
let p = Point { x: 10, y: 20 };
let person = Person { age: 25, height: 175.5 };
```

**注意**: 型注釈がない場合、構造体型がリテラルから自動推論されます（`let p = Point {...}` → `Point p`）。

### メンバアクセス

```cytlus
let p = Point { x: 10, y: 20 };
let x_val = p.x;
let y_val = p.y;
```

### #[repr(C)]構造体

トップレベルの`struct`定義の直前に`#[repr(C)]`を書くと、C側が同じ定義を手書きして共有できるstructになります。`extern "C" fn`と`#[export]`の仮引数・戻り値で値渡しできます。属性の引数は`C`ちょうど1つです。同じstructに複数付けること、structでない対象に付けること、`#[export]`と並べることはエラーです。属性の外の`repr`と`C`は通常の識別子です。

```cytlus
#[repr(C)]
struct Point { x: i32, y: i32 }
```

- fieldの型は`i8`・`i16`・`i32`・`i64`・`u8`・`u16`・`u32`・`u64`・`f32`・`f64`・`bool`、または別の`#[repr(C)]` structです。`f32`・`f64`はC側で同じ順序に並べた`float`・`double`のmemberに対応します。[Cの整数型](#cの整数型)・`str`・配列・`#[repr(C)]`のない通常struct・`Unit`はエラーです。入れ子には通常のstructと同じ包含規則（自己包含・循環の拒否、定義順によらない参照）を適用します。
- fieldを1つも持たないstructはエラーです。
- struct名とfield名は、Cytlusで書いた字面のままCへ出力します。struct名はstruct tagとtypedef名の両方に、field名はmember名に使い、fieldは宣言順に並べます。自動改名はしません。
- struct名とfield名はASCII英字で始まる英数字とunderscoreの31文字以内です。既存のC名前安全化で拒否・改名する名前、C99・C11・C17・C23の標準headerがobject-like macroとして定義する名前、同規格がheaderのmacroとして予約する名前（接頭辞の形を含む）は拒否します。struct名の`main`もC側の`main`関数と衝突するため拒否します。
- struct名が通常関数・外部関数・公開関数・別のstructの名前と先頭31文字で衝突する場合は、宣言順によらず拒否します。短い名前がprefixであるだけなら衝突にはなりません。
- `#[repr(C)]`はCytlus内での値の意味を変えません。localや配列の要素、通常structのfieldとして使え、コピー・field更新・可変性・評価順序・`==`の拒否は通常のstructと同じです。属性を使わない入力のC出力と受理・拒否も変わりません（外部・公開関数の型の診断は文言だけが変わります）。

#### 利用例

次のCytlusは、`#[export]`関数と`extern "C"`関数の両方で`#[repr(C)]` structを値渡しします。`Segment`は`Point`を入れ子に持ちます。

```cytlus
#[repr(C)]
struct Point { x: i32, y: i32 }

#[repr(C)]
struct Segment { start: Point, end: Point, visible: bool }

extern "C" fn c_reverse(s: Segment) -> Segment;

#[export]
fn shift(p: Point, dx: i32) -> Point {
    return Point { x: p.x + dx, y: p.y };
}

#[export]
fn reversed(s: Segment) -> Segment {
    return c_reverse(s);
}
```

C側は、同じtag名・member名・順序で`typedef struct`を手書きし、互換なprototypeを書きます。`c_reverse`の実装と`main`もC側に置きます。

```c
#include <stdint.h>
#include <stdbool.h>

typedef struct Point { int32_t x; int32_t y; } Point;
typedef struct Segment { Point start; Point end; bool visible; } Segment;

Point shift(Point p, int32_t dx);
Segment reversed(Segment s);

Segment c_reverse(Segment s) {
    Segment r = { s.end, s.start, !s.visible };
    return r;
}

int main(void) {
    Point p = { 1, 2 };
    Point q = shift(p, 10);
    if (q.x != 11 || q.y != 2) return 1;

    Segment s = { { 0, 0 }, { 3, 4 }, true };
    Segment r = reversed(s);
    if (r.start.x != 3 || r.start.y != 4 || r.end.x != 0 || r.end.y != 0) return 2;
    if (r.visible) return 3;
    return 0;
}
```

リポジトリのrootに`target`ディレクトリがなければ作成します。上のCytlusを`target/repr_c_example.cyt`、Cを`target/repr_c_example.c`として保存し、PowerShell 7でリポジトリのrootから実行します。生成CとC実装は別のtranslation unitとして渡し、終了コード0を確認します。

```powershell
cargo run --quiet --bin cytlusc -- target/repr_c_example.cyt > target/repr_c_example.generated.c
gcc -std=c11 target/repr_c_example.generated.c target/repr_c_example.c -o target/repr_c_example.exe
./target/repr_c_example.exe
```

Cytlus側の`main`は不要です。CLIはCソースの生成までを担当します。

#### C側で満たす条件

次の条件はC側の利用者の責任で、Cytlus compilerでは不一致を検出できません。

- 同じtag名・member名・member順で、対応するC型のmemberを持つstructを定義します。対応は`i8`〜`i64`が`int8_t`〜`int64_t`、`u8`〜`u64`が`uint8_t`〜`uint64_t`、`bool`が`bool`（`<stdbool.h>`）で、入れ子のfieldは同じ条件を満たすstructです。
- 生成Cと同じtarget ABIでcompileし、互換なprototypeを使います。layout（padding・alignment）はCの規則とtarget ABIに従い、Cytlusが独自に定めることはありません。
- Cの未定義動作を避けます。`bool` memberへ0・1以外の値を格納することも含みます。
- 型の不一致、memberの違い、ABIの違い、未定義動作はcytlusc側で検出できず、実行時の値の破損や異常動作になりえます。

#### 対象外

[`#[repr(C)]` structの参照渡し](#構造体を参照で渡す)は`extern "C" fn`と[`#[export]`関数](#cからバッファと参照を受け取る)の仮引数で使えます。同じ位置で、[構造体の配列](#構造体の配列をcと受け渡す)もスライスとして受け渡せます。参照の戻り値、構造体の参照fieldは使えません。浮動小数点数の型付きポインターとスライス、`long double`、固定長配列・生ポインター・通常structのC ABI、`packed`・`align`・`transparent`等の他のrepr指定、union・enum・ビットfieldは提供しません。生成ヘッダーが扱う型と制約は[Cヘッダーを生成して別翻訳単位から呼ぶ](#cヘッダーを生成して別翻訳単位から呼ぶ)を参照してください。外部Cへのスライスと`str`の受け渡しは[バッファと文字列を渡す](#バッファと文字列を渡す)、状態を`void *`として渡す規則は[Cコールバック](#呼び出し中に状態を借りるコールバック)を参照してください。NaNの符号・payload・具体的なビット列の保持も保証しません。浮動小数点数の形式と受け渡しの保証は[形式の検査](#c-float-format)を参照してください。

## move型

`#[move]`を付けたstructは、値を渡すと元の変数から使えなくなります。この性質を持つ値を「所有値」、値を渡す操作を「移動」と呼びます。move型をfieldに含むstructも、属性なしでmove型になります。整数、bool、浮動小数、`str`、move型を含まないstructと固定長配列は、従来どおりコピーされます。

move型の規則は実装・feature全体のローカル検証を完了し、正式承認は保留中です。[対象仕様と検証状況](../.kiro/specs/move-types/spec.json)を参照してください。

### 値渡しと再初期化

次の例では、`Packet`もmove型です。初期化、値の実引数、戻り値、structのfield初期値として渡すと、値全体が移動します。変数全体への再代入は右辺を評価した後にその変数を再び使える状態にします。再代入には`let mut`が必要で、単に値を渡すだけなら不要です。利用可能な可変変数の`x = x`も受理します。

<!-- move-example: ownership -->
```cytlus
#[move] struct Handle { n: i32 }
struct Packet { handle: Handle }
struct Copy { n: i32 }
fn relay(value: Handle) -> Handle { return value; }
fn consume(packet: Packet) -> i32 { return packet.handle.n; }
fn main() -> i32 {
    let original = Copy { n: 2 };
    let copied = original;
    let mut x = Handle { n: 3 };
    let packet = Packet { handle: relay(x) };
    x = Handle { n: 4 };
    x = x;
    if consume(packet) + x.n + original.n + copied.n != 11 { return 1; }
    return 0;
}
```

`#[move]`には引数を付けません。重複、struct/enum以外への指定、次の`(1)`はエラーです。空structと`#[move] pub struct`は使えます。enumへの適用とpayloadからのmove性の伝播は[タグ付きunion](TAGGED_UNIONS.md)を参照してください。属性以外の位置では`move`を通常の識別子として使えます。

<!-- move-example: attribute-error -->
```cytlus
#[move(1)] struct Handle { n: i32 }
fn main() -> i32 { return 0; }
```

`Packet`を渡した後の`first.handle.n`は、copy可能なfieldの読み出しでも拒否します。参照として渡すことやfieldへの書き込みも同様です。

<!-- move-example: implicit-error -->
```cytlus
#[move] struct Handle { n: i32 }
struct Packet { handle: Handle }
fn main() -> i32 {
    let first = Packet { handle: Handle { n: 3 } };
    let second = first;
    return first.handle.n;
}
```

move型の値仮引数も、所有値を移動できるのは一度です。次の関数は`consume`へ渡した値をさらに返そうとするため拒否されます。

<!-- move-example: return-error -->
```cytlus
#[move] struct Handle { n: i32 }
fn consume(value: Handle) {}
fn invalid(x: Handle) -> Handle {
    consume(x);
    return x;
}
fn main() -> i32 { return 0; }
```

移動後も不変変数や値の仮引数へ再代入はできません。次の例で再初期化するには、最初の宣言を`let mut x`にします。

<!-- move-example: immutable-error -->
```cytlus
#[move] struct Handle { n: i32 }
fn consume(value: Handle) {}
fn main() -> i32 {
    let x = Handle { n: 1 };
    consume(x);
    x = Handle { n: 2 };
    return 0;
}
```

### 参照で借りる

`&T`と`&mut T`で渡すと、関数は呼び出し元の所有値を移動せずに使えます。これを「借用」と呼びます。copy可能なfieldは読み出せます。そのfieldの更新にはローカル変数の`let mut`宣言、または仮引数の`&mut T`が必要です。同じか弱い権限での再借用もできます。

<!-- move-example: borrowing -->
```cytlus
#[move] struct Handle { n: i32 }
fn increment(n: &mut i32) { n = n + 1; }
fn update(value: &mut Handle) { increment(&mut value.n); }
fn read(value: &Handle) -> i32 { return value.n; }
fn consume(value: Handle) -> i32 { return value.n; }
fn total(a: i32, b: i32) -> i32 { return a + b; }
fn main() -> i32 {
    let mut x = Handle { n: 5 };
    update(&mut x);
    if total(read(&x), consume(x)) != 12 { return 1; }
    return 0;
}
```

この例の`read(&x)`は、次の`consume(x)`より先に完了します。一方、1回の関数呼び出しで、ある実引数として渡す参照の場所と、別の実引数が消費する所有値の場所が重なる場合は、実引数の順序にかかわらず拒否します。入れ子の呼び出しによる消費も含みます。可変参照には[同じ完全式に対する既存の制限](#同じ場所を参照するとき)も適用します。

参照先のmove型全体をコピーして取り出すことや、別の所有値で置き換えることはできません。次の`return x`は拒否されます。

<!-- move-example: reference-error -->
```cytlus
#[move] struct Handle { n: i32 }
fn invalid(x: &Handle) -> Handle { return x; }
fn main() -> i32 { return 0; }
```

### 分岐とループ

分岐の後では、そこへ達するすべての経路で利用可能な値だけを使えます。`return`で終わった経路は合流しません。ループでは次の反復と、最初の条件が偽で一度も実行しない経路も検査します。次の例は各反復で値を再初期化するため受理されます。

<!-- move-example: control -->
```cytlus
#[move] struct Handle { n: i32 }
fn consume(value: Handle) -> i32 { return value.n; }
fn branch(flag: bool) -> i32 {
    let x = Handle { n: 3 };
    if flag { return consume(x); }
    return consume(x);
}
fn repeat(count: i32) -> i32 {
    let mut x = Handle { n: 1 };
    let mut i = 0;
    while i < count {
        consume(x);
        x = Handle { n: i + 2 };
        i = i + 1;
    }
    return consume(x);
}
fn main() -> i32 {
    if branch(true) + branch(false) + repeat(0) + repeat(3) != 11 { return 1; }
    return 0;
}
```

次の例は`flag`が真の経路で`x`を消費するため、後の`x.n`を拒否します。条件どうしの相関や呼び出し元から渡された値は推測しません。

<!-- move-example: branch-error -->
```cytlus
#[move] struct Handle { n: i32 }
fn consume(value: Handle) {}
fn invalid(flag: bool) -> i32 {
    let x = Handle { n: 3 };
    if flag { consume(x); }
    return x.n;
}
fn main() -> i32 { return invalid(false); }
```

次のループは最初の反復で`x`を消費し、次の反復で同じ値を使うため拒否されます。反復ごとにlocalを宣言するか、次の反復までに変数全体を再初期化します。

<!-- move-example: loop-error -->
```cytlus
#[move] struct Handle { n: i32 }
fn consume(value: Handle) {}
fn invalid(count: i32) {
    let x = Handle { n: 3 };
    let mut i = 0;
    while i < count {
        consume(x);
        i = i + 1;
    }
}
fn main() -> i32 { invalid(2); return 0; }
```

`&&`と`||`も、右辺を実行する経路としない経路を合流します。通常の分岐はliteral条件でも両経路を検査します。`while true`と条件なし・`true`条件の`for`には、条件が偽になって抜ける経路を作りません。到達不能な文に対しても、構文・名前・型の検査は残ります。内側のscopeで宣言した同名localは別の所有値として扱い、その移動や再初期化で外側の変数の所有状態は変わりません。

### deferで消費する

deferが外側の所有値を使うと、その値は登録時点で利用可能でなければなりません。登録から実行までの間は移動を禁止します。copy可能なfieldの更新と、可変local全体の再代入はできます。deferは実行時の値を使い、上書き前の値を自動解放しません。

次の例は`return`の値を先に評価し、deferを登録と逆の順に実行します。`record`のC実装として`tests/moves/record.c`をリンクすると、`7`、`900`、`102`がこの順で出力されます。`consume`が受け取るのは上書き後の`n: 2`です。

<!-- move-example: deferred -->
```cytlus
extern "C" fn record(value: i32);
#[move] struct Handle { n: i32 }
fn consume(value: Handle) { record(100 + value.n); }
fn mark(value: i32) -> i32 { record(value); return value; }
fn finish() -> i32 {
    let mut x = Handle { n: 1 };
    defer consume(x);
    x = Handle { n: 2 };
    defer record(900);
    return mark(7);
}
fn main() -> i32 {
    if finish() != 7 { return 1; }
    return 0;
}
```

登録したdeferより先に同じ値を渡す次の例は拒否します。

<!-- move-example: defer-error -->
```cytlus
#[move] struct Handle { n: i32 }
fn consume(value: Handle) {}
fn main() -> i32 {
    let x = Handle { n: 1 };
    defer consume(x);
    consume(x);
    return 0;
}
```

同じ値へのdeferは、読む処理を先に実行してから消費する必要があります。登録と逆の順に実行するため、`defer consume(x); defer inspect(&x);`の順で登録すれば受理し、逆順の登録や二重消費は拒否します。内側blockのdeferは外側より先に実行し、ループ本体のdeferは更新式より先に実行します。defer内で宣言するlocalは、その本体の実行時に初期化・消費できます。既存のshadowing制限、defer内のreturn/deferの禁止は維持します。

### 保証の範囲と例の実行

値の上書き、式文での破棄、scope終了時に、自動の解放処理は入りません。使い切らない所有値を残しても拒否せず、解放漏れは検出しません。必要な解放は利用者が関数やdeferで明示します。trapや外部Cの非復帰ではdeferを実行しません。

初版では次を拒否します。

- move型を要素に含む配列。local・field・仮引数・戻り値・入れ子の配列も含みます。
- structからmove型fieldだけを取り出す部分moveと、move型fieldの代入による置き換え。
- 参照先のmove型全体を取り出す、または置き換える操作。
- move型を含む`#[repr(C)]` structと、`extern "C"`・`#[export]`へのmove値の受け渡し。

copy可能なhandleをfieldから取り出すことはできます。そのhandleのコピーや外部Cでの操作について、所有の検査は資源の正しさを保証しません。生成Cは通常のstructと値渡しを使い、所有状態の実行時flag、heap確保、自動破棄を追加しません。moduleをまたいでも同じ規則が適用されます。

この節の各コードブロックは独立したprogramです。repository rootでgcc、clang、Cargo、Python 3をPATHに置き、次を実行すると受理例の生成Cと拒否例の診断を確認できます。受理例の終了コードはすべて0です。

```powershell
cargo build --bin cytlusc
python tests/moves/docs.py
```

検証結果と全要件の対応は[move型の受入基準対応表](../.kiro/specs/move-types/acceptance-coverage.md)を参照してください。

## 名前付き定数とコンパイル時関数

トップレベルの`const NAME: Type = expression;`は、コンパイル時に値を確定します。`const fn`は、定数の初期値と配列長ではコンパイル時に評価し、通常の式では通常の関数として呼び出します。

次の例は、2行3列の固定バッファと、実行時に行数・列数を受け取る計算で`cells`を共有します。`CAPACITY`は6、`THRESHOLD`は17です。`total(5, 9)`は45を返します。宣言順によらず、同じmoduleの後方にある定数やconst関数を参照できます。

<!-- ctfe-guide: shared -->
```cytlus
const CAPACITY: i32 = cells(2, 3);
const THRESHOLD: i32 = if WIDE { 17 } else { 9 };
const WIDE: bool = true;
const SAFE: i32 = choose(false, 0);
const SIGNED: i32 = -7;

const fn cells(r: i32, c: i32) -> i32 { return r * c; }
const fn choose(enabled: bool, divisor: i32) -> i32 {
    return if enabled { 1 / divisor } else { 3 };
}

fn total(r: i32, c: i32) -> i32 { return cells(r, c); }

#[export]
fn guide_total(r: i32, c: i32) -> i32 { return total(r, c); }

#[export]
fn fixed_buffer() -> i32 {
    let data: [i32; CAPACITY] = [1, 2, 3, 4, 5, 6];
    return data[5] + THRESHOLD + SAFE + SIGNED;
}
```

`fixed_buffer()`は`6 + 17 + 3 - 7`で19を返します。`choose(false, 0)`は選択しない枝の除算を実行しません。ただし、両方の枝の名前・型・許可された構文を検査します。`1 / 0`のように式自体から分かるゼロ除算や、選択しない枝の再帰・循環依存も拒否します。

定数とconst関数の引数・戻り値には`i8`、`i16`、`i32`、`i64`、`u8`、`u16`、`u32`、`u64`、`bool`を使います。型注釈は必須です。const関数の本体は単一の`return expression;`とし、式の中では整数・boolリテラル、定数参照、引数、括弧、`if`式、const関数への直接呼び出しと[`saturating_add`・`saturating_sub`](#上下限で止める飽和加減算)を使えます。`if`式の枝では、`let name = expression in expression`で途中の値に名前を付けられます。演算子は整数の`+ - * / %`、単項`-`、ビット演算・シフト`~ & | ^ << >>`、比較、boolの`! && ||`です。型の暗黙変換は行いません。

ビット演算（`~`・`&`・`|`・`^`）と左シフト（`<<`）は対象整数型のビット幅 W での2の補数表現として計算し、左シフトの上位押し出しや符号ビット変化ではオーバーフローしません。右シフト（`>>`）は符号なし型で論理右シフト、符号付き型で符号拡張を伴う算術右シフト（負方向切り捨て）になります。二項のビット演算・シフトは短絡せず左辺・右辺の順に評価します。シフト量には `0 <= rhs < W` が必要で、リテラルや単項`-`付きリテラルで範囲外が分かる場合は未選択枝を含めて型検査で拒否し、引数・定数・複合式で評価時に範囲外となった場合も到達時点でコンパイルエラーとします。なお定数評価後の算術演算がオーバーフローやゼロ除算を起こす場合（例: `-(~127i8)` や `1 / (~(-1i32))`）は既存どおり定数評価エラーになります。

浮動小数、文字列、配列などの値、参照、`as`によるcast、通常関数・外部関数・間接呼び出し、`wrapping_*`・`checked_*`、代入・複合代入（`&=`・`<<=`・`>>=`等）、genericなconst関数、ループ、再帰は定数評価の対象外です。裸の整数演算では、その演算の整数型に結果が収まるかを毎回検査し、オーバーフロー、ゼロ除算、符号付き最小値を`-1`で割る商と剰余を拒否します。未使用の定数初期値も評価し、未使用のconst関数本体も検査します。評価量や深さの上限へ達した場合もコンパイルエラーとなり、部分的なCは返しません。

定数を公開するには`pub const`、const関数には`pub const fn`を使います。直接importしたmoduleの公開名は`module.NAME`、`module.function(...)`で参照します。定義の内部で使う非公開名は、その定義のmoduleで解決します。通常の式ではlocalや仮引数が同名の定数に優先します。定数には代入・借用できません。

次の例は、ビットマスク定義・2の冪乗の配列長・`const fn` の実行時共有および符号付きシフトの挙動を示します。`register_init()` は `15`、`register_step(0x0Cu8, READY_BIT)` も `15`、`ring_sum()` は `18`、`signed_arith()` は `-3`、`signed_wrap()` は `-128` を返します。

<!-- ctfe-bitwise-guide: registers -->
```cytlus
const ENABLE_BIT: u8 = 1u8 << 3;
const READY_BIT: u8 = 1u8 << 1;
const CONTROL_MASK: u8 = (ENABLE_BIT | READY_BIT) & (~1u8);
const BUFFER_BYTES: i32 = 1 << 2;
const ARITH_SIGN: i8 = -5i8 >> 1;
const WRAP_SIGN: i8 = 1i8 << 7;

const fn toggle_flags(current: u8, mask: u8) -> u8 {
    return (current ^ mask) | (CONTROL_MASK >> 1);
}

const INIT_FLAGS: u8 = toggle_flags(0x0Cu8, READY_BIT);

#[export]
fn register_init() -> u8 {
    return INIT_FLAGS;
}

#[export]
fn register_step(current: u8, mask: u8) -> u8 {
    return toggle_flags(current, mask);
}

#[export]
fn ring_sum() -> u8 {
    let ring: [u8; BUFFER_BYTES] = [INIT_FLAGS, 1u8, 2u8, 3u8];
    return ring[0] + ring[3];
}

#[export]
fn signed_arith() -> i8 {
    return ARITH_SIGN;
}

#[export]
fn signed_wrap() -> i8 {
    return WRAP_SIGN;
}
```

### 配列長と文法

`[T; expression]`の長さにも同じ定数式を使えます。長さは正の整数で、`i64::MAX`以下である必要があります。値が同じ長さは同じ配列型です。実行時の変数・仮引数や型仮引数には依存できません。同名の定数があっても、その位置のlocalや仮引数が優先するため、実行時の名前を長さに使うと拒否します。Cには数値で確定した固定長配列を出力し、VLAや起動時の定数初期化は生成しません。通常の添字・範囲の「整数定数式」は、それぞれの節に記載した従来の範囲です。

配列長が整数リテラル1個なら、従来どおり接尾辞の型幅によらず数値を要素数として読みます。たとえば `[u8; 300u8]` は300要素です。括弧を付けた `[u8; (300u8)]` は式として検査するため、300が `u8` の範囲を超えてエラーになります。

次はこの機能の文法の抜粋です。`const_expression`は上記の制限付き式、`scalar_type`は上記の9型を表します。

```ebnf
constant = [ "pub" ], "const", identifier, ":", scalar_type,
           "=", const_expression, ";" ;
const_function = [ "pub" ], "const", "fn", identifier,
                 "(", [ parameter, { ",", parameter } ], ")",
                 "->", scalar_type, "{", "return", const_expression, ";", "}" ;
parameter = identifier, ":", scalar_type ;
array_type = "[", type, ";", ( integer_literal | const_expression ), "]" ;
```

### 例を実行する

repository rootでCargo、Python 3、GCC、ClangをPATHに置いて実行します。

```powershell
cargo build --bin cytlusc
cargo test --test compile_time_functions_guide
python tests/compile_time_functions/run_guide.py target/debug/cytlusc.exe
```

Python試験は上のコードを直接抽出し、CLIのhosted/freestanding、GCC/Clang、C99/C11/C17/C23、O0/O2の32組で実行します。Cの独立した呼び出し側で`fixed_buffer() == 19`、`total(5, 9) == 45`を確認します。両API・両profileの試験はCargo側で同じコードと診断位置を検査します。完全ログと入力hashは`target/test-logs/compile-time-functions/`へ保存します。試験器の負対照は[実行手順](../tests/compile_time_functions/README.md)を参照してください。

## 配列

### 配列宣言

```cytlus
let arr: [i32; 5] = [10, 20, 30, 40, 50];
```

長さ0の配列型`[i32; 0]`は宣言できず、コンパイル時に拒否されます。

各次元の長さは `i64::MAX`（9223372036854775807）以下です。さらにCytlusは、固定長配列、struct、enumのサイズ下限が 2⁶³−1 バイト（9223372036854775807 バイト）を超えると、Cを生成する前にエラーを報告します。下限が上限と等しい型は、この検査を通過します。

下限はCでのパディングを含まず、配列では要素の下限と長さの積、structではフィールドの下限の和、enumではタグの8バイトと最も大きなvariantのペイロード下限の和です。この制限は導入時点から、使われない宣言を含むコンパイル対象の全宣言に適用されます。型引数に依存する型は、具体化したときに検査します。

パディングを含む実際のサイズ、Cコンパイラ固有の上限、ILP32で表現できるサイズはCコンパイラが判定します。Cytlusの検査を通過しても、Cのビルドが成功する保証はありません。

要素を並べる配列リテラルでは、最後の要素の後にカンマを1つ書けます。表の行を足したり並べ替えたりするときに、前の行を直さずに済みます。

<!-- array-repeat-example: table -->
```cytlus
fn main() -> i32 {
    let weights: [[i32; 2]; 3] = [
        [1, 2],
        [3, 4],
        [5, 6],
    ];
    return weights[2][1];
}
```

終了コードは6です。

### 同じ値の配列を作る

`[値; 長さ]` と書くと、同じ値を長さの分だけ並べた配列になります。長さを定数にしておけば、バッファの大きさを1か所で変えられます。

<!-- array-repeat-example: buffer -->
```cytlus
const CAPACITY: i64 = 64;

fn receive(buffer: &mut [u8]) -> i64 {
    buffer[0] = 7;
    buffer[1] = 5;
    return 2;
}

fn main() -> i32 {
    let mut buffer: [u8; CAPACITY] = [0; CAPACITY];
    let used = receive(&mut buffer);
    let mut total = 0;
    for byte in buffer { total += byte as i32; }
    return total + used as i32;
}
```

終了コードは14です。`receive` が書いた2要素のほかは、0のままです。

値にもう一度 `[値; 長さ]` を書くと、多次元配列になります。

<!-- array-repeat-example: grid -->
```cytlus
fn main() -> i32 {
    let mut grid: [[i32; 4]; 3] = [[1; 4]; 3];
    grid[2] = [5; 4];
    let mut total = 0;
    for row in grid { for cell in row { total += cell; } }
    return total;
}
```

終了コードは28です。1が8個と、5が4個あります。

値の式は、長さによらず1回だけ評価します。

<!-- array-repeat-example: once -->
```cytlus
fn next(counter: &mut i32) -> i32 {
    counter += 1;
    return counter;
}

fn main() -> i32 {
    let mut counter = 0;
    let ids: [i32; 100] = [next(&mut counter); 100];
    return ids[0] * 10 + ids[99] + counter;
}
```

終了コードは12です。`next` は1回だけ呼ばれ、100個の要素はどれも1になります。

- 書ける場所は、要素を並べる配列リテラル `[1, 2, 3]` と同じです。変数の型注釈、関数の実引数、戻り値、代入の右辺のように、配列の型が決まっている場所で使います。`let a = [0; 4];` のように型が決まらない場所では拒否します。
- 長さには、[配列型の長さと同じ定数式](#配列長と文法)を書きます。長さは、期待される配列の長さと同じでなければなりません。長さの後にカンマは書けません。
- 要素はコピーできる型に限ります。長さが1でも同じです。
- 値にリテラルの `0`、`0.0`、`false`、またはその繰り返しを書くと、生成Cは `{ { 0 } }` のように最初の要素だけを書いた初期化子になります。定数や変数、`-0.0` などのそれ以外の値では、要素を埋める関数を呼びます。どちらも、初期化に使うCの文と式の数は、長さによって変わりません。

長さが合わない場合は、配列リテラルの位置に診断が出ます。

<!-- array-repeat-example: mismatch -->
```cytlus
fn main() -> i32 {
    let pair: [i32; 2] = [0; 3];
    return pair[0];
}
```

```text
error: expected 2 elements, found 3
 --> main.cyt:2:26
  |
2 |     let pair: [i32; 2] = [0; 3];
  |                          ^^^^^^
```

汎用関数では、型仮引数に `Copy` がなければ拒否します。

<!-- array-repeat-example: uncopyable -->
```cytlus
fn pair<T>(value: T) -> [T; 2] {
    return [value; 2];
}

fn main() {}
```

```text
error: a repeated array element must be copyable, but `T` is not
 --> main.cyt:2:13
  |
2 |     return [value; 2];
  |             ^^^^^
```

### 配列アクセス

```cytlus
let first = arr[0];
let last = arr[4];

let mut scores: [i32; 3] = [0, 0, 0];
scores[0] = 100;
```

固定長配列の添字`a[i]`は、数学的な値が0以上かつ配列の長さ未満でなければなりません。Cの整数変換や型の幅には依存しません。添字には任意の整数型を使用できます。

#### 整数定数式とコンパイル時の診断

整数定数式は、整数リテラル、その周りの括弧、単項の`-`だけでできた式です。`(5)`や`-(1)`は整数定数式ですが、`1 + 2`は値が定まっても整数定数式ではありません。

添字が整数定数式で範囲外の場合、コンパイルエラーとなり、Cコードを出力しません。診断は添字の位置に1件出力されます。

```cytlus
fn main() -> i32 {
    let a: [i32; 3] = [10, 20, 30];
    return a[5];
}
```

上のコードをコンパイルすると、次の診断を出力します。

```text
error: array index `5` is out of range for array of length 3
```

代入先`a[5] = 1;`や、使われないため生成Cに出力されないmoduleの関数の中でも同様に診断されます。添字の式自体にゼロ除算`a[1 / 0]`などの既存の型や定数の誤りがあるときは、その誤りだけを出力し、範囲外の診断は重ねません。`a[2]`など範囲内の整数定数式の添字は実行時の検査を出力せず、生成Cは従来どおりです。

#### 実行時の検査と停止

添字が変数`a[i]`、式`a[1 + 2]`、関数呼び出し`a[f()]`など整数定数式でない配列アクセスは、実行時に要素を読み書きする前に範囲を検査します。範囲外の場合は、整数のオーバーフローと同じ停止の入口で停止します。hosted環境では`abort()`を呼び、`--freestanding`では利用者定義の`cytlus_trap_handler`を1回呼びます。handlerが戻っても後続の処理は実行せず、停止し続けます。

```cytlus
fn main() -> i32 {
    let a: [i32; 3] = [10, 20, 30];
    let i: i32 = 1;
    let elem = a[i];

    // 1 + 2 は整数定数式ではないためコンパイルを通過し、実行時に範囲外を検査して停止します
    let oob = a[1 + 2];
    return elem + oob;
}
```

#### 評価の順序

配列アクセスの評価順序は、配列の式→添字→検査→要素の読み書きです。入れ子のアクセス`m[i][j]`では、外側の段の検査が終わってから内側の段の添字を評価するため、外側の段で停止した場合は`j`の式は評価されません。代入`a[i] = rhs()`では、代入先の場所の評価と検査が右辺より先に行われるため、添字が範囲外なら右辺は評価されません。`&&`や`||`の短絡、`if`の分岐で到達しない添字は検査しません。for文の各節にある添字は、到達するたびに検査します。

#### 対象外

固定長配列の境界検査では、以下を提供しません。

- release時に検査を無効化するビルドprofileの設定
- 整数定数式以外で範囲内と分かる添字の検査の省略

スライスと所有配列の検査は、[読み取り専用スライス引数](#読み取り専用スライス引数)と[所有配列](#所有配列)で説明します。

文字列型`str`の既存の添字検査は変更されません。

### 読み取り専用スライス引数

通常のCytlus関数で`xs: &[T]`と宣言すると、長さの異なる固定長配列を同じ関数に渡せます。`&a`は配列全体を借り、`&xs`は受け取ったスライスを次の関数へ転送します。要素型は一致する必要があります。`&[T; N]`は長さまで一致させる従来の参照です。

次の例は長さ2と3の配列の末尾を読み、終了コード0で終わります。`xs.len`の型は`i64`です。

<!-- slice-example: lengths -->
```cytlus
fn last(xs: &[i32]) -> i32 {
    let n: i64 = xs.len;
    return xs[n - 1];
}
fn relay(xs: &[i32]) -> i32 {
    return last(&xs);
}
fn main() -> i32 {
    let mut a: [i32; 2] = [4, 7];
    let b: [i32; 3] = [2, 3, 5];
    let total = relay(&a) + relay(&b);
    a[0] = 9;
    return total + a[0] - 21;
}
```

借用は呼び出しの間だけ有効で、元の配列をコピーせずに読みます。`s.row`のような構造体の配列型フィールドや、多次元配列の行も借りられます。同じ呼び出しで`f(&a, &a[0])`のような共有借用を重ねることはできますが、`g(&a, &mut a[0])`のように重なる可変借用を組み合わせることはできません。呼び出しが終われば、例の`a[0]`のように可変な元配列を再び更新できます。

`xs[i]`には固定長配列と同じ整数型の添字を使えます。要素のfieldや入れ子の配列は`xs[i].field`、`xs[i][j]`で読み、`&xs[i]`は既存の共有参照引数へ渡せます。スライス本体、`xs.len`、要素とその一部への代入や可変借用は拒否します。長さは場所ではないため、`&xs.len`も拒否します。

#### 拒否する使い方

各例は独立したprogramです。値渡し、`&mut`、一時値、文字列からの借用、要素型の不一致は受理しません。次の値渡しはコンパイル時に拒否し、Cを出力しません。

<!-- slice-example: value -->
```cytlus
fn last(xs: &[i32]) -> i32 { return xs[0]; }
fn main() -> i32 {
    let a: [i32; 2] = [4, 7];
    return last(a);
}
```

診断は`error: reference parameter requires an explicit reference argument with matching access`です。

元の配列が可変でも、スライス経由の書き込みは拒否します。

<!-- slice-example: write -->
```cytlus
fn change(xs: &[i32]) { xs[0] = 9; }
fn main() -> i32 {
    let mut a: [i32; 2] = [4, 7];
    change(&a);
    return 0;
}
```

診断は``error: cannot assign to a field or element of parameter `xs`; parameters are immutable``です。

非整数の添字と、整数定数式で負と分かる添字はコンパイル時に拒否します。

<!-- slice-example: negative -->
```cytlus
fn first(xs: &[i32]) -> i32 { return xs[-1]; }
fn main() -> i32 {
    let a: [i32; 2] = [4, 7];
    return first(&a);
}
```

診断は``error: slice index `-1` cannot be negative``です。

スライスそのものはローカル変数や集約値に保存できず、返却や値引数への受け渡しもできません。要素を読み出した値には、その要素型のコピー規則を適用します。

<!-- slice-example: save -->
```cytlus
fn keep(xs: &[i32]) { let saved = xs; }
fn main() -> i32 {
    let a: [i32; 2] = [4, 7];
    keep(&a);
    return 0;
}
```

診断は`error: a slice parameter cannot be used as a value`です。

#### 実行時の境界検査

合法な添字は、非負の定数でも呼び出しごとの長さに対して検査します。次の`xs[2]`はコンパイルを通過しますが、長さ2の配列の範囲外なので実行時に停止します。長さ3の配列なら3番目の要素を読めます。

<!-- slice-example: bounds -->
```cytlus
fn third(xs: &[i32]) -> i32 { return xs[2]; }
fn main() -> i32 {
    let a: [i32; 2] = [4, 7];
    return third(&a);
}
```

動的な負の添字や、長さ以上の添字も要素へ触れる前に停止します。大きな`u64`の添字を小さい値へ切り詰めません。hostedでは`abort()`を呼び、`--freestanding`では既存の`cytlus_trap_handler`契約を使います。借用元の場所と添字は左から順に一度だけ評価し、境界検査で停止した後の添字や実引数は評価しません。

要素には`i32`や`str`などの具体型を使えます。固定長配列、タプル、具体化済みの名前付き型、`c_char`も含みます。可変スライスは[次の節](#可変スライス引数)、外部C関数への受け渡しは[バッファと文字列を渡す](#バッファと文字列を渡す)、Cからの受け取りは[Cからバッファと参照を受け取る](#cからバッファと参照を受け取る)を参照してください。汎用関数では[型仮引数を含む要素型](#要素型によらない関数にスライスを渡す)も使え、`for`で[走査](#スライスを走査する)できます。値型`[T]`、長さ0の固定長配列は提供しません。[所有配列](#所有配列)は、全体か一部をスライスとして渡せます。

この節の例は、repository rootで次を実行すると文書から抽出して検証できます。Cargo、Python 3、gcc、clangをPATHに置いてください。受理例と停止例は両Cコンパイラで実行し、拒否例の診断は両プロファイルで照合します。

```powershell
cargo build --bin cytlusc
python tests/readonly_array_slices/docs.py target/debug/cytlusc.exe target/test-logs/readonly-slice-docs
```

### 読み取り専用スライスに範囲を渡す

`&buffer[start..end]` は開始位置を含み、終了位置の手前までを読み取り専用スライスとして渡します。次の例は添字1〜3だけを検索します。その範囲では改行が2番目にあるため、`bytes.find` が返す位置は1です。

```cytlus
import bytes;
fn main() -> i32 {
    let buffer: [u8; 5] = [10, 65, 10, 66, 10];
    return match(bytes.find(&buffer[1..4], 10)) {
        std.Option::Some(i) => if i == 1 { 0 } else { 1 },
        std.Option::None() => 2
    };
}
```

両端には整数を指定し、`0 <= start <= end <= 長さ` を満たす必要があります。等しい端を指定すると長さ0のスライスになります。範囲を確かめられる整数定数式はコンパイル時に検査します。実行時の違反では後続の引数や呼び出し先の本体を評価する前に停止します。基底・開始・終了は左から各1回評価されます。端点の式で、基底を所有するmove型の値を移動することはできません。共有・可変スライスからも、そのスライスの先頭を基準に共有で借りられます。呼び出し中は基底全体への共有借用の制約が適用されます。

### 可変スライス引数

通常の名前付き関数の`xs: &mut [T]`には、要素型が一致する可変な固定長配列を`&mut a`で渡せます。長さは呼び出しごとに決まり、配列全体をコピーせずに更新します。`&mut [T; N]`は従来どおり長さまで一致する参照です。

次は一つの関数で4要素と8要素の末尾まで3を足します。4要素は直接更新します。8要素は呼び出し前に`let mut corrected = eight;`で別の変数へコピーし、そのコピーを`&mut corrected`で渡します。補正した二つの配列と、保持した元の8要素を、それぞれ全要素で照合します。成功時の終了コードは0、各照合の不一致は順に1・2・3です。

<!-- mutable-slice-example: sensor -->
```cytlus
fn correct_all(samples: &mut [i32]) {
    for i in 0..samples.len { correct(&mut samples[i]); }
}
fn correct(sample: &mut i32) { sample += 3; }
fn equal(left: &[i32], right: &[i32]) -> bool {
    if left.len != right.len { return false; }
    for i in 0..left.len {
        if left[i] != right[i] { return false; }
    }
    return true;
}
fn main() -> i32 {
    let mut four: [i32; 4] = [-3, 0, 4, 7];
    correct_all(&mut four);
    let expected_four: [i32; 4] = [0, 3, 7, 10];
    if !equal(&four, &expected_four) { return 1; }
    let eight: [i32; 8] = [8, 7, 6, 5, 4, 3, 2, 1];
    let mut corrected = eight;
    correct_all(&mut corrected);
    let expected_eight: [i32; 8] = [11, 10, 9, 8, 7, 6, 5, 4];
    if !equal(&corrected, &expected_eight) { return 2; }
    let original: [i32; 8] = [8, 7, 6, 5, 4, 3, 2, 1];
    if !equal(&eight, &original) { return 3; }
    return 0;
}
```

`xs.len`は`i64`です。要素への代入・複合代入、`&mut xs[i]`による要素の貸し直しができます。`&mut xs`で別の可変スライス引数へ、`&xs`で読み取り専用スライス引数へ同じ範囲を渡せます。呼び出しが終われば再び更新できます。要素型には、固定長配列・タプル・具体化済みの名前付き型を含む具体型か、[型仮引数を含む型](#要素型によらない関数にスライスを渡す)を使います。

#### 競合と保存の拒否

各例は独立した入力です。可変スライスは元の範囲全体を借りるため、同じ呼び出しでその要素を共有して借りる次の例は拒否します。異なる配列なら渡せます。

<!-- mutable-slice-example: overlap -->
```cytlus
fn inspect(xs: &mut [i32], first: &i32) {}
fn main() {
    let mut a: [i32; 2] = [4, 7];
    inspect(&mut a, &a[0]);
}
```

診断は`error: overlapping reference arguments are not allowed when either is mutable`です。抽出した入力の4行21列にある後の実引数を指します。

同じ配列を二重に可変借用することも拒否します。

<!-- mutable-slice-example: duplicate -->
```cytlus
fn inspect(xs: &mut [i32], ys: &mut [i32]) {}
fn main() {
    let mut a: [i32; 2] = [4, 7];
    inspect(&mut a, &mut a);
}
```

診断は`error: overlapping reference arguments are not allowed when either is mutable`です。抽出した入力の4行21列にある後の実引数を指します。

共有借用・値渡し・一時値・文字列・異なる要素型の配列は可変スライスに渡せません。不変な元配列も拒否します。

<!-- mutable-slice-example: immutable -->
```cytlus
fn change(xs: &mut [i32]) { xs[0] = 9; }
fn main() {
    let a: [i32; 2] = [4, 7];
    change(&mut a);
}
```

診断は``error: cannot create mutable reference to immutable place `a` ``です。抽出した入力の4行17列にある`a`を指します。

スライス本体への再代入、長さの変更や借用、スライスそのものの保存・捕捉・返却・値引数への受け渡しはできません。

<!-- mutable-slice-example: save -->
```cytlus
fn keep(xs: &mut [i32]) { let saved = xs; }
fn main() {
    let mut a: [i32; 2] = [4, 7];
    keep(&mut a);
}
```

診断は`error: a slice parameter cannot be used as a value`です。抽出した入力の1行39列にある`xs`を指します。

整数定数式で負と分かる添字も診断し、Cを出力しません。

<!-- mutable-slice-example: negative -->
```cytlus
fn first(xs: &mut [i32]) -> i32 { return xs[-1]; }
fn main() -> i32 {
    let mut a: [i32; 2] = [4, 7];
    return first(&mut a);
}
```

診断は``error: slice index `-1` cannot be negative``です。抽出した入力の1行45列にある`-1`を指します。上の五つの拒否例は終了コード1となり、C出力は空です。

#### 実行時の境界検査

読取り・代入・複合代入・要素の貸し直しは、要素に触れる前に境界を検査します。動的な負数、長さと同じ値、それより大きい添字で停止し、大きな`u64`を切り詰めません。非負の定数添字も呼び出しごとの長さに照らして検査します。元配列の選択と添字は左から順に各1回評価し、検査で停止した後の右辺・実引数・呼び出しは実行しません。hostedは`abort()`、freestandingは`cytlus_trap_handler`で停止します。

可変配列の一部分を更新するには、両端を指定して `&mut frame[1..3]` と渡します。この例では中央の2要素だけに3を足し、先頭と末尾も照合します。

<!-- mutable-slice-example: payload -->
```cytlus
fn bump(xs: &mut [i32]) {
    for i in 0..xs.len { xs[i] += 3; }
}
fn main() -> i32 {
    let mut frame: [i32; 4] = [90, 10, 20, 99];
    bump(&mut frame[1..3]);
    if frame[0] != 90 || frame[1] != 13 || frame[2] != 23 || frame[3] != 99 { return 1; }
    return 0;
}
```

範囲の長さと評価順は読み取り専用の部分スライスと同じです。受け取った範囲からさらに貸すときの添字は、その範囲の先頭から数えます。末尾の空範囲も渡せます。排他性は範囲を外した基底で判定するため、同じ配列の離れた2範囲も同じ呼び出しで同時に可変借用することはできません。

`c_char`を可変スライスの要素に使えます。外部C関数と`#[export]`関数の可変スライスには[長さの仮引数](#バッファと文字列を渡す)が必要です。`const fn`・無名関数の署名には可変スライス引数を使えません。スライスを保存する値型`[T]`と長さ0の配列は対象外です。

掲載例の抽出・診断位置・全要素の照合と境界の検証は、repository rootで次を実行します。GCC・ClangのC99/C11/C17/C23、`-O0`/`-O2`と両プロファイルで境界を検証します。Windows以外ではコンパイラ名の`.exe`を外してください。

```powershell
cargo build --bin cytlusc
python -B tests/mutable_array_slices/docs.py target/debug/cytlusc.exe target/test-logs/mutable-slice-docs
python -B tests/mutable_array_slices/boundary.py target/debug/cytlusc.exe target/test-logs/mutable-slice-bounds
```

### 要素型によらない関数にスライスを渡す

[汎用関数](GENERIC_FUNCTIONS.md)の仮引数を`&[T]`や`&mut [T]`と宣言すると、長さも要素型も違う列を一つの関数で扱えます。固定長配列、[所有配列](#所有配列)、[`alloc.Block`](#確保したバイト列)、文字列のバイト列`&s.bytes`と、それぞれの範囲を渡せます。`T`は実引数の要素型から決まります。

<!-- owned-array-example: shared-slices -->
```cytlus
import alloc;
import array;

fn total<T: Copy + Add>(xs: &[T], zero: T) -> T {
    let mut sum = zero;
    for x in xs { sum += x; }
    return sum;
}

fn owned(a: &mut array.Source<i32>) -> std.Result<i32, alloc.Error> {
    let mut xs = array.create(&mut a, 4)?;
    defer array.free(&mut a, xs);
    for i in 1..5 { array.push(&mut a, &mut xs, i)?; }
    return std.Result::<i32, alloc.Error>::Ok(total(&xs, 0) + total(&xs[1..3], 0));
}

fn main() -> i32 {
    let fixed: [i32; 3] = [1, 2, 3];
    let mut a = array.fixed::<i32>(4);
    defer array.finish(a);
    return total(&fixed, 0) + std.unwrap_or(std.ok(owned(&mut a)), 0);
}
```

終了コードは21です。固定長配列の合計6、所有配列の全体の合計10、2番目と3番目の合計5を足しています。

`&mut [T]`で受け取ると、呼び出し元の要素を更新します。次の例は、数値の配列の先頭2要素と、文字列の配列の全体を、同じ関数で逆順にします。

<!-- generic-slice-example: reverse -->
```cytlus
fn reverse<T: Copy>(xs: &mut [T]) {
    for i in 0..xs.len / 2 {
        let other = xs.len - 1 - i;
        let kept = xs[i];
        xs[i] = xs[other];
        xs[other] = kept;
    }
}

fn main() -> i32 {
    let mut numbers: [i32; 3] = [4, 5, 7];
    let mut names: [str; 2] = ["b", "a"];
    reverse(&mut numbers[0..2]);
    reverse(&mut names);
    if names[0] != "a" { return 1; }
    return numbers[0] * 10 + numbers[1];
}
```

終了コードは54です。

要素型には、`T`のほかに`[T; 2]`や`std.Option<T>`のような`T`を含む型も使えます。要素を値として読む、置き換える、`for`で走査するには、要素型がコピーできると境界から分かる必要があります。`T: Copy`がなくても、長さの読み取り、ほかの関数への受け渡し、`&xs[i]`による要素の参照はできます。比較や計算に要る境界は[組み込み境界](GENERIC_FUNCTIONS.md#組み込み境界)を参照してください。

型引数を置き換えた後に、スライスの要素型そのものが`Unit`やmove型になる呼び出しは拒否します。たとえば`&[T]`を`T = Unit`で呼び出すことはできませんが、`&[std.Option<T>]`なら呼び出せます。タプルやCの整数型は型引数にできないので、それらの列を`&[T]`に渡す呼び出しも拒否します。`&[T]`を`&[i32]`のような具体的なスライス引数へ渡すこともできません。

### スライスを走査する

スライス引数は`for x in xs`で先頭から順に走査できます。要素列はコピーしません。`x`は要素の値で、変更できません。長さ0なら本体を実行しません。

<!-- generic-slice-example: walk -->
```cytlus
fn longest(words: &[str]) -> i64 {
    let mut best = 0i64;
    for word in words {
        if word.len > best { best = word.len; }
    }
    return best;
}

fn main() -> i32 {
    let words: [str; 3] = ["to", "tree", "sun"];
    return longest(&words) as i32;
}
```

終了コードは4です。`for x in xs[1..3]`や`for x in &xs`とは書けません。一部だけを走査するときは、`&xs[1..3]`を別の関数へ渡して走査します。`c_char`の要素は走査できません。

走査している間は、[所有配列の走査](#走査中の書き換え)と同じように、そのスライスの要素を書き換えられません。`&mut`で貸すこともできません。

<!-- generic-slice-example: held -->
```cytlus
fn double_all(xs: &mut [i32]) {
    for x in xs {
        xs[0] = x * 2;
    }
}

fn main() {}
```

```text
error: cannot change, mutably borrow or move this place while `x` borrows it
 --> main.cyt:3:9
  |
3 |         xs[0] = x * 2;
  |         ^^^^^
```

書き換えながら進むときは、区間の`for`と添字を使います。

<!-- generic-slice-example: update -->
```cytlus
fn double_all(xs: &mut [i32]) {
    for i in 0..xs.len { xs[i] *= 2; }
}

fn main() -> i32 {
    let mut a: [i32; 3] = [1, 2, 3];
    double_all(&mut a);
    return a[0] + a[1] + a[2];
}
```

終了コードは12です。

これらの例は、所有配列を使うものを`tests/owned_array/docs.py`、ほかを`tests/generic_slices/docs.py`が文書から抽出して確かめます。

### 配列値のコピーと代入

固定長配列は、入れ子の全次元を含めて値としてコピーします。コピー後にコピー元またはコピー先の要素を更新しても、もう一方の値は変わりません。要素型がstructの場合や、配列型fieldを含むstructの場合も同じです。

配列型の式は、localの初期値、別の配列リテラルの要素、structリテラルのfield、関数呼び出しの実引数、`return`の式に書けます。local、配列型field、多次元配列の行、関数呼び出しの結果が持つ配列型field、配列を返す関数の呼び出し結果をコピー元にできます。配列を返す関数の呼び出し結果には、`make()[0]`のように添字やfieldアクセスも続けられます。コピー元の式は1回だけ評価されます。

固定長配列を値で受け取る仮引数と戻り値は、structと同じく独立した値のコピーとして渡され、返されます。値の仮引数は不変です。コピーせずに渡すには[関数引数の参照](#関数引数の参照)を使います。

```cytlus
let mut source: [i32; 2] = [1, 2];
let mut copy = source;

copy[0] = 3;       // sourceは[1, 2]のまま
source[1] = 4;     // copyは[3, 2]のまま

let mut rows: [[i32; 2]; 2] = [source, copy];
rows[0] = copy;    // 行全体の代入
rows[1] = [5, 6]; // 配列リテラルによる置き換え
```

配列全体の代入先は、rootの束縛が`let mut`でなければなりません。不変な`let`や仮引数をrootとする配列、field、行には代入できません。

配列型の代入では、最初に代入先の場所を確定します。添字が複数あれば左から順に評価し、その後で右辺を評価します。代入先と右辺はそれぞれ1回だけ評価し、右辺の値をすべて評価してから格納先を書き換えます。このため、`xs = [xs[1], xs[0]]`は2要素を入れ替え、`xs = xs`は値を変えません。

配列型でない代入、配列・structリテラル、読み出しの添字にも、上の[評価順序](#評価順序)を適用します。

### C言語への変換

固定長配列は、Cでは配列memberを持つstructとして生成します。次は識別子の衝突がない場合の概略です。実際の型名とmember名は、ほかのC識別子と衝突しないように割り当てます。

| Cytlus                             | C                                                              |
| -------------------------------- | -------------------------------------------------------------- |
| `[i32; 3]`                       | `typedef struct cytlus_array_i32_3 { i32 cytlus_items[3]; } cytlus_array_i32_3;` |
| `let arr: [i32; 3] = [1, 2, 3];` | `const cytlus_array_i32_3 arr = { { 1, 2, 3 } };`                 |
| `arr[0]`                         | `arr.cytlus_items[0]`                                            |
| `arr[i]`                         | `arr.cytlus_items[cytlus_index_i64(i, 3u)]`                      |

実行時の検査は、符号付き添字向けの`cytlus_index_i64(index, length)`または符号なし添字向けの`cytlus_index_u64(index, length)`というhelper関数を通して行います。このhelper関数は、実行時の検査が必要な配列アクセスが存在する場合にのみ生成Cへ出力されます。

## 文字列

`str`は不変のUTF-8テキストです。値は文字列リテラルから作り、変数・仮引数・戻り値・structのfield・配列の要素として受け渡せます。受け渡しても同じテキストを指し、`let mut`の変数には別の`str`を代入できます。

```cytlus
struct Label { text: str }

fn greet(name: str) -> bool {
    let label = Label { text: name };
    return label.text == "Cytlus" && name.len == 6 && name[0] == 67;
}
```

| 書き方 | 意味 |
| --- | --- |
| `"..."` | 文字列リテラル。書かれた文字のUTF-8表現のbyte列 |
| `s.len` | byte数（`i64`） |
| `s[i]` | 先頭を0番目とする`i`番目のbyte（`u8`）。`i`は任意の整数型 |
| `&s.bytes` / `&s.bytes[a..b]` | byte列全体または範囲を`&[u8]`として借りる |
| `a == b` / `a != b` | 長さとすべてのbyteが等しいかどうか |
| `a < b` / `a <= b` / `a > b` / `a >= b` | 符号なしbyte列の辞書順。接頭部分が等しければ短い方が先 |

- エスケープは`\n`、`\r`、`\t`、`\\`、`\"`、`\0`と、[`\u{...}`](#文字リテラル)の7種です。`\u{...}`は1〜6桁の16進数字で書いたスカラー値を、UTF-8で表したバイト列にします。ほかのエスケープと不正な`\u{...}`（サロゲートや U+10FFFF 超を指すものなど）は、そのエスケープの位置でエラーになります。行末やファイル末尾までに閉じられないリテラルは、開始位置でエラーになります。
- 値0のbyteを含められ、長さに数えます。`"é"`の長さは2です。
- 1バイトの添字は、`str`・`strview`・所有文字列で[同じ負値の規則](#文字列の負の添字v03)を使います。コンパイル時に拒否されない添字は、`s`を表す式、添字の順に各1回評価し、0未満または`s.len`以上なら、範囲外を読む前に整数のtrapと同じ経路で実行を停止します。
- 外部C関数の`str`仮引数へ渡すと、[`const char *`](#バッファと文字列を渡す)に対応します。読み取り専用のバイト列が必要なら`&s.bytes`を`&[u8]`の実引数に使います。`as`による`str`からの型変換はありません。算術・shift・bit・論理演算子、単項の`-` `!` `~`は使えません。byteと長さには代入できません。
- `str`は型名として予約され、関数・struct・仮引数・局所変数の名前には使えません。fieldの名前には使えます。`char`も予約された型名で、fieldの名前にはCのキーワードとして使えません（[宣言名の予約](#宣言名の予約)）。
- 任意のbyte列は`[u8; N]`で扱います。
- 部分文字列は[借用文字列](#借用文字列)として読み取れます。`str` 自体の連結・変更・ヒープ確保・文字列補間は未対応です。組み立てる文字列は[所有文字列](#所有文字列)を参照してください。1文字の値は[`char`](#文字型-char)で扱い、`for c in text` で文字単位に走査できます。出力は[`io.print`](#標準出力と標準エラーへの出力)を使います。

`&s.bytes`は変数、仮引数、フィールド、配列やスライスの要素など、`str`を保持する場所から借ります。リテラルや関数の戻り値は変数に束縛してから借ります。`&mut s.bytes`、`&`のない`s.bytes`、`&s.bytes[i]`は使えません。単一のbyteは`s[i]`で読みます。`&s.bytes[a..b]`は`a`を含み`b`を除きます。境界はbyte数で比較し、`0 <= a <= b <= s.len`を満たさなければ範囲外です。定数で判明する負の端点と逆順はコンパイルエラーになり、実行時に範囲外と判明した場合は停止します。

生成Cでは、`str`または`strview`を使うプログラムにだけ、byte列へのpointerと長さを持つ構造体と、使う演算のhelperを出力します。リテラルは静的な文字列リテラルを指します。印字可能ASCIIはそのまま出力し、`"` `\` `?`は`\"` `\\` `\?`、改行・復帰・タブは`\n` `\r` `\t`にします。`$` `@` `` ` ``と、それ以外のbyteは3桁の8進エスケープにします。ASCII互換の実行文字集合を前提とします。

仕様と検証は[string-literals](../.kiro/specs/string-literals/)と[str-operations](../.kiro/specs/str-operations/)を参照してください。

#### 文字列の負の添字（v0.3）

`str`・`strview`・`string.String` の1バイト添字では、整数リテラル、単項の `-`、括弧だけで表された負の値をコンパイル時に拒否します。hosted・freestanding の両出力で同じです。v0.2 の `str` では実行時の停止だったため、次のコードは v0.3 で非互換になります。

```cytlus
fn read(s: str) -> u8 { return s[-1]; }
fn main() -> i32 { return 0; }
```

```text
error: string index `-1` cannot be negative
```

| 添字の例 | 判定 |
|---|---|
| `s[-1]`、`s[-(1)]`、`s[(-1)]`、`s[-1i64]`、`s[-(-(-1))]` | コンパイル時に拒否 |
| `s[-0]`、`s[-(-1)]` | コンパイル時には受理し、実行時に範囲を検査 |
| `s[0 - 1]`、変数を使う `s[i]` | コンパイル時には受理し、実行時に範囲を検査。負なら停止 |

二項演算や変数を新たに定数扱いする規則ではありません。たとえば次のコードはコンパイルできますが、実行すると停止します。

```cytlus
fn main() -> i32 {
    let s = "A";
    let i: i64 = -1;
    return s[i] as i32;
}
```

範囲指定は別の規則です。`if let t = s[-1..0] { ... } else { ... }` は失敗ブロックに進みます。`&s.bytes[-1..0]` は従来どおりコンパイル時の診断になります。配列・スライス・ブロックの添字の規則は変わりません。

### 所有文字列

同梱の `string.String` は、確保した領域に UTF-8 を持つ移動型です。通常の CLI・ライブラリで `import string;` から利用できます。以下は同梱 API を使う実行例です。6操作の契約と確保元の注意は[標準ライブラリ](STD.md#所有文字列)も参照してください。

`import string;` と `import alloc;` を書き、`string.create`・`string.reserve`・`string.push`・`string.push_char`・`string.clear`・`string.free` を使います。所有文字列は allocator を内部に保存しません。追加・容量変更・解放には作成時と同じ確保元を渡します。`clear` は長さだけを0にして容量を保ちます。消去・解放はゼロ消去を保証せず、秘密情報が領域に残ることがあります。

#### 作成から解放まで

`str` とリテラルは `strview` 仮引数へ直接渡せます。元の `str` 変数の借用は作りません。所有文字列では `count(&s)` のように全体を借り、呼び出し中は元の所有文字列の変更・移動を禁止します。どちらもバイト列のコピーや失敗分岐は不要です。借用名は保存・返却できません。所有値を汎用の `T` 仮引数へ渡すと、借用へ変換せず移動します。

<!-- owned-string-example: lifecycle -->
```cytlus
import alloc;
import string;

fn count(text: strview) -> i64 { return text.len; }
fn build(a: &mut alloc.Fixed) -> std.Result<Unit, alloc.Error> {
    let mut s = string.create(&mut a, 0)?;
    defer string.free(&mut a, s);
    string.reserve(&mut a, &mut s, 8)?;
    let word = "A\0";
    string.push(&mut a, &mut s, word)?;
    string.push_char(&mut a, &mut s, 'あ')?;
    if s.len != 5 || s.capacity < 8 || s[1] != 0 ||
        count(&s) != 5 || count(word) != 2 || count("é") != 2 {
        return std.Result::<Unit, alloc.Error>::Err(alloc.Error::OutOfMemory());
    }
    let capacity = s.capacity;
    string.clear(&mut s);
    if s.len != 0 || s.capacity != capacity { return std.Result::<Unit, alloc.Error>::Err(alloc.Error::OutOfMemory()); }
    string.push(&mut a, &mut s, "B")?;
    return std.Result::<Unit, alloc.Error>::Ok(());
}
fn main() -> i32 {
    let mut a = alloc.fixed(16);
    let result = build(&mut a);
    alloc.finish(a);
    return if std.is_ok(&result) { 0 } else { 1 };
}
```

<!-- owned-string-result: lifecycle -->
```json
{"profiles": ["hosted", "freestanding"], "exit": 0, "stdout": "", "stderr": ""}
```

この例は出力せず、終了コード0で終わります。`.len` と `.capacity` は `i64` のバイト数、`s[i]` は `u8` の1バイトです。`for c in s` は Unicode スカラー値を順に読み、6つの比較演算子は `str`・`strview`・別の所有文字列との間で UTF-8 のバイト辞書順を使います。`s[a..b]` は `if let` で範囲と文字境界を検査します。`&s.bytes` と `&s.bytes[a..b]` は長さまでの読み取り専用スライスで、容量の残部は公開しません。空でも外部 C には有効な非 NULL ポインターを長さ付きで渡します。

読み出しは変数・フィールド・参照引数などの場所に束縛した所有文字列に限ります。一時値は先に変数へ束縛します。1バイトの添字は `str`・`strview` と共通の[負値の規則](#文字列の負の添字v03)を使い、実行時に負値または長さ以上になれば、範囲外を読む前に停止します。内部フィールドの直接操作、可変バイト列としての借用、`str` への取り出しはできません。借用中・走査中は元の値の追加・消去・解放などを拒否します。

#### 容量0でも解放する

容量0の作成も所有を開始するため、空き容量がない場合でも成功し、使い終えたら解放します。

<!-- owned-string-example: zero -->
```cytlus
import alloc;
import string;

fn empty(a: &mut alloc.Fixed) -> std.Result<Unit, alloc.Error> {
    let b = a.alloc(1)?;
    defer a.free(b);
    let s = string.create(&mut a, 0)?;
    let is_empty = s.len == 0 && s.capacity == 0;
    string.free(&mut a, s);
    return if is_empty { std.Result::<Unit, alloc.Error>::Ok(()) }
        else { std.Result::<Unit, alloc.Error>::Err(alloc.Error::OutOfMemory()) };
}
fn main() -> i32 {
    let mut a = alloc.fixed(1);
    let result = empty(&mut a);
    alloc.finish(a);
    return if std.is_ok(&result) { 0 } else { 1 };
}
```

<!-- owned-string-result: zero -->
```json
{"profiles": ["hosted", "freestanding"], "exit": 0, "stdout": "", "stderr": ""}
```

出力はなく、終了コードは0です。`alloc.finish` は生存する所有値が残っていると停止するため、`free` は容量0でも必要です。解放後の読み出しと二重解放はコンパイル時に拒否します。解放忘れそのものをコンパイラが拒否したり、自動で解放したりはしません。

#### defer と errdefer

`errdefer` は失敗を返す経路だけで解放し、成功経路では所有値を呼び出し元へ渡します。`defer` は成功・失敗のどちらで戻っても解放します。次の例は両方の経路を通り、4バイトの同じ固定領域を再利用します。

<!-- owned-string-example: cleanup -->
```cytlus
import alloc;
import string;

fn make(a: &mut alloc.Fixed, fail: bool) -> std.Result<string.String, alloc.Error> {
    let mut s = string.create(&mut a, 4)?;
    errdefer string.free(&mut a, s);
    string.push(&mut a, &mut s, "ok")?;
    if fail { return std.Result::<string.String, alloc.Error>::Err(alloc.Error::OutOfMemory()); }
    return std.Result::<string.String, alloc.Error>::Ok(s);
}
fn use_text(a: &mut alloc.Fixed, fail: bool) -> std.Result<Unit, alloc.Error> {
    let s = make(&mut a, fail)?;
    defer string.free(&mut a, s);
    if s != "ok" { return std.Result::<Unit, alloc.Error>::Err(alloc.Error::OutOfMemory()); }
    return std.Result::<Unit, alloc.Error>::Ok(());
}
fn main() -> i32 {
    let mut a = alloc.fixed(4);
    let failed = use_text(&mut a, true);
    let result = use_text(&mut a, false);
    alloc.finish(a);
    return if std.is_err(&failed) && std.is_ok(&result) { 0 } else { 1 };
}
```

<!-- owned-string-result: cleanup -->
```json
{"profiles": ["hosted", "freestanding"], "exit": 0, "stdout": "", "stderr": ""}
```

出力はなく、終了コードは0です。停止や外部 C の非復帰では `defer`・`errdefer` は実行しません。

#### 追加失敗からの回復

2バイトの領域で長い文字列の追加を試み、失敗後も元の内容・長さ・容量が変わっていないことを確認して、短い追加を続けます。

<!-- owned-string-example: recovery -->
```cytlus
import alloc;
import string;

fn recover(a: &mut alloc.Fixed) -> std.Result<Unit, alloc.Error> {
    let mut s = string.create(&mut a, 2)?;
    defer string.free(&mut a, s);
    string.push(&mut a, &mut s, "A")?;
    let capacity = s.capacity;
    let failed = string.push(&mut a, &mut s, "long");
    if std.is_ok(&failed) || s != "A" || s.len != 1 || s.capacity != capacity {
        return std.Result::<Unit, alloc.Error>::Err(alloc.Error::OutOfMemory());
    }
    string.push_char(&mut a, &mut s, 'B')?;
    if s != "AB" { return std.Result::<Unit, alloc.Error>::Err(alloc.Error::OutOfMemory()); }
    return std.Result::<Unit, alloc.Error>::Ok(());
}
fn main() -> i32 {
    let mut a = alloc.fixed(2);
    let result = recover(&mut a);
    alloc.finish(a);
    return if std.is_ok(&result) { 0 } else { 1 };
}
```

<!-- owned-string-result: recovery -->
```json
{"profiles": ["hosted", "freestanding"], "exit": 0, "stdout": "", "stderr": ""}
```

出力はなく、終了コードは0です。確保できない失敗は `Result` で扱えます。負の容量・増分や確保元の不一致は停止します。容量内の追加・空文字列の追加・増分0でも、確保元を照合する同長の `resize` を1回呼びます。利用者のローカル `alloc.cyt` の型・trait は同梱版と別で、その allocator は同梱 `string` に渡せません。[回数と型の詳細](STD.md#所有文字列)を参照してください。

バイト列としての出力は[実行例](STD.md#所有文字列を出力する)のように `io.print_bytes(&s.bytes)` を使います。所有文字列を `io.print`・`io.println` へ直接渡すことや、`io.Print` の実装は提供しません。

### 借用文字列

文字列の一部を読むときは `if let t = s[a..b] { ... } else { ... }`、バイト列を UTF-8 として読むときは `if let t = strview::from_utf8(&buf) { ... } else { ... }` と書きます。どちらも文で、`else` は必須です。成功したときだけ、元のバイト列を指す読み取り専用の `strview` を成功ブロックの中で使えます。

<!-- str-example: borrow -->
```cytlus
fn is_hiragana_a(t: strview) -> bool {
    return t == "あ";
}

fn main() -> i32 {
    let mut buf: [u8; 5] = [65, 227, 129, 130, 66];
    if let text = strview::from_utf8(&buf) {
        if let part = text[1..4] {
            if !is_hiragana_a(part) || part.len != 3 { return 1; }
        } else { return 2; }
    } else { return 3; }
    buf[0] = 66;
    return 0;
}
```

この例の終了コードは0です。「AあB」の `1..4` は「あ」の3バイトです。入力、開始位置、終了位置を順に各1回評価します。途中で `?` などにより関数を抜けた場合、残りの式も両ブロックも実行しません。

- 部分文字列の基底には `str` を保持する場所か借用名を使います。リテラルや関数の戻り値は先に変数に束縛します。両端は `i64` のバイト位置で、終了位置は含みません。借用名からさらに切り出すときはその先頭が0です。
- まず `0 <= a <= b <= s.len` を調べ、次に両端が文字の先頭か入力末尾かを調べます。`5..5` は空の文字列として成功し、`2..2` は文字境界違反、`2..9` は範囲外です。定数でも失敗ブロックに進みます。`else reason { ... }` と書くと [`std.SubstrError`](STD.md#部分文字列の失敗理由) で原因を調べられます。
- `from_utf8` には `&[u8]` の実引数を渡します。空列や NUL を含む列も、指定範囲だけで正しい UTF-8 なら成功します。不正な列は置換せず失敗ブロックに進みます。ここでは `else` の後に名前を付けられません。入力を作る添字やスライス自体の範囲違反は、従来どおりコンパイルエラーか実行時の停止になります。

`t.len` はバイト数、`t[i]` は継続バイトを含む1バイトです。[負値の規則](#文字列の負の添字v03)によるコンパイル時の拒否を除き、整数の添字が負または `t.len` 以上なら、範囲外を読む前に停止します。元の文字列に後続の文字があっても読めません。`for c in t` では Unicode スカラー値を1つずつ `char` で受け取ります。長さ、バイト、文字、比較結果は関数から返せます。

借用した範囲を標準出力に書くには、`io` をインポートして [`io.print_bytes(&t.bytes)`](#標準出力と標準エラーへの出力) を使います。末尾に改行は付きません。`io.println(t)` に `strview` を直接渡すことはできません。

`strview` と `str` は左右どの組み合わせでも6つの比較演算子を使えます。両辺を左から各1回評価し、NUL の後も含めて符号なしバイト列の辞書順で比較します。共通部分が同じなら短い方が先で、正規化や大文字小文字の変換は行いません。`match (t)` は使えないため、リテラルとの照合には上の例のように `t == "あ"` を使います。

#### 借用の期間と移行

借用元は端点の評価前から成功ブロックの `defer` が終わるまで保護されます。空範囲や最後の読み取り後も、[同じ場所](#同じ場所を参照するとき)の変更・移動・可変借用はできません。共有読み取りと入れ子の借用は可能です。内側の借用が終わっても外側の保護は続きます。失敗側や分岐後は、ほかの制約がなければ元の場所を変更できます。

既存の変数や関数、モジュールなどに予約名 `strview` を使っている場合は、宣言と参照をまとめて `view_text` などに改名してください。フィールド名には引き続き使えます。

`strview` は通常の関数・汎用関数・メソッドの仮引数の型に書けます。借用名をそのまま渡し、呼び出し先からも転送できます。値渡しの仮引数には、文字列リテラルや `str` の値（変数、関数の戻り値、条件式を含む）も直接渡せます。これは従来の [str-operations の実引数規則](../.kiro/specs/str-operations/requirements.md)を広げたものです。全バイトをコピーせず渡し、実引数は左から各1回評価します。元の `str` 変数の借用は作らず、同じ呼び出しで `&mut s` と `s` を渡す場合も通常の値渡しの規則に従います。

<!-- str-example: direct -->
```cytlus
fn byte_count(t: strview) -> i64 { return t.len; }
fn make() -> str { return "あ"; }
fn main() -> i32 {
    let s = "A\0B";
    if byte_count("é") != 2 || byte_count(s) != 3 ||
        byte_count(make()) != 3 || byte_count(if true { "a" } else { "bc" }) != 1 {
        return 1;
    }
    return 0;
}
```

この例の終了コードは0です。未確定の型仮引数へ渡す場合は従来どおり `str` と推論し、`strview` へは変換しません。受け手の `strview` は引き続き借用文字列として扱います。

変数へのコピー、複合値への格納、無名関数への捕捉、参照の取得、型引数への指定はできません。次のように `str` として返すこともできません。借用中に必要な判定を済ませ、その結果を返します。

<!-- str-example: return -->
```cytlus
fn copy_text(t: strview) -> str { return t; }
fn main() -> i32 { return 0; }
```

<!-- str-example: return -->
```text
error: a borrowed string cannot be stored or used as a value
 --> main.cyt:1:42
  |
1 | fn copy_text(t: strview) -> str { return t; }
  |                                          ^
```

#### 借用した範囲を C に渡す

`strview` の末尾に NUL があるとは限りません。外部 C 関数や公開する関数の引数に直接指定せず、`&t.bytes` や `&t.bytes[a..b]` を[長さ付きの共有スライス](#バッファと文字列を渡す)として渡します。次の例では C 側が受け取るのは先頭の3バイトだけです。途中の NUL も長さに含みます。

<!-- str-example: bytes -->
```cytlus
extern "C" fn inspect(b: &[u8], #[length_of(b)] n: i64) -> i32;

fn main() -> i32 {
    let s = "A\0BC";
    if let t = s[0..3] { return inspect(&t.bytes); } else { return 1; }
}
```

<!-- str-example: bytes -->
```c
#include <stdint.h>

int32_t inspect(const uint8_t *b, int64_t n) {
    return n == 3 && b[0] == 65 && b[1] == 0 && b[2] == 66 ? 0 : 2;
}
```

この C ファイルを生成 C と一緒にビルドすると、終了コードは0です。

## コメント

### 行コメント

```cytlus
// これは行コメントです
let x = 10; // 行末コメント
```

### ブロックコメント

```cytlus
/*
 * これはブロックコメントです
 * 複数行にわたって書けます
 */
let y = 20;
```

## バイト列の検索

`import bytes;` でCLI同梱の検索関数を使えます。`bytes.find(&data, needle)` は、指定したバイトが最初に現れる位置を0始まりで返します。戻り値は `std.Option<i64>` です。次の例は位置1で改行を見つけ、終了値0を返します。

```cytlus
import bytes;

fn main() -> i32 {
    let data: [u8; 3] = [65, 10, 10];
    return match(bytes.find(&data, 10)) {
        std.Option::Some(i) => if i == 1 { 0 } else { 1 },
        std.Option::None() => 2
    };
}
```

rootと同じディレクトリに完全一致する `bytes.cyt` があればそのファイルを使います。同梱版の `bytes` も同梱の `std.Option` を返します。

## バイト列の初期化

`import bytes;` で同梱の初期化関数 `bytes.fill(data: &mut [u8], value: u8)` を使えます。戻り値は `Unit` です。指定した可変バイトスライスの全要素を `0` から `255` までの任意の `u8` 値で上書きし、範囲外の要素は元の値を保ちます。

- **渡せる範囲**: 可変な固定長配列全体（`&mut frame`）、可変部分範囲（`&mut frame[1..3]`）、既存の可変スライス引数からの全体または再借用部分範囲（`&mut slice`、`&mut slice[1..3]`）を通常の[可変スライス引数](#可変スライス引数)の規則で渡せます。不変配列や読み取り専用スライス（`&frame`）、同一呼び出し内で借用が重なる範囲は拒否されます。
- **長さ0の有効範囲**: `start == end` の空範囲（末尾の `&mut frame[4..4]` を含む）も有効な範囲として受理し、要素の読み書きを行わずに戻ります。
- **出力プロファイル**: hosted と `--freestanding` の両方で同じ動作をし、ヒープ確保や追加の外部関数を要求しません。範囲検査の失敗時はプロファイル既定の停止経路（`abort()` または `cytlus_trap_handler`）で停止します。
- **ローカルモジュールによる上書き**: root と同じディレクトリに大小文字まで完全一致する `bytes.cyt` がある場合はそのファイルだけを参照します。ローカルの `bytes.cyt` に `fill` が無い場合でも同梱版から補いません。

次の例は 4 バイト配列の中央 2 要素だけを `255` で埋め、末尾の空範囲が既存要素を変えないことを確認してから、補助関数経由で全体を `0` に初期化して終了コード `0` を返します。

<!-- byte-fill-example: guide -->
```cytlus
import bytes;

fn clear_all(buf: &mut [u8]) {
    bytes.fill(&mut buf, 0);
}

fn main() -> i32 {
    let mut frame: [u8; 4] = [90, 12, 34, 99];
    bytes.fill(&mut frame[1..3], 255);
    bytes.fill(&mut frame[4..4], 7);
    if frame[0] != 90 || frame[1] != 255 || frame[2] != 255 || frame[3] != 99 {
        return 1;
    }
    clear_all(&mut frame);
    if frame[0] != 0 || frame[1] != 0 || frame[2] != 0 || frame[3] != 0 {
        return 2;
    }
    return 0;
}
```

## 確保したバイト列

`import alloc;` で使える `alloc.Block` は、実行時に確保したバイト列を所有する[move型](#move型)です。以下では**ブロック**と呼びます。確保・伸縮・解放の操作と、固定領域とヒープの違いは[標準ライブラリのメモリの確保](STD.md#メモリの確保)で説明します。

| 書き方 | 意味 |
|---|---|
| `b.len` | バイト数を `i64` で読む。代入と参照の取得はできない |
| `b[i]` | 1バイトを `u8` で読む。書き込めるブロックなら、代入と複合代入もできる |
| `&b[i]`、`&mut b[i]` | 1バイトを `&u8`、`&mut u8` の引数に渡す |
| `&b`、`&b[i..j]` | 全体か一部を `&[u8]` の引数に渡す |
| `&mut b`、`&mut b[i..j]` | 全体か一部を `&mut [u8]` の引数に渡す |

書き込めるのは、`let mut` で宣言したブロックと、`&mut` で受け取ったブロックです。`&b` を渡す仮引数の型が `&alloc.Block` なら、バイト列ではなくブロック自体の参照になります。

<!-- allocator-example: block -->
```cytlus
import alloc;
import bytes;

fn fill(b: &mut alloc.Block) -> i32 {
    bytes.fill(&mut b, b'a');
    b[0] = b'x';
    b[1] += 1;
    if b.len != 4 { return 1; }
    if let text = strview::from_utf8(&b[0..3]) {
        return if text == "xba" { 0 } else { 2 };
    } else { return 3; }
}

fn run(a: &mut alloc.Fixed) -> std.Result<i32, alloc.Error> {
    let mut b = a.alloc(4)?;
    defer a.free(b);
    return std.Result::<i32, alloc.Error>::Ok(fill(&mut b));
}

fn main() -> i32 {
    let mut a = alloc.fixed(4);
    defer alloc.finish(a);
    return match (run(&mut a)) {
        std.Result::Ok(code) => code,
        std.Result::Err(_) => 4,
    };
}
```

終了コードは0です。

添字と範囲には[スライス](#読み取り専用スライスに範囲を渡す)と同じ規則を適用します。定数式でわかる負の値と逆順の範囲はコンパイル時に拒否し、それ以外は対象のバイトに触れる前に検査して、違反すれば停止します。外部 C 関数には、[長さ付きのスライス](#バッファと文字列を渡す)として渡します。空のブロックや空範囲でも、ポインターは NULL になりません。

使えない書き方は次のとおりです。

- `alloc.Block { ... }` による組み立てと、パターンによる分解。ブロックを含む構造体は分解できます。
- 戻り値を変数に束縛せずに使う `a.alloc(8)?.len` のような式。
- ブロックや、ブロックを含む構造体を要素にした配列。
- `extern "C"` 関数や `#[export]` 関数との直接の受け渡し。

### ブロックを借りている間の制限

[バイト列を引数に渡している間](#同じ場所を参照するとき)と、[借用文字列](#借用文字列)を使えるブロックの中では、元のブロックの伸縮・解放・移動・上書きを拒否します。空範囲を借りた場合や、ブロックを含む構造体を操作する場合も同じです。同じ確保元の別のブロックは操作できます。

次の例は、`text` で読んでいるブロックを解放しようとしたため拒否されます。

<!-- allocator-example: lent -->
```cytlus
import alloc;

fn show(a: &mut alloc.Fixed, b: alloc.Block) -> i64 {
    if let text = strview::from_utf8(&b) {
        a.free(b);
        return text.len;
    } else {
        a.free(b);
        return 0;
    }
}

fn main() {}
```

```text
error: cannot change, mutably borrow or move this place while `text` borrows it
 --> main.cyt:5:16
  |
5 |         a.free(b);
  |                ^
```

### ブロックを解放する

ブロックは自動では解放されません。使い終えたら確保元の `free` に渡します。解放したブロックの使用と二重の解放は、[移動した値の使用](#値渡しと再初期化)として拒否します。

関数の中で使い終えるなら、確保の直後に `defer a.free(b);` を書きます。正常に終わるときも、`?` や `return` で途中から抜けるときも解放します。登録した後も `resize` を使えます。[例](STD.md#メモリの確保)

ブロックを呼び出し元に返すなら、`errdefer a.free(b);` を書きます。成功すれば所有を渡し、失敗したときだけ解放します。

<!-- allocator-example: transfer -->
```cytlus
import alloc;

fn make(a: &mut alloc.Fixed, n: i64) -> std.Result<alloc.Block, alloc.Error> {
    let mut b = a.alloc(4)?;
    errdefer a.free(b);
    a.resize(&mut b, n)?;
    return std.Result::<alloc.Block, alloc.Error>::Ok(b);
}

fn length(a: &mut alloc.Fixed, n: i64) -> i64 {
    let std.Result::Ok(b) = make(&mut a, n) else { return -1; };
    defer a.free(b);
    return b.len;
}

fn main() -> i32 {
    let mut a = alloc.fixed(16);
    defer alloc.finish(a);
    if length(&mut a, 17) != -1 { return 1; }
    if length(&mut a, 16) != 16 { return 2; }
    return 0;
}
```

終了コードは0です。17バイトへの伸長に失敗すると、`errdefer` が最初の4バイトを解放します。そのため、次は16バイト全体を使えます。

解放を忘れてもコンパイルエラーにはなりません。変数がスコープを抜けたり別のブロックで上書きされたりしても、領域は使われたまま残ります。

<!-- allocator-example: leak -->
```cytlus
import alloc;

fn forget(a: &mut alloc.Fixed) -> std.Result<Unit, alloc.Error> {
    let b = a.alloc(6)?;
    return std.Result::<Unit, alloc.Error>::Ok(());
}

fn main() -> i32 {
    let mut a = alloc.fixed(8);
    forget(&mut a);
    let std.Result::Ok(b) = a.alloc(4) else { return 0; };
    a.free(b);
    return 1;
}
```

終了コードは0です。`forget` が確保した6バイトが残るので、8バイトの領域から4バイトを確保できません。解放していないブロックがあるため、`main` の最後で `alloc.finish(a)` を呼ぶと停止します。ヒープでは、解放していない分がプログラムの終了まで残ります。

## 所有配列

`import array;` で使える `array.Array<T>` は、同じ型の要素を連続して持ち、実行時に長さを変えられる[move型](#move型)です。以下では**所有配列**と呼びます。長さが型の一部になる[固定長配列](#配列)と違い、要素の個数を先に決める必要はありません。作成・追加・解放の操作と確保元の選び方は、[標準ライブラリの所有配列](STD.md#所有配列)で説明します。

| 書き方 | 意味 |
|---|---|
| `xs.len`、`xs.capacity` | 要素数と、確保済みの要素数を `i64` で読む。代入と参照の取得はできない |
| `xs[i]` | 要素を読む。書き込める所有配列なら、代入と複合代入もできる |
| `&xs[i]`、`&mut xs[i]` | 要素を `&T`、`&mut T` の引数に渡す |
| `&xs`、`&xs[i..j]` | 全体か一部を `&[T]` の引数に渡す |
| `&mut xs`、`&mut xs[i..j]` | 全体か一部を `&mut [T]` の引数に渡す |
| `for x in xs` | 先頭から順に要素の値を受け取る |

書き込めるのは、`let mut` で宣言した所有配列と、`&mut` で受け取った所有配列です。`&xs` を渡す仮引数の型が `&array.Array<T>` なら、要素の列ではなく所有配列自体の参照になります。

<!-- owned-array-example: basics -->
```cytlus
import alloc;
import array;

fn double_all(xs: &mut [i32]) {
    for i in 0..xs.len { xs[i] *= 2; }
}

fn run(a: &mut array.Source<i32>) -> std.Result<i32, alloc.Error> {
    let mut xs = array.create(&mut a, 0)?;
    defer array.free(&mut a, xs);
    for i in 1..5 { array.push(&mut a, &mut xs, i)?; }
    xs[0] = 10;
    double_all(&mut xs[1..3]);
    let mut sum = std.unwrap_or(array.pop(&mut xs), 0);
    for x in xs { sum += x; }
    return std.Result::<i32, alloc.Error>::Ok(sum);
}

fn main() -> i32 {
    let mut a = array.fixed::<i32>(8);
    defer array.finish(a);
    return match (run(&mut a)) {
        std.Result::Ok(sum) => sum,
        std.Result::Err(_) => -1,
    };
}
```

終了コードは24です。1から4までを追加し、先頭を10に、次の2要素を2倍にすると `10, 4, 6, 4` になります。取り出した末尾の4と、残りの合計20を足しています。

添字と範囲には[スライス](#読み取り専用スライスに範囲を渡す)と同じ規則を適用します。定数式でわかる負の値と逆順の範囲はコンパイル時に拒否し、それ以外は要素に触れる前に検査して、違反すれば停止します。比べる相手は容量ではなく長さです。外部 C 関数には、[長さ付きのスライス](#バッファと文字列を渡す)として渡します。空の所有配列や空範囲でも、ポインターは NULL になりません。

使えない書き方は次のとおりです。

- `array.Array` と `array.Source` の組み立てと、パターンによる分解。どちらかを含む構造体は分解できます。
- 戻り値を変数に束縛せずに使う `array.create(&mut a, 8)?.len` のような式。
- `extern "C"` 関数や `#[export]` 関数との直接の受け渡し。

### 要素にできる型

要素型には、[型引数にできる型](GENERIC_FUNCTIONS.md#型引数を検査する時点)のうち、コピーできる型を使います。固定幅整数、`f32`、`f64`、`bool`、`char`、`str`、`Unit` と、それらだけでできた構造体・列挙型・固定長配列です。

move型は要素にできません。所有配列の所有配列も作れません。参照、スライス、`strview`、関数型、タプル、`c_int` などの C の整数型も使えません。

型仮引数 `T` を要素にする汎用関数には `T: Copy` を書きます。境界がなければ、その関数を呼んでいなくても診断します。

### 走査中の書き換え

`for x in xs` の本体では、`xs` の要素の書き換え、追加、取り出し、容量の変更、消去、解放、移動を拒否します。`xs` を含む構造体全体を `&mut` で渡すこともできません。本体で登録した `defer` にも同じ制限がかかります。固定長配列の `for` と違い、要素の列をコピーせずに読むためです。

<!-- owned-array-example: walking -->
```cytlus
import array;

fn double_all(xs: &mut array.Array<i32>) {
    for x in xs {
        xs[0] = x * 2;
    }
}

fn main() {}
```

```text
error: cannot change, mutably borrow or move this place while `x` borrows it
 --> main.cyt:5:9
  |
5 |         xs[0] = x * 2;
  |         ^^^^^
```

要素を書き換えながら進むときは、区間の `for` と添字を使います。

<!-- owned-array-example: update -->
```cytlus
import alloc;
import array;

fn double_all(xs: &mut array.Array<i32>) {
    for i in 0..xs.len { xs[i] *= 2; }
}

fn run(a: &mut array.Source<i32>) -> std.Result<i32, alloc.Error> {
    let mut xs = array.create(&mut a, 3)?;
    defer array.free(&mut a, xs);
    for i in 1..4 { array.push(&mut a, &mut xs, i)?; }
    double_all(&mut xs);
    return std.Result::<i32, alloc.Error>::Ok(xs[0] + xs[1] + xs[2]);
}

fn main() -> i32 {
    let mut a = array.fixed::<i32>(3);
    defer array.finish(a);
    return match (run(&mut a)) {
        std.Result::Ok(sum) => sum,
        std.Result::Err(_) => -1,
    };
}
```

終了コードは12です。

走査中でも、`xs` の要素・長さ・容量の読み取りと、`&xs` による共有借用はできます。別の所有配列や、同じ構造体のほかのフィールドも変更できます。制限は、`break` や `return` を含め、ループを抜けると終わります。[引数に渡している間](#同じ場所を参照するとき)の制限はスライスと同じです。

### 所有配列を解放する

所有配列は自動では解放されません。使い終えたら `array.free` に、作成に使った確保元と一緒に渡します。容量0で作成した所有配列にも必要です。解放した所有配列の使用と二重の解放は、[移動した値の使用](#値渡しと再初期化)として拒否します。解放を忘れてもコンパイルエラーにはなりません。

関数の中で使い終えるなら、作成の直後に `defer array.free(&mut a, xs);` を書きます。呼び出し元に返すなら `errdefer` にします。成功すれば所有を渡し、失敗したときだけ解放します。

<!-- owned-array-example: transfer -->
```cytlus
import alloc;
import array;

fn count_up(a: &mut array.Source<i32>, n: i32) -> std.Result<array.Array<i32>, alloc.Error> {
    let mut xs = array.create(&mut a, 0)?;
    errdefer array.free(&mut a, xs);
    for i in 1..=n { array.push(&mut a, &mut xs, i)?; }
    return std.Result::<array.Array<i32>, alloc.Error>::Ok(xs);
}

fn total(a: &mut array.Source<i32>, n: i32) -> std.Result<i32, alloc.Error> {
    let xs = count_up(&mut a, n)?;
    defer array.free(&mut a, xs);
    let mut sum = 0;
    for x in xs { sum += x; }
    return std.Result::<i32, alloc.Error>::Ok(sum);
}

fn main() -> i32 {
    let mut a = array.fixed::<i32>(4);
    defer array.finish(a);
    let failed = total(&mut a, 5);
    if std.is_ok(&failed) { return 1; }
    return std.unwrap_or(std.ok(total(&mut a, 4)), 2);
}
```

終了コードは10です。最大4要素の領域に5個目を追加できず、`errdefer` が解放します。そのため、次の呼び出しは4要素まで使えます。

## 標準出力と標準エラーへの出力

hostedでは `import io;` で同梱モジュール `io` を読み込み、標準出力と標準エラーへ値を1つずつ書き出せます。[書式付きの出力](#書式付きの出力)では、複数の値をCと同じ書式で整形して標準出力やバッファに書けます。Cのラッパー関数やヒープは使いません。次のHello Worldは `examples/hello.cyt` と同じ内容です。

<!-- io-example: io-hello -->
```cytlus
import io;

fn main() -> i32 {
    return match (io.println("Hello, world!")) {
        std.Result::Ok(_) => 0,
        std.Result::Err(_) => 1,
    };
}
```

終了コードは0です。標準出力は次のとおりです。行末は環境標準の改行です。

```text
Hello, world!
```

### 公開する型

| 型 | 列挙子 | 意味 |
|---|---|---|
| `io.Stream` | `Out`、`Err` | 出力先。`Out` は標準出力、`Err` は標準エラー |
| `io.Newline` | `Native`、`Lf`、`CrLf` | 追加する改行。`Native` は実行環境の標準 |
| `io.Error` | `InvalidUtf8`、`Write`、`Flush` | 失敗の種類 |
| `io.SprintfError` | `BufferTooSmall` | [`io.sprintf`](#書式付きの出力)の失敗 |

列挙子は `io.Newline::Lf()` や `io.Error::Write()` のように書きます。出力用トレイト `io.Print` は[TRAITS.md](TRAITS.md#出力用トレイト-ioprint)で説明します。

### 出力操作

戻り型はすべて `std.Result<Unit, io.Error>` です。対になった関数は、左が標準出力、右が標準エラーに書きます。`T` には `io.Print` を実装した型を指定します。型引数は引数から推論するので、`io.print(42)` のように書けます。

| 関数 | 引数 | 動作 |
|---|---|---|
| `print` / `eprint` | `x: T` | 値を出力する |
| `println` / `eprintln` | `x: T` または引数なし | 値の後に環境標準の改行を出力する。引数なしなら改行だけを出力する |
| `println_with` / `eprintln_with` | `x: T, line: io.Newline` または `line: io.Newline` | 値の後に指定した改行を出力する。改行の指定だけなら改行だけを出力する |
| `print_ref` / `eprint_ref` | `x: &T` | 共有借用した値を出力する |
| `println_ref` / `eprintln_ref` | `x: &T, line: io.Newline` | 共有借用した値の後に指定した改行を出力する |
| `print_bytes` / `eprint_bytes` | `data: &[u8]` | 指定範囲をUTF-8として検証してから出力する |
| `println_bytes` / `eprintln_bytes` | `data: &[u8], line: io.Newline` | 検証に成功した範囲の後に指定した改行を出力する |
| `write_str` | `text: str, dest: io.Stream` | 文字列を指定した出力先に書く |
| `write_bytes` | `data: &[u8], dest: io.Stream` | 指定範囲をUTF-8として検証し、指定した出力先に書く |
| `flush` / `eflush` | なし | 出力先の保留分を送り出す。文字や改行は追加しない |

1回の呼び出しで渡せる出力対象は1つです。改行なしの出力で値を省略した場合や、出力対象を2つ以上渡した場合は、呼び出し位置で引数の個数を診断します。改行の指定は出力対象に数えません。出力対象の式は1回だけ評価し、値が得られてから出力を始めます。同じ出力先へ続けて出力すると、空白や区切りを挟まずにそのまま連結します。

### 出力できる値

- **固定幅整数**: `i8`、`i16`、`i32`、`i64`、`u8`、`u16`、`u32`、`u64` は、ASCIIの10進数で出力します。符号 `-` は負数にだけ付け、先行ゼロや桁区切りは付けません。ゼロは `0` です。
- **浮動小数点**: `f32`・`f64` の有限値は、同じ型として最近接偶数丸めで読み戻すと元のビット列に戻る最短の10進表記で出力します。候補が複数なら元の正確な10進値に最も近いものを選び、距離も等しければ最後の桁が偶数になるものを選びます。`f32` は `f32` の精度で整形するので、`let x: f32 = 0.1;` の `x` は `0.1` です。接尾辞のない `io.print(1.5)` は型引数を省略でき、`f64` として出力します。
- **`bool`**: `true` または `false` を出力します。
- **`str`**: 埋め込みNULを含め、全バイトを順に出力します。終端のNULは付けません。
- **`char`**: 文字をUTF-8で表した1〜4バイトを出力します。`'\0'` は1バイトの0です。
- **`&[u8]`**: `print_bytes` 系と `write_bytes` に渡します。指定範囲を独立したUTF-8列として[RFC 3629](https://www.rfc-editor.org/rfc/rfc3629)に従って検証し、妥当なら同じバイト列を出力します。空の範囲も妥当です。多バイト文字が範囲の端で途切れる場合、継続バイトが単独で現れる場合、過長形式、サロゲート、U+10FFFFを超える値は不正です。不正なら本文も改行も出力せず、`Err(io.Error::InvalidUtf8())` を返します。妥当な先頭部分だけを出力したり、代替文字に置き換えたりはしません。
- **利用者定義型**: `io.Print` を実装したstructとenumを渡せます。

従来の [io-print 要件2.4](../.kiro/specs/io-print/requirements.md)で出力対象外だった浮動小数点は、[io-print-float](../.kiro/specs/io-print-float/requirements.md)で出力できるようになりました。出力先・改行・flush・失敗の扱いは従来どおりです。

有限の非ゼロ値の最短表記を `d1.d2…dn × 10^E` としたときの10進指数 `E` で、次のように整形します。

| 条件 | 表記 | 例 |
|---|---|---|
| `-5 ≤ E ≤ 15` | 指数を使わず、小数点を残す。整数ちょうどなら末尾に `.0` を付ける | `0.00001`、`0.001`、`123.5`、`1.0`、`-3.0`、`100.0` |
| `E < -5` または `E > 15` | 整数部1桁の仮数と小文字の `e`、先行ゼロのない指数。正の指数に `+` を付けず、仮数の不要な小数点も付けない | `1e-6`、`1.5e-7`、`1e16`、`1e21` |

通常表記の範囲 `10^-5 ≤ |v| < 10^16` は、この最短表記の指数が `-5` 以上 `15` 以下であることを指します。例えば `f32` の `1e-5` は内部値が約 `9.999999747e-6` でも、最短表記の指数が `-5` なので `0.00001` です。数値の本文はASCIIの数字・`.`・`e`・`-`だけで構成し、桁区切りや不要なゼロを付けません。ロケールによらず小数点は `.` です。

特殊値は、NaNの符号・ペイロードによらず `NaN`、正負の無限大は `inf`・`-inf`、正負のゼロは `0.0`・`-0.0` と出力します。

`&[u8]` は型引数に使えないので、`print` や `println` には渡せません。Cの整数型や `io.Print` を実装していない型は、固定幅整数や文字列へ暗黙に変換せず、呼び出し位置で診断します。

<!-- io-example: io-unsupported -->
```cytlus
import io;

fn main() -> i32 {
    let count = 1 as c_int;
    return match (io.print(count)) {
        std.Result::Ok(_) => 0,
        std.Result::Err(_) => 1,
    };
}
```

```text
error: C integer type `c_int` can only be used at the C boundary and in local variables; convert with `as`
 --> main.cyt:5:19
  |
5 |     return match (io.print(count)) {
  |                   ^^^^^^^^
```

次の例は、整数・浮動小数点・特殊値・真偽値・空行を標準出力に、`done` を標準エラーに書きます。無限大は乗算のオーバーフロー、NaNは無限大同士の減算で作ります。

<!-- io-example: io-values -->
```cytlus
import io;

fn report() -> std.Result<Unit, io.Error> {
    let low: i8 = -128;
    io.print("answer=")?;
    io.println(42)?;
    io.print(low)?;
    io.print(" ")?;
    io.println(18446744073709551615u64)?;
    io.println()?;
    io.println(true)?;
    let x: f32 = 0.1;
    let lower: f32 = 1e-5;
    let large = 1e308;
    let infinity = large * large;
    io.println(1.5)?;
    io.println(x)?;
    io.println(1.0)?;
    io.println(lower)?;
    io.println(1e-6)?;
    io.println(1000000000000000.0)?;
    io.println(1e16)?;
    io.println(1e21)?;
    io.println(1.5e-7)?;
    io.println(0.0)?;
    io.println(-0.0)?;
    io.println(infinity)?;
    io.println(-infinity)?;
    io.println(infinity - infinity)?;
    io.eprintln("done")?;
    return io.flush();
}

fn main() -> i32 {
    return match (report()) {
        std.Result::Ok(_) => 0,
        std.Result::Err(_) => 1,
    };
}
```

終了コードは0です。標準出力は次のとおりです。行末は環境標準の改行です。

```text
answer=42
-128 18446744073709551615

true
1.5
0.1
1.0
0.00001
1e-6
1000000000000000.0
1e16
1e21
1.5e-7
0.0
-0.0
inf
-inf
NaN
```

標準エラーは次のとおりです。行末は環境標準の改行です。

```text
done
```

次の例は、`あい` のUTF-8列から先頭の1文字分を改行付きで出力し、2文字目の途中で切った範囲を渡して `InvalidUtf8` を受け取ります。不正な範囲の呼び出しは何も出力しません。

<!-- io-example: io-bytes -->
```cytlus
import io;

fn code(result: std.Result<Unit, io.Error>) -> i32 {
    return match (result) {
        std.Result::Ok(_) => 0,
        std.Result::Err(e) => match (e) {
            io.Error::InvalidUtf8() => 1,
            io.Error::Write() => 2,
            io.Error::Flush() => 3,
        },
    };
}

fn main() -> i32 {
    let text: [u8; 6] = [227, 129, 130, 227, 129, 132];
    if code(io.println_bytes(&text[0..3], io.Newline::Native())) != 0 {
        return 10;
    }
    return code(io.print_bytes(&text[3..5]));
}
```

終了コードは1です。標準出力は次のとおりです。行末は環境標準の改行です。

```text
あ
```

### 改行

改行なしの出力は、本文の後ろに何も追加しません。`println` 系で改行の形式を省略した場合と `io.Newline::Native()` を指定した場合は、生成Cの対象環境の標準の改行を1つ追加します。WindowsではCRLF、LinuxとmacOSではLFです。

`io.Newline::Lf()` と `io.Newline::CrLf()` を指定すると、標準出力でも標準エラーでも、リダイレクト先で観測できる末尾がそれぞれ `0A`、`0D 0A` になります。この指定はその呼び出しにだけ効き、他の呼び出しの既定は変わりません。プログラム全体の既定を変える手段はありません。

本文に含まれるLFやCRLFは変換しません。Windowsでも `io.print("a\nb")` の出力は `61 0A 62` です。改行付きの出力では、本文が改行で終わっていても、選んだ改行を1つ追加します。

<!-- io-example: io-newline -->
```cytlus
import io;

fn lines() -> std.Result<Unit, io.Error> {
    io.println_with("a", io.Newline::Lf())?;
    io.println_with("b", io.Newline::CrLf())?;
    io.print("c\nd")?;
    return io.println_with(io.Newline::Lf());
}

fn main() -> i32 {
    return match (lines()) {
        std.Result::Ok(_) => 0,
        std.Result::Err(_) => 1,
    };
}
```

終了コードは0です。標準出力のバイト列は次のとおりです。

```text
61 0A 62 0D 0A 63 0A 64 0A
```

### move型の値と借用

`print` や `println` に値を渡すと、通常の関数呼び出しと同じ所有権の規則が適用され、move型の値は移動します。出力後も同じ値を使うには、`io.print_ref(&item)` のように共有借用を渡します。`Copy` 境界は不要で、呼び出しが成功しても失敗しても、借用が終われば同じ変数を使えます。`println_ref` 系と `println_bytes` 系は改行の指定を省略できないので、環境標準の改行には `io.Newline::Native()` を渡します。

次の例は、`io.Print` を実装したmove型の値を借用で2回出力し、最後に値渡しで出力します。実装の書き方は[TRAITS.md](TRAITS.md#出力用トレイト-ioprint)を参照してください。

<!-- io-example: io-move-item -->
```cytlus
import io;

#[move]
struct Item { n: i32 }

impl io.Print for Item {
    fn write(item: &Self, dest: io.Stream) -> std.Result<Unit, io.Error> {
        io.write_str("Item#", dest)?;
        return io.Print::<i32>::write(&item.n, dest);
    }
}

fn show() -> std.Result<Unit, io.Error> {
    let item = Item { n: 7 };
    io.print_ref(&item)?;
    io.print(" ")?;
    io.println_ref(&item, io.Newline::Native())?;
    return io.println(item);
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
Item#7 Item#7
Item#7
```

### 失敗と出力の完了

出力操作と `flush`・`eflush` は、成功すると `Ok(())`、失敗すると `Err(e)` を返します。エラーを標準エラーへ自動で表示することはありません。

| エラー | 発生する場面 |
|---|---|
| `io.Error::InvalidUtf8()` | `&[u8]` の範囲が不正なUTF-8。本文も改行も出力しない |
| `io.Error::Write()` | 本文や改行の書き込みが失敗した、または一部しか書けなかった |
| `io.Error::Flush()` | 暗黙または明示のflushが失敗した |

書き込みが途中で失敗した場合、既に出力先へ渡った部分は取り消しません。改行付きの出力は本文が成功してから改行を書くので、本文が失敗すると改行は書きません。`io.Print` の実装が `Err` を返した場合も同じで、その失敗を呼び出し元へ返し、実装を再実行しません。

標準Resultを返す関数では、`io.print(x)?;` のように後置 `?` で失敗を伝播できます。失敗すると後続の文は実行せず、登録済みの `errdefer` と `defer` が[通常の規則](#errdefer文)どおりに動きます。次の例では、不正なバイト列で `print_bytes` が失敗し、`failed`、`cleanup` の順に後始末が動きます。

<!-- io-example: io-errors -->
```cytlus
import io;

fn emit(data: &[u8]) -> std.Result<Unit, io.Error> {
    defer io.println("cleanup");
    errdefer io.println("failed");
    io.print("body:")?;
    io.print_bytes(&data)?;
    return io.println("not reached");
}

fn main() -> i32 {
    let broken: [u8; 1] = [255];
    return match (emit(&broken)) {
        std.Result::Ok(_) => 0,
        std.Result::Err(io.Error::InvalidUtf8()) => 4,
        std.Result::Err(_) => 5,
    };
}
```

終了コードは4です。標準出力は次のとおりです。行末は環境標準の改行です。

```text
body:failed
cleanup
```

出力操作が `Ok(())` を返す時点で、本文と改行の全バイトは出力先へ渡し終えています。`flush` を呼ばずに直後の実行時検査でtrapして停止しても、成功した出力はリダイレクト先に残ります。`io.flush()` と `io.eflush()` は、それぞれの出力先の保留分を送り出すだけで、文字や改行を追加しません。

閉じたパイプへの書き込みで `SIGPIPE` が発生する環境でも、`io` は出力のためにプロセスのシグナル設定を変更しません。既定の動作ではプロセスが終了することがあります。OSやプロセスの既存の設定で `SIGPIPE` が無視されていて書き込みの失敗が返る場合は、本文や改行の書き込み中なら `Err(io.Error::Write())`、flush中なら `Err(io.Error::Flush())` を返します。Windowsでは、外部Cが使う標準ストリームの改行変換の設定も変更しません。

### 書式付きの出力

`io.printf` はCの `printf` と同じ書式で複数の値を整形し、標準出力に書きます。`io.sprintf` は同じ結果を呼び出し側のバイト列に書きます。整形にCの書式関数やヒープは使わず、OS・Cコンパイラ・C規格・最適化レベル・ロケールによらず同じバイト列を作ります。

| 関数 | 引数 | 戻り型 |
|---|---|---|
| `printf` | `format, ...` | `std.Result<Unit, io.Error>` |
| `sprintf` | `&mut buf, format, ...` | `std.Result<i64, io.SprintfError>` |

`format` は文字列リテラルに限ります。続く値の個数と型は、書式の変換指定と照合してコンパイル時に検査します。値と、`sprintf` ではバッファも含めて、実引数を左から順に1回ずつ評価し、すべての値が得られてから書き込みを始めます。評価中にtrapや `?` による早期returnが起きた場合、その呼び出しは何も書きません。

`printf` は改行を追加しません。書式中の `\n` はWindowsでもLFの1バイトです。出力先・flush・失敗の扱いは `io.print` と同じで、成功すると `Ok(())`、失敗すると `Err(io.Error::Write())` か `Err(io.Error::Flush())` を返します。既存の出力関数と交互に呼んでも、呼び出した順にそのまま連結します。標準エラーへの書式付き出力はありません。

`sprintf` のバッファは、既存の[可変スライス引数](#可変スライス引数)と同じく `&mut buf` や `&mut arr[0..n]` で渡します。結果がバッファに収まれば、先頭から結果の n バイトを書いて `Ok(n)` を返します。結果がバッファの長さとちょうど等しい場合も成功します。末尾にNULは付けず、n バイト目以降は変更しません。収まらなければ `Err(io.SprintfError::BufferTooSmall())` を返し、バッファを1バイトも変更しません。`sprintf` は標準出力にも標準エラーにも書きません。

`io.SprintfError` は `io.sprintf` の失敗の型で、列挙子は `BufferTooSmall` だけです。この型は、`io.sprintf` を呼び出すか `io.SprintfError` を書いたプログラムでだけ同梱の `io` に加わります。`io.Error` の列挙子は変わらないので、`io.Error` を網羅する既存の `match` はそのまま使えます。

要件・設計・実装計画の承認対象と日時は[io-printfの承認記録](../.kiro/specs/io-printf/workflow-delegation.md)にあります。

#### 変換指定

変換指定は `%`、フラグ（任意の順、重複可）、幅、精度、変換文字の順に書きます。

| 変換 | 受け付ける型 | 出力 |
|---|---|---|
| `d`、`i` | `i8`〜`i64` | 符号付きの10進数 |
| `u` | `u8`〜`u64` | 10進数 |
| `x`、`X` | `u8`〜`u64` | 16進数。`x` は小文字、`X` は大文字 |
| `o` | `u8`〜`u64` | 8進数 |
| `s` | `str` | 文字列の全バイト |
| `c` | `char` | 文字をUTF-8で表したバイト列（1〜4バイト）。`'\0'` は1バイトの0 |
| `f`、`F` | `f32`、`f64` | 指数を使わない10進数 |
| `e`、`E` | `f32`、`f64` | `1.500000e+00` の形。指数は符号付きの2桁以上 |
| `g`、`G` | `f32`、`f64` | C11の規則で `f` と `e` の形を選び、小数部の末尾の0と不要な小数点を除く |
| `%%` | なし | `%` を1文字書き、値を消費しない |

狭い型の値は値を変えずに受け付けます。`f32` の値は、同じ値の `f64` と同じ文字列になります。接尾辞のない整数リテラルは、`d`・`i` では `i64`、`u`・`x`・`X`・`o` では `u64` の範囲に収まれば受け付けます。接尾辞のない浮動小数点リテラルは `f64` です。

| フラグ | 意味 | 指定できない変換 |
|---|---|---|
| `-` | 左寄せにする | なし |
| `+` | 非負の値にも `+` を付ける | `u`、`x`、`X`、`o`、`s`、`c` |
| 空白 | 符号の付かない値の前に空白を置く。`+` もあれば `+` を使う | `u`、`x`、`X`、`o`、`s`、`c` |
| `#` | 代替形式にする。`%#o` は先頭を `0` に、`%#x` と `%#X` は0以外の値に `0x` か `0X` を付け、浮動小数点は常に小数点を書き、`%#g` は末尾の0を残す | `d`、`i`、`u`、`s`、`c` |
| `0` | 符号や `0x` の後を0で埋める。`-` があるとき、整数の変換に精度があるとき、NaNと無限大では空白で埋める | `s`、`c` |

幅は `0` 以外の数字で始まる10進数で、結果の最小のバイト数です。足りない分を埋め、結果が長くても切り詰めません。精度は `.` と10進数で書き、`.` だけなら0です。精度の意味は変換ごとに次のとおりです。

- **整数**: 最小の桁数です。足りない桁を0で埋めます。精度0で値が0なら数字を書きません。ただし `%#o` は `0` を書きます。
- **`f`・`e`**: 小数部の桁数です。省略すると6で、0なら小数点を書きません。
- **`g`**: 有効数字の桁数です。省略すると6で、0は1として扱います。
- **`s`**: 書く最大のバイト数です。
- **`c`**: 精度は付けられません。

幅と精度の上限はどちらも4095です。

次の書式はコンパイル時に拒否し、書式の中の該当箇所か実引数の位置を示します。

- 文字列リテラル以外の書式
- 未知の変換文字、末尾で途切れた `%`、`%p`・`%n`・`%a`・`%A`
- 長さ修飾子 `hh`・`h`・`l`・`ll`・`j`・`z`・`t`・`L`
- `*` による幅や精度
- 上の表で変換と相容れないフラグ、`%c` への精度、`%%` へのフラグ・幅・精度
- 4095を超える幅や精度
- `%%` を除く変換指定の個数と値の個数の不一致
- 変換の受け付けない型の値。符号の違う整数、`bool`、`&[u8]`、Cの整数型、参照、型仮引数の型、利用者定義型を含みます。`%c` に対応させた `char` 以外の値と、`%s` などほかの変換に対応させた `char` の値も拒否します
- 型引数の指定、呼び出し以外の形での `io.printf` と `io.sprintf` の参照

<!-- io-example: io-printf-mismatch -->
```cytlus
import io;

fn main() -> i32 {
    let count: u32 = 3;
    return match (io.printf("%d items", count)) {
        std.Result::Ok(_) => 0,
        std.Result::Err(_) => 1,
    };
}
```

```text
error: `%d` expects a signed integer, found `u32`
 --> main.cyt:5:41
  |
5 |     return match (io.printf("%d items", count)) {
  |                                         ^^^^^
```

次の例は、`%c` に `char` ではなく `u32` の値を対応させるので拒否されます。

<!-- io-example: io-printf-char-mismatch -->
```cytlus
import io;
fn main() -> i32 {
    return match (io.printf("%c", 65u32)) {
        std.Result::Ok(_) => 0,
        std.Result::Err(_) => 1,
    };
}
```

```text
error: `%c` expects a character, found `u32`
 --> main.cyt:3:35
  |
3 |     return match (io.printf("%c", 65u32)) {
  |                                   ^^^^^
```

#### Cの `printf` との違い

- **`%c`**: Cの `%c` は `int` を1バイトの文字として書きますが、Cytlusの `%c` は `char` をUTF-8で表した1〜4バイトを書きます。幅は `%s` と同じくバイト数で数え、`%2c` に `'あ'`（3バイト）を対応させても切り詰めずに全バイトを書きます。
- **`%s` の数え方**: 幅と精度はバイト数で数えます。精度で切る位置がUTF-8の文字の途中なら、その文字の手前で切ります。埋め込みNULで止まらず、NULも1バイトとして数えます。
- **NaN**: 符号ビットやペイロードによらず、符号を付けずに `nan` と書きます。大文字の変換では `NAN` です。無限大は `inf`・`-inf`、大文字の変換では `INF`・`-INF` です。
- **丸め**: 2進数の値の正確な10進値から最も近い表記を選び、ちょうど中間なら最後の桁が偶数になる方を選びます。`%.2f` で `0.125` は `0.12`、`0.375` は `0.38` です。負のゼロと、丸めてゼロになる負の値には `-` を付けます。
- **ロケール**: ロケールによらず、小数点は常に `.` です。
- **`%#g` の繰り上がり**: 丸めで桁が繰り上がって形が変わる場合もC11どおりに整形します。`%#g` で `999999.5` は `1.00000e+06` です。glibcの `1.e+06` とは違います。
- **`sprintf`**: NULを付けず、書いたバイト数を返します。容量不足は切り詰めずに `Err` で返します。

次の例は、表の行・整数・浮動小数点・文字列を整形して標準出力に書きます。行末は `io.println()` で環境標準の改行にしています。NaNは無限大同士の減算で作ります。

<!-- io-example: io-printf -->
```cytlus
import io;

fn row(name: str, count: i32, ratio: f64) -> std.Result<Unit, io.Error> {
    io.printf("%-6s|%4d|%6.2f|", name, count, ratio)?;
    return io.println();
}

fn report() -> std.Result<Unit, io.Error> {
    let large = 1e308;
    let infinity = large * large;
    row("apple", 7, 0.125)?;
    row("kiwi", -12, 2.5)?;
    io.printf("%+d %05d %x %#X %#o %u 100%%", 42, -42, 255, 255u16, 8u8, 18446744073709551615u64)?;
    io.println()?;
    io.printf("%e %.3g %g %#g %f %F %08.1f", 1.5, 0.0001234, 100000.0, 1.0, infinity - infinity, -infinity, -2.25)?;
    io.println()?;
    io.printf("[%5s][%-5s][%.4s]", "あ", "ab", "あい")?;
    return io.println();
}

fn main() -> i32 {
    return match (report()) {
        std.Result::Ok(_) => 0,
        std.Result::Err(_) => 1,
    };
}
```

終了コードは0です。標準出力は次のとおりです。行末は環境標準の改行です。

```text
apple |   7|  0.12|
kiwi  | -12|  2.50|
+42 -0042 ff 0XFF 010 18446744073709551615 100%
1.500000e+00 0.000123 100000 1.00000 nan -INF -00002.2
[  あ][ab   ][あ]
```

`[  あ]` は `あ` の3バイトに空白2つを足した5バイトです。`%.4s` は2文字目の途中で切らずに、`あ` の3バイトだけを書きます。

次の例は、12バイトのバッファに `item-000a` の9バイトを書き、8バイトのバッファでは `BufferTooSmall` を受け取ります。どちらのバッファも、書いた範囲の外は元の `.` のままです。

<!-- io-example: io-sprintf -->
```cytlus
import io;

fn label(buf: &mut [u8], id: u16) -> std.Result<i64, io.SprintfError> {
    return io.sprintf(&mut buf, "item-%04x", id);
}

fn main() -> i32 {
    let mut wide: [u8; 12] = [46, 46, 46, 46, 46, 46, 46, 46, 46, 46, 46, 46];
    let mut narrow: [u8; 8] = [46, 46, 46, 46, 46, 46, 46, 46];
    let n = match (label(&mut wide, 10)) {
        std.Result::Ok(count) => count,
        std.Result::Err(_) => -1i64,
    };
    let full = match (label(&mut narrow, 10)) {
        std.Result::Ok(_) => false,
        std.Result::Err(io.SprintfError::BufferTooSmall()) => true,
    };
    if n != 9 || !full {
        return 1;
    }
    return match (io.println_bytes(&wide, io.Newline::Native())) {
        std.Result::Ok(_) => match (io.println_bytes(&narrow, io.Newline::Native())) {
            std.Result::Ok(_) => 0,
            std.Result::Err(_) => 3,
        },
        std.Result::Err(_) => 2,
    };
}
```

終了コードは0です。標準出力は次のとおりです。行末は環境標準の改行です。

```text
item-000a...
........
```

### 読み込むモジュールとfreestanding

rootと同じディレクトリに大小文字まで一致する `io.cyt` があれば、`import io;` はそのファイルを読み込み、同梱版の関数を混ぜません。ローカルの `io.cyt` に `println` がなくても、同梱版から補いません。ローカルの `io.cyt` に `printf` や `sprintf` があっても、通常の関数として扱い、可変個の引数や書式の検査は適用しません。`import io;` を書いても出力処理に到達しないプログラムには、そのためのヘッダーや関数を生成Cに追加しません。

freestanding出力では同梱の `io` を提供しません。ローカルの `io.cyt` もなければ、通常の未解決モジュールとして診断します。

<!-- io-example: io-freestanding --freestanding -->
```cytlus
import io;

fn main() {}
```

```text
error: module file `io.cyt` was not found
 --> main.cyt:1:8
  |
1 | import io;
  |        ^^
```

標準エラーへの書式付き出力は扱いません。

### 標準入力

[整数の合計](../examples/sum.cyt)では、`read_line` が返した長さを使って、読み込んだ範囲だけを `parse_i64` に渡します。[UTF-8 のエコー](../examples/echo.cyt)では、`read` で1バイトずつ読み、1文字分がそろってから `print_bytes` に渡します。入力が文字の途中で終わると、この例は終了コード3を返します。

hosted の同梱 `io` は、呼び出し側のバッファに標準入力を読み込みます。ヒープ確保は不要です。配列全体の `&mut buf` と部分スライスの `&mut buf[start..end]` を渡せます。

| 関数 | 引数 | 戻り値 |
|---|---|---|
| `io.read` | `&mut [u8]` | `std.Result<std.Option<i64>, io.ReadError>` |
| `io.read_line` | `&mut [u8]` | `std.Result<std.Option<i64>, io.ReadError>` |
| `io.parse_i8`・`io.parse_i16`・`io.parse_i32`・`io.parse_i64` | `&[u8]` | `std.Result<T, io.ParseIntError>`（`T` は関数名の整数型） |
| `io.parse_u8`・`io.parse_u16`・`io.parse_u32`・`io.parse_u64` | `&[u8]` | `std.Result<T, io.ParseIntError>`（同上） |
| `io.parse_f32` | `&[u8]` | `std.Result<f32, io.ParseFloatError>` |
| `io.parse_f64` | `&[u8]` | `std.Result<f64, io.ParseFloatError>` |

| 読み込みの結果 | `io.read` | `io.read_line` |
|---|---|---|
| `Ok(Some(n))` | 1バイト以上、容量以下のバイトを格納 | 改行を除いた本文を格納。空行は `n == 0` |
| `Ok(None)` | 次のデータがない EOF | その行に1バイトもない EOF |
| `Err(io.ReadError::EmptyBuffer())` | 長さ0のバッファ。入力を消費しない | 同左 |
| `Err(io.ReadError::Read())` | 入出力エラー | 同左。超過行の読み捨て中のエラーも含む |
| `Err(io.ReadError::LineTooLong())` | 返さない | 本文が容量を超えた。行末まで読み捨て済み |

成功時は先頭の `n` バイトだけが書き換わり、その後ろは変わりません。NUL は追加しません。EOF ではバッファを変えず、その後の読み込みも EOF を返します。失敗時も渡した範囲の外は変えませんが、`Read` と `LineTooLong` では範囲内の内容を保証しません。`Read` では消費した入力の量も保証しません。

`read` は UTF-8 を検証せず、不正な UTF-8、NUL、CR、LF、`0x1A` もそのまま読み込みます。多バイト文字の途中で区切られることがあります。ファイルとパイプでは、Windows でも改行や `0x1A` を変換しません。Windows の対話型コンソールでは、行の先頭の Ctrl+Z を EOF として扱い、行の途中の `0x1A` はバイトとして残します。

`read_line` は LF または CRLF を消費し、本文だけを返します。LF の直前以外の CR は本文です。CR を受け取った時点では、次が LF かどうかを判定するために次のバイトを待つことがあります。入力 `\n\r\n` の結果は `Ok(Some(0))`、`Ok(Some(0))`、`Ok(None)` です。改行のない最終行も一度だけ返します。本文が容量ちょうどなら、LF・CRLF・EOF のどれで終わっても成功します。容量を超えた行は成功した断片として返さず、終端まで捨てて `LineTooLong` を返します。次は次行の先頭から読めます。読み捨て中に入出力エラーが起きれば `Read` を返します。`read` と `read_line` は、交互に使っても未読の位置を共有します。

同梱 `io` の出力が成功した後は、その出力を出力先へ渡し終えてから入力を待ちます。外部 C の `stdin`（`fread`・`getchar` など）との混用は範囲外です。

#### 整数への変換

整数の `parse_*` は指定範囲全体を10進整数として解析し、入力を変更しません。前後の ASCII 空白（`0x20` と `0x09`〜`0x0D`）を除き、省略可能な符号1個と1桁以上の ASCII 数字を受け付けます。`+` は全型、`-` は符号付き型だけで使えます。先頭の0の個数は問いません。

| 結果 | 意味 |
|---|---|
| `Ok(value)` | 書式が正しく、変換先の範囲内 |
| `Err(io.ParseIntError::Invalid())` | 書式の誤り。符号なし型の `-0`・`-1` も含む |
| `Err(io.ParseIntError::OutOfRange())` | 範囲全体の書式は正しいが、変換先の範囲外 |

空・空白だけ・符号だけの入力、`1 2`、`- 5`、`12x`、`0x10`、`1_000`、`1,000`、`+-1`、全角数字、埋め込み NUL は `Invalid` です。長い数字列でも余分な文字があれば `Invalid` を優先します。範囲外はトラップ・切り詰め・折り返しを起こさず `OutOfRange` を返します。`i64` の最小値 `-9223372036854775808` と `u64` の最大値 `18446744073709551615` も正確に変換できます。

#### 浮動小数点数への変換

`io.parse_f32(text: &[u8]) -> std.Result<f32, io.ParseFloatError>` と `io.parse_f64(text: &[u8]) -> std.Result<f64, io.ParseFloatError>` は、指定したバイト範囲だけを binary32・binary64 に変換します。`&buf[0..n]` や `&s.bytes` を渡せます。末尾の NUL は不要で、入力を変更せず、標準入出力も行いません。同梱 `io` は hosted 限定で、freestanding では使えません。

前後の ASCII 空白（`0x09`〜`0x0D` と `0x20`）を除き、残った全体をロケールに依存せず判定します。10進表記は次の規則です。

- 先頭に符号 `+` または `-` を1つ付けられます。
- 仮数は1桁以上の ASCII 数字で、小数点 `.` を先頭・途中・末尾のどこかに1個入れても構いません。先頭のゼロも使えます。
- 続けて `e` または `E`、省略可能な符号、1桁以上の ASCII 数字からなる指数を付けられます。

`+12`、`-.5`、`1.`、`01.25e-2`、`1E+3` は有効です。特殊値は大文字小文字を含めて `NaN`、`inf`、`-inf` だけを受け付け、それぞれ非数、正の無限大、負の無限大を `Ok` で返します。

全桁と指数が表す正確な値から、変換先の型へ直接、最近接・偶数丸めします。中点では最下位ビットが偶数の側を選び、桁数や指数の長さだけでは失敗しません。非正規化数も成功で、例えば `1e-45` は `f32` の最小正数になります。仮数がすべてゼロなら指数にかかわらず符号付きゼロとなり、`-0e9999` も負のゼロです。

| 結果 | 意味 |
|---|---|
| `Ok(value)` | 特殊値、明示的なゼロ、または丸めた結果がゼロ以外の有限値 |
| `Err(io.ParseFloatError::Invalid())` | 範囲全体が書式に一致しない |
| `Err(io.ParseFloatError::OutOfRange())` | 書式は正しいが、非ゼロの10進数がゼロまたは無限大に丸まる |

失敗はトラップを起こしません。空入力、空白だけ、`.`、`1e+`、`1 2`、`1,5`、`1_0`、`0x1p0`、全角数字、埋め込み NUL、`nan`、`+inf` は `Invalid` です。書式の誤りを範囲外より優先するので、`1e9999x` も `Invalid` になります。`1e40` と `-1e-50` は `f32` では範囲外ですが、`f64` では成功します。整数変換と違い、小数点・指数・特殊値を受け付け、浮動小数点型の精度に丸めます。ソース中の数値リテラルの規則は変わりません。

次の例は各行を `f64` に変換して2倍し、出力します。読み込みが返した長さだけを渡すので、バッファの残りは解析しません。空行は `Invalid`、EOF はループの終了です。

<!-- io-example: io-parse-float-line -->
```cytlus
import io;

fn main() -> i32 {
    let mut buf: [u8; 8] = [0, 0, 0, 0, 0, 0, 0, 0];
    while (true) {
        let std.Result::Ok(line) = io.read_line(&mut buf) else { return 1; };
        let std.Option::Some(n) = line else { break; };
        let std.Result::Ok(value) = io.parse_f64(&buf[0..n]) else { return 2; };
        let std.Result::Ok(_) = io.println(value * 2.0) else { return 3; };
    }
    return 0;
}
```

終了コードは0です。標準入力のバイト列は次のとおりです。

```text
31 2e 35 0a 2d 2e 35
```

標準出力は次のとおりです。行末は環境標準の改行です。

```text
3.0
-1.0
```

文字列からの変換にも同じ関数を使えます。次の例は2種類の失敗を区別し、失敗後も処理を続けます。

<!-- io-example: io-parse-float-errors -->
```cytlus
import io;

fn report(text: str) -> i32 {
    return match (io.parse_f32(&text.bytes)) {
        std.Result::Ok(_) => 1,
        std.Result::Err(error) => match (error) {
            io.ParseFloatError::Invalid() => match (io.println("invalid")) {
                std.Result::Ok(_) => 0,
                std.Result::Err(_) => 2,
            },
            io.ParseFloatError::OutOfRange() => match (io.println("out of range")) {
                std.Result::Ok(_) => 0,
                std.Result::Err(_) => 2,
            },
        },
    };
}

fn main() -> i32 {
    let first = report("1e9999x");
    if first != 0 { return first; }
    return report("1e40");
}
```

終了コードは0です。標準出力は次のとおりです。行末は環境標準の改行です。

```text
invalid
out of range
```

`io.print` が出力した表記は元と同じ型で読み戻せます。有限値はゼロの符号も含めて同じビット列、無限大は同じ符号、非数は非数になります。非数の符号やペイロードの復元は保証しません。次の例の入力は `io.print` が `f32` の負のゼロを出力した表記 `-0.0` です。読み戻した値を再び出力し、ゼロの符号も確認します。

<!-- io-example: io-parse-float-readback -->
```cytlus
import io;

fn main() -> i32 {
    let text = "-0.0";
    let std.Result::Ok(value) = io.parse_f32(&text.bytes) else { return 1; };
    return match (io.print(value)) {
        std.Result::Ok(_) => 0,
        std.Result::Err(_) => 2,
    };
}
```

終了コードは0です。標準出力のバイト列は次のとおりです。

```text
2d 30 2e 30
```

#### echo

次の例は UTF-8 の文字を最大4バイトのバッファに1バイトずつ集め、文字が揃ったところで出力します。`print_bytes` は UTF-8 を検証するため、不完全な末尾は次の読み込みに持ち越します。不正な UTF-8 の出力は終了コード2、不完全な末尾は3で失敗します。空入力は何も出力せず成功します。

<!-- io-example: io-input-echo -->
```cytlus
import io;

fn main() -> i32 {
    let mut buf: [u8; 4] = [0, 0, 0, 0];
    let mut n: i64 = 0;
    while (true) {
        let std.Result::Ok(next) = io.read(&mut buf[n..n + 1]) else { return 1; };
        let std.Option::Some(count) = next else { break; };
        n = n + count;
        let first = buf[0];
        if (first >= 240 && n < 4) || (first >= 224 && n < 3) || (first >= 192 && n < 2) {
            continue;
        }
        let std.Result::Ok(_) = io.print_bytes(&buf[0..n]) else { return 2; };
        n = 0;
    }
    if n != 0 { return 3; }
    return 0;
}
```

終了コードは0です。標準入力のバイト列は次のとおりです。

```text
e3 81 82 0d 0a 62 00 63 0a
```

標準出力のバイト列は次のとおりです。

```text
e3 81 82 0d 0a 62 00 63 0a
```

入力と出力はどちらも `あ\r\nb\0c\n` です。

#### 各行の合計

8バイト以下の各行を `i64` に変換し、合計を出力します。空行は整数の書式エラーです。この例では合計が `i64` の範囲内に収まる入力を使います。

<!-- io-example: io-input-sum -->
```cytlus
import io;

fn main() -> i32 {
    let mut buf: [u8; 8] = [0, 0, 0, 0, 0, 0, 0, 0];
    let mut total: i64 = 0;
    while (true) {
        let std.Result::Ok(line) = io.read_line(&mut buf) else { return 1; };
        let std.Option::Some(n) = line else { break; };
        let std.Result::Ok(x) = io.parse_i64(&buf[0..n]) else { return 2; };
        total = total + x;
    }
    return match (io.print(total)) {
        std.Result::Ok(_) => 0,
        std.Result::Err(_) => 3,
    };
}
```

終了コードは0です。標準入力のバイト列は次のとおりです。

```text
31 30 0d 0a 20 2d 33 20 0a 35
```

標準出力のバイト列は次のとおりです。

```text
31 32
```

入力は `10\r\n -3 \n5`、出力は `12` です。改行のない最終行の5も加算します。

#### 入力と出力のエラーをつなぐ

読み込み・解析・出力はそれぞれ別のエラー型を返します。同じエラー型の関数では `?` で伝播できます。異なる型をつなぐ場合は、次のように `match` で自分のエラー型へ変換します。空行を渡したこの実行では、整数の書式エラーを `AppError::Parse` に変換して表示します。

<!-- io-example: io-input-errors -->
```cytlus
import io;

enum AppError { Read, Parse, Write }

fn report() -> std.Result<Unit, AppError> {
    let mut buf: [u8; 8] = [0, 0, 0, 0, 0, 0, 0, 0];
    let read = match (io.read_line(&mut buf)) {
        std.Result::Ok(value) => std.Result::<std.Option<i64>, AppError>::Ok(value),
        std.Result::Err(_) => std.Result::<std.Option<i64>, AppError>::Err(AppError::Read()),
    };
    let std.Option::Some(n) = read? else { return std.Result::<Unit, AppError>::Ok(()); };
    let parsed = match (io.parse_i64(&buf[0..n])) {
        std.Result::Ok(value) => std.Result::<i64, AppError>::Ok(value),
        std.Result::Err(_) => std.Result::<i64, AppError>::Err(AppError::Parse()),
    };
    let value = parsed?;
    return match (io.print(value)) {
        std.Result::Ok(_) => std.Result::<Unit, AppError>::Ok(()),
        std.Result::Err(_) => std.Result::<Unit, AppError>::Err(AppError::Write()),
    };
}

fn main() -> i32 {
    return match (report()) {
        std.Result::Ok(_) => 0,
        std.Result::Err(error) => match (error) {
            AppError::Read() => 1,
            AppError::Parse() => match (io.print("parse error")) {
                std.Result::Ok(_) => 2,
                std.Result::Err(_) => 3,
            },
            AppError::Write() => 3,
        },
    };
}
```

終了コードは2です。標準入力のバイト列は次のとおりです。

```text
0a
```

標準出力のバイト列は次のとおりです。

```text
70 61 72 73 65 20 65 72 72 6f 72
```

## モジュール

Cytlusでは、1つのソースファイルが1つのモジュールに対応します。プログラムを複数のファイルに分割し、`import`と`pub`を用いてファイル間で関数や構造体を公開・参照できます。

### モジュールの読み込みと配置

- **ファイルの先頭に記述**: 別のモジュールを読み込むには、ファイルの先頭（他のすべてのトップレベル宣言より前）に `import モジュール名;` と記述します。
- **同一ディレクトリ探索と完全一致**: rootと同じディレクトリで、大小文字まで完全一致する `<モジュール名>.cyt` を読み込みます。探索や読込の失敗は診断します。`std`は予約された[同梱モジュール](#標準optionとresult)で、importせずに使え、ローカルの`std.cyt`は置けません。相対パスやサブディレクトリ指定は未対応です。
- **同梱モジュール**: `bytes`（[検索](#バイト列の検索)と[初期化](#バイト列の初期化)）、`io`（[入出力](#標準出力と標準エラーへの出力)、hostedだけ）、`alloc`（[メモリの確保](STD.md#メモリの確保)）は、`import`を書いたファイルで使えます。どの名前も予約語ではありません。同じ名前のローカルファイルがあれば、そのファイルだけを使います。
- **予約語**: `import` はCytlusのキーワード（予約語）であり、識別子としては使用できません。

### 公開 (`pub`) と修飾参照

- **公開宣言**: 関数、struct、enumの宣言の直前に `pub` を付けると、importしたモジュールから参照できます。`pub fn`、`pub struct`、`pub enum`を使います。
- **属性との並び順**: 属性（`#[export]` や `#[repr(C)]` など）を併用する場合は、必ず属性を `pub` の前に記述します（例: `#[export] pub fn`, `#[repr(C)] pub struct`）。`pub` を属性の前に書くことや、`extern "C"` 宣言に `pub` を書くことは構文エラーです。
- **修飾参照**: インポートしたモジュールの公開項目は、`モジュール名.項目名` の修飾名で参照します。
  - **関数呼び出し**: `geometry.sum_coords(p)` のように呼び出します。
  - **型注釈**: `let p: geometry.Point = ...;` や関数の仮引数・戻り値型として使用します。
  - **構造体リテラル**: `geometry.Point { x: 10, y: 32 }` のように初期化します。
- **同一モジュール内での参照**: 自モジュール内で宣言された関数や構造体は、`pub` の有無にかかわらず修飾なしの名前で参照できます。`pub`はCytlusのmodule間の公開範囲で、Cへの公開には`#[export]`が要ります。

### 規則と制約

1. **循環インポートの禁止**: モジュール間の循環依存（直接・間接を問わず、自分自身やrootへの循環を含む）は禁止されています。相互再帰が必要な関数は、同一モジュール内にまとめて定義してください。
2. **再エクスポートの禁止**: インポートしたモジュールをさらに外部へ再公開（re-export）することはできません。モジュール `A` が `B` をインポートしていても、`A` をインポートした側から `B` の項目を直接参照することはできず、参照するには利用側でも `import B;` を記述する必要があります。
3. **`main` 関数を定義できるのはrootファイルだけです。** hostedでは[起動関数の署名と終了値の規則](#hostedの起動関数)が適用されます。rootに `main` がないライブラリもコンパイルできます。`#[export]`関数がなければ、関数は出力されません。
4. **モジュール名のシャドウイング禁止**: ファイル内でインポートしたモジュールの名前は、そのファイル内のトップレベル宣言・仮引数・ローカル変数によってシャドウイング（同名による隠蔽）できません。
5. **同名の外部関数**を複数のモジュールで `extern "C" fn` として宣言するときは、未使用でも引数型と戻り値型を一致させる必要があります。非rootモジュールだけで宣言した外部関数は、生成Cに残る関数から呼ばれればプロトタイプを1つ出力し、呼ばれなければ省きます。
6. **固定名の一意性**: `#[export]` を付与した関数名や `#[repr(C)]` 構造体の型名などの固定名は、プログラム全体（全モジュール）で一意でなければなりません。異なるモジュール間で同一の固定名が存在する場合や、Cの有意文字数（31文字）内で衝突する場合はエラーになります。
7. **互換性**: `import` を含まない単一ファイルのプログラムでも、関数の出力は[保持の起点](#生成cに含まれる宣言)に従います。出力しない関数だけが必要としていた標準ヘッダーとの名前の衝突は報告されなくなり、それが唯一の誤りならコンパイルが通ります。それ以外の受理条件と診断は変わりません。移行は[内部リンケージへの移行](#内部リンケージへの移行)を参照してください。

### 生成Cに含まれる宣言

関数は、保持の起点から呼び出しをたどって到達できるものだけを生成Cに出力します。起点は次の2つです。`import`の有無やrootかどうかは関係ありません。

- `#[export]`関数（呼ばれていなくても出力します）
- 公開の`main`（rootのトップレベルの`main`。freestandingでも起点です）

`impl`の関数と汎用関数は、起点から到達する具体化だけを一度ずつ出力します。

- **到達しない関数**: 起点から到達しない関数は、rootのものでも、`pub`でも、`import`のない単一ファイルの入力でも出力されません。到達しない自己再帰や相互再帰も同じです。`#[callback]`として渡すだけの関数は、渡す側が保持されていれば到達できます。
- **公開関数がない入力**: どのmoduleにも`#[export]`関数も公開の`main`もない入力では、関数が出力されません。
- **定数の評価だけで使う関数**: `const`の初期値や配列長など、コンパイル時の評価だけで呼ばれる関数は出力されません。値は評価結果として生成Cに入ります。[名前付き定数とコンパイル時関数](#名前付き定数とコンパイル時関数)
- **型**: rootのトップレベルで定義した型引数のない構造体と列挙型は、未使用でも出力されます。型引数がある型は、必要な具体化だけを出力します。非rootのmoduleの型は、出力する関数の仮引数・戻り値・ローカル変数・式の型、出力する外部関数の仮引数と戻り値の型、rootの構造体のfieldの型と、それらに含まれる構造体や配列型だけが出力されます（呼び出しが実際に実行されるかどうかは問いません）。
- **ヘルパー関数と停止の入口**: 検査用ヘルパー関数や停止の入口（freestandingのtrap handler宣言を含む）は、出力する関数が使う分だけ出力されます。
- **外部関数のprototype**: 同じ固定名と同じsignatureの`extern "C"`宣言の群は、その群にrootのmoduleの宣言が含まれるか、出力する関数が群のいずれかの宣言を呼ぶ場合に、prototypeを1つだけ出力します。宣言の名前・型・リンケージは変わりません。
- **使わない外部関数のリンク**: 保持する関数が呼ばない外部関数の実装は、リンク時に用意する必要がありません（未解決シンボルを生じません）。freestandingで検査が使われない入力では、`cytlus_trap_handler`の定義も要りません。
- **使われる外部関数のリンク**: 保持する関数が呼ぶ外部関数の実装は、従来どおりリンクに必要です。
- **出力しない宣言の検査**: 生成Cへ出力しない宣言であっても、構文や型の誤りは報告されます。
- **名前の割当てと一意性検査**: 出力しない宣言の名前も、C名の割当て（予約名の回避）および固定名（`#[export]`名や`#[repr(C)]`構造体名）の一意性の検査に含まれます。

### リンケージ

別のC翻訳単位から外部名で直接参照できるCytlusの関数は、`#[export]`関数と公開の`main`だけです。ほかの関数は内部リンケージ（`static`）で出力されるので、別のCファイルに同じ名前の関数があってもリンクは失敗しません。

- `pub`はCytlusのmodule間の公開範囲です。`pub fn`でも、`#[export]`がなければCからは参照できません。
- `#[callback]`関数は`static`で出力されても、外部C関数へ渡せば、C側から関数ポインターで呼べます。
- `#[export]`関数は固定名の外部リンケージです。hostedの`main`は、Cの`main`として外部リンケージで出力されます。
- freestandingの`main`は、宣言どおりの仮引数と戻り値の型を持つ外部リンケージの関数です。
- 外部関数のprototypeは、従来どおりの名前・型・リンケージで出力されます。

使わない関数への警告、DLL visibility、`#[export]`以外に出力を強制する属性は提供しません。

### 内部リンケージへの移行

以前の版では、`#[export]`のない関数も外部リンケージで出力され、別のC翻訳単位から呼べました。また、rootの関数と`#[export]`関数は呼ばれなくても出力されました。次の変更があります。

- 以前は別のCファイルから外部名で直接呼べていた`#[export]`のない関数は、リンクできなくなります。
- 使わない関数は、`import`のない単一ファイルの入力でも出力されなくなります。

移行の手順です。

1. Cから呼ぶ関数に`#[export]`を付けます。
2. `#[export]`の型の制約に収まらない関数は、制約に収まる`#[export]`関数で包みます。
3. `--emit-header`で生成したheaderと、C側の宣言を更新します。

#### 未使用コードと外部関数の除外例

使われている関数と使われていない関数を含むライブラリモジュールと、それを利用するrootモジュールの例です。使われない関数は外部C関数（`unused_c_calc`）を呼び出していますが、生成Cには出力されないため、リンク時にその外部C関数の実装を用意する必要はありません。

**`mylib.cyt`**:
```cytlus
extern "C" fn unused_c_calc(x: i32) -> i32;

pub fn used_fn(x: i32) -> i32 {
    return x + 1;
}

pub fn unused_fn(x: i32) -> i32 {
    return unused_c_calc(x);
}
```

**`main.cyt`**:
```cytlus
import mylib;

fn main() -> i32 {
    let result = mylib.used_fn(41);
    if (result == 42) {
        return 0;
    }
    return 1;
}
```

**コンパイルとリンクコマンド**:
```bash
# rootファイルを指定してCコードを生成（unused_fnとunused_c_calcは出力されない）
cytlusc main.cyt > out.c

# unused_c_calcの実装を与えずにリンク・実行可能
gcc -std=c11 -Wall -Wextra -Werror out.c -o prog
./prog
```

### 対象外事項 (Non-Goals)

本仕様のモジュール機能は、以下の機能を含みません：
- **分割コンパイル (separate compilation)**: 各モジュールを個別に `.o` などへコンパイルするのではなく、rootからインポートをたどって全モジュールを読み込み、1つの標準C translation unit（単一のCファイル）としてまとめて出力します。
- **通常関数名の値化とC関数ポインタ**: 通常の関数名の一般の値化とCの関数ポインタとの相互変換は未提供です。[Cコールバック](#cコールバック)では、外部C関数の対応する仮引数へ`#[callback]`付きの関数名を渡せます。[無名関数](#呼び出し中に使う無名関数)は、通常のCytlus関数へ同期的に渡せます。
- **`#[export]`以外の保持を指定する属性**: 出力を強制する属性は`#[export]`のみであり、その他の保持指定属性は提供しません。
- **使わない宣言への警告**: 使用されていない関数・構造体・`import`に対する警告や診断は行いません。
- **DLL visibility**: 公開範囲はC言語のリンケージ（外部か内部か）だけで、DLLの可視性指定は提供しません。
- **ネストしたディレクトリ / パッケージ / 検索パス**: サブディレクトリの探索やパッケージ管理、環境変数等によるライブラリ検索パスは提供しません。
- **`use`構文 / エイリアス / globインポート**: `use` キーワードや別名の定義、ワイルドカード（glob）によるインポートは未サポートです。

### 利用例

同じディレクトリに `geometry.cyt` と `main.cyt` を配置します。

**`geometry.cyt`**:
```cytlus
pub struct Point {
    x: i32,
    y: i32,
}

pub fn make_point(x: i32, y: i32) -> Point {
    return Point { x: x, y: y };
}

pub fn sum_coords(p: Point) -> i32 {
    return p.x + p.y;
}
```

**`main.cyt`**:
```cytlus
import geometry;

fn print_and_calc(p: geometry.Point) -> i32 {
    return geometry.sum_coords(p);
}

fn main() -> i32 {
    let p: geometry.Point = geometry.Point { x: 10, y: 32 };
    let q: geometry.Point = geometry.make_point(1, 2);
    let total = print_and_calc(p) + geometry.sum_coords(q);
    if (total == 45) {
        return 0;
    }
    return 1;
}
```

**コンパイルと実行コマンド**:
```bash
# rootファイルを指定してCコードを生成（依存する全モジュールを自動読み込み）
cytlusc main.cyt > output.c

# 生成されたCコードをコンパイルして実行
gcc -std=c11 output.c -o program
./program
```

## 式と文

### 式 (Expression)

式には次の形があります：
- リテラル: `42`, `3.14`, `true`, `"text"`
- 識別子: `x`, `my_var`
- 算術式: `a + b`, `x * y`
- 比較式: `a == b`, `x < 10`
- 関数呼び出し: `add(1, 2)`
- `?` による早期返却（標準Resultの `Err`、標準Optionの `None()`）。例は `read_count()?`
- 構造体リテラル: `Point { x: 1, y: 2 }`
- メンバアクセス: `p.x`
- 配列リテラル: `[1, 2, 3]`
- 配列アクセス: `arr[0]`
- 代入: `x = 1`, `p.x = 2`, `arr[0] = 3`
- 値を選ぶ式: `if cond { 1 } else { 2 }`

### 値を返す `if`

条件が真なら最初の枝、偽なら `else` の枝を評価し、その式の値を使います。値を返す `if` には最後の `else` が必要です。

<!-- value-if-example: price -->
```cytlus
fn price(rush: bool) -> i32 {
    return if rush { 120 } else { 80 };
}
fn main() -> i32 { return price(true); }
```

枝の中で途中の値に名前を付けるには、`let 名前 = 初期値 in 式` を使います。次の例では、最初の `base + 20` は引数の `base` を読み、`in` の後は新しい `base` を使います。`fee(true, 80)` は110、`fee(false, 80)` は80を返します。

<!-- value-if-example: fee -->
```cytlus
fn fee(rush: bool, base: i32) -> i32 {
    return if rush {
        let base = base + 20 in
        let tax = base / 10 in
        base + tax
    } else { base };
}
fn main() -> i32 { return fee(true, 80); }
```

**文列**　各枝には式を1つ書きます。次の例は `note()` の後のセミコロンで診断されます。

<!-- value-if-example: statements -->
```cytlus
fn note() {}
fn main() -> i32 { return if true { note(); 12 } else { 8 }; }
```

**型**　両枝には同じ型が必要です。次の例では変数に型注釈がないため、偽の枝の `2` が `i32` に決まり、真の枝の `u8` と一致しません。`let n: u8 = …` と書くと両枝に期待型が伝わります。

<!-- value-if-example: types -->
```cytlus
fn main() -> i32 { let n = if true { 1u8 } else { 2 }; return 0; }
```

**名前の有効範囲**　次の `count` は真の枝の `in` の後でのみ使えます。条件が定数でも、偽の枝の `count` は未定義として診断されます。

<!-- value-if-example: scope -->
```cytlus
fn main() -> i32 { return if true { let count = 4 in count } else { count }; }
```

掲載例を検証するには、リポジトリ直下で `cargo build` の後、`python -B tests/value_if_expressions/run.py target/debug/cytlusc.exe` を実行してください。料金の例は両プロファイルでGCC・Clangを使って実行し、拒否例は診断の位置を照合します。

### 文 (Statement)

文は動作を実行します：
- `let`文: `let x: i32 = 10;`、`let mut y: i32 = 0;`
- `return`文: `return x;`
- `while`文: `while (cond) { ... }`
- `for`文: `for (let mut i = 0; i < 10; i = i + 1) { ... }`（各節は省略可能）
- for-each文: `for i in 0..6 step 2 { ... }`、`for i in 1..=5 step 2 { ... }`、`for item in items { ... }`
- 反復の制御には `break;`（ループを抜ける）と `continue;`（次の反復に進む）を使います。
- `defer`文: `defer cleanup();`、`defer { ... }`
- 式文: `add(1, 2);`

## 演算子の優先順位

高い順：

| 順位 | 演算子 |
| --- | --- |
| 1 | 関数呼び出し `()`、メンバアクセス `.`、配列アクセス `[]`、標準Result・Optionの後置演算子 `?` |
| 2 | 前置 `-`、`!`、`~` |
| 3 | 明示変換 `as` |
| 4 | `*`、`/`、`%` |
| 5 | `+`、`-` |
| 6 | `<<`、`>>` |
| 7 | `&` |
| 8 | `^` |
| 9 | `\|` |
| 10 | `<`、`<=`、`>`、`>=` |
| 11 | `==`、`!=` |
| 12 | `&&` |
| 13 | `\|\|` |
| 14 | 代入 `=` |

複合代入 `op=` の左辺は、表の `op` の順位で決まります。右辺には式全体を取るので、`x *= 1 + 2` は `x *= (1 + 2)` と読みます。`a == x += 1` は `a == (x += 1)` と解析され、複合代入が値を生成しないため、比較の右辺には使えません。

ビット演算子 `&`、`|`、`^` は左結合であり、整数どうし（両辺が同じ整数型）にのみ適用できる。
`&&`・`||` と異なり短絡しない（両オペランドを必ず評価する）。順位はshiftより弱く比較より強いため、
`x & 1 == 0` は `(x & 1) == 0` と読む。

## サンプルプログラム

### 基本的な関数

```cytlus
fn factorial(n: i32) -> i32 {
    if (n <= 1) {
        return 1;
    } else {
        return n * factorial(n - 1);
    }
}

fn main() -> i32 {
    let result = factorial(5);
    return result;
}
```

### 構造体の使用

```cytlus
struct Point {
    x: i32,
    y: i32,
}

fn distance_squared(p: Point) -> i32 {
    return p.x * p.x + p.y * p.y;
}

fn main() -> i32 {
    let p = Point { x: 3, y: 4 };
    let dist = distance_squared(p);
    return dist; // 25
}
```

### 配列の使用

```cytlus
fn main() -> i32 {
    let mut arr: [i32; 5] = [10, 20, 30, 40, 50];
    let first = arr[0];
    arr[0] = 100;
    return arr[0]; // 100
}
```

## 既知の制限事項

### 未実装の機能

1. **文字列の操作**
   - `str`の連結・内容の変更は未サポート。部分文字列は[借用文字列](#借用文字列)として読み取れる

2. **配列同士の比較、mutable parameter、保存できる参照**
   - 配列同士の比較は未サポート
   - 仮引数の`mut`は未サポート
   - 参照は通常の関数・汎用関数の引数と、外部C関数と`#[export]`関数の固定幅整数・Cの整数型・`#[repr(C)]` struct・不透明型の引数に使える。参照の変数・field・戻り値は未提供

### 今後の予定

- Phase 3: 外部Cとの生ポインター、固定幅整数・Cの整数型・`#[repr(C)]` struct・不透明型以外の参照の境界。外部C関数呼び出し、不透明なCハンドル、export、freestanding出力、モジュールと到達可能性解析は実装済み
- Phase 4: [標準OptionとResult](#標準optionとresult)は実装済み。[固定長配列の読み取り専用スライス引数](#読み取り専用スライス引数)は実装済み。[確保したバイト列](#確保したバイト列)は実装済み。[所有文字列](#所有文字列)は実装済み。[所有配列](#所有配列)は実装済み。move型とdeferの保護・消費規則は実装・feature全体のローカル検証を完了し、正式承認は保留中
- Phase 5: 単相enumと限定的matchは2026-11-22にmainへ統合済み。一般のpatternは実装・ローカル検証済み。正式承認とreleaseは保留中
- Phase 6: トレイト、型引数付きstruct/enum、境界付き汎用関数、型の `impl`、メソッド呼び出しと型の関数のパス呼び出しは実装済み。[トレイトの利用ガイド](TRAITS.md)、[汎用関数の検証状況](../.kiro/specs/generic-functions/verification/task-9.md)

## C言語への変換例

### Cytlusコード

```cytlus
struct Point {
    x: i32,
    y: i32,
}

fn main() -> i32 {
    let p = Point { x: 1, y: 2 };
    return p.x;
}
```

### 生成されるCコード

不変のローカル変数 `p` は、Cでは `const Point` 型になります。以下は基本型の定義を一部省略した出力です。

```c
#include <stdint.h>
#include <stdio.h>
#include <stdbool.h>
#include <stdlib.h>
#include <limits.h>

// Basic Type Definitions
typedef int32_t i32;
// ... (他の型定義)

// Struct Definitions
typedef struct Point {
    i32 x;
    i32 y;
} Point;

// Function Prototypes
static i32 cytlus_entry_body(void);

static i32 cytlus_entry_body(void) {
    const Point p = (Point){ .x = 1, .y = 2 };
    return p.x;
}

int main(void) {
    i32 cytlus_entry_result = cytlus_entry_body();
#if INT_MIN > INT32_MIN
    if (cytlus_entry_result < INT_MIN) { return EXIT_FAILURE; }
#endif
#if INT_MAX < INT32_MAX
    if (cytlus_entry_result > INT_MAX) { return EXIT_FAILURE; }
#endif
    return (int)cytlus_entry_result;
}
```
