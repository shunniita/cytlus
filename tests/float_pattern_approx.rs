use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use cytlus::{CompileInput, TargetProfile, compile, compile_with_profile};

static RUN: AtomicUsize = AtomicUsize::new(0);

// Constant expressions reject the type arguments and each float operand before the callee matters.
const CONST_CALL_REJECTED: [(&str, &str); 4] = [
    (
        "constant expressions do not support type arguments",
        "<f64>",
    ),
    ("expression is not allowed in a constant context", "1.0"),
    ("expression is not allowed in a constant context", "1.0"),
    ("expression is not allowed in a constant context", "0.0"),
];

const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];

fn compiled(source: &str, profile: TargetProfile) -> String {
    compile_with_profile(
        CompileInput {
            source_name: "main.cyt",
            source,
        },
        profile,
    )
    .unwrap_or_else(|failure| panic!("{profile:?}: {:?}\n{source}", failure.diagnostics))
}

fn rejected(source: &str) -> Vec<(String, String)> {
    let failure = compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .expect_err("the program must be rejected");
    failure
        .diagnostics
        .iter()
        .map(|d| {
            (
                d.message.clone(),
                source[d.span.start..d.span.end].to_string(),
            )
        })
        .collect()
}

fn run(name: &str, source: &str, expected: i32) {
    run_with_c_support(name, source, "", expected);
}

fn run_with_c_support(name: &str, source: &str, support: &str, expected: i32) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "float_pattern_approx_{name}_{}_{}",
        std::process::id(),
        RUN.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    for profile in PROFILES {
        let mut c = compiled(source, profile);
        if profile == TargetProfile::Freestanding {
            c.push_str("\n#include <stdlib.h>\nvoid cytlus_trap_handler(void) { exit(43); }\n");
        }
        c.push_str(support);
        let c_path = dir.join(format!("{profile:?}.c"));
        std::fs::write(&c_path, &c).unwrap();
        for compiler in ["gcc", "clang"] {
            let exe = dir.join(format!("{profile:?}_{compiler}.exe"));
            let mut command = Command::new(compiler);
            command.args([
                "-std=c99",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-pedantic-errors",
            ]);
            if profile == TargetProfile::Freestanding {
                command.args(["-ffreestanding", "-fno-builtin"]);
            }
            let build = command.arg(&c_path).arg("-o").arg(&exe).output().unwrap();
            assert!(
                build.status.success(),
                "{name} {compiler} {profile:?}: {build:?}"
            );
            let status = Command::new(&exe).status().unwrap();
            assert_eq!(
                status.code(),
                Some(expected),
                "{name} {compiler} {profile:?}"
            );
        }
    }
}

#[test]
fn deep_float_expressions_preserve_rounding_in_functions_and_closures() {
    let opens = "0.0 + (".repeat(4094);
    let closes = ")".repeat(4094);
    let source = format!(
        "fn evaluate(f: fn() -> f64) -> f64 {{ return f(); }}
         fn main() -> i32 {{
             let cytlus_float_spills_f32: f32 = 1.0;
             let x: f32 = {opens}16777216.0 + (1.0 - 16777216.0){closes};
             let y: f64 = evaluate(fn() -> f64 {{
                 return {opens}9007199254740992.0 + (1.0 - 9007199254740992.0){closes};
             }});
             if x == cytlus_float_spills_f32 && y == 1.0 {{ return 42; }}
             return 1;
         }}"
    );
    run("deep_float_rounding", &source, 42);
}

#[test]
fn deep_float_expression_evaluates_each_operand_once_in_source_order() {
    let mut operands = (0..128)
        .map(|index| format!("step({index}) + ("))
        .collect::<String>();
    operands.push_str("step(128)");
    operands.push_str(&")".repeat(128));
    let source = format!(
        "extern \"C\" fn c_step(expected: i32) -> i32;
         fn step(expected: i32) -> f32 {{
             if c_step(expected) != 0 {{ return 1.0; }}
             return 0.0;
         }}
         fn main() -> i32 {{
             let x: f32 = {operands};
             if x == 0.0 && c_step(129) == 0 {{ return 42; }}
             return 1;
         }}"
    );
    let support = "\nint32_t c_step(int32_t expected) {
        static int32_t counter;
        return counter++ != expected;
    }\n";
    run_with_c_support("deep_float_order", &source, support, 42);
}

