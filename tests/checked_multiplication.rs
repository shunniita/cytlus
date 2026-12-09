use cytlus::modules::InMemoryModuleSource;
use cytlus::{CompileInput, TargetProfile, compile, compile_program};

#[test]
fn multiplication_returns_the_bundled_option_of_the_input_type() {
    let source = r"
import std;
fn product(a: u32, b: u32) -> std.Option<u32> { return checked_mul(a, b); }
fn main() -> i32 {
    return match(product(6, 7)) { std.Option::Some(_) => 42, std.Option::None() => 0 };
}
";
    compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .expect("checked_mul returns the bundled Option of the operand type");
}

#[test]
fn a_dependency_can_use_64_bit_multiplication_with_its_own_std_import() {
    let mut modules = InMemoryModuleSource::new();
    modules.add_file(
        "main.cyt",
        "import products; fn main() -> i32 { return products.score(21); }",
    );
    modules.add_file(
        "products.cyt",
        r"
import std;
pub fn score(n: i64) -> i32 {
    let product: std.Option<i64> = checked_mul(n, 2);
    return match(product) { std.Option::Some(_) => 42, std.Option::None() => 0 };
}
",
    );
    compile_program("main.cyt", &modules, TargetProfile::Freestanding)
        .expect("the dependency uses its own direct import of the bundled std");
}

fn expect_diagnostic(source: &str, message: &str, selected: &str) {
    let failure = compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .expect_err("the diagnostic must prevent C generation");
    assert_eq!(failure.diagnostics.len(), 1, "{source}");
    let diagnostic = &failure.diagnostics[0];
    assert_eq!(diagnostic.message, message, "{source}");
    assert_eq!(
        &source[diagnostic.span.start..diagnostic.span.end],
        selected,
        "{source}"
    );
}

#[test]
fn multiplication_literals_use_the_peer_the_standard_context_or_i32() {
    let source = r"
import std;
fn take_u8(value: std.Option<u8>) -> i32 {
    return match(value) { std.Option::Some(n) => n as i32, std.Option::None() => 0 };
}
fn take_i32(value: std.Option<i32>) -> i32 {
    return match(value) { std.Option::Some(n) => n, std.Option::None() => 0 };
}
fn main() -> i32 {
    let annotated: std.Option<u8> = checked_mul(100, 3);
    let inferred = checked_mul(6, 7);
    take_u8(annotated);
    take_u8(checked_mul(100u8, 3));
    take_u8(checked_mul(100, 3u8));
    take_u8(checked_mul(wrapping_add(250, 8), 2u8));
    take_u8(checked_mul(100, 3));
    return take_i32(inferred);
}
";
    compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .expect("typed peers and the canonical Option supply their numeric types");
}

#[test]
fn multiplication_needs_no_import_and_reserves_local_std() {
    let (name, call) = ("checked_mul", "checked_mul(6, 7)");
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

#[test]
fn invalid_multiplication_calls_report_the_name_or_operand() {
    for (expression, message, selected) in [
        (
            "checked_mul(1)",
            "`checked_mul` takes 2 argument(s) but 1 were supplied",
            "checked_mul",
        ),
        (
            "checked_mul(1, 2, 3)",
            "`checked_mul` takes 2 argument(s) but 3 were supplied",
            "checked_mul",
        ),
        (
            "checked_mul(true, 1)",
            "`checked_mul` does not accept `bool`",
            "true",
        ),
        (
            "checked_mul(1, 2.0)",
            "`checked_mul` does not accept `f64`",
            "2.0",
        ),
        (
            "checked_mul(1i32, 1u8)",
            "expected `i32`, found `u8`",
            "1u8",
        ),
        ("checked_mul(256, 1u8)", "`256` does not fit in `u8`", "256"),
        (
            "checked_mul",
            "undefined variable `checked_mul`",
            "checked_mul",
        ),
        (
            "std.checked_mul(1, 2)",
            "undefined function `checked_mul`",
            "checked_mul",
        ),
    ] {
        let source =
            format!("import std; fn main() -> i32 {{ let value = {expression}; return 0; }}");
        expect_diagnostic(&source, message, selected);
    }
}

#[test]
fn expected_option_cannot_override_a_peer_or_supply_a_type_for_another_declaration() {
    for (declaration, statement, message, selected) in [
        (
            "enum Option<T> { None, Some(T) }",
            "let value: Option<u8> = checked_mul(300, 1);",
            "expected `Option<u8>`, found `std.Option<i32>`",
            "checked_mul(300, 1)",
        ),
        (
            "",
            "let value: std.Option<i64> = checked_mul(300, 1i32);",
            "expected `std.Option<i64>`, found `std.Option<i32>`",
            "checked_mul(300, 1i32)",
        ),
        (
            "",
            "let value: std.Option<u8> = checked_mul(300, 1);",
            "`300` does not fit in `u8`",
            "300",
        ),
    ] {
        let source =
            format!("import std; {declaration} fn main() -> i32 {{ {statement} return 0; }}");
        expect_diagnostic(&source, message, selected);
    }
}
