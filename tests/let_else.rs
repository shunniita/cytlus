use cytlus::{CompileInput, compile};

fn rejects(source: &str, expected: &[(&str, &str)]) {
    let result = compile(CompileInput {
        source_name: "main.cyt",
        source,
    });
    let diagnostics = result.unwrap_err().diagnostics;
    assert_eq!(
        diagnostics.len(),
        expected.len(),
        "{source}\nActual diagnostics: {diagnostics:#?}"
    );
    for (message, site) in expected {
        assert!(
            diagnostics.iter().any(|d| {
                d.message.contains(message) && &source[d.span.start..d.span.end] == *site
            }),
            "Expected diagnostic containing {:?} at {:?}\nActual diagnostics: {diagnostics:#?}",
            message,
            site
        );
    }
}

// 1. 新しい診断4件と構文拒否

#[test]
fn non_brace_after_else_is_rejected() {
    // Requirements: 1.3
    rejects(
        "enum Option { Some(i32), None } fn f(o: Option) -> i32 { let Option::Some(x) = o else return 0; return x; }",
        &[("expected `{` after `else`, found `return`", "return")],
    );
    rejects(
        "fn f() -> i32 { let x = 1 else return 0; return 1; }",
        &[("expected `{` after `else`, found `return`", "return")],
    );
}

#[test]
fn else_if_is_rejected() {
    // Requirements: 1.3
    rejects(
        "enum Option { Some(i32), None } fn f(o: Option) -> i32 { let Option::Some(x) = o else if true { return 0; } else { return 1; }; return x; }",
        &[("expected `{` after `else`, found `if`", "if")],
    );
}

#[test]
fn missing_semicolon_after_let_else_is_rejected() {
    // Requirements: 1.2
    rejects(
        "enum Option { Some(i32), None } fn f(o: Option) -> i32 { let Option::Some(x) = o else { return 0; } return 1; }",
        &[(
            "expected `;` after the let statement, found `return`",
            "return",
        )],
    );
}

#[test]
fn plain_let_let_mut_and_tuple_let_with_else_are_rejected() {
    // Requirements: 1.5
    rejects(
        "fn f() -> i32 { let x = 1 else { return 0; }; return x; }",
        &[("`let`-`else` requires a refutable pattern", "else")],
    );
    rejects(
        "fn f() -> i32 { let mut x = 1 else { return 0; }; return x; }",
        &[("`let`-`else` requires a refutable pattern", "else")],
    );
    rejects(
        "fn f() -> i32 { let (x, y) = (1, 2) else { return 0; }; return x + y; }",
        &[("`let`-`else` requires a refutable pattern", "else")],
    );
    rejects(
        "fn f() -> i32 { let (x, y): (i32, i32) = (1, 2) else { return 0; }; return x + y; }",
        &[("`let`-`else` requires a refutable pattern", "else")],
    );
}

#[test]
fn c_style_for_initializer_rejects_else_as_semicolon_error() {
    // Requirements: 1.6
    rejects(
        "fn f() { for (let x = 0 else { return; }; x < 10; x += 1) {} }",
        &[("expected `;` after the let statement, found `else`", "else")],
    );
}

#[test]
fn irrefutable_pattern_in_let_else_is_rejected() {
    // Requirements: 2.2
    rejects(
        "enum Boxed { Item(i32) } fn f(b: Boxed) -> i32 { let Boxed::Item(x) = b else { return 0; }; return x; }",
        &[(
            "irrefutable pattern in `let`-`else`: the `else` block can never run",
            "Boxed::Item(x)",
        )],
    );
    rejects(
        "fn f(s: str) -> i32 { let \"a\" | _ = s else { return 0; }; return 1; }",
        &[(
            "irrefutable pattern in `let`-`else`: the `else` block can never run",
            "\"a\" | _",
        )],
    );
}

#[test]
fn fall_through_else_blocks_are_rejected() {
    // Requirements: 3.1, 3.2
    // 空のブロック
    rejects(
        "enum Option { Some(i32), None } fn f(o: Option) -> i32 { let Option::Some(x) = o else {}; return x; }",
        &[(
            "the `else` block of `let`-`else` must end with `return`, `break`, or `continue`",
            "else",
        )],
    );
    // `if` だけで `else` のないもの
    rejects(
        "enum Option { Some(i32), None } fn f(o: Option) -> i32 { let Option::Some(x) = o else { if true { return 0; } }; return x; }",
        &[(
            "the `else` block of `let`-`else` must end with `return`, `break`, or `continue`",
            "else",
        )],
    );
    // ネストしたループの中だけの `break`
    rejects(
        "enum Option { Some(i32), None } fn f(o: Option) -> i32 { let Option::Some(x) = o else { while true { break; } }; return x; }",
        &[(
            "the `else` block of `let`-`else` must end with `return`, `break`, or `continue`",
            "else",
        )],
    );
}

