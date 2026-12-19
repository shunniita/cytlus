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
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("char_type_e2e");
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
        assert_eq!(run.status.code(), Some(expected_exit), "{exe:?}: {run:?}");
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
