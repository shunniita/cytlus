use cytlus::diagnostic::{Diagnostic, Span};
use cytlus::modules::InMemoryModuleSource;
use cytlus::{CompileInput, TargetProfile, compile_program, compile_with_profile};

const INVALID_HEADER: &str =
    "type impl requires a non-generic struct or enum declared in the same module";
const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];
const INTRODUCTION: &str = include_str!("method_syntax/matrix/introduction.cyt");

fn accepted(source: &str, profile: TargetProfile) -> String {
    let mut modules = InMemoryModuleSource::new();
    modules.add_file("main.cyt", source);
    compile_program("main.cyt", &modules, profile)
        .unwrap_or_else(|failure| panic!("{source}\n{failure:?}"))
}

fn run_c(c: &str, exit: i32, stdout: &str) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("method_syntax_e2e");
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join(format!("test_{id}.c"));
    let handler = include_str!("traits/matrix/handler.c");
    std::fs::write(
        &source,
        format!(
            "{c}\n{handler}\n#include <stdio.h>\n#include <stdint.h>\nvoid emit(int32_t code) {{ (void)putchar(code); }}\n"
        ),
    )
    .unwrap();
    for compiler in ["gcc", "clang"] {
        let exe = dir.join(format!("test_{id}_{compiler}.exe"));
        let build = std::process::Command::new(compiler)
            .args([
                "-std=c99",
                "-pedantic-errors",
                "-Werror=implicit-function-declaration",
                "-Werror=unused-function",
                "-Werror=parentheses",
                "-Werror=unused-label",
                "-Wall",
                "-Wextra",
                "-Werror",
            ])
            .arg(&source)
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        assert!(
            build.status.success() && build.stderr.is_empty(),
            "{compiler} {}:\n{}\n{c}",
            build.status,
            String::from_utf8_lossy(&build.stderr),
        );
        let run = std::process::Command::new(&exe).output().unwrap();
        assert_eq!(
            (run.status.code(), run.stdout.as_slice()),
            (Some(exit), stdout.as_bytes()),
            "{compiler} ({source:?}): {}",
            String::from_utf8_lossy(&run.stderr),
        );
    }
}

fn failures(source: &str, profile: TargetProfile) -> [Vec<Diagnostic>; 2] {
    let mut modules = InMemoryModuleSource::new();
    modules.add_file("main.cyt", source);
    [
        compile_with_profile(
            CompileInput {
                source_name: "main.cyt",
                source,
            },
            profile,
        )
        .unwrap_err()
        .diagnostics,
        compile_program("main.cyt", &modules, profile)
            .unwrap_err()
            .diagnostics,
    ]
}

fn assert_diagnostic(source: &str, diagnostics: &[Diagnostic], message: &str, marker: &str) {
    let [diagnostic] = diagnostics else {
        panic!("{source}: {diagnostics:?}");
    };
    assert_eq!(diagnostic.message, message, "{source}");
    assert_eq!(
        &source[diagnostic.span.start..diagnostic.span.end],
        marker,
        "{source}"
    );
}

#[test]
fn valid_uncalled_type_functions_are_not_emitted() {
    for profile in PROFILES {
        for source in [
            "struct S {} impl S {}",
            "struct S {} impl S { fn absent() {} }",
            "struct S {} impl S { fn wrong(x: &mut i32) {} }",
            "pub struct S {} enum E { V }
             impl S {
                 pub fn value(x: Self) -> Self { return x; }
                 fn share(x: &S) {}
                 fn mutate(x: &mut Self) {}
                 fn main(x: S) -> bool { return true; }
             }
             impl E { fn value(x: E) {} }
             fn value() {} fn call() { value(); }",
            "struct Box<T> { value: T } struct S {} impl S { fn f(x: Self) {} }",
            "struct S {} impl S { fn f(x: Self) {} } fn generic<T>(x: T) {}",
        ] {
            let c = accepted(source, profile);
            assert!(!c.contains("cytlus_impl_fn_"), "{c}");
        }
    }
}

