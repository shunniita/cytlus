# Requirements Document

## Project Description (Input)

### 誰の問題か

値の比較や交換、`Option`・`Result` の分岐を繰り返し書く Cytlus の利用者。C ライブラリを使わない freestanding 環境の利用者も対象とする。

### 現状

`import std;` で同梱の `Option<T>` と `Result<T, E>` を使える。大小比較や値の交換には条件分岐や一時変数を書き、列挙子の判定やペイロードの取り出しには `match` を書く。たとえば `unwrap_or` は利用者が定義する汎用関数として紹介されている。 [汎用関数の利用ガイド](../../../docs/GENERIC_FUNCTIONS.md)

### 何を変えるか

同梱の `std` に、比較、交換、`Option`・`Result` の判定と変換を行う汎用関数を Cytlus で追加する。`std.min::<i32>(a, b)` のようにモジュール名と型引数を明示して呼ぶ。必要な関数だけを C に出力し、freestanding でも使えるようにする。

## Introduction

次の例の終了値は42である。

```cytlus
import std;

fn main() -> i32 {
    let mut value: i32 = 40;
    let mut limit: i32 = 50;
    std.swap::<i32>(&mut value, &mut limit);
    let bounded = std.clamp::<i32>(value, 0, 42);
    let input = std.Option::<i32>::Some(bounded);
    return std.unwrap_or::<i32>(input, 0);
}
```

