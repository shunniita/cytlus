use cytlus::{CompileInput, TargetProfile, compile, compile_with_profile};

const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];

fn emit(source: &str, profile: TargetProfile) -> String {
    compile_with_profile(
        CompileInput {
            source_name: "char.cyt",
            source,
        },
        profile,
    )
    .unwrap_or_else(|failure| panic!("{source}: {:?}", failure.diagnostics))
}

fn messages(source: &str) -> Vec<String> {
    compile(CompileInput {
        source_name: "char.cyt",
        source,
    })
    .expect_err("the program must not generate C")
    .diagnostics
    .into_iter()
    .map(|diagnostic| diagnostic.message)
    .collect()
}

#[test]
fn char_variables_parameters_and_returns_compile_in_both_profiles() {
    let source = r#"fn id(c: char) -> char { return c; }
        fn main() -> i32 {
            let a: char = 'A';
            let b = id('あ');
            let c: [char; 2] = ['a', '😀'];
            return 0;
        }"#;
    for profile in PROFILES {
        let c = emit(source, profile);
        for expected in [
            "u32 id(u32 c)",
            "const u32 a = 65;",
            "const u32 b = id(12354);",
            "const cytlus_array_char_2 c = { { 97, 128512 } };",
        ] {
            assert!(c.contains(expected), "{profile:?}: missing {expected}\n{c}");
        }
    }
}

#[test]
fn a_char_literal_emits_the_same_c_as_the_u32_literal_of_its_value() {
    let with = |literal: &str, profile| {
        emit(
            &format!("fn main() -> i32 {{ let a = {literal}; let b = a; return 0; }}"),
            profile,
        )
    };
    for profile in PROFILES {
        assert_eq!(with("'A'", profile), with("65u32", profile));
        assert_eq!(with("'\\u{1F600}'", profile), with("128512u32", profile));
        assert_eq!(with("'\\0'", profile), with("0u32", profile));
    }
}

#[test]
fn char_is_a_reserved_type_name_wherever_str_is() {
    for (template, kind) in [
        ("fn NAME() {}", "function"),
        ("const fn NAME() -> i32 { return 1; }", "function"),
        ("struct NAME { x: i32 }", "struct"),
        ("extern \"C\" type NAME;", "opaque type"),
        ("enum NAME { A }", "enum"),
        ("enum E { NAME }", "variant"),
        ("enum E { NAME(i32) }", "variant"),
        ("trait NAME { fn m(); }", "trait"),
        ("trait T { fn NAME(); }", "function"),
        ("struct S {} impl S { fn NAME() {} }", "function"),
        ("fn f(NAME: i32) {}", "parameter"),
        ("const fn g(NAME: i32) -> i32 { return 1; }", "parameter"),
        ("const NAME: i32 = 1;", "constant"),
        ("struct Bad<NAME> {}", "type parameter"),
        ("fn f<NAME>() {}", "type parameter"),
        ("fn f() { let NAME = 1; }", "variable"),
        ("fn f() { let (NAME, b) = (1, 2); }", "variable"),
        ("fn f() { for NAME in [1, 2] {} }", "variable"),
        (
            "fn f() { let g = fn(NAME: i32) -> i32 { return 1; }; }",
            "variable",
        ),
        (
            "enum E { A(i32) } fn f(e: E) -> i32 { return match (e) { E::A(NAME) => 1 }; }",
            "variable",
        ),
    ] {
        for name in ["str", "char"] {
            let source = template.replace("NAME", name);
            let expected = format!("reserved type name `{name}` cannot be used as a {kind} name");
            assert!(
                messages(&source).contains(&expected),
                "{source}: expected {expected}"
            );
        }
    }
}

#[test]
fn a_field_named_char_keeps_its_existing_c_keyword_diagnostic() {
    // 予約型名の検査はfield名に及ばない。`char` が拒否されるのはCのキーワードだからで、`str` とは別の理由。
    assert_eq!(
        messages("struct S { char: i32 }"),
        ["`char` is a C keyword and cannot be used as a field name"]
    );
}

fn run_c(name: &str, c: &str, expected_exit: i32) {
    run_c_checked(name, c, |run| {
        assert_eq!(run.status.code(), Some(expected_exit), "{run:?}");
    });
}

fn run_c_checked(name: &str, c: &str, check: impl Fn(&std::process::Output)) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("char_type_e2e_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join(format!("{name}.c"));
    std::fs::write(&source, c).unwrap();
    for compiler in ["gcc", "clang"] {
        let exe = dir.join(format!("{name}_{compiler}.exe"));
        let build = std::process::Command::new(compiler)
            .args([
                "-std=c99",
                "-pedantic-errors",
                "-Wall",
                "-Wextra",
                "-Werror",
            ])
            .arg(&source)
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap_or_else(|error| panic!("failed to run {compiler}: {error}"));
        assert!(
            build.status.success() && build.stderr.is_empty(),
            "{compiler}: {}\n{c}",
            String::from_utf8_lossy(&build.stderr)
        );
        let run = std::process::Command::new(&exe).output().unwrap();
        check(&run);
    }
}

/// 各検査が失敗したとき、その番号を終了コードにするプログラムを作る。
fn checks_program(checks: &[&str]) -> String {
    let mut body = String::new();
    for (index, check) in checks.iter().enumerate() {
        body.push_str(&format!("if (!({check})) {{ return {}; }}\n", index + 1));
    }
    format!("fn main() -> i32 {{\n{body}return 0;\n}}")
}

