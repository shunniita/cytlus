# Requirements Document

## Project Description (Input)

### 誰の問題か

Cytlusで汎用関数を書く利用者。

### 現状

汎用関数の本体では、型仮引数 `T` の値を束縛・代入・引数渡し・返却にしか使えない。`T` に対する算術、比較、利用者定義の操作は宣言時に拒否される（[汎用関数](../../../docs/GENERIC_FUNCTIONS.md#本体で使える操作)）。`T` に依存する処理を書くには、具体型ごとに関数を複製するしかない。

### 何を変えるか

トレイトを宣言し、具体型ごとに実装し、汎用関数の型仮引数に境界として付けられるようにする。境界が保証する関数だけを本体から呼べる。呼び出しは単相化で具体型の実装へ静的に解決する。function pointerによる動的dispatchは採らない（roadmap Approval Record、2026-08-22）。新しい予約語は作らない（[generic-named-types](../generic-named-types/requirements.md) 要件7.5）。トレイトを使わない既存プログラムの受理・診断・生成Cは維持する。

## Introduction

次の例の終了値は42である。

```cytlus
trait Score {
    fn score(value: Self) -> i32;
}

struct Point { x: i32, y: i32 }

impl Score for Point {
    fn score(value: Point) -> i32 { return value.x + value.y; }
}

impl Score for i32 {
    fn score(value: i32) -> i32 { return value * 2; }
}

fn total<T: Score>(a: T, b: T) -> i32 {
    return Score::<T>::score(a) + Score::<T>::score(b);
}

fn main() -> i32 {
    let p = total::<Point>(Point { x: 10, y: 7 }, Point { x: 2, y: 3 });
    return p + total::<i32>(8, 2);
}
```

`total::<Point>` の本体の `Score::<T>::score(a)` は `Point` の実装を呼び、(10 + 7) + (2 + 3) = 22 を返す。`total::<i32>` では `i32` の実装を呼び、16 + 4 = 20 を返す。トレイト関数の呼び出しは、汎用関数の呼び出しと同じく実装する型を `::<型>` で明示する。

## Boundary Context

- **In scope**: トップレベルのトレイト宣言（関数の署名だけを持つ）、トップレベルの `impl トレイト for 具体型`、汎用関数の型仮引数への境界 `T: A` と `T: A + B`、`トレイト::<型>::関数(引数)` によるパス呼び出し、モジュールをまたぐトレイトと実装の利用、宣言時と具体化時の境界検査。
- **Out of scope**: メソッド構文 `x.f()`、`Copy`・`Eq`・算術などの組み込み境界、既定の関数本体、関連型・関連定数、型仮引数を持つトレイト、型仮引数を持つトレイト関数、型仮引数を持つ `impl`（`impl<T> A for Box<T>`）、型を指定しない `impl Box<i32> { }`、`where` 節、型引数付きstruct/enumの型仮引数への境界、トレイトオブジェクトと動的dispatch、トレイト関数の型引数の推論・省略、トレイトの継承、タプル型への `impl`。
- **Adjacent expectations**: 汎用関数の単相化・具体化・再入検査は [generic-functions](../generic-functions/requirements.md) の規則を使う。copy/move、参照仮引数、モジュールの公開範囲、到達可能性、生成Cの名前の安全性は既存仕様に従う。[generic-named-types](../generic-named-types/requirements.md) 要件7.5のうち「関数の型仮引数へのtrait/boundsを診断する」部分は本featureで置き換える。型引数付きstruct/enumへの境界と特殊化の拒否、新しい予約語を作らない規則は維持する。

## Requirements

### Requirement 1: トレイトの宣言

**Objective:** 利用者として、型が備えるべき関数の組をトレイトとして名前を付けて宣言したい。

#### Acceptance Criteria

1. The compiler shall accept a top-level declaration `trait NAME { SIGNATURE; ... }` and `pub trait NAME { ... }`, where each SIGNATURE has the form of a function header `fn f(PARAMS) -> TYPE` or `fn f(PARAMS)` without a body, and the body may contain zero signatures.
2. Within a trait signature, the compiler shall accept `Self`, `&Self` and `&mut Self` as parameter types and `Self` as the return type, where `Self` denotes the implementing type. If any other type containing `Self` (for example `[Self; 2]`, `Box<Self>` or `std.Option<Self>`) appears in a signature, the compiler shall report one diagnostic at that type.
3. If a trait name collides with another top-level type, function or trait name in the same module, the compiler shall report the existing duplicate-declaration diagnostic for that name.
4. If two signatures in one trait have the same function name, the compiler shall report one diagnostic at the second one; a signature with two parameters of the same name shall get the existing duplicate-parameter diagnostic.
5. If a signature has a body, type parameters or an attribute, the trait has a type parameter list, or the trait body contains an item other than a function signature, the compiler shall report one diagnostic at that item and continue with the next item.
6. The compiler shall recognize `trait` as a keyword only at the start of a top-level declaration or directly after `pub`, and `impl` only at the start of a top-level declaration, in each case only when followed by an identifier, for both parsing and error recovery. It shall keep accepting `trait`, `impl` and `Self` as ordinary identifiers in every other position where identifiers are accepted today, including function, variable, parameter, field, type and module names, and a program that uses them only as identifiers shall keep its existing recovery points.
7. Inside a trait declaration or an `impl` block, the compiler shall resolve the type name `Self` to the implementing type; a module-level type named `Self` cannot be named there.
8. If a pub trait signature names a type that is not public, the compiler shall report the existing diagnostic "`X` is not public and cannot be used in a public declaration" at that type.
9. If `pub` or an attribute precedes `impl`, or an attribute precedes `trait`, the compiler shall report one diagnostic at that `pub` or attribute.

### Requirement 2: 実装の宣言

**Objective:** 利用者として、具体型ごとにトレイトの関数を実装したい。

#### Acceptance Criteria

1. The compiler shall accept a top-level declaration `impl TRAIT for TYPE { FUNCTION ... }`, where TRAIT names a trait visible in the module (including `module.TRAIT` for a public trait of a directly imported module) and TYPE is a concrete type: a fixed-width integer, `bool`, `f32`, `f64`, a struct or enum without type parameters, an instantiated generic named type such as `Box<i32>`, or a fixed-length array whose element type is allowed as an array element by the existing rules.
2. The compiler shall require the `impl` block to define exactly one function for each signature of the trait, with the same name, the same parameter count, and parameter types and return type equal to the signature's after replacing `Self` with TYPE, and shall accept the parameter names chosen by the `impl`.
3. If a function required by the trait is missing, the compiler shall report one diagnostic at the `impl` header naming the missing function.
4. If the `impl` defines a function that the trait does not declare, a second function with the same name, or a function whose parameter count, parameter types or return type differ from the signature, the compiler shall report one diagnostic at that function.
5. If a function inside an `impl` block has `pub`, `const`, an attribute, type parameters or the `extern` form, the compiler shall report one diagnostic at that function.
6. Inside an `impl` block, the compiler shall accept `Self` wherever the written name of TYPE is accepted as a type, including nested in other types.
7. The compiler shall check each `impl` function body with the same rules as an ordinary function body, including when no call reaches it.
8. The compiler shall not make `impl` function names callable without the trait path and shall not let them collide with top-level names; a top-level `fn score` and an `impl` function `score` shall coexist, and a call `score(x)` shall resolve to the top-level function.
9. If TRAIT does not name a trait, names a trait that is not public in its module, or TYPE is not a concrete type as defined in 2.1, the compiler shall report one diagnostic at that name or type, reusing the existing "not public in module" diagnostic for a non-public trait.

### Requirement 3: 実装の一意性と配置

**Objective:** 利用者として、ある型のあるトレイトの実装がプログラム全体で一つに決まってほしい。

#### Acceptance Criteria

1. If two `impl` declarations for the same trait and the same type exist in one module, the compiler shall report one diagnostic at the second one in source order, referring to the first. (Under 3.2 and the existing ban on cyclic imports, two such declarations cannot be in different modules.)
2. The compiler shall accept an `impl` only in the module that declares the trait or in the module that declares the outermost named type of TYPE; for a fixed-length array, the rule for its element type applies; for a TYPE without a declaring module (fixed-width integers, `bool`, `f32`, `f64` and arrays of them), only in the module that declares the trait.
3. If an `impl` violates 3.2, the compiler shall report one diagnostic at the `impl` header.
4. When a trait function call is resolved for a type X, the compiler shall select the unique `impl` of that trait for X in the program, regardless of whether the module containing the call or the generic function can name X or the module of the `impl`, and without a separate import of the `impl`.

### Requirement 4: 境界とトレイト関数の呼び出し

**Objective:** 利用者として、汎用関数の型仮引数に境界を付け、本体からトレイト関数を呼びたい。

#### Acceptance Criteria

1. The compiler shall accept bounds on the type parameters of a generic function in the forms `<T: A>`, `<T: A + B>` and `<T: A, U>`, where each bound names a trait visible in the module, including `module.A` for a public trait of a directly imported module.
2. If a bound names something other than a trait or a trait that is not public in its module, or names the same trait twice on one type parameter, the compiler shall report one diagnostic at that bound. If a `pub fn` has a bound naming a trait that is not public, the compiler shall report the existing "not public and cannot be used in a public declaration" diagnostic at that bound.
3. The compiler shall accept a call `TRAIT::<TYPE>::f(ARGS)` (or `module.TRAIT::<TYPE>::f(ARGS)`) where TYPE is either a concrete type with an `impl` of TRAIT or a type parameter of the enclosing generic function bounded by TRAIT, and shall type the call by the signature of `f` with `Self` replaced by TYPE.
4. If TYPE is a type parameter of the enclosing function without a bound naming TRAIT, the compiler shall report one diagnostic at TYPE when checking the declaration, whether or not the function is instantiated.
5. If a type argument of a call to a bounded generic function is a type parameter of the enclosing function whose bound lacks a trait required by the callee for that position, the compiler shall report one diagnostic at that type argument when checking the declaration, whether or not the enclosing function is instantiated.
6. If TYPE is a concrete type without an `impl` of TRAIT, TYPE contains a type parameter without being one, `f` is not a function of TRAIT, or the type argument list is missing, the compiler shall report one diagnostic at the call.
7. If a trait path appears as a pattern or a trait function is used as a value without a call, the compiler shall report one diagnostic at that use.
8. The compiler shall evaluate the arguments of a trait function call left to right, each once, and shall check them with the same rules as the arguments of an ordinary function call, including copy/move rules and reference parameters.

### Requirement 5: 具体化と静的な解決

**Objective:** 利用者として、境界付きの汎用関数を具体型で呼ぶと、その型の実装が直接呼ばれてほしい。

#### Acceptance Criteria

1. When a generic function with bounds is called with concrete type arguments, the compiler shall check, for each bounded type parameter, that the type argument has an `impl` of every trait in its bound.
2. If a concrete type argument lacks a required `impl`, the compiler shall report one diagnostic at the call site naming the type and the trait, and, when the call is reached inside an instantiation, shall include the instantiation path in the same form as existing generic-function diagnostics.
3. When the generated program runs, a trait function call in an instantiation with the type parameter replaced by X shall execute the body of the `impl` for X.
4. The compiler shall treat the selected `impl` function as an ordinary function on static call paths for the existing generic re-entry check, and the diagnostic path shall show the trait function call.
5. The generated C shall call the implementing function directly and shall contain no function pointer, dispatch table or run-time type test introduced for trait calls.
6. The compiler shall not treat `impl` functions as roots in any module, including the root module, and the generated C shall contain each `impl` function at most once and only when it is reachable from a root under the existing reachability rules.
7. The generated C names of `impl` functions shall not collide with each other or with any other generated name, including for trait `A_B` implemented for `C` versus trait `A` implemented for `B_C`. `impl` function names follow the same declaration name rules as top-level functions (reserved prefixes and C keywords are rejected; decided by shunniita on 2026-11-30 together with method-syntax).

### Requirement 6: 互換性と文書

**Objective:** 保守者として、トレイトを使わない既存プログラムが変わらず、利用者が使い方を文書で確かめられてほしい。

#### Acceptance Criteria

1. Where a program has no `trait` or `impl` at the start of a top-level declaration, no bound on any type parameter and no trait function call, including programs that use `trait`, `impl` or `Self` as identifiers, the compiler shall produce the same acceptance, diagnostics and generated C as before this feature, including the top-level diagnostic "expected `fn`, `extern`, `struct` or an attribute at top level, found …" and its recovery points.
2. Where a program uses a bound on a type parameter of a generic struct or enum, or an `impl` without `for` such as `impl Box<i32> {}`, the compiler shall reject it with one diagnostic at that bound or `impl` and shall not produce C. The bound may keep its existing diagnostic; both cases' documented oracles are re-recorded under 6.4.
3. The generated C for programs using traits shall compile without warnings under the existing E2E compiler flags and C standards for both GCC and Clang, in hosted and freestanding profiles.
4. The project shall add a trait guide under `docs/` whose accepted examples' exit values and rejected examples' diagnostics are checked by a script, and shall update `docs/GENERIC_FUNCTIONS.md`, `docs/GENERIC_TYPES.md` and the 汎用関数 section of `docs/LANGUAGE_SPEC.md` where they state that traits or bounds are unavailable, and the 生成Cに含まれる宣言 section of `docs/LANGUAGE_SPEC.md` to state that `impl` functions are not roots, together with the oracles of the affected checked examples. The `trait` example of `docs/GENERIC_TYPES.md` shall be replaced by a form this feature still rejects, such as a trait with a type parameter.
