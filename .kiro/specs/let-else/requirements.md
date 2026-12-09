# Requirements Document

## Project Description (Input)

### 誰の問題か

`Option` や `Result`、タグ付きunionの値から中身を取り出し、取り出せなければ関数やループを抜けたい利用者。

### 現状

`let` のパターンは反駁不能でなければならない（`docs/LANGUAGE_SPEC.md`「反駁不能性の要件」）。`let P = e else { .. }` は「対象外の構文位置」に挙げられており、入力すると `error: expected `;` after the let statement, found `else`` になる。中身を取り出して早期に抜けるには、次のように `match` で包んで、取り出した値を外側の可変変数へ書き戻す必要がある。

```cytlus
let mut v: i32 = 0;
match (o) {
    Option::Some(x) => { v = x; },
    _ => { return 0; },
}
```

### 何を変えるか

`let P = e else { block };`（let-else）を導入する。右辺を1回だけ評価し、値が `P` にマッチすれば `P` の束縛を後続の文で使える。マッチしなければ `else` ブロックを実行し、そのブロックは必ず `return`・`break`・`continue` で外へ抜ける。let-else を使わない既存プログラムの受理・診断・生成Cはバイト単位で維持する。

## Introduction

次の例の終了値は0である。

```cytlus
import std;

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

意味は、次の `match` 文で `P` の束縛を `match` の後ろまで延ばしたものと同じである。

```cytlus
match (e) {
    P => { /* 束縛を後続の文で使う */ },
    _ => { block },
}
```

## Requirements

### Requirement 1: 構文

**Objective:** 利用者として、反駁可能なパターンを `let` に書き、マッチしないときの処理を `else` ブロックに書きたい。

#### Acceptance Criteria

1. The parser shall accept `let PATTERN = EXPR else BLOCK;` and `let PATTERN: TYPE = EXPR else BLOCK;` in statement position inside a block, where PATTERN is any pattern accepted by a `match` arm except the forms listed in 1.5.
2. The parser shall require `;` after the `else` block and report the existing diagnostic `expected `;` after the let statement, found `…`` when it is missing.
3. When `else` is followed by anything other than `{` (including `else if`), the parser shall report one diagnostic at that token.
4. When EXPR is an `if` expression with its own `else`, the parser shall attach that `else` to the `if` expression; a following `else BLOCK` belongs to the let-else.
5. When a `let` statement in a block whose binding is a plain name (`let x`, `let mut x`) or a flat tuple of names (`let (a, b)`) is followed by `else { … };`, the compiler shall report exactly one diagnostic stating that let-else requires a refutable pattern, at the `else` token, keep the binding declared, and continue parsing after the `;`. `let mut PATTERN` keeps today's diagnostic at the pattern.
6. The compiler shall not accept let-else in the initialization clause of a C-style `for` or in any position where a pattern `let` is not accepted today; those positions shall keep today's diagnostics (for the `for` initializer: `expected `;` after the let statement, found `else``).
7. Where the source contains no let-else, the parser shall produce the same AST and diagnostics as before this feature.

### Requirement 2: 型とパターンの検査

**Objective:** 利用者として、let-else のパターンが `match` の腕と同じ規則で検査されてほしい。

#### Acceptance Criteria

1. The compiler shall check the pattern against the type of EXPR (or TYPE when annotated) with the same type and binding rules and diagnostics as a pattern `let` with the same pattern, except for refutability (2.2). As for a pattern `let`, unreachable `|` alternatives are not reported.
2. When the pattern is irrefutable for the subject type, the compiler shall report exactly one diagnostic stating that the `else` block can never run, at the pattern, using the same coverage analysis as `let` irrefutability.
3. When TYPE is given, the compiler shall check EXPR against TYPE as for a plain pattern `let` with an annotation.
4. The bindings introduced by the pattern shall be immutable and shall be visible in the statements after the let-else until the end of the enclosing block. In EXPR and in the `else` block, a use of a binding's name shall get the same diagnostic as a use of a pattern `let` binding inside its own right-hand side, even when an outer variable has the same name. (This intentionally rejects `let Some(n) = f(n) else { return n; };`; it keeps one rule for both positions.)
5. When a binding name conflicts with an existing name, the compiler shall report the same diagnostic as a pattern `let` with the same pattern.
6. When the pattern or EXPR has an error, the compiler shall still analyse the `else` block and the later statements, and shall not report follow-up diagnostics caused only by the failed let-else.

### Requirement 3: `else` ブロックは外へ抜ける

**Objective:** 利用者として、マッチしなかったときに束縛のない状態で後続の文へ進むことがないと保証されたい。

#### Acceptance Criteria

1. The compiler shall accept the `else` block only when every path through it ends with `return`, `break`, or `continue`, judged by a syntactic rule: a block leaves when one of its statements is `return`, `break`, or `continue`, an `if` with `else` whose both branches leave, or a `match` whose every arm leaves. `break` and `continue` inside a loop nested in the `else` block do not count.
2. When the `else` block can fall through, the compiler shall report exactly one diagnostic at the `else` keyword stating that the block must end with `return`, `break`, or `continue`.
3. `break` and `continue` in the `else` block shall follow the existing loop-control rules: they target the innermost loop enclosing the let-else, and outside a loop they get the existing diagnostic.
4. `return` in the `else` block shall be checked against the enclosing function's return type as any other `return`.
5. The `else` block shall be a new scope; names declared in it are not visible after the let-else.
6. Inside a `defer` body, `return`, `break`, and `continue` in the `else` block shall keep the existing "not allowed inside `defer`" diagnostics; the fall-through diagnostic of 3.2 shall not be reported in addition for the same block.

### Requirement 4: 評価と実行時の動作

**Objective:** 利用者として、右辺の評価回数と `defer` の実行が `match` と同じであってほしい。

#### Acceptance Criteria

1. The generated program shall evaluate EXPR exactly once, before testing the pattern.
2. When the value matches, the program shall bind the pattern's bindings from that value and continue with the next statement without running the `else` block.
3. When the value does not match, the program shall run the `else` block; defers registered before the let-else and in the `else` block shall run as for the same `return`, `break`, or `continue` elsewhere.
4. When the evaluation of EXPR traps, the program shall stop before testing the pattern, as for any statement.
5. Move-typed values in EXPR and in the bindings shall follow the same move, initialization, and use-after-move rules as the equivalent `match` in the Introduction, with the bindings available after the let-else.

### Requirement 5: 互換性と文書

**Objective:** 保守者として、既存のプログラムと文書が壊れないことを確かめたい。

#### Acceptance Criteria

1. Where a program contains no let-else, the compiler shall produce byte-identical C and identical diagnostics compared with the version before this feature.
2. The generated C for let-else shall compile with the project's E2E C compilers and flags without warnings.
3. `docs/LANGUAGE_SPEC.md` shall describe let-else (syntax, pattern rules, the `else` block rule, evaluation, scope of bindings, rejected forms with their exact diagnostics) and remove it from the list of unsupported positions; every example shall be checked by a script under `tests/let_else/`.
