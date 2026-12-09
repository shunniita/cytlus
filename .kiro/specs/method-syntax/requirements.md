# Requirements Document

## Project Description (Input)

### 誰の問題か

構造体やトレイトを使う Cytlus の利用者。

### 現状

型に結び付いた関数を書く場所は `impl TRAIT for TYPE` だけで、呼ぶには `Score::<Point>::score(p)` と書く（[トレイト](../../../docs/TRAITS.md)）。型専用の関数を作るにもトレイトを1つ宣言する必要がある。`p.score()` と書くと「`P` has no field `score`」になる。参照で受ける関数には `&mut c` を明示する。

### 何を変えるか

トレイトなしの `impl TYPE { … }` で型に関数を定義でき、その関数とトレイトの関数を `p.f(args)` で呼べるようにする。第1引数が `&Self` / `&mut Self` の関数には、レシーバの参照を自動で渡す。呼び出しはトレイトと同じく静的に解決し、生成Cでは関数を直接呼ぶ。メソッド呼び出しを使わない既存プログラムの受理・診断・生成Cは維持する。

## Introduction

次の例の終了値は42である。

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

`c.add(5)` は `Counter` の `add` に `&mut c` を渡し、`c.get()` と `item.score()` は共有参照を渡す。16 + 32 - 6 = 42 である。

## Boundary Context

- **In scope**: トップレベルの `impl TYPE { … }`（型の関数）、修飾のない `RECEIVER.NAME(ARGS)` によるメソッド呼び出し（型の関数とトレイトの関数）、境界付きの型仮引数の値へのメソッド呼び出し、第1引数が `Self`・`&Self`・`&mut Self` のときのレシーバの渡し方、モジュールをまたぐ利用。
- **Out of scope**: `Point::new()` のような型の関数のパス呼び出し、第1引数が `Self` 系でない型の関数、型仮引数を持つ型の関数や `impl<T>`、`impl Box<i32> { }` のような具体化した汎用型への型の関数、メソッド呼び出しの型引数 `x.f::<T>()`、参照の参照からの自動の外し、`Deref` 相当の仕組み、トレイトオブジェクト、組み込み型（固定幅整数・`bool`・浮動小数・配列・スライス・`str`）への型の関数、定数式の中のメソッド呼び出し。
- **Adjacent expectations**: トレイトの宣言・実装・境界・パス呼び出しは [trait-bounds](../trait-bounds/requirements.md) の規則のまま使う。ただし trait-bounds 要件6.2 のうち「`for` のない `impl` を拒否する」部分は本featureの要件1で置き換える。copy/move、参照引数の可変性と重なりの検査、評価順序、`defer`、到達可能性、生成Cの名前の安全性は既存仕様に従う。

## Requirements

### Requirement 1: 型の関数の宣言

**Objective:** 利用者として、トレイトを宣言せずに型専用の関数を定義したい。

#### Acceptance Criteria

1. The compiler shall accept a top-level declaration `impl TYPE { FUNCTION ... }` where TYPE is a struct or enum without type parameters declared in the same module, and the block may contain zero functions.
2. If a function in such a block has no parameter, or its first parameter type is not `Self`, `&Self` or `&mut Self` (or the written name of TYPE in those forms), the compiler shall report one diagnostic at that function.
3. The compiler shall accept `pub fn` inside such a block and check its signature, including the first parameter, with the existing rule that a public declaration cannot use a non-public type.
4. If a function in such a block has `const`, an attribute, type parameters or the `extern` form, the compiler shall report one diagnostic at that function.
5. Inside such a block, `Self` shall follow the same rules as inside a trait `impl`.
6. If TYPE is not a struct or enum declared in the same module, has type parameters, or is an instantiated generic type such as `Box<i32>`, the compiler shall report one diagnostic at TYPE. In particular `impl Box<i32> {}` stays rejected, now with the diagnostic at `Box<i32>`.
7. If two functions with the same name are defined for the same type, in one block or in several blocks, the compiler shall report one diagnostic at the second definition in source order.
8. The compiler shall check each function body as an ordinary function body, including when no call reaches it, and shall not make these functions callable by their bare name or let them collide with top-level names.
9. Where the declaration is `impl TRAIT for TYPE`, the compiler shall keep the behavior specified by trait-bounds.

