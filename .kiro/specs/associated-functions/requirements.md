# Requirements Document

## Project Description (Input)

### 誰の問題か

型の生成や変換を担う関数を、型と同じ場所にまとめたい Cytlus の利用者。

### 現状

`impl TYPE { … }` に書けるのは、第1引数が `Self`、`&Self`、`&mut Self` または対象型名での同等の形を取る関数だけである。これらは `p.f(args)` で呼べる。レシーバを取らない生成関数を書くには、トップレベル関数を作るか、トレイトを宣言して `Build::<Point>::new(args)` のように呼ぶ。型に `new` がない状態で `Point::new()` と書くと「`Point` is a struct, not an enum」が出る。

### 何を変えるか

型の `impl` にレシーバのない関連関数を書き、`Point::new(args)` で呼べるようにする。既存のレシーバ付き関数も `Point::coordinate(&p)` のように、第1引数を明示して呼べる。直接importした公開型の公開関数には `module.Point::new(args)` を使う。実装ブロック内では `Self::new(args)` で実装対象の型の関数を呼べる。呼び出し先はコンパイル時に決まり、生成Cでは直接呼ぶ。

## Introduction

次の例の終了値は42である。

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

`Point::new(42)` は座標42の点を作る。`Point::origin()` は `Self::new(0)` で原点を作る。`Point::coordinate(&p)` は `&p` を明示して座標を読み、`origin.coordinate()` は原点を暗黙に共有借用する。42 - 0 = 42 である。

## Boundary Context

- **In scope**: 型仮引数のない構造体・列挙型の `impl TYPE { … }` における関連関数の宣言、`TYPE::f(args)`・`module.TYPE::f(args)`・実装ブロック内の `Self::f(args)` による型の関数の呼び出し、パス呼び出しでのレシーバの明示、列挙子と型の関数の名前の衝突。
- **Out of scope**: `Box::<i32>::new()` のような汎用名前付き型へのパス呼び出し、汎用型や具体化した汎用型への型の `impl`、`impl<T>`、型の関数の型仮引数や呼び出し時の型引数、境界付きの型仮引数を介したトレイト関数の呼び出し `T::f()`、パスや型引数の新たな推論、定数式での型の関数の呼び出し。
- **Adjacent expectations**: `method-syntax` の要件1.2を要件1で置き換え、同仕様の要件2.3・2.4で扱う型の関数の候補をレシーバ付き関数に限る。トレイトの宣言・実装・境界・パス呼び出し、列挙子の構築とパターンは既存規則に従う。引数の評価順序、copy/move、参照引数、`defer`、到達可能性、生成Cの名前の安全性も既存規則に従う。[method-syntax](../method-syntax/requirements.md)・[trait-bounds](../trait-bounds/requirements.md)

## Requirements

### Requirement 1: 関連関数の宣言

**Objective:** 利用者として、生成関数などレシーバを必要としない関数を、対象の型の実装ブロックに定義したい。

#### Acceptance Criteria

1. When a function in a type `impl` satisfies the other declaration rules, the compiler shall accept it without requiring a first parameter of the implementing type or of a reference to that type. This permits both zero-parameter and receiverless parameterized functions.
2. When the first parameter has type `Self`, `&Self` or `&mut Self`, or the equivalent form written with the implementing type's name, the compiler shall classify the function as a receiver function for dot-call lookup.
3. The compiler shall apply the existing type `impl` rules for eligible types, declaration forms, `Self` in types, public signatures and uniqueness within the type to every member, and shall check every member body, including unreachable bodies.
4. When resolving `x.f(args)`, the compiler shall consider only receiver functions of the type as inherent method candidates. A receiverless `f` shall leave the existing trait lookup and field fallback available. Once a receiver function is selected, the compiler shall report visibility and argument errors for that function without resuming lookup.
5. When resolving a bare call `f(args)`, the compiler shall use the existing name lookup rules, which exclude type `impl` members.