const SCORE: &str = "
    trait Score { fn score(value: &Self, factor: i32) -> i32; fn step(value: Self) -> Self; }
    impl Score for i32 {
        fn score(value: &Self, factor: i32) -> i32 { return value * factor; }
        fn step(value: Self) -> Self { return value; }
    }";

#[test]
fn methods_execute_through_both_compiler_entry_points() {
    for body in [
        "fn main() -> i32 { let n = 21.step().step(); return n.score(2); }",
        "fn main() -> i32 { let n = 8; return n.score(2) + n.score(3) + 2; }",
        "fn main() -> i32 {
            let literal = fn(n: i32) -> i32 { return n.score(2); };
            return literal(21);
        }",
        "fn f<T: Score>(n: &T) -> i32 { return n.score(2); }
         fn main() -> i32 { let n = 21; return f::<i32>(&n); }",
    ] {
        let source = format!("{SCORE}{body}");
        for profile in PROFILES {
            let c = compile_with_profile(
                CompileInput {
                    source_name: "main.cyt",
                    source: &source,
                },
                profile,
            )
            .unwrap();
            assert_eq!(c, accepted(&source, profile));
            run_c(&c, 42, "");
        }
    }
}

#[test]
fn methods_pass_values_reborrow_and_keep_generic_selection() {
    for source in [
        INTRODUCTION,
        include_str!("method_syntax/matrix/type_impl.cyt"),
        include_str!("method_syntax/matrix/reborrow.cyt"),
        include_str!("method_syntax/matrix/generic_selection.cyt"),
        include_str!("method_syntax/matrix/deferred_index.cyt"),
    ] {
        for profile in PROFILES {
            run_c(&accepted(source, profile), 42, "");
        }
    }
}

#[test]
fn module_methods_have_unique_c_names_and_only_reachable_definitions() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "main.cyt",
        include_str!("method_syntax/matrix/module_names/main.cyt"),
    );
    sources.add_file(
        "east.cyt",
        include_str!("method_syntax/matrix/module_names/east.cyt"),
    );
    sources.add_file(
        "west.cyt",
        include_str!("method_syntax/matrix/module_names/west.cyt"),
    );
    for profile in PROFILES {
        let c = compile_program("main.cyt", &sources, profile).unwrap();
        let definitions: Vec<_> = c
            .lines()
            .filter(|line| line.starts_with("static ") && line.ends_with(" {"))
            .filter(|line| line.contains("cytlus_impl_fn_"))
            .collect();
        assert_eq!(definitions.len(), 2, "{c}");
        assert_ne!(
            definitions[0].split('(').next(),
            definitions[1].split('(').next()
        );
        assert!(c.contains("value(void) {"), "{c}");
        run_c(&c, 42, "");
    }
}

const TRACE: &str = r#"
    extern "C" fn emit(code: i32);
    fn trace(code: i32, value: i32) -> i32 { emit(code); return value; }
"#;

#[test]
fn branch_and_binding_operands_evaluate_in_order_without_propagation() {
    let source = format!(
        "{TRACE}
        struct Point {{ x: i32 }}
        impl Point {{
            fn sum(p: Self, a: i32, b: i32) -> i32 {{ return p.x + a + b; }}
        }}
        fn make() -> Point {{ return Point {{ x: trace(65, 5) }}; }}
        fn main() -> i32 {{
            let from_branch = make().sum(
                if trace(66, 1) == 1 {{ trace(67, 11) }} else {{ trace(88, 0) }},
                trace(68, 5)
            );
            let from_binding = if true {{
                (let x = trace(69, 5) in Point {{ x: x }}).sum(trace(70, 11), trace(71, 5))
            }} else {{ 0 }};
            return from_branch + from_binding;
        }}"
    );
    for profile in PROFILES {
        run_c(&accepted(&source, profile), 42, "ABCDEFG");
    }
}

