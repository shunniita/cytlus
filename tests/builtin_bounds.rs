use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use cytlus::diagnostic::{Diagnostic, Span};
use cytlus::modules::InMemoryModuleSource;
use cytlus::{CompileInput, TargetProfile, compile_program, compile_with_profile};

const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];

fn input(source: &str) -> CompileInput<'_> {
    CompileInput {
        source_name: "main.cyt",
        source,
    }
}

fn modules(source: &str) -> InMemoryModuleSource {
    let mut modules = InMemoryModuleSource::new();
    modules.add_file("main.cyt", source);
    modules
}

fn accepted_c(source: &str, profile: TargetProfile) -> String {
    let c = compile_with_profile(input(source), profile).unwrap();
    assert_eq!(
        compile_program("main.cyt", &modules(source), profile).unwrap(),
        c
    );
    c
}

fn run_c(c: &str, expected_exit: i32) {
    static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("builtin_bounds_e2e");
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join(format!("test_{id}.c"));
    let handler = include_str!("traits/matrix/handler.c");
    std::fs::write(&source, format!("{c}\n{handler}")).unwrap();

    for compiler in ["gcc", "clang"] {
        let exe = dir.join(format!("test_{id}_{compiler}.exe"));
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
            .unwrap_or_else(|error| panic!("failed to run {compiler}: {error}"));
        assert!(
            build.status.success() && build.stderr.is_empty(),
            "{compiler} ({source:?}): {}\n{c}",
            String::from_utf8_lossy(&build.stderr)
        );
        let run = Command::new(&exe).output().unwrap();
        assert_eq!(run.status.code(), Some(expected_exit), "{exe:?}: {run:?}");
    }
}

#[test]
fn introduction_reaches_c_through_the_library_and_cli() {
    let source = include_str!("builtin_bounds/introduction.cyt");
    for profile in PROFILES {
        let c = accepted_c(source, profile);
        let mut cli = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
        if profile == TargetProfile::Freestanding {
            cli.arg("--freestanding");
        }
        let output = cli
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .arg("tests/builtin_bounds/introduction.cyt")
            .output()
            .unwrap();
        assert!(
            output.status.success() && output.stderr.is_empty(),
            "{output:?}"
        );
        assert_eq!(String::from_utf8(output.stdout).unwrap(), format!("{c}\n"));
        run_c(&c, 42);
    }
}

#[test]
fn same_named_enum_and_statically_selected_trait_calls_execute() {
    for profile in PROFILES {
        let constructor = include_str!("builtin_bounds/compat/identifiers.cyt");
        run_c(&accepted_c(constructor, profile), 42);

        let c = accepted_c(include_str!("builtin_bounds/mixed.cyt"), profile);
        for binding in ["shared", "unique"] {
            assert_eq!(
                c.matches(&format!("cytlus_impl_fn_2((*{binding}))"))
                    .count(),
                2,
                "{c}"
            );
        }
        let without_reference_reads = c.replace("(*shared)", "").replace("(*unique)", "");
        assert!(
            !without_reference_reads.contains("(*") && !c.contains("cytlus_impl_fn_1("),
            "{c}"
        );
        run_c(&c, 42);
    }
}

#[test]
fn copies_of_arrays_and_aggregates_have_independent_storage() {
    let source = "
struct Box<T> { values: [T; 2] }
fn copy<T: Copy + Eq>(values: [T; 2], replacement: T) -> T {
    let mut array = values;
    array[0] = replacement;
    let original = Box::<T> { values: values };
    let mut aggregate = original;
    aggregate.values[0] = array[0];
    if aggregate.values[0] == replacement {
        return original.values[0];
    }
    return replacement;
}
fn main() -> i32 { return copy::<i32>([42, 1], 0); }";
    for profile in PROFILES {
        run_c(&accepted_c(source, profile), 42);
    }
}