#[test]
fn the_six_comparisons_order_chars_by_scalar_value_at_run_time() {
    let mut checks = Vec::new();
    for (a, b) in [
        ("'\\0'", "'A'"),
        ("'A'", "'B'"),
        ("'\\u{FFFF}'", "'\\u{10000}'"),
        ("'\\u{D7FF}'", "'\\u{E000}'"),
        ("'\\u{10FFFE}'", "'\\u{10FFFF}'"),
        ("'A'", "'あ'"),
    ] {
        for (op, forward, backward) in [
            ("<", true, false),
            ("<=", true, false),
            (">", false, true),
            (">=", false, true),
            ("==", false, false),
            ("!=", true, true),
        ] {
            for (x, y, expected) in [
                (a, b, forward),
                (b, a, backward),
                (a, a, matches!(op, "<=" | ">=" | "==")),
            ] {
                checks.push(if expected {
                    format!("{x} {op} {y}")
                } else {
                    format!("!({x} {op} {y})")
                });
            }
        }
    }
    let checks: Vec<&str> = checks.iter().map(String::as_str).collect();
    let source = checks_program(&checks);
    for (index, profile) in PROFILES.into_iter().enumerate() {
        let c = emit(&source, profile);
        assert!(!c.contains("cytlus_str_eq"), "{c}");
        run_c(&format!("scalar_order_{index}"), &c, 0);
    }
}

#[test]
fn char_literal_values_are_revalidated_through_u32_comparison() {
    let source = r#"fn main() -> i32 {
        let a: char = 'A';
        let nul: char = '\0';
        let top: char = '\u{10FFFF}';
        let smile: char = '😀';
        if (a == 'A' && nul == '\0' && top == '\u{10FFFF}' && smile == '\u{1F600}') {
            return 0;
        }
        return 1;
    }"#;
    for (index, profile) in PROFILES.into_iter().enumerate() {
        run_c(
            &format!("literal_values_{index}"),
            &emit(source, profile),
            0,
        );
    }
}

#[test]
fn builtin_bounds_accept_char_in_generic_functions() {
    let source = r#"fn lesser<T: Copy + Ord>(a: T, b: T) -> T { if (a < b) { return a; } return b; }
        fn same<T: Copy + Eq>(a: T, b: T) -> bool { return a == b; }
        fn main() -> i32 {
            if (lesser::<char>('B', 'A') != 'A') { return 1; }
            if (!same::<char>('\u{10FFFF}', '\u{10FFFF}')) { return 2; }
            if (std.min::<char>('\u{10000}', '\u{FFFF}') != '\u{FFFF}') { return 3; }
            if (std.max::<char>('\u{10000}', '\u{FFFF}') != '\u{10000}') { return 4; }
            if (std.clamp::<char>('z', 'a', 'f') != 'f') { return 5; }
            if (std.clamp::<char>('\0', 'a', 'f') != 'a') { return 6; }
            return 0;
        }"#;
    for (index, profile) in PROFILES.into_iter().enumerate() {
        run_c(
            &format!("generic_bounds_{index}"),
            &emit(source, profile),
            0,
        );
    }
}

#[test]
fn operators_other_than_comparison_reject_char() {
    for (source, message, text) in [
        (
            "fn f(c: char) -> char { return -c; }",
            "unary `-` does not accept `char`",
            "c",
        ),
        (
            "fn f(c: char) -> char { return !c; }",
            "`!` does not accept `char`",
            "c",
        ),
        (
            "fn f(c: char) -> char { return ~c; }",
            "`~` does not accept `char`",
            "c",
        ),
        (
            "fn f(c: char) -> char { return c + c; }",
            "`+` does not accept `char`",
            "c",
        ),
        (
            "fn f(c: char) -> char { return c - c; }",
            "`-` does not accept `char`",
            "c",
        ),
        (
            "fn f(c: char) -> char { return c * c; }",
            "`*` does not accept `char`",
            "c",
        ),
        (
            "fn f(c: char) -> char { return c / c; }",
            "`/` does not accept `char`",
            "c",
        ),
        (
            "fn f(c: char) -> char { return c % c; }",
            "`%` does not accept `char`",
            "c",
        ),
        (
            "fn f(c: char) -> char { return c & c; }",
            "`&` does not accept `char`",
            "c",
        ),
        (
            "fn f(c: char) -> char { return c | c; }",
            "`|` does not accept `char`",
            "c",
        ),
        (
            "fn f(c: char) -> char { return c ^ c; }",
            "`^` does not accept `char`",
            "c",
        ),
        (
            "fn f(c: char) -> char { return c << c; }",
            "`<<` does not accept `char`",
            "c",
        ),
        (
            "fn f(c: char) -> char { return c >> 1u32; }",
            "`>>` does not accept `char`",
            "c",
        ),
        (
            "fn f(c: char) -> bool { return c && c; }",
            "`&&` does not accept `char`",
            "c",
        ),
        (
            "fn f(c: char) -> bool { return c || c; }",
            "`||` does not accept `char`",
            "c",
        ),
        (
            "fn f(c: char) { let mut d = c; d += c; }",
            "`+` does not accept `char`",
            "d",
        ),
        (
            "fn f(c: char) { let mut d = c; d -= 1u32; }",
            "`-` does not accept `char`",
            "d",
        ),
        (
            "fn f(c: char) { let mut d = c; d <<= 1u32; }",
            "`<<` does not accept `char`",
            "d",
        ),
        (
            "fn f(c: char) { let mut d = c; d |= c; }",
            "`|` does not accept `char`",
            "d",
        ),
        (
            "fn f(c: char, n: u32) -> bool { return c == n; }",
            "expected `char`, found `u32`",
            "==",
        ),
        (
            "fn f(c: char, n: u32) -> bool { return n < c; }",
            "expected `u32`, found `char`",
            "<",
        ),
        (
            "fn f(c: char, s: str) -> bool { return c == s; }",
            "expected `char`, found `str`",
            "==",
        ),
        (
            "fn f(c: char) -> bool { return c == 65; }",
            "expected `char`, found `i32`",
            "==",
        ),
    ] {
        let failure = compile(CompileInput {
            source_name: "char.cyt",
            source,
        })
        .expect_err("the program must not generate C");
        let first = &failure.diagnostics[0];
        assert!(
            failure.diagnostics.iter().all(|d| d.message == message),
            "{source}: {:?}",
            failure.diagnostics
        );
        let found = &source[first.span.start..first.span.end];
        assert_eq!(found, text, "{source}: {first:?}");
    }
}