### Requirement 2: 型の関数のパス呼び出し

**Objective:** 利用者として、型名または `Self` を指定して型の関数を呼び、レシーバ付き関数には第1引数を自分で渡したい。

#### Acceptance Criteria

1. When resolving a parenthesized `TYPE::NAME(ARGS)` or `module.TYPE::NAME(ARGS)` with no type arguments, the compiler shall first apply the existing trait path rules in 3.4 and, for a type path, resolve the type name under the ordinary type-name rules. Subject to 3.2, it shall match both associated and receiver functions by resolved type identity and name. If the name resolves to a type parameter, the compiler shall report the existing `cannot construct opaque type parameter` diagnostic at declaration time. The match shall use neither a same-named concrete type nor a type obtained by instantiation.
2. When resolving `module.TYPE::NAME(ARGS)`, the compiler shall apply the existing direct-import rules to the qualified type name. Access from another module to a matching function shall require both the type and the function to be public.
3. If 2.2 rejects a private type, the compiler shall report the existing type visibility diagnostic at the qualified type name. If the type is public and the matching function is private, the compiler shall report exactly one visibility diagnostic at `NAME` with the wording “function `NAME` is not public in module `module`”. Independent argument errors shall still be reported. For example, `support.Point::read(missing)` shall also report the undefined name at `missing`.
4. When an unqualified `Self::NAME(ARGS)` with no type arguments occurs in a type or trait `impl`, the compiler shall look up `NAME` in the implementing type's own `impl`. On a match, it shall check access from the calling module. With no match, it shall report the existing contextual diagnostic at `Self`. `module.Self` shall use the ordinary qualified type-name rules. `Self { … }`, patterns, paths without call parentheses and paths with type arguments shall follow the existing rules for those forms.
5. When a path matches a type `impl` function, the compiler shall check the explicit arguments and the return value under the ordinary call rules. The argument count shall include the first argument of a receiver function. For `read` with a first parameter of type `&Self`, `Point::read(&p)` shall be accepted for an otherwise valid local `p`, and `Point::read(p)` shall receive the ordinary reference-argument diagnostic. Ordinary rules for forwarding references shall also apply.
6. When a type function path call runs, the program shall evaluate each argument once, from left to right, and shall skip the remaining arguments if evaluation stops. For all path forms in `defer` and `errdefer`, argument evaluation shall begin when the cleanup runs. The existing cleanup protection rules shall apply.
7. When a type function path call appears in a generic function body, the compiler shall check it at declaration time. When a call chain through a type function path returns to the same generic function, the compiler shall allow re-entry with the same type arguments and reject re-entry with different type arguments. The rejection shall include the spelling and source location of the intervening path call in the diagnostic chain.
8. If a type function path call occurs in a constant context, including a `const` initializer, an array length or a `const fn` body, the compiler shall reject it under the existing constant-expression rules.

### Requirement 3: 列挙子と既存のパスの解決

**Objective:** 利用者として、列挙子の構築とパターンを従来どおり書き、同じパスが関数と列挙子の両方を指す状況を避けたい。

#### Acceptance Criteria

1. If a function in an enum's type `impl` has the same name as any variant of that enum, the compiler shall report one diagnostic for the collision at the function name, including when the function is unreachable or has a receiver.
2. When `E::V(ARGS)` or `module.E::V(ARGS)` names an enum variant under the existing constructor rules, the compiler shall keep resolving it as that constructor and apply the existing constructor checks, including for an invalid argument count or type. Inside `impl E`, this rule still applies to `E::V(ARGS)`. The distinct form `Self::V(ARGS)` follows 2.4.
3. When a path occurs in a pattern or a path expression lacks call parentheses, the compiler shall apply the existing rules for that form.
4. When the existing trait path rules claim a path, the compiler shall keep those rules, including for `TRAIT::<TYPE>::NAME(ARGS)` and for an incorrect number of trait type arguments. The type function lookup in Requirement 2 shall search only the type's own `impl` functions.
5. When unqualified `Self` appears in a path outside an `impl`, the compiler shall use the ordinary type-name rules, including existing enum constructor behavior for a type named `Self`.
6. When a path has no matching type `impl` function under Requirement 2, the compiler shall preserve the result and diagnostic sequence of the existing rules. For the contextual form in 2.4, the compiler shall preserve the contextual `Self` diagnostic and its existing diagnostic sequence.

