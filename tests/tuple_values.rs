use cytlus::modules::InMemoryModuleSource;
use cytlus::{CompileInput, TargetProfile, compile, compile_program};
use std::{fs, process::Command};

fn accepted(source: &str) -> String {
    compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .unwrap_or_else(|e| panic!("{source}: {:?}", e.diagnostics))
}

fn rejected(source: &str, message: &str, site: &str) {
    let failure = compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .unwrap_err();
    assert!(
        failure
            .diagnostics
            .iter()
            .any(|d| d.message.contains(message) && &source[d.span.start..d.span.end] == site),
        "{source}: {:?}",
        failure.diagnostics
    );
}

fn c99(c: &str, stem: &str) {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join(format!("tuple_{stem}.c"));
    fs::write(&path, c).unwrap();
    for compiler in ["gcc", "clang"] {
        let result = Command::new(compiler)
            .args(["-std=c99", "-pedantic-errors", "-c"])
            .arg(&path)
            .arg("-o")
            .arg(dir.join(format!("tuple_{stem}_{compiler}.o")))
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{compiler}: {}\n{c}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
}

#[test]
fn structural_tuple_annotations_share_a_c_type_and_copy_values() {
    let source = "fn first(p: (i32, bool)) -> (i32, bool) { let a: (i32, bool) = p; let mut b = a; b = p; return b; } fn second(q: (i32, bool)) -> (i32, bool) { return first(q); } fn triple(p: (i32, bool, u8)) -> (i32, bool, u8) { return p; }";
    let c = accepted(source);
    assert_eq!(
        c.lines()
            .filter(|l| l.starts_with("typedef struct cytlus_tuple_"))
            .count(),
        2,
        "{c}"
    );
    c99(&c, "copy");
}

#[test]
fn all_existing_copy_values_and_nested_tuple_dependencies_are_supported() {
    let c = accepted(
        "struct Item { n: i32 } enum Flag { Off, On } fn pass(p: (str, (Item, [Flag; 2]))) -> (str, (Item, [Flag; 2])) { return p; }",
    );
    c99(&c, "dependencies");
}

#[test]
fn tuple_type_identity_includes_order_arity_and_each_element() {
    for (input, output) in [
        ("(i32, bool)", "(bool, i32)"),
        ("(i32, bool)", "(i32, bool, u8)"),
        ("(i32, bool)", "(u8, bool)"),
    ] {
        let source = format!("fn wrong(p: {input}) -> {output} {{ return p; }}");
        rejected(
            &source,
            &format!("expected `{output}`, found `{input}`"),
            "p",
        );
    }
}

#[test]
fn empty_single_and_trailing_tuple_type_elements_are_rejected() {
    for syntax in ["()", "(i32,)", "(i32)", "(i32, bool,)"] {
        let source = format!("fn wrong(p: {syntax}) {{}}");
        let failure = compile(CompileInput {
            source_name: "main.cyt",
            source: &source,
        })
        .unwrap_err();
        let start = source.find(syntax).unwrap();
        assert!(
            failure.diagnostics.iter().any(|diagnostic| {
                diagnostic.span.start >= start
                    && diagnostic.span.end <= start + syntax.len()
                    && diagnostic.message.contains("expected")
            }),
            "{source}: {:?}",
            failure.diagnostics
        );
    }
}

#[test]
fn tuple_element_validation_rejects_references_and_move_values() {
    rejected(
        "fn wrong(p: (&i32, bool)) {}",
        "reference types are only allowed",
        "&",
    );
    rejected(
        "#[move] struct Owned { n: i32 } fn wrong(p: (Owned, bool)) {}",
        "tuple element types cannot contain move types",
        "(Owned, bool)",
    );
}

#[test]
fn tuple_c_abi_and_reference_storage_are_diagnosed_before_emission() {
    rejected(
        r#"extern "C" fn wrong(p: (i32, bool));"#,
        "external",
        "(i32, bool)",
    );
    rejected(
        "#[export] fn wrong(p: (i32, bool)) {}",
        "exported function types",
        "(i32, bool)",
    );
    rejected("fn wrong(p: &(i32, bool)) {}", "tuple", "(i32, bool)");
}

#[test]
fn tuple_size_boundary_is_checked_even_for_unreachable_types() {
    accepted("fn edge(p: ([u8; 9223372036854775806], bool)) {}");
    rejected(
        "fn over(p: ([u8; 9223372036854775807], bool)) {}",
        "object size exceeds",
        "([u8; 9223372036854775807], bool)",
    );
    rejected(
        "struct Box<T> { v: T } fn unrelated(p: Box<i32>) {} fn over(p: ([u8; 9223372036854775807], bool)) {}",
        "object size exceeds",
        "([u8; 9223372036854775807], bool)",
    );
}

#[test]
fn unrelated_generics_preserve_tuple_declarations_on_both_compile_entries() {
    let source = "struct Box<T> { value: T } fn pass(p: (i32, bool)) -> (i32, bool) { return p; } fn unrelated(p: Box<i32>) {}";
    let c = accepted(source);
    c99(&c, "generic_single");
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    let c = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap();
    c99(&c, "generic_program");
}

#[test]
fn tuple_types_cross_modules_and_private_elements_stay_private() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "main.cyt",
        "import lib; fn pass(p: (i32, bool)) -> (i32, bool) { return lib.pass(p); } fn main() -> i32 { let r = pass((1, true)); return 0; }",
    );
    sources.add_file(
        "lib.cyt",
        "pub fn pass(p: (i32, bool)) -> (i32, bool) { return p; }",
    );
    let c = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap();
    assert_eq!(
        c.lines()
            .filter(|l| l.starts_with("typedef struct cytlus_tuple_"))
            .count(),
        1,
        "{c}"
    );
    c99(&c, "modules");
    sources.add_file(
        "lib.cyt",
        "struct Hidden {} pub fn pass(p: (Hidden, bool)) -> (Hidden, bool) { return p; }",
    );
    let failure = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap_err();
    assert!(
        failure.diagnostics.iter().any(|diagnostic| {
            let (file, span) = failure.sources.locate(diagnostic.span);
            diagnostic.message.contains("not public")
                && file.display_path == "lib.cyt"
                && &file.source[span.start..span.end] == "(Hidden, bool)"
        }),
        "{:?}",
        failure.diagnostics
    );
}