// 2. 既存の規則との相互作用

#[test]
fn break_outside_of_loop_in_else_block() {
    // Requirements: 3.3
    rejects(
        "enum Option { Some(i32), None } fn f(o: Option) -> i32 { let Option::Some(x) = o else { break; }; return x; }",
        &[("`break` outside of a loop", "break")],
    );
}

#[test]
fn return_inside_defer_in_else_block() {
    // Requirements: 3.6
    rejects(
        "enum Option { Some(i32), None } fn f(o: Option) { defer { let Option::Some(x) = o else { return 0; }; } }",
        &[("`return` is not allowed inside `defer`", "return")],
    );
}

#[test]
fn forbidden_exit_in_partial_deferred_branch_keeps_its_own_diagnostic() {
    for (exit, site) in [
        ("return 0;", "return"),
        ("break;", "break"),
        ("continue;", "continue"),
    ] {
        let source = format!(
            "enum E {{ A(i32), B }} fn f(e: E) {{ while true {{ defer {{ let E::A(x) = e else {{ if true {{ {exit} }} }}; }} }} }}"
        );
        rejects(
            &source,
            &[(&format!("`{site}` is not allowed inside `defer`"), site)],
        );
    }
    rejects(
        "enum E { A(i32), B } fn f(e: E) { defer { let E::A(x) = e else { defer { return 0; } }; } }",
        &[
            ("not allowed inside `defer`", "defer"),
            ("not allowed inside `defer`", "return"),
        ],
    );
    rejects(
        "enum E { A(i32), B } fn f(e: E) { defer { let E::A(x) = e else {}; } }",
        &[("must end with", "else")],
    );
}

#[test]
fn later_alternative_binding_shadows_outer_name_during_initialization() {
    for (rhs, fallback) in [("pick(y, e)", "0"), ("e", "y")] {
        let source = format!(
            "enum E {{ A(i32), B(i32), C }} fn pick(v: i32, e: E) -> E {{ return e; }} fn f(e: E, y: i32) -> i32 {{ if true {{ let E::A(x) | E::B(y) = {rhs} else {{ return {fallback}; }}; }} return y; }}"
        );
        rejects(
            &source,
            &[
                ("must be bound in every alternative", "E::B(y)"),
                ("used before it is initialized", "y"),
            ],
        );
    }
}

#[test]
fn binding_name_cannot_be_used_in_rhs_or_else_block() {
    // Requirements: 2.4, 2.5
    // 右辺での束縛名使用
    rejects(
        "enum Option { Some(i32), None } fn f() -> i32 { let Option::Some(x) = Option::Some(x) else { return 0; }; return x; }",
        &[("`x` is used before it is initialized", "x")],
    );
    // else ブロック内での束縛名使用
    rejects(
        "enum Option { Some(i32), None } fn f(o: Option) -> i32 { let Option::Some(x) = o else { return x; }; return x; }",
        &[("`x` is used before it is initialized", "x")],
    );
    // 外側に同名の変数がある場合でも、else ブロック内での束縛名使用は不可
    rejects(
        "enum Option { Some(i32), None } fn f(o: Option) -> i32 { let x: i32 = 42; if true { let Option::Some(x) = o else { return x; }; return x; } return 0; }",
        &[("`x` is used before it is initialized", "x")],
    );
}

#[test]
fn binding_cannot_be_used_after_enclosing_block_ends() {
    // Requirements: 3.5
    rejects(
        "enum Option { Some(i32), None } fn f(o: Option) -> i32 { if true { let Option::Some(x) = o else { return 0; }; } return x; }",
        &[("undefined variable `x`", "x")],
    );
}

#[test]
fn independent_error_in_else_reported_after_pattern_type_error() {
    // Requirements: 2.6
    // パターンの型の誤りの後でも、`else` ブロック内の独立した誤りが報告される
    rejects(
        "enum Option { Some(i32), None } fn f() -> i32 { let Option::Some(x) = 123 else { unknown_function(); return 0; }; return x; }",
        &[
            ("a variant pattern cannot match `i32`", "Option::Some(x)"),
            ("undefined function `unknown_function`", "unknown_function"),
        ],
    );
}