const INDEXED_METHODS: &str = "
    struct Point { x: i32 }
    struct Row { points: [Point; 2] }
    impl Point {
        fn read(p: &Self) -> i32 { emit(p.x); return 42; }
        fn write(p: &mut Self) -> i32 { p.x += 1; emit(p.x); return 42; }
        fn sum(p: &Self, a: i32, b: i32) -> i32 { emit(p.x); return a + b; }
        fn update(p: &mut Self, a: i32, b: i32) -> i32 { p.x += 1; emit(p.x); return a + b; }
    }";

#[test]
fn indexed_receivers_evaluate_once_before_arguments() {
    for (method, args, marks) in [
        ("read", "", "IJA"),
        ("write", "", "IJB"),
        ("sum", "trace(67, 20), trace(68, 22)", "IJCDA"),
        ("update", "trace(67, 20), trace(68, 22)", "IJCDB"),
    ] {
        for index in ["trace(74, 1)", "optional_index(74, 1)?"] {
            let source = format!(
                "import std; {TRACE} {INDEXED_METHODS}
                fn optional_index(code: i32, value: i32) -> std.Option<i32> {{
                    return std.Option::<i32>::Some(trace(code, value));
                }}
                fn work() -> std.Option<i32> {{
                    let mut rows: [Row; 1] = [Row {{ points: [Point {{ x: 88 }}, Point {{ x: 65 }}] }}];
                    let result = rows[trace(73, 0)].points[{index}].{method}({args});
                    return std.Option::<i32>::Some(result);
                }}
                fn main() -> i32 {{
                    return match (work()) {{ std.Option::Some(n) => n, std.Option::None() => 0 }};
                }}"
            );
            for profile in PROFILES {
                run_c(&accepted(&source, profile), 42, marks);
            }
        }
    }
}

#[test]
fn bounds_failure_precedes_argument_side_effects() {
    for index in ["trace(73, 2)", "optional_index()?"] {
        let source = format!(
            "import std; {TRACE} {INDEXED_METHODS}
            fn optional_index() -> std.Option<i32> {{
                return std.Option::<i32>::Some(trace(73, 2));
            }}
            fn work() -> std.Option<i32> {{
                let rows: [Row; 1] = [Row {{ points: [Point {{ x: 88 }}, Point {{ x: 65 }}] }}];
                let result = rows[{index}].points[trace(74, 0)].sum(trace(67, 20), trace(68, 22));
                return std.Option::<i32>::Some(result);
            }}
            fn main() -> i32 {{ work(); return 0; }}"
        );
        run_c(&accepted(&source, TargetProfile::Freestanding), 43, "I");
    }
}

#[test]
fn index_propagation_skips_arguments_and_runs_deferred_method_on_current_place() {
    let source = format!(
        "import std; {TRACE} {INDEXED_METHODS}
        fn missing_index() -> std.Option<i32> {{
            emit(73);
            return std.Option::<i32>::None();
        }}
        fn work() -> std.Option<i32> {{
            let mut cleanup: [Point; 2] = [Point {{ x: 88 }}, Point {{ x: 64 }}];
            let mut active = 0;
            let mut amount = 88;
            defer cleanup[trace(68, active)].update(trace(amount, 20), trace(70, 22));
            active = 1;
            amount = 69;
            cleanup[1].x = 65;
            let points: [Point; 1] = [Point {{ x: 88 }}];
            let value = points[missing_index()?].sum(trace(88, 20), trace(88, 22));
            return std.Option::<i32>::Some(value);
        }}
        fn main() -> i32 {{
            return match (work()) {{ std.Option::None() => 42, std.Option::Some(n) => n }};
        }}"
    );
    for profile in PROFILES {
        run_c(&accepted(&source, profile), 42, "IDEFB");
    }
}

