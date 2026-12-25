use cytlus::diagnostic::{Span, render_in};
use cytlus::modules::InMemoryModuleSource;
use cytlus::{
    CompileInput, TargetProfile, compile_program, compile_program_with_header, compile_with_profile,
};
use std::{fs, process::Command};

fn test_directory(name: &str) -> std::path::PathBuf {
    let root = std::env::var_os("CYTLUS_UNIT_TEST_OUTPUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-output")
        })
        .join(format!("strview-{name}-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    root
}

#[test]
fn public_borrowed_text_rejections_cover_cli_and_library() {
    let root = test_directory("reject");
    for (fragment, needle, message) in [
        (
            "fn fixed() { let buf: [u8; 5] = [1, 2, 3, 4, 5]; if let t = strview::from_utf8(&buf[0..9]) {} else {} }",
            "9",
            "subslice endpoint `9` is out of range for array of length 5",
        ),
        (
            "struct S { value: strview }",
            "strview",
            "`strview` is only allowed as a function parameter type",
        ),
        (
            "fn strview() {}",
            "strview",
            "reserved type name `strview` cannot be used as a function name",
        ),
        (
            "fn unused(t: strview) { let x = t; }",
            "t;",
            "a borrowed string cannot be stored or used as a value",
        ),
        (
            "fn unused(t: strview) { t.len = 0; }",
            "t.len",
            "the bytes and length of a `strview` cannot be assigned",
        ),
    ] {
        let start = fragment.rfind(needle).unwrap();
        let width = needle.trim_end_matches(';').len();
        let source = format!("{fragment} fn main() -> i32 {{ return 0; }}");
        for dependency in [false, true] {
            let entry = if dependency {
                "import dep; fn main() -> i32 { return 0; }"
            } else {
                &source
            };
            let mut files = InMemoryModuleSource::new();
            files.add_file("root.cyt", entry);
            files.add_file("dep.cyt", fragment);
            fs::write(root.join("root.cyt"), entry).unwrap();
            fs::write(root.join("dep.cyt"), fragment).unwrap();
            for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
                let failure = compile_program("root.cyt", &files, profile).unwrap_err();
                let actual: Vec<_> = failure
                    .diagnostics
                    .iter()
                    .map(|d| {
                        let (file, span) = failure.sources.locate(d.span);
                        assert_eq!(
                            file.display_path,
                            if dependency { "dep.cyt" } else { "root.cyt" }
                        );
                        (d.message.as_str(), span)
                    })
                    .collect();
                assert_eq!(
                    actual,
                    [(message, Span::new(start, start + width))],
                    "{fragment}"
                );
                let header = compile_program_with_header("root.cyt", &files, profile).unwrap_err();
                assert_eq!(header.diagnostics, failure.diagnostics);
                if !dependency {
                    let single = compile_with_profile(
                        CompileInput {
                            source_name: "root.cyt",
                            source: &source,
                        },
                        profile,
                    )
                    .unwrap_err();
                    assert_eq!(single.diagnostics, failure.diagnostics);
                }
                let mut command = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
                command.current_dir(&root);
                if profile == TargetProfile::Freestanding {
                    command.arg("--freestanding");
                }
                let output = command.arg("root.cyt").output().unwrap();
                assert_eq!(output.status.code(), Some(1));
                assert!(output.stdout.is_empty());
                let expected_stderr = failure
                    .diagnostics
                    .iter()
                    .map(|d| render_in(&failure.sources, d))
                    .collect::<Vec<_>>()
                    .join("\n\n");
                assert_eq!(
                    String::from_utf8(output.stderr).unwrap().trim_end(),
                    expected_stderr.trim_end()
                );
            }
        }
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn public_borrowed_text_runs_design_example() {
    let source = include_str!("../.kiro/specs/str-operations/design.md")
        .split_once("```cytlus")
        .unwrap()
        .1
        .split_once("```")
        .unwrap()
        .0;
    let root = test_directory("design");
    let mut files = InMemoryModuleSource::new();
    files.add_file("root.cyt", source);
    fs::write(root.join("root.cyt"), source).unwrap();
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let single = compile_with_profile(
            CompileInput {
                source_name: "root.cyt",
                source,
            },
            profile,
        )
        .unwrap();
        let compiled = compile_program("root.cyt", &files, profile).unwrap();
        assert_eq!(
            compile_program_with_header("root.cyt", &files, profile)
                .unwrap()
                .c,
            compiled
        );
        let mut cli = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
        if profile == TargetProfile::Freestanding {
            cli.arg("--freestanding");
        }
        let out = cli.current_dir(&root).arg("root.cyt").output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let cli = String::from_utf8(out.stdout).unwrap();
        for (name, code) in [("cli", cli), ("single", single), ("module", compiled)] {
            let path = root.join(format!("{name}-{profile:?}.c"));
            let exe = path.with_extension("exe");
            fs::write(
                &path,
                format!(
                    "{code}\n#include <stdlib.h>\nvoid cytlus_trap_handler(void) {{ exit(99); }}\n"
                ),
            )
            .unwrap();
            let mut command = Command::new("gcc");
            if profile == TargetProfile::Freestanding {
                command.arg("-ffreestanding");
            }
            let built = command
                .args([
                    "-std=c11",
                    "-pedantic-errors",
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                ])
                .arg(&path)
                .arg("-o")
                .arg(&exe)
                .output()
                .unwrap();
            assert!(
                built.status.success(),
                "{path:?} {}",
                String::from_utf8_lossy(&built.stderr)
            );
            assert_eq!(
                Command::new(&exe).status().unwrap().code(),
                Some(0),
                "{path:?}"
            );
        }
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn public_preserves_comments_strings_and_field_names() {
    let source = r#"// if let strview std.SubstrError
struct Inner { SubstrError: i32 }
struct Outer { std: Inner, strview: i32 }
fn main() -> i32 {
    let text = "if let strview std.SubstrError";
    let obj = Outer { std: Inner { SubstrError: 0 }, strview: 0 };
    return obj.std.SubstrError + obj.strview;
}"#;
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        compile_with_profile(
            CompileInput {
                source_name: "root.cyt",
                source,
            },
            profile,
        )
        .unwrap();
    }
}

#[test]
fn public_distinguishes_value_if_let_in_from_borrow_statements() {
    let source = "fn main() -> i32 { return if true { if let x = 1 in x == 1 { 0 } else { 1 } } else { 2 }; }";
    let mut files = InMemoryModuleSource::new();
    files.add_file("root.cyt", source);
    let root = test_directory("let-in");
    fs::write(root.join("root.cyt"), source).unwrap();
    let mut dependency = InMemoryModuleSource::new();
    dependency.add_file("root.cyt", "import dep; fn main() -> i32 { return 0; }");
    dependency.add_file("dep.cyt", source.replace("main()", "nested()"));
    let mixed = format!("{source} fn f(s: str) {{ if let t = s[0..1] {{}} else {{}} }}");
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let compile = |source| {
            compile_with_profile(
                CompileInput {
                    source_name: "root.cyt",
                    source,
                },
                profile,
            )
        };
        let mut command = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
        if profile == TargetProfile::Freestanding {
            command.arg("--freestanding");
        }
        let output = command.current_dir(&root).arg("root.cyt").output().unwrap();
        assert!(output.status.success(), "{:?}", output.stderr);
        assert!(!output.stdout.is_empty());
        compile(source).unwrap();
        compile_program("root.cyt", &files, profile).unwrap();
        compile_program_with_header("root.cyt", &dependency, profile).unwrap();
        compile(&mixed).unwrap();
    }
    fs::remove_dir_all(root).unwrap();
}

#[path = "str_operations/indices.rs"]
mod indices;
