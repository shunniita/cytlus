use cytlus::modules::InMemoryModuleSource;
use cytlus::{CompileInput, TargetProfile, compile, compile_program};

const EXAMPLE: &str = r"
import std;
fn read(a: i8, b: i8) -> i32 {
    let result: std.Option<i8> = checked_add(a, b);
    return match(result) { std.Option::Some(n) => n as i32, std.Option::None() => 0 };
}
fn main() -> i32 { return read(42i8, 1i8) + read(127i8, 1i8) + read(-128i8, -1i8); }
";

#[test]
fn single_source_checked_add_returns_the_bundled_option() {
    compile(CompileInput {
        source_name: "main.cyt",
        source: EXAMPLE,
    })
    .expect("checked_add must return the same Option as the visible standard declaration");
}

#[test]
fn a_dependency_can_use_checked_add_with_its_own_std_import() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "main.cyt",
        "import empty; import counts; fn main() -> i32 { return counts.answer(); }",
    );
    sources.add_file("empty.cyt", "");
    sources.add_file(
        "counts.cyt",
        r"
import std;
pub fn answer() -> i32 {
    return match(checked_add(39, 3)) { std.Option::Some(n) => n, std.Option::None() => 0 };
}
",
    );
    compile_program("main.cyt", &sources, TargetProfile::Freestanding)
        .expect("the std import and checked_add belong to the dependency module");
}

#[test]
fn literals_use_the_integer_peer_the_standard_result_context_or_i32() {
    let source = r"
import std;
fn take_u8(value: std.Option<u8>) -> i32 {
    return match(value) { std.Option::Some(n) => n as i32, std.Option::None() => 0 };
}
fn take_i32(value: std.Option<i32>) -> i32 {
    return match(value) { std.Option::Some(n) => n, std.Option::None() => 0 };
}
fn main() -> i32 {
    let annotated: std.Option<u8> = checked_add(250, 6);
    let inferred = checked_add(1, 2);
    take_u8(checked_add(wrapping_add(250, 8), 1u8));
    take_u8(checked_add(1u8, 2));
    take_u8(checked_add(250, 6));
    return take_u8(annotated) + take_i32(inferred);
}
";
    compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .expect("the standard result supplies a type only when neither integer operand has one");
}

#[test]
fn checked_add_needs_no_import_and_reserves_local_std() {
    let (name, call) = ("checked_add", "checked_add(1, 2)");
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
fn incorrect_calls_report_the_offending_name_or_operand() {
    for (expression, message, fragment) in [
        (
            "checked_add(1)",
            "`checked_add` takes 2 argument(s) but 1 were supplied",
            "checked_add",
        ),
        (
            "checked_add(1, 2, 3)",
            "`checked_add` takes 2 argument(s) but 3 were supplied",
            "checked_add",
        ),
        (
            "checked_add(true, 1)",
            "`checked_add` does not accept `bool`",
            "true",
        ),
        (
            "checked_add(1, 2.0)",
            "`checked_add` does not accept `f64`",
            "2.0",
        ),
        (
            "checked_add(1i8, 2i16)",
            "expected `i8`, found `i16`",
            "2i16",
        ),
        ("checked_add(256, 1u8)", "`256` does not fit in `u8`", "256"),
        (
            "checked_add",
            "undefined variable `checked_add`",
            "checked_add",
        ),
        (
            "std.checked_add(1, 2)",
            "undefined function `checked_add`",
            "checked_add",
        ),
    ] {
        let source =
            format!("import std; fn main() -> i32 {{ let result = {expression}; return 0; }}");
        let failure = compile(CompileInput {
            source_name: "main.cyt",
            source: &source,
        })
        .expect_err("a diagnostic must prevent C output");
        assert_eq!(failure.diagnostics.len(), 1, "{expression}");
        let diagnostic = &failure.diagnostics[0];
        assert_eq!(diagnostic.message, message, "{expression}");
        assert_eq!(
            &source[diagnostic.span.start..diagnostic.span.end],
            fragment,
            "{expression}"
        );
    }
}

#[test]
fn neither_a_different_option_nor_an_expected_type_overrules_the_operand_type() {
    for (declaration, value, expected) in [
        (
            "enum Option<T> { None, Some(T) }",
            "checked_add(300, 1)",
            "Option<u8>",
        ),
        ("", "checked_add(1, 2i32)", "std.Option<i64>"),
    ] {
        let source = format!(
            "import std; {declaration} fn main() -> i32 {{ let result: {expected} = {value}; return 0; }}"
        );
        let failure = compile(CompileInput {
            source_name: "main.cyt",
            source: &source,
        })
        .expect_err("the actual result type is std.Option<i32>");
        assert_eq!(failure.diagnostics.len(), 1);
        let diagnostic = &failure.diagnostics[0];
        assert_eq!(
            diagnostic.message,
            format!("expected `{expected}`, found `std.Option<i32>`")
        );
        assert_eq!(&source[diagnostic.span.start..diagnostic.span.end], value);
    }
}
