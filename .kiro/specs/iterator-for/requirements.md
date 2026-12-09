# Requirements Document

## Project Description (Input)

### 誰の問題か

要素を一つずつ取り出す構造体や列挙型を、`for` で走査したい Cytlus の利用者。

### 現状

for-each で走査できるのは整数範囲と固定長配列である。標準の `Option` を返す `next` を型の `impl` に定義しても、利用者はループの中で `next()` を呼び、`Some` の値を取り出し、`None()` で抜ける処理を書く必要がある。[範囲と固定長配列のfor-each](../../../docs/LANGUAGE_SPEC.md#範囲と固定長配列のfor-each)

### 何を変えるか

`for PATTERN in EXPR { … }` で、型仮引数を持たない構造体や列挙型を走査できるようにする。型の `impl` に `&mut Self` だけを受け取り、同梱の `std.Option<ITEM>` を返す `next` を定義する。ループは `Some(item)` のたびに `PATTERN` を束縛し、`None()` で終了する。変数やフィールドなどの可変な場所を指定すると、その場所の値が進む。関数の戻り値などの一時値は、ループ内に保持する。生成Cでは、型の `impl` から解決した関数を直接呼ぶ。

## Introduction

次の例は終了値42を期待する。

```cytlus
import std;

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

`next` は 13、14、15、`None()` の順に返す。最後の呼び出しでは `counter.value` は16のままで、合計は42になる。調査では、保存した上記の入力に対し、現行コンパイラが `counter` に `for-each requires a fixed-length array or an integer range` を1件報告した。終了値42を確認したのは、同じ `next()` を明示的に呼ぶ版である。[調査記録](research.md#導入例)

## Boundary Context

- **In scope**: 型仮引数を持たない構造体または列挙型の型 `impl` による `next`、可変な場所・可変参照仮引数・一時値の走査、`Some` の中身の反駁不能パターンによる束縛、モジュールをまたぐ公開の `next` の利用。
- **Out of scope**: `Iterator` トレイト、イテレータの型を型仮引数で受け取る汎用関数、`map`・`filter` などのアダプター、`into_iter`、配列への参照を `next` で走査すること、スライスの直接走査、クロージャによる反復、ソース上のループラベル。
- **Adjacent expectations**: 整数範囲 `a..b`・`a..=b`（`step` を含む）と固定長配列の for-each は既存規則に従う。型の関数の宣言と公開性、参照レシーバの扱い、パターンによる束縛、`break`・`continue`・`defer` は既存規則を引き継ぐ。[型の関数とメソッド](../../../docs/TRAITS.md#型の関数とメソッド)・[let-patterns](../let-patterns/requirements.md)

## Requirements

### Requirement 1: 反復対象と next の解決

**Objective:** 利用者として、型の `impl` に `next` を定義し、その型の値を for-each で走査したい。

#### Acceptance Criteria

1. When checking a non-range for-each, including in a generic function, the compiler shall resolve the source type during declaration checking. For a reference parameter, R is the referent type. If R is a struct or enum whose declaration has no type parameters, the compiler shall look up `next` by R's type identity and member name in its type `impl`. A generic type with concrete type arguments follows the existing source rules.
2. When the compiler checks the selected `next` from a different module, the compiler shall require it to be public under the existing visibility rules.
3. The compiler shall require the selected `next` to take exactly one parameter with resolved type `&mut R`, whether written as `&mut Self` or with the type's name.
4. The compiler shall require the selected `next` to return an instantiation of the bundled `std.Option<ITEM>` by type identity. `ITEM` is the instantiated payload type of `Some`.
5. When a module explicitly names the bundled `std.Option`, the compiler shall require `import std;` under the existing module rules. The loop's module can use the resolved return type of a public `next` without an additional import.

### Requirement 2: 反復元の評価と所有権

**Objective:** 利用者として、途中で抜けたループの続きから可変な値を走査でき、関数が返した値もその場で走査したい。

#### Acceptance Criteria

1. When execution enters an iterator for-each, the program shall evaluate `EXPR` once before the first call to `next`, obtaining the value or selecting the place. For a place, the program shall proceed from the base through its projections in order, evaluating each index once and checking the bounds at that projection before proceeding to the next.
2. When `EXPR` denotes a place, the compiler shall apply the mutable-place rules for a method with a `&mut Self` receiver to locals, fields and indexed elements. A receiver reached through an `&mut R` parameter is reborrowed, including when `EXPR` names that parameter directly. A receiver reached through an `&R` parameter fails the mutable-borrow check.
3. When `EXPR` selects a mutable place, each call to `next` shall borrow that place's current value, including a replacement written to that place or its base by the body. Changes to index variables shall leave the selection fixed. An inner loop can borrow the same place under the ordinary mutable-borrow rules.
4. When `EXPR` yields an owned value outside a place, the program shall follow the value and move rules of initializing a fresh mutable local once and using it for the loop's duration.
5. When the program calls `next`, the mutable borrow shall last for that call. Between calls and after loop exit, access to the receiver shall follow the ordinary ownership rules, with changes made by `next` visible in the receiver place.
6. Before the first `next` and before each `next` reachable from the end of the body or a `continue` targeting this loop, the compiler shall check that the place can be mutably borrowed, using the ownership state after the applicable deferred actions. Reinitialization shall make a place eligible for that borrow under the existing rules. A path that exits via `break` or `return` has no subsequent borrow in that loop.
7. If `?` returns from the function during evaluation of `EXPR`, the program shall perform the same cleanup as an explicit return of the same value and make no call to `next`. If evaluation traps, it shall make no call to `next` and start no pending cleanup.

### Requirement 3: 反復と本体の制御

**Objective:** 利用者として、`Some` が返した要素を受け取り、既存のループと同じ書き方で本体を制御したい。

#### Acceptance Criteria

1. When execution reaches the initial or a subsequent iteration check, the program shall call the resolved `next` exactly once.
2. When `next` returns `Some(item)` in an iterator for-each, the program shall enter the body with fresh immutable bindings from `PATTERN`, using the rules of an irrefutable `let` pattern for `ITEM`, including `_` as a wildcard. A move-type payload is transferred under the ordinary `let` ownership rules.
3. The compiler shall scope the pattern bindings to the loop body. Names in `EXPR` resolve in the enclosing scope.
4. When `next` returns `None()`, the program shall exit the loop without entering the body or making another call to `next`. The compiler shall include termination on the first call in the ownership and function-return path checks.
5. When `break;` targets the iterator loop, the program shall exit it after the applicable cleanup without another call to `next`. The compiler shall join the post-cleanup ownership states of the `break` paths with the `None()` paths immediately after the loop.
6. When the body reaches its end or `continue;` targets the iterator loop, the program shall finish cleanup for the scopes it leaves and proceed to the next iteration check.
7. When resolving `break;` or `continue;` in nested loops, the compiler shall target the innermost enclosing loop under the existing rules.
8. When control leaves a body scope normally or by `break;` or `continue;`, the program shall apply the existing `defer` and `errdefer` rules for that exit. On `return` or a return through `?`, it shall apply the existing return cleanup rules and leave the function. A trap shall start no pending cleanup.

### Requirement 4: 診断

**Objective:** 利用者として、反復対象やパターンのどこを直せばよいか診断で知りたい。

#### Acceptance Criteria

When `EXPR` resolves to an eligible R, the compiler shall check 4.1 through 4.5 in that order and report only the first failure in that sequence. The syntax diagnostic in 4.7 takes precedence. The check in 4.6 requires a resolved `ITEM` and a successfully type-checked pattern.

1. If R has no type `impl` member named `next`, the compiler shall report one diagnostic at `EXPR` naming R and the missing `next`. A trait member, struct field or same-named free function does not supply the member.
2. If the selected `next` is inaccessible under 1.2, the compiler shall report one visibility diagnostic at `EXPR` naming `next`.
3. If the accessible `next` has a parameter list that fails 1.3, the compiler shall report one diagnostic at `EXPR` naming `next` and the required sole `&mut Self` parameter.
4. If the accessible `next` satisfies 1.3 but returns a different type from the one required by 1.4, the compiler shall report one diagnostic at `EXPR` stating that the bundled `std.Option<T>` is required and showing the actual return type. If the actual type has the same displayed name, the diagnostic shall distinguish the declarations by origin.
5. If a place with a valid `next` fails the mutable-receiver rules in 2.2, the compiler shall report the existing mutable-receiver diagnostic at `EXPR`.
6. If `ITEM` is resolved and a successfully type-checked `PATTERN` is refutable for it, the compiler shall report the existing `let` refutability diagnostic at `PATTERN`, including a witness.
7. If a non-range for-each header has a `step` clause, the compiler shall give the existing syntax diagnostic at `step` precedence over type-checking diagnostics, subject to the legacy syntax rules in 6.1–6.2.

### Requirement 5: 静的な解決と生成C

**Objective:** 保守者として、暗黙の `next` を既存の直接呼び出しと同じ規則で検査し、生成Cでも呼び出し先を追えるようにしたい。

#### Acceptance Criteria

1. When the compiler resolves an implicit `next`, it shall treat the call as a direct call to the selected type member both in generic-function reentry analysis before C generation and in generated-code reachability analysis. When reporting reentry with different type arguments, the compiler shall identify the for-each header in the call path.
2. When emitting an iterator for-each, the compiler shall emit a direct call to the resolved function for the implicit `next`.
3. The generated C shall contain no function pointer or dispatch table introduced for iterator for-each.

### Requirement 6: 互換性と文書

**Objective:** 保守者として、従来のループをそのまま使え、利用者が新しい反復の書き方を実行例で確かめられるようにしたい。

#### Acceptance Criteria

1. Where the for-each source is an integer range or a fixed-length array, the compiler shall use the existing single-identifier binding, evaluation and diagnostic rules, including `_` as an identifier. A fixed-length array loop shall save the array's value at entry and iterate over that saved value.
2. Where a program has no iterator for-each with an eligible source type as defined in 1.1, the compiler shall match the start version's acceptance or rejection, diagnostic text, order and locations, and the bytes of generated C for accepted programs. This includes unsupported slices, instantiated generic types, and existing range and array forms. In programs using the new feature alongside existing forms, those forms shall follow 6.1.
3. The project shall document iterator for-each in the for-each section of `docs/LANGUAGE_SPEC.md` and in the methods section of `docs/TRAITS.md`, covering the eligible `next` signature, bindings, ownership and termination. The published examples shall include the introduction and at least one rejection each for missing `next`, an immutable source and a refutable pattern.
4. The documentation check shall extract the published accepted examples, compile and run them, and fail if an example is missing or its exit value differs from the stated value.
5. The documentation check shall extract the published rejected examples, compile them, and fail if a required rejection example is missing, compilation succeeds, or the diagnostic count, text or source spans differ from the stated expectations.
