use super::*;
use crate::modules::{InMemoryModuleSource, load_for_compilation};
use crate::reachability::KeepSet;
use crate::validated::analyze_loaded;
use std::{fs, path::PathBuf, process::Command};

#[test]
fn string_ordering_public_runtime_and_demand() {
    let source = r#"
import library;
import std;
fn exact(a: str, b: str) -> bool { return a <= b && a >= b; }
fn cytlus_str_compare() -> i32 { return 11; }
fn less<T: Ord>(a: T, b: T) -> bool { return a < b; }
extern "C" fn tick(expected: i32) -> i32;
fn mark(expected: i32, text: str) -> str {
    if tick(expected) != expected { return "bad"; }
    return text;
}
fn failure() -> std.Option<str> { return std.Option::<str>::None(); }
fn early() -> std.Option<i32> {
    if (failure()?) < mark(99, "b") { return std.Option::<i32>::Some(1); }
    return std.Option::<i32>::Some(9);
}
fn main() -> i32 {
    if !("" < "a" && "a" < "a\0" && "a\0b" < "a\0c") { return 1; }
    if !("z" < "é" && "\u{7f}" < "é" && "é" > "e\u{301}") { return 2; }
    if !("same" <= "same" && "same" >= "same" && "a" > "") { return 3; }
    if !(less::<str>("a", "b") && less("a", "b")) { return 4; }
    if !(exact(std.min::<str>("b", "a"), "a") && exact(std.min("b", "a"), "a")) { return 5; }
    if !(exact(std.max::<str>("a", "b"), "b") && exact(std.max("a", "b"), "b")) { return 6; }
    if !(exact(std.clamp::<str>("z", "a", "m"), "m") && exact(std.clamp("z", "a", "m"), "m")) { return 7; }

    if !(mark(0, "a") < mark(1, "b")) { return 8; }
    let result = early();
    if std.is_some::<i32>(&result) || tick(2) != 2 { return 9; }
    if cytlus_str_compare() != 11 { return 10; }
    return 0;
}
"#;
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    sources.add_file(
        "library.cyt",
        "pub fn eq(a: str, b: str) -> bool { return a == b; }",
    );
    let (mut loaded, standard) = load_for_compilation("main.cyt", &sources).unwrap();
    let validated = analyze_loaded(&mut loaded, standard).unwrap();
    let root = std::env::var_os("CYTLUS_UNIT_TEST_OUTPUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/string-comparison-tests")
        });
    let dir = root.join("public-order");
    fs::create_dir_all(&dir).unwrap();
    let compilers: Vec<_> = ["gcc", "clang"]
        .into_iter()
        .filter(|compiler| {
            Command::new(compiler)
                .arg("--version")
                .output()
                .is_ok_and(|output| output.status.success())
        })
        .collect();
    assert!(
        !compilers.is_empty(),
        "GCC or Clang is required for string ordering tests"
    );
    for (label, profile) in [
        ("hosted", TargetProfile::Hosted),
        ("freestanding", TargetProfile::Freestanding),
    ] {
        let output = CodeGenerator::with_profile(&validated, profile)
            .with_keep_set(KeepSet::compute(&validated))
            .generate();
        assert!(
            output.contains("static int cytlus_str_compare_"),
            "{output}"
        );
        assert!(!output.contains("cytlus_str_eq("), "{output}");
        let path = dir.join(format!("{label}.c"));
        fs::write(&path, format!("{output}\ni32 tick(i32 expected) {{ static i32 n = 0; (void)expected; return n++; }}\n")).unwrap();
        for &compiler in &compilers {
            let exe = dir.join(format!("{label}-{compiler}.exe"));
            let mut command = Command::new(compiler);
            command.args([
                "-std=c11",
                "-pedantic-errors",
                "-Wall",
                "-Wextra",
                "-Werror",
            ]);
            if profile == TargetProfile::Freestanding {
                command.arg("-ffreestanding");
            }
            let built = command.arg(&path).arg("-o").arg(&exe).output().unwrap();
            fs::write(
                dir.join(format!("{label}-{compiler}.build.log")),
                &built.stderr,
            )
            .unwrap();
            assert!(
                built.status.success(),
                "{}",
                String::from_utf8_lossy(&built.stderr)
            );
            let ran = Command::new(exe).output().unwrap();
            assert_eq!(ran.status.code(), Some(0), "{label} {compiler}: {ran:?}");
        }
    }
}

#[test]
fn string_comparison_helpers_follow_only_kept_kinds() {
    for (body, eq) in [
        ("if \"a\" == \"a\" { return 0; } return 1;", true),
        ("let s = \"a\"; if s.len > 0 { return 0; } return 1;", false),
    ] {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "main.cyt",
            format!("import library; fn main() -> i32 {{ {body} }}"),
        );
        sources.add_file("library.cyt", "pub fn order(a: str, b: str) -> bool { return a < b; } pub fn eq(a: str, b: str) -> bool { return a == b; }");
        let (mut loaded, standard) = load_for_compilation("main.cyt", &sources).unwrap();
        let validated = analyze_loaded(&mut loaded, standard).unwrap();
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let output = CodeGenerator::with_profile(&validated, profile)
                .with_keep_set(KeepSet::compute(&validated))
                .generate();
            assert_eq!(output.contains("cytlus_str_eq("), eq, "{output}");
            assert!(!output.contains("cytlus_str_compare"), "{output}");
        }
    }
}