#[test]
fn normal_entry_points_reject_concrete_and_unused_body_bound_failures() {
    for (source, marker, message) in [
        (
            "#[move] struct Owned {} fn need<T: Copy>() {} fn main() { need::<Owned>(); }",
            "need::<Owned>()",
            "`Owned` does not satisfy built-in bound `Copy`",
        ),
        (
            "struct Box {} fn need<T: Eq>() {} fn main() { need::<Box>(); }",
            "need::<Box>()",
            "`Box` does not satisfy built-in bound `Eq`",
        ),
        (
            "fn need<T: Ord>() {} fn main() { need::<bool>(); }",
            "need::<bool>()",
            "`bool` does not satisfy built-in bound `Ord`",
        ),
        (
            "fn need<U: Eq>() {} fn unused<T: Copy>() { need::<T>(); }",
            "T",
            "type parameter `T` is missing built-in bound `Eq`",
        ),
    ] {
        let start = source.rfind(marker).unwrap();
        let expected = [Diagnostic::new(
            message,
            Span::new(start, start + marker.len()),
        )];
        for profile in PROFILES {
            assert_eq!(
                compile_with_profile(input(source), profile)
                    .unwrap_err()
                    .diagnostics,
                expected
            );
            assert_eq!(
                compile_program("main.cyt", &modules(source), profile)
                    .unwrap_err()
                    .diagnostics,
                expected
            );
        }
    }
}

#[test]
fn an_invalid_type_argument_does_not_hide_a_siblings_bound_failure() {
    for (parameters, arguments, closed_bound_error) in [
        ("A: Copy, B: Ord", "Unit, [T; 1]", None),
        (
            "A: Ord, B: Copy, C: Ord, D: Eq",
            "bool, Unit, [T; 1], [T; 2]",
            Some("`bool` does not satisfy built-in bound `Ord`"),
        ),
    ] {
        let call = format!("leaf::<{arguments}>()");
        let source = format!(
            "fn leaf<{parameters}>() {{}}\nfn outer<T: Copy>() {{ {call}; }}\nfn main() {{ outer::<i32>(); }}"
        );
        let call_start = source.find(&call).unwrap();
        let call_span = Span::new(call_start, call_start + call.len());
        let unit_start = source.find("Unit").unwrap();
        let mut expected = Vec::new();
        if let Some(message) = closed_bound_error {
            expected.push(Diagnostic::new(message, call_span));
        }
        expected.extend([
            Diagnostic::new(
                "`[i32; 1]` does not satisfy built-in bound `Ord` (in outer::<i32>, requested at main.cyt:3:13)",
                call_span,
            ),
            Diagnostic::new(
                "`Unit` holds no value, so it cannot be used here",
                Span::new(unit_start, unit_start + "Unit".len()),
            ),
        ]);
        for profile in PROFILES {
            assert_eq!(
                compile_with_profile(input(&source), profile)
                    .unwrap_err()
                    .diagnostics,
                expected,
                "{source}"
            );
            assert_eq!(
                compile_program("main.cyt", &modules(&source), profile)
                    .unwrap_err()
                    .diagnostics,
                expected,
                "{source}"
            );
        }
    }
}

#[test]
fn a_duplicate_bound_keeps_the_comparison_valid() {
    let source = "fn same<T: Eq + Eq>(a: T, b: T) -> bool { return a == b; } fn main() {}";
    let duplicate = source.rfind("Eq").unwrap();
    let expected = [Diagnostic::new(
        "duplicate built-in bound `Eq`",
        Span::new(duplicate, duplicate + "Eq".len()),
    )];
    for profile in PROFILES {
        assert_eq!(
            compile_with_profile(input(source), profile)
                .unwrap_err()
                .diagnostics,
            expected
        );
        assert_eq!(
            compile_program("main.cyt", &modules(source), profile)
                .unwrap_err()
                .diagnostics,
            expected
        );
    }
}

#[test]
fn a_bound_declared_in_an_imported_module_is_checked_at_the_call() {
    let source = "import support; fn main() { support.need::<bool>(); }";
    let mut modules = modules(source);
    modules.add_file("support.cyt", "pub fn need<T: Ord>() {}");
    let call = "support.need::<bool>()";
    let start = source.find(call).unwrap();
    let expected = [Diagnostic::new(
        "`bool` does not satisfy built-in bound `Ord`",
        Span::new(start, start + call.len()),
    )];
    for profile in PROFILES {
        let failure = compile_program("main.cyt", &modules, profile).unwrap_err();
        assert_eq!(failure.diagnostics, expected);
    }
}