#[test]
fn instantiated_copy_elements_and_array_of_tuple_definitions_are_complete() {
    let c = accepted(
        "struct Box<T> { value: T } fn pass(p: (Box<i32>, f32, f64, u64)) -> (Box<i32>, f32, f64, u64) { return p; } fn rows(p: [(i32, bool); 2]) -> [(i32, bool); 2] { return p; }",
    );
    c99(&c, "closed_elements");
}

#[test]
fn unsupported_declaration_positions_and_generic_tuples_are_diagnosed() {
    for source in [
        "struct Wrong { p: (i32, bool) }",
        "struct Wrong { p: [(i32, bool); 1] }",
        "enum Wrong { Value((i32, bool)) }",
        "fn wrong(p: &[(i32, bool); 1]) {}",
        "struct Box<T> { value: T } fn wrong(p: Box<(i32, bool)>) {}",
        "fn wrong<T>(p: (T, bool)) {}",
    ] {
        rejected(
            source,
            "tuple",
            if source.contains("(T, bool)") {
                "(T, bool)"
            } else {
                "(i32, bool)"
            },
        );
    }
}

#[test]
fn generic_function_pipeline_keeps_only_reachable_tuple_dependencies() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", "import lib; fn erase<T>() {} fn pass(p: (lib.Item, [lib.Flag; 2])) -> (lib.Item, [lib.Flag; 2]) { erase::<i32>(); return lib.pass(p); } fn main() -> i32 { let r = pass((lib.Item { n: 1 }, [lib.Flag::On(), lib.Flag::Off()])); return 0; }");
    sources.add_file("lib.cyt", "pub struct Item { n: i32 } pub enum Flag { On, Off } pub fn pass(p: (Item, [Flag; 2])) -> (Item, [Flag; 2]) { return p; } fn unused(p: (u8, u16, u32)) {} ");
    let c = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap();
    assert!(!c.contains("unused"), "{c}");
    assert_eq!(
        c.lines()
            .filter(|l| l.starts_with("typedef struct cytlus_tuple_"))
            .count(),
        1,
        "{c}"
    );
    c99(&c, "instances_modules");
    sources.add_file("lib.cyt", "pub struct Item { n: i32 } pub enum Flag { On, Off } pub fn pass(p: (Item, [Flag; 2])) -> (Item, [Flag; 2]) { return p; } fn unused(p: ([u8; 9223372036854775807], bool)) {} ");
    let failure = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap_err();
    assert!(
        failure.diagnostics.iter().any(|diagnostic| {
            let (file, span) = failure.sources.locate(diagnostic.span);
            file.display_path == "lib.cyt"
                && diagnostic.message.contains("object size exceeds")
                && &file.source[span.start..span.end] == "([u8; 9223372036854775807], bool)"
        }),
        "{:?}",
        failure.diagnostics
    );
}

#[test]
fn tuple_names_avoid_source_declaration_collisions() {
    c99(
        &accepted(
            "struct cytlus_tuple_0 {} fn cytlus_element_0() {} fn pass(p: (i32, bool)) -> (i32, bool) { return p; }",
        ),
        "names",
    );
}