const HELPERS: &str = r#"
#include <stdlib.h>
void cytlus_trap_handler(void) { exit(99); }
static i32 trace_log;
i32 record(i32 digit) { trace_log = trace_log * 10 + digit; return digit; }
i32 recorded(void) { return trace_log; }
"#;

const CONTAINER_PROGRAM: &str = r#"
import std;
struct Pair { a: char, b: char }
enum Slot { Full(char), Empty }
struct W<T> { v: T }
fn ident<T>(x: T) -> T { return x; }
fn slot_value(s: Slot) -> char {
    return match (s) { Slot::Full(c) => c, Slot::Empty() => 'z' };
}
fn first(chars: &[char]) -> char { return chars[0]; }
fn bump(c: &mut char) { c = 'B'; }
fn fill(chars: &mut [char]) { chars[1] = '😀'; }
fn peek(c: &char) -> char { return c; }
fn opt_value(o: std.Option<char>) -> i32 {
    return match (o) { std.Option::Some(c) => 1, std.Option::None() => 0 };
}
fn main() -> i32 {
    let p = Pair { a: 'a', b: 'あ' };
    if (p.a != 'a' || p.b != 'あ') { return 1; }
    if (slot_value(Slot::Full('q')) != 'q' || slot_value(Slot::Empty()) != 'z') { return 2; }
    let grid: [[char; 2]; 2] = [['a', 'b'], ['c', '\u{10FFFF}']];
    if (grid[1][1] != '\u{10FFFF}' || grid[0][1] != 'b') { return 3; }
    let t = ('x', 7);
    if (t.0 != 'x' || t.1 != 7) { return 4; }
    if (ident('m') != 'm') { return 5; }
    let wc = W::<char> { v: 'w' };
    let wu = W::<u32> { v: 9 };
    if (wc.v != 'w' || wu.v != 9) { return 6; }
    let o = std.Option::<char>::Some('o');
    if (opt_value(o) != 1 || opt_value(std.Option::<char>::None()) != 0) { return 7; }
    let mut c = 'a';
    bump(&mut c);
    if (c != 'B' || peek(&c) != 'B') { return 8; }
    let mut arr: [char; 2] = ['a', 'b'];
    fill(&mut arr);
    if (arr[1] != '😀' || arr[0] != 'a' || first(&arr) != 'a') { return 9; }
    return 0;
}
"#;

#[test]
fn chars_work_as_fields_payloads_elements_and_generic_arguments() {
    for (index, profile) in PROFILES.into_iter().enumerate() {
        let c = format!("{}{HELPERS}", emit(CONTAINER_PROGRAM, profile));
        run_c(&format!("containers_{index}"), &c, 0);
    }
}

#[test]
fn multi_argument_char_calls_evaluate_in_source_order() {
    let source = r#"
extern "C" fn record(digit: i32) -> i32;
extern "C" fn recorded() -> i32;
fn tick(digit: i32, c: char) -> char { record(digit); return c; }
fn three(a: char, b: char, c: char) -> char { if (a < b) { return c; } return a; }
fn int_three(a: i32, b: i32, c: i32) -> i32 { return a + b + c; }
fn main() -> i32 {
    let r = three(tick(1, 'a'), tick(2, 'b'), tick(3, 'c'));
    if (r != 'c' || recorded() != 123) { return 1; }
    int_three(record(4), record(5), record(6));
    if (recorded() != 123456) { return 2; }
    return 0;
}
"#;
    for (index, profile) in PROFILES.into_iter().enumerate() {
        let c = format!("{}{HELPERS}", emit(source, profile));
        run_c(&format!("call_order_{index}"), &c, 0);
    }
}