`swap` の後の `value` は50になる。`clamp` が上限の42を返し、`unwrap_or` が `Some` から42を取り出す。候補関数を定義した検証用 `std.cyt` と組み合わせ、生成Cを GCC でコンパイルして終了値42を確認した。 [実行記録](research.md#導入例の実行確認)

## Boundary Context

- **In scope**: 同梱 `std` の公開汎用関数 `min`、`max`、`clamp`、`swap`、`is_some`、`is_none`、`unwrap_or`、`is_ok`、`is_err`、`ok_or`、`ok` と、その hosted・freestanding での利用。
- **Out of scope**: `impl<T>` を要する `Option`・`Result` のメソッド、コレクション、文字列専用の API（`str` を各関数に使えるかどうかは型境界に従う。`Copy` を満たすので `swap` には使えるが、`Ord` を満たさないので `min`・`max`・`clamp` には使えない）、I/O、アロケーション、ここに挙げた以外の数学関数。
- **Adjacent expectations**: 型引数の明示、`Copy`・`Ord` の判定、引数の評価順序、参照の重なりと copy/move、`Option`・`Result` の構築とパターン、同梱モジュールへのフォールバックは既存の規則に従う。

## Requirements

### Requirement 1: 同梱モジュールの関数の呼び出し

**Objective:** 利用者として、`import std;` を使って既存の構文で汎用関数を呼びたい。

#### Acceptance Criteria

1. The bundled `std` module shall define the functions in Requirements 2 through 5 as public generic functions written in Cytlus.
2. When a source file directly imports the bundled `std` module, the compiler shall resolve `std.NAME::<...>(...)` under the existing rules for module-qualified generic calls, including argument and bound checking.
3. If a call in an ordinary expression resolves to a new function of the bundled `std` module and omits its type arguments, the compiler shall report the existing diagnostic that a generic function requires explicit type arguments. Constant expressions shall follow the existing constant-expression rules.
4. When resolving a call qualified with `std`, the compiler shall require `import std;` in the source file that contains the call. When resolving that import, the compiler shall use the case-exact entry named `std.cyt` beside the root source file if the lookup finds one, and shall use the bundled module only if the lookup completes normally without finding such an entry. If the lookup fails, or the found entry cannot be read as a module file (for example, a directory named `std.cyt`), the compiler shall report the existing lookup or read error instead of falling back to the bundled module.
5. When evaluating a call to a new `std` function, the generated program shall evaluate arguments from left to right, evaluating the next argument once only if all preceding arguments complete normally. The generated program shall enter the function body only if every argument completes normally.

### Requirement 2: 最小値・最大値・範囲への収め込み

**Objective:** 利用者として、順序比較ができる値から、最小値や最大値を選び、指定した範囲に収めたい。

#### Acceptance Criteria

1. The bundled `std` module shall expose `min<T: Copy + Ord>(a: T, b: T) -> T`, `max<T: Copy + Ord>(a: T, b: T) -> T`, and `clamp<T: Copy + Ord>(x: T, lo: T, hi: T) -> T` using the existing built-in bounds.
2. When `std.min` is called, the generated program shall return `b` if `b < a` and `a` otherwise.
3. When `std.max` is called, the generated program shall return `b` if `a < b` and `a` otherwise.
4. When `std.clamp` is called, the generated program shall return `lo` if `hi < lo` or `x < lo` is true, `hi` if neither is true and `hi < x` is true, and `x` otherwise.
5. When selecting among arguments in 2.2 through 2.4, the generated program shall use the existing `<` semantics and return the selected argument's value. For `f32` and `f64`, a comparison involving NaN is false, and positive and negative zero compare equal. For example, `clamp(NaN, 7.0, 2.0)` returns `7.0`, and `min(-0.0, +0.0)` returns the first argument with its negative zero sign preserved.

### Requirement 3: 値の交換

**Objective:** 利用者として、2つの変更可能な場所に格納した値を交換したい。

#### Acceptance Criteria

1. The bundled `std` module shall expose `swap<T: Copy>(a: &mut T, b: &mut T)` with no return value.
2. When `std.swap` returns, the generated program shall have stored the value held at function entry in the place referred to by `b` into the place referred to by `a`, and the value held at function entry in the place referred to by `a` into the place referred to by `b`.
3. If a call supplies a type argument that does not satisfy `Copy`, a place that cannot be mutably borrowed, or arguments that overlap under the existing borrowing rules, the compiler shall reject the call under the existing bound and reference rules.

### Requirement 4: 列挙子の判定

**Objective:** 利用者として、ペイロードを保持したまま `Option`・`Result` の状態を調べたい。

#### Acceptance Criteria

1. The bundled `std` module shall expose `is_some<T>(value: &Option<T>) -> bool` and `is_none<T>(value: &Option<T>) -> bool` for its `Option<T>` type.
2. The bundled `std` module shall expose `is_ok<T, E>(value: &Result<T, E>) -> bool` and `is_err<T, E>(value: &Result<T, E>) -> bool` for its `Result<T, E>` type.
3. When a predicate is called, the generated program shall return `true` exactly for the variant named by the predicate (`Some`, `None`, `Ok`, or `Err`).
4. When a predicate borrows an enum value, the compiler shall apply the ordinary shared-reference rules and leave the original enum value available to the caller after the call, including when a payload type is a move type.

### Requirement 5: ペイロードの取り出しと変換

**Objective:** 利用者として、欠けた値を補い、`Option` と `Result` の間で必要な値を受け渡したい。

#### Acceptance Criteria

1. The bundled `std` module shall expose `unwrap_or<T>(value: Option<T>, fallback: T) -> T`, `ok_or<T, E>(value: Option<T>, error: E) -> Result<T, E>`, and `ok<T, E>(value: Result<T, E>) -> Option<T>` for its own enum types.
2. When `std.unwrap_or` receives `Some(value)`, the generated program shall return that payload. When it receives `None()`, the generated program shall return `fallback`.
3. When `std.ok_or` receives `Some(value)`, the generated program shall return `Ok(value)` with that payload. When it receives `None()`, the generated program shall return `Err(error)` with the supplied error.
4. When `std.ok` receives `Ok(value)`, the generated program shall return `Some(value)` with that payload. When it receives `Err(error)`, the generated program shall return `None()`.
5. When calling a conversion, the generated program shall evaluate its arguments under 1.5, including `fallback` or `error` when the first argument is `Some`. The compiler shall apply the existing rules for passing arguments by value and consume move-type arguments even when their payload or value is discarded by the conversion.

### Requirement 6: C への出力と freestanding での利用

**Objective:** 利用者として、使う関数だけを生成Cに含め、C ライブラリのない環境でも利用したい。

#### Acceptance Criteria

1. Where a particular instantiation of a new function is statically unreachable from the existing emission roots, the compiler shall omit both its declaration and its definition from generated C, even when a different instantiation of the same function is reachable.
2. Where a particular instantiation of a new function is statically reachable from the existing emission roots, the compiler shall emit exactly one definition for that instantiation, including when several calls use the same type arguments.
3. Where the freestanding profile is selected, the compiler shall use only `<stdint.h>` and `<stdbool.h>` as includes in generated C. The bodies of the new functions shall introduce no libc calls or Cytlus-specific runtime dependencies in generated C. Argument expressions written by the caller keep their existing runtime behavior, including the existing trap on an out-of-range index passed to `clamp`. Object-level helper routines shall follow the existing toolchain contract.

### Requirement 7: 互換性と文書

**Objective:** 保守者として、既存のプログラムを同じ結果で変換でき、利用者が例を実行して新しい関数を確かめられるようにしたい。

#### Acceptance Criteria

1. Where a source program makes no qualified reference to an added name in the bundled `std` module, the compiler shall preserve acceptance or rejection, diagnostic count, order, wording and file-relative ranges, and generated C bytes in both hosted and freestanding profiles. The regression cases shall include `bytes.find`, `?`, `errdefer`, `checked_*`, and iterator `next`, including uses that depend on the identity of the bundled types.
2. Where a user declaration has the same name as a new `std` function, the compiler shall resolve the user declaration as before. The new function shall be available only through the existing qualification rules for the bundled `std` module.
3. Where a qualified reference targets an added name in the bundled `std` module, the compiler shall apply the existing name-resolution rules for the reference's context, including when the reference is used without a call. Diagnostics that do not arise from resolving or checking such a reference (for example, `missing();` in the same body as `std.min(1, 2);`) shall keep the count, order, wording and file-relative ranges required by 7.1.
4. When checking accepted examples extracted from the documentation, the verification script shall compile their generated C without warnings under the existing E2E warning flags and verify their stated exit values in all 32 configurations of GCC and Clang, C99, C11, C17 and C23, `-O0` and `-O2`, and hosted and freestanding profiles. The freestanding test harness shall report a trap with an exit code distinct from normal example completion.
5. The project shall document the new functions in the standard library section of `docs/LANGUAGE_SPEC.md` or in `docs/STD.md` linked from that section. The documentation shall cover direct `import std;` in each calling file, root-directory `std.cyt` lookup and bundled fallback, explicit type arguments, comparison and reversed bounds, the `Copy` and borrowing requirements of `swap`, and ownership and argument evaluation for the `Option` and `Result` helpers. The user-defined `unwrap_or` example in `docs/GENERIC_FUNCTIONS.md` shall link to the new API documentation.
6. The project shall provide a script that extracts the published source blocks, runs the accepted examples as specified in 7.4, and checks the CLI exit code and diagnostic count, order, exact wording, and file-relative ranges for rejected examples in both profiles. The rejected examples shall cover omitted type arguments, an unsatisfied `Ord` bound, a move type passed to `swap`, and overlapping borrows.
