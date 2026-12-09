use std::fs;
use std::process::Command;
use std::slice::from_ref;
use std::sync::atomic::{AtomicUsize, Ordering};

use cytlus::diagnostic::{Diagnostic, Span};
use cytlus::lexer::Lexer;
use cytlus::modules::InMemoryModuleSource;
use cytlus::parser::Parser;
use cytlus::{CompileInput, TargetProfile, compile, compile_program, compile_with_profile};

const SOURCE_NAME: &str = "match_patterns_contract.cyt";
static TEST_DIR_SEQ: AtomicUsize = AtomicUsize::new(0);

fn check_c(name: &str, c_code: &str, profile: TargetProfile, expected_run: Option<(i32, &[u8])>) {
    check_c_standard(name, c_code, profile, expected_run, "-std=c11");
}

fn check_c_standard(
    name: &str,
    c_code: &str,
    profile: TargetProfile,
    expected_run: Option<(i32, &[u8])>,
    standard: &str,
) {
    let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let root = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    fs::create_dir_all(root).unwrap();
    let dir = root.join(format!("match_patterns_{name}_{pid}_{seq}"));
    fs::create_dir(&dir).unwrap();
    let c_path = dir.join("program.c");
    fs::write(&c_path, c_code).unwrap();

    for compiler in ["gcc", "clang"] {
        let extension = if expected_run.is_some() { "exe" } else { "o" };
        let artifact = dir.join(format!("{compiler}.{extension}"));
        let mut command = Command::new(compiler);
        command.args([standard, "-Wall", "-Wextra", "-Werror", "-pedantic-errors"]);
        if profile == TargetProfile::Freestanding {
            command.args(["-ffreestanding", "-fno-builtin"]);
        }
        if expected_run.is_none() {
            command.arg("-c");
        }
        let build = command
            .arg(&c_path)
            .arg("-o")
            .arg(&artifact)
            .output()
            .unwrap_or_else(|err| panic!("{name} {compiler} {profile:?}: {err}"));
        assert!(
            build.status.success(),
            "{name} {compiler} {profile:?} failed ({:?}):\n{}\n{c_code}",
            build.status.code(),
            String::from_utf8_lossy(&build.stderr),
        );
        if let Some((code, stdout)) = expected_run {
            let run = Command::new(&artifact).output().unwrap();
            assert_eq!(run.status.code(), Some(code), "{name} {compiler}: {run:?}");
            assert_eq!(run.stdout, stdout, "{name} {compiler}: {run:?}");
        }
    }

    fs::remove_dir_all(&dir).unwrap();
}

fn run_cytlus(name: &str, source: &str, expected: i32) {
    let c_code = compile_cytlus(source);
    check_c(name, &c_code, TargetProfile::Hosted, Some((expected, b"")));
}

fn compile_cytlus(source: &str) -> String {
    compile(CompileInput {
        source_name: SOURCE_NAME,
        source,
    })
    .unwrap_or_else(|failure| panic!("{source}\n{failure:?}"))
}

fn diagnostics(source: &str) -> Vec<Diagnostic> {
    let failure = compile(CompileInput {
        source_name: SOURCE_NAME,
        source,
    })
    .expect_err(source);
    assert_eq!(failure.source_name, SOURCE_NAME);
    failure.diagnostics
}

fn expected_at(source: &str, site: &str, message: &str) -> Diagnostic {
    let start = source.find(site).expect(site);
    Diagnostic::new(message, Span::new(start, start + site.len()))
}

#[test]
fn introduction_example_returns_42() {
    let requirements = include_str!("../.kiro/specs/match-patterns/requirements.md");
    let (_, introduction) = requirements.split_once("## Introduction").unwrap();
    let (_, example) = introduction.split_once("```cytlus").unwrap();
    let (source, _) = example.split_once("```").unwrap();
    run_cytlus("introduction", source.trim(), 42);
}

#[test]
fn tuple_rest_reuses_explicit_pattern_coverage() {
    let uncovered =
        "fn check(v: (bool, i32, i32)) -> i32 { return match (v) { (true, ..) => 42 }; }";
    assert_eq!(
        diagnostics(uncovered),
        [expected_at(
            uncovered,
            "match (v) { (true, ..) => 42 }",
            "non-exhaustive `match`: `(false, _, _)` is not covered",
        )],
    );
    let duplicate = "fn check(v: (bool, i32, i32)) -> i32 { return match (v) { (true, ..) | (true, _, _) => 42, _ => 0 }; }";
    assert_eq!(
        diagnostics(duplicate),
        [expected_at(
            duplicate,
            "(true, _, _)",
            "unreachable pattern"
        )],
    );
}

#[test]
fn tuple_rest_matches_explicit_positions_in_both_profiles() {
    let source = r#"
#[move] struct Ticket { n: i32 }
enum Packet { Data(i32), Empty }
fn make(calls: &mut i32) -> Packet {
    calls = calls + 1;
    return Packet::Data(6);
}
fn reject(calls: &mut i32, value: i32) -> bool {
    calls = calls * 10 + value;
    return false;
}
fn take(ticket: Ticket) -> bool { return ticket.n < 0; }
fn main() -> i32 {
    let mut calls = 0;
    let packet = make(&mut calls);
    let score = match (&packet) {
        Packet::Data(seed) => match ((true, (seed, false), 6, 9)) {
            (true, (_, false), GAP_FIRST, value) | (GAP_SECOND, value, _)
                if reject(&mut calls, value) => 1,
            (GAP_THIRD, value) => value,
        },
        _ => 2,
    };
    let ticket = Ticket { n: 42 };
    let value = match ((true, 0, false)) {
        (false, GAP_FOURTH) if take(ticket) => 3,
        (true, GAP_FOURTH) => ticket.n,
        _ => 4,
    };
    if calls == 19 && score == 9 { return value; }
    return 4;
}
"#;
    let mut omitted = source.to_string();
    let mut explicit = source.to_string();
    for (placeholder, fields) in [
        ("GAP_FIRST", "_"),
        ("GAP_SECOND", "_, _"),
        ("GAP_THIRD", "_, _, _"),
        ("GAP_FOURTH", "_, _"),
    ] {
        omitted = omitted.replace(placeholder, "..");
        explicit = explicit.replace(placeholder, fields);
    }
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let compile = |source| {
            compile_with_profile(
                CompileInput {
                    source_name: SOURCE_NAME,
                    source,
                },
                profile,
            )
            .unwrap_or_else(|failure| panic!("{profile:?}: {failure:?}"))
        };
        let mut c = compile(&omitted);
        assert_eq!(c, compile(&explicit));
        if profile == TargetProfile::Freestanding {
            c.push_str("\n#include <stdlib.h>\nvoid cytlus_trap_handler(void) { exit(43); }\n");
        }
        check_c_standard(
            "tuple-rest-patterns",
            &c,
            profile,
            Some((42, b"")),
            "-std=c99",
        );
    }
}

