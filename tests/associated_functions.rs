use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use cytlus::diagnostic::{Diagnostic, Span, render};
use cytlus::modules::{InMemoryModuleSource, load_program};
use cytlus::validated::validate_program;
use cytlus::{CompileInput, TargetProfile, compile_program, compile_with_profile};

const SELF: &str = "`Self` can only be used as a type here";
const LET: &str = "expected a variable name after `let`, found `=`";
const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];

fn at(source: &str, marker: &str, message: &str) -> Diagnostic {
    let start = source.find(marker).unwrap();
    Diagnostic::new(message, Span::new(start, start + marker.len()))
}

fn case_directory(case: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("associated_functions")
        .join(case)
}

fn compile_cli(case: &str, source: &str, support: Option<&str>, profile: TargetProfile) -> Output {
    let dir = case_directory(case);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.cyt"), source).unwrap();
    if let Some(support) = support {
        fs::write(dir.join("support.cyt"), support).unwrap();
    }
    let mut cli = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
    cli.current_dir(&dir);
    if profile == TargetProfile::Freestanding {
        cli.arg("--freestanding");
    }
    cli.arg("main.cyt").output().unwrap()
}

fn modules(source: &str, support: Option<&str>) -> InMemoryModuleSource {
    let mut modules = InMemoryModuleSource::new();
    modules.add_file("main.cyt", source);
    if let Some(support) = support {
        modules.add_file("support.cyt", support);
    }
    modules
}

fn accepts(case: &str, source: &str, support: Option<&str>, profile: TargetProfile) -> String {
    let cli = compile_cli(case, source, support, profile);
    assert_eq!(cli.status.code(), Some(0), "{case}: {cli:?}");
    assert!(cli.stderr.is_empty(), "{case}: {cli:?}");
    let c = compile_program("main.cyt", &modules(source, support), profile).unwrap();
    assert!(!c.is_empty(), "{case}");
    assert_eq!(cli.stdout, format!("{c}\n").as_bytes(), "{case}");
    if support.is_none() {
        let single = compile_with_profile(
            CompileInput {
                source_name: "main.cyt",
                source,
            },
            profile,
        )
        .unwrap();
        assert_eq!(single, c, "{case}");
    }
    c
}

fn run_c(case: &str, c: &str, exit: i32, stdout: &str) {
    let dir = case_directory(case);
    let source = dir.join("generated.c");
    fs::write(
        &source,
        format!(
            "{c}\n{}\n#include <stdio.h>\nvoid emit(int32_t code) {{ (void)putchar(code); }}\nint32_t terminate(int32_t status) {{ exit(status); }}\n",
            include_str!("traits/matrix/handler.c"),
        ),
    )
    .unwrap();
    for compiler in ["gcc", "clang"] {
        let exe = dir.join(format!("{compiler}.exe"));
        let build = Command::new(compiler)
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
            "{case} with {compiler}: {build:?}\n{c}"
        );
        let run = Command::new(exe).output().unwrap();
        assert_eq!(
            (run.status.code(), run.stdout.as_slice()),
            (Some(exit), stdout.as_bytes()),
            "{case} with {compiler}: {run:?}"
        );
    }
}

fn rejects(
    case: &str,
    source: &str,
    support: Option<&str>,
    expected: &[(&str, Diagnostic)],
    profile: TargetProfile,
) {
    let output = compile_cli(case, source, support, profile);
    assert_eq!(output.status.code(), Some(1), "{case}: {output:?}");
    assert!(output.stdout.is_empty(), "{case}");
    let stderr: String = expected
        .iter()
        .map(|(file, diagnostic)| {
            let text = if *file == "main.cyt" {
                source
            } else {
                support.unwrap()
            };
            format!("{}\n\n", render(diagnostic, text, file))
        })
        .collect();
    assert_eq!(String::from_utf8(output.stderr).unwrap(), stderr, "{case}");

    if support.is_some() {
        let failure = compile_program("main.cyt", &modules(source, support), profile).unwrap_err();
        let actual: Vec<_> = failure
            .diagnostics
            .iter()
            .map(|diagnostic| {
                let (file, span) = failure.sources.locate(diagnostic.span);
                (
                    file.display_path.as_str(),
                    Diagnostic::new(&diagnostic.message, span),
                )
            })
            .collect();
        assert_eq!(actual, expected, "{case}");
    } else {
        let failure = compile_with_profile(
            CompileInput {
                source_name: "main.cyt",
                source,
            },
            profile,
        )
        .unwrap_err();
        assert_eq!(failure.source_name, "main.cyt");
        assert_eq!(
            failure
                .diagnostics
                .iter()
                .map(|d| ("main.cyt", d.clone()))
                .collect::<Vec<_>>(),
            expected,
            "{case}"
        );
    }
}

