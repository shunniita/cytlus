use cytlus::{CompileInput, compile};

const FLOAT_PATTERN: &str = "floating-point literal patterns are not supported; bind the value and compare it in a guard, e.g. `v if std.approx_eq::<f64>(v, 0.3, 1e-9)`";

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

#[test]
fn parameter_pattern_names_follow_parameter_name_rules() {
    rejects(
        "fn f((int, b): (i32, i32)) -> i32 { return int + b; } fn main() -> i32 { return f((1, 2)); }",
        &[(
            "`int` is a C keyword and cannot be used as a parameter name",
            "int",
        )],
    );
    rejects(
        "struct Widget { v: i32 } fn g((Widget, c): (i32, i32)) -> i32 { return c; } fn main() -> i32 { return g((1, 2)); }",
        &[(
            "parameter name `Widget` conflicts with struct name `Widget`",
            "Widget",
        )],
    );
}

#[test]
fn rejected_reference_parameter_pattern_reports_once() {
    rejects(
        "struct P { x: i32, y: i32 } fn f(P { x: a, .. }: &P) -> i32 { return a; } fn main() -> i32 { return 0; }",
        &[(
            "patterns are not supported in reference parameters",
            "P { x: a, .. }",
        )],
    );
}

#[test]
fn refutable_integer_pattern_let_is_rejected_with_witness() {
    rejects(
        "fn main() { let x: i32 = 0; let 1 = x; }",
        &[(
            "refutable pattern in `let` binding: `0` is not covered",
            "1",
        )],
    );
}

#[test]
fn refutable_float_pattern_let_is_rejected_as_a_float_literal_pattern() {
    rejects(
        "fn main() { let x: f64 = 1.0; let 1.0 = x; }",
        &[(FLOAT_PATTERN, "1.0")],
    );
}

#[test]
fn refutable_string_pattern_let_is_rejected_with_witness() {
    rejects(
        "fn main() { let x: str = \"hi\"; let \"hello\" = x; }",
        &[(
            "refutable pattern in `let` binding: `\"\"` is not covered",
            "\"hello\"",
        )],
    );
}

#[test]
fn refutable_bool_pattern_let_is_rejected_with_witness() {
    rejects(
        "fn main() { let x: bool = true; let true = x; }",
        &[(
            "refutable pattern in `let` binding: `false` is not covered",
            "true",
        )],
    );
}

#[test]
fn refutable_enum_pattern_let_is_rejected_with_witness() {
    rejects(
        "enum Option { Some(i32), None } fn f(o: Option) { let Option::Some(x) = o; }",
        &[(
            "refutable pattern in `let` binding: `Option::None()` is not covered",
            "Option::Some(x)",
        )],
    );
}

#[test]
fn refutable_tuple_pattern_let_is_rejected_with_witness() {
    rejects(
        "fn main() { let t = (1, 2); let (a, 1) = t; }",
        &[(
            "refutable pattern in `let` binding: `(_, 0)` is not covered",
            "(a, 1)",
        )],
    );
}

#[test]
fn refutable_integer_param_is_rejected_with_witness() {
    rejects(
        "fn f(1: i32) {}",
        &[(
            "refutable pattern in function parameter: `0` is not covered",
            "1",
        )],
    );
}

#[test]
fn refutable_float_param_is_rejected_as_a_float_literal_pattern() {
    rejects("fn f(0.0: f64) {}", &[(FLOAT_PATTERN, "0.0")]);
}

#[test]
fn refutable_string_param_is_rejected_with_witness() {
    rejects(
        "fn f(\"x\": str) {}",
        &[(
            "refutable pattern in function parameter: `\"\"` is not covered",
            "\"x\"",
        )],
    );
}

#[test]
fn refutable_bool_param_is_rejected_with_witness() {
    rejects(
        "fn f(false: bool) {}",
        &[(
            "refutable pattern in function parameter: `true` is not covered",
            "false",
        )],
    );
}

