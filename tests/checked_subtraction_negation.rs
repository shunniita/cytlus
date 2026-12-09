use cytlus::modules::InMemoryModuleSource;
use cytlus::{CompileInput, TargetProfile, compile, compile_program};

#[test]
fn checked_sub_returns_the_bundled_option_of_the_input_type() {
    let source = r"
import std;
fn difference(a: u8, b: u8) -> std.Option<u8> { return checked_sub(a, b); }
fn main() -> i32 {
    return match(difference(50, 8)) { std.Option::Some(value) => value as i32, std.Option::None() => 0 };
}
";
    compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .expect("checked_sub returns the bundled Option of the operand type");
}

#[test]
fn a_dependency_can_use_checked_neg_with_its_own_std_import() {
    let mut modules = InMemoryModuleSource::new();
    modules.add_file(
        "main.cyt",
        "import signs; fn main() -> i32 { return signs.reflect(-42); }",
    );
    modules.add_file(
        "signs.cyt",
        r"
import std;
pub fn reflect(value: i8) -> i32 {
    let result: std.Option<i8> = checked_neg(value);
    return match(result) { std.Option::Some(number) => number as i32, std.Option::None() => 0 };
}
",
    );
    compile_program("main.cyt", &modules, TargetProfile::Freestanding)
        .expect("the dependency uses the bundled Option from its own import");
}

fn expect_diagnostic(source: &str, message: &str, fragment: &str) {
    let failure = compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .expect_err("the diagnostic must prevent C output");
    assert_eq!(failure.diagnostics.len(), 1, "{source}");
    let diagnostic = &failure.diagnostics[0];
    assert_eq!(diagnostic.message, message, "{source}");
    assert_eq!(
        &source[diagnostic.span.start..diagnostic.span.end],
        fragment,
        "{source}"
    );
}

#[test]
fn integer_inference_uses_the_peer_the_standard_context_or_i32() {
    let source = r"
import std;
fn take_u8(value: std.Option<u8>) -> i32 {
    return match(value) { std.Option::Some(n) => n as i32, std.Option::None() => 0 };
}
fn take_i32(value: std.Option<i32>) -> i32 {
    return match(value) { std.Option::Some(n) => n, std.Option::None() => 0 };
}
fn main() -> i32 {
    let contextual: std.Option<i8> = checked_neg(-128);
    let by_peer = checked_sub(42, 1u8);
    let default_neg = checked_neg(2);
    let default_sub = checked_sub(9, 2);
    take_u8(by_peer);
    take_u8(checked_sub(42u8, 1));
    take_u8(checked_sub(255, 1));
    take_i32(default_sub);
    return take_i32(default_neg);
}
";
    compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .expect("the declared result type preserves each chosen integer width");
}

#[test]
fn both_operations_need_no_import_and_reserve_local_std() {
    for (name, call) in [
        ("checked_sub", "checked_sub(42, 1)"),
        ("checked_neg", "checked_neg(42)"),
    ] {
        let body = format!("fn main() -> i32 {{ let value = {call}; return 0; }}");
        compile(CompileInput {
            source_name: "main.cyt",
            source: &body,
        })
        .unwrap_or_else(|failure| panic!("{name} needs no import: {:?}", failure.diagnostics));

        let mut modules = InMemoryModuleSource::new();
        modules.add_file("main.cyt", format!("import helper; {body}"));
        modules.add_file("helper.cyt", "pub fn value() -> i32 { return 42; }");
        compile_program("main.cyt", &modules, TargetProfile::Hosted).unwrap_or_else(|failure| {
            panic!("{name} beside a plain module: {:?}", failure.diagnostics)
        });

        let source = format!("import std; {body}");
        modules.add_file("main.cyt", &source);
        modules.add_file("std.cyt", "pub enum Option<T> { None, Some(T) }");
        let failure = compile_program("main.cyt", &modules, TargetProfile::Hosted)
            .expect_err("an exact local std.cyt is reserved");
        assert_eq!(failure.diagnostics.len(), 1, "{source}");
        let diagnostic = &failure.diagnostics[0];
        let (file, span) = failure.sources.locate(diagnostic.span);
        assert_eq!(
            diagnostic.message,
            "module name `std` is reserved and cannot be defined by local file `std.cyt`"
        );
        assert_eq!(file.display_path, "main.cyt");
        assert_eq!(&source[span.start..span.end], "std");
    }
}