#[test]
fn rejection_emits_diagnostics_with_no_partial_c_on_the_cli() {
    for (index, source) in [
        "fn wrong(p: ()) {}",
        "#[move] struct Owned {} fn wrong(p: (Owned, bool)) {}",
        "extern \"C\" fn wrong(p: (i32, bool));",
        "fn wrong(p: (i32, bool)) -> (bool, i32) { return p; }",
        "fn wrong(p: ([u8; 9223372036854775807], bool)) {}",
        "fn wrong() -> (u8, bool) { return (42i32, true); }",
        "fn wrong() -> (u8, bool) { return (42, true, false); }",
        "fn wrong() { let p = (1,); }",
        "fn wrong(a: [u8; 9223372036854775807]) { let p = (a, true); }",
    ]
    .iter()
    .enumerate()
    {
        let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("tuple_rejected_{index}.cyt"));
        fs::write(&path, source).unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_cytlusc"))
            .arg(path)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(1), "{source}: {:?}", result);
        assert!(result.stdout.is_empty(), "{source}: emitted partial C");
        assert!(
            String::from_utf8_lossy(&result.stderr).contains("error:"),
            "{source}: missing diagnostic"
        );
    }
}

#[test]
fn tuple_literals_construct_with_context_and_inference() {
    let source = "fn reading() -> (u8, bool) { return (42, true); } fn pass(p: (u8, bool)) -> (u8, bool) { return p; } fn main() -> i32 { let p = reading(); let q: (u8, bool) = (42, true); let r = (10, false, 30); let nested = ((1, true), 2); pass(q); pass((42, true)); let rows: [(u8, bool); 2] = [(1, true), (2, false)]; return (42); }";
    c99(&accepted(source), "literals");
    c99(&accepted("fn wrong(p: (Unit, bool)) {}"), "explicit_unit");
    c99(
        &accepted("fn unit() {} fn f() { let p = (unit(), true); p.0; }"),
        "inferred_unit",
    );
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    c99(
        &compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap(),
        "literal_program",
    );
}

#[test]
fn tuple_literal_type_and_arity_mismatches_are_diagnosed() {
    rejected(
        "fn wrong() -> (u8, bool) { return (42i32, true); }",
        "expected `u8`, found `i32`",
        "42i32",
    );
    rejected(
        "fn wrong() -> (u8, bool) { return (42, true, false); }",
        "expected 2 elements, found 3",
        "(42, true, false)",
    );
    rejected(
        "#[move] struct Owned {} fn wrong(p: Owned) { let x = (p, true); }",
        "tuple element types cannot contain move types",
        "(p, true)",
    );
}

#[test]
fn tuple_literal_preserves_grouping_and_call_lists_and_rejects_missing_elements() {
    c99(
        &accepted(
            "fn zero() -> i32 { return 20; } fn sum(a: i32, b: i32) -> i32 { return a + b; } fn main() -> i32 { return sum((zero()), (22)); }",
        ),
        "groups",
    );
    accepted("fn main() { let p = (); }");
    for syntax in ["(1,)", "(1, true,)"] {
        assert!(
            compile(CompileInput {
                source_name: "main.cyt",
                source: &format!("fn main() {{ let p = {syntax}; }}")
            })
            .is_err()
        );
    }
}

#[test]
fn inferred_tuple_size_is_checked_at_construction_in_unreferenced_bodies() {
    accepted("fn edge(a: [u8; 9223372036854775806]) { let p = (a, true); }");
    for prefix in ["", "fn erase<T>() {} fn use_generic() { erase::<i32>(); } "] {
        let source =
            format!("{prefix}fn over(a: [u8; 9223372036854775807]) {{ let p = (a, true); }}");
        rejected(&source, "object size exceeds", "(a, true)");
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("main.cyt", "import lib; fn main() -> i32 { return 0; }");
        sources.add_file("lib.cyt", &source);
        let failure = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap_err();
        assert!(
            failure.diagnostics.iter().any(|d| {
                let (file, span) = failure.sources.locate(d.span);
                file.display_path == "lib.cyt"
                    && d.message.contains("object size exceeds")
                    && &file.source[span.start..span.end] == "(a, true)"
            }),
            "{:?}",
            failure.diagnostics
        );
    }
}

#[test]
fn tuple_literals_accept_all_copy_elements_and_nested_array_context() {
    let source = "struct Box<T> { value: T } enum Flag { On, Off } fn erase<T>() {} fn main() -> i32 { erase::<i32>(); let p: (str, (Box<i32>, [Flag; 2]), f64) = (\"ok\", (Box::<i32> { value: 42 }, [Flag::On(), Flag::Off()]), 1.5); let q = (p, 42u64); return 42; }";
    c99(&accepted(source), "literal_copy");
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "main.cyt",
        "import lib; fn main() -> i32 { let p = lib.make(); return 42; }",
    );
    sources.add_file("lib.cyt", "pub struct Item { n: i32 } pub enum Flag { On, Off } pub fn make() -> (Item, [Flag; 2]) { return (Item { n: 42 }, [Flag::On(), Flag::Off()]); } fn unused() { let q = (1u8, 2u16, 3u32); }");
    let c = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap();
    assert_eq!(
        c.lines()
            .filter(|line| line.starts_with("typedef struct cytlus_tuple_"))
            .count(),
        1,
        "{c}"
    );
    assert!(!c.contains("unused"), "{c}");
    c99(&c, "literal_reachability");
}