#[test]
fn refutable_enum_param_is_rejected_with_witness() {
    rejects(
        "enum Option { Some(i32), None } fn f(Option::Some(x): Option) {}",
        &[(
            "refutable pattern in function parameter: `Option::None()` is not covered",
            "Option::Some(x)",
        )],
    );
}

#[test]
fn single_variant_enum_with_irrefutable_children_accepted() {
    assert!(compile(CompileInput {
        source_name: "main.cyt",
        source: "enum Wrapper { Value(i32) } fn main() { let w = Wrapper::Value(42); let Wrapper::Value(x) = w; }",
    }).is_ok());
    assert!(
        compile(CompileInput {
            source_name: "main.cyt",
            source: "enum Wrapper { Value(i32) } fn f(Wrapper::Value(x): Wrapper) {}",
        })
        .is_ok()
    );
}

#[test]
fn single_variant_enum_with_refutable_children_rejected() {
    rejects(
        "enum Wrapper { Value(i32) } fn main() { let w = Wrapper::Value(42); let Wrapper::Value(1) = w; }",
        &[(
            "refutable pattern in `let` binding: `Wrapper::Value(0)` is not covered",
            "Wrapper::Value(1)",
        )],
    );
}

#[test]
fn duplicate_names_in_let_pattern_reported() {
    rejects(
        "fn main() { let t = (1, 2); let (a, a) = t; }",
        &[("duplicate variable declaration `a`", "a")],
    );
}

#[test]
fn duplicate_names_in_param_pattern_reported() {
    rejects(
        "fn f((a, a): (i32, i32)) {}",
        &[("duplicate parameter declaration `a`", "a")],
    );
}

#[test]
fn duplicate_names_across_params_reported() {
    rejects(
        "fn f((a, b): (i32, i32), a: i32) {}",
        &[("duplicate parameter declaration `a`", "a")],
    );
    rejects(
        "fn f(a: i32, (a, b): (i32, i32)) {}",
        &[("duplicate parameter declaration `a`", "a")],
    );
}

#[test]
fn type_mismatch_in_pattern_let_reported() {
    rejects(
        "fn main() { let (a, b): i32 = 42; }",
        &[("a tuple pattern cannot match `i32`", "(a, b)")],
    );
    rejects(
        "fn main() { let (a, b): (i32, bool) = (1, 2); }",
        &[("expected `bool`, found `i32`", "2")],
    );
}

#[test]
fn type_mismatch_in_param_pattern_reported() {
    rejects(
        "fn f((a, b): i32) {}",
        &[("a tuple pattern cannot match `i32`", "(a, b)")],
    );
}

#[test]
fn export_and_extern_and_ref_params_reject_patterns() {
    rejects(
        "#[export] fn f((a, b): (i32, i32)) {}",
        &[("patterns are not supported in function parameters", "(")],
    );
    rejects(
        "extern \"C\" fn f((a, b): (i32, i32));",
        &[("patterns are not supported in function parameters", "(")],
    );
    rejects(
        "struct Point { x: i32, y: i32 } fn f(Point { x: a, y: b }: &Point) {}",
        &[(
            "patterns are not supported in reference parameters",
            "Point { x: a, y: b }",
        )],
    );
    rejects(
        "struct Point { x: i32, y: i32 } fn f(Point { x: a, y: b }: &mut Point) {}",
        &[(
            "patterns are not supported in reference parameters",
            "Point { x: a, y: b }",
        )],
    );
}

#[test]
fn valid_struct_pattern_let_compiles() {
    assert!(compile(CompileInput {
        source_name: "main.cyt",
        source: "struct Point { x: i32, y: i32 } fn main() { let p = Point { x: 1, y: 2 }; let Point { x: x, .. } = p; }",
    }).is_ok());
}