#[test]
fn arity_type_value_and_range_errors_point_to_the_invalid_expression() {
    for (expression, message, fragment) in [
        (
            "checked_sub(1)",
            "`checked_sub` takes 2 argument(s) but 1 were supplied",
            "checked_sub",
        ),
        (
            "checked_neg()",
            "`checked_neg` takes 1 argument(s) but 0 were supplied",
            "checked_neg",
        ),
        (
            "checked_neg(1, 2)",
            "`checked_neg` takes 1 argument(s) but 2 were supplied",
            "checked_neg",
        ),
        ("checked_sub(1i8, 1u8)", "expected `i8`, found `u8`", "1u8"),
        ("checked_sub(256, 1u8)", "`256` does not fit in `u8`", "256"),
        (
            "checked_neg(false)",
            "`checked_neg` does not accept `bool`",
            "false",
        ),
        (
            "checked_sub(1, 2.0)",
            "`checked_sub` does not accept `f64`",
            "2.0",
        ),
        (
            "checked_neg(1u8)",
            "`checked_neg` requires a signed integer, found `u8`",
            "1u8",
        ),
        (
            "checked_sub",
            "undefined variable `checked_sub`",
            "checked_sub",
        ),
        (
            "checked_neg",
            "undefined variable `checked_neg`",
            "checked_neg",
        ),
        (
            "std.checked_sub(1, 2)",
            "undefined function `checked_sub`",
            "checked_sub",
        ),
        (
            "std.checked_neg(1)",
            "undefined function `checked_neg`",
            "checked_neg",
        ),
    ] {
        let source =
            format!("import std; fn main() -> i32 {{ let value = {expression}; return 0; }}");
        expect_diagnostic(&source, message, fragment);
    }
}

#[test]
fn result_context_respects_nominal_identity_known_peers_and_signedness() {
    for (declaration, statement, message, fragment) in [
        (
            "enum Option<T> { None, Some(T) }",
            "let value: Option<i8> = checked_neg(128);",
            "expected `Option<i8>`, found `std.Option<i32>`",
            "checked_neg(128)",
        ),
        (
            "",
            "let value: std.Option<i64> = checked_sub(300, 1i32);",
            "expected `std.Option<i64>`, found `std.Option<i32>`",
            "checked_sub(300, 1i32)",
        ),
        (
            "",
            "let value: std.Option<u8> = checked_neg(1);",
            "`checked_neg` requires a signed integer, found `u8`",
            "1",
        ),
        (
            "",
            "let value: std.Option<i8> = checked_neg(128);",
            "`128` does not fit in `i8`",
            "128",
        ),
    ] {
        let source =
            format!("import std; {declaration} fn main() -> i32 {{ {statement} return 0; }}");
        expect_diagnostic(&source, message, fragment);
    }
}

#[test]
fn an_addition_only_failure_retains_the_existing_source_map_path() {
    let mut modules = InMemoryModuleSource::new();
    modules.add_file(
        "main.cyt",
        "import std; fn main() -> i32 { let value = checked_add(true, 2); return 0; }",
    );
    let failure = compile_program("main.cyt", &modules, TargetProfile::Hosted)
        .expect_err("a bool is not an addition operand");
    assert_eq!(failure.diagnostics.len(), 1);
    let files = failure.sources.files();
    assert_eq!(files.len(), 3);
    assert_eq!(files[2].display_path, "<cytlus:checked-add>");
}