#[test]
fn tuple_literal_operands_run_once_in_source_order_and_stop_before_later_operands() {
    let cases = [
        (
            "read_then_mutate",
            "fn update(x: &mut i32) -> i32 { x = 99; return 7; } fn main() -> i32 { let mut x = 42; let p = (x, update(&mut x)); return x; }",
            "",
            99,
        ),
        (
            "sequential_borrows",
            "fn update(x: &mut i32) -> i32 { x = x + 1; return x; } fn main() -> i32 { let mut x = 0; let p = (update(&mut x), update(&mut x)); return x; }",
            "",
            2,
        ),
        (
            "ordered",
            "extern \"C\" fn mark(n: i32) -> i32; fn main() -> i32 { let p = (mark(1), mark(2), mark(3)); return 42; }",
            "123",
            42,
        ),
        (
            "stopped",
            "extern \"C\" fn mark(n: i32) -> i32; fn overflow() -> i8 { mark(2); let n: i8 = 127; return n + 1; } fn main() -> i32 { let p = (mark(1), overflow(), mark(3)); return 0; }",
            "12T",
            43,
        ),
    ];
    let harness = r#"
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <signal.h>
int32_t mark(int32_t n) { putchar('0' + n); fflush(stdout); return n; }
static void trapped(int signal_number) { (void)signal_number; putchar('T'); fflush(stdout); _Exit(43); }
void cytlus_trap_handler(void) { trapped(0); }
"#;
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    for (stem, source, trace, code) in cases {
        for (profile_name, profile) in [
            ("hosted", TargetProfile::Hosted),
            ("freestanding", TargetProfile::Freestanding),
        ] {
            let generated = cytlus::compile_with_profile(
                CompileInput {
                    source_name: "main.cyt",
                    source,
                },
                profile,
            )
            .unwrap();
            let entry = match profile {
                TargetProfile::Hosted => "int main(void) {",
                TargetProfile::Freestanding => "i32 main(void) {",
            };
            assert_eq!(generated.matches(entry).count(), 1, "{generated}");
            let generated =
                generated.replacen(entry, &format!("{entry} signal(SIGABRT, trapped);"), 1);
            assert!(
                generated.contains("signal(SIGABRT, trapped)"),
                "missing main: {generated}"
            );
            let path = dir.join(format!("tuple_{stem}_{profile_name}.c"));
            fs::write(&path, format!("{harness}\n{generated}")).unwrap();
            for compiler in ["gcc", "clang"] {
                for optimization in ["-O0", "-O2"] {
                    let exe = dir.join(format!(
                        "tuple_{stem}_{profile_name}_{compiler}_{}.exe",
                        &optimization[1..]
                    ));
                    let result = Command::new(compiler)
                        .args(["-std=c99", "-pedantic-errors", optimization])
                        .arg(&path)
                        .arg("-o")
                        .arg(&exe)
                        .output()
                        .unwrap();
                    assert!(
                        result.status.success(),
                        "{compiler} {optimization}: {}",
                        String::from_utf8_lossy(&result.stderr)
                    );
                    let result = Command::new(&exe).output().unwrap();
                    assert_eq!(
                        result.status.code(),
                        Some(code),
                        "{stem} {profile_name} {compiler} {optimization}: {result:?}"
                    );
                    assert_eq!(
                        String::from_utf8_lossy(&result.stdout),
                        trace,
                        "{stem} {profile_name} {compiler} {optimization}"
                    );
                }
            }
        }
    }
}

#[test]
fn tuple_sequence_boundaries_preserve_outer_and_inner_reference_rules() {
    for source in [
        "fn f(x: &mut i32, p: (i32, i32)) {} fn main() -> i32 { let mut x = 42; f(&mut x, (x, 1)); return 0; }",
        "fn f(p: (i32, i32), x: &mut i32) {} fn main() -> i32 { let mut x = 42; f((x, 1), &mut x); return 0; }",
    ] {
        c99(
            &accepted(source),
            if source.starts_with("fn f(x") {
                "outer_reference_first"
            } else {
                "outer_reference_last"
            },
        );
    }
    for source in [
        "fn update(x: &mut i32) -> i32 { x = 99; return 7; } fn main() { let mut x = 42; let p = (x + update(&mut x), true); }",
        "fn update(x: &mut i32) -> i32 { x = 99; return 7; } fn f(x: &mut i32, p: (i32, i32)) {} fn main() -> i32 { let mut x = 42; f(&mut x, (update(&mut x), 1)); }",
        "fn update(x: &mut i32) -> i32 { x = 99; return 7; } fn f(p: (i32, i32), x: &mut i32) {} fn main() -> i32 { let mut x = 42; f((update(&mut x), 1), &mut x); }",
    ] {
        let failure = compile(CompileInput {
            source_name: "main.cyt",
            source,
        })
        .unwrap_err();
        assert!(
            failure.diagnostics.iter().any(|diagnostic| diagnostic
                .message
                .contains("place overlaps a mutable reference call in the same full expression")),
            "{source}: {:?}",
            failure.diagnostics
        );
    }
}

