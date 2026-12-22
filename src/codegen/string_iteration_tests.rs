use super::*;
use crate::modules::{InMemoryModuleSource, load_for_compilation};
use crate::reachability::KeepSet;
use crate::validated::analyze_loaded;
use std::{fs, path::PathBuf, process::Command};

#[test]
fn string_iteration_public_runtime_and_demand() {
    let source = r#"
import library;
import std;
extern "C" fn tick(expected: i32) -> i32;
fn source() -> str { if tick(0) != 0 { return "bad"; } return "A\0e\u{301}日😀"; }
fn cytlus_str_next_char() -> i32 { return 7; }
fn cytlus_str_scalar() -> i32 { return 8; }
fn cytlus_str_remaining() -> i32 { return 9; }
fn generic<T>(text: str) -> i32 { let mut n = 0; for c in text { let scalar: char = c; if scalar == c { n += 1; } } return n; }
fn return_early() -> i32 { for c in "ab" { defer { tick(7); } return 1; } return 0; }
fn failure() -> std.Option<str> { return std.Option::<str>::None(); }
fn propagate() -> std.Option<i32> { for c in (failure()?) { tick(99); } return std.Option::<i32>::Some(1); }
fn main() -> i32 {
    let mut count = 0;
    let expected: [char; 6] = ['A', '\0', 'e', '\u{301}', '日', '😀'];
    for c in source() { if c != expected[count] { return 1; } count += 1; }
    if count != 6 || tick(1) != 1 { return 2; }
    for c in "" { return 3; }
    let mut text = "ab";
    count = 0;
    for c in text { text = "z"; count += 1; }
    if count != 2 || generic::<i32>("😀") != 1 { return 4; }
    for c in "abc" {
        if c == 'c' { return 10; }
        defer { if c == 'a' { tick(3); } else { tick(5); } }
        defer { if c == 'a' { tick(2); } else { tick(4); } }
        if c == 'a' { continue; }
        break;
    }
    if tick(6) != 6 || cytlus_str_next_char() != 7 { return 5; }
    if return_early() != 1 || tick(8) != 8 { return 7; }
    let result = propagate();
    if std.is_some::<i32>(&result) || tick(9) != 9 { return 8; }
    for a in "x" { for b in "y" { if a != 'x' || b != 'y' { return 9; } } }
    if documented_example() != 0 { return 11; }
    if cytlus_str_scalar() != 8 || cytlus_str_remaining() != 9 { return 12; }
    let values: [i32; 2] = [2, 3];
    count = 0;
    for n in values { count += n; }
    if count != 5 { return 6; }
    return 0;
}
"#;
    let documentation = include_str!("../../docs/LANGUAGE_SPEC.md").replace("\r\n", "\n");
    let example = documentation
        .split_once("<!-- str-iteration-example -->\n```cyt\n")
        .expect("documented iteration example")
        .1
        .split_once("```")
        .unwrap()
        .0
        .replace("fn main()", "fn documented_example()");
    let source = format!("{source}\n{example}");
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    sources.add_file(
        "library.cyt",
        "pub fn unused(text: str) { for c in text {} }",
    );
    let (mut loaded, standard) = load_for_compilation("main.cyt", &sources).unwrap();
    let validated = analyze_loaded(&mut loaded, standard).unwrap();
    let root = std::env::var_os("CYTLUS_UNIT_TEST_OUTPUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/string-iteration-tests")
        });
    let dir = root.join("public-iteration");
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
        "GCC or Clang is required for string iteration tests"
    );
    for (label, profile) in [
        ("hosted", TargetProfile::Hosted),
        ("freestanding", TargetProfile::Freestanding),
    ] {
        let output = CodeGenerator::with_profile(&validated, profile)
            .with_keep_set(KeepSet::compute(&validated))
            .generate();
        assert!(
            output.contains("static u32 cytlus_str_next_char_"),
            "{output}"
        );
        assert!(output.contains("u32 cytlus_str_scalar_"), "{output}");
        assert!(
            output.contains("unsigned int cytlus_str_remaining_"),
            "{output}"
        );
        assert!(!output.contains("cytlus_str_compare("), "{output}");
        let path = dir.join(format!("{label}.c"));
        fs::write(&path, format!("{output}\n#include <stdlib.h>\nvoid cytlus_trap_handler(void) {{ exit(77); }}\ni32 tick(i32 expected) {{ static i32 n = 0; if (expected != n) exit(78); return n++; }}\n")).unwrap();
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
fn string_iteration_decoder_follows_kept_bodies() {
    for used in [false, true] {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "main.cyt",
            if used {
                "import library; fn main() -> i32 { library.walk(); return 0; }"
            } else {
                "import library; fn main() -> i32 { return 0; }"
            },
        );
        sources.add_file("library.cyt", "pub fn walk() { for c in \"a\" {} }");
        let (mut loaded, standard) = load_for_compilation("main.cyt", &sources).unwrap();
        let validated = analyze_loaded(&mut loaded, standard).unwrap();
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let output = CodeGenerator::with_profile(&validated, profile)
                .with_keep_set(KeepSet::compute(&validated))
                .generate();
            assert_eq!(
                output.contains("static u32 cytlus_str_next_char("),
                used,
                "{output}"
            );
            assert!(!output.contains("cytlus_str_eq("), "{output}");
            assert!(!output.contains("cytlus_str_compare("), "{output}");
        }
    }
}