#[test]
fn omitted_struct_fields_match_explicit_wildcards() {
    let source = r#"
import records;
#[move] struct Ticket { n: i32 }
fn create(calls: &mut i32) -> records.Packet<Ticket> {
    calls = calls + 1;
    return records.Packet::<Ticket>::Data(records.Entry::<Ticket> { item: Ticket { n: 42 }, active: true, value: 9, other: 6 });
}
fn reject(calls: &mut i32, value: i32) -> bool {
    calls = calls * 10 + value;
    return false;
}
fn main() -> i32 {
    let mut calls = 0;
    let packet = create(&mut calls);
    let value = match (&packet) {
        records.Packet::Data(records.Entry { active: true, value: n, REST_ITEM_OTHER })
          | records.Packet::Data(records.Entry { other: n, REST_ITEM_ACTIVE_VALUE }) if reject(&mut calls, n) => 1,
        records.Packet::Data(records.Entry { value: n, REST_ITEM_ACTIVE }) => n,
        _ => 2,
    };
    let ticket = match (packet) {
        records.Packet::Data(records.Entry { item: t, REST_ACTIVE_VALUE }) => t,
        _ => Ticket { n: 3 },
    };
    if calls == 19 && value == 9 { return ticket.n; }
    return 4;
}
"#;
    let fields = [
        ("REST_ITEM_ACTIVE_VALUE", "item: _, active: _, value: _"),
        ("REST_ITEM_ACTIVE", "item: _, active: _, other: _"),
        ("REST_ITEM_OTHER", "item: _, other: _"),
        ("REST_ACTIVE_VALUE", "active: _, value: _, other: _"),
    ];
    let mut omitted = source.to_string();
    let mut explicit = source.to_string();
    for (placeholder, wildcards) in fields {
        omitted = omitted.replace(placeholder, "..");
        explicit = explicit.replace(placeholder, wildcards);
    }
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let compile = |source| {
            let mut sources = InMemoryModuleSource::new();
            sources.add_file("main.cyt", source);
            sources.add_file("records.cyt", "pub struct Entry<T> { item: T, active: bool, value: i32, other: i32 } pub enum Packet<T> { Data(Entry<T>), Empty }");
            compile_program("main.cyt", &sources, profile)
                .unwrap_or_else(|failure| panic!("{profile:?}: {failure:?}"))
        };
        let mut c = compile(&omitted);
        assert_eq!(c, compile(&explicit));
        if profile == TargetProfile::Freestanding {
            c.push_str("\n#include <stdlib.h>\nvoid cytlus_trap_handler(void) { exit(43); }\n");
        }
        check_c_standard(
            "struct-rest-patterns",
            &c,
            profile,
            Some((42, b"")),
            "-std=c99",
        );
    }
}

#[test]
fn variant_rest_matches_explicit_payloads_in_c99_both_profiles() {
    let source = r#"
enum Inner { V(str), Empty }
enum Packet<T> { Data(i32, Inner, bool, T), Backup(T), Empty }
fn build(calls: &mut i32) -> Packet<i32> {
    calls = calls + 1;
    return Packet::<i32>::Data(1, Inner::V("tag"), false, 42);
}
fn reject(calls: &mut i32, value: i32) -> bool {
    calls = calls * 100 + value;
    return false;
}
fn main() -> i32 {
    let mut calls = 0;
    let packet = build(&mut calls);
    let score = match (&packet) {
        Packet::Backup(GAP_ONE) if reject(&mut calls, 0) => 1,
        Packet::Data(1, Inner::V("tag"), GAP_ONE, n)
          | Packet::Data(n, Inner::V("tag"), GAP_ONE, _) if reject(&mut calls, n) => 2,
        Packet::Data(GAP_THREE, n) => n,
        Packet::Empty(GAP_ZERO) => 3,
        _ => 4,
    };
    if calls == 142 { return score; }
    return 5;
}
"#;
    let mut omitted = source.to_string();
    let mut explicit = source.to_string();
    for (marker, fields) in [("GAP_ONE", "_"), ("GAP_THREE", "_, _, _"), ("GAP_ZERO", "")] {
        omitted = omitted.replace(marker, "..");
        explicit = explicit.replace(marker, fields);
    }
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let compile = |source| {
            compile_with_profile(
                CompileInput {
                    source_name: SOURCE_NAME,
                    source,
                },
                profile,
            )
            .unwrap_or_else(|failure| panic!("{profile:?}: {failure:?}"))
        };
        let mut c = compile(&omitted);
        assert_eq!(c, compile(&explicit));
        if profile == TargetProfile::Freestanding {
            c.push_str("\n#include <stdlib.h>\nvoid cytlus_trap_handler(void) { exit(43); }\n");
        }
        check_c_standard(
            "variant-rest-patterns",
            &c,
            profile,
            Some((42, b"")),
            "-std=c99",
        );
    }
}

#[test]
fn variant_rest_coverage_and_type_errors_use_the_real_payload_positions() {
    let source = "enum E { V(bool, i32), Empty } fn f(v: E) -> i32 { return match (v) { E::V(true, ..) => 42, E::Empty(..) => 0 }; }";
    assert_eq!(
        diagnostics(source),
        [expected_at(
            source,
            "match (v) { E::V(true, ..) => 42, E::Empty(..) => 0 }",
            "non-exhaustive `match`: `E::V(false, _)` is not covered",
        )],
    );
    let observed = "#[move] struct Owner { n: i32 } enum E { V(bool, Owner) } fn f(e: E) { match (&e) { E::V(.., captured) => {} } }";
    assert_eq!(
        diagnostics(observed),
        [expected_at(
            observed,
            "captured",
            "cannot bind a move payload in an observed `match`; use `_` to ignore it",
        )],
    );
    let ignored = observed.replace(".., captured", "..");
    assert!(!compile_cytlus(&ignored).is_empty());
    let zero_gap = "enum E { V(bool, i32) } fn f(v: E) -> i32 { return match (v) { E::V(true, .., n) => n, E::V(..) => 0 }; }";
    let explicit = zero_gap
        .replace("true, .., n", "true, n")
        .replace("E::V(..)", "E::V(_, _)");
    assert_eq!(compile_cytlus(zero_gap), compile_cytlus(&explicit));
    let source = "enum E { V(bool, i32) } fn f(v: E) -> i32 { return match (v) { E::V(1, .., false, 2) => 42, _ => 0 }; }";
    let start = source.find("V(1").unwrap();
    assert_eq!(
        diagnostics(source),
        [Diagnostic::new(
            "pattern for `E::V` with `..` can name at most 2 payload fields, found 3",
            Span::new(start, start + 1),
        )],
    );
}