fn tuple_c99_exits(c: &str, stem: &str, expected: i32) {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join(format!("tuple_{stem}.c"));
    fs::write(&path, c).unwrap();
    for compiler in ["gcc", "clang"] {
        let executable = dir.join(format!("tuple_{stem}_{compiler}.exe"));
        let built = Command::new(compiler)
            .args(["-std=c99", "-pedantic-errors"])
            .arg(&path)
            .arg("-o")
            .arg(&executable)
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{stem} {compiler}: {}\n{c}",
            String::from_utf8_lossy(&built.stderr)
        );
        let output = Command::new(executable).output().unwrap();
        assert_eq!(
            output.status.code(),
            Some(expected),
            "{stem} {compiler}: {output:?}"
        );
    }
}

#[test]
fn unbound_standalone_tuple_literals_have_executable_c_definitions() {
    for (index, source) in [
        "fn main() -> i32 { (1u8, true); return 42; }",
        "fn main() -> i32 { if true { (1u8, true); } return 42; }",
        "fn main() -> i32 { ((1u8, true), (2u16, false)); return 42; }",
    ]
    .iter()
    .enumerate()
    {
        tuple_c99_exits(&accepted(source), &format!("unbound_single_{index}"), 42);
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("main.cyt", *source);
        let c = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap();
        tuple_c99_exits(&c, &format!("unbound_program_{index}"), 42);
    }
}

#[test]
fn unbound_standalone_tuple_literals_survive_unrelated_generics_and_modules() {
    for (index, prefix) in [
        "struct Box<T> { value: T } ",
        "fn erase<T>() {} ",
        "fn erase<T>() {} fn other() { erase::<i32>(); } ",
    ]
    .iter()
    .enumerate()
    {
        let source = format!("{prefix}fn main() -> i32 {{ (1u8, true); return 42; }}");
        tuple_c99_exits(&accepted(&source), &format!("unbound_generic_{index}"), 42);
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("main.cyt", &source);
        let c = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap();
        tuple_c99_exits(&c, &format!("unbound_generic_program_{index}"), 42);
    }
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "main.cyt",
        "import lib; fn main() -> i32 { return lib.run(); }",
    );
    sources.add_file(
        "lib.cyt",
        "pub fn run() -> i32 { (1u8, true); return 42; } fn unused() { (1i64, 2i64, false); }",
    );
    let c = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap();
    assert!(!c.contains("unused"), "{c}");
    assert_eq!(
        c.lines()
            .filter(|line| line.starts_with("typedef struct cytlus_tuple_"))
            .count(),
        1,
        "{c}"
    );
    tuple_c99_exits(&c, "unbound_module", 42);
}

#[test]
fn unbound_standalone_tuple_literal_cli_emits_executable_c() {
    let source = "fn main() -> i32 { (1u8, true); return 42; }";
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("tuple_unbound_cli.cyt");
    fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_cytlusc"))
        .arg(path)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    tuple_c99_exits(
        std::str::from_utf8(&output.stdout).unwrap(),
        "unbound_cli",
        42,
    );
}

#[test]
fn tuple_positions_read_bound_values_with_the_original_element_types() {
    for (stem, source) in [
        (
            "reading",
            "fn reading() -> (i32, bool) { return (42, true); } fn main() -> i32 { let p = reading(); if p.1 { return p.0; } return 0; }",
        ),
        (
            "heterogeneous",
            "fn main() -> i32 { let p = (10i32, true, 30u8); let first: i32 = p.0; let middle: bool = p.1; let last: u8 = p.2; if middle { return first + (last as i32) + 2; } return 0; }",
        ),
        (
            "two_digit_position",
            "fn main() -> i32 { let p = (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, (42, true)); let inner = p.10; if inner.1 { return inner.0; } return 0; }",
        ),
        (
            "snapshot",
            "fn update(x: &mut i32) -> i32 { x = 99; return 7; } fn main() -> i32 { let mut x = 42; let p = (x, update(&mut x), x, true, 9u8); let a: i32 = p.0; let b: i32 = p.1; let c: i32 = p.2; let d: bool = p.3; let e: u8 = p.4; if a == 42 && b == 7 && c == 99 && d && e == 9u8 && x == 99 { return 42; } return 1; }",
        ),
        (
            "compound",
            "struct Item { n: i32 } fn main() -> i32 { let p: (Item, [i32; 2], str, (i32, bool)) = (Item { n: 42 }, [42, 1], \"abc\", (42, true)); let item: Item = p.0; let row: [i32; 2] = p.1; let text: str = p.2; let inner: (i32, bool) = p.3; if item.n == 42 && row[0] == 42 && text.len == 3 && inner.0 == 42 && inner.1 && p.0.n == 42 && p.1[0] == 42 && p.2.len == 3 { return 42; } return 1; }",
        ),
    ] {
        for (profile_name, profile) in [
            ("hosted", TargetProfile::Hosted),
            ("freestanding", TargetProfile::Freestanding),
        ] {
            let c = cytlus::compile_with_profile(
                CompileInput {
                    source_name: "main.cyt",
                    source,
                },
                profile,
            )
            .unwrap();
            let c = format!(
                "#include <stdlib.h>\nvoid cytlus_trap_handler(void) {{ exit(101); }}\n{c}"
            );
            tuple_c99_exits(&c, &format!("positions_{stem}_{profile_name}"), 42);
            let mut sources = InMemoryModuleSource::new();
            sources.add_file("main.cyt", source);
            let c = compile_program("main.cyt", &sources, profile).unwrap();
            let c = format!(
                "#include <stdlib.h>\nvoid cytlus_trap_handler(void) {{ exit(101); }}\n{c}"
            );
            tuple_c99_exits(&c, &format!("positions_program_{stem}_{profile_name}"), 42);
        }
    }
}