// Each check returns its own exit code on failure so a mismatch names the case.
const VALUE_TABLE: &str = r"
fn check(id: i32, actual: bool, expected: bool) -> i32 {
    if actual == expected { return 0; }
    return id;
}

fn main() -> i32 {
    let inf: T = BIG * 10.0;
    let nan: T = inf - inf;
    let cases: [i32; 21] = [
        check(1, std.approx_eq::<T>(1.0, 1.25, 0.25), true),
        check(2, std.approx_eq::<T>(1.25, 1.0, 0.25), true),
        check(3, std.approx_eq::<T>(1.0, 1.25, 0.125), false),
        check(4, std.approx_eq::<T>(0.0, -0.0, -1.0), true),
        check(5, std.approx_eq::<T>(1.0, 1.0, -1.0), true),
        check(6, std.approx_eq::<T>(1.0, 1.25, -1.0), false),
        check(7, std.approx_eq::<T>(nan, 1.0, inf), false),
        check(8, std.approx_eq::<T>(1.0, nan, inf), false),
        check(9, std.approx_eq::<T>(nan, nan, inf), false),
        check(10, std.approx_eq::<T>(1.0, 1.0, nan), true),
        check(11, std.approx_eq::<T>(1.0, 1.25, nan), false),
        check(12, std.approx_eq::<T>(inf, inf, 0.0), true),
        check(13, std.approx_eq::<T>(-inf, -inf, 0.0), true),
        check(14, std.approx_eq::<T>(inf, 1.0, BIG), false),
        check(15, std.approx_eq::<T>(1.0, -inf, BIG), false),
        check(16, std.approx_eq::<T>(inf, 1.0, inf), true),
        check(17, std.approx_eq::<T>(inf, -inf, BIG), false),
        check(18, std.approx_eq::<T>(inf, -inf, inf), true),
        check(19, std.approx_eq::<T>(-inf, inf, inf), true),
        check(20, std.approx_eq::<T>(0.1 + 0.2, 0.3, 0.0), EXACT),
        check(21, std.approx_eq::<T>(0.1 + 0.2, 0.3, 0.000001), true)
    ];
    for failed in cases {
        if failed != 0 { return failed; }
    }
    return 42;
}
";

#[test]
fn approx_eq_follows_the_value_table_for_both_float_types() {
    for (ty, big, exact) in [("f32", "3.0e38", "true"), ("f64", "1.0e308", "false")] {
        let source = VALUE_TABLE
            .replace("BIG", big)
            .replace("EXACT", exact)
            .replace("<T>", &format!("<{ty}>"))
            .replace(": T", &format!(": {ty}"));
        run(ty, &source, 42);
    }
}

#[test]
fn guards_replace_float_literal_patterns() {
    let source = r"
fn classify(x: f64) -> i32 {
    return match (x) {
        v if std.approx_eq::<f64>(v, 0.3, 1e-9) => 1,
        _ => 2,
    };
}

fn main() -> i32 {
    let x: f64 = 0.1 + 0.2;
    return classify(x);
}
";
    run("guard", source, 1);
}

#[test]
fn approx_eq_is_limited_to_float_types_and_runtime_calls() {
    for (ty, call) in [
        ("i32", "std.approx_eq::<i32>(1, 2, 3)"),
        ("bool", "std.approx_eq::<bool>(true, false, false)"),
    ] {
        let source = format!("fn main() -> i32 {{ if {call} {{ return 1; }} return 0; }}");
        assert_eq!(
            rejected(&source),
            [(
                format!("`{ty}` does not satisfy built-in bound `Float`"),
                call.to_string()
            )],
        );
    }
    let source =
        "const SAME: bool = std.approx_eq::<f64>(1.0, 1.0, 0.0);\nfn main() -> i32 { return 0; }";
    assert_eq!(
        rejected(source),
        CONST_CALL_REJECTED.map(|(message, text)| (message.to_string(), text.to_string())),
    );
}