fn rejects_in_both_profiles(case: &str, source: &str, diagnostics: &[Diagnostic]) {
    let expected: Vec<_> = diagnostics
        .iter()
        .map(|diagnostic| ("main.cyt", diagnostic.clone()))
        .collect();
    for profile in PROFILES {
        rejects(case, source, None, &expected, profile);
    }
}

#[test]
fn public_loader_and_validator_accept_associated_paths() {
    let source = "
        struct P {}
        impl P {
            fn value(p: Self) -> i32 { return 42; }
            fn read(p: Self) -> i32 { return Self::value(p); }
        }
        fn main() -> i32 { return P::read(P {}); }
    ";
    let loaded = load_program("main.cyt", &modules(source, None)).expect("load associated paths");
    validate_program(&loaded.program).expect("resolve associated paths");
}

#[test]
fn invalid_impl_prefixes_preserve_self_diagnostics() {
    for (case, prefix, marker, message) in [
        (
            "pub_impl",
            "pub",
            "pub",
            "`pub` is not allowed before `impl`",
        ),
        (
            "attributed_impl",
            "#[repr(C)]",
            "#",
            "attributes are not allowed on trait or impl declarations",
        ),
    ] {
        let source = format!("struct P {{}} {prefix} impl P {{ fn f(p: Self) {{ Self::f(p); }} }}");
        let self_site = source.find("Self::").unwrap();
        let expected = [
            at(&source, marker, message),
            Diagnostic::new(SELF, Span::new(self_site, self_site + "Self".len())),
        ];
        rejects_in_both_profiles(case, &source, &expected);
        let failure = load_program("main.cyt", &modules(&source, None)).unwrap_err();
        assert_eq!(failure.diagnostics, expected, "{case}");
    }
}

#[test]
fn self_path_recovery_preserves_unrelated_parse_and_import_diagnostics() {
    let missing = concat!(
        "import missing;\n",
        "struct P {} impl P { fn f(p: Self) {} }\n",
        "trait Mark { fn mark(p: Self); }\n",
        "impl Mark for missing.P { fn mark(p: Self) { Self::f(p); let = ; } }",
    );
    let self_site = missing.find("Self::f").unwrap();
    rejects_in_both_profiles(
        "missing_import",
        missing,
        &[
            at(
                missing,
                "missing",
                "module file `missing.cyt` was not found",
            ),
            Diagnostic::new(SELF, Span::new(self_site, self_site + "Self".len())),
            at(missing, "=", LET),
        ],
    );
    let broken_body = include_str!("associated_functions/compat/exceptions/self_recovery.cyt");
    rejects_in_both_profiles("broken_body", broken_body, &[at(broken_body, "=", LET)]);
    let broken_header =
        "struct P {} impl P {\n    fn f(p: Self) -> {}\n    fn g(p: Self) { Self::f(p); }\n}";
    let brace = broken_header.find("-> {").unwrap() + "-> ".len();
    let self_site = broken_header.find("Self::f").unwrap();
    rejects_in_both_profiles(
        "broken_header",
        broken_header,
        &[
            Diagnostic::new(
                "expected a return type after `->`, found `{`",
                Span::new(brace, brace + 1),
            ),
            Diagnostic::new(SELF, Span::new(self_site, self_site + "Self".len())),
        ],
    );
}