#[test]
fn array_rest_matches_explicit_positions_in_c99_both_profiles() {
    let source = r#"
#[move] struct Ticket { n: i32 }
enum Item { Label(str), Empty }
enum Packet { Data([Item; 3]), Empty }
fn build(calls: &mut i32) -> Packet {
    calls = calls + 1;
    return Packet::Data([Item::Label("a"), Item::Empty(), Item::Label("b")]);
}
fn reject(calls: &mut i32, label: str) -> bool {
    if label == "b" { calls = calls * 10 + 2; }
    else { calls = calls * 10 + 9; }
    return false;
}
fn take(ticket: Ticket) -> bool { return ticket.n < 0; }
fn main() -> i32 {
    let mut calls = 0;
    let packet = build(&mut calls);
    let score = match (&packet) {
        Packet::Empty() if reject(&mut calls, "") => 1,
        Packet::Data([Item::Label("a"), GAP_MID, Item::Label(x)])
          | Packet::Data([Item::Label(x), GAP_END]) if reject(&mut calls, x) => 2,
        Packet::Data([GAP_START, Item::Label("b")]) => 41,
        _ => 3,
    };
    let values: [i32; 3] = [score, calls, 3];
    let ticket = Ticket { n: 42 };
    match (values) {
        [41, 9, GAP_MID] if take(ticket) => { return 1; },
        [GAP_MID, 12, 3] => { return ticket.n; },
        [GAP_ALL] => { return 4; },
    }
}
"#;
    let mut omitted = source.to_string();
    let mut explicit = source.to_string();
    for (placeholder, fields) in [
        ("GAP_MID", "_"),
        ("GAP_END", "_, _"),
        ("GAP_START", "_, _"),
        ("GAP_ALL", "_, _, _"),
    ] {
        omitted = omitted.replace(placeholder, "..");
        explicit = explicit.replace(placeholder, fields);
    }
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let compile = |source| {
            compile_with_profile(
                CompileInput {
                    source_name: SOURCE_NAME,
                    source,
                },
                profile,
            )
            .unwrap_or_else(|failure| panic!("{profile:?}: {failure:?}"))
        };
        let mut c = compile(&omitted);
        assert_eq!(c, compile(&explicit));
        if profile == TargetProfile::Freestanding {
            c.push_str("\n#include <stdlib.h>\nvoid cytlus_trap_handler(void) { exit(43); }\n");
        }
        check_c_standard(
            "array-rest-patterns",
            &c,
            profile,
            Some((42, b"")),
            "-std=c99",
        );
    }
}

#[test]
fn array_rest_uses_absolute_positions_for_public_diagnostics() {
    let source =
        "fn f(v: [bool; 4]) -> i32 { return match (v) { [true, ..] | [.., true] => 42 }; }";
    assert_eq!(
        diagnostics(source),
        [expected_at(
            source,
            "match (v) { [true, ..] | [.., true] => 42 }",
            "non-exhaustive `match`: `[false, .., false]` is not covered",
        )],
    );
    let source = "fn f(v: [bool; 4]) -> i32 { return match (v) { [true, ..] | [true, _, ..] => 42, [..] => 0 }; }";
    assert_eq!(
        diagnostics(source),
        [expected_at(source, "[true, _, ..]", "unreachable pattern")],
    );
}

#[test]
fn generic_array_patterns_bind_concrete_element_values() {
    let source = r#"
fn first<T>(values: [T; 2]) -> T {
    return match (values) { [first, _] => first };
}
fn main() -> i32 {
    let numbers: [i32; 2] = [42, 1];
    let flags: [bool; 2] = [true, false];
    if first::<bool>(flags) { return first::<i32>(numbers); }
    return 1;
}
"#;
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let c = compile_with_profile(
            CompileInput {
                source_name: SOURCE_NAME,
                source,
            },
            profile,
        )
        .unwrap_or_else(|failure| panic!("{profile:?}: {failure:?}"));
        check_c_standard(
            "generic-array-patterns",
            &c,
            profile,
            Some((42, b"")),
            "-std=c99",
        );
    }
}

#[test]
fn array_pattern_length_errors_report_the_nested_imported_location() {
    let source = r#"pub fn read(values: [[bool; 2]; 1]) -> i32 {
        return match (values) { [[1]] => 1, _ => 2 };
    }"#;
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", "import library; fn main() -> i32 { return 0; }");
    sources.add_file("library.cyt", source);
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let failure = compile_program("main.cyt", &sources, profile).unwrap_err();
        let [diagnostic] = failure.diagnostics.as_slice() else {
            panic!("{profile:?}: {failure:?}");
        };
        let (file, span) = failure.sources.locate(diagnostic.span);
        assert_eq!(file.display_path, "library.cyt");
        let start = source.find("[[1]]").unwrap() + 1;
        assert_eq!(
            Diagnostic::new(&diagnostic.message, span),
            Diagnostic::new(
                "expected an array pattern with 2 elements, found 1",
                Span::new(start, start + 3)
            ),
        );
    }
}

#[test]
fn array_patterns_preserve_c99_order_and_nested_tag_checks() {
    let source = r#"
enum Item { Label(str), Empty }
enum Packet { Data([[Item; 2]; 1]), Empty }
fn build(calls: &mut i32) -> Packet {
    calls = calls + 1;
    let values: [[Item; 2]; 1] = [[Item::Label("a"), Item::Label("b")]];
    return Packet::Data(values);
}
fn reject(calls: &mut i32, label: str) -> bool {
    if label == "b" { calls = calls * 10 + 2; }
    else { calls = calls * 10 + 9; }
    return false;
}
fn main() -> i32 {
    let mut calls = 0;
    let packet = build(&mut calls);
    let score = match (&packet) {
        Packet::Empty() if reject(&mut calls, "") => 1,
        Packet::Data([[Item::Label("a"), Item::Label(x)]])
          | Packet::Data([[Item::Label(x), _]]) if reject(&mut calls, x) => 2,
        Packet::Data([[Item::Label("a"), Item::Label("b")]]) => 41,
        _ => 3,
    };
    let values: [i32; 2] = [score, calls];
    match (values) {
        [41, 12] => { return 42; },
        _ => { return 4; },
    }
}
"#;
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let mut c = compile_with_profile(
            CompileInput {
                source_name: SOURCE_NAME,
                source,
            },
            profile,
        )
        .unwrap_or_else(|failure| panic!("{profile:?}: {failure:?}"));
        if profile == TargetProfile::Freestanding {
            c.push_str("\n#include <stdlib.h>\nvoid cytlus_trap_handler(void) { exit(43); }\n");
        }
        check_c_standard("array-patterns", &c, profile, Some((42, b"")), "-std=c99");
    }
}

