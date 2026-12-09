use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use cytlus::diagnostic::{Diagnostic, Span, render};
use cytlus::modules::InMemoryModuleSource;
use cytlus::{CompileInput, TargetProfile, compile_program, compile_with_profile};

const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];
const INTRODUCTION: &str = "fn scale_sum<T: Add + Mul>(x: T, y: T, factor: T) -> T {
    let mut total = x + y;
    total *= factor;
    return total;
}";
const MAIN: &str = "fn main() -> i32 { return scale_sum::<i32>(10, 4, 3); }";

fn input(source: &str) -> CompileInput<'_> {
    CompileInput {
        source_name: "main.cyt",
        source,
    }
}

fn case_directory(case: &str, profile: TargetProfile) -> PathBuf {
    let profile_name = match profile {
        TargetProfile::Hosted => "hosted",
        TargetProfile::Freestanding => "freestanding",
    };
    Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("arithmetic_bounds")
        .join(case)
        .join(profile_name)
}

fn compile_cli(case: &str, root: &str, support: Option<&str>, profile: TargetProfile) -> Output {
    let dir = case_directory(case, profile);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.cyt"), root).unwrap();
    if let Some(source) = support {
        fs::write(dir.join("math.cyt"), source).unwrap();
    }
    let mut cli = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
    if profile == TargetProfile::Freestanding {
        cli.arg("--freestanding");
    }
    cli.current_dir(dir).arg("main.cyt").output().unwrap()
}

fn modules(root: &str, support: Option<&str>) -> InMemoryModuleSource {
    let mut modules = InMemoryModuleSource::new();
    modules.add_file("main.cyt", root);
    if let Some(source) = support {
        modules.add_file("math.cyt", source);
    }
    modules
}

fn accepts(case: &str, root: &str, support: Option<&str>, profile: TargetProfile) -> String {
    let c = compile_program("main.cyt", &modules(root, support), profile).unwrap();
    if support.is_none() {
        assert_eq!(compile_with_profile(input(root), profile).unwrap(), c);
    }
    let output = compile_cli(case, root, support, profile);
    assert_eq!(output.status.code(), Some(0), "{case}: {output:?}");
    assert!(output.stderr.is_empty(), "{case}: {output:?}");
    assert_eq!(output.stdout, format!("{c}\n").as_bytes(), "{case}");
    c
}

fn at(source: &str, highlighted: &str, start: usize, message: &str) -> Diagnostic {
    assert!(source[start..].starts_with(highlighted));
    Diagnostic::new(message, Span::new(start, start + highlighted.len()))
}

fn rejects(case: &str, source: &str, expected: &[Diagnostic]) {
    let stderr: String = expected
        .iter()
        .map(|diagnostic| format!("{}\n\n", render(diagnostic, source, "main.cyt")))
        .collect();
    for profile in PROFILES {
        let single = compile_with_profile(input(source), profile).unwrap_err();
        assert_eq!(single.diagnostics, expected, "{case}, {profile:?}");
        let program = compile_program("main.cyt", &modules(source, None), profile).unwrap_err();
        let diagnostics: Vec<_> = program
            .diagnostics
            .iter()
            .map(|diagnostic| {
                let (file, span) = program.sources.locate(diagnostic.span);
                assert_eq!(file.display_path, "main.cyt");
                Diagnostic::new(&diagnostic.message, span)
            })
            .collect();
        assert_eq!(diagnostics, expected, "{case}, {profile:?}");
        let output = compile_cli(case, source, None, profile);
        assert_eq!(output.status.code(), Some(1), "{case}: {output:?}");
        assert!(output.stdout.is_empty(), "{case}: {output:?}");
        assert_eq!(String::from_utf8(output.stderr).unwrap(), stderr, "{case}");
    }
}