#[test]
fn self_path_uses_the_successfully_imported_type() {
    let root = concat!(
        "import support;\n",
        "trait Mark { fn mark(p: Self); }\n",
        "impl Mark for support.Point { fn mark(p: Self) { Self::read(p); } }\n",
        "fn main() { Mark::<support.Point>::mark(support.Point {}); }",
    );
    let support = "pub struct Point {} impl Point { pub fn read(p: Self) {} }";
    for profile in PROFILES {
        let c = accepts("imported_self", root, Some(support), profile);
        assert_eq!(
            c.lines()
                .filter(
                    |line| line.starts_with("static void cytlus_impl_fn_") && line.ends_with(" {")
                )
                .count(),
            2,
            "{c}"
        );
    }
}

#[test]
fn rejected_type_names_and_legacy_constructors_keep_their_diagnostics() {
    let rejected = include_str!("associated_functions/compat/legacy/rejected_type.cyt");
    for (case, suffix) in [
        ("rejected_type", ""),
        ("rejected_type_generic", "fn unused<T>() {}"),
    ] {
        let source = format!("{rejected}\n{suffix}");
        let name = source.find("P {}").unwrap();
        rejects_in_both_profiles(
            case,
            &source,
            &[Diagnostic::new(
                "struct name `P` conflicts with constant name `P`",
                Span::new(name, name + 1),
            )],
        );
    }
    let constructor = "enum E { V(i32) } fn main() { E::V(); missing; }";
    let variant = constructor.find("E::V(").unwrap() + "E::".len();
    rejects_in_both_profiles(
        "legacy_constructor",
        constructor,
        &[
            Diagnostic::new(
                "`E::V` takes 1 argument(s) but 0 were supplied",
                Span::new(variant, variant + 1),
            ),
            at(constructor, "missing", "undefined variable `missing`"),
        ],
    );
}

#[test]
fn uncalled_declarations_and_uninstantiated_paths_emit_no_type_functions() {
    let declarations = include_str!("associated_functions/compat/exceptions/declaration.cyt");
    let uninstantiated = concat!(
        "struct Point {} impl Point { fn read(p: Self) -> i32 { return 42; } }\n",
        "fn unused<T>(p: Point) -> i32 {\n",
        "    let read = fn() -> i32 { return Point::read(Point {}); };\n",
        "    return Point::read(p);\n",
        "}\n",
        "fn main() -> i32 { return 0; }",
    );
    for profile in PROFILES {
        for (case, source) in [
            ("unused_declarations", declarations),
            ("uninstantiated_paths", uninstantiated),
        ] {
            let c = accepts(case, source, None, profile);
            assert!(!c.contains("cytlus_impl_fn_"), "{c}");
        }
    }
}

#[test]
fn forward_type_function_paths_are_emitted() {
    let before_declaration =
        "#[export] fn call() { Point::open(); } struct Point {} impl Point { fn open() {} }";
    for profile in PROFILES {
        let c = accepts("call_before_declaration", before_declaration, None, profile);
        assert!(c.contains("cytlus_impl_fn_1();"), "{c}");
    }
}

#[test]
fn invalid_bodies_and_hosted_entry_keep_their_diagnostics() {
    let body = "struct Point {} impl Point { fn open() { missing; } }";
    rejects_in_both_profiles(
        "body_error",
        body,
        &[at(body, "missing", "undefined variable `missing`")],
    );
    let entry = "struct Point {} impl Point { fn open() {} } fn main(value: i32) {}";
    rejects(
        "entry_error",
        entry,
        None,
        &[(
            "main.cyt",
            at(
                entry,
                "value: i32",
                "hosted entry function main must have no parameters",
            ),
        )],
        TargetProfile::Hosted,
    );
    accepts("entry_no_error", entry, None, TargetProfile::Freestanding);
}

#[test]
fn introduction_runs_through_both_compiler_entry_points() {
    let requirements = include_str!("../.kiro/specs/associated-functions/requirements.md");
    let fenced = requirements.split("```").nth(1).unwrap();
    let (_, source) = fenced.split_once('\n').unwrap();
    for profile in PROFILES {
        let c = accepts("introduction", source, None, profile);
        run_c("introduction", &c, 42, "");
    }
}

const TRACE: &str = r#"
    extern "C" fn emit(code: i32);
    fn trace(code: i32, value: i32) -> i32 { emit(code); return value; }
"#;

