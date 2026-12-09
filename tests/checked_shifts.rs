use std::fmt::Write;
use std::fs;
use std::path::Path;
use std::process::Command;

use cytlus::diagnostic::Span;
use cytlus::modules::InMemoryModuleSource;
use cytlus::{TargetProfile, compile_program};

const OPERATIONS: [&str; 2] = ["checked_shl", "checked_shr"];
const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];

fn modules(source: &str, extra_files: &[(&str, &str)]) -> InMemoryModuleSource {
    let mut modules = InMemoryModuleSource::new();
    modules.add_file("main.cyt", source);
    for &(name, contents) in extra_files {
        modules.add_file(name, contents);
    }
    modules
}

fn assert_accepted(source: &str, extra_files: &[(&str, &str)]) {
    let modules = modules(source, extra_files);
    for profile in PROFILES {
        let c = compile_program("main.cyt", &modules, profile)
            .unwrap_or_else(|error| panic!("{profile:?}: {source}\n{:?}", error.diagnostics));
        assert!(!c.is_empty(), "{profile:?}: {source}");
    }
}

fn assert_rejected(source: &str, extra_files: &[(&str, &str)], expected: &[(&str, &str)]) {
    let modules = modules(source, extra_files);
    for profile in PROFILES {
        let failure = compile_program("main.cyt", &modules, profile)
            .expect_err("a rejected program must not generate C");
        assert_eq!(
            failure.diagnostics.len(),
            expected.len(),
            "{profile:?}: {source}\n{:?}",
            failure.diagnostics
        );
        for (diagnostic, &(message, selected)) in failure.diagnostics.iter().zip(expected) {
            let (file, span) = failure.sources.locate(diagnostic.span);
            let start = source.find(selected).unwrap();
            assert_eq!(file.display_path, "main.cyt", "{profile:?}: {source}");
            assert_eq!(diagnostic.message, message, "{profile:?}: {source}");
            assert_eq!(
                span,
                Span::new(start, start + selected.len()),
                "{profile:?}: {source}"
            );
        }
    }
}

#[test]
fn both_shifts_return_the_bundled_option_for_every_integer_type() {
    let mut source = String::from("import std;\n");
    for operation in OPERATIONS {
        for ty in ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64"] {
            writeln!(
                source,
                "fn sample_{operation}_{ty}() -> std.Option<{ty}> {{ return {operation}(1{ty}, 2{ty}); }}"
            )
            .unwrap();
        }
    }
    assert_accepted(&source, &[]);
}

#[test]
fn unresolved_integer_expressions_use_the_peer_or_the_bundled_option_context() {
    for operation in OPERATIONS {
        let source = format!(
            r"import std;
fn consume(value: std.Option<u8>) -> u8 {{
    return match(value) {{ std.Option::Some(n) => n, std.Option::None() => 0u8 }};
}}
fn sample() -> std.Option<u8> {{
    let left = {operation}(1 + 1, 2u8);
    let right = {operation}(1u8, 1 + 1);
    let annotated: std.Option<u8> = {operation}(1 + 1, 1 + 1);
    consume(left);
    consume(right);
    consume(annotated);
    consume({operation}(1 + 1, 1 + 1));
    return {operation}(1 + 1, 1 + 1);
}}
"
        );
        assert_accepted(&source, &[]);
    }
}

#[test]
fn absent_context_and_postfix_propagation_use_i32() {
    for operation in OPERATIONS {
        let source = format!(
            r"import std;
fn consume(value: std.Option<i32>) {{}}
fn sample() -> std.Option<u8> {{
    let inferred = {operation}(1 + 1, 2);
    consume(inferred);
    let value: i32 = {operation}(300, 2)?;
    return std.Option::<u8>::Some(value as u8);
}}
"
        );
        assert_accepted(&source, &[]);
    }
}

#[test]
fn non_integer_option_and_other_expectations_leave_the_default_at_i32() {
    for operation in OPERATIONS {
        for (declaration, ty) in [
            ("", "std.Option<bool>"),
            ("", "std.Option<str>"),
            ("", "std.Result<u8, i32>"),
            ("enum Option<T> { None, Some(T) }", "Option<u8>"),
            ("", "u8"),
        ] {
            let call = format!("{operation}(300, 1 + 1)");
            let source =
                format!("import std; {declaration} fn sample() {{ let value: {ty} = {call}; }}");
            let message = format!("expected `{ty}`, found `std.Option<i32>`");
            assert_rejected(&source, &[], &[(&message, &call)]);
        }
    }
}