#[test]
fn generic_struct_patterns_resolve_imported_fields_and_move_values() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "records.cyt",
        "pub struct Entry<T> { __flag: bool, item: T }",
    );
    sources.add_file(
        "main.cyt",
        r#"
import records;
#[move] struct Ticket { n: i32 }
fn unpack<T>(value: records.Entry<T>) -> T {
    return match (value) { records.Entry { item: x, __flag: _ } => x };
}
fn main() -> i32 {
    let item = unpack::<Ticket>(records.Entry::<Ticket> { __flag: true, item: Ticket { n: 42 } });
    let flag = unpack::<bool>(records.Entry::<bool> { __flag: false, item: true });
    if flag { return item.n; }
    return 1;
}
"#,
    );
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let c = compile_program("main.cyt", &sources, profile)
            .unwrap_or_else(|failure| panic!("{profile:?}: {failure:?}"));
        check_c_standard(
            "generic-struct-patterns",
            &c,
            profile,
            Some((42, b"")),
            "-std=c99",
        );
    }
}

#[test]
fn struct_patterns_report_imported_field_errors_at_the_source() {
    let source = r#"pub fn read(p: Point) -> i32 {
        return match (p) { Point { x: n, x: n } => n };
    }
pub struct Point { x: i32 }"#;
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", "import library; fn main() -> i32 { return 0; }");
    sources.add_file("library.cyt", source);
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let failure = compile_program("main.cyt", &sources, profile).unwrap_err();
        let [diagnostic] = failure.diagnostics.as_slice() else {
            panic!("{profile:?}: {failure:?}");
        };
        let (file, span) = failure.sources.locate(diagnostic.span);
        assert_eq!(file.display_path, "library.cyt");
        let start = source.find(", x: n").unwrap() + 2;
        assert_eq!(
            Diagnostic::new(&diagnostic.message, span),
            Diagnostic::new(
                "duplicate field declaration `x`",
                Span::new(start, start + 1)
            ),
        );
    }
}

#[test]
fn struct_patterns_keep_c99_selection_and_evaluation_order() {
    let source = r#"
struct Empty {}
enum Inner { Has(str), Nothing }
struct Pair { left: Inner, right: Inner, value: i32, other: i32 }
enum Outer { Some(Pair), Nothing }
fn once(calls: &mut i32) -> Empty {
    calls = calls + 1;
    return Empty {};
}
fn fail(calls: &mut i32, value: i32) -> bool {
    calls = calls * 10 + value;
    return false;
}
fn main() -> i32 {
    let mut calls = 0;
    match (once(&mut calls)) { Empty {} => {} }
    let value = Outer::Some(Pair { left: Inner::Has("x"), right: Inner::Has("x"), value: 2, other: 9 });
    let result = match (&value) {
        Outer::Nothing() if fail(&mut calls, 0) => 1,
        Outer::Some(Pair { right: Inner::Has("x"), left: Inner::Has(_), value: n, other: _ })
            | Outer::Some(Pair { left: Inner::Has("x"), right: _, value: _, other: n })
            if fail(&mut calls, n) => 3,
        Outer::Some(Pair { right: Inner::Has("x"), value: n, other: _, left: Inner::Has("x") }) => n,
        _ => 4,
    };
    if calls == 12 && result == 2 { return 42; }
    return 1;
}
"#;
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let mut c = compile_with_profile(
            CompileInput {
                source_name: SOURCE_NAME,
                source,
            },
            profile,
        )
        .unwrap_or_else(|failure| panic!("{profile:?}: {failure:?}"));
        if profile == TargetProfile::Freestanding {
            c.push_str("\n#include <stdlib.h>\nvoid cytlus_trap_handler(void) { exit(43); }\n");
        }
        check_c_standard("struct-patterns", &c, profile, Some((42, b"")), "-std=c99");
    }
}

#[test]
fn float_subjects_compare_through_guards_in_strict_c99() {
    let source = r#"
fn runtime_f32(which: i32) -> f32 {
    let infinity = 3.4e38f32 * 2.0;
    return match (which) {
        0 => 0.0,
        1 => -0.0,
        2 => -1.5,
        3 => 1.5,
        4 => infinity - infinity,
        5 => infinity,
        _ => -infinity,
    };
}
fn runtime_f64(which: i32) -> f64 {
    let infinity = 1.7e308f64 * 2.0;
    return match (which) {
        0 => 0.0,
        1 => -0.0,
        2 => -1.5,
        3 => 1.5,
        4 => infinity - infinity,
        5 => infinity,
        _ => -infinity,
    };
}
fn classify32(value: f32) -> i32 {
    return match (value) { v if v == 0.0 => 1, v if v == -1.5 => 2, v if v == 1.5 => 3, _ => 4 };
}
fn classify64(value: f64) -> i32 {
    match (value) {
        v if v == -0.0f64 => { return 1; },
        v if v == -1.5f64 => { return 2; },
        v if v == 1.5f64 => { return 3; },
        _ => { return 4; },
    }
}
fn main() -> i32 {
    if classify32(runtime_f32(0)) != 1 || classify64(runtime_f64(0)) != 1 { return 1; }
    if classify32(runtime_f32(1)) != 1 || classify64(runtime_f64(1)) != 1 { return 2; }
    if classify32(runtime_f32(2)) != 2 || classify64(runtime_f64(2)) != 2 { return 3; }
    if classify32(runtime_f32(3)) != 3 || classify64(runtime_f64(3)) != 3 { return 4; }
    let nan32 = runtime_f32(4);
    let nan64 = runtime_f64(4);
    if nan32 == nan32 || nan64 == nan64 || classify32(nan32) != 4 || classify64(nan64) != 4 {
        return 5;
    }
    let pos32 = runtime_f32(5);
    let pos64 = runtime_f64(5);
    if pos32 <= 3.40282346638528859811704183484516925440e38f32
        || pos64 <= 1.7976931348623157e308f64 || classify32(pos32) != 4 || classify64(pos64) != 4 {
        return 6;
    }
    let neg32 = runtime_f32(6);
    let neg64 = runtime_f64(6);
    if neg32 != -pos32 || neg64 != -pos64 || classify32(neg32) != 4 || classify64(neg64) != 4 {
        return 7;
    }
    return 42;
}
"#;
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let c = compile_with_profile(
            CompileInput {
                source_name: SOURCE_NAME,
                source,
            },
            profile,
        )
        .unwrap_or_else(|failure| panic!("{profile:?}: {failure:?}"));
        check_c_standard("float-guards", &c, profile, Some((42, b"")), "-std=c99");
    }
}

#[test]
fn string_patterns_use_existing_c99_equality_even_for_binding_selection() {
    let source = r#"
fn score(value: str) -> i32 {
    return match (value) { "a\0b" => 40, "a" => 10, "a\0c" => 20, "" => 5, _ => 1 };
}
fn select(pair: (str, str)) -> i64 {
    return match (pair) { ("a\0b", x) | (x, _) => x.len };
}
fn main() -> i32 {
    if score("a\0b") == 40 && score("a") == 10 && score("a\0c") == 20 && score("") == 5
        && select(("a\0b", "xy")) == 2 && select(("left", "xy")) == 4 {
        return 42;
    }
    return 1;
}
"#;
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let c = compile_with_profile(
            CompileInput {
                source_name: SOURCE_NAME,
                source,
            },
            profile,
        )
        .unwrap_or_else(|failure| panic!("{profile:?}: {failure:?}"));
        assert_eq!(c.matches("static bool cytlus_str_eq(").count(), 1, "{c}");
        check_c_standard("string-patterns", &c, profile, Some((42, b"")), "-std=c99");
    }
}