#[test]
fn index_propagation_keeps_temps_for_later_method_calls() {
    assert_index_propagation_keeps_temps("xs[index()?].inc()", "xs[i].inc()");
}

#[test]
fn index_propagation_keeps_temps_for_later_explicit_reference_arguments() {
    assert_index_propagation_keeps_temps("inc(&mut xs[index()?])", "inc(&mut xs[i])");
}

fn assert_index_propagation_keeps_temps(first: &str, second: &str) {
    let source = format!(
        "import std;
            struct Cell {{ n: i32 }}
            impl Cell {{ fn inc(c: &mut Self) {{ c.n += 1; }} }}
            fn inc(c: &mut Cell) {{ c.n += 1; }}
            fn index() -> std.Option<i32> {{ return std.Option::<i32>::Some(0); }}
            fn run(xs: &mut [Cell; 1], i: i32) -> std.Option<i32> {{
                {first};
                {second};
                return std.Option::<i32>::Some(xs[0].n);
            }}
            fn main() -> i32 {{
                let mut xs: [Cell; 1] = [Cell {{ n: 0 }}];
                return match (run(&mut xs, 0)) {{
                    std.Option::Some(n) => n,
                    std.Option::None() => 0
                }};
            }}"
    );
    for profile in PROFILES {
        run_c(&accepted(&source, profile), 2, "");
    }
}

#[test]
fn type_functions_reject_reserved_declaration_names() {
    let source = "struct S {}
        impl S { fn wrapping_add(s: Self) -> i32 { return 7; } }
        fn main() -> i32 { let s = S {}; return s.wrapping_add(); }";
    for diagnostics in failures(source, TargetProfile::Hosted) {
        assert_diagnostic(
            source,
            &diagnostics,
            "`wrapping_add` is reserved for an explicit overflow operation and cannot be used as a function name",
            "wrapping_add",
        );
        assert_eq!(
            diagnostics[0].span.start,
            source.find("wrapping_add").unwrap()
        );
    }
}

#[test]
fn trait_signatures_and_impl_functions_reject_reserved_declaration_names() {
    let overflow = "is reserved for an explicit overflow operation";
    for (name, reason) in [
        ("checked_add", overflow),
        ("saturating_add", overflow),
        ("int", "is a C keyword"),
    ] {
        let source = format!(
            "struct S {{}}
            trait T {{ fn {name}(value: Self); }}
            impl T for S {{ fn {name}(value: Self) {{}} }}"
        );
        let message = format!("`{name}` {reason} and cannot be used as a function name");
        for diagnostics in failures(&source, TargetProfile::Hosted) {
            assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
            for (start, _) in source.match_indices(name) {
                let span = Span::new(start, start + name.len());
                assert!(
                    diagnostics
                        .iter()
                        .any(|d| d.span == span && d.message == message),
                    "{span:?}: {diagnostics:?}"
                );
            }
        }
    }
}

#[test]
fn invalid_method_arguments_bodies_and_entry_keep_their_diagnostics() {
    for (body, message, marker) in [
        (
            "fn f(n: i32) -> i32 { return n.score(true); }",
            "expected `i32`, found `bool`",
            "true",
        ),
        (
            "fn f(n: i32) -> i32 { return n.score(2); } fn unused<T>(x: T) { missing; }",
            "undefined variable `missing`",
            "missing",
        ),
        (
            "fn main(n: i32) -> i32 { return n.score(2); }",
            "hosted entry function main must have no parameters",
            "n: i32",
        ),
    ] {
        let source = format!("{SCORE}{body}");
        for diagnostics in failures(&source, TargetProfile::Hosted) {
            assert_diagnostic(&source, &diagnostics, message, marker);
        }
    }
}