#[test]
fn bundled_option_cannot_be_assigned_to_user_option_with_the_same_type_argument() {
    for operation in OPERATIONS {
        let call = format!("{operation}(1u8, 1u8)");
        let source = format!(
            "import std; enum Option<T> {{ None, Some(T) }} fn sample() {{ let value: Option<u8> = {call}; }}"
        );
        assert_rejected(
            &source,
            &[],
            &[("expected `Option<u8>`, found `std.Option<u8>`", &call)],
        );
    }
}

#[test]
fn imported_module_can_type_a_generic_body_with_its_own_std_import() {
    let source = "import shifts; fn main() -> i32 { return shifts.score(); }";
    let shifts = r"import std;
fn try_shift<T>(value: T) -> std.Option<i32> {
    let left = checked_shl(1, 2)?;
    return checked_shr(left, 1);
}
pub fn score() -> i32 {
    return match(try_shift::<bool>(true)) { std.Option::Some(n) => n, std.Option::None() => 0 };
}
";
    assert_accepted(source, &[("shifts.cyt", shifts)]);
}

#[test]
fn checked_shift_output_follows_reachability_in_both_profiles() {
    let unused = r#"import std;
extern "C" fn unreachable_amount() -> u64;
pub fn unused() -> std.Option<u64> { return checked_shr(1u64, unreachable_amount()); }
"#;
    let main = "import shifts; fn main() -> i32 { return 0; }";
    let selected = "import shifts; fn main() -> i32 { return shifts.score(); }";
    let live = r"pub fn score() -> i32 {
    return match(checked_shl(-7i8, 7)) {
        std.Option::Some(n) => if n == -128i8 { 0 } else { 1 },
        std.Option::None() => 2
    };
}
";
    for profile in PROFILES {
        let compile = |root, module| {
            compile_program(
                "main.cyt",
                &modules(root, &[("shifts.cyt", module)]),
                profile,
            )
            .unwrap()
        };
        assert_eq!(compile(main, unused), compile(main, ""));
        let with_unused = format!("{unused}{live}");
        let c = compile(selected, &with_unused);
        assert_eq!(c.matches("} cytlus_generic_enum_").count(), 1);
        let prototype = c
            .lines()
            .find(|line| {
                line.starts_with("static ") && line.contains(" shl_i8(") && line.ends_with(';')
            })
            .expect("the reachable shift must have a static prototype");
        let signature = prototype.trim_end_matches(';');
        assert_eq!(
            c.lines()
                .filter(|line| *line == format!("{signature} {{"))
                .count(),
            1,
            "the same static signature must define the reachable shift"
        );
        for omitted in ["shr_", "shl_u64", "unreachable_amount", "cytlus_trap"] {
            assert!(!c.contains(omitted), "{profile:?}: {omitted}");
        }
    }
}

#[test]
fn builtin_diagnostics_follow_call_resolution_order() {
    let explicit = "built-in operations do not accept explicit type arguments";
    for operation in OPERATIONS {
        let source = format!("fn {operation}() {{}}\nfn sample() {{ {operation}::<i32>(true); }}");
        let reserved = format!(
            "`{operation}` is reserved for an explicit overflow operation and cannot be used as a function name"
        );
        assert_rejected(&source, &[], &[(&reserved, operation)]);

        let source = format!("fn sample() {{ {operation}::<i32>(true); }}");
        assert_rejected(&source, &[], &[(explicit, "<i32>")]);

        let source = format!("fn sample() {{ /* 型 */ {operation}::<i32>(missing); }}");
        assert_rejected(
            &source,
            &[],
            &[
                (explicit, "<i32>"),
                ("undefined variable `missing`", "missing"),
            ],
        );

        let one_argument = format!("`{operation}` takes 2 argument(s) but 1 were supplied");
        let body = format!("fn sample() {{ {operation}(true); }}");
        assert_rejected(&body, &[], &[(&one_argument, operation)]);
        assert_rejected(
            &format!("import helper; {body}"),
            &[("helper.cyt", "pub fn sample() {}")],
            &[(&one_argument, operation)],
        );
        assert_rejected(
            &format!("import std; {body}"),
            &[("std.cyt", "pub enum Option<T> { None, Some(T) }")],
            &[(
                "module name `std` is reserved and cannot be defined by local file `std.cyt`",
                "std",
            )],
        );

        for (arguments, count) in [("", 0), ("true", 1), ("true, 2, 3", 3)] {
            let source = format!("import std; fn sample() {{ {operation}({arguments}); }}");
            let arity = format!("`{operation}` takes 2 argument(s) but {count} were supplied");
            assert_rejected(&source, &[], &[(&arity, operation)]);
        }
    }
}