#[test]
fn string_patterns_only_emit_the_helper_when_the_comparison_is_rendered() {
    let source = r#"
fn classify(value: str, flag: bool) -> i32 {
    return match (value) { "a" | _ if flag => 1, _ => 42 };
}
fn main() -> i32 { return classify("a", false); }
"#;
    let mut modules = InMemoryModuleSource::new();
    modules.add_file("main.cyt", "import dead; fn main() -> i32 { return 42; }");
    modules.add_file(
        "dead.cyt",
        r#"pub fn classify(s: str) -> i32 { return match (s) { "a" => 1, _ => 2 }; }"#,
    );
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let kept = compile_with_profile(
            CompileInput {
                source_name: SOURCE_NAME,
                source,
            },
            profile,
        )
        .unwrap_or_else(|failure| panic!("{profile:?}: {failure:?}"));
        let dead = compile_program("main.cyt", &modules, profile)
            .unwrap_or_else(|failure| panic!("{profile:?}: {failure:?}"));
        for (name, c) in [
            ("elided-string-test", kept),
            ("unreachable-string-test", dead),
        ] {
            assert!(!c.contains("cytlus_str_eq"), "{c}");
            check_c_standard(name, &c, profile, Some((42, b"")), "-std=c99");
        }
    }
}

#[test]
fn integer_ranges_generate_c99_for_both_profiles_at_64_bit_boundaries() {
    let source = r#"
fn classify_i64(value: i64) -> i32 {
    return match (value) {
        -9223372036854775808..=-1 => 40,
        0..9223372036854775807 => 3,
        _ => 2,
    };
}
fn classify_u64(value: u64) -> i32 {
    return match (value) {
        18446744073709551614..=18446744073709551615 => 1,
        0..=18446744073709551615 => 0,
    };
}
fn full(value: u64, select: bool) -> bool {
    return match (value) { 0..=18446744073709551615 if select => false, _ => true };
}
fn main() -> i32 {
    if classify_i64(-9223372036854775808i64) == 40 && classify_i64(0) == 3
        && classify_i64(9223372036854775807i64) == 2 && classify_u64(18446744073709551613u64) == 0
        && classify_u64(18446744073709551615u64) == 1 && full(0, false) && !full(0, true) {
        return 42;
    }
    return 1;
}
"#;
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let c_code = compile_with_profile(
            CompileInput {
                source_name: SOURCE_NAME,
                source,
            },
            profile,
        )
        .unwrap_or_else(|failure| panic!("{profile:?}: {failure:?}"));
        check_c_standard(
            "integer-ranges",
            &c_code,
            profile,
            Some((42, b"")),
            "-std=c99",
        );
    }
}

#[test]
fn integer_range_statement_keeps_subject_and_guard_evaluation_order() {
    run_cytlus(
        "range-guard-order",
        r#"
fn subject(trace: &mut i32) -> (i32, i32, i32) {
    trace = trace * 10 + 2;
    return (0, 1, 9);
}
fn record(trace: &mut i32, digit: i32) -> bool {
    trace = trace * 10 + digit;
    return digit == 9;
}
fn main() -> i32 {
    let mut trace = 0;
    match (subject(&mut trace)) {
        (3..4, _, _) if record(&mut trace, 9) => { return 11; },
        (0..=3, x, _) | (_, 0..2, x) if record(&mut trace, x) => { return 12; },
        _ => {}
    }
    return trace + 21;
}
"#,
        42,
    );
}

#[test]
fn integer_range_coverage_reports_public_witnesses_and_shadowed_patterns() {
    for (source, site, message) in [
        (
            "fn f(x: u8) -> i32 { return match (x) { 0..6 => 1, 6..12 => 2, 3..12 => 3, _ => 4 }; }",
            "3..12",
            "unreachable `match` arm",
        ),
        (
            "fn f(x: u8) -> i32 { return match (x) { 0..10 | 9 => 1, 10..=255 => 2 }; }",
            "9",
            "unreachable pattern",
        ),
        (
            "fn f(x: u8, b: bool) -> i32 { return match ((x, b)) { (0..=10, true) => 1, (11..=255, _) => 2, (0..9, false) => 3 }; }",
            "match ((x, b)) { (0..=10, true) => 1, (11..=255, _) => 2, (0..9, false) => 3 }",
            "non-exhaustive `match`: `(9, false)` is not covered",
        ),
    ] {
        assert_eq!(diagnostics(source), [expected_at(source, site, message)]);
    }
}

#[test]
fn integer_range_guards_propagate_moves_only_after_overlapping_matches() {
    let template = r#"
#[move] struct Handle { value: i32 }
fn consume(handle: Handle) -> bool { return handle.value > 0; }
fn count(value: u8, handle: Handle) -> i32 {
    return match (value) {
        0..10 if consume(handle) => 1,
        RANGE => handle.value,
        _ => 2,
    };
}
fn main() -> i32 { return count(10, Handle { value: 42 }); }
"#;
    let accepted = template.replace("RANGE", "10..=20");
    run_cytlus("range-guard-disjoint", &accepted, 42);
    let rejected = template.replace("RANGE", "9..=20");
    let start = rejected.rfind("handle.value").unwrap();
    assert_eq!(
        diagnostics(&rejected),
        [Diagnostic::new(
            "use of moved value",
            Span::new(start, start + "handle.value".len())
        )],
    );
}

#[test]
fn string_patterns_preserve_utf8_bytes_subject_order_and_observed_values() {
    run_cytlus(
        "string-patterns-observe",
        r#"
#[move] struct Receipt { amount: i32 }
enum Message { Item(str, Receipt), Empty }
fn subject(count: &mut i32) -> str {
    count = count + 1;
    return "é";
}
fn reject(count: &mut i32) -> bool {
    count = count + 10;
    return false;
}
fn main() -> i32 {
    let mut count = 0;
    let answer = match (subject(&mut count)) {
        "é" => 1,
        "é" if reject(&mut count) => 2,
        "é" | "" => 3,
        _ => 4,
    };
    let message = Message::Item("a\0b", Receipt { amount: 28 });
    let seen = match (&message) {
        Message::Item("a\0b", _) => true,
        _ => false,
    };
    if !seen || answer != 3 || count != 11 { return 1; }
    return match (message) {
        Message::Item(_, receipt) => receipt.amount + answer + count,
        _ => 2,
    };
}
"#,
        42,
    );
}