#[test]
fn valid_param_pattern_compiles() {
    assert!(
        compile(CompileInput {
            source_name: "main.cyt",
            source: "fn f((a, b): (i32, i32)) {}",
        })
        .is_ok()
    );
}

#[test]
fn let_pattern_bindings_are_uninitialized_in_rhs() {
    rejects(
        "fn main() { let (a, b) = a + 1; }",
        &[("`a` is used before it is initialized", "a")],
    );
}

#[test]
fn generic_functions_do_not_panic() {
    assert!(
        compile(CompileInput {
            source_name: "main.cyt",
            source: "fn f<T>((a, b): (i32, i32), x: T) {}",
        })
        .is_ok()
    );
    assert!(
        compile(CompileInput {
            source_name: "main.cyt",
            source: "fn f<T>(x: T) { let (a, b): (i32, i32) = (1, 2); }",
        })
        .is_ok()
    );
}

#[test]
fn use_after_move_of_move_typed_binding_from_pattern_let_is_rejected() {
    rejects(
        "#[move] struct Resource { id: i32 } struct Pair { r: Resource, x: i32 } fn consume(r: Resource) {} fn main() { let Pair { r: r, x: x } = Pair { r: Resource { id: 1 }, x: 2 }; consume(r); consume(r); }",
        &[("use of moved value", "r")],
    );
}

#[test]
fn cannot_move_field_out_of_struct_in_pattern_let_rhs() {
    rejects(
        "#[move] struct Resource { id: i32 } struct Wrapper { r: Resource } struct Pair { r: Resource, x: i32 } fn main() { let w = Wrapper { r: Resource { id: 1 } }; let Pair { r: r, x: x } = Pair { r: w.r, x: 2 }; }",
        &[("cannot move a field out of a struct", "w.r")],
    );
}

#[test]
fn move_typed_field_bound_from_pattern_parameter_can_be_moved_once() {
    // Moving once succeeds compilation
    assert!(compile(CompileInput {
        source_name: "main.cyt",
        source: "#[move] struct Resource { id: i32 } fn consume(r: Resource) {} struct Wrapper { r: Resource, n: i32 } fn f(Wrapper { r: r, n: n }: Wrapper) { consume(r); }",
    }).is_ok());
    // Moving twice fails with "use of moved value"
    rejects(
        "#[move] struct Resource { id: i32 } fn consume(r: Resource) {} struct Wrapper { r: Resource, n: i32 } fn f(Wrapper { r: r, n: n }: Wrapper) { consume(r); consume(r); }",
        &[("use of moved value", "r")],
    );
}

#[test]
fn double_instantiated_generic_with_refutable_param_reports_once() {
    rejects(
        "fn f<T>(1: i32, x: T) {} fn main() { f::<i32>(1, 2); f::<bool>(1, true); }",
        &[(
            "refutable pattern in function parameter: `0` is not covered",
            "1",
        )],
    );
}

#[test]
fn double_instantiated_generic_with_refutable_let_reports_once() {
    rejects(
        "fn f<T>(x: T) { let 1 = 2; } fn main() { f::<i32>(2); f::<bool>(true); }",
        &[(
            "refutable pattern in `let` binding: `0` is not covered",
            "1",
        )],
    );
}

#[test]
fn double_instantiated_generic_with_type_mismatched_let_reports_once() {
    rejects(
        "fn f<T>(x: T) { let (a, b): i32 = 42; } fn main() { f::<i32>(2); f::<bool>(true); }",
        &[("a tuple pattern cannot match `i32`", "(a, b)")],
    );
}