#[test]
fn constant_only_expressions_report_each_float_pattern() {
    let float_pattern = "floating-point literal patterns are not supported; bind the value and compare it in a guard, e.g. `v if std.approx_eq::<f64>(v, 0.3, 1e-9)`";
    let match_expr = "match(true) { 0.5 | 0.25 => 1, _ => 2 }";
    let function_expr = "fn() -> i32 { let 0.5 = 1; return match(true) { 0.25 => 1, _ => 2 }; }";
    let invalid_expression = "expression is not allowed in a constant context";
    for (declaration, other_diagnostic) in [
        (
            format!("const N: i32 = {match_expr};"),
            (invalid_expression, match_expr),
        ),
        (
            format!("const N: Missing = {match_expr};"),
            (
                "constant type must be a concrete integer or bool",
                "Missing",
            ),
        ),
        (
            format!("fn f(x: [i32; {match_expr}]) {{}}"),
            (invalid_expression, match_expr),
        ),
        (
            format!("const fn f() -> i32 {{ return {match_expr}; }}"),
            (invalid_expression, match_expr),
        ),
        (
            format!("const N: i32 = {function_expr};"),
            (invalid_expression, function_expr),
        ),
    ] {
        let source = format!("{declaration}\nfn main() -> i32 {{ return 0; }}");
        assert_eq!(
            rejected(&source),
            [
                other_diagnostic,
                (float_pattern, "0.5"),
                (float_pattern, "0.25")
            ]
            .map(|(message, span)| (message.to_string(), span.to_string())),
            "{source}"
        );
    }
}

#[test]
fn unused_approx_eq_is_not_emitted() {
    let prototypes = |c: &str| {
        c.lines()
            .filter(|line| line.starts_with("static ") && line.ends_with(");"))
            .count()
    };
    for profile in PROFILES {
        let unused = compiled(
            "fn main() -> i32 { if true { return std.min::<i32>(1, 2) - 1; } return 1; }",
            profile,
        );
        let used = compiled(
            "fn main() -> i32 { if std.approx_eq::<f64>(1.0, 1.0, 0.0) { return std.min::<i32>(1, 2) - 1; } return 1; }",
            profile,
        );
        assert_eq!(
            prototypes(&used),
            prototypes(&unused) + 1,
            "{profile:?}\n{unused}"
        );
    }
}

#[test]
fn the_float_bound_admits_only_float_types_and_implies_nothing_else() {
    let accepted = r"
fn twice<T: Copy + Add + Float>(x: T) -> T { return x + x; }
fn main() -> i32 {
    let a: f32 = twice::<f32>(1.5);
    let b: f64 = twice::<f64>(2.5);
    if a == 3.0 && b == 5.0 { return 42; }
    return 1;
}
";
    run("user_bound", accepted, 42);

    let call = "twice::<u8>(1)";
    let source = format!(
        "fn twice<T: Copy + Add + Float>(x: T) -> T {{ return x + x; }}\nfn main() -> i32 {{ {call}; return 0; }}"
    );
    assert_eq!(
        rejected(&source),
        [(
            "`u8` does not satisfy built-in bound `Float`".to_string(),
            call.to_string()
        )],
    );

    for operator in ["<", "<=", "==", "-"] {
        let result = if operator == "-" { "T" } else { "bool" };
        let source = format!(
            "fn op<T: Copy + Float>(a: T, b: T) -> {result} {{ return a {operator} b; }}\nfn main() -> i32 {{ return 0; }}"
        );
        assert_eq!(
            rejected(&source),
            ["a", "b"].map(|operand| (
                format!("`{operator}` does not accept `T`"),
                operand.to_string()
            )),
            "{source}"
        );
    }

    let source =
        "struct Meters { value: f64 }\nimpl Float for Meters {}\nfn main() -> i32 { return 0; }";
    assert_eq!(
        rejected(source),
        [(
            "cannot explicitly implement built-in bound `Float`".to_string(),
            "Float".to_string()
        )],
    );
}

#[test]
fn a_user_trait_named_float_keeps_its_meaning() {
    let source = r"
trait Float { fn scale(x: Self) -> i32; }
struct Meters { value: i32 }
impl Float for Meters { fn scale(x: Self) -> i32 { return x.value * 2; } }
fn apply<T: Float>(x: T) -> i32 { return Float::<T>::scale(x); }
fn main() -> i32 { return apply::<Meters>(Meters { value: 21 }); }
";
    run("user_trait", source, 42);
}