#[test]
fn tuple_positions_diagnose_the_exact_index_without_integer_overflow() {
    for position in [
        "2",
        "18446744073709551615",
        "18446744073709551616",
        "999999999999999999999999999999999999999999999999999999",
    ] {
        let source = format!("fn main() -> i32 {{ let p = (42, true); return p.{position}; }}");
        rejected(&source, "tuple index out of range", position);
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "main.cyt",
            "import lib; fn main() -> i32 { return lib.run(); }",
        );
        let source = format!("pub fn run() -> i32 {{ let p = (42, true); return p.{position}; }}");
        sources.add_file("lib.cyt", &source);
        let failure = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap_err();
        assert!(
            failure.diagnostics.iter().any(|d| {
                let (file, span) = failure.sources.locate(d.span);
                file.display_path == "lib.cyt"
                    && d.message.contains("tuple index out of range")
                    && &file.source[span.start..span.end] == position
            }),
            "{:?}",
            failure.diagnostics
        );
    }
    rejected("fn main() -> i32 { let p = 42; return p.0; }", "tuple", "0");
    for position in ["0u8", "0x0", "-1", "1.0"] {
        let source = format!("fn main() {{ let p = (42, true); p.{position}; }}");
        assert!(
            compile(CompileInput {
                source_name: "main.cyt",
                source: &source
            })
            .is_err(),
            "{source}"
        );
    }
    for source in [
        "fn make() -> (i32, bool) { return (42, true); } fn main() { make().0; }",
        "fn main() { (42, true).0; }",
        "fn main() { let rows: [(i32, bool); 2] = [(42, true), (1, false)]; rows[0].0; }",
        "fn main() { let p = (42, true); p.0(); }",
    ] {
        assert!(
            compile(CompileInput {
                source_name: "main.cyt",
                source
            })
            .is_err(),
            "{source}"
        );
    }
}

#[test]
fn oversized_tuple_indices_preserve_other_lexical_diagnostics() {
    for (bad, message) in [
        ("@", "unknown character"),
        ("0x", "malformed numeric literal"),
        ("1e9999", "out of range"),
    ] {
        for source in [
            format!(
                "fn main() {{ let p = (42, true); p.999999999999999999999999999999999999; let bad = {bad}; }}"
            ),
            format!(
                "fn main() {{ let bad = {bad}; let p = (42, true); p.999999999999999999999999999999999999; }}"
            ),
        ] {
            rejected(&source, message, bad);
        }
    }
}

#[test]
fn oversized_indices_in_qualified_names_remain_syntax_errors() {
    for source in [
        "import lib; fn main() { lib.999999999999999999999999999999999999; }",
        "import lib; fn wrong(p: lib.999999999999999999999999999999999999) {}",
    ] {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("main.cyt", source);
        sources.add_file("lib.cyt", "pub fn ordinary() {}");
        let failure = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap_err();
        assert!(
            failure.diagnostics.iter().any(|d| {
                let (file, span) = failure.sources.locate(d.span);
                file.display_path == "main.cyt"
                    && d.message.contains("expected")
                    && &file.source[span.start..span.end] == "999999999999999999999999999999999999"
            }),
            "{source}: {:?}",
            failure.diagnostics
        );
    }
}