#[test]
fn float_subject_and_guards_are_evaluated_once_in_order() {
    let source = r#"
enum Sample { Number(f64), Empty }
fn sample(count: &mut i32) -> Sample {
    count = count + 1;
    return Sample::Number(5e-324);
}
fn reject(count: &mut i32) -> bool {
    count = count * 10 + 2;
    return false;
}
fn main() -> i32 {
    let mut count = 0;
    let result = match (sample(&mut count)) {
        Sample::Number(_) if reject(&mut count) => 1,
        Sample::Number(v) if v == 5e-324 => 42,
        _ => 3,
    };
    if count == 12 { return result; }
    return 4;
}
"#;
    run_cytlus("float-guard-order", source, 42);
}

#[test]
fn rejected_float_pattern_reports_its_imported_source_location() {
    let source = r#"pub fn bad(sample: f64) -> i32 {
        return match ((sample, true)) { (-1.0f32, _) => 1, _ => 2 };
    }"#;
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", "import library; fn main() -> i32 { return 0; }");
    sources.add_file("library.cyt", source);
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let failure = compile_program("main.cyt", &sources, profile).unwrap_err();
        let [diagnostic] = failure.diagnostics.as_slice() else {
            panic!("{profile:?}: {failure:?}");
        };
        let (file, span) = failure.sources.locate(diagnostic.span);
        assert_eq!(file.display_path, "library.cyt");
        assert_eq!(
            Diagnostic::new(&diagnostic.message, span),
            expected_at(
                source,
                "-1.0f32",
                "floating-point literal patterns are not supported; bind the value and compare it in a guard, e.g. `v if std.approx_eq::<f64>(v, 0.3, 1e-9)`",
            ),
        );
    }
}

#[test]
fn string_pattern_guards_only_pass_move_state_to_equal_values() {
    let template = r#"
#[move] struct Receipt { amount: i32 }
fn take(receipt: Receipt) -> bool { return receipt.amount > 0; }
fn read(value: str, receipt: Receipt) -> i32 {
    return match (value) {
        "a\0b" if take(receipt) => 1,
        WORD => receipt.amount,
        _ => 2,
    };
}
fn main() -> i32 { return read("a\0c", Receipt { amount: 42 }); }
"#;
    run_cytlus(
        "string-guard-distinct",
        &template.replace("WORD", r#""a\0c""#),
        42,
    );
    let rejected = template.replace("WORD", r#""a\0b""#);
    let start = rejected.rfind("receipt.amount").unwrap();
    assert_eq!(
        diagnostics(&rejected),
        [Diagnostic::new(
            "use of moved value",
            Span::new(start, start + "receipt.amount".len())
        )],
    );
}

#[test]
fn invalid_string_pattern_reports_its_imported_source_location() {
    let source = r#"pub fn bad(flag: bool) -> i32 {
        return match ((flag, 1)) { ("word", _) => 1, _ => 2 };
    }"#;
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", "import library; fn main() -> i32 { return 0; }");
    sources.add_file("library.cyt", source);
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let failure = compile_program("main.cyt", &sources, profile).unwrap_err();
        let [diagnostic] = failure.diagnostics.as_slice() else {
            panic!("{profile:?}: {failure:?}");
        };
        let (file, span) = failure.sources.locate(diagnostic.span);
        assert_eq!(file.display_path, "library.cyt");
        assert_eq!(
            Diagnostic::new(&diagnostic.message, span),
            expected_at(
                source,
                r#""word""#,
                "a string literal pattern cannot match `bool`"
            ),
        );
    }
}

#[test]
fn guarded_match_keeps_the_first_alternative_and_falls_through() {
    run_cytlus(
        "guard-fallback",
        r#"
struct Trace { value: i32 }
fn record(trace: &mut Trace, digit: i32) -> bool {
    trace.value = trace.value * 10 + digit;
    return digit == 9;
}
fn main() -> i32 {
    let mut trace = Trace { value: 0 };
    return match ((0, 1, 9)) {
        (0, x, _) | (_, 1, x) if record(&mut trace, x) => 42,
        _ => trace.value,
    };
}
"#,
        1,
    );
}

#[test]
fn guarded_statement_and_unit_defer_use_the_same_selection_rules() {
    run_cytlus(
        "guard-statement-defer",
        r#"
struct Trace { value: i32 }
fn push(trace: &mut Trace, digit: i32) { trace.value = trace.value * 10 + digit; }
fn mark(trace: &mut Trace, digit: i32, result: bool) -> bool {
    push(&mut trace, digit);
    return result;
}
fn run(trace: &mut Trace) -> i32 {
    defer match (true) { _ if mark(&mut trace, 6, true) => push(&mut trace, 7), _ => push(&mut trace, 8) };
    match (true) {
        false if mark(&mut trace, 9, true) => { push(&mut trace, 9); },
        true if mark(&mut trace, 1, false) => { push(&mut trace, 9); },
        _ => { push(&mut trace, 2); },
    }
    return trace.value;
}
fn main() -> i32 {
    let mut trace = Trace { value: 0 };
    let before_defer = run(&mut trace);
    if before_defer == 12 && trace.value == 1267 { return 42; }
    return 1;
}
"#,
        42,
    );
}

#[test]
fn guarded_expression_plans_nested_calls_and_short_circuit() {
    run_cytlus(
        "guard-nested-plans",
        r#"
fn mark(trace: &mut i32, digit: i32) -> bool { trace = trace * 10 + digit; return true; }
fn accept<A, B>(a: i32, b: bool) -> bool { return a == 1 && b; }
fn sum(a: i32, b: i32) -> i32 { return a + b; }
fn main() -> i32 {
    let mut trace = 0;
    let skipped = false && match (true) { _ if mark(&mut trace, 9) => true, _ => false };
    let value = sum(2, match (true) {
        _ if match (false) { true => false, false => accept::<i32, bool>(1, mark(&mut trace, 3)) } => 40,
        _ => 0,
    });
    if !skipped && trace == 3 { return value; }
    return 1;
}
"#,
        42,
    );
}

#[test]
fn guarded_match_transfers_move_payload_only_after_selection_in_both_profiles() {
    let source = r#"
#[move] struct Ticket { number: i32 }
enum Parcel { Ready(bool, Ticket), Empty }
fn redeem(ticket: Ticket) -> i32 { return ticket.number; }
fn choose(parcel: Parcel) -> i32 {
    return match (parcel) {
        Parcel::Ready(ready, ticket) if ready => redeem(ticket) + 1,
        Parcel::Ready(_, ticket) => redeem(ticket),
        _ => 0,
    };
}
fn main() -> i32 {
    let missed = choose(Parcel::Ready(false, Ticket { number: 42 }));
    let chosen = choose(Parcel::Ready(true, Ticket { number: 42 }));
    if missed == 42 && chosen == 43 { return 42; }
    return 1;
}
"#;
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let output = compile_with_profile(
            CompileInput {
                source_name: SOURCE_NAME,
                source,
            },
            profile,
        )
        .unwrap_or_else(|failure| panic!("{profile:?}: {failure:?}"));
        let c_code = format!(
            "{output}\n#include <stdlib.h>\nvoid cytlus_trap_handler(void) {{ exit(43); }}\n"
        );
        check_c_standard("guard-move", &c_code, profile, Some((42, b"")), "-std=c99");
    }
}