fn run_c(case: &str, c: &str, profile: TargetProfile, expected_exit: i32) {
    let dir = case_directory(case, profile);
    let source = dir.join("generated.c");
    fs::write(&source, c).unwrap();
    for compiler in ["gcc", "clang"] {
        let exe = dir.join(format!("{compiler}.exe"));
        let mut build = Command::new(compiler);
        build.args([
            "-std=c99",
            "-pedantic-errors",
            "-Werror=implicit-function-declaration",
            "-Werror=unused-function",
            "-Werror=parentheses",
            "-Werror=unused-label",
            "-Wall",
            "-Wextra",
            "-Werror",
        ]);
        if profile == TargetProfile::Freestanding {
            let object = dir.join(format!("{compiler}.o"));
            let compiled = build
                .args(["-ffreestanding", "-fno-builtin", "-c"])
                .arg(&source)
                .arg("-o")
                .arg(&object)
                .output()
                .unwrap();
            assert!(
                compiled.status.success() && compiled.stderr.is_empty(),
                "{case} with {compiler}: {compiled:?}\n{c}"
            );
            build = Command::new(compiler);
            build
                .arg(object)
                .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/traits/matrix/handler.c"));
        } else {
            build.arg(&source);
        }
        let linked = build.arg("-o").arg(&exe).output().unwrap();
        assert!(
            linked.status.success() && linked.stderr.is_empty(),
            "{case} with {compiler}: {linked:?}\n{c}"
        );
        let run = Command::new(exe).output().unwrap();
        assert_eq!(run.status.code(), Some(expected_exit), "{case}: {run:?}");
        assert!(
            run.stdout.is_empty() && run.stderr.is_empty(),
            "{case}: {run:?}"
        );
    }
}

#[test]
fn introduction_reaches_c_through_single_input_modules_and_cli() {
    let single = format!("{INTRODUCTION}\n{MAIN}");
    let support = format!("pub {INTRODUCTION}");
    let root = format!(
        "import math;\n{}",
        MAIN.replace("scale_sum", "math.scale_sum")
    );
    for profile in PROFILES {
        for (case, source, support) in [
            ("introduction", single.as_str(), None),
            ("module_introduction", root.as_str(), Some(support.as_str())),
        ] {
            let c = accepts(case, source, support, profile);
            run_c(case, &c, profile, 42);
        }
    }
}

#[test]
fn normal_entries_report_bound_failures_in_unused_and_instantiated_bodies() {
    let source = "fn need<T: Add>() {}
fn main() { need::<bool>(); }";
    let call = "need::<bool>()";
    rejects(
        "concrete_bound",
        source,
        &[at(
            source,
            call,
            source.find(call).unwrap(),
            "`bool` does not satisfy built-in bound `Add`",
        )],
    );

    let nested = "fn take<V: Add>(x: i32) -> i32 { return x; }
fn make<U: Mul>() -> i32 { return 0; }
fn g<T>() -> i32 {
    return take::<T>(make::<bool>());
}";
    for (case, body) in [
        ("nested_unused", "0"),
        ("nested_instantiated", "g::<i32>()"),
    ] {
        let source = format!("{nested}\nfn main() -> i32 {{ return {body}; }}");
        let call = "make::<bool>()";
        rejects(
            case,
            &source,
            &[
                at(
                    &source,
                    "T",
                    source.find("take::<T>").unwrap() + "take::<".len(),
                    "type parameter `T` is missing built-in bound `Add`",
                ),
                at(
                    &source,
                    call,
                    source.find(call).unwrap(),
                    "`bool` does not satisfy built-in bound `Mul`",
                ),
            ],
        );
    }
}

#[test]
fn rejected_nested_call_still_reports_bounds_in_its_arguments() {
    let source = "fn take<T: Add>(x: i32) {}
fn bridge<T: Copy>(x: i32) -> i32 { return x; }
fn make<T: Mul>() -> i32 { return 0; }
fn unused<T>() { take::<T>(bridge::<T>(make::<bool>())); }
fn main() {}";
    let call = "make::<bool>()";
    rejects(
        "rejected_nested_call",
        source,
        &[
            at(
                source,
                "T",
                source.find("take::<T>").unwrap() + "take::<".len(),
                "type parameter `T` is missing built-in bound `Add`",
            ),
            at(
                source,
                "T",
                source.find("bridge::<T>").unwrap() + "bridge::<".len(),
                "type parameter `T` is missing built-in bound `Copy`",
            ),
            at(
                source,
                call,
                source.find(call).unwrap(),
                "`bool` does not satisfy built-in bound `Mul`",
            ),
        ],
    );
}

#[test]
fn an_integer_literal_cannot_supply_a_type_parameter_in_an_unused_body() {
    for (case, source, operator) in [
        (
            "binary_literal",
            "fn unused<T: Add>(x: T) -> T { return x + 1; }",
            "+",
        ),
        (
            "compound_literal",
            "fn unused<T: Add>(x: T) { let mut value = x; value += 1; }",
            "+=",
        ),
    ] {
        rejects(
            case,
            source,
            &[at(
                source,
                operator,
                source.find(operator).unwrap(),
                "expected `T`, found `i32`",
            )],
        );
    }
}