#[test]
fn tuple_positions_are_values_including_compound_projection_paths() {
    for (declarations, value, path, replacement, element_type) in [
        ("", "(42, true)", "p.0", "1", "i32"),
        (
            "struct Item { n: i32 }",
            "(Item { n: 42 }, true)",
            "p.0.n",
            "1",
            "i32",
        ),
        (
            "fn row() -> [i32; 2] { return [42, 1]; }",
            "(row(), true)",
            "p.0[0]",
            "1",
            "i32",
        ),
    ] {
        let source =
            format!("{declarations} fn main() {{ let mut p = {value}; {path} = {replacement}; }}");
        rejected(&source, "invalid left-hand side of assignment", path);
        for access in ["&", "&mut "] {
            let source = format!(
                "{declarations} fn take(x: {access}{element_type}) {{}} fn main() {{ let mut p = {value}; take({access}{path}); }}"
            );
            rejected(&source, "reference argument requires a place", "&");
        }
    }
    rejected(
        "fn main() { let mut p = ((42, true), false); p.0 = (1, false); }",
        "invalid left-hand side of assignment",
        "p.0",
    );
}

#[test]
fn tuple_position_rejections_emit_no_partial_c_on_the_cli() {
    for (index, source) in [
        "fn main() -> i32 { let p = (42, true); return p.2; }",
        "fn main() -> i32 { let p = (42, true); return p.99999999999999999999999999999999999999999999999999999; }",
        "fn main() { let mut p = (42, true); p.0 = 1; }",
        "fn take(x: &i32) {} fn main() { let p = (42, true); take(&p.0); }",
        "fn main() -> i32 { let p = 42; return p.0; }",
    ].iter().enumerate() {
        let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("tuple_position_rejected_{index}.cyt"));
        fs::write(&path, source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_cytlusc")).arg(path).output().unwrap();
        assert_eq!(output.status.code(), Some(1), "{source}: {output:?}");
        assert!(output.stdout.is_empty(), "{source}: emitted partial C");
        assert!(String::from_utf8_lossy(&output.stderr).contains("error:"), "{source}: {output:?}");
    }
}

#[test]
fn tuple_positions_preserve_decimal_named_members_ranges_and_modules() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", "import lib; struct Item { n: i32 } fn main() -> i32 { let p = lib.reading(); let item = Item { n: p.000 }; let decimal: f64 = 1.25; let mut n = 0; for i in 0..2 { n = n + 1; } if p.1 && decimal == 1.25 { return item.n + n; } return 1; }");
    sources.add_file(
        "lib.cyt",
        "pub fn reading() -> (i32, bool) { return (40, true); }",
    );
    let c = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap();
    tuple_c99_exits(&c, "positions_syntax", 42);
}

#[test]
fn bound_tuple_positions_on_the_cli_emit_executable_c() {
    let source = "fn reading() -> (i32, bool) { return (42, true); } fn main() -> i32 { let p = reading(); if p.1 { return p.0; } return 0; }";
    let path =
        std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("tuple_positions_cli.cyt");
    fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_cytlusc"))
        .arg(path)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    tuple_c99_exits(
        std::str::from_utf8(&output.stdout).unwrap(),
        "positions_cli",
        42,
    );
}

#[test]
fn chain_positions_match_intermediate_bindings_and_fixed_values() {
    let source = r#"
fn read(p: ((i32, bool), ((u8, str), i32))) -> i32 {
    let first = p.0;
    let second = p.1;
    let inner = second.0;
    let selected: (u8, str) = p.1.0;
    let n: i32 = p.0.0;
    let ok: bool = p.0.1;
    let small: u8 = p.1.0.0;
    let text: str = p.1.0.1;
    if n != first.0 || ok != first.1 || small != inner.0 || text.len != inner.1.len || selected.0 != inner.0 {
        return 0;
    }
    if ok { return n + (small as i32) + (text.len as i32) + p.1.1; }
    return p.1.1;
}
fn main() -> i32 {
    if read(((30, true), ((7u8, "abc"), 2))) != 42 { return 1; }
    if read(((9, false), ((2u8, "q"), 17))) != 17 { return 2; }
    return 42;
}
"#;
    tuple_c99_exits(&accepted(source), "chain_values", 42);
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "main.cyt",
        "import lib; fn main() -> i32 { return lib.run(); }",
    );
    sources.add_file("lib.cyt", source.replace("fn main()", "pub fn run()"));
    let c = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap();
    tuple_c99_exits(&c, "chain_module_values", 42);
}

#[test]
fn chain_positions_preserve_digits_comments_ranges_and_postfix_access() {
    for (stem, source) in [
        (
            "digits",
            r#"fn main() -> i32 {
    let p = (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, (42, true)));
    let n: i32 = p . /* 位置 */ 010 . // 次の段
        0010 . 00;
    if p.10.10.1 && ((p.10).10).0 == n { return n; }
    return 1;
}"#,
        ),
        (
            "postfix",
            r#"struct Item { n: i32 }
fn make() -> ((Item, [i32; 2]), (str, (i32, i32))) {
    return ((Item { n: 29 }, [4, 9]), ("abc", (1, 3)));
}
fn main() -> i32 {
    let p = make();
    let decimal: f64 = 1.25;
    let mut sum = 0;
    for i in p.1.1.0..=p.1.1.1 { sum = sum + i; }
    for i in 0..2 { sum = sum + 1; }
    if decimal == 1.25 { return p.0.0.n + p.0.1[0] + (p.1.0.len as i32) + sum - 2; }
    return 1;
}"#,
        ),
    ] {
        tuple_c99_exits(&accepted(source), &format!("chain_{stem}"), 42);
    }
}