#[test]
fn stopping_in_a_guard_skips_its_body_and_later_arms_in_both_profiles() {
    let source = r#"
extern "C" fn guard_divisor() -> i32;
extern "C" fn arm_ran() -> i32;
fn main() -> i32 {
    return match (true) { _ if 1 / guard_divisor() == 0 => arm_ran(), _ => arm_ran() };
}
"#;
    let support = r#"
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>

static void stop(int signal_number) { (void)signal_number; exit(43); }
void cytlus_trap_handler(void) { exit(43); }
int32_t guard_divisor(void) {
    if (signal(SIGABRT, stop) == SIG_ERR) exit(44);
    putchar('G');
    fflush(stdout);
    return 0;
}
int32_t arm_ran(void) { putchar('A'); return 42; }
"#;
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let output = compile_with_profile(
            CompileInput {
                source_name: SOURCE_NAME,
                source,
            },
            profile,
        )
        .unwrap_or_else(|failure| panic!("{profile:?}: {failure:?}"));
        check_c_standard(
            "guard-stops",
            &format!("{output}\n{support}"),
            profile,
            Some((43, b"G")),
            "-std=c99",
        );
    }
}

#[test]
fn alternatives_take_the_leftmost_matching_binding() {
    run_cytlus(
        "leftmost",
        r#"
fn main() -> i32 {
    return match ((0, 1, 9)) {
        (0, x, _) | (_, 1, x) => x,
        _ => 0,
    };
}
"#,
        1,
    );
}

#[test]
fn observed_binding_keeps_its_value_after_the_place_is_replaced() {
    run_cytlus(
        "binding_snapshot",
        r#"
enum Reading { Value(i32, i32), Empty }

fn main() -> i32 {
    let mut original = Reading::Value(7, 42);
    let mut saved = 0;
    match (&original) {
        Reading::Value(7, x) => {
            original = Reading::Value(7, 9);
            saved = x;
        },
        _ => {},
    }
    return match (original) {
        Reading::Value(7, 9) => saved,
        _ => 0,
    };
}
"#,
        42,
    );
}

#[test]
fn subject_runs_once_before_the_first_matching_arm_and_defer_runs_on_scope_exit() {
    run_cytlus(
        "arm_order",
        r#"
struct Trace { digits: i32 }

fn record(log: &mut Trace, digit: i32) -> i32 {
    log.digits = log.digits * 10 + digit;
    return digit;
}

fn subject(log: &mut Trace) -> (i32, bool) {
    record(&mut log, 1);
    return (0, true);
}

fn exercise(log: &mut Trace) -> i32 {
    let value = match (subject(&mut log)) {
        (9, _) => record(&mut log, 8),
        (0, _) => record(&mut log, 2),
        (_, true) => record(&mut log, 9),
        _ => record(&mut log, 7),
    };
    match (value) {
        2 => { record(&mut log, 3); },
        _ => { record(&mut log, 8); },
    }
    defer match ((value, true)) {
        (2, true) => { record(&mut log, 5); },
        _ => { record(&mut log, 8); },
    }
    return record(&mut log, 4);
}

fn main() -> i32 {
    let mut log = Trace { digits: 0 };
    let result = exercise(&mut log);
    if (result == 4 && log.digits == 12345) {
        return 42;
    }
    return 0;
}
"#,
        42,
    );
}

#[test]
fn observed_index_past_the_end_stops_before_any_arm() {
    let c_code = compile_cytlus(
        r#"
extern "C" fn next_index() -> i32;
extern "C" fn arm_ran(value: i32) -> i32;

enum Reading { Value(i32), Empty }

fn main() -> i32 {
    let readings: [Reading; 2] = [Reading::Empty(), Reading::Value(42)];
    return match (&readings[next_index()]) {
        Reading::Value(42) => arm_ran(42),
        _ => arm_ran(0),
    };
}
"#,
    );
    for (index, expected) in [(1, (42, b"IA".as_slice())), (2, (43, b"I".as_slice()))] {
        // SIGABRT を固定の終了値に変換し、境界停止と arm の実行を区別する
        let support = format!(
            r#"
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>

static void stopped(int signal_number) {{
    (void)signal_number;
    exit(43);
}}

int32_t next_index(void) {{
    if (signal(SIGABRT, stopped) == SIG_ERR) exit(44);
    putchar('I');
    fflush(stdout);
    return {index};
}}

int32_t arm_ran(int32_t value) {{
    putchar('A');
    return value;
}}
"#
        );
        check_c(
            &format!("observed_index_{index}"),
            &format!("{c_code}\n{support}"),
            TargetProfile::Hosted,
            Some(expected),
        );
    }
}

#[test]
fn generic_match_runs_for_distinct_payload_types() {
    run_cytlus(
        "generic_instances",
        r#"
enum Tagged<T> { Value(bool, T), Empty }

fn select<T>(tagged: Tagged<T>, fallback: T) -> T {
    return match (tagged) {
        Tagged::Value(true, x) => x,
        _ => fallback,
    };
}

fn main() -> i32 {
    let hit = select::<bool>(Tagged::<bool>::Value(true, true), false);
    let miss = select::<bool>(Tagged::<bool>::Value(false, true), false);
    if (hit && !miss) {
        return select::<i32>(Tagged::<i32>::Value(true, 42), 0);
    }
    return 0;
}
"#,
        42,
    );
}

#[test]
fn generic_literal_is_rejected_at_the_declaration_even_if_instantiated() {
    let declaration = r#"
enum Box<T> { Some(T), None }
fn inspect<T>(b: Box<T>) {
    match (b) { Box::Some(0) => {}, Box::None() => {} }
}
"#;
    let expected = expected_at(
        declaration,
        "0",
        "an integer literal pattern cannot match `T`",
    );
    for caller in ["", "fn main() { inspect::<i32>(Box::<i32>::Some(0)); }"] {
        let source = format!("{declaration}{caller}");
        assert_eq!(diagnostics(&source), from_ref(&expected), "{source}");
    }
}

#[test]
fn generic_observed_binding_requires_copy_at_the_declaration() {
    let declaration = r#"
enum Box<T> { Some(T), None }
#[move] struct Ticket { number: i32 }
fn inspect<T>(b: Box<T>, fallback: T) -> T {
    return match (&b) { Box::Some(captured) => captured, Box::None() => fallback };
}
"#;
    let expected = expected_at(
        declaration,
        "captured",
        "cannot bind a move payload in an observed `match`; use `_` to ignore it",
    );
    for caller in [
        "",
        "fn main() -> i32 { return inspect::<i32>(Box::<i32>::Some(1), 0); }",
        "fn later() -> Ticket { return inspect::<Ticket>(Box::<Ticket>::None(), Ticket { number: 42 }); }",
    ] {
        let source = format!("{declaration}{caller}");
        assert_eq!(diagnostics(&source), from_ref(&expected), "{source}");
    }
}

