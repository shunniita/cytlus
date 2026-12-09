# Requirements Document

## Project Description (Input)

### 誰の問題か

同じ計算を複数の整数型や浮動小数点型に適用したいCytlusの利用者。

### 現状

具体型では `x + y` や `x *= y` と書ける。汎用関数の本体では、`T: Copy + Ord` で値のコピーや比較ができても、`T` の値を算術演算子に渡せない。同じ計算を複数の型に適用するには、型ごとに演算を書く必要がある。[組み込み境界](../../../docs/GENERIC_FUNCTIONS.md#組み込み境界)

### 何を変えるか

`Add`、`Sub`、`Mul`、`Div`、`Rem`、`Neg` を組み込み境界に加える。汎用関数は宣言した境界に対応する算術演算子と複合代入を使える。各境界は、対応する演算子をすでに使える具体型が自動的に満たす。具体化した演算は具体型の計算と停止条件を引き継ぎ、5.4と5.5の順にオペランドを評価する。

## Introduction

次の例の終了値は42である。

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

`Add` で `x + y`、`Mul` で `total *= factor` を使う。和の14に3を掛けて42を返す。等価な `i32` 版を現行コンパイラでCに変換し、GCCでビルドして終了値42を確認した。[調査記録](research.md#導入例)

## Boundary Context

- **In scope**: 汎用関数での組み込み算術境界と既存の境界との併用、対応する二項 `+`・`-`・`*`・`/`・`%` と単項 `-`、対応する `+=`・`-=`・`*=`・`/=`・`%=`、具体型による境界の自動充足。
- **Out of scope**: 型仮引数の値に対する `wrapping_*`・`checked_*`・`saturating_*`、ビット演算とシフトの境界、型仮引数の型を持つリテラル（`x: T` に対する `x + 1` など）、型仮引数との型変換、組み込み境界の明示実装、利用者定義型の演算子オーバーロード。
- **Adjacent expectations**: 名前解決と型引数の境界検査は [builtin-bounds](../builtin-bounds/requirements.md) の規則を引き継ぐ。トレイトの関数、メソッド、型に結び付いた関数の名前解決は既存の規則に従う。算術オペランドの読み取りは3.5–3.9に従い、その内側の値渡し、場所の可変性、参照、重なり、`defer`による移動保護には既存の規則を適用する。具体型の算術と複合代入には既存の型検査、実行時停止、評価順序を適用する。

## Requirements

### Requirement 1: 境界の宣言と名前解決

**Objective:** 利用者として、既存の名前解決の規則で、算術境界をほかの組み込み境界や利用者定義トレイトと組み合わせたい。

#### Acceptance Criteria

1. The compiler shall accept `Add`, `Sub`, `Mul`, `Div`, `Rem` and `Neg` as unqualified bounds on generic function type parameters, alone or joined with other bounds by `+`, as in `<T: Copy + Add + Score, U: Neg>`.
2. When resolving an unqualified arithmetic bound name, the compiler shall select a same-named user trait declared in the function's module and apply the existing visibility rules. When the module contains no such trait, the compiler shall select the built-in bound, including when a same-named type, function, constant or import exists.
3. When a bound is qualified as `module.NAME`, the compiler shall resolve it under the existing user-trait lookup and visibility rules.
4. If a type parameter lists the same resolved bound twice, the compiler shall report one duplicate-bound diagnostic at the second occurrence.
5. The compiler shall treat the six arithmetic bound names as ordinary identifiers under the existing declaration rules.
6. If an explicit `impl NAME for X` uses one of the six unqualified names in a module without a same-named user trait, the compiler shall report one diagnostic at `NAME` stating that a built-in bound cannot be implemented explicitly.
7. When an expression uses a trait path, a method call, an associated function or an enum constructor, the compiler shall resolve it under the existing expression rules with no candidates supplied by arithmetic bounds.

### Requirement 2: 具体型が満たす境界

**Objective:** 利用者として、すでに算術演算子を使える具体型を、そのまま算術境界付きの関数に渡したい。

#### Acceptance Criteria

1. The compiler shall treat exactly the valid concrete types `i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`, `f32` and `f64` as automatically satisfying each of built-in `Add`, `Sub`, `Mul` and `Div`.
2. The compiler shall treat exactly the eight fixed-width integer types as automatically satisfying built-in `Rem`.
3. The compiler shall treat exactly `i8`, `i16`, `i32`, `i64`, `f32` and `f64` as automatically satisfying built-in `Neg`.
4. The compiler shall apply the existing eligibility, type formation and size rules for type arguments before deciding whether a concrete type satisfies an arithmetic bound.

### Requirement 3: 汎用関数の本体で使える算術と複合代入

**Objective:** 利用者として、宣言した境界に対応する演算を、型仮引数の値に使いたい。

#### Acceptance Criteria

1. The compiler shall check arithmetic expressions and compound assignments in a generic function body at declaration time, including when the function is never instantiated.
2. When both operands have the same type parameter `T` as their type and `T` has the corresponding resolved built-in bound, the compiler shall accept binary `+` for `Add`, `-` for `Sub`, `*` for `Mul`, `/` for `Div` and `%` for `Rem`, with result type `T`.
3. When the operand has type parameter `T` as its type and `T` has resolved built-in `Neg`, the compiler shall accept unary `-` with result type `T`.
4. When an operand's type is a type parameter, the compiler shall apply 3.2–3.3 or 3.8 as appropriate and reject a missing matching built-in bound or different operand types at declaration time. This includes `x + 1` and `x += 1` for `x: T`, and an operation mixing different type parameters even when both have the matching bound. The compiler shall apply the existing rules to operands of concrete types, including an `i32` field of `Box<T>` used with an `i32` literal.
5. When an available owned local or value parameter of type parameter type `T` is a direct arithmetic operand, the compiler shall treat that operand as a read that leaves the binding available, as for comparison operands. For example, `x + x` and a later use of `x` shall be accepted with only built-in `Add`.
6. When an arithmetic operand reads a referent, an array element or a field as a `T` value, the compiler shall require built-in `Copy` in addition to the matching arithmetic bound.
7. When checking value uses inside an arithmetic operand, the compiler shall apply the ordinary move rules. For example, with only built-in `Add`, `id::<T>(x) + x` shall be rejected at the right operand if `id` takes its argument by value. When arithmetic inside `defer` references a binding, the compiler shall apply the existing `defer` move protection to that binding. For example, `defer { let sum = x + x; } return x;` shall reject the move in `return x` with built-in `Add` alone and accept it with built-in `Add + Copy`.
8. When a writable place and the right operand both have type parameter `T` as their type, the compiler shall accept `+=`, `-=`, `*=`, `/=` and `%=` with the corresponding bound in 3.2 in expression statements and the initializer and update clauses of a C-style `for`. The compiler shall reject compound assignments in value positions and apply the existing rules for mutability, place access and overlap.
9. When checking a compound assignment on a place of type parameter type `T`, the compiler shall apply 3.5–3.7 to the old-value read and the right operand. For `let mut x = a; x += y; return y;`, reading the directly named owned operand `y` shall leave it available. When a store to a whole local succeeds, the binding shall be available again, including after `x += id::<T>(x)` moves `x` inside the right operand. Updating a referent, array element or field of type `T` shall require built-in `Copy` for the read and replacement and shall follow the existing projected-place and overlap rules.
10. If a program uses `wrapping_*`, `checked_*`, `saturating_*`, a bitwise or shift operator, or a conversion on a type parameter, the compiler shall apply the existing restrictions on those uses.

### Requirement 4: 型引数の境界検査

**Objective:** 利用者として、境界を満たさない型引数を渡したとき、どの呼び出しでどの境界を満たさないかを知りたい。

#### Acceptance Criteria

1. When a call whose caller or callee has a resolved built-in bound directly forwards an enclosing type parameter, the compiler shall check at declaration time that its resolved bounds guarantee each bound required for the corresponding callee parameter. For forwarding, each built-in arithmetic bound shall guarantee only itself, with user traits of the same spelling having distinct identities.
2. For each directly forwarded type argument that lacks a guarantee under 4.1, the compiler shall report one diagnostic at that argument for the first missing bound in the callee's written bound order. The compiler shall check these arguments in source order, including in a body that is never instantiated, and shall also check the closed arguments of the same call under 4.3–4.4.
3. When the caller or callee has a resolved built-in bound, the compiler shall check each closed type argument for type validity and bounds at declaration time, including in unused bodies. When the enclosing function is instantiated, the compiler shall check each dependent composite argument such as `Box<T>` or `[T; N]` for concrete type validity and bounds after substitution and before instantiating the callee, even if another argument of that call failed at declaration time. At each stage, the compiler shall check bounds only on valid arguments and continue checking other eligible arguments when an argument is invalid. If a type-argument check rejects a call whose caller or callee has a resolved built-in arithmetic bound, the compiler shall also check independent generic calls within its value arguments under 4.2–4.4. It shall omit checks that depend on the rejected call's parameter types and shall skip instantiation of its callee.
4. At each check stage under 4.3, if one or more valid concrete arguments checked at that stage fail a bound, the compiler shall report one diagnostic at the call site for the first failure in callee type parameter order and then written bound order, including failures of user-trait bounds. The diagnostic shall identify the concrete type and bound. When the failure is found during instantiation, the diagnostic shall also identify the immediate enclosing instantiation and its requesting location in the existing `in f::<X>, requested at …` form. The compiler shall use the existing diagnostic output ordering rules for these diagnostics and those under 4.2.
5. When instantiating a call that satisfies its bounds, the compiler shall apply the existing generic instantiation and re-entry rules.

### Requirement 5: 演算の意味と生成C

**Objective:** 利用者として、具体化した汎用関数で、具体型で同じ演算を書いた場合と同じ結果と停止条件を得たい。

#### Acceptance Criteria

1. When a program runs an instantiated arithmetic operation, it shall match a concrete-type reference that explicitly sequences the same evaluations and store as specified in 5.4–5.5. The comparison shall cover the result, side effects and their order, and the conditions and point of any trap or early return. The compiler shall resolve arithmetic bounds at compile time without adding runtime type tests, indirect calls or dispatch tables for those bounds.
2. When checking concrete integer `/`, `%`, `/=` or `%=`, the compiler shall preserve the existing compile-time zero-divisor diagnostic for an integer zero literal, including parentheses and unary negation of such a literal. At runtime, an integer result outside its type's range, a zero divisor, and signed `MIN / -1` and `MIN % -1` shall trap under the existing rules in each output profile. Integer division shall round the quotient toward zero, and a nonzero remainder shall have the sign of the dividend.
3. When an instantiated operation uses `f32` or `f64`, the generated program shall preserve the existing floating-point behavior of the concrete operation, including rounding, signed zero, infinities and NaN. Both `/` and `/=` by positive or negative floating-point zero shall trap at runtime in each output profile, including when the divisor is written as a literal.
4. When an instantiated operation is binary, the generated program shall evaluate the left operand and then the right operand once each before the operation. If the left operand traps or returns early, the right operand and the operation shall be skipped. Unary negation shall evaluate its operand once before the operation. When arithmetic appears inside `defer`, the program shall evaluate it when that deferred body executes.
5. When an instantiated compound assignment is reached, the generated program shall evaluate and check the target place once, read its old value, evaluate the right operand once, perform the operation and store the result in that order. If `?` in an arithmetic operand or the compound assignment's target place returns early from the enclosing function, the program shall skip the remaining evaluations, operation and store and shall run registered cleanups in the existing order. A trap shall skip the remaining steps and shall start no pending cleanup.

### Requirement 6: 互換性と文書

**Objective:** 保守者として、既存プログラムの結果を維持し、利用者が算術境界の使い方を検証済みの例で確かめられるようにしたい。

#### Acceptance Criteria

1. Where a program is unaffected by the new unqualified fallback in 1.2 and the explicit-implementation diagnostic in 1.6, the compiler shall preserve acceptance, diagnostics and generated C from before this feature. This includes arithmetic written directly with concrete types, same-named user traits, same-named enum constructors and the previously available bounds. The concrete-type reference in 5.1 shall express the required sequencing in its source where necessary to preserve this generated-C compatibility. When neither caller nor callee has a resolved built-in bound, the compiler shall preserve the existing type argument checks and diagnostic order. When either has a resolved built-in bound, 4.1–4.4 shall apply.
2. The project shall document the arithmetic bounds, eligible types, name resolution, operand reads, compound assignment, concrete arithmetic semantics and scope limits in `docs/GENERIC_FUNCTIONS.md`, `docs/TRAITS.md` and `docs/LANGUAGE_SPEC.md`.
3. When the documentation presents an accepted example of this feature, the project shall check its stated exit value by compiling and running the generated C. When the documentation presents a rejected example of this feature, the project shall check its stated diagnostic count, location and reason. The examples shall demonstrate combined bounds and compound assignment, and include rejection for a missing bound and an ineligible concrete type.
