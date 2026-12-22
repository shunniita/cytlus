use cytlus::diagnostic::{Span, render_in};
use cytlus::modules::InMemoryModuleSource;
use cytlus::{
    CompileInput, TargetProfile, compile_program, compile_program_with_header, compile_with_profile,
};
use std::{fs, process::Command};

const MESSAGE: &str = "borrowed string features are not yet available";

fn gate_directory(name: &str) -> std::path::PathBuf {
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
fn public_borrowed_text_gate_covers_cli_and_library() {
    let root = gate_directory("gate");
    for (index, fragment) in [
        "fn unused(t: strview) {}",
        "fn unused() { if let t = strview::from_utf8(&buf) {} else {} }",
        "fn unused() { defer if let t = text[0..1] {} else e {} }",
        "fn unused() { if let t = text[0..1] { if let u = t[0..1] {} else {} } else {} }",
        "fn unused() { if let t = text[0..1] {} else {} }",
        "fn unused(t: std.SubstrError) {}",
        "import std; fn unused(t: std.SubstrError) {}",
        "import std; fn unused() { if let t = text[0..1] {} else e {} }",
        "import std; fn unused() { if let t = text[0..1] {} else {} }",
        "fn unused(x: i32) { match (x) { std.SubstrError::OutOfRange() => {} } }",
        "struct S { error: std.SubstrError }",
        "const E: std.SubstrError = g();",
        "fn unused(t: strview, e: std.SubstrError) { if let x = t[0..1] {} else {} }",
        "fn unused(t: strview, e: std.SubstrError) {}",
        "fn unused(t: strview) { if let x = t[0..1] {} else {} }",
        "fn unused(e: std.SubstrError) { if let x = text[0..1] {} else {} }",
        "fn unused() { std.SubstrError; }",
        "struct S { value: strview }",
        "fn unused<T>(t: strview, x: T) {}",
    ]
    .into_iter()
    .enumerate()
    {
        for dependency in [false, true] {
            let source = format!("{fragment} fn main() -> i32 {{ return 0; }}");
            let entry = if dependency {
                "import dep; fn main() -> i32 { return 0; }"
            } else {
                &source
            };
            let mut files = InMemoryModuleSource::new();
            files.add_file("root.cyt", entry);
            files.add_file("dep.cyt", &source);
            fs::write(root.join("root.cyt"), entry).unwrap();
            fs::write(root.join("dep.cyt"), &source).unwrap();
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
                let mut expected = Vec::new();
                for needle in ["strview", "std.SubstrError", "if let"] {
                    for (start, _) in source.match_indices(needle) {
                        expected.push((MESSAGE, Span::new(start, start + needle.len())));
                    }
                }
                expected.sort_by_key(|(_, span)| span.start);
                assert_eq!(actual, expected, "case {index}");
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
fn public_gate_preserves_comments_strings_and_field_names() {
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
fn public_gate_distinguishes_value_if_let_in_from_borrow_statements() {
    let source = "fn main() -> i32 { return if true { if let x = 1 in x == 1 { 0 } else { 1 } } else { 2 }; }";
    let mut files = InMemoryModuleSource::new();
    files.add_file("root.cyt", source);
    let root = gate_directory("let-in");
    fs::write(root.join("root.cyt"), source).unwrap();
    let mut dependency = InMemoryModuleSource::new();
    dependency.add_file("root.cyt", "import dep; fn main() -> i32 { return 0; }");
    dependency.add_file("dep.cyt", source.replace("main()", "nested()"));
    let mixed = format!("{source} fn f(s: str) {{ if let t = s[0..1] {{}} else {{}} }}");
    let start = mixed.rfind("if let").unwrap();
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
        assert_eq!(
            compile(&mixed).unwrap_err().diagnostics,
            [cytlus::diagnostic::Diagnostic::new(
                MESSAGE,
                Span::new(start, start + 6)
            )]
        );
    }
    fs::remove_dir_all(root).unwrap();
}
