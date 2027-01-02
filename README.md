# Cytlus

[日本語](README.ja.md)

> Safe C for the Real World

Cytlus is an experimental, statically typed language that transpiles to readable standard C. Cytlus defines its own language semantics first; the C backend must preserve them without relying on C undefined behavior.

Cytlus v0.5.0 lets C code [pass buffers and references to Cytlus functions](docs/LANGUAGE_SPEC.md#cからバッファと参照を受け取る). It also adds [repeat literals](docs/LANGUAGE_SPEC.md#同じ値の配列を作る) such as `[0; 64]` and lets you [omit type arguments when constructing enum values](docs/GENERIC_TYPES.md#構築での型引数の省略). See the [release notes](docs/RELEASE-v0.5.0.md). Try [summing lines](examples/sum.cyt) or [echoing UTF-8 text](examples/echo.cyt).

Tuple values, destructuring declarations and assignments, and inclusive integer ranges have passed local validation. Formal approval for these features is pending. [Verification records](.kiro/steering/roadmap.md#phase-5-タプルと閉区間)

The compiler has a working lexer, parser, semantic analyzer, validated-program boundary, C generator, and executable end-to-end tests. The long-term roadmap also includes planned features.

## What works today

| Area | Status | Notes |
|---|---|---|
| Standard I/O | Implemented | `import io;` provides [input and numeric parsing](docs/LANGUAGE_SPEC.md#標準入力), `print`, `println`, `printf` and `sprintf`. |
| Functions and local variables | Implemented | Includes calls, recursion, and forward calls |
| Fixed-width scalar types | Implemented | `i8` to `i64`, `u8` to `u64`, `f32`, `f64`, `bool`, and `Unit` |
| Type checking and inference | Implemented | Includes explicit integer casts with range checks |
| Control flow | Implemented | `if`/`else`, `while`, C-style three-clause `for`, and iteration over Unicode scalar values in `str`, fixed arrays, or integer ranges (`lo..hi` and `lo..=hi`). [For-each loops](docs/LANGUAGE_SPEC.md#範囲と固定長配列のfor-each) |
| Expression evaluation order | Implemented | Required subexpressions are evaluated left to right, each once; short-circuiting is preserved |
| Structs and fixed arrays | Implemented | Fixed arrays have value semantics and can be passed to and returned from functions by value |
| Array slice parameters | Locally validated | Pass arrays of different lengths to one function. Pass `&a[start..end]` to read a range or `&mut a[start..end]` to update that range in place. Generic functions can take `&[T]` or `&mut [T]`, and `for x in xs` visits the elements. [Read-only slices](docs/LANGUAGE_SPEC.md#読み取り専用スライス引数) · [Mutable slices](docs/LANGUAGE_SPEC.md#可変スライス引数) · [Generic slices](docs/LANGUAGE_SPEC.md#要素型によらない関数にスライスを渡す) |
| Tuples | Locally validated | Group two or more values and read elements by position, such as `p.0`. Use `let (a, b) = p;` to declare immutable locals, or `(a, b) = p;` to update distinct mutable locals. [Tuple syntax](docs/LANGUAGE_SPEC.md#タプル値) |
| Bindings and assignment | Implemented | `let` is immutable and `let mut` is mutable; field, element, and whole-array updates follow the root binding. Value parameters are immutable; `&mut T` parameters can update their referents subject to the [move-type restrictions](docs/LANGUAGE_SPEC.md#move型) |
| Structured diagnostics | Implemented | Diagnostics carry source spans and suppress C generation on failure |
| Integer operators | Implemented | Runtime checks stop on overflow, a zero divisor, or signed `MIN / -1` and `MIN % -1` in both output profiles |
| Floating-point fidelity | Implemented | `f32`/`f64` are IEEE binary32/binary64, each operation is rounded, and division by positive or negative zero stops before dividing |
| C identifier safety | Implemented | Source and compiler-generated names avoid supported C reserved-name conflicts |
| Meaning-preserving E2E tests | Implemented | Generated C is compiled and executed with gcc and clang |
| Immutable strings | Implemented | `str` literals with seven escapes, including `\u{...}`, `s.len`, range-checked byte reads `s[i]`, `==`/`!=`, and UTF-8 byte-order comparison with `<`/`<=`/`>`/`>=` and `Ord`. `for c in s` yields Unicode scalar values. [Owned strings](docs/LANGUAGE_SPEC.md#所有文字列) use explicitly freed allocator storage |
| [Borrowed strings](docs/LANGUAGE_SPEC.md#借用文字列) | Implemented | Use `if let` with `s[a..b]` or `strview::from_utf8(&buf)` to read a UTF-8 range without copying. Compare a view with `==` instead of `match`. Rename existing declarations named `strview` to `view_text` or another free name. |
| Characters | Implemented | `char` is one Unicode scalar value. Supports `'a'` literals with `\u{...}` escapes, comparison, `match` ranges, `as` conversion with `u32` and `u8`, `std.char_from_u32`, and `%c` output. [Characters](docs/LANGUAGE_SPEC.md#文字型-char) |
| Calls to external C functions | Implemented | `extern "C" fn` accepts C integer types, floats, compatible structs, handles, buffers, strings, and callbacks. [C interop](docs/C_INTEROP_ACCEPTANCE.md) |
| Functions callable from C | Implemented | `#[export]` publishes a fixed C symbol. `--emit-header <path>` writes its declaration and required type definitions. |
| C-compatible structs | Implemented | `#[repr(C)]` supports fixed-width integers, `bool`, `f32`, `f64`, and nested `#[repr(C)]` structs. |
| Freestanding output | Implemented | `cytlusc --freestanding <source>` emits C that calls the user-defined `cytlus_trap_handler` on a failed check. |
| Modules | Implemented (local feature validation GO; formal approval pending) | Same-directory module loading via top-level `import`, `pub fn` / `pub struct` / `pub enum`, and qualified references `module.item` |
| Unused module code elimination | Implemented (local feature validation GO; formal approval pending) | Functions reach the generated C only when reachable from an `#[export]` function or the public `main`, whether or not they are in the root or imported; other functions are `static` and unused ones are dropped. Types, `extern "C"` declarations and helpers follow the functions kept |
| Array bounds checks | Implemented (local feature validation GO; formal approval pending) | Out-of-range integer constant expressions are compile errors; runtime out-of-range indices stop through the common trap entry |
| `defer` statements | Implemented (local feature validation GO; formal approval pending) | Cleanup actions execute in reverse order at block exit and before `return`. |
| Parameter-only references | Implemented | Use `&T` for reading and `&mut T` for writing. The compiler checks for overlapping borrows. [Reference parameters and C-compatible types](docs/LANGUAGE_SPEC.md#関数引数の参照) |
| Move types | Implemented and locally validated; formal approval pending | `#[move]` structs and structs containing them are consumed by value; use-after-move is rejected. Borrowing and `defer` consumption are supported; no automatic cleanup. See [usage](docs/LANGUAGE_SPEC.md#move型) |
| Byte search | Implemented and locally verified | `import bytes;` provides [`bytes.find`](docs/LANGUAGE_SPEC.md#バイト列の検索), which returns the first matching byte position as `std.Option<i64>`. |
| Byte fill | Implemented and locally verified | `import bytes;` provides [`bytes.fill`](docs/LANGUAGE_SPEC.md#バイト列の初期化), which fills a mutable byte slice (`&mut [u8]`) with a `u8` value in hosted and freestanding profiles. |
| Memory allocation | Implemented | `import alloc;` provides byte buffers from a fixed region (both profiles) or the heap (hosted). Functions take the allocator as an argument, and callers free buffers explicitly. [Allocators](docs/STD.md#メモリの確保) |
| [Owned strings](docs/STD.md#所有文字列) | Implemented | `string.String` provides create, reserve, push, push_char, clear and free through `import string;` in the CLI and library. Cleanup is explicit. |
| [Owned arrays](docs/STD.md#所有配列) | Implemented | `import array;` provides `array.Array<T>`, a growable array of copyable elements, on a fixed region (both profiles) or the heap (hosted). Indexing, slices and `for` loops work as with other sequences. Callers free arrays explicitly. |
| `Option`/`Result` | Implemented | [`std.Option<T>` and `std.Result<T, E>`](docs/LANGUAGE_SPEC.md#標準optionとresult) are available in every file without `import std;` |
| Saturating addition and subtraction | Locally validated | `saturating_add(250u8, 10)` returns `255u8`. Both operations work in constants and at runtime for all eight fixed-width integer types. [Integer limits and examples](docs/LANGUAGE_SPEC.md#上下限で止める飽和加減算) |
| `checked_add`, `checked_sub`, `checked_neg`, `checked_mul`, `checked_div`, `checked_rem` | Implemented. Formal approval is pending. | Use without `import std;` for [checked addition](docs/LANGUAGE_SPEC.md#オーバーフローを値で扱う加算), [subtraction and signed negation](docs/LANGUAGE_SPEC.md#オーバーフローを値で扱う減算と符号反転), [multiplication](docs/LANGUAGE_SPEC.md#オーバーフローを値で扱う乗算), [division](docs/LANGUAGE_SPEC.md#検査付き除算), and [remainder](docs/LANGUAGE_SPEC.md#検査付き剰余). A failed check returns `None()`. |
| Tagged unions and exhaustive match | Implemented and locally validated; formal approval pending | Concrete payloads, expression/statement match, move and observation, modules and defer. The dedicated 32-configuration generated-C matrix and Windows integration passed; technical GO was recorded on 2026-11-16. See [usage and limits](docs/TAGGED_UNIONS.md) |
| Generic structs and enums | Implemented; dedicated matrix validated | Explicit type arguments, omitted arguments in enum constructors, concrete copy/move types, modules, match and defer. The dedicated 32-configuration matrix passed 832 observations. See [usage and limits](docs/GENERIC_TYPES.md) and [integration and review status](.kiro/specs/generic-named-types/verification/task-9.md). Formal approval remains deferred. |
| Generic functions | Locally validated. Formal approval pending | Omit all type arguments to infer them from arguments, as in `first(40, 99)`, or supply them all with `first::<i32>(40, 99)`. [Usage and limits](docs/GENERIC_FUNCTIONS.md) |
| Match patterns | Implemented and locally validated; formal approval pending | Nested variant, tuple, integer and bool literal patterns, `_`, bindings and `\|` alternatives, with exhaustiveness witnesses. See [usage and limits](docs/TAGGED_UNIONS.md#matchのpattern) |
| Traits | Implemented | Trait bounds on generic functions and statically resolved calls such as `Score::<T>::score(value)`. [Usage and limits](docs/TRAITS.md) |

Fixed arrays are copied by value, including every nested dimension. An array-valued expression can initialize a local, an element of another array literal, or a struct field. Each destination receives an independent copy, and the source expression is evaluated once. Fixed arrays can also be passed to and returned from functions by value. Whole-array assignment is supported when the target's root binding is declared with `let mut`; this includes array fields and rows of multidimensional arrays. Array indices must be between 0 and the length minus one. Out-of-range integer constant expressions are compile errors, while runtime out-of-range indices stop through the common trap entry before accessing elements. See [array access](docs/LANGUAGE_SPEC.md#配列アクセス) for details.

Cytlus evaluates required subexpressions from left to right, each once. Call arguments and array-literal elements follow source order; struct-literal field values follow their written order, regardless of the type declaration's field order. Indexing evaluates the array expression before its index, including nested accesses. Every assignment evaluates the target location first, then the complete right-hand-side value, and only then writes to the destination. This applies to scalar, struct, and array assignments, including array self-assignment and element swaps.

These rules also apply inside initializers, arguments, returns, conditions, and expression statements. `&&` and `||` still short-circuit; unselected branches are not evaluated, loop conditions run at each test, and recursion preserves each call's temporary values. A trap or non-returning subexpression prevents later evaluation and the outer operation, call, or store. An [`if` expression](docs/LANGUAGE_SPEC.md#値を返す-if) takes its value from the selected branch, as in `if rush { 120 } else { 80 }`. Array comparisons remain unsupported. See [evaluation order](docs/LANGUAGE_SPEC.md#評価順序) for details.

The detailed roadmap and approval state live in [`.kiro/steering/roadmap.md`](.kiro/steering/roadmap.md) and [`.kiro/specs/`](.kiro/specs/).

## Current generated-C profile

This is the profile implemented now, not the final portability promise.

- **Language level:** Standard C99 or later. The generator intentionally avoids compiler-specific extensions.
- **Environment:** Hosted C by default. Hosted output includes `<stdint.h>`, `<stdio.h>`, `<stdbool.h>`, and `<stdlib.h>`. A hosted `main` returning `i32` also includes `<limits.h>`.
- **Runtime:** No VM, GC, or separately linked Cytlus runtime. Safety checks can emit helper functions and call `abort()`, so "zero runtime overhead" is not a current guarantee.
- **Validation configuration:** CI selects GCC 14 and Clang 18 on Ubuntu 24.04. It runs the full E2E corpus and the evaluation-order harness under C99, C11, C17, and C23 at `-O0` and `-O2` (16 configurations each), and the arithmetic harness under C11 and C23 at `-O0` and `-O2` (eight configurations). Unsupported C23 mode fails CI; test logs are uploaded even on failure. This describes the configured checks, not a successful CI run for this revision. Floating-point qualification has a separate [candidate and release acceptance process](tests/float/README.md). The v0.5.0 release includes the qualification summary for the distributed binaries.
- `cytlusc --freestanding` always includes `<stdint.h>` and `<stdbool.h>`. The generated C may also include `<stddef.h>`, `<limits.h>`, and `<float.h>`, depending on the features used. Your target supplies the trap handler, startup code, and compiler support routines such as `memcpy` and `memset`. [Freestanding output](docs/LANGUAGE_SPEC.md#freestanding向けの出力)
- **Not yet guaranteed:** Proprietary embedded C compilers. These belong to the Phase 3 portable-profile work.

## Build and run

For `.cyt` syntax highlighting, see the [Cytlus extension for Visual Studio Code](editors/vscode/README.md).

Download the Windows x64 ZIP or Linux x64 tar.gz from the [v0.5.0 release](https://github.com/shunniita/cytlus/releases/tag/v0.5.0). Both archives include a quickstart and C interoperability examples.

### Run the Windows x64 ZIP

Extract the ZIP into an empty folder and open PowerShell there. With GCC on your `PATH`, this example uses the bundled `bytes` module to find a newline in three bytes.

```powershell
@'
import bytes;
fn main() -> i32 {
    let data: [u8; 3] = [65, 10, 66];
    let std.Option::Some(i) = bytes.find(&data, 10) else { return 1; };
    return if i == 1 { 0 } else { 2 };
}
'@ | Set-Content -Encoding ascii main.cyt

cmd.exe /d /c ".\cytlusc.exe main.cyt > main.c"
if ($LASTEXITCODE -ne 0) { throw "cytlusc failed" }
gcc -std=c11 main.c -o main.exe
if ($LASTEXITCODE -ne 0) { throw "gcc failed" }
.\main.exe
$LASTEXITCODE
```

The final line prints `0` when the newline is found at index 1. The `cmd.exe` redirection preserves the generated C bytes in both Windows PowerShell and PowerShell 7.

### Prerequisite

Use the current stable Rust toolchain with Cargo to build Cytlus. The example below also uses GCC to compile the generated C.

### Naming

Cytlus stands for **C**-based **Y**et **T**houghtful **L**anguage for **U**niversal **S**ystems.

| Item | Name |
| --- | --- |
| Source files | `.cyt` |
| Compiler | `cytlusc` |
| Reserved, not implemented | `.cytl` (for libraries and similar), the `cytlus` command |

### Build the compiler

```bash
cargo build --release
```

### Transpile Cytlus to C

```bash
# Print generated C to stdout
cargo run --quiet --release --bin cytlusc -- examples/hello.cyt

# Save generated C
cargo run --quiet --release --bin cytlusc -- examples/hello.cyt > output.c
```

### Compile the generated C

```bash
gcc -std=c11 output.c -o program
./program
echo $?
```

The example writes `Hello, world!` and the platform newline to standard output with the bundled `io` module, and `echo $?` shows its exit status, `0`. If the write fails, the exit status is `1`. [Standard output and standard error](docs/LANGUAGE_SPEC.md#標準出力と標準エラーへの出力)

### Read integers from standard input

```bash
./target/release/cytlusc examples/sum.cyt > sum.c
gcc -std=c11 sum.c -o sum
printf '40\n-5\n7' | ./sum
```

The program prints `42`. Each line holds up to eight bytes including the sign, excluding the line ending. The last line needs no newline.


A hosted program starts at a parameterless `main` in the root file. Use `fn main() {}` to exit successfully. An `i32` result is returned to the C runtime when it fits in the target's `int`. Larger or smaller values yield that environment's `EXIT_FAILURE`. Calling `main()` from Cytlus preserves the declared return type and the full value. See [startup and C name collisions](docs/LANGUAGE_SPEC.md#hostedの起動関数).

Compile an external C implementation as a separate translation unit with the same target ABI and link it with the generated C. External names are fixed ASCII identifiers of at most 31 characters and must pass the compiler's C identifier checks. C code must preserve Cytlus's execution assumptions, including the floating-point environment. [Declarations, supported ABI types, and linking](docs/LANGUAGE_SPEC.md#外部c関数の呼び出し)

For example, an external C function can read an initialized `i32` through `&n` (`const int32_t *`) or update it through `&mut n` (`int32_t *`). C may use the pointer only during the call. Cytlus rejects storing or returning a reference. See the [C and Cytlus example](docs/LANGUAGE_SPEC.md#整数を参照で渡す).

To call Cytlus from a C application, mark a top-level function with `#[export]`. Run `cytlusc source.cyt --emit-header cytlus_exports.h` to write the declarations to a header and the generated C to standard output. Include the header in the C application and link the two translation units. The C application can supply the program's `main`. Exported functions can also take a buffer with its length and references to C variables. Buffer elements can be fixed-width integers, `c_char`, or `#[repr(C)]` structs, so C can keep an [array of structs](docs/LANGUAGE_SPEC.md#構造体の配列をcと受け渡す) and lend it to each call. A null reference, a null buffer with a nonzero length, or an invalid length stops the program before the function body runs. A length of zero gives an empty slice, even with a null pointer. See [receiving buffers and references from C](docs/LANGUAGE_SPEC.md#cからバッファと参照を受け取る). [Build and link example](docs/LANGUAGE_SPEC.md#cヘッダーを生成して別翻訳単位から呼ぶ)

To share a struct by value, mark its top-level definition with `#[repr(C)]` and use it in `extern "C"` or `#[export]` signatures. Fields can be fixed-width integers, `bool`, `f32`, `f64`, or other `#[repr(C)]` structs. The generated header includes the definitions needed by exported functions. For structures defined independently in C, match the tag, member names, order, types, and target ABI. Keep `bool` members valid. [C-compatible structs and C-side requirements](docs/LANGUAGE_SPEC.md#reprc構造体)

Place `import <name>;` at the top of the file to load `<name>.cyt` from the root file's directory. Use `pub fn`, `pub struct`, or `pub enum` to expose a declaration. Callers use qualified names such as `geometry.area(...)` or `geometry.Point { ... }`. The bundled `std` module is available without `import std;`; `std` is a reserved module name, so a local `std.cyt` is an error. Compiling the root file (`cytlusc main.cyt`) combines root declarations and reachable code from imported modules into a single standard C translation unit. See [modules](docs/LANGUAGE_SPEC.md#モジュール) for details.

## Validate the repository

The compact runner runs Rust tests, snapshot checks, generated-C tests, floating-point qualification, and the C interop suites in sequence. It also runs the MSVC steps when the Windows tools are available. Full stdout and stderr logs are preserved under `target/test-logs/`. To run the full hosted startup matrix, use `pwsh -NoProfile -File tests/hosted_entry/run.ps1`. See [the evaluation-order harness](tests/evaluation_order/README.md) and [the compile-time functions matrix](tests/compile_time_functions/README.md).

```powershell
pwsh -NoProfile -File tests/run_compact.ps1
```

For host requirements, commands, and separate Windows and Linux qualification results, see [floating-point verification](tests/float/README.md).

CI artifacts preserve the complete tree in a verified, deduplicated tar.gz. See [download and restore instructions](docs/test-evidence.md) for Linux and Windows.

## Compiler structure

```text
Lexer -> Parser -> semantic validation -> ValidatedProgram -> C generator
```

- `src/lexer.rs`: tokenizer
- `src/parser.rs`: parser and AST construction
- `src/semantic.rs` and `src/semantic/`: name resolution and type checking
- `src/validated.rs`: sealed boundary accepted by code generation
- `src/codegen.rs` and `src/codegen/`: C generation
- `tests/`: diagnostics, snapshots, arithmetic checks, and executable E2E tests

## Documentation

- [Product and language direction](.kiro/steering/product.md)
- [Technical policy and validation commands](.kiro/steering/tech.md)
- [Specification roadmap](.kiro/steering/roadmap.md)
- [Feature specifications](.kiro/specs/)

## License

This project is licensed under the [MIT License](LICENSE).

## Owned strings

The following example uses bundled `string` through the normal CLI and library entry points. It prints nothing and exits with 0. `str` and literals pass directly to `strview` parameters without borrowing their variables. `&s` borrows an owned string until the call returns. Appending and reserving within capacity still call the allocator's `resize` once to check its origin. This includes an empty append and a zero increment. Local `alloc.cyt` types and traits differ from the bundled allocator used by `string`. Clearing and freeing do not guarantee zeroing. Secret data may remain. See the [six operations and output example](docs/STD.md#所有文字列) and [cleanup and recovery examples](docs/LANGUAGE_SPEC.md#所有文字列).

<!-- owned-string-example: readme -->
```cytlus
import alloc;
import string;

fn assemble(a: &mut alloc.Fixed) -> std.Result<Unit, alloc.Error> {
    let mut s = string.create(&mut a, 0)?;
    defer string.free(&mut a, s);
    string.push(&mut a, &mut s, "Hello")?;
    string.push_char(&mut a, &mut s, '!')?;
    return if s == "Hello!" { std.Result::<Unit, alloc.Error>::Ok(()) }
        else { std.Result::<Unit, alloc.Error>::Err(alloc.Error::OutOfMemory()) };
}
fn main() -> i32 {
    let mut a = alloc.fixed(16);
    let result = assemble(&mut a);
    alloc.finish(a);
    return if std.is_ok(&result) { 0 } else { 1 };
}
```

<!-- owned-string-result: readme -->
```json
{"profiles": ["hosted", "freestanding"], "exit": 0, "stdout": "", "stderr": ""}
```

## Owned arrays

`import array;` provides `array.Array<T>`, a growable array of copyable elements. The caller passes the source of memory to each operation, so the same function runs on a fixed region or on the heap. This program exits with 30.

<!-- owned-array-example: readme -->
```cytlus
import alloc;
import array;

fn sum_of_squares(a: &mut array.Source<i32>, n: i32) -> std.Result<i32, alloc.Error> {
    let mut xs = array.create(&mut a, 0)?;
    defer array.free(&mut a, xs);
    for i in 0..n { array.push(&mut a, &mut xs, i * i)?; }
    let mut sum = 0;
    for x in xs { sum += x; }
    return std.Result::<i32, alloc.Error>::Ok(sum);
}

fn main() -> i32 {
    let mut a = array.fixed::<i32>(8);
    defer array.finish(a);
    return std.unwrap_or(std.ok(sum_of_squares(&mut a, 5)), -1);
}
```

In hosted output, replace `array.fixed::<i32>(8)` with `array.heap::<i32>()` to use the heap. Elements must satisfy `Copy`. A loop over an array cannot change that array; use an index loop instead. Freeing does not erase the contents. See the [operations and limits](docs/STD.md#所有配列) and [indexing, slices and loops](docs/LANGUAGE_SPEC.md#所有配列).