#[test]
fn declaration_body_and_entry_errors_keep_their_diagnostics() {
    for (source, message, marker) in [
        (
            "struct S {} impl S { fn unused(x: S) { missing; } }",
            "undefined variable `missing`",
            "missing",
        ),
        (
            "struct S {} impl S { fn hidden(x: Self) {} } fn f(x: S) { hidden(x); }",
            "undefined function `hidden`",
            "hidden",
        ),
        (
            "struct S {} impl S {} fn main(value: i32) {}",
            "hosted entry function main must have no parameters",
            "value: i32",
        ),
        (
            "struct Box<T> {} impl Box<i32> {}",
            INVALID_HEADER,
            "Box<i32>",
        ),
    ] {
        for diagnostics in failures(source, TargetProfile::Hosted) {
            assert_diagnostic(source, &diagnostics, message, marker);
        }
    }
}

#[test]
fn root_type_function_public_signatures_check_receiver_parameters_and_return_type() {
    for prefix in ["", "struct Box<T> {} ", "fn unused<T>(x: T) {} "] {
        for (declarations, member, marker) in [
            ("struct Secret {}", "f(receiver: &Self) {}", "&Self"),
            (
                "pub struct Point {} struct Secret {}",
                "f(p: Self, secret: Secret) {}",
                "Secret",
            ),
            (
                "pub struct Point {} struct Secret {}",
                "f(p: Self) -> Secret { return Secret {}; }",
                "Secret",
            ),
        ] {
            let target = if declarations.starts_with("pub") {
                "Point"
            } else {
                "Secret"
            };
            let source = format!("{prefix}{declarations} impl {target} {{ pub fn {member} }}");
            for diagnostics in failures(&source, TargetProfile::Hosted) {
                assert_diagnostic(
                    &source,
                    &diagnostics,
                    "struct `Secret` is not public and cannot be used in a public declaration",
                    marker,
                );
            }
        }
    }
}

#[test]
fn loaded_type_impls_reject_foreign_targets_and_private_public_signature_types() {
    let mut modules = InMemoryModuleSource::new();
    let root = "import support; impl support.Point {}";
    modules.add_file("main.cyt", root);
    modules.add_file("support.cyt", "pub struct Point {}");
    let diagnostics = compile_program("main.cyt", &modules, TargetProfile::Hosted)
        .unwrap_err()
        .diagnostics;
    assert_diagnostic(root, &diagnostics, INVALID_HEADER, "support.Point");

    let root = "import support;";
    let support = "enum Secret { Item } impl Secret { pub fn open(s: &mut Self) {} }";
    modules.add_file("main.cyt", root);
    modules.add_file("support.cyt", support);
    let failure = compile_program("main.cyt", &modules, TargetProfile::Hosted).unwrap_err();
    let [diagnostic] = failure.diagnostics.as_slice() else {
        panic!("{:?}", failure.diagnostics);
    };
    let (file, span) = failure.sources.locate(diagnostic.span);
    assert_eq!(file.display_path, "support.cyt");
    assert_eq!(&support[span.start..span.end], "&mut Self");
    assert_eq!(
        diagnostic.message,
        "enum `Secret` is not public and cannot be used in a public declaration"
    );
}

#[test]
fn erroneous_generic_signatures_still_reserve_type_function_names() {
    let source = "struct Box<T> {} struct S {}
                  impl S { fn f(x: Missing) {} fn f(x: Self) {} }
                  impl S { fn f(x: Self) {} }";
    let names: Vec<_> = source
        .match_indices("f(")
        .map(|(start, _)| Span::new(start, start + 1))
        .collect();
    for diagnostics in failures(source, TargetProfile::Hosted) {
        assert_eq!(diagnostics.len(), 3, "{diagnostics:?}");
        assert_eq!(diagnostics[0].message, "undefined type name `Missing`");
        for (diagnostic, name) in diagnostics[1..].iter().zip(&names[1..]) {
            assert_eq!(diagnostic.message, "duplicate type function `f`");
            assert_eq!(diagnostic.span, *name);
        }
    }
}