### Requirement 2: メソッド呼び出しの解決

**Objective:** 利用者として、`x.f(args)` で型の関数とトレイトの関数を呼びたい。

#### Acceptance Criteria

1. The compiler shall treat an expression `RECEIVER.NAME(ARGS)` as a method call when NAME is an identifier and the expression is not a module-qualified call (`support.f(..)`); module-qualified calls, tuple indexing `p.0`, member access without a following `(`, calls of a bound name `f(x)`, and a parenthesized member `(p.f)(x)` keep their current meaning.
2. The compiler shall look up the method on the type R of RECEIVER, where a reference parameter of type `&T` or `&mut T` is looked up as T.
3. When a type `impl` of R defines a function NAME, the compiler shall select that function, and shall report any problem with it (visibility, receiver passing, arguments) as a diagnostic about that function rather than falling back to traits.
4. When no type `impl` of R defines NAME and exactly one trait qualifies, the compiler shall select that trait's function for R. A trait qualifies when it has a function NAME whose first parameter is `Self`, `&Self` or `&mut Self`, the trait is declared in the calling module or is public in a module the calling module directly imports, and R implements it (concrete R) or R's bound includes it (type parameter R). The module of the `impl` need not be imported.
5. If two or more traits qualify under 2.4, the compiler shall report one diagnostic at NAME listing the traits with their module-qualified names.
6. If no type `impl` function and no trait qualifies (zero candidates) and R is a struct with a field NAME, the compiler shall report exactly the diagnostics the program gets before this feature. This rule is checked before 4.3, so a field of `Box<T>` keeps its legacy diagnostic in a generic body; the ambiguity of 2.5 takes precedence over it.
7. If there are zero candidates otherwise, the compiler shall report one diagnostic at NAME stating that R has no method NAME. This covers structs without a field NAME, enums, fixed-width integers, slices and `str` (so `s.len()` is rejected while `s.len` keeps its meaning).
8. If the selected type `impl` function is not public and the call is in a different module from the type `impl`, the compiler shall report the existing "not public" diagnostic at NAME.
9. After selection, the compiler shall check ARGS as for an ordinary call of the selected function with RECEIVER as the first argument; an argument count mismatch is reported at NAME and counts only ARGS, and a type mismatch is reported at that argument. Errors in ARGS that do not depend on the selection are still reported, and the lookup failure for a well-typed receiver is reported once.
10. If a method call appears in a constant expression (a `const` initializer, an array length or a `const fn` body), the compiler shall reject it under the existing constant-expression rules.

### Requirement 3: レシーバの渡し方

**Objective:** 利用者として、関数の第1引数の形に合わせてレシーバを自然に渡したい。

#### Acceptance Criteria