#[test]
fn instantiated_function_literal_emits_bounded_arithmetic() {
    let source = "enum Input<T> { None, Value(T) }
fn with_literal<T: Add + Copy>() -> i32 {
    let callback = fn() -> i32 {
        match (Input::<T>::None()) {
            Input::None() => {},
            Input::Value(value) => { value + value; }
        }
        return 42;
    };
    return callback();
}
fn main() -> i32 { return with_literal::<i32>(); }";
    for profile in PROFILES {
        let case = "function_literal";
        let c = accepts(case, source, None, profile);
        assert_eq!(c.matches("cytlus_checked_add_i32(").count(), 2, "{c}");
        run_c(case, &c, profile, 42);
    }
}

#[test]
fn all_bounded_arithmetic_operations_execute() {
    let source = "fn check<T: Add + Sub + Mul + Div + Rem + Neg + Eq + Copy>(
    x: T, y: T, sum: T, difference: T, product: T, quotient: T, remainder: T, negated: T
) -> i32 {
    if x + y != sum { return 1; }
    if x - y != difference { return 2; }
    if x * y != product { return 3; }
    if x / y != quotient { return 4; }
    if x % y != remainder { return 5; }
    if -x != negated { return 6; }

    let mut value = x;
    value += y;
    if value != sum { return 7; }
    value = x;
    value -= y;
    if value != difference { return 8; }
    value = x;
    value *= y;
    if value != product { return 9; }
    value = x;
    value /= y;
    if value != quotient { return 10; }
    value = x;
    value %= y;
    if value != remainder { return 11; }
    return 42;
}
fn main() -> i32 { return check::<i32>(17, 5, 22, 12, 85, 3, 2, -17); }";
    for profile in PROFILES {
        let case = "arithmetic";
        let c = accepts(case, source, None, profile);
        run_c(case, &c, profile, 42);
    }
}

#[test]
fn integer_zero_literals_are_rejected_at_the_divisor() {
    let operations = [
        ("div", "return x / ", ";", "division by zero"),
        ("rem", "return x % ", ";", "remainder by zero"),
        ("div_assign", "x /= ", "; return x;", "division by zero"),
        ("rem_assign", "x %= ", "; return x;", "remainder by zero"),
        (
            "wrapping_div",
            "return wrapping_div(x, ",
            ");",
            "division by zero",
        ),
        (
            "wrapping_rem",
            "return wrapping_rem(x, ",
            ");",
            "remainder by zero",
        ),
    ];
    for (operation, before, after, message) in operations {
        let prefix = format!("fn main() -> i32 {{ let mut x = 7; {before}");
        for (case, divisor, highlighted, offset) in [
            ("literal", "0", "0", 0),
            ("parenthesized", "(0)", "0", 1),
            ("negated", "-0", "-0", 0),
            ("parenthesized_negation", "(-0)", "-0", 1),
            ("negated_parentheses", "-(0)", "-(0", 0),
        ] {
            let source = format!("{prefix}{divisor}{after} }}");
            rejects(
                &format!("{operation}_{case}"),
                &source,
                &[at(&source, highlighted, prefix.len() + offset, message)],
            );
        }

        let source = format!("{prefix}(1 - 1){after} }}");
        for profile in PROFILES {
            let c = accepts(
                &format!("{operation}_computed_zero"),
                &source,
                None,
                profile,
            );
            assert!(c.contains("cytlus_trap("), "{c}");
        }
    }
}

#[test]
fn floating_signed_zero_divisors_generate_c() {
    for ty in ["f32", "f64"] {
        for (sign, zero) in [("positive", "0.0"), ("negative", "-0.0")] {
            for (operation, statement) in [
                ("div", format!("let result = x / {zero};")),
                ("div_assign", format!("x /= {zero}; let result = x;")),
            ] {
                let case = format!("{ty}_{operation}_{sign}_zero");
                let source = format!(
                    "fn main() -> i32 {{
                        let mut x: {ty} = 7.0;
                        {statement}
                        if result == 7.0 {{ return 1; }}
                        return 0;
                    }}"
                );
                for profile in PROFILES {
                    let c = accepts(&case, &source, None, profile);
                    assert_eq!(
                        c.matches(&format!("cytlus_float_div_{ty}(")).count(),
                        2,
                        "{c}"
                    );
                }
            }
        }
    }
}