const ORDERED_PATHS: &str = "
    struct Point { x: i32 }
    impl Point {
        fn combine(p: Self, a: i32, b: i32) -> i32 { return p.x + a + b; }
        fn read(p: &Self, delta: i32) -> i32 { return p.x + delta; }
        fn add(p: &mut Self, delta: i32) { p.x += delta; emit(p.x); }
    }
    fn point(code: i32) -> Point { return Point { x: trace(code, 1) }; }
";

#[test]
fn explicit_operands_evaluate_once_in_order_and_forward_references() {
    let source = format!(
        "{TRACE}{ORDERED_PATHS}
        fn shared(p: &Point) -> i32 {{ return Point::read(&p, 1); }}
        fn mutable(p: &mut Point) -> i32 {{
            Point::add(&mut p, 1);
            return Point::read(&p, 0);
        }}
        fn main() -> i32 {{
            let value = Point::combine(point(65), if true {{ let n = trace(66, 20) in n }} else {{ 0 }}, trace(67, 21));
            let mut points: [Point; 2] = [Point {{ x: 88 }}, Point {{ x: 65 }}];
            Point::add(&mut points[trace(68, 1)], trace(69, 5));
            let before = shared(&points[1]);
            let after = mutable(&mut points[1]);
            return value + before - after;
        }}"
    );
    for profile in PROFILES {
        let c = accepts("ordered_paths", &source, None, profile);
        run_c("ordered_paths", &c, 42, "ABCDEFG");
    }
}

#[test]
fn bounds_trap_stops_before_the_next_path_argument() {
    let source = format!(
        "{TRACE}{ORDERED_PATHS}
        fn main() -> i32 {{
            let points: [Point; 1] = [Point {{ x: 0 }}];
            return Point::read(&points[trace(65, 1)], trace(88, 42));
        }}"
    );
    let c = accepts("bounds_trap", &source, None, TargetProfile::Freestanding);
    run_c("bounds_trap", &c, 43, "A");
}

#[test]
fn nonreturning_call_and_propagation_each_stop_the_remaining_path_arguments() {
    let nonreturning = format!(
        "{TRACE}{ORDERED_PATHS}
        extern \"C\" fn terminate(status: i32) -> i32;
        fn main() -> i32 {{
            return Point::combine(point(65), terminate(trace(66, 44)), trace(88, 0));
        }}"
    );
    let propagation = format!(
        "import std; {TRACE}{ORDERED_PATHS}
        fn failure() -> std.Result<i32, i32> {{ return std.Result::<i32, i32>::Err(trace(66, 42)); }}
        fn work() -> std.Result<i32, i32> {{
            let value = Point::combine(point(65), failure()?, trace(88, 0));
            return std.Result::<i32, i32>::Ok(value);
        }}
        fn main() -> i32 {{
            return match (work()) {{ std.Result::Err(code) => code, std.Result::Ok(n) => n }};
        }}"
    );
    for profile in PROFILES {
        for (case, source, exit) in [
            ("nonreturning", &nonreturning, 44),
            ("propagation", &propagation, 42),
        ] {
            let c = accepts(case, source, None, profile);
            run_c(case, &c, exit, "AB");
        }
    }
}

#[test]
fn same_type_reentry_through_an_associated_path_returns() {
    let source = "
        struct Point {}
        impl Point { fn hop(n: i32) -> i32 { return 10 + g::<bool>(n); } }
        fn g<T>(n: i32) -> i32 {
            if (n == 0) { return 12; }
            return Point::hop(n - 1);
        }
        fn main() -> i32 { return g::<bool>(3); }
    ";
    for profile in PROFILES {
        let c = accepts("same_type_reentry", source, None, profile);
        run_c("same_type_reentry", &c, 42, "");
    }
}

#[test]
fn paths_to_same_named_types_in_distinct_modules_call_their_own_functions() {
    let source = "
        import support;
        struct Point {}
        impl Point { fn value() -> i32 { return 11; } }
        fn main() -> i32 { return Point::value() * 2 + support.Point::value(); }
    ";
    let support = "pub struct Point {} impl Point { pub fn value() -> i32 { return 20; } }";
    for profile in PROFILES {
        let c = accepts("same_named_types", source, Some(support), profile);
        run_c("same_named_types", &c, 42, "");
    }
}

