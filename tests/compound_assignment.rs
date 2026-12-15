use cytlus::{CompileInput, TargetProfile, compile, compile_with_profile};

fn rejects(source: &str, expected: &[(&str, &str)]) {
    let result = compile(CompileInput {
        source_name: "main.cyt",
        source,
    });
    let diagnostics = match result {
        Ok(_) => panic!("{source}\nExpected failure, but compilation succeeded!"),
        Err(failure) => failure.diagnostics,
    };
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

fn accepts(source: &str) {
    let result = compile(CompileInput {
        source_name: "main.cyt",
        source,
    });
    assert!(
        result.is_ok(),
        "{source}\nExpected compilation to succeed, but got: {result:#?}"
    );
}

#[test]
fn immutable_local_is_rejected() {
    rejects(
        "fn main() { let x = 1; x += 1; }",
        &[("cannot assign to immutable variable `x`", "x")],
    );
}

#[test]
fn field_of_immutable_local_is_rejected() {
    rejects(
        "struct S { a: i32 } fn main() { let s = S { a: 1 }; s.a += 1; }",
        &[(
            "cannot assign to a field or element of immutable variable `s`",
            "s.a",
        )],
    );
}

#[test]
fn parameter_is_rejected() {
    rejects(
        "fn f(x: i32) { x += 1; }",
        &[(
            "cannot assign to parameter `x`; parameters are immutable",
            "x",
        )],
    );
}

#[test]
fn field_of_parameter_is_rejected() {
    rejects(
        "struct S { a: i32 } fn f(s: S) { s.a += 1; }",
        &[(
            "cannot assign to a field or element of parameter `s`; parameters are immutable",
            "s.a",
        )],
    );
}

#[test]
fn mutable_reference_parameter_is_accepted() {
    accepts("fn f(x: &mut i32) { x += 1; }");
}

#[test]
fn non_place_left_hand_side_is_rejected() {
    rejects(
        "fn f() -> i32 { return 1; } fn main() { f() += 1; }",
        &[("invalid left-hand side of assignment", "f()")],
    );
    rejects(
        "fn main() { (1) += 1; }",
        &[("invalid left-hand side of assignment", "1")],
    );
}

#[test]
fn parenthesized_place_is_accepted() {
    accepts("fn main() { let mut x = 1; (x) += 1; }");
}

#[test]
fn string_indexing_cannot_be_assigned() {
    rejects(
        "fn main() { let mut s = \"hello\"; s[0] += 1; }",
        &[("the bytes and length of a `str` cannot be assigned", "s[0]")],
    );
}

#[test]
fn float_remainder_is_rejected() {
    rejects(
        "fn main() { let mut x = 1.0; x %= 1.0; }",
        &[("`%` does not accept `f64`", "%=")],
    );
}

#[test]
fn bool_compound_add_matches_plain_add() {
    // Both left and right operands report `+` does not accept `bool`
    rejects(
        "fn main() { let mut b = true; b += true; }",
        &[
            ("`+` does not accept `bool`", "b"),
            ("`+` does not accept `bool`", "true"),
        ],
    );
}

#[test]
fn division_by_zero_is_rejected() {
    rejects(
        "fn main() { let mut x = 10; x /= 0; }",
        &[("division by zero", "0")],
    );
}

#[test]
fn shift_count_out_of_range_is_rejected() {
    rejects(
        "fn main() { let mut x = 1; x <<= 40; }",
        &[(
            "shift count `40` is out of range for `i32`: expected 0 to 31",
            "40",
        )],
    );
}

#[test]
fn operand_type_mismatch_is_rejected() {
    rejects(
        "fn main() { let mut x = 1; x += 1u8; }",
        &[("expected `i32`, found `u8`", "+=")],
    );
}

#[test]
fn value_position_matches_plain_assignment() {
    rejects(
        "fn main() { let mut x = 1; let y = (x += 1); }",
        &[("assignment does not produce a value", "x += 1")],
    );
    rejects(
        "fn main() { let mut x = 1; let _ = 1 + (x += 1); }",
        &[("assignment does not produce a value", "x += 1")],
    );
}

#[test]
fn moved_value_in_index_is_tracked() {
    rejects(
        "#[move] struct M { v: i32 } fn consume(m: M) -> i32 { return m.v; } fn main() { let mut a: [i32; 2] = [1, 2]; let m = M { v: 0 }; let b = m; a[consume(m)] += 1; }",
        &[("use of moved value", "m")],
    );
}

#[test]
fn moved_value_in_rhs_is_tracked() {
    rejects(
        "#[move] struct M { v: i32 } fn consume(m: M) -> i32 { return m.v; } fn main() { let mut x = 1; let m = M { v: 0 }; let b = m; x += consume(m); }",
        &[("use of moved value", "m")],
    );
}

#[test]
fn whitespace_between_operator_and_equals_is_rejected() {
    rejects(
        "fn main() { let mut x = 1; x + = 1; }",
        &[("expected an expression, found `=`", "=")],
    );
    rejects(
        "fn main() { let mut a = 1; a >> = 1; }",
        &[("expected an expression, found `=`", "=")],
    );
}

#[test]
fn unsupported_increment_and_logical_compound_assignments_are_rejected() {
    rejects(
        "fn main() { let mut b = true; b &&= true; }",
        &[("expected an expression, found `=`", "=")],
    );
    rejects(
        "fn main() { let mut b = true; b ||= true; }",
        &[("expected an expression, found `=`", "=")],
    );
    rejects(
        "fn main() { let mut x = 1; x++; }",
        &[("expected an expression, found `+`", "+")],
    );
    rejects(
        "fn main() { let mut x = 1; x--; }",
        &[("expected an expression, found `;`", ";")],
    );
}

#[test]
fn precedence_diagnostics_pinned() {
    rejects(
        "fn main() { let mut a = 1; let mut b = 2; let mut c = 3; a + b *= c; }",
        &[("assignment does not produce a value", "b *= c")],
    );
    rejects(
        "fn main() { let mut a = 1; let mut b = 2; let mut c = 3; a * b += c; }",
        &[("invalid left-hand side of assignment", "a * b")],
    );
}

#[test]
fn later_independent_error_reported_after_compound_assignment_error() {
    rejects(
        "fn main() { let mut x = 1; x += true; let y: i32 = \"bad\"; }",
        &[
            ("`+` does not accept `bool`", "true"),
            ("expected `i32`, found `str`", "\"bad\""),
        ],
    );
}

#[test]
fn tuple_operands_are_rejected() {
    rejects(
        "fn main() { let mut t = (1, 2); t += (1, 2); }",
        &[
            ("`+` does not accept `(i32, i32)`", "t"),
            ("`+` does not accept `(i32, i32)`", "(1, 2)"),
        ],
    );
    rejects(
        "fn main() { let mut x = 1; x += (1, 2); }",
        &[("`+` does not accept `(i32, i32)`", "(1, 2)")],
    );
    rejects(
        "fn main() { let mut t = (1, 2); t.0 += 1; }",
        &[("invalid left-hand side of assignment", "t.0")],
    );
}

#[test]
fn constant_zero_remainder_and_type_mismatch_precedence() {
    rejects(
        "fn main() { let mut x = 10; x %= 0; }",
        &[("remainder by zero", "0")],
    );
    rejects(
        "fn main() { let mut x = 10; x %= 0u8; }",
        &[("remainder by zero", "0u8")],
    );
    rejects(
        "fn main() { let mut x = 10; x /= 0u8; }",
        &[("division by zero", "0u8")],
    );
}

fn run_c(source: &str, support: &str, expected_code: i32, extra_flags: &[&str]) {
    let c_code = compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .unwrap_or_else(|d| panic!("{source}\n{d:?}"));

    let support = format!(
        "#include <stdlib.h>\n#include <signal.h>\nstatic void cytlus_on_abort(int sig) {{ (void)sig; _Exit(43); }}\n__attribute__((constructor)) static void cytlus_setup_abort(void) {{ signal(SIGABRT, cytlus_on_abort); }}\nvoid cytlus_trap_handler(void) {{ _Exit(43); }}\n{support}\n"
    );
    run_generated_c(&c_code, &support, extra_flags, &[(&[], expected_code, "")]);
}

fn run_generated_c(
    c_code: &str,
    support: &str,
    extra_flags: &[&str],
    cases: &[(&[&str], i32, &str)],
) {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("compound_assignment_e2e");
    std::fs::create_dir_all(&dir).unwrap();
    static TEST_COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let id = TEST_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let c_path = dir.join(format!("test_{id}.c"));
    std::fs::write(&c_path, format!("{c_code}\n{support}\n")).unwrap();

    for (compiler, standard) in [
        ("gcc", "c99"),
        ("gcc", "c11"),
        ("clang", "c99"),
        ("clang", "c11"),
    ] {
        let exe_path = dir.join(format!("test_{id}_{compiler}_{standard}.exe"));
        let exe = if std::process::Command::new(compiler)
            .arg("--version")
            .output()
            .is_ok()
        {
            std::path::PathBuf::from(compiler)
        } else {
            let msys_path = std::path::PathBuf::from(format!(
                "C:/msys64/{}/bin/{compiler}.exe",
                if compiler == "gcc" {
                    "ucrt64"
                } else {
                    "clang64"
                }
            ));
            if msys_path.exists() {
                msys_path
            } else {
                std::path::PathBuf::from(compiler)
            }
        };
        let mut cmd = std::process::Command::new(exe);
        cmd.arg(format!("-std={standard}"))
            .args([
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
        for (arguments, expected_code, expected_stdout) in cases {
            let run = std::process::Command::new(&exe_path)
                .args(*arguments)
                .output()
                .unwrap_or_else(|e| panic!("failed to execute {exe_path:?}: {e}"));
            assert_eq!(
                run.status.code(),
                Some(*expected_code),
                "{compiler} {arguments:?}: {run:?}"
            );
            assert_eq!(
                String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n"),
                *expected_stdout,
                "{compiler} {arguments:?}"
            );
            assert!(run.stderr.is_empty(), "{compiler} {arguments:?}: {run:?}");
        }
    }
}

fn run_integer_operators(types: &[&str]) {
    let steps = [
        ("+=", 5, 15),
        ("-=", 3, 12),
        ("*=", 2, 24),
        ("/=", 4, 6),
        ("%=", 4, 2),
        ("|=", 9, 11),
        ("&=", 10, 10),
        ("^=", 6, 12),
        ("<<=", 2, 48),
        (">>=", 1, 24),
    ];
    let mut source = String::from("fn main() -> i32 {\n");
    for (type_index, ty) in types.iter().enumerate() {
        source.push_str(&format!("let mut value_{ty}: {ty} = 10{ty};\n"));
        for (step, (operator, operand, expected)) in steps.iter().enumerate() {
            let failure = type_index * steps.len() + step + 1;
            source.push_str(&format!(
                "value_{ty} {operator} {operand}{ty}; if value_{ty} != {expected}{ty} {{ return {failure}; }}\n"
            ));
        }
    }
    source.push_str("return 0; }");
    run_c(&source, "", 0, &["-Wall", "-Wextra", "-Werror"]);
}

fn run_observed_cases(cases: &[(&[&str], i32, &str)]) {
    let source = include_str!("compound_assignment/observed_cleanup.cyt");
    let c_code = compile_with_profile(
        CompileInput {
            source_name: "observed_cleanup.cyt",
            source,
        },
        TargetProfile::Freestanding,
    )
    .unwrap_or_else(|d| panic!("{source}\n{d:?}"));
    run_generated_c(
        &c_code,
        include_str!("compound_assignment/observed_cleanup.c"),
        &[
            "-Wall",
            "-Wextra",
            "-Werror",
            "-ffreestanding",
            "-fno-builtin",
        ],
        cases,
    );
}

#[test]
fn e2e_all_operators_i32() {
    run_integer_operators(&["i32"]);
}

#[test]
fn e2e_all_operators_u32() {
    run_integer_operators(&["u32"]);
}

#[test]
fn e2e_all_operators_remaining_integer_types() {
    run_integer_operators(&["i8", "i16", "i64", "u8", "u16", "u64"]);
}

#[test]
fn e2e_float_operators() {
    let source = r#"
fn main() -> i32 {
    let mut f: f32 = 1.5;
    f += 2.25;
    if f != 3.75 { return 1; }

    f -= 0.75;
    if f != 3.0 { return 2; }

    f *= 3.0;
    if f != 9.0 { return 3; }

    f /= 2.0;
    if f != 4.5 { return 4; }

    let mut d: f64 = 1.5;
    d += 2.25;
    if d != 3.75 { return 5; }

    d -= 0.75;
    if d != 3.0 { return 6; }

    d *= 3.0;
    if d != 9.0 { return 7; }

    d /= 2.0;
    if d != 4.5 { return 8; }

    return 0;
}
"#;
    run_c(source, "", 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_index_evaluated_once() {
    let source = r#"
extern "C" fn g() -> i32;
extern "C" fn get_g_count() -> i32;
fn main() -> i32 {
    let mut a: [i32; 3] = [10, 20, 30];
    a[g()] += 1;
    if get_g_count() != 1 {
        return 1;
    }
    if a[1] != 21 {
        return 2;
    }
    return 0;
}
"#;
    let support = r#"
static int g_count = 0;
int g(void) { g_count++; return 1; }
int get_g_count(void) { return g_count; }
"#;
    run_c(source, support, 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_nested_place() {
    let source = r#"
struct S {
    v: [i32; 4],
}
fn main() -> i32 {
    let mut s = S { v: [1, 2, 3, 4] };
    let i: i32 = 2;
    s.v[i] <<= 2;
    if s.v[2] == 12 {
        return 0;
    }
    return 1;
}
"#;
    run_c(source, "", 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_mutable_reference_parameter() {
    let source = r#"
fn bump(r: &mut i32) {
    r += 1;
}
fn main() -> i32 {
    let mut x: i32 = 41;
    bump(&mut x);
    if x == 42 {
        return 0;
    }
    return 1;
}
"#;
    run_c(source, "", 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_for_loop_update() {
    let source = r#"
fn main() -> i32 {
    let mut sum: i32 = 0;
    for (let mut i: i32 = 0; i < 10; i += 2) {
        sum += i;
    }
    if sum == 20 {
        return 0;
    }
    return 1;
}
"#;
    run_c(source, "", 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_overflow_trap() {
    let source = r#"
fn main() -> i32 {
    let mut x: i32 = 2147483647;
    x += 1;
    return 0;
}
"#;
    run_c(source, "", 43, &[]);
}

#[test]
fn e2e_division_by_zero_trap() {
    let source = r#"
fn main() -> i32 {
    let mut x: i32 = 10;
    let mut zero: i32 = 0;
    x /= zero;
    return 0;
}
"#;
    run_c(source, "", 43, &[]);
}

#[test]
fn e2e_runtime_shift_count_trap() {
    let source = r#"
fn main() -> i32 {
    let mut x: i32 = 1;
    let mut shift: i32 = 35;
    x <<= shift;
    return 0;
}
"#;
    run_c(source, "", 43, &[]);
}

#[test]
fn e2e_defer_normal_exit() {
    let source = r#"
extern "C" fn record(n: i32);
extern "C" fn get_record() -> i32;
fn work() -> i32 {
    let mut x: i32 = 10;
    defer {
        record(x);
    }
    x += 5;
    return x;
}
fn main() -> i32 {
    let res = work();
    if res == 15 && get_record() == 15 {
        return 0;
    }
    return 1;
}
"#;
    let support = r#"
static int recorded = 0;
void record(int n) { recorded = n; }
int get_record(void) { return recorded; }
"#;
    run_c(source, support, 0, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_place_order_and_defer_lifo() {
    run_observed_cases(&[(&["0"], 0, "12389|22,30\n")]);
}

#[test]
fn e2e_trap_suppresses_defer() {
    run_observed_cases(&[
        (&["3"], 43, "12|20,30\n"),
        (&["4"], 43, "12|20,30\n"),
        (&["5"], 43, "12|20,30\n"),
    ]);
}

#[test]
fn e2e_index_trap_suppresses_defer_and_write() {
    run_observed_cases(&[(&["1"], 43, "1|20,30\n")]);
}

#[test]
fn e2e_rhs_trap_suppresses_defer_and_write() {
    run_observed_cases(&[(&["2"], 43, "12|20,30\n")]);
}

#[test]
fn plain_local_compound_add_matches_plain_add_output() {
    let compound = compile(CompileInput {
        source_name: "compound.cyt",
        source: "fn main() { let mut x = 1; x += 1; }",
    })
    .unwrap();
    let plain = compile(CompileInput {
        source_name: "plain.cyt",
        source: "fn main() { let mut x = 1; x = x + 1; }",
    })
    .unwrap();
    assert_eq!(compound, plain);
}

#[test]
fn verification_sample_generated_c() {
    let source = "fn main() -> i32 { let mut a: [i32; 3] = [1, 2, 3]; let i: i32 = 1; a[i] += 5; let mut f: f32 = 1.0; f *= 2.0; return a[1]; }";
    let c = compile(CompileInput {
        source_name: "sample.cyt",
        source,
    })
    .unwrap();
    println!("GENERATED_C_START\n{c}\nGENERATED_C_END");
}

#[test]
fn unit_right_operand_is_refused_like_the_plain_form() {
    rejects(
        "fn u() {} fn main() -> i32 { let mut x: i32 = 1; x += u(); return x; }",
        &[("`+` does not accept `Unit`", "u()")],
    );
    rejects(
        "fn u() {} fn main() -> i32 { let mut b: bool = true; b += u(); return 0; }",
        &[
            ("`+` does not accept `bool`", "b"),
            ("`+` does not accept `Unit`", "u()"),
        ],
    );
}

#[test]
fn refused_left_type_is_not_passed_to_the_right_operand() {
    rejects(
        "fn main() -> i32 { let mut a: [i32; 2] = [1, 2]; a -= [3, 4]; return 0; }",
        &[(
            "an array literal without a type annotation is unsupported",
            "[3, 4]",
        )],
    );
}