fn run_c(source: &str, support: &str, expected_code: i32, extra_flags: &[&str]) {
    let c_code = compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .unwrap_or_else(|d| panic!("{source}\n{d:?}"));

    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("let_patterns_e2e");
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
fn e2e_nested_tuple_let() {
    run_c(
        "fn main() -> i32 { let (a, (b, c)) = (10, (20, 12)); return a + b + c; }",
        "",
        42,
        &[],
    );
}

#[test]
fn e2e_annotated_tuple_let() {
    run_c(
        "fn main() -> i32 { let (a, b): (i32, i32) = (40, 2); return a + b; }",
        "",
        42,
        &[],
    );
}

#[test]
fn e2e_wildcard_tuple_let() {
    run_c(
        "fn main() -> i32 { let (_, b) = (99, 42); return b; }",
        "",
        42,
        &[],
    );
}

#[test]
fn e2e_struct_pattern_with_rest() {
    run_c(
        "struct Point { x: i32, y: i32, z: i32 } fn main() -> i32 { let p = Point { x: 40, y: 1, z: 2 }; let Point { x: a, z: b, .. } = p; return a + b; }",
        "",
        42,
        &[],
    );
}

#[test]
fn e2e_array_pattern_with_rest() {
    run_c(
        "fn main() -> i32 { let arr: [i32; 5] = [10, 20, 30, 40, 32]; let [first, .., last] = arr; return first + last; }",
        "",
        42,
        &[],
    );
    run_c(
        "fn main() -> i32 { let [first, .., last]: [i32; 4] = [40, 0, 0, 2]; return first + last; }",
        "",
        42,
        &[],
    );
}

#[test]
fn e2e_single_variant_enum() {
    run_c(
        "enum Boxed { Item(i32) } fn main() -> i32 { let b = Boxed::Item(42); let Boxed::Item(val) = b; return val; }",
        "",
        42,
        &[],
    );
}

#[test]
fn e2e_pattern_parameter_struct_and_tuple() {
    run_c(
        "struct Coord { x: i32, y: i32 } fn add_coord(Coord { x: a, y: b, .. }: Coord) -> i32 { return a + b; } fn add_tuple((a, b): (i32, i32)) -> i32 { return a + b; } fn main() -> i32 { let c = Coord { x: 20, y: 10 }; return add_coord(c) + add_tuple((5, 7)); }",
        "",
        42,
        &[],
    );
}

#[test]
fn e2e_move_typed_binding_moved_once() {
    run_c(
        "#[move] struct Resource { val: i32 } struct Container { res: Resource } fn consume(r: Resource) -> i32 { return r.val; } fn main() -> i32 { let c = Container { res: Resource { val: 42 } }; let Container { res: r } = c; return consume(r); }",
        "",
        42,
        &[],
    );
}

#[test]
fn e2e_rhs_with_side_effect_evaluated_once() {
    run_c(
        "extern \"C\" fn tick() -> i32; struct Pair { a: i32, b: i32 } fn make_pair() -> Pair { let t = tick(); return Pair { a: t, b: t * 10 }; } fn main() -> i32 { let Pair { a: x, b: y } = make_pair(); return tick() * 100 + x * 10 + y; }",
        "static int counter = 0;\nint tick(void) { return ++counter; }",
        220,
        &[],
    );
}

#[test]
fn e2e_unused_binding_compiled_with_e2e_flags() {
    run_c(
        "struct Point { x: i32, y: i32 } fn main() -> i32 { let Point { x: a, y: unused } = Point { x: 42, y: 99 }; return a; }",
        "",
        42,
        &["-Wall", "-Wextra", "-Werror"],
    );
}

#[test]
fn flat_tuple_first_alternative_binds_in_source_order() {
    run_c(
        "fn main() -> i32 { let (p, q) | (q, p) = (4, 2); return p * 10 + q; }",
        "",
        42,
        &[],
    );
}

#[test]
fn or_pattern_alternatives_with_different_names_rejected() {
    rejects(
        "fn main() { let [a, b] | [a, _]: [i32; 2] = [1, 2]; }",
        &[("`b` must be bound in every alternative", "[a, _]")],
    );
    rejects(
        "fn f((a, b) | (a, _): (i32, i32)) {}",
        &[("`b` must be bound in every alternative", "(a, _)")],
    );
    rejects(
        "fn f((a, _) | (a, b): (i32, i32)) {}",
        &[("`b` must be bound in every alternative", "(a, b)")],
    );
}

#[test]
fn or_pattern_alternatives_with_different_types_rejected() {
    rejects(
        "fn main() { let (x, _) | (_, x) = (1, true); }",
        &[(
            "`x` has type `bool` here but `i32` in the first alternative",
            "x",
        )],
    );
}

#[test]
fn type_error_inside_nested_pattern_reported() {
    rejects(
        "fn main() { let ((a, b), c): ((i32, i32, i32), i32) = ((1, 2, 3), 4); }",
        &[(
            "expected a tuple pattern with 3 elements, found 2",
            "(a, b)",
        )],
    );
    rejects(
        "struct Point { x: i32, y: i32 } fn main() { let Point { x: a, y: b }: i32 = 42; }",
        &[(
            "a struct pattern cannot match `i32`",
            "Point { x: a, y: b }",
        )],
    );
}

#[test]
fn empty_single_and_trailing_comma_tuple_patterns_rejected() {
    rejects(
        "fn main() { let () = (); }",
        &[("a tuple pattern needs at least two elements", "()")],
    );
    rejects(
        "fn main() { let (a) = (1, 2); }",
        &[("a tuple pattern needs at least two elements", "(a)")],
    );
    rejects(
        "fn main() { let (a, b,) = (1, 2); }",
        &[("a tuple pattern cannot end with `,`", ",")],
    );
}

#[test]
fn error_recovery_checks_later_declarations_after_pattern_error() {
    rejects(
        "fn main() { let 1 = 0; let x: i32 = true; }",
        &[
            (
                "refutable pattern in `let` binding: `0` is not covered",
                "1",
            ),
            ("expected `i32`, found `bool`", "true"),
        ],
    );
    rejects(
        "fn f(1: i32) { let x: i32 = true; }",
        &[
            (
                "refutable pattern in function parameter: `0` is not covered",
                "1",
            ),
            ("expected `i32`, found `bool`", "true"),
        ],
    );
}

#[test]
fn out_of_scope_positions_produce_single_diagnostic() {
    rejects(
        "fn main() { let mut (a, b) = (1, 2); }",
        &[(
            "patterns are not supported in `let`; use a flat list of names",
            "(",
        )],
    );
    rejects(
        "fn f(mut (a, b): (i32, i32)) {}",
        &[("patterns are not supported in function parameters", "(")],
    );
}

#[test]
fn rhs_bindings_shadow_and_are_uninitialized_in_rhs() {
    rejects(
        "fn main() { let (a, b): (i32, i32) = (a + 1, 2); }",
        &[("`a` is used before it is initialized", "a")],
    );
    rejects(
        "fn main() { let (a, b): (i32, i32) = (1, b + 1); }",
        &[("`b` is used before it is initialized", "b")],
    );
    rejects(
        "struct Point { x: i32, y: i32 } fn main() { let Point { x: x, y: y } = Point { x: y, y: 0 }; }",
        &[("`y` is used before it is initialized", "y")],
    );
}

#[test]
fn e2e_multilevel_nested_let_and_parameter() {
    run_c(
        r#"
enum Pack { Val(i32) }
struct Container { wrap: Pack, arr: [i32; 2] }

fn compute((Container { wrap: Pack::Val(a), arr: [b, c] }, (d, e)): (Container, (i32, i32))) -> i32 {
    return a + b + c + d + e;
}

fn main() -> i32 {
    let (Container { wrap: Pack::Val(w), arr: [x, y] }, (z, bonus)) = (
        Container { wrap: Pack::Val(10), arr: [5, 5] },
        (1, 1)
    );
    let arg = Container { wrap: Pack::Val(10), arr: [4, 4] };
    return (w + x + y + z + bonus) + compute((arg, (1, 1)));
}
"#,
        "",
        42,
        &[],
    );
}
