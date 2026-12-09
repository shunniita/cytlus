use cytlus::diagnostic::{Diagnostic, Span};
use cytlus::modules::InMemoryModuleSource;
use cytlus::{CompileInput, TargetProfile, compile, compile_program, compile_with_profile};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

fn span(source: &str, text: &str) -> Span {
    let start = source.find(text).unwrap();
    Span::new(start, start + text.len())
}

#[test]
fn public_compile_apis_report_both_entry_signature_errors() {
    let source = "fn main(value: i32) -> bool { return true; }";
    let expected = vec![
        Diagnostic::new(
            "hosted entry function main must have no parameters",
            span(source, "value: i32"),
        ),
        Diagnostic::new(
            "hosted entry function main must return Unit or i32",
            span(source, "bool"),
        ),
    ];
    for failure in [
        compile(CompileInput {
            source_name: "entry.cyt",
            source,
        })
        .expect_err("hosted entry signature must be checked"),
        compile_with_profile(
            CompileInput {
                source_name: "entry.cyt",
                source,
            },
            TargetProfile::Hosted,
        )
        .expect_err("explicit hosted entry signature must be checked"),
    ] {
        assert_eq!(failure.source_name, "entry.cyt");
        assert_eq!(failure.diagnostics, expected);
    }
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("entry.cyt", source);
    let failure = compile_program("entry.cyt", &sources, TargetProfile::Hosted)
        .expect_err("program entry signature must be checked");
    assert_eq!(failure.diagnostics, expected);
    let (file, local) = failure.sources.locate(failure.diagnostics[0].span);
    assert_eq!(file.display_path, "entry.cyt");
    assert_eq!(local, expected[0].span);
}

#[test]
fn public_compile_apis_generate_startup_for_unit_i32_and_bundled_std() {
    for source in [
        "fn main() {}",
        "fn main() -> Unit {}",
        "fn main() -> i32 { return 3; }",
        "fn id<T>(x: T) -> T { return x; } fn main() -> i32 { return id::<i32>(3); }",
        "import std; fn main() -> i32 { let x = std.Option::<i32>::Some(3); return 0; }",
    ] {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("entry.cyt", source);
        let default = compile(CompileInput {
            source_name: "entry.cyt",
            source,
        })
        .unwrap();
        let explicit = compile_with_profile(
            CompileInput {
                source_name: "entry.cyt",
                source,
            },
            TargetProfile::Hosted,
        )
        .unwrap();
        let program = compile_program("entry.cyt", &sources, TargetProfile::Hosted).unwrap();
        assert_eq!(default, explicit);
        assert_eq!(default, program);
        assert_eq!(default.matches("int main(void) {").count(), 1);
        assert!(default.ends_with("}\n"));
        assert!(!default.ends_with("}\n\n"));
        if source.contains("-> i32") {
            assert!(default.contains("static i32 cytlus_entry_body(void)"));
            assert!(default.contains("#include <limits.h>"));
        } else {
            assert!(default.contains("static void cytlus_entry_body(void)"));
            assert!(!default.contains("#include <limits.h>"));
        }
    }
}

#[test]
fn semantic_and_loader_failures_precede_hosted_entry_validation() {
    for source in [
        "fn main(value: i32) -> bool { return value; }",
        "fn main<T>(value: T) -> T { return value; }",
        "import missing; fn main(value: i32) -> bool { return true; }",
    ] {
        let hosted = compile_with_profile(
            CompileInput {
                source_name: "entry.cyt",
                source,
            },
            TargetProfile::Hosted,
        )
        .unwrap_err();
        let freestanding = compile_with_profile(
            CompileInput {
                source_name: "entry.cyt",
                source,
            },
            TargetProfile::Freestanding,
        )
        .unwrap_err();
        assert_eq!(hosted.source_name, freestanding.source_name);
        assert_eq!(hosted.diagnostics, freestanding.diagnostics);
        assert!(
            !hosted
                .diagnostics
                .iter()
                .any(|d| d.message.contains("hosted entry"))
        );
    }
}

#[test]
fn wide_and_aggregate_results_are_valid_functions_but_invalid_hosted_entries() {
    for body in [
        "() -> u64 { return 18446744073709551615; }",
        "() -> i64 { return 9223372036854775807; }",
        "() -> [i32; 2] { return [1, 2]; }",
    ] {
        let entry = format!("fn main{body}");
        let failure = compile(CompileInput {
            source_name: "entry.cyt",
            source: &entry,
        })
        .unwrap_err();
        assert_eq!(failure.diagnostics.len(), 1);
        assert_eq!(
            failure.diagnostics[0].message,
            "hosted entry function main must return Unit or i32"
        );
        let ordinary = format!("fn wide{body}");
        compile(CompileInput {
            source_name: "library.cyt",
            source: &ordinary,
        })
        .unwrap();
    }
}

#[test]
fn fixed_name_failures_preserve_imported_declaration_positions() {
    let root = "import child;\nfn main() -> i32 { return 0; }";
    let child = "// imported definition\n#[export] fn CHAR_BIT() -> i32 { return 29; }";
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("entry.cyt", root);
    sources.add_file("child.cyt", child);
    let failure = compile_program("entry.cyt", &sources, TargetProfile::Hosted).unwrap_err();
    assert_eq!(failure.diagnostics.len(), 1);
    let diagnostic = &failure.diagnostics[0];
    assert_eq!(
        diagnostic.message,
        "fixed C name `CHAR_BIT` conflicts with a <limits.h> macro that hosted C headers may define"
    );
    let (file, local) = failure.sources.locate(diagnostic.span);
    assert_eq!(file.display_path, "child.cyt");
    assert_eq!(local, span(child, "CHAR_BIT"));
    assert!(cytlus::diagnostic::render_in(&failure.sources, diagnostic).contains("child.cyt:2:14"));

    sources.add_file(
        "child.cyt",
        "// imported definition\n#[export] fn LONG_WIDTH() -> i32 { return 29; }",
    );
    let conditional = compile_program("entry.cyt", &sources, TargetProfile::Hosted).unwrap();
    assert!(conditional.contains("#if defined(LONG_WIDTH)"));
    assert!(conditional.contains("child.cyt:2:14"));
    assert!(conditional.contains("i32 LONG_WIDTH(void)"));
    assert!(conditional.ends_with("#endif\n"));

    sources.add_file("child.cyt", "extern \"C\" fn CHAR_BIT();");
    let unreachable = compile_program("entry.cyt", &sources, TargetProfile::Hosted).unwrap();
    assert!(!unreachable.contains("CHAR_BIT"));
}