#[test]
fn chain_positions_diagnose_the_first_failing_number_and_span() {
    for (path, offset, number, message) in [
        ("p.2.0", 2, "2", "tuple index out of range"),
        ("p.0.2.0", 4, "2", "tuple index out of range"),
        ("p.0.0.0", 6, "0", "requires a tuple"),
        ("p.0.1.0", 6, "0", "requires a tuple"),
        (
            "p.999999999999999999999999999999999999.0",
            2,
            "999999999999999999999999999999999999",
            "tuple index out of range",
        ),
        (
            "p.0.999999999999999999999999999999999999.0",
            4,
            "999999999999999999999999999999999999",
            "tuple index out of range",
        ),
    ] {
        let source = format!("pub fn run() {{ let p = ((42, true), 7); {path}; }}");
        let start = source.find(path).unwrap() + offset;
        let failure = compile(CompileInput {
            source_name: "main.cyt",
            source: &source,
        })
        .unwrap_err();
        let first = &failure.diagnostics[0];
        assert!(first.message.contains(message), "{path}: {first:?}");
        assert_eq!(first.span.start, start, "{path}: {first:?}");
        assert_eq!(&source[first.span.start..first.span.end], number);

        let mut sources = InMemoryModuleSource::new();
        sources.add_file("main.cyt", "import lib; fn main() { lib.run(); }");
        sources.add_file("lib.cyt", &source);
        let failure = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap_err();
        let first = &failure.diagnostics[0];
        let (file, span) = failure.sources.locate(first.span);
        assert_eq!(file.display_path, "lib.cyt");
        assert!(first.message.contains(message), "{path}: {first:?}");
        assert_eq!(span.start, start, "{path}: {first:?}");
        assert_eq!(&file.source[span.start..span.end], number);
    }
}

#[test]
fn chain_positions_reject_unbound_roots_and_places_without_cli_output() {
    for (index, (source, message, site)) in [
        (
            "fn make() -> ((i32, bool), i32) { return ((42, true), 7); } fn main() { make().0.0; }",
            "requires a bound variable",
            "make()",
        ),
        (
            "fn main() { ((42, true), 7).0.0; }",
            "requires a bound variable",
            "((42, true), 7)",
        ),
        (
            "fn main() { let rows: [((i32, bool), i32); 2] = [((42, true), 7), ((1, false), 9)]; rows[0].0.0; }",
            "requires a bound variable",
            "rows[0]",
        ),
        (
            "struct Item { n: i32 } fn main() { let item = Item { n: 42 }; item.n.0.0; }",
            "requires a tuple",
            "0",
        ),
        (
            "fn main() { let mut p = ((42, true), 7); p.0.0 = 1; }",
            "invalid left-hand side of assignment",
            "p.0.0",
        ),
        (
            "fn take(x: &i32) {} fn main() { let p = ((42, true), 7); take(&p.0.0); }",
            "reference argument requires a place",
            "&",
        ),
        (
            "fn take(x: &mut i32) {} fn main() { let mut p = ((42, true), 7); take(&mut p.0.0); }",
            "reference argument requires a place",
            "&",
        ),
        (
            "fn main() { let p = ((42, true), 7); p.2.0; }",
            "tuple index out of range",
            "2",
        ),
        (
            "fn main() { let p = ((42, true), 7); p.0.2; }",
            "tuple index out of range",
            "2",
        ),
        (
            "fn main() { let p = ((42, true), 7); p.0.0.0; }",
            "requires a tuple",
            "0",
        ),
        (
            "fn main() { let p = ((42, true), 7); p.0.999999999999999999999999999999999999; }",
            "tuple index out of range",
            "999999999999999999999999999999999999",
        ),
    ]
    .iter()
    .enumerate()
    {
        rejected(source, message, site);
        let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("tuple_chain_rejected_{index}.cyt"));
        fs::write(&path, source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_cytlusc"))
            .arg(path)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{source}: {output:?}");
        assert!(output.stdout.is_empty(), "{source}: emitted partial C");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("error:"),
            "{source}: {output:?}"
        );
    }
}

#[test]
fn chain_positions_on_the_cli_emit_executable_c() {
    let source =
        "fn main() -> i32 { let p = ((42, true), 7); if p.0.1 { return p.0.0; } return 0; }";
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("tuple_chain_cli.cyt");
    fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_cytlusc"))
        .arg(path)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    tuple_c99_exits(
        std::str::from_utf8(&output.stdout).unwrap(),
        "chain_cli",
        42,
    );
}