#[test]
fn qualified_calls_and_value_references_follow_ordinary_name_resolution() {
    for operation in OPERATIONS {
        let qualified = format!("fn sample() {{ std.{operation}(1, 2); }}");
        let undefined = format!("undefined function `{operation}`");
        assert_rejected(&qualified, &[], &[(&undefined, operation)]);
        assert_rejected(
            &format!("import std; {qualified}"),
            &[],
            &[(&undefined, operation)],
        );
        assert_rejected(
            &format!("import std; fn sample() {{ let value = {operation}; }}"),
            &[],
            &[(&format!("undefined variable `{operation}`"), operation)],
        );
    }
}

#[test]
fn shifts_follow_existing_const_call_diagnostics() {
    for operation in OPERATIONS {
        let const_function = format!("const fn sample() -> i32 {{ return {operation}(true); }}");
        let undefined = format!("undefined const function `{operation}`");
        for source in [
            format!("const N: i32 = {operation}(true);"),
            format!("import std; {const_function}"),
            const_function.clone(),
            format!("struct Sample {{ elements: [u8; {operation}(true)] }}"),
        ] {
            assert_rejected(&source, &[], &[(&undefined, operation)]);
        }
        assert_rejected(
            &format!("const N: i32 = {operation}::<i32>(1, 2);"),
            &[],
            &[(
                "constant expressions do not support type arguments",
                "<i32>",
            )],
        );
    }
}

#[test]
fn invalid_operands_keep_the_checked_integer_diagnostics() {
    for operation in OPERATIONS {
        for (arguments, ty, selected) in [
            ("true, 2", "bool", "true"),
            ("1, 2.0f32", "f32", "2.0f32"),
            ("1, 2.0", "f64", "2.0"),
        ] {
            let source = format!("import std; fn sample() {{ {operation}({arguments}); }}");
            let message = format!("`{operation}` does not accept `{ty}`");
            assert_rejected(&source, &[], &[(&message, selected)]);
        }
        for (arguments, message, selected) in [
            ("1i32, 2u8", "expected `i32`, found `u8`", "2u8"),
            ("1u8, 256", "`256` does not fit in `u8`", "256"),
            ("1i8, -129", "`-129` does not fit in `i8`", "-129"),
            ("7u8, -1", "unary `-` does not accept `u8`", "1"),
        ] {
            let source = format!("import std; fn sample() {{ {operation}({arguments}); }}");
            assert_rejected(&source, &[], &[(message, selected)]);
        }
        let source =
            format!("import std; fn sample() {{ {operation}(1u8, 8); {operation}(1i8, -1); }}");
        assert_accepted(&source, &[]);
    }
}

#[test]
fn cli_renders_explicit_type_and_independent_argument_errors_in_source_order() {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join("checked_shifts_diagnostics");
    fs::create_dir_all(&directory).unwrap();
    for operation in OPERATIONS {
        let line = format!("fn sample() {{ {operation}::<i32>(missing); }}");
        fs::write(directory.join("main.cyt"), format!("{line}\n")).unwrap();
        let expected = format!(
            "error: built-in operations do not accept explicit type arguments
 --> main.cyt:1:28
  |
1 | {line}
  |                            ^^^^^

error: undefined variable `missing`
 --> main.cyt:1:34
  |
1 | {line}
  |                                  ^^^^^^^

"
        );
        for profile in PROFILES {
            let mut command = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
            if profile == TargetProfile::Freestanding {
                command.arg("--freestanding");
            }
            let output = command
                .current_dir(&directory)
                .arg("main.cyt")
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(1), "{profile:?}: {line}");
            assert!(output.stdout.is_empty(), "{profile:?}: {line}");
            let stderr = String::from_utf8(output.stderr).unwrap();
            assert_eq!(stderr, expected, "{profile:?}: {line}\n{stderr}");
        }
    }
}