#[test]
fn unit_and_library_emit_limits_guards_for_conditional_fixed_names() {
    for main in ["", "fn main() {}"] {
        let source = format!("extern \"C\" fn LONG_WIDTH(); #[export] fn CHAR_WIDTH() {{}} {main}");
        let input = || CompileInput {
            source_name: "entry.cyt",
            source: &source,
        };
        let c = compile(input()).unwrap();
        let header = c.find("#include <limits.h>").unwrap();
        for name in ["LONG_WIDTH", "CHAR_WIDTH"] {
            let guard = c.find(&format!("defined({name})")).unwrap();
            let declaration = c.find(&format!("void {name}(void)")).unwrap();
            assert!(header < guard && guard < declaration);
        }
        assert!(c.ends_with("#endif\n"));

        let c = compile_with_profile(input(), TargetProfile::Freestanding).unwrap();
        assert!(c.contains("extern void LONG_WIDTH(void);"));
        assert!(c.contains("void CHAR_WIDTH(void) {"));
        assert!(!c.contains("<limits.h>"));
        assert!(!c.contains("#error"));
    }
}

#[test]
fn raw_generators_keep_their_profile_independent_validation_contract() {
    for source in [
        "fn main() {}",
        "fn main(value: i32) -> bool { return true; }",
    ] {
        let mut parser = cytlus::parser::Parser::new(cytlus::lexer::Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty());
        let validated = cytlus::validated::validate_program(&program).unwrap();
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let raw = cytlus::codegen::CodeGenerator::with_profile(&validated, profile).generate();
            assert!(!raw.contains("int main(void)"));
            assert!(!raw.contains("cytlus_entry_body"));
            assert!(!raw.contains("<limits.h>"));
            if profile == TargetProfile::Hosted {
                assert_eq!(
                    raw,
                    cytlus::codegen::CodeGenerator::new(&validated).generate()
                );
            }
        }
    }
}

fn cli(source: &str, child: Option<&str>, profile: TargetProfile, stem: &str) -> Output {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("hosted_entry_{stem}"));
    fs::create_dir_all(&directory).unwrap();
    let root = directory.join("entry.cyt");
    fs::write(&root, source).unwrap();
    if let Some(child) = child {
        fs::write(directory.join("child.cyt"), child).unwrap();
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
    if profile == TargetProfile::Freestanding {
        command.arg("--freestanding");
    }
    command.arg(root).output().unwrap()
}

#[test]
fn cli_signature_errors_have_no_c_output_and_preserve_both_positions() {
    let source = "fn main(value: i32) -> bool { return true; }";
    let output = cli(source, None, TargetProfile::Hosted, "signature_errors");
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(stderr.matches("error:").count(), 2, "{stderr}");
    assert!(stderr.contains("hosted entry function main must have no parameters"));
    assert!(stderr.contains("hosted entry function main must return Unit or i32"));
    assert!(stderr.contains("entry.cyt:1:9"));
    assert!(stderr.contains(&format!("entry.cyt:1:{}", source.find("bool").unwrap() + 1)));
    let free = cli(
        source,
        None,
        TargetProfile::Freestanding,
        "signature_freestanding",
    );
    assert_eq!(free.status.code(), Some(0));
    assert!(free.stderr.is_empty());
}

#[test]
fn cli_distinguishes_retained_conditional_and_unreachable_fixed_names() {
    let root = "import child;\nfn main() -> i32 { return 0; }";
    let output = cli(
        root,
        Some("// imported\n#[export] fn CHAR_BIT() -> i32 { return 29; }"),
        TargetProfile::Hosted,
        "common",
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(stderr.matches("error:").count(), 1, "{stderr}");
    assert!(stderr.contains("fixed C name `CHAR_BIT` conflicts"));
    assert!(stderr.contains("child.cyt:2:14"));
    for (child, stem, expected) in [
        (
            "// imported\n#[export] fn LONG_WIDTH() -> i32 { return 29; }",
            "conditional",
            Some("#if defined(LONG_WIDTH)"),
        ),
        ("extern \"C\" fn CHAR_BIT();", "unreachable", None),
    ] {
        let output = cli(root, Some(child), TargetProfile::Hosted, stem);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert!(output.stderr.is_empty());
        let c = String::from_utf8(output.stdout).unwrap();
        assert!(c.contains("int main(void)"));
        if let Some(expected) = expected {
            assert!(c.contains(expected));
            assert!(c.contains("child.cyt:2:14"));
        } else {
            assert!(!c.contains("CHAR_BIT"));
        }
    }
    for (source, stem) in [
        ("fn main() {}", "unit"),
        ("import std; fn main() -> i32 { return 0; }", "stdlib"),
    ] {
        let output = cli(source, None, TargetProfile::Hosted, stem);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert!(output.stderr.is_empty());
        assert!(
            String::from_utf8(output.stdout)
                .unwrap()
                .contains("int main(void)")
        );
    }
}