#[test]
fn move_typed_binding_used_twice_reports_use_after_move() {
    // Requirements: 4.5
    rejects(
        "#[move] struct S { n: i32 } enum Opt { Some(S), None } fn consume(s: S) {} fn f(o: Opt) -> i32 { let Opt::Some(s) = o else { return 0; }; consume(s); consume(s); return 0; }",
        &[("use of moved value", "s")],
    );
}

#[test]
fn defer_protected_move_regression() {
    // Requirements: 4.5
    // `defer read(&h); let std.Option::Some(x) = o else { return 0; }; eat(h);`
    // は `else` のない形と同じく "cannot move a value protected by defer" を出す
    let with_else = "import std; #[move] struct Handle { n: i32 } fn read(h: &Handle) {} fn eat(h: Handle) {} fn bad(o: std.Option<i32>, h: Handle) -> i32 { defer read(&h); let std.Option::Some(x) = o else { return 0; }; eat(h); return 0; }";
    let without_else = "import std; #[move] struct Handle { n: i32 } fn read(h: &Handle) {} fn eat(h: Handle) {} fn bad(o: std.Option<i32>, h: Handle) -> i32 { defer read(&h); eat(h); return 0; }";

    let res_with_else = compile(CompileInput {
        source_name: "main.cyt",
        source: with_else,
    });
    let res_without_else = compile(CompileInput {
        source_name: "main.cyt",
        source: without_else,
    });

    let diags_with_else = res_with_else.unwrap_err().diagnostics;
    let diags_without_else = res_without_else.unwrap_err().diagnostics;

    // Both should report "cannot move a value protected by defer"
    assert!(
        diags_with_else
            .iter()
            .any(|d| d.message.contains("cannot move a value protected by defer")),
        "Expected 'cannot move a value protected by defer', got {diags_with_else:#?}"
    );
    assert!(
        diags_without_else
            .iter()
            .any(|d| d.message.contains("cannot move a value protected by defer")),
        "Expected 'cannot move a value protected by defer', got {diags_without_else:#?}"
    );

    // Also verify exact rejects for with_else
    rejects(
        with_else,
        &[("cannot move a value protected by defer", "h")],
    );
}

// 3. E2E 実行検証 (gcc および clang)

fn run_c(source: &str, support: &str, expected_code: i32, extra_flags: &[&str]) {
    let c_code = compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .unwrap_or_else(|d| panic!("{source}\n{d:?}"));

    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("let_else_e2e");
    std::fs::create_dir_all(&dir).unwrap();
    static TEST_COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let id = TEST_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let c_path = dir.join(format!("test_{id}.c"));
    std::fs::write(
        &c_path,
        format!("{c_code}\n#include <stdlib.h>\nvoid cytlus_trap_handler(void) {{ exit(43); }}\n{support}\n"),
    )
    .unwrap();

    let compilers = ["gcc", "clang"];
    for compiler in compilers {
        let exe_path = dir.join(format!("test_{id}_{compiler}.exe"));
        let mut cmd = std::process::Command::new(compiler);
        cmd.args([
            "-std=c99",
            "-pedantic-errors",
            "-Werror=implicit-function-declaration",
            "-Werror=unused-function",
            "-Werror=parentheses",
            "-Werror=unused-label",
        ])
        .args(extra_flags)
        .arg(&c_path)
        .arg("-o")
        .arg(&exe_path);
        let build = cmd
            .output()
            .unwrap_or_else(|e| panic!("failed to run {compiler}: {e}"));
        assert!(
            build.status.success(),
            "{compiler} failed:\nstdout:\n{}\nstderr:\n{}\nC code:\n{c_code}",
            String::from_utf8_lossy(&build.stdout),
            String::from_utf8_lossy(&build.stderr),
        );
        let run = std::process::Command::new(&exe_path)
            .output()
            .unwrap_or_else(|e| panic!("failed to execute {exe_path:?}: {e}"));
        assert_eq!(
            run.status.code(),
            Some(expected_code),
            "execution failed for {compiler}: status={:?}, stderr={}",
            run.status,
            String::from_utf8_lossy(&run.stderr)
        );
    }
}