### Requirement 4: 静的な解決と生成C

**Objective:** 利用者として、パス呼び出しを直接のC関数呼び出しに変換し、使用する型の関数だけを生成してほしい。

#### Acceptance Criteria

1. When a type function path call is emitted, the generated C shall call the selected function directly, without introducing a function pointer, dispatch table, or run-time type check for the call.
2. The compiler shall follow static calls from the existing output entry points and emit exactly one C definition for each reached type `impl` function, including a function reached by both a path call and a dot call.
3. When no static call chain from the existing output entry points reaches a type `impl` function, the compiler shall omit its C definition, including for a public function.
4. When a program uses functions with the same name on different types, on types with the same name in different modules, or in a type `impl` and a top-level or trait function, the generated C shall give the distinct functions collision-free names.

### Requirement 5: 互換性と文書

**Objective:** 保守者として、既存プログラムの振る舞いを維持し、利用者が検証済みの文書で新しい呼び出し方を確かめられるようにしたい。

#### Acceptance Criteria

1. When a program has no path matching a type `impl` function under Requirement 2, no declaration newly allowed by 1.1, and no collision under 3.1, the compiler shall preserve acceptance, diagnostic count, wording, order and source spans, and byte-identical generated C in hosted and freestanding profiles. The comparison shall use start commit `0582f2fae2df50e94b453ce927086d46b4339ab4`. The match exception includes paths rejected by the subsequent visibility or argument checks.
2. If a legacy program still fails for the same unresolved path under 3.6, the compiler shall preserve the exact diagnostics. For example, with no matching member, `Point::new()` shall report “`Point` is a struct, not an enum” at `Point`, including the same diagnostic at the qualified type name for a public imported struct, and `E::f()` shall report “enum `E` has no variant `f`” at `f` for a visible enum with neither a variant nor a type `impl` function named `f`.
3. When a legacy path matches a type `impl` function under Requirement 2, the compiler shall replace diagnostics attributable to the old interpretation of that path and its arguments with the result of the function's access and call checks. Independent argument errors and diagnostics outside the affected path and arguments shall be preserved under their existing rules.
4. When 1.1 permits a previously rejected declaration, the compiler shall drop its old first-parameter diagnostic and check the declaration and body normally.
5. The following accepted examples shall each compile with zero warnings under the existing E2E warning flags and return the stated exit status in all 32 combinations of GCC and Clang, C99, C11, C17 and C23, `-O0` and `-O2`, and hosted and freestanding profiles.

   | Example | Expected exit status |
   | --- | --- |
   | Introduction: create the point and origin, then subtract their coordinates using an explicit receiver and a dot call | 42 |
   | Direct import: create the point with `support.Point::new(42)` and read it with `support.Point::read(&p)` | 42 |
   | Trait `impl`: call the implementing type's own `Self::value()` to return the value 42 | 42 |
   | Enum: construct `E::V(42)` and obtain its payload through a distinct type function and a variant pattern | 42 |

6. The project shall update the type function and method sections of `docs/TRAITS.md` and `docs/LANGUAGE_SPEC.md` and the applicable unsupported-feature entries. The sections shall describe receiver forms written with `Self` or the implementing type's name. Both documents shall include or link to the accepted examples in 5.5 and checked rejection examples covering at least an enum collision, a missing explicit reference argument, a private imported function and an unmatched `Self::` path in an `impl`. The checks shall verify the stated exit status for each accepted example and the exact diagnostic count, order, wording and highlighted source range for each rejected example.