#[test]
fn deferred_paths_read_current_values_in_reverse_order_on_success_and_error() {
    let source = format!(
        "import std; import support; {TRACE}
        struct Recorder {{}}
        impl Recorder {{
            fn record(code: i32) {{ emit(code); }}
            fn pass(value: i32, offset: i32) -> i32 {{ return value + offset; }}
            fn work(fail: bool) -> std.Result<i32, i32> {{
                let mut current = 88;
                defer Recorder::record(current);
                errdefer support.Recorder::record(current + 1);
                defer Self::record(current + 2);
                current = 65;
                let n = Self::pass(outcome(fail)?, trace(68, 0));
                return std.Result::<i32, i32>::Ok(n);
            }}
        }}
        fn outcome(fail: bool) -> std.Result<i32, i32> {{
            if (fail) {{ return std.Result::<i32, i32>::Err(23); }}
            return std.Result::<i32, i32>::Ok(19);
        }}
        fn main() -> i32 {{
            let value = match (Recorder::work(false)) {{ std.Result::Ok(n) => n, _ => 0 }};
            let error = match (Recorder::work(true)) {{ std.Result::Err(n) => n, _ => 0 }};
            return value + error;
        }}"
    );
    let support = r#"
        extern "C" fn emit(code: i32);
        pub struct Recorder {}
        impl Recorder { pub fn record(code: i32) { emit(code); } }
    "#;
    for profile in PROFILES {
        let c = accepts("cleanup_order", &source, Some(support), profile);
        run_c("cleanup_order", &c, 42, "DCACBA");
    }
}

#[test]
fn stopping_inside_a_deferred_path_skips_later_operands() {
    for (case, keyword, outcome) in [
        ("defer_stops", "defer", "Ok"),
        ("errdefer_stops", "errdefer", "Err"),
    ] {
        let source = format!(
            r#"import std; {TRACE}
            extern "C" fn terminate(status: i32) -> i32;
            struct Recorder {{}}
            impl Recorder {{
                fn record(a: i32, b: i32, c: i32) {{ emit(a + b + c); }}
                fn work() -> std.Result<i32, i32> {{
                    defer emit(88);
                    {keyword} Self::record(trace(65, 0), terminate(trace(66, 44)), trace(88, 0));
                    return std.Result::<i32, i32>::{outcome}(0);
                }}
            }}
            fn main() -> i32 {{ Recorder::work(); return 0; }}"#
        );
        for profile in PROFILES {
            let c = accepts(case, &source, None, profile);
            run_c(case, &c, 44, "AB");
        }
    }
}

#[test]
fn deferred_paths_protect_move_values_until_cleanup() {
    for keyword in ["defer", "errdefer"] {
        let source = format!(
            "import std;
            #[move] struct Handle {{ value: i32 }}
            impl Handle {{ fn read(h: &Self) {{}} fn close(h: Self) {{}} }}
            fn work(handle: Handle) -> std.Result<i32, i32> {{
                {keyword} Handle::read(&handle);
                Handle::close(handle);
                return std.Result::<i32, i32>::Err(0);
            }}"
        );
        let start = source.rfind("handle);").unwrap();
        rejects_in_both_profiles(
            &format!("{keyword}_move"),
            &source,
            &[Diagnostic::new(
                format!("cannot move a value protected by {keyword}"),
                Span::new(start, start + "handle".len()),
            )],
        );
    }
}

#[test]
fn reentry_in_a_literal_reports_the_path_location_and_the_conflicting_call() {
    let source = concat!(
        "struct Point {}\n",
        "impl Point { fn hop() -> i32 { return g::<i32>(); } }\n",
        "fn g<T>() -> i32 { let hop = fn() -> i32 { return Point::hop(); }; return hop(); }\n",
        "fn main() -> i32 { return g::<bool>(); }",
    );
    rejects_in_both_profiles(
        "literal_reentry",
        source,
        &[at(
            source,
            "g::<i32>()",
            "generic function re-entry with different type arguments: g::<bool> (requested at main.cyt:4:27) --[Point::hop(...) at main.cyt:3:51] -> Point.hop --[main.cyt:2:39] -> g::<i32>",
        )],
    );
}