1. When the first parameter of the selected function is `Self`, the compiler shall pass RECEIVER as an ordinary value argument: a copy type is copied, an owned move-type value is consumed under the existing move rules (later use and partial moves are rejected as today), and taking a move-type value out of a reference parameter is rejected with the existing diagnostic.
2. When R is a type parameter and the receiver is a reference parameter `&T` or `&mut T`, a trait method whose first parameter is `Self` shall be rejected at declaration time, because T is not known to be copy.
3. When the first parameter is `&Self`, the compiler shall pass a shared reference to RECEIVER: a place is borrowed as by `&RECEIVER`, and a reference parameter is reborrowed shared.
4. When the first parameter is `&mut Self`, the compiler shall pass a mutable reference to RECEIVER: a place is borrowed as by `&mut RECEIVER`, and a `&mut` reference parameter is reborrowed; a shared reference parameter is rejected.
5. The places accepted under 3.3 and 3.4 shall be exactly those accepted by explicit `&` and `&mut` arguments, including fields `a.b` and indexes `xs[i]`; read-only slices reject `&mut` as today.
6. If RECEIVER does not satisfy 3.3 or 3.4 (for example a call result such as `make().get()` with a `&Self` function, or an immutable binding with a `&mut Self` function), the compiler shall report one diagnostic at RECEIVER reusing the existing diagnostics for `&` and `&mut` arguments ("reference argument requires a place", "cannot create mutable reference to immutable place `x`").
7. A call result or a chained call `a.f().g()` shall be accepted as RECEIVER when the selected function takes `Self`, with each receiver checked as an ordinary expression.
8. The compiler shall apply the existing overlap rules for reference arguments to the implicit reference together with ARGS, as if the reference were written as the first argument (so `c.add2(&mut c)` is rejected as `add2(&mut c, &mut c)` is).
9. The compiler shall evaluate RECEIVER (or the place it denotes, including an index expression once) before ARGS, and ARGS left to right, each once; if evaluating RECEIVER stops the program (for example an out-of-bounds index), ARGS are not evaluated.
10. In `defer RECEIVER.NAME(ARGS);`, RECEIVER and ARGS shall be evaluated when the deferred call runs, and the existing protection of values used by a registered `defer` shall apply to RECEIVER from registration until it runs.

### Requirement 4: 汎用関数と静的な解決

**Objective:** 利用者として、境界付きの型仮引数の値にもメソッド呼び出しを使い、生成Cでは直接呼び出しになってほしい。

#### Acceptance Criteria

1. The compiler shall check method calls in generic function bodies at declaration time, including when the function is never instantiated.
2. When R is a type parameter, the compiler shall select the trait by 2.4 against the traits in its bound at declaration time, and in each instantiation call that trait's implementation for the type argument, even if the type argument also has a type `impl` function with the same name.
3. When R contains a type parameter without being one (for example `Box<T>`) and 2.6 does not apply, the compiler shall report one diagnostic at NAME at declaration time.
4. A method call shall take part in the existing generic re-entry check like the equivalent function call: a path back to the same declaration with the same type arguments is accepted, a path with different type arguments is rejected, and the diagnostic path shows the method call.
5. For each type `impl` function reachable from the existing roots, the generated C shall contain exactly one definition; unreachable ones, including `pub` ones, shall not be emitted; type `impl` functions are not roots in any module.
6. The generated C shall call the selected function directly and shall contain no function pointer, table or run-time type test introduced for method calls.
7. Methods with the same name on types in different modules, and a method with the same name as a top-level function, shall be callable in one program without C name collisions.

### Requirement 5: 互換性と文書

**Objective:** 保守者として、メソッド呼び出しを使わない既存プログラムが変わらず、利用者が使い方を文書で確かめられてほしい。

#### Acceptance Criteria

1. Where a program has no type `impl` and no method call as defined in 2.1, the compiler shall produce the same acceptance, diagnostics and generated C as before this feature, including programs with module-qualified calls, tuple indexing, member access and calls of bound names.
2. If a method call has zero candidates under 2.6 and R is a struct with a field NAME, the compiler shall produce the same diagnostics as before this feature.
3. The generated C for the accepted examples of this feature shall compile with zero warnings under the existing E2E warning flags with GCC and Clang, C99, C11, C17 and C23, `-O0` and `-O2`, in hosted and freestanding profiles, and exit with the stated values.
4. The project shall document type `impl`, method calls, receiver passing and the out-of-scope items in `docs/TRAITS.md` or a guide linked from it, with accepted examples whose exit values and rejected examples whose diagnostics are checked by a script, and shall update the `for`-less `impl` examples and their oracles in `docs/TRAITS.md` and `docs/GENERIC_TYPES.md`, and the statements in `docs/` that methods are unavailable.
