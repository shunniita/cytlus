# Requirements Document

## Project Description (Input)

### 誰の問題か

型が違っても、同じコピーや比較の処理を使い回したい Cytlus の利用者。

### 現状

汎用関数は、具体化する前に本体を検査する。型仮引数 `T` がコピー可能だと分からないため、同じ値を複数回渡したり、配列の要素や参照先から値を取り出したりできない。`T` の値同士を演算子で比較することもできない。利用者定義のトレイトでは、そのトレイトの関数を呼び出せる。 [汎用関数](../../../docs/GENERIC_FUNCTIONS.md)・[トレイト](../../../docs/TRAITS.md)

### 何を変えるか

汎用関数の型仮引数に `Copy`、`Eq`、`Ord` を書けるようにする。`Copy` は値のコピーを、`Eq` は等値比較を、`Ord` は等値比較と順序比較を保証する。具体型が現在使える操作に応じて境界を満たし、生成Cでもその具体型と同じ処理を行う。既存のトレイト名を優先するため、同名のトレイトを使うプログラムも今までどおり動く。

## Introduction

次の例の終了値は42である。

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

`Copy` により、配列の要素と参照先から `T` の値を読める。`Ord` が許す `>=` と `!=` で比較すると、42は40以上で0とは異なるため、最初の要素を返す。現在のコンパイラでは、同じ処理を `i32` に具体化した版を GCC で実行し、終了値42を確認した。 [実行記録](research.md#introduction-の実行確認)

## Boundary Context

- **In scope**: 汎用関数の `Copy`・`Eq`・`Ord` 境界、利用者定義のトレイトとの併用、具体型に対する境界の判定、境界を使ったコピー・比較・メソッド呼び出し。
- **Out of scope**: `Add` などの算術境界、組み込み境界への利用者定義の `impl`、`derive`、`Clone`・`Hash`・`Default`、利用者定義型の演算子オーバーロード、型引数付きstructやenumの型仮引数への境界、`where` 節。
- **Adjacent expectations**: 型引数の指定・単相化・再入検査は [generic-functions](../generic-functions/requirements.md)、トレイトの公開範囲・実装・静的な呼び出しは [trait-bounds](../trait-bounds/requirements.md)、メソッドの選択と引数の渡し方は [method-syntax](../method-syntax/requirements.md) に従う。method-syntax 要件3.2の値レシーバの規則には、`T: Copy` の参照仮引数からのコピーを加える。境界を満たす呼び出しには、トレイトのパス呼び出しやメソッドを経由しても既存の再入検査を適用する。同じ汎用関数の同一型引数列への再帰は許し、異なる型引数列への再入は静的な呼び出し経路を示して拒否する。具体型の境界違反には4.4の具体化文脈を付ける。

## Requirements

### Requirement 1: 境界の宣言と名前解決

**Objective:** 利用者として、汎用関数に組み込み境界と利用者定義のトレイトを一緒に指定したい。

#### Acceptance Criteria

1. The compiler shall accept `Copy`, `Eq` and `Ord` as unqualified bounds on a generic function type parameter, alone or joined with other bounds by `+`, as in `<T: Copy + Score, U: Ord>`.
2. When an unqualified bound is spelled `Copy`, `Eq` or `Ord`, the compiler shall give priority to a same-named user trait declared in the function's module and report any visibility violation there under the existing rules. When that module has no such trait, the compiler shall select the built-in bound, including when only a same-named type or import exists.
3. When a bound is qualified as `module.NAME`, the compiler shall apply the existing user-trait lookup and visibility rules.
4. If a type parameter lists the same resolved bound twice, the compiler shall report one duplicate-bound diagnostic at the second occurrence. An explicit `Eq` together with `Ord` shall be accepted when both names resolve to built-ins.
5. The compiler shall treat `Copy`, `Eq` and `Ord` as ordinary identifiers, including in the grammar for bounds. Declarations of user traits, types and other names with these spellings shall follow the existing declaration rules.
6. If `impl Copy for X`, `impl Eq for X` or `impl Ord for X` has no same-named user trait in the declaring module, the compiler shall report one diagnostic at the bound name stating that a built-in bound cannot be implemented explicitly.
7. When an expression uses `NAME::<X>::f(...)`, the compiler shall apply the existing rules for resolving trait functions and enum constructors. Built-in bounds take no part in expression resolution. For example, `Copy::<i32>::Make(42)` shall resolve to the constructor for `enum Copy<T> { Make(T) }` under the existing rules.

### Requirement 2: 具体型が満たす境界

**Objective:** 利用者として、具体型に既に使える操作を汎用関数でも使いたい。

#### Acceptance Criteria

1. When a valid concrete type argument is copyable under the existing value and move rules, the compiler shall treat it as satisfying `Copy`. This includes the fixed-width integers, `bool`, `f32`, `f64`, `str` and copyable structs, enums, fixed-length arrays and instantiated generic named types. Tuple types are copyable in the concrete value positions where the existing type rules allow them. Tuple types cannot be used as type arguments.
2. When a concrete type is a move type, the compiler shall treat it as failing `Copy`, whether the type is marked `#[move]` or stores a move-typed field or payload. For an instantiated generic named type, the existing copy/move rules apply to its instantiated fields or payloads. An unused type argument such as the `Owned` in `Tag<Owned>` does not by itself make the instance a move type.
3. The compiler shall treat exactly `i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`, `f32`, `f64`, `bool` and `str` as satisfying `Eq`.
4. The compiler shall treat exactly the eight fixed-width integer types and `f32` and `f64` as satisfying `Ord`. In particular, `bool` and `str` satisfy `Eq` only among the comparison bounds, and structs, enums, tuples and arrays satisfy neither comparison bound, irrespective of their members.
5. When determining whether a type argument is valid, the compiler shall apply the existing type rules before granting any built-in bound. References `&X` and `&mut X`, slices, function types and `Unit` remain invalid as type arguments, and built-in bounds introduce no character type. The existing rejection of move types in array and tuple elements still applies.

### Requirement 3: 汎用関数の本体で使える操作

**Objective:** 利用者として、宣言した境界に基づいて値をコピーしたり、比較したりしたい。

#### Acceptance Criteria

1. The compiler shall check the operations in a generic function body at declaration time, including when the function is never instantiated, using the guarantees of its resolved bounds.
2. When `T` has the built-in `Copy` bound, the compiler shall permit copy uses of `T` wherever the existing rules require a copy guarantee. This includes repeated value uses, binding a `T` payload by value in an observation match of a known enum, and copying an aggregate whose stored parts are known to be copyable from its types and bounds. When `defer` uses a `T: Copy` value, the compiler shall allow a subsequent `return` to copy it. The deferred expression shall be evaluated at scope exit, and the existing move restrictions still apply to surrounding bindings of move type, including values of a type marked `#[move]`.
3. When `T` has the built-in `Copy` bound and `N` is a valid fixed array length, the compiler shall allow a value of `[T; N]` to be copied, an indexed element to be read as a `T` value, and an indexed element of a writable array to be replaced. Existing mutability and index checks apply.
4. When `T` has the built-in `Copy` bound, the compiler shall allow copying the referent of a parameter `&T` or `&mut T` as a `T` value and replacing the whole referent through `&mut T`, subject to the existing reference rules.
5. When `T: Copy + Score` resolves to the built-in `Copy` and a user trait `Score` whose `score` function takes `Self` as its first parameter, the compiler shall allow a reference parameter `x: &T` or `x: &mut T` to pass its referent by value both in `x.score()` and in `Score::<T>::score(x)`. The compiler shall select `Score` at declaration time and call its implementation for the substituted type after instantiation. Built-in bounds supply no method candidates.
6. When both operands have the same type parameter `T` as their type and `T` has the built-in `Eq` or `Ord` bound, the compiler shall accept `==` and `!=` with result type `bool`.
7. When both operands have the same type parameter `T` as their type and `T` has the built-in `Ord` bound, the compiler shall accept `<`, `<=`, `>` and `>=` with result type `bool`.
8. When comparing under 3.6 or 3.7, the compiler shall allow use of an available owned local as an operand without consuming it. Reading a referent, array element or field as a `T` value shall require `Copy`, including in a comparison operand. Value passing and other uses inside either operand shall follow the ordinary move rules. With only `T: Eq`, `x == x` shall be accepted for an available owned `x: T`, and `id::<T>(x) == x` shall be rejected at the right operand when `id` takes its argument by value.
9. If an operation on `T` needs a guarantee absent from its resolved bounds, the compiler shall reject that operation at declaration time. `Copy` alone grants the copy guarantee. `Eq` and `Ord` grant the comparisons in 3.6 and 3.7 under the existing rules for operand type equality and conversions. The compiler shall reject a match directly on `T` at declaration time and apply the existing concrete-type restrictions on closure captures, closure signatures and slice elements. For example, it shall reject `fn f<T: Copy>(s: &[T]) {}`.

### Requirement 4: 型引数の境界検査

**Objective:** 利用者として、汎用関数に境界を満たさない型を渡したとき、問題の呼び出し箇所が分かってほしい。

#### Acceptance Criteria

1. When a generic call directly forwards an enclosing type parameter as a type argument, the compiler shall require its resolved bounds to guarantee each bound on the corresponding callee parameter at declaration time. The compiler shall accept forwarding built-in `Ord` to built-in `Eq` and reject the reverse without `Ord`. Bound identity shall distinguish built-ins from same-spelled user traits in both directions, including when forwarding to a user-defined `Eq`.
2. If a directly forwarded type parameter lacks a required guarantee under 4.1, the compiler shall report, at each such type argument, its first missing bound in the callee's written bound order, even when the enclosing function is never instantiated. For calls that use only existing user-trait bounds in both caller and callee, the existing diagnostic behavior under 6.1 applies, including when a concrete argument also fails a bound.
3. When the enclosing function or the callee has a resolved built-in bound, the compiler shall determine the check time for each type argument separately. It shall check type formation, size limits and bounds for a closed type at declaration time, including for `bool` in `leaf::<T, bool>()` in an unused body. For a composite argument that depends on an enclosing type parameter, such as `Box<T>` or `[T; N]`, it shall check concrete type formation, size limits and bounds after substitution and before instantiating the callee. At either stage, the compiler shall test built-in and user-trait bounds only on arguments valid at that stage and shall continue checking the other eligible arguments if one is invalid. When neither function has a resolved built-in bound, the existing type and bound checks and diagnostic order apply under 6.1 instead of the rules in 4.3 and 4.4.
4. If one or more valid concrete type arguments fail a bound at a check under 4.3, the compiler shall report one bound diagnostic at the call site for the first failure in callee parameter order and then written bound order, including when both built-in and user-trait bounds fail. The diagnostic shall identify the concrete type and missing bound. During instantiation it shall also identify the immediate enclosing instantiation and its requesting location in the existing `in f::<X>, requested at …` form.

### Requirement 5: 比較の意味と生成C

**Objective:** 利用者として、境界付きの汎用関数でも、具体型で書いた場合と同じ比較結果を得たい。

#### Acceptance Criteria

1. When a generic function is instantiated with a concrete type argument, the generated program shall preserve the independence of copied values and the comparison results of equivalent code written directly with that type. Equality for `str` shall depend on length and every byte.
2. When a comparison uses `f32` or `f64`, the generated program shall preserve concrete floating-point comparison semantics. With a NaN operand, `==` and all four ordering operators yield false and `!=` yields true. Positive and negative zero compare equal, and infinities compare as they do for the concrete type.
3. When a generated program reaches a comparison, it shall evaluate the left operand once. If the left operand completes normally, the program shall evaluate the right operand once and then compare the values. If the left operand does not complete normally, the program shall skip evaluation of the right operand. The same evaluation rules shall apply to equivalent code written directly with the concrete type.
4. When the compiler specializes a function with built-in bounds, the generated C shall call any statically selected implementation directly and shall contain no function pointer, dispatch table or run-time type test introduced for the bounds.

### Requirement 6: 互換性と文書

**Objective:** 保守者として、既存プログラムの動作を保ち、利用者が境界の使い方を実行例で確かめられるようにしたい。

#### Acceptance Criteria

1. Where a program is unaffected by the unqualified built-in fallback in 1.2 and uses no `impl` diagnosed under 1.6, the compiler shall preserve the same acceptance, diagnostics and generated C as before this feature. This includes programs that declare, implement or use same-named user traits and those that call a same-named enum constructor.

#### Documentation Acceptance

2. Update the generic functions section of `docs/LANGUAGE_SPEC.md`, `docs/GENERIC_FUNCTIONS.md`, and `docs/TRAITS.md`. Document the bounds, eligible types, name resolution, and the interaction with move, arrays, references, floating-point comparisons and trait calls.
3. For each accepted example documenting this feature, compile the generated C and check the stated exit value. For each rejected example, check the stated diagnostic count, location and reason. Include a mixed bound and rejection examples for a move type passed to `Copy`, an ineligible type passed to `Eq`, and an ineligible type passed to `Ord`.