#[test]
fn generated_c_for_let_else_option_some() {
    // Requirements: 4.2, 5.1
    let source = "import std; fn f(o: std.Option<i32>) -> i32 { let std.Option::Some(v) = o else { return 0; }; return v; } fn main() -> i32 { return f(std.Option::<i32>::Some(1)); }";
    let c = compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .unwrap();
    assert!(c.contains("i32 f(cytlus_generic_enum_0 o) {\n    cytlus_generic_enum_0 cytlus_temp0;\n\n    cytlus_temp0 = o;\n    if (!(cytlus_temp0.cytlus_tag == UINT64_C(1))) {\n        return 0;\n    }\n    const i32 v = cytlus_temp0.cytlus_payload.cytlus_variant_1.cytlus_field_0;\n    (void)v;\n    return v;\n}"));
}

#[test]
fn e2e_introduction_program() {
    // Requirements: 1.1, 2.1, 3.1, 4.1, 4.2, 5.2
    let source = r#"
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
"#;
    run_c(source, "", 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_option_and_result_extraction_return() {
    // Requirements: 2.1, 3.1, 3.4, 4.2, 5.2
    let source = r#"
import std;

fn check_option(o: std.Option<i32>) -> i32 {
    let std.Option::Some(v) = o else { return -1; };
    return v * 2;
}

fn check_result(r: std.Result<i32, i32>) -> i32 {
    let std.Result::Ok(v) = r else { return -2; };
    return v + 10;
}

fn main() -> i32 {
    if check_option(std.Option::<i32>::Some(21)) != 42 { return 1; }
    if check_option(std.Option::<i32>::None()) != -1 { return 2; }
    if check_result(std.Result::<i32, i32>::Ok(32)) != 42 { return 3; }
    if check_result(std.Result::<i32, i32>::Err(99)) != -2 { return 4; }
    return 0;
}
"#;
    run_c(source, "", 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_loops_break_continue_while() {
    // Requirements: 3.1, 3.3, 4.2, 5.2
    let source = r#"
import std;

fn main() -> i32 {
    let mut i = 0;
    let mut sum = 0;
    while i < 10 {
        i += 1;
        let mut opt = std.Option::<i32>::None();
        if i % 2 == 0 {
            opt = std.Option::<i32>::Some(i);
        }
        let std.Option::Some(v) = opt else { continue; };
        if v >= 8 { break; }
        sum += v;
    }
    if sum != 12 { return 1; }

    let mut j = 0;
    let mut count = 0;
    while j < 10 {
        j += 1;
        let mut opt = std.Option::<i32>::None();
        if j <= 5 {
            opt = std.Option::<i32>::Some(j);
        }
        let std.Option::Some(_) = opt else { break; };
        count += 1;
    }
    if count != 5 { return 2; }
    return 0;
}
"#;
    run_c(source, "", 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_loops_break_continue_c_for() {
    // Requirements: 3.1, 3.3, 4.2, 5.2
    let source = r#"
import std;

fn main() -> i32 {
    let mut sum = 0;
    for (let mut i = 0; i < 10; i += 1) {
        let mut opt = std.Option::<i32>::None();
        if i % 2 == 1 {
            opt = std.Option::<i32>::Some(i);
        }
        let std.Option::Some(v) = opt else { continue; };
        if v > 5 { break; }
        sum += v;
    }
    if sum != 9 { return 1; }

    let mut hits = 0;
    for (let mut i = 0; i < 10; i += 1) {
        let mut opt = std.Option::<i32>::None();
        if i < 4 {
            opt = std.Option::<i32>::Some(i);
        }
        let std.Option::Some(_) = opt else { break; };
        hits += 1;
    }
    if hits != 4 { return 2; }
    return 0;
}
"#;
    run_c(source, "", 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_loops_break_continue_range_for() {
    // Requirements: 3.1, 3.3, 4.2, 5.2
    let source = r#"
import std;

fn main() -> i32 {
    let mut sum = 0;
    for i in 0..10 {
        let mut opt = std.Option::<i32>::None();
        if i % 2 == 0 {
            opt = std.Option::<i32>::Some(i);
        }
        let std.Option::Some(v) = opt else { continue; };
        if v >= 6 { break; }
        sum += v;
    }
    if sum != 6 { return 1; }

    let mut count = 0;
    for i in 0..10 {
        let mut opt = std.Option::<i32>::None();
        if i < 3 {
            opt = std.Option::<i32>::Some(i);
        }
        let std.Option::Some(_) = opt else { break; };
        count += 1;
    }
    if count != 3 { return 2; }
    return 0;
}
"#;
    run_c(source, "", 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_pattern_nested() {
    // Requirements: 2.1, 4.1, 4.2, 5.2
    let source = r#"
import std;

fn unwrap_nested(o: std.Option<std.Option<i32>>) -> i32 {
    let std.Option::Some(std.Option::Some(v)) = o else { return -1; };
    return v;
}

fn main() -> i32 {
    if unwrap_nested(std.Option::<std.Option<i32>>::Some(std.Option::<i32>::Some(42))) != 42 { return 1; }
    if unwrap_nested(std.Option::<std.Option<i32>>::Some(std.Option::<i32>::None())) != -1 { return 2; }
    if unwrap_nested(std.Option::<std.Option<i32>>::None()) != -1 { return 3; }
    return 0;
}
"#;
    run_c(source, "", 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_pattern_tuple() {
    // Requirements: 2.1, 4.1, 4.2, 5.2
    let source = r#"
fn check_tuple(t: (i32, i32)) -> i32 {
    let (1, x) = t else { return -1; };
    return x;
}

fn main() -> i32 {
    if check_tuple((1, 42)) != 42 { return 1; }
    if check_tuple((2, 42)) != -1 { return 2; }
    return 0;
}
"#;
    run_c(source, "", 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn or_pattern_binds_from_the_first_matching_alternative() {
    let source = r#"
fn select(t: (i32, i32, i32)) -> i32 {
    let (0, x, _) | (_, 1, x) = t else { return -1; };
    return x;
}
fn main() -> i32 {
    if select((0, 7, 9)) != 7 { return 1; }
    if select((2, 1, 9)) != 9 { return 2; }
    if select((0, 1, 9)) != 1 { return 3; }
    if select((2, 7, 9)) != -1 { return 4; }
    return 0;
}
"#;
    run_c(source, "", 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn flat_tuple_alternatives_reach_the_pattern_check() {
    rejects(
        "fn f(t: (i32, i32)) -> i32 { let (p, q) | (q, p) = t else { return -1; }; return p; }",
        &[(
            "irrefutable pattern in `let`-`else`: the `else` block can never run",
            "(p, q) | (q, p)",
        )],
    );
}

#[test]
fn e2e_pattern_annotated() {
    // Requirements: 1.1, 2.1, 2.3, 4.1, 4.2, 5.2
    let source = r#"
import std;

fn main() -> i32 {
    let o = std.Option::<i32>::Some(42);
    let std.Option::Some(v): std.Option<i32> = o else { return 1; };
    if v != 42 { return 2; }
    return 0;
}
"#;
    run_c(source, "", 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_pattern_binding_free() {
    // Requirements: 2.1, 4.1, 4.2, 4.4, 5.2
    let source = r#"
import std;

fn ensure_none(o: std.Option<i32>) -> i32 {
    let std.Option::None() = o else { return -1; };
    return 0;
}

fn main() -> i32 {
    if ensure_none(std.Option::<i32>::None()) != 0 { return 1; }
    if ensure_none(std.Option::<i32>::Some(10)) != -1 { return 2; }
    return 0;
}
"#;
    run_c(source, "", 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_pattern_integer_and_range() {
    // Requirements: 2.1, 4.1, 4.2, 5.2
    let source = r#"
fn check_exact(n: i32) -> i32 {
    let 7 = n else { return -1; };
    return 0;
}

fn check_range(n: i32) -> i32 {
    let 10..=20 = n else { return -1; };
    return 0;
}

fn main() -> i32 {
    if check_exact(7) != 0 { return 1; }
    if check_exact(8) != -1 { return 2; }
    if check_range(15) != 0 { return 3; }
    if check_range(9) != -1 { return 4; }
    if check_range(21) != -1 { return 5; }
    return 0;
}
"#;
    run_c(source, "", 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_pattern_bool() {
    // Requirements: 2.1, 4.1, 4.2, 5.2
    let source = r#"
fn check_bool(b: bool) -> i32 {
    let true = b else { return -1; };
    return 0;
}

fn main() -> i32 {
    if check_bool(true) != 0 { return 1; }
    if check_bool(false) != -1 { return 2; }
    return 0;
}
"#;
    run_c(source, "", 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_pattern_string_literal_no_other_comparisons() {
    // Requirements: 2.1, 4.1, 4.2, 5.1, 5.2
    let source = r#"
fn check_string(s: str) -> i32 {
    let "hello" = s else { return -1; };
    return 0;
}

fn main() -> i32 {
    if check_string("hello") != 0 { return 1; }
    if check_string("world") != -1 { return 2; }
    return 0;
}
"#;
    run_c(source, "", 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_defers_order_on_return() {
    // Requirements: 3.1, 3.4, 4.3, 5.2
    let source = r#"
import std;
extern "C" fn log_val(v: i32);
extern "C" fn get_log() -> i32;

fn test_return() -> i32 {
    defer log_val(1);
    let o = std.Option::<i32>::None();
    let std.Option::Some(_) = o else {
        defer log_val(2);
        return 0;
    };
    return 0;
}

fn main() -> i32 {
    test_return();
    if get_log() != 21 { return 1; }
    return 0;
}
"#;
    let support = r#"
static int log_state = 0;
void log_val(int v) { log_state = log_state * 10 + v; }
int get_log(void) { return log_state; }
"#;
    run_c(source, support, 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_defers_order_on_break_and_continue() {
    // Requirements: 3.1, 3.3, 4.3, 5.2
    let source = r#"
import std;
extern "C" fn log_val(v: i32);
extern "C" fn get_log() -> i32;
extern "C" fn reset_log();

fn test_break() {
    while true {
        defer log_val(1);
        let o = std.Option::<i32>::None();
        let std.Option::Some(_) = o else {
            defer log_val(2);
            break;
        };
    }
}

fn test_continue() {
    let mut i = 0;
    while i < 1 {
        i += 1;
        defer log_val(3);
        let o = std.Option::<i32>::None();
        let std.Option::Some(_) = o else {
            defer log_val(4);
            continue;
        };
    }
}

fn main() -> i32 {
    test_break();
    if get_log() != 21 { return 1; }
    reset_log();
    test_continue();
    if get_log() != 43 { return 2; }
    return 0;
}
"#;
    let support = r#"
static int log_state = 0;
void log_val(int v) { log_state = log_state * 10 + v; }
int get_log(void) { return log_state; }
void reset_log(void) { log_state = 0; }
"#;
    run_c(source, support, 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_rhs_evaluated_exactly_once() {
    // Requirements: 4.1, 5.2
    let source = r#"
import std;
extern "C" fn count_rhs() -> i32;
extern "C" fn get_rhs_count() -> i32;

fn test_match() -> i32 {
    let std.Option::Some(x) = std.Option::<i32>::Some(count_rhs()) else { return -1; };
    return x;
}

fn counted_none() -> std.Option<i32> {
    count_rhs();
    return std.Option::<i32>::None();
}

fn test_no_match() -> i32 {
    let std.Option::Some(x) = counted_none() else { return -2; };
    return x;
}

fn main() -> i32 {
    let val = test_match();
    if val != 1 { return 1; }
    if get_rhs_count() != 1 { return 2; }

    let err = test_no_match();
    if err != -2 { return 3; }
    if get_rhs_count() != 2 { return 4; }

    return 0;
}
"#;
    let support = r#"
static int rhs_counter = 0;
int count_rhs(void) { return ++rhs_counter; }
int get_rhs_count(void) { return rhs_counter; }
"#;
    run_c(source, support, 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_rhs_trap_stops_before_else_block() {
    // Requirements: 4.4, 5.2
    let source = r#"
import std;
extern "C" fn setup_trap();
extern "C" fn side_effect();

fn main() -> i32 {
    setup_trap();
    let arr: [std.Option<i32>; 1] = [std.Option::<i32>::None()];
    let idx = 5;
    let std.Option::Some(x) = arr[idx] else {
        side_effect();
        return 0;
    };
    return x;
}
"#;
    let support = r#"
#include <signal.h>
void side_effect(void) { exit(45); }
static void stop(int sig) { (void)sig; exit(43); }
void setup_trap(void) {
    if (signal(SIGABRT, stop) == SIG_ERR) exit(44);
}
"#;
    run_c(source, support, 43, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_move_typed_binding_passed_to_consumer() {
    // Requirements: 4.5, 5.2
    let source = r#"
#[move]
struct Resource {
    id: i32,
}

enum Container {
    Full(Resource),
    Empty,
}

fn consume(r: Resource) -> i32 {
    return r.id;
}

fn extract(c: Container) -> i32 {
    let Container::Full(r) = c else { return -1; };
    return consume(r);
}

fn main() -> i32 {
    let res = Resource { id: 42 };
    if extract(Container::Full(res)) != 42 { return 1; }
    if extract(Container::Empty()) != -1 { return 2; }
    return 0;
}
    "#;
    run_c(source, "", 0, &["-Wall", "-Wextra", "-Werror"]);
}