#[test]
fn match_guard_rejects_generic_bindings_without_a_copy_guarantee() {
    let declaration = r#"
enum Envelope<T> { Has(T), Empty }
fn probe<U>(value: U) -> bool { return true; }
fn f<T>(value: Envelope<T>) -> i32 {
    return match (value) { Envelope::Has(item) if probe::<T>(item) => 1, _ => 0 };
}
"#;
    let usage = declaration.rfind("item").unwrap();
    let expected = Diagnostic::new(
        "`match` guard cannot use a non-copy pattern binding",
        Span::new(usage, usage + "item".len()),
    );
    for caller in [
        "",
        "fn main() -> i32 { return f::<i32>(Envelope::<i32>::Has(42)); }",
    ] {
        let source = format!("{declaration}{caller}");
        assert_eq!(diagnostics(&source), from_ref(&expected), "{source}");
    }
}

const MOVE_DECLARATIONS: &str = r#"
#[move] struct Ticket { number: i32 }
#[move] enum Contents { Ticketed(Ticket) }
#[move] enum Parcel { Packed(Contents), Empty }
fn redeem(ticket: Ticket) -> i32 { return ticket.number; }
"#;

#[test]
fn owned_match_transfers_the_nested_payload_to_a_new_owner() {
    let source = format!(
        r#"{MOVE_DECLARATIONS}
fn main() -> i32 {{
    let parcel = Parcel::Packed(Contents::Ticketed(Ticket {{ number: 42 }}));
    return match (parcel) {{
        Parcel::Packed(Contents::Ticketed(ticket)) => redeem(ticket),
        _ => 0,
    }};
}}
"#
    );
    run_cytlus("move_payload", &source, 42);
}

#[test]
fn owned_match_consumes_the_subject_even_when_the_payload_is_ignored() {
    let source = format!(
        r#"{MOVE_DECLARATIONS}
fn main() {{
    let parcel = Parcel::Packed(Contents::Ticketed(Ticket {{ number: 42 }}));
    match (parcel) {{
        Parcel::Packed(Contents::Ticketed(_)) => {{}},
        _ => {{}},
    }}
    let reuse = parcel;
}}
"#
    );
    let start = source.rfind("parcel").unwrap();
    let expected = Diagnostic::new(
        "use of moved value",
        Span::new(start, start + "parcel".len()),
    );
    assert_eq!(diagnostics(&source), [expected], "{source}");
}

#[test]
fn module_qualified_patterns_compile_in_both_profiles() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "provider.cyt",
        r#"
pub enum Reading { Value(bool, i32), Empty }
"#,
    );
    sources.add_file(
        "main.cyt",
        r#"
import provider;
enum Reading { Value(bool, i32), Empty }

fn main() -> i32 {
    let local = Reading::Value(true, 9);
    let remote = provider.Reading::Value(true, 42);
    return match ((remote, local)) {
        (provider.Reading::Value(true, x), Reading::Value(true, 9)) => x,
        _ => 0,
    };
}
"#,
    );
    for (profile, expected_run) in [
        (TargetProfile::Hosted, Some((42, b"".as_slice()))),
        (TargetProfile::Freestanding, None),
    ] {
        let c_code = compile_program("main.cyt", &sources, profile)
            .unwrap_or_else(|failure| panic!("{profile:?}: {failure:?}"));
        check_c("qualified_patterns", &c_code, profile, expected_run);
    }
}

#[test]
fn unknown_nested_qualified_variant_reports_one_diagnostic_in_the_importing_module() {
    let source = r#"
import provider;
enum Wrapper { Wrapped(provider.Reading) }

pub fn read(value: provider.Reading) -> i32 {
    return match (Wrapper::Wrapped(value)) {
        Wrapper::Wrapped(provider.Reading::Missing(x)) => x,
        _ => 0,
    };
}
"#;
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", "import reader; fn main() -> i32 { return 0; }");
    sources.add_file("reader.cyt", source);
    sources.add_file("provider.cyt", "pub enum Reading { Value(i32), Empty }");
    let failure = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap_err();
    let [diagnostic] = failure.diagnostics.as_slice() else {
        panic!("{failure:?}");
    };
    let (file, span) = failure.sources.locate(diagnostic.span);
    assert_eq!(file.display_path, "reader.cyt");
    assert_eq!(
        Diagnostic::new(&diagnostic.message, span),
        expected_at(source, "Missing", "enum `Reading` has no variant `Missing`"),
    );
}

#[test]
fn syntax_rejections_emit_one_diagnostic_and_keep_the_next_declaration() {
    for (arm, site, message) in [
        ("0 = 1", "=", "expected `=>` after the pattern, found `=`"),
        ("0 if => 1", "=>", "expected a guard expression before `=>`"),
        (
            "0 || 1 => 1",
            "||",
            "use `|` to separate pattern alternatives",
        ),
    ] {
        let source = format!(
            "fn broken() -> i32 {{ return match (0) {{ {arm} }}; }}\nfn later() -> i32 {{ return 42; }}"
        );
        let expected = expected_at(&source, site, message);
        assert_eq!(diagnostics(&source), from_ref(&expected), "{source}");

        // 公開 compile の構文エラーでは AST が返らないため、回復した宣言は parser で確かめる
        let mut parser = Parser::new(Lexer::new(source.clone()));
        let program = parser.parse_program();
        assert_eq!(parser.diagnostics, [expected], "{source}");
        assert!(
            program
                .functions
                .iter()
                .any(|function| function.name.value == "later"),
            "{source}"
        );
    }
}

#[test]
fn type_rejection_emits_one_diagnostic_and_type_checks_the_next_declaration() {
    let broken = "fn broken() -> i32 { return match (1) { 1u8 => 1, _ => 2 }; }";
    let pattern_error = expected_at(broken, "1u8", "expected `i32`, found `u8`");
    let valid_later = format!("{broken}\nfn later() -> i32 {{ return 42; }}");
    assert_eq!(
        diagnostics(&valid_later),
        from_ref(&pattern_error),
        "{valid_later}"
    );

    // 後続の宣言に別の型違反を置き、型検査がその宣言まで進んだことを確かめる
    let invalid_later = format!("{broken}\nfn later() -> i32 {{ return false; }}");
    let later_error = expected_at(&invalid_later, "false", "expected `i32`, found `bool`");
    assert_eq!(
        diagnostics(&invalid_later),
        [pattern_error, later_error],
        "{invalid_later}"
    );
}

#[test]
fn non_exhaustive_match_reports_one_missing_value() {
    let source = "fn read(flag: bool) -> i32 { return match (flag) { true => 42 }; }";
    let expected = expected_at(
        source,
        "match (flag) { true => 42 }",
        "non-exhaustive `match`: `false` is not covered",
    );
    assert_eq!(diagnostics(source), [expected], "{source}");
}