#[test]
fn deeply_nested_char_calls_spill_through_the_call_sequence() {
    let depth = 128;
    let source = format!(
        "fn id(x: char) -> char {{ return x; }} fn main() -> i32 {{ if ({}'a'{} == 'a') {{ return 0; }} return 1; }}",
        "id(".repeat(depth),
        ")".repeat(depth),
    );
    for (index, profile) in PROFILES.into_iter().enumerate() {
        let c = emit(&source, profile);
        assert!(c.contains("id((u32)cytlus_call_spills_u64["), "{c}");
        run_c(
            &format!("nested_calls_{index}"),
            &format!("{c}{HELPERS}"),
            0,
        );
    }
}

fn program_diagnostics(source: &str) -> Vec<(String, String)> {
    let mut files = cytlus::modules::InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    let mut seen = Vec::new();
    for profile in PROFILES {
        let plain = cytlus::compile_program("main.cyt", &files, profile)
            .expect_err("the program must not generate C");
        let with_header = cytlus::compile_program_with_header("main.cyt", &files, profile)
            .expect_err("the program must not generate a header");
        let summarize = |failure: &cytlus::ProgramFailure| {
            failure
                .diagnostics
                .iter()
                .map(|d| {
                    (
                        d.message.clone(),
                        source[d.span.start..d.span.end].to_string(),
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(summarize(&plain), summarize(&with_header), "{source}");
        seen = summarize(&plain);
    }
    seen
}

const CONST_CHAR: &str = "constant evaluation does not support `char`";
const EXTERNAL: &str = "external function types must be fixed-width integers, C integer types, f32, f64, bool or `#[repr(C)]` structs (Unit is allowed only as a return type)";
const EXPORTED: &str = "exported function types must be fixed-width integers, C integer types, f32, f64, bool or `#[repr(C)]` structs (Unit is allowed only as a return type)";
const REPR_C_FIELD: &str = "`#[repr(C)]` struct fields must be fixed-width integers, f32, f64, bool or `#[repr(C)]` structs";

#[test]
fn constant_evaluation_rejects_char_types_and_literals() {
    for (source, expected) in [
        ("const C: char = 'a';", vec![(CONST_CHAR, "char")]),
        ("const N: i32 = 'a';", vec![(CONST_CHAR, "'a'")]),
        (
            "const B: bool = 'a' < 'b';",
            vec![(CONST_CHAR, "'a'"), (CONST_CHAR, "'b'")],
        ),
        (
            "const fn f(c: char) -> i32 { return 1; }",
            vec![(CONST_CHAR, "char")],
        ),
        (
            "const fn f() -> char { return 1; }",
            vec![(CONST_CHAR, "char"), ("expected `char`, found `i32`", "1")],
        ),
        (
            "const fn f() -> bool { return 'a' == 'b'; }",
            vec![(CONST_CHAR, "'a'"), (CONST_CHAR, "'b'")],
        ),
    ] {
        let expected: Vec<(String, String)> = expected
            .into_iter()
            .map(|(m, t)| (m.to_string(), t.to_string()))
            .collect();
        assert_eq!(program_diagnostics(source), expected, "{source}");
    }
}

#[test]
fn the_c_boundary_rejects_char_without_reaching_the_header() {
    for (source, expected) in [
        ("extern \"C\" fn f(c: char);", vec![(EXTERNAL, "char")]),
        ("extern \"C\" fn f() -> char;", vec![(EXTERNAL, "char")]),
        ("#[export] fn f(c: char) {}", vec![(EXPORTED, "char")]),
        (
            "#[export] fn f() -> char { return 'a'; }",
            vec![(EXPORTED, "char")],
        ),
        (
            "#[repr(C)] struct S { c: char }",
            vec![(REPR_C_FIELD, "char")],
        ),
        (
            "#[repr(C)] struct S { c: [char; 2] }",
            vec![(REPR_C_FIELD, "[char; 2]")],
        ),
        (
            "extern \"C\" fn f(c: &[char]);",
            vec![
                (
                    "slice parameter `c` of an external C function needs a length parameter marked `#[length_of(c)]`",
                    "&[char]",
                ),
                (
                    "external C slice elements must be fixed-width integers, `c_char` or `#[repr(C)]` structs",
                    "&[char]",
                ),
            ],
        ),
        (
            "extern \"C\" fn f(c: std.Option<char>);",
            vec![(
                "generic types cannot be used in external function types at the external C boundary",
                "std.Option<char>",
            )],
        ),
        (
            "extern \"C\" fn f(c: (char, i32));",
            vec![(EXTERNAL, "(char, i32)")],
        ),
        (
            "#[export] fn f(c: [char; 2]) {}",
            vec![(EXPORTED, "[char; 2]")],
        ),
    ] {
        let expected: Vec<(String, String)> = expected
            .into_iter()
            .map(|(m, t)| (m.to_string(), t.to_string()))
            .collect();
        assert_eq!(program_diagnostics(source), expected, "{source}");
    }
}

const PATTERN_PROGRAM: &str = r#"
import std;
struct Pair { a: char, b: i32 }
enum Slot { Full(char), Empty }
fn class(c: char) -> i32 {
    return match (c) {
        '0'..='9' => 1,
        'a'..'z' | 'A'..='Z' => 2,
        'z' => 3,
        '\u{D7FF}'..='\u{E000}' => 4,
        '\u{10000}'..='\u{10FFFF}' => 5,
        _ => 6,
    };
}
fn lower_only(c: char) -> i32 {
    return match (c) { 'a'..='z' => 1, _ => 0 };
}
fn all_ranges(c: char) -> i32 {
    return match (c) { '\u{0}'..='\u{D7FF}' => 1, '\u{E000}'..='\u{10FFFF}' => 2 };
}
fn guarded(c: char, on: bool) -> i32 {
    return match (c) { 'x' if on => 1, 'x' => 2, 'a'..='f' if on => 3, _ => 4 };
}
fn slot(s: Slot) -> i32 {
    return match (s) { Slot::Full('a'..='m') => 1, Slot::Full(_) => 2, Slot::Empty() => 3 };
}
fn pair(p: Pair) -> i32 {
    return match (p) { Pair { a: 'q', b: 1 } => 1, Pair { a: 'a'..'q', .. } => 2, _ => 3 };
}
fn tuple(t: (char, bool)) -> i32 {
    return match (t) { ('a' | 'b', true) => 1, ('c'..='e', _) => 2, (_, false) => 3, (_, true) => 4 };
}
fn array(a: [char; 2]) -> i32 {
    return match (a) { ['a', 'b'] => 1, ['a', _] => 2, [_, 'z'] => 3, _ => 4 };
}
fn opt(o: std.Option<char>) -> i32 {
    return match (o) { std.Option::Some('\u{80}'..='\u{10FFFF}') => 1, _ => 0 };
}
fn main() -> i32 {
    if (class('5') != 1 || class('b') != 2 || class('Q') != 2 || class('z') != 3) { return 1; }
    if (class('\u{D7FF}') != 4 || class('\u{E000}') != 4 || class('\u{E001}') != 6) { return 2; }
    if (class('\u{10000}') != 5 || class('\u{10FFFF}') != 5 || class('!') != 6) { return 3; }
    if (lower_only('a') != 1 || lower_only('z') != 1 || lower_only('`') != 0 || lower_only('{') != 0) { return 4; }
    if (all_ranges('\u{D7FF}') != 1 || all_ranges('\u{E000}') != 2 || all_ranges('\0') != 1) { return 5; }
    if (guarded('x', true) != 1 || guarded('x', false) != 2 || guarded('c', true) != 3 || guarded('c', false) != 4) { return 6; }
    if (slot(Slot::Full('m')) != 1 || slot(Slot::Full('n')) != 2 || slot(Slot::Empty()) != 3) { return 7; }
    if (pair(Pair { a: 'q', b: 1 }) != 1 || pair(Pair { a: 'p', b: 9 }) != 2 || pair(Pair { a: 'q', b: 2 }) != 3) { return 8; }
    if (tuple(('b', true)) != 1 || tuple(('d', false)) != 2 || tuple(('x', false)) != 3 || tuple(('x', true)) != 4) { return 9; }
    if (array(['a', 'b']) != 1 || array(['a', 'c']) != 2 || array(['c', 'z']) != 3 || array(['c', 'd']) != 4) { return 10; }
    if (opt(std.Option::<char>::Some('\u{80}')) != 1 || opt(std.Option::<char>::Some('a')) != 0) { return 11; }
    let 'a'..='z' | 'A'..='Z' = 'k' else { return 12; };
    let ('y', 'x') = ('y', 'x') else { return 13; };
    return 0;
}
"#;

#[test]
fn char_patterns_branch_correctly_in_every_position_in_both_profiles() {
    for (index, profile) in PROFILES.into_iter().enumerate() {
        run_c(
            &format!("patterns_{index}"),
            &emit(PATTERN_PROGRAM, profile),
            0,
        );
    }
}

#[test]
fn a_failing_char_let_else_runs_the_else_block() {
    let source = r#"fn main() -> i32 {
        let c = 'A';
        let 'a'..='z' = c else { return 7; };
        return 0;
    }"#;
    for (index, profile) in PROFILES.into_iter().enumerate() {
        run_c(&format!("let_else_{index}"), &emit(source, profile), 7);
    }
}

#[test]
fn char_matches_lower_to_u32_comparisons() {
    let source = "fn f(c: char) -> i32 { return match (c) { 'a' => 1, 'b'..='z' => 2, '\\u{10000}'..'\\u{10FFFF}' => 3, _ => 0 }; } fn main() -> i32 { return f('a'); }";
    let c = emit(source, TargetProfile::Hosted);
    for expected in ["== 97", ">= 98", "< 1114111"] {
        assert!(c.contains(expected), "missing {expected}\n{c}");
    }
}

#[test]
fn char_ranges_cover_the_scalar_domain_exactly() {
    for source in [
        "fn f(c: char) -> i32 { return match (c) { '\\u{0}'..='\\u{10FFFF}' => 1 }; }",
        "fn f(c: char) -> i32 { return match (c) { '\\u{0}'..='\\u{D7FF}' => 1, '\\u{E000}'..='\\u{10FFFF}' => 2 }; }",
    ] {
        emit(source, TargetProfile::Hosted);
    }
    let source = "fn f(c: char) -> i32 { return match (c) { '\\u{0}'..='\\u{D7FF}' => 1, '\\u{E000}'..='\\u{10FFFF}' => 2, '\\u{D7FF}'..='\\u{E000}' => 3 }; }";
    assert_eq!(
        program_diagnostics(source),
        vec![(
            "unreachable `match` arm".to_string(),
            "'\\u{D7FF}'..='\\u{E000}'".to_string()
        )]
    );
    let source = "fn f(c: char) -> i32 { return match (c) { '\\u{0}'..='\\u{D7FF}' => 1 }; }";
    assert_eq!(messages(source).len(), 1);
}

#[test]
fn char_pattern_shape_mismatches_are_rejected_in_both_directions() {
    let char_fn = |pattern: &str| {
        format!("fn f(c: char) -> i32 {{ return match (c) {{ {pattern} => 1, _ => 2 }}; }}")
    };
    let other_fn = |ty: &str, pattern: &str| {
        format!("fn f(c: {ty}) -> i32 {{ return match (c) {{ {pattern} => 1, _ => 2 }}; }}")
    };
    for (source, snippet, message) in [
        (
            char_fn("65"),
            "65",
            "an integer literal pattern cannot match `char`",
        ),
        (
            char_fn("b'A'"),
            "b'A'",
            "an integer literal pattern cannot match `char`",
        ),
        (
            char_fn("0..10"),
            "0..10",
            "an integer range pattern cannot match `char`",
        ),
        (
            char_fn("\"a\""),
            "\"a\"",
            "a string literal pattern cannot match `char`",
        ),
        (
            other_fn("i32", "'a'"),
            "'a'",
            "a character literal pattern cannot match `i32`",
        ),
        (
            other_fn("u8", "'a'..='z'"),
            "'a'..='z'",
            "a character range pattern cannot match `u8`",
        ),
        (
            other_fn("str", "'a'"),
            "'a'",
            "a character literal pattern cannot match `str`",
        ),
        (
            other_fn("bool", "'a'"),
            "'a'",
            "a character literal pattern cannot match `bool`",
        ),
        (
            char_fn("'z'..='a'"),
            "'z'..='a'",
            "empty character range pattern",
        ),
        (
            char_fn("'a'..'a'"),
            "'a'..'a'",
            "empty character range pattern",
        ),
        (
            char_fn("'\\u{1F600}'..='\\u{1F5FF}'"),
            "'\\u{1F600}'..='\\u{1F5FF}'",
            "empty character range pattern",
        ),
    ] {
        assert_eq!(
            program_diagnostics(&source),
            vec![(message.to_string(), snippet.to_string())],
            "{source}"
        );
    }
}

#[test]
fn malformed_char_range_patterns_are_parse_errors() {
    for (source, snippet, message) in [
        (
            "fn f(c: char) { match (c) { 'a'..5 => {}, _ => {} } }",
            "5",
            "expected a character literal after the range operator",
        ),
        (
            "fn f(c: char) { match (c) { 'a'..'b'..'c' => {}, _ => {} } }",
            "..",
            "a range pattern cannot have more than two endpoints",
        ),
        (
            "fn f(c: char) { match (c) { 1..'b' => {}, _ => {} } }",
            "'b'",
            "expected an integer literal after the range operator",
        ),
    ] {
        assert_eq!(
            program_diagnostics(source),
            vec![(message.to_string(), snippet.to_string())],
            "{source}"
        );
    }
}

#[test]
fn char_is_a_valid_match_subject_but_other_types_keep_the_rejection() {
    let source = "fn f(c: char) -> i32 { return match (c) { _ => 1 }; }";
    emit(source, TargetProfile::Hosted);
    assert_eq!(
        messages("fn f(u: Unit) -> i32 { return match (u) { _ => 1 }; }"),
        vec!["`match` scrutinee must be an enum, a struct, a tuple, an array, an integer, `char`, `bool`, `str`, `f32`, or `f64`, found `Unit`".to_string()]
    );
}

fn char_match(arms: &[&str]) -> String {
    let body: String = arms.iter().map(|arm| format!("{arm} => 1, ")).collect();
    format!("fn f(c: char) -> i32 {{ return match (c) {{ {body} }}; }}")
}

#[test]
fn char_witnesses_print_as_character_literals() {
    let case = |arms: &[&str], witness: &str| {
        let source = char_match(arms);
        assert_eq!(
            messages(&source),
            vec![format!(
                "non-exhaustive `match`: `{witness}` is not covered"
            )],
            "{source}"
        );
    };
    case(&["'\\u{0}'..='\\u{60}'", "'b'..='\\u{10FFFF}'"], "'a'");
    case(&["'\\u{0}'..='&'", "'('..='\\u{10FFFF}'"], r"'\''");
    case(&["'\\u{0}'..='['", "']'..='\\u{10FFFF}'"], r"'\\'");
    case(
        &["'\\u{0}'..='\\u{7F}'", "'\\u{81}'..='\\u{10FFFF}'"],
        r"'\u{80}'",
    );
    case(
        &["'\\u{0}'..='\\u{D7FF}'", "'\\u{E001}'..='\\u{10FFFF}'"],
        r"'\u{E000}'",
    );
    case(&["'\\u{0}'..='\\u{10FFFE}'"], r"'\u{10FFFF}'");
}

#[test]
fn char_witnesses_inside_tuples_and_options_stay_distinct_from_integers() {
    assert_eq!(
        messages("fn f(t: (char, i32)) -> i32 { return match (t) { (_, 1) => 1, }; }"),
        vec!["non-exhaustive `match`: `(_, 0)` is not covered".to_string()]
    );
    assert_eq!(
        messages(
            "fn f(t: (char, i32)) -> i32 { return match (t) { ('\\u{0}'..='\\u{60}', _) => 1, ('b'..='\\u{10FFFF}', _) => 2, }; }"
        ),
        vec!["non-exhaustive `match`: `('a', _)` is not covered".to_string()]
    );
    assert_eq!(
        messages(
            "fn f(t: (char, i32)) -> i32 { return match (t) { ('a', 0) => 1, ('a', _) => 2, }; }"
        ),
        vec!["non-exhaustive `match`: `('\\u{0}', _)` is not covered".to_string()]
    );
    assert_eq!(
        messages(
            "fn f(o: std.Option<char>) -> i32 { return match (o) { std.Option::Some('\\u{1}'..='\\u{10FFFF}') => 1, std.Option::None() => 2, }; }"
        ),
        vec!["non-exhaustive `match`: `std.Option::Some('\\u{0}')` is not covered".to_string()]
    );
}

#[test]
fn a_refutable_char_let_prints_a_character_witness() {
    assert_eq!(
        messages("fn f(c: char) { let 'a' = c; }"),
        vec!["refutable pattern in `let` binding: `'\\u{0}'` is not covered".to_string()]
    );
}

#[test]
fn char_ranges_cover_the_scalar_domain_around_the_surrogate_gap() {
    for arms in [
        "'\\u{0}'..='\\u{10FFFF}' => 1, ",
        "'\\u{0}'..='\\u{D7FF}' => 1, '\\u{E000}'..='\\u{10FFFF}' => 2, ",
    ] {
        emit(
            &format!("fn f(c: char) -> i32 {{ return match (c) {{ {arms} }}; }}"),
            TargetProfile::Hosted,
        );
    }
}

#[test]
fn a_range_across_the_gap_is_unreachable_after_both_side_ranges() {
    let source = "fn f(c: char) -> i32 { return match (c) { '\\u{0}'..='\\u{D7FF}' => 1, '\\u{E000}'..='\\u{10FFFF}' => 2, '\\u{D7FF}'..='\\u{E000}' => 3, }; }";
    assert_eq!(
        program_diagnostics(source),
        vec![(
            "unreachable `match` arm".to_string(),
            "'\\u{D7FF}'..='\\u{E000}'".to_string()
        )]
    );
}

const CAST_PROGRAM: &str = r#"
fn conv(v: u32) -> char { return v as char; }
fn widen(b: u8) -> char { return b as char; }
fn main() -> i32 {
    if (conv(0) as u32 != 0) { return 1; }
    if (conv(0xD7FF) as u32 != 0xD7FF) { return 2; }
    if (conv(0xE000) as u32 != 0xE000) { return 3; }
    if (conv(0x10FFFF) as u32 != 0x10FFFF) { return 4; }
    if (65 as char != 'A') { return 5; }
    if (0x3042 as char != 'あ') { return 6; }
    if (b'A' as char != 'A') { return 7; }
    if ('あ' as u32 != 0x3042) { return 8; }
    if (widen(255) as u32 != 255) { return 9; }
    let c = '😀';
    if ((c as u32) as char != c) { return 10; }
    let n: u32 = 0x1F600;
    if ((n as char) as u32 != n) { return 11; }
    if (0x10FFFF as char != '\u{10FFFF}') { return 12; }
    return 0;
}
"#;

#[test]
fn char_and_integer_casts_round_trip_in_both_profiles() {
    for (index, profile) in PROFILES.into_iter().enumerate() {
        let c = emit(CAST_PROGRAM, profile);
        assert!(
            c.contains("static inline u32 cytlus_cast_u32_to_char(u32 cytlus_value) {"),
            "{c}"
        );
        assert!(
            c.contains("if (cytlus_value > (u32)0x10FFFF || (cytlus_value >= (u32)0xD800 && cytlus_value <= (u32)0xDFFF)) { cytlus_trap(); }"),
            "{c}"
        );
        assert!(c.contains("(u32)b"), "{c}");
        run_c(&format!("casts_{index}"), &format!("{c}{HELPERS}"), 0);
    }
}

#[test]
fn char_helper_order_is_deterministic_next_to_integer_casts() {
    let source = "#[export] fn f(a: i64, b: u32, c: u8) -> i32 { let x = a as i32; let y = b as char; let z = c as char; let w = b as u8; if (y == z) { return x + w as i32; } return 0; }";
    let first = emit(source, TargetProfile::Hosted);
    let reordered = emit(
        "#[export] fn f(a: i64, b: u32, c: u8) -> i32 { let w = b as u8; let y = b as char; let x = a as i32; let z = c as char; if (y == z) { return x + w as i32; } return 0; }",
        TargetProfile::Hosted,
    );
    let helpers = |c: &str| -> Vec<String> {
        c.lines()
            .filter(|line| line.starts_with("static inline") && line.contains("cytlus_cast_"))
            .map(str::to_string)
            .collect()
    };
    assert_eq!(helpers(&first), helpers(&reordered));
    assert_eq!(helpers(&first).len(), 4, "{first}");
    assert!(first.contains("cytlus_trap"), "{first}");
}

#[test]
fn a_runtime_u32_outside_the_scalar_values_stops_the_program() {
    for value in ["0xD800", "0xDFFF", "0x110000", "0xFFFFFFFF"] {
        let source = format!(
            "fn conv(v: u32) -> char {{ return v as char; }}\nfn main() -> i32 {{ let c = conv({value}); if (c == 'a') {{ return 1; }} return 7; }}"
        );
        for (index, profile) in PROFILES.into_iter().enumerate() {
            let c = emit(&source, profile);
            assert!(c.contains("cytlus_trap();"), "{c}");
            let hosted = profile == TargetProfile::Hosted;
            let c = if hosted { c } else { format!("{c}{HELPERS}") };
            run_c_checked(&format!("char_trap_{value}_{index}"), &c, |run| {
                let code = run.status.code();
                if hosted {
                    // abort の終了コードは処理系で異なるので、正常終了と到達マーカーでないことだけを見る
                    assert!(code != Some(0) && code != Some(7), "{run:?}");
                } else {
                    assert_eq!(code, Some(99), "{run:?}");
                }
            });
        }
    }
}

#[test]
fn constant_casts_to_char_outside_the_scalar_values_are_compile_errors() {
    for (cast, value) in [
        ("0xD800 as char", "55296"),
        ("0xDFFF as char", "57343"),
        ("0x110000 as char", "1114112"),
        ("0xD800u32 as char", "55296"),
    ] {
        let source = format!("fn f() -> char {{ return {cast}; }}");
        assert_eq!(
            program_diagnostics(&source),
            vec![(format!("`{value}` is not a valid `char`"), cast.to_string())],
            "{source}"
        );
    }
}

#[test]
fn a_negative_literal_cast_to_char_reports_that_it_does_not_fit_u32() {
    for (cast, value) in [("-1 as char", "-1"), ("-65 as char", "-65")] {
        assert_eq!(
            program_diagnostics(&format!("fn f() -> char {{ return {cast}; }}")),
            vec![(format!("`{value}` does not fit in `u32`"), cast.to_string())]
        );
    }
    let source = "fn main() -> i32 { if (-0 as char != 0 as char) { return 1; } if (-0 as char as u32 != 0) { return 2; } return 0; }";
    for (index, profile) in PROFILES.into_iter().enumerate() {
        let c = format!("{}{HELPERS}", emit(source, profile));
        run_c(&format!("neg_zero_{index}"), &c, 0);
    }
}

#[test]
fn every_other_char_cast_is_an_unsupported_conversion() {
    for (body, from, to, text) in [
        ("let c = 'a'; return c as u8;", "char", "u8", "c as u8"),
        ("let c = 'a'; return c as i32;", "char", "i32", "c as i32"),
        ("let c = 'a'; return c as u64;", "char", "u64", "c as u64"),
        (
            "let c = 'a'; return c as char;",
            "char",
            "char",
            "c as char",
        ),
        (
            "let n: u16 = 65; return n as char;",
            "u16",
            "char",
            "n as char",
        ),
        (
            "let n: i32 = 65; return n as char;",
            "i32",
            "char",
            "n as char",
        ),
        (
            "let n: u64 = 65; return n as char;",
            "u64",
            "char",
            "n as char",
        ),
        (
            "let n: i8 = 65; return n as char;",
            "i8",
            "char",
            "n as char",
        ),
        ("return 65u16 as char;", "u16", "char", "65u16 as char"),
        ("return 65i32 as char;", "i32", "char", "65i32 as char"),
    ] {
        let source = format!(
            "fn f() -> {} {{ {body} }}",
            if to == "char" { "char" } else { to }
        );
        assert_eq!(
            program_diagnostics(&source),
            vec![(
                format!("a conversion from `{from}` to `{to}` is unsupported"),
                text.to_string()
            )],
            "{source}"
        );
    }
}

#[test]
fn the_literal_expectation_does_not_reach_non_literal_operands() {
    // 括弧は構文木に残らないので、リテラルとして扱われて成立する
    emit(
        "fn f() -> char { return (65) as char; }",
        TargetProfile::Hosted,
    );
    let source = "fn f() -> char { let n = 1 + 65; return n as char; }";
    assert_eq!(
        program_diagnostics(source),
        vec![(
            "a conversion from `i32` to `char` is unsupported".to_string(),
            "n as char".to_string()
        )]
    );
}

const FROM_U32_PROGRAM: &str = r#"
fn probe(value: u32) -> i32 {
    return match (std.char_from_u32(value)) {
        std.Option::Some(c) => if (c as u32 == value) { 1 } else { 9 },
        std.Option::None() => 0,
    };
}
fn main() -> i32 {
    let mut n: u32 = 0;
    if (probe(n) != 1) { return 1; }
    n = 0xD7FF;
    if (probe(n) != 1) { return 2; }
    n = 0xD800;
    if (probe(n) != 0) { return 3; }
    n = 0xDFFF;
    if (probe(n) != 0) { return 4; }
    n = 0xE000;
    if (probe(n) != 1) { return 5; }
    n = 0x10FFFF;
    if (probe(n) != 1) { return 6; }
    n = 0x110000;
    if (probe(n) != 0) { return 7; }
    n = 0xFFFFFFFF;
    if (probe(n) != 0) { return 8; }
    return 0;
}
"#;

#[test]
fn std_char_from_u32_checks_the_scalar_range_without_trapping() {
    for (index, profile) in PROFILES.into_iter().enumerate() {
        run_c(
            &format!("from_u32_{index}"),
            &format!("{}{HELPERS}", emit(FROM_U32_PROGRAM, profile)),
            0,
        );
    }
}
