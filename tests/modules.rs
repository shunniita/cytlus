//! module構文（`import`・`pub`・修飾付きの名前）の解析と、module未対応の診断を検証します。

use cytlus::ast::{Expression, Program, Statement};
use cytlus::diagnostic::{Diagnostic, Span};
use cytlus::lexer::Lexer;
use cytlus::modules::{InMemoryModuleSource, ModuleSource, load_program};
use cytlus::parser::Parser;
use cytlus::{CompileInput, TargetProfile, compile, compile_program};

fn parse(source: &str) -> (Program, Vec<Diagnostic>) {
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    (program, parser.diagnostics)
}

fn function_names(program: &Program) -> Vec<&str> {
    program
        .functions
        .iter()
        .map(|f| f.name.value.as_str())
        .collect()
}

#[test]
fn object_size_checks_declarations_pruned_from_generated_c() {
    let root = "import hidden; fn main() -> i32 { return 0; }";
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", root);
    sources.add_file("hidden.cyt", "struct Unused { items: [i64; 2] }");
    let output = compile_program("root.cyt", &sources, TargetProfile::Hosted).unwrap();
    assert!(!output.contains("Unused"));

    let array = "[i64; 1152921504606846976]";
    let unused = format!("struct Unused {{ items: {array} }}");
    let single = compile(CompileInput {
        source_name: "hidden.cyt",
        source: &unused,
    })
    .unwrap_err();
    let start = unused.find(array).unwrap();

    sources.add_file("hidden.cyt", &unused);
    let failure = compile_program("root.cyt", &sources, TargetProfile::Hosted).unwrap_err();
    assert_eq!(failure.diagnostics.len(), 1);
    let diagnostic = &failure.diagnostics[0];
    assert_eq!(
        diagnostic.message,
        "object size exceeds the Cytlus limit of 9223372036854775807 bytes"
    );
    assert_eq!(
        single.diagnostics,
        [Diagnostic::new(
            &diagnostic.message,
            Span::new(start, start + array.len())
        )]
    );
    let rendered = cytlus::diagnostic::render_in(&failure.sources, diagnostic);
    assert!(rendered.contains("hidden.cyt:1:24\n"), "{rendered}");
    assert_eq!(diagnostic.span.end - diagnostic.span.start, array.len());
}

fn assert_one_diagnostic_and_recovery(source: &str, message: &str, expected_start: usize) {
    let (program, diagnostics) = parse(source);
    assert_eq!(diagnostics.len(), 1, "{source:?}: {diagnostics:?}");
    assert!(
        diagnostics[0].message.contains(message),
        "{source:?}: {diagnostics:?}"
    );
    assert_eq!(diagnostics[0].span.start, expected_start);
    assert!(
        function_names(&program).contains(&"later"),
        "{source:?}: later declaration was lost"
    );
    let failure = compile(CompileInput {
        source_name: "root.cyt",
        source,
    })
    .expect_err("syntax errors must prevent C output");
    assert_eq!(failure.source_name, "root.cyt");
    assert_eq!(failure.diagnostics, diagnostics);
}

#[test]
fn imports_are_collected_in_order_and_declarations_default_to_the_root_module() {
    let (program, diagnostics) = parse("import a;\nimport b;\npub fn f() {}\nstruct S {}\n");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let names: Vec<_> = program
        .imports
        .iter()
        .map(|i| i.name.value.as_str())
        .collect();
    assert_eq!(names, ["a", "b"]);
    assert_eq!(program.functions[0].module.0, 0);
    assert!(program.functions[0].public.is_some());
    assert!(program.structs[0].public.is_none());
}

#[test]
fn an_import_after_another_declaration_is_one_diagnostic() {
    let source = "fn first() {}\nimport x;\nfn later() {}\n";
    assert_one_diagnostic_and_recovery(
        source,
        "`import` must come before",
        source.find("import").unwrap(),
    );
}

#[test]
fn an_import_without_a_semicolon_is_one_diagnostic() {
    let source = "import x\nfn later() {}\n";
    assert_one_diagnostic_and_recovery(source, "`;` after the import", source.find("fn").unwrap());
}

#[test]
fn an_import_with_an_extra_token_is_one_diagnostic() {
    let source = "import x y;\nfn later() {}\n";
    assert_one_diagnostic_and_recovery(source, "`;` after the import", source.find('y').unwrap());
}

#[test]
fn a_keyword_in_an_invalid_import_path_does_not_hide_the_next_import() {
    for (separator, tail) in [
        (".", "fn()"),
        (".", "struct {}"),
        (".", "enum {}"),
        ("::", "fn()"),
    ] {
        let root = format!("import data{separator}{tail};\nimport missing;");
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("root.cyt", &root);
        let failure = compile_program("root.cyt", &sources, TargetProfile::Hosted).unwrap_err();
        let missing = root.find("missing").unwrap();
        assert_eq!(
            failure.diagnostics,
            [
                Diagnostic::new(
                    format!("expected `;` after the import, found `{separator}`"),
                    Span::new(11, 11 + separator.len()),
                ),
                Diagnostic::new(
                    "module file `missing.cyt` was not found",
                    Span::new(missing, missing + "missing".len()),
                ),
            ],
            "{root}"
        );
    }
}

#[test]
fn an_import_without_an_identifier_is_one_diagnostic() {
    let source = "import 1;\nfn later() {}\n";
    assert_one_diagnostic_and_recovery(
        source,
        "a module name after `import`",
        source.find('1').unwrap(),
    );
}

#[test]
fn import_keyword_names_are_reported_once_and_recover() {
    for keyword in ["fn", "struct", "extern", "import"] {
        let source = format!("import {keyword};\nfn later() {{}}\n");
        assert_one_diagnostic_and_recovery(
            &source,
            &format!("expected a module name after `import`, found `{keyword}`"),
            7,
        );
    }
}

#[test]
fn import_keyword_tails_are_reported_once_and_preserve_following_declarations() {
    for keyword in ["fn", "struct", "extern", "import"] {
        for prefix in ["", "fn first() {}\n"] {
            for gap in [" ", "\n", " /* tail */ "] {
                let source = format!("{prefix}import x{gap}{keyword};\npub fn later() {{}}");
                let (message, start) = if prefix.is_empty() {
                    (
                        format!("expected `;` after the import, found `{keyword}`"),
                        8 + gap.len(),
                    )
                } else {
                    (
                        "`import` must come before all other top-level declarations".to_string(),
                        prefix.len(),
                    )
                };
                assert_one_diagnostic_and_recovery(&source, &message, start);
                let (program, diagnostics) = parse(&source);
                assert_eq!(
                    diagnostics[0].span.end,
                    start + if prefix.is_empty() { keyword.len() } else { 6 }
                );
                assert!(program.imports.is_empty());
                assert_eq!(
                    function_names(&program),
                    if prefix.is_empty() {
                        vec!["later"]
                    } else {
                        vec!["first", "later"]
                    }
                );
                assert!(program.functions.last().unwrap().public.is_some());
            }
        }
    }
}

#[test]
fn import_keyword_tail_recovery_preserves_independent_errors() {
    for prefix in ["", "fn first() {}\n"] {
        for import in [
            "import x\n",
            "import x fn;\n",
            "import fn;\n",
            "import 1;\n",
            "import x y;\n",
        ] {
            for declaration in [
                "fn () {}",
                "fn fn() {}",
                "struct fn {}",
                "fn;",
                "import;",
                "extern \"C\" fn fn();",
            ] {
                if import == "import x\n" && matches!(declaration, "fn;" | "import;") {
                    continue; // セミコロンの前のkeywordはimportの余分なtokenです。
                }
                let source = format!("{prefix}{import}{declaration}\nfn later() {{}}");
                let (program, diagnostics) = parse(&source);
                let (_, independent) = parse(&format!("{prefix}{declaration}"));
                assert_eq!(independent.len(), 1);
                assert_eq!(diagnostics.len(), 2, "{source}: {diagnostics:?}");
                assert_eq!(diagnostics[1].message, independent[0].message, "{source}");
                let offset = import.len();
                assert_eq!(
                    diagnostics[1].span,
                    Span::new(
                        offset + independent[0].span.start,
                        offset + independent[0].span.end
                    )
                );
                assert!(function_names(&program).contains(&"later"), "{source}");
            }
        }
    }
}

#[test]
fn import_keyword_recovery_does_not_reparse_extra_pub_tokens() {
    for extra in ["pub", "pub pub", "pub 1"] {
        let source = format!("import x {extra};\nfn later() {{}}\n");
        assert_one_diagnostic_and_recovery(&source, "`;` after the import", 9);
    }
}

#[test]
fn import_keyword_recovery_preserves_independent_declarations() {
    for prefix in [
        "import missing\n",
        "import missing.\n",
        "import missing::\n",
        "import\n",
        "import fn;\n",
        "import struct;\n",
        "import extern;\n",
        "import import;\n",
    ] {
        for declaration in [
            "pub fn later() {}",
            "fn later() {}",
            "#[export] pub fn later() {}",
            "struct Later { value: i32 }",
            "pub struct Later { value: i32 }",
            "#[repr(C)] pub struct Later { value: i32 }",
            "extern \"C\" fn later();",
            "import good;",
        ] {
            let source = format!("{prefix}{declaration}\n");
            let (actual, diagnostics) = parse(&source);
            let (expected, clean_diagnostics) = parse(declaration);
            assert!(clean_diagnostics.is_empty());
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert_eq!(
                function_names(&actual),
                function_names(&expected),
                "{source}"
            );
            assert_eq!(actual.structs.len(), expected.structs.len(), "{source}");
            assert_eq!(
                actual.extern_functions.len(),
                expected.extern_functions.len(),
                "{source}"
            );
            assert_eq!(actual.imports.len(), expected.imports.len(), "{source}");
            for (actual, expected) in actual
                .extern_functions
                .iter()
                .zip(&expected.extern_functions)
            {
                assert_eq!(actual.name.value, expected.name.value, "{source}");
            }
            for (actual, expected) in actual.imports.iter().zip(&expected.imports) {
                assert_eq!(actual.name.value, expected.name.value, "{source}");
            }
            for (actual, expected) in actual.functions.iter().zip(&expected.functions) {
                assert_eq!(
                    actual.public.is_some(),
                    expected.public.is_some(),
                    "{source}"
                );
                assert_eq!(
                    actual.export.is_some(),
                    expected.export.is_some(),
                    "{source}"
                );
            }
            for (actual, expected) in actual.structs.iter().zip(&expected.structs) {
                assert_eq!(actual.name.value, expected.name.value, "{source}");
                assert_eq!(
                    actual.public.is_some(),
                    expected.public.is_some(),
                    "{source}"
                );
                assert_eq!(
                    actual.repr_c.is_some(),
                    expected.repr_c.is_some(),
                    "{source}"
                );
            }
        }
    }
}

#[test]
fn import_keyword_recovery_keeps_pub_as_a_valid_module_name() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import pub; fn main() -> i32 { return pub.value(); }",
    );
    sources.add_file("pub.cyt", "pub fn value() -> i32 { return 0; }");
    compile_program("root.cyt", &sources, TargetProfile::Hosted)
        .expect("pub is a valid module name, not a keyword");
}

#[test]
fn import_keyword_recovery_reports_later_independent_errors() {
    let source = "import fn;\nfn later() { let = 1; }\n";
    let (_, diagnostics) = parse(source);
    assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    assert_eq!(diagnostics[0].span, Span::new(7, 9));
    let later_error = source.find('=').unwrap();
    assert_eq!(diagnostics[1].span, Span::new(later_error, later_error + 1));
}

#[test]
fn a_terminated_invalid_import_preserves_the_next_top_level_error() {
    let prefix = "import data.member;\n";
    for (declaration, message, offset) in [
        ("pub pub fn bad() {}", "duplicate `pub`", 4),
        (
            "pub extern \"C\" fn read();",
            "`pub` is not allowed before `extern`",
            0,
        ),
    ] {
        let (program, diagnostics) = parse(&format!("{prefix}{declaration}\nfn later() {{}}"));
        let start = prefix.len() + offset;
        assert_eq!(
            diagnostics,
            [
                Diagnostic::new(
                    "expected `;` after the import, found `.`",
                    Span::new(11, 12)
                ),
                Diagnostic::new(message, Span::new(start, start + 3)),
            ],
            "{declaration}"
        );
        assert!(function_names(&program).contains(&"later"));
    }
}

#[test]
fn import_cannot_be_used_as_an_identifier() {
    let source = "fn import() {}\nfn later() {}\n";
    let (program, diagnostics) = parse(source);
    let start = source.find("import").unwrap();
    assert_eq!(
        diagnostics,
        vec![Diagnostic::new(
            "expected a function name, found `import`",
            Span::new(start, start + "import".len()),
        )]
    );
    assert!(function_names(&program).contains(&"later"));
    let failure = compile(CompileInput {
        source_name: "root.cyt",
        source,
    })
    .expect_err("keywords cannot be function names");
    assert_eq!(failure.source_name, "root.cyt");
    assert_eq!(failure.diagnostics, diagnostics);
}

#[test]
fn pub_before_an_attribute_is_one_diagnostic() {
    assert_one_diagnostic_and_recovery(
        "pub #[export] fn f() {}\nfn later() {}\n",
        "`pub` must come after the attributes",
        0,
    );
}

#[test]
fn pub_before_extern_is_one_diagnostic() {
    assert_one_diagnostic_and_recovery(
        "pub extern \"C\" fn puts();\nfn later() {}\n",
        "`pub` is not allowed before `extern`",
        0,
    );
}

#[test]
fn a_duplicated_pub_is_one_diagnostic() {
    let source = "pub pub fn f() {}\nfn later() {}\n";
    assert_one_diagnostic_and_recovery(source, "duplicate `pub`", source.find("pub fn").unwrap());
}

#[test]
fn pub_after_attributes_is_accepted() {
    let (program, diagnostics) = parse("#[export] pub fn f() {}\n#[repr(C)] pub struct S {}\n");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert!(program.functions[0].export.is_some() && program.functions[0].public.is_some());
    assert!(program.structs[0].repr_c.is_some() && program.structs[0].public.is_some());
}

#[test]
fn pub_stays_usable_as_an_identifier() {
    let source =
        "fn pub(pub: i32) -> i32 { let q = pub; return q; }\nfn main() -> i32 { return pub(1); }\n";
    let (_, diagnostics) = parse(source);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
}

#[test]
fn a_member_access_in_an_if_condition_is_unchanged_without_an_import() {
    let (program, diagnostics) = parse("fn main() { if a.b {} }\n");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let Statement::Expression { expression, .. } = &program.functions[0].body.statements[0] else {
        panic!("expected an expression statement");
    };
    let Expression::If { condition, .. } = expression else {
        panic!("expected an if expression");
    };
    assert!(matches!(**condition, Expression::MemberAccess { .. }));
}

#[test]
fn only_an_import_name_makes_a_qualified_name() {
    let (program, diagnostics) = parse("import m;\nfn main() { m.f(); n.f(); }\n");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let call = |index: usize| {
        let Statement::Expression { expression, .. } = &program.functions[0].body.statements[index]
        else {
            panic!("expected an expression statement");
        };
        expression
    };
    assert!(matches!(call(0), Expression::Call { function, .. }
        if matches!(function.as_ref(), Expression::QualifiedName { module, name }
            if module.value == "m" && name.value == "f")));
    assert!(
        matches!(call(1), Expression::MethodCall { receiver, name, .. }
        if name.value == "f"
            && matches!(receiver.as_ref(), Expression::Identifier(name) if name.value == "n"))
    );
}

#[test]
fn a_qualified_struct_literal_keeps_its_qualifier() {
    let (program, diagnostics) = parse("import m;\nfn main() { let p = m.T { a: 1 }; }\n");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let Statement::Let { value, .. } = &program.functions[0].body.statements[0] else {
        panic!("expected a let statement");
    };
    let Expression::StructLiteral { module, name, .. } = value else {
        panic!("expected a struct literal");
    };
    assert_eq!(module.as_ref().map(|m| m.value.as_str()), Some("m"));
    assert_eq!(name.value, "T");
}

#[test]
fn qualified_call_succeeds_without_panicking() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import x;\nfn main() -> i32 { x.f(); return 0; }\n",
    );
    sources.add_file(
        "x.cyt",
        "pub fn f() -> i32 { return 0; }\npub struct T { a: i32 }\n",
    );
    let c = compile_program("root.cyt", &sources, TargetProfile::Hosted)
        .expect("qualified call compiles successfully");
    assert!(c.contains("f()"));
}

#[test]
fn missing_module_reports_diagnostic_with_searched_path() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import missing;\nfn main() -> i32 { return 0; }\n",
    );
    let failure = compile_program("root.cyt", &sources, TargetProfile::Hosted)
        .expect_err("expected failure for missing module");
    assert_eq!(failure.diagnostics.len(), 1);
    assert!(failure.diagnostics[0].message.contains("missing.cyt"));
    assert_eq!(failure.diagnostics[0].span, Span::new(7, 14));
}

#[test]
fn case_mismatch_fails_to_find_module() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import geometry;\nfn main() -> i32 { return 0; }\n",
    );
    sources.add_file("Geometry.cyt", "fn area() -> i32 { return 42; }\n");
    let failure = compile_program("root.cyt", &sources, TargetProfile::Hosted)
        .expect_err("expected failure for case mismatch");
    assert_eq!(failure.diagnostics.len(), 1);
    assert!(failure.diagnostics[0].message.contains("geometry.cyt"));
}

#[test]
fn entry_main_shadow_matrix_sources_generate_c() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "main.cyt",
        include_str!("modules/cases/entry_main_shadow/main.cyt"),
    );
    sources.add_file(
        "a.cyt",
        include_str!("modules/cases/entry_main_shadow/a.cyt"),
    );
    let c = compile_program("main.cyt", &sources, TargetProfile::Hosted)
        .expect("the module matrix fixture must generate C");
    assert!(c.contains("int main(void)"), "{c}");
    assert!(c.contains("i32 echo(i32 main)"), "{c}");
    assert!(!c.contains("cytlus_main"), "{c}");

    let flat = compile(CompileInput {
        source_name: "flat.cyt",
        source: include_str!("modules/cases/entry_main_shadow/flat.cyt"),
    })
    .expect("the flat matrix fixture must generate C");
    assert!(flat.contains("int main(void)"), "{flat}");
}

#[test]
fn root_read_does_not_require_an_exact_directory_entry() {
    struct RootSource;

    impl ModuleSource for RootSource {
        fn read(&self, dir: &str, file_name: &str) -> Result<String, String> {
            assert_eq!((dir, file_name), ("", "ROOT.cyt"));
            Ok("fn main() -> i32 { return 0; }".to_string())
        }

        fn exists_exact(&self, _dir: &str, _file_name: &str) -> bool {
            false
        }
    }

    let c = compile_program("ROOT.cyt", &RootSource, TargetProfile::Hosted)
        .expect("the root follows the source's read semantics");
    assert!(c.contains("int main(void)"), "{c}");
}

#[test]
fn root_read_error_preserves_the_given_path() {
    let root_path = r"directory\ROOT.cyt";
    let failure = compile_program(
        root_path,
        &InMemoryModuleSource::new(),
        TargetProfile::Hosted,
    )
    .expect_err("the root is missing");
    assert_eq!(failure.diagnostics.len(), 1);
    assert!(
        failure.diagnostics[0]
            .message
            .starts_with(&format!("could not read module file `{root_path}`:"))
    );
    assert_eq!(failure.diagnostics[0].span, Span::new(0, 0));
}

fn assert_root_cycle_with_case_insensitive_reads(root_path: &str) {
    struct CaseInsensitiveSource {
        files: InMemoryModuleSource,
        reads: std::cell::Cell<usize>,
    }

    impl ModuleSource for CaseInsensitiveSource {
        fn read(&self, dir: &str, file_name: &str) -> Result<String, String> {
            self.reads.set(self.reads.get() + 1);
            self.files.read(dir, &file_name.to_ascii_lowercase())
        }

        fn exists_exact(&self, dir: &str, file_name: &str) -> bool {
            self.files.exists_exact(dir, file_name)
        }
    }

    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", "import a; fn main() -> i32 { return 0; }");
    files.add_file("a.cyt", "import main;");
    let sources = CaseInsensitiveSource {
        files,
        reads: std::cell::Cell::new(0),
    };
    let failure = compile_program(root_path, &sources, TargetProfile::Hosted)
        .expect_err("expected failure for root cycle");
    assert_eq!(failure.diagnostics.len(), 1);
    assert!(
        failure.diagnostics[0]
            .message
            .starts_with("import cycle detected")
    );
    assert!(failure.diagnostics[0].message.ends_with(&format!(
        "{} -> a -> main",
        root_path.strip_suffix(".cyt").unwrap()
    )));
    let (file, local_span) = failure.sources.locate(failure.diagnostics[0].span);
    assert_eq!(file.display_path, "a.cyt");
    assert_eq!(local_span, Span::new(7, 11));
    assert_eq!(&file.source[local_span.start..local_span.end], "main");
    assert_eq!(failure.sources.files().len(), 2);
    assert_eq!(sources.reads.get(), 2);
}

#[test]
fn case_folded_root_cycle_reports_the_closing_import() {
    assert_root_cycle_with_case_insensitive_reads("MAIN.cyt");
}

#[test]
fn exact_case_root_cycle_reports_the_closing_import() {
    assert_root_cycle_with_case_insensitive_reads("main.cyt");
}

#[test]
fn rejected_qualified_value_and_assignment_report_only_the_declaration() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import a; fn main() { a.wrapping_bad; a.wrapping_bad = 1; }",
    );
    let module_source = "pub fn wrapping_bad() {}";
    sources.add_file("a.cyt", module_source);
    let failure = compile_program("root.cyt", &sources, TargetProfile::Hosted)
        .expect_err("reserved declarations must prevent C output");
    assert_eq!(failure.diagnostics.len(), 1, "{:?}", failure.diagnostics);
    let diagnostic = &failure.diagnostics[0];
    assert!(diagnostic.message.contains("reserved"), "{diagnostic:?}");
    assert!(!diagnostic.message.contains("undefined name"));
    let (file, span) = failure.sources.locate(diagnostic.span);
    assert_eq!(file.display_path, "a.cyt");
    let start = module_source.find("wrapping_bad").unwrap();
    assert_eq!(span, Span::new(start, start + "wrapping_bad".len()));
}

#[test]
fn invalid_module_name_reports_diagnostic() {
    for (invalid_name, expected_part) in [
        ("_foo", "valid module name"),
        ("str", "reserved"),
        ("Unit", "reserved"),
        ("int", "reserved"),
        ("wrapping_add", "reserved"),
    ] {
        let mut sources = InMemoryModuleSource::new();
        let src = format!("import {invalid_name};\nfn main() -> i32 {{ return 0; }}\n");
        sources.add_file("root.cyt", src);
        let failure = compile_program("root.cyt", &sources, TargetProfile::Hosted).expect_err(
            &format!("expected failure for invalid module name `{invalid_name}`"),
        );
        assert_eq!(failure.diagnostics.len(), 1, "failed for {invalid_name}");
        assert!(
            failure.diagnostics[0].message.contains(expected_part),
            "expected `{expected_part}` in `{}`",
            failure.diagnostics[0].message
        );
        assert_eq!(
            failure.diagnostics[0].span,
            Span::new(7, 7 + invalid_name.len()),
            "failed span for {invalid_name}"
        );
    }
}

#[test]
fn self_cycle_reports_diagnostic_with_cycle_path() {
    let mut sources = InMemoryModuleSource::new();
    let root_src = "import a;\nfn main() -> i32 { return 0; }\n";
    let a_src = "import a;\nfn a_func() -> i32 { return 1; }\n";
    sources.add_file("root.cyt", root_src);
    sources.add_file("a.cyt", a_src);
    let failure = compile_program("root.cyt", &sources, TargetProfile::Hosted)
        .expect_err("expected failure for self cycle");
    assert_eq!(failure.diagnostics.len(), 1);
    assert!(failure.diagnostics[0].message.contains("a -> a"));
    let (file, local_span) = failure.sources.locate(failure.diagnostics[0].span);
    assert_eq!(file.display_path, "a.cyt");
    assert_eq!(local_span, Span::new(7, 8));
    assert_eq!(
        failure.diagnostics[0].span,
        Span::new(root_src.len() + 1 + 7, root_src.len() + 1 + 8)
    );
}

#[test]
fn indirect_cycle_reports_diagnostic_with_cycle_path() {
    let mut sources = InMemoryModuleSource::new();
    let root_src = "import a;\nfn main() -> i32 { return 0; }\n";
    let a_src = "import b;\nfn a_func() -> i32 { return 1; }\n";
    let b_src = "import a;\nfn b_func() -> i32 { return 2; }\n";
    sources.add_file("root.cyt", root_src);
    sources.add_file("a.cyt", a_src);
    sources.add_file("b.cyt", b_src);
    let failure = compile_program("root.cyt", &sources, TargetProfile::Hosted)
        .expect_err("expected failure for indirect cycle");
    assert_eq!(failure.diagnostics.len(), 1);
    assert!(failure.diagnostics[0].message.contains("a -> b -> a"));
    let (file, local_span) = failure.sources.locate(failure.diagnostics[0].span);
    assert_eq!(file.display_path, "b.cyt");
    assert_eq!(local_span, Span::new(7, 8));
    let expected_start = root_src.len() + 1 + a_src.len() + 1 + 7;
    assert_eq!(
        failure.diagnostics[0].span,
        Span::new(expected_start, expected_start + 1)
    );
}

#[test]
fn root_cycle_reports_diagnostic_with_cycle_path() {
    let mut sources = InMemoryModuleSource::new();
    let main_src = "import a;\nfn main() -> i32 { return 0; }\n";
    let a_src = "import main;\nfn a_func() -> i32 { return 1; }\n";
    sources.add_file("main.cyt", main_src);
    sources.add_file("a.cyt", a_src);
    let failure = compile_program("main.cyt", &sources, TargetProfile::Hosted)
        .expect_err("expected failure for root cycle");
    assert_eq!(failure.diagnostics.len(), 1);
    assert!(failure.diagnostics[0].message.contains("main -> a -> main"));
    let (file, local_span) = failure.sources.locate(failure.diagnostics[0].span);
    assert_eq!(file.display_path, "a.cyt");
    assert_eq!(local_span, Span::new(7, 11));
    let expected_start = main_src.len() + 1 + 7;
    assert_eq!(
        failure.diagnostics[0].span,
        Span::new(expected_start, expected_start + 4)
    );
}

#[test]
fn diamond_import_loads_file_once_and_assigns_module_ids() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import a;\nimport b;\nfn main() -> i32 { return 0; }\n",
    );
    sources.add_file("a.cyt", "import c;\nfn a_func() -> i32 { return 1; }\n");
    sources.add_file("b.cyt", "import c;\nfn b_func() -> i32 { return 2; }\n");
    sources.add_file("c.cyt", "fn c_func() -> i32 { return 3; }\n");

    let loaded =
        load_program("root.cyt", &sources).expect("expected successful load for diamond import");
    let display_paths: Vec<_> = loaded
        .sources
        .files()
        .iter()
        .map(|f| f.display_path.as_str())
        .collect();
    assert_eq!(display_paths, ["root.cyt", "a.cyt", "c.cyt", "b.cyt"]);

    let get_mod = |name: &str| {
        loaded
            .program
            .functions
            .iter()
            .find(|f| f.name.value == name)
            .unwrap()
            .module
    };
    assert_eq!(get_mod("main").0, 0);
    assert_eq!(get_mod("a_func").0, 1);
    assert_eq!(get_mod("c_func").0, 2);
    assert_eq!(get_mod("b_func").0, 3);
}

#[test]
fn duplicate_import_in_one_file_reports_diagnostic_at_second_import() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import a;\nimport a;\nfn main() -> i32 { return 0; }\n",
    );
    sources.add_file("a.cyt", "fn a_func() -> i32 { return 1; }\n");
    let failure = compile_program("root.cyt", &sources, TargetProfile::Hosted)
        .expect_err("expected failure for duplicate import");
    assert_eq!(failure.diagnostics.len(), 1);
    assert!(
        failure.diagnostics[0]
            .message
            .contains("duplicate import `a`")
    );
    assert_eq!(failure.diagnostics[0].span, Span::new(17, 18));
}

#[test]
fn load_order_is_depth_first() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import a;\nimport b;\nfn main() -> i32 { return 0; }\n",
    );
    sources.add_file("a.cyt", "import c;\nfn a_func() -> i32 { return 1; }\n");
    sources.add_file("b.cyt", "import d;\nfn b_func() -> i32 { return 2; }\n");
    sources.add_file("c.cyt", "fn c_func() -> i32 { return 3; }\n");
    sources.add_file("d.cyt", "fn d_func() -> i32 { return 4; }\n");

    let loaded = load_program("root.cyt", &sources).expect("expected successful load");
    let paths: Vec<_> = loaded
        .sources
        .files()
        .iter()
        .map(|f| f.display_path.as_str())
        .collect();
    assert_eq!(paths, ["root.cyt", "a.cyt", "c.cyt", "b.cyt", "d.cyt"]);
}

#[test]
fn display_path_joins_root_directory_with_slash() {
    for prefix in ["nested/path/", r"nested\path\"] {
        let mut sources = InMemoryModuleSource::new();
        let root = format!("{prefix}root.cyt");
        sources.add_file(&root, "import a;\nfn main() -> i32 { return 0; }\n");
        sources.add_file(&format!("{prefix}a.cyt"), "fn invalid(\n");

        let failure = compile_program(&root, &sources, TargetProfile::Hosted)
            .expect_err("expected parse failure");
        let (file, local_span) = failure.sources.locate(failure.diagnostics[0].span);
        assert_eq!(file.display_path, "nested/path/a.cyt");
        assert!(local_span.start > 0);
    }
}

#[test]
fn lex_and_parse_diagnostics_suppress_semantic_diagnostics_and_are_ordered() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", "import a;\n@\nfn main() -> i32 { return 0; }\n");
    sources.add_file("a.cyt", "fn a_syntax(\n");

    let failure = compile_program("root.cyt", &sources, TargetProfile::Hosted)
        .expect_err("expected lex/parse failure");
    assert_eq!(failure.diagnostics.len(), 2);
    assert!(
        failure.diagnostics[0]
            .message
            .contains("unknown character `@`")
    );
    assert!(failure.diagnostics[1].message.contains("expected"));
    assert!(failure.diagnostics[0].span.start < failure.diagnostics[1].span.start);
}

#[test]
fn compile_with_import_reports_module_not_found() {
    let source = "import missing;\nfn main() -> i32 { return 0; }\n";
    let failure = compile(CompileInput {
        source_name: "root.cyt",
        source,
    })
    .expect_err("expected missing module diagnostic");
    assert_eq!(failure.diagnostics.len(), 1);
    assert!(failure.diagnostics[0].message.contains("missing.cyt"));
}

#[test]
fn source_input_reports_missing_imports_alongside_root_errors() {
    let prefix = "import missing;\n";
    for (tail, offset, len, message) in [
        ("@", 0, 1, "unknown character `@`"),
        ("pub pub fn f() {}", 4, 3, "duplicate `pub`"),
    ] {
        let source = format!("{prefix}{tail}");
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("root.cyt", &source);
        let start = prefix.len() + offset;
        let expected = [
            Diagnostic::new("module file `missing.cyt` was not found", Span::new(7, 14)),
            Diagnostic::new(message, Span::new(start, start + len)),
        ];
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let loaded = compile_program("root.cyt", &sources, profile).unwrap_err();
            assert_eq!(loaded.diagnostics, expected);
            let single = cytlus::compile_with_profile(
                CompileInput {
                    source_name: "root.cyt",
                    source: &source,
                },
                profile,
            )
            .unwrap_err();
            assert_eq!(single.diagnostics, expected);
        }
    }
}

#[test]
fn missing_root_file_failure_is_renderable() {
    let sources = InMemoryModuleSource::new();
    let failure = compile_program("missing_root.cyt", &sources, TargetProfile::Hosted)
        .expect_err("expected failure for missing root");
    assert_eq!(failure.diagnostics.len(), 1);
    let rendered = cytlus::diagnostic::render_in(&failure.sources, &failure.diagnostics[0]);
    assert!(
        rendered.contains("missing_root.cyt"),
        "expected rendered output to contain root path: {rendered}"
    );
}

#[test]
fn same_name_declarations_in_different_modules_are_accepted_in_validation() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import a;\nimport b;\nfn main() -> i32 { let p = a.Data { v: 1 }; let q = b.Data { v: 2 }; return 0; }\n",
    );
    sources.add_file(
        "a.cyt",
        "pub struct Data { v: i32 }\npub fn compute() -> i32 { return 1; }\n",
    );
    sources.add_file(
        "b.cyt",
        "pub struct Data { v: i32 }\npub fn compute() -> i32 { return 2; }\n",
    );
    let loaded = load_program("root.cyt", &sources).expect("load must succeed");
    let validated = cytlus::validated::validate_program(&loaded.program)
        .expect("validation must accept same names across modules");
    assert_eq!(validated.program().functions.len(), 3);
    assert_eq!(validated.program().structs.len(), 2);
}

#[test]
fn same_module_duplicate_function_is_rejected() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", "import a;\nfn main() -> i32 { return 0; }\n");
    sources.add_file(
        "a.cyt",
        "fn compute() -> i32 { return 1; }\nfn compute() -> i32 { return 2; }\n",
    );
    let loaded = load_program("root.cyt", &sources).expect("load must succeed");
    let diags = cytlus::validated::validate_program(&loaded.program)
        .expect_err("same-module duplicate function must be rejected");
    assert!(diags.iter().any(|d| {
        d.message
            .contains("duplicate function declaration `compute`")
    }));
}

#[test]
fn same_module_duplicate_struct_is_rejected() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", "import a;\nfn main() -> i32 { return 0; }\n");
    sources.add_file("a.cyt", "struct Data { a: i32 }\nstruct Data { b: i32 }\n");
    let loaded = load_program("root.cyt", &sources).expect("load must succeed");
    let diags = cytlus::validated::validate_program(&loaded.program)
        .expect_err("same-module duplicate struct must be rejected");
    assert!(
        diags
            .iter()
            .any(|d| d.message.contains("duplicate struct declaration `Data`"))
    );
}

#[test]
fn same_module_function_named_like_struct_is_rejected() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", "import a;\nfn main() -> i32 { return 0; }\n");
    sources.add_file(
        "a.cyt",
        "struct Point { x: i32 }\nfn Point() -> i32 { return 0; }\n",
    );
    let loaded = load_program("root.cyt", &sources).expect("load must succeed");
    let diags = cytlus::validated::validate_program(&loaded.program)
        .expect_err("function named like struct in same module must be rejected");
    assert!(
        diags
            .iter()
            .any(|d| d.message.contains("conflicts with struct name `Point`"))
    );
}

#[test]
fn cross_module_function_named_like_struct_is_accepted() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import a;\nimport b;\nfn main() -> i32 { return 0; }\n",
    );
    sources.add_file("a.cyt", "pub struct Point { x: i32 }\n");
    sources.add_file("b.cyt", "pub fn Point() -> i32 { return 0; }\n");
    let loaded = load_program("root.cyt", &sources).expect("load must succeed");
    cytlus::validated::validate_program(&loaded.program)
        .expect("cross-module same name must be accepted");
}

#[test]
fn same_module_param_named_like_struct_is_rejected() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", "import a;\nfn main() -> i32 { return 0; }\n");
    sources.add_file("a.cyt", "struct Point { x: i32 }\nfn f(Point: i32) {}\n");
    let loaded = load_program("root.cyt", &sources).expect("load must succeed");
    let diags = cytlus::validated::validate_program(&loaded.program)
        .expect_err("param named like struct in same module must be rejected");
    assert!(
        diags
            .iter()
            .any(|d| d.message.contains("conflicts with struct name `Point`"))
    );
}

#[test]
fn cross_module_param_named_like_struct_is_accepted() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import a;\nimport b;\nfn main() -> i32 { return 0; }\n",
    );
    sources.add_file("a.cyt", "pub struct Point { x: i32 }\n");
    sources.add_file("b.cyt", "fn f(Point: i32) {}\n");
    let loaded = load_program("root.cyt", &sources).expect("load must succeed");
    cytlus::validated::validate_program(&loaded.program)
        .expect("cross-module param named like struct must be accepted");
}

#[test]
fn unqualified_names_resolve_in_declaring_module() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import a;\nimport b;\nfn main() -> i32 { return 0; }\n",
    );
    sources.add_file(
        "a.cyt",
        "fn helper() -> i32 { return 1; }\npub fn run() -> i32 { return helper(); }\n",
    );
    sources.add_file(
        "b.cyt",
        "fn helper() -> i32 { return 2; }\npub fn run() -> i32 { return helper(); }\n",
    );
    let loaded = load_program("root.cyt", &sources).expect("load must succeed");
    cytlus::validated::validate_program(&loaded.program)
        .expect("unqualified calls in respective modules must validate");
}

#[test]
fn qualified_call_validates_and_records_function_id_and_generates_c() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import a;\nfn main() -> i32 { return a.compute(); }\n",
    );
    sources.add_file("a.cyt", "pub fn compute() -> i32 { return 42; }\n");
    let loaded = load_program("root.cyt", &sources).expect("load must succeed");
    let validated =
        cytlus::validated::validate_program(&loaded.program).expect("validation must succeed");

    let Statement::Return {
        return_value: Some(expr),
        ..
    } = &loaded.program.functions[0].body.statements[0]
    else {
        panic!("expected return statement");
    };
    let call_span = expr.span();
    assert!(validated.call_function_at(call_span).is_some());

    let c = compile_program("root.cyt", &sources, TargetProfile::Hosted)
        .expect("qualified call compiles successfully in 2.5");
    assert!(c.contains("compute"));
}

#[test]
fn qualified_call_never_resolves_to_intrinsic() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import a;\nfn main() -> i32 { return a.wrapping_add(1, 2); }\n",
    );
    sources.add_file("a.cyt", "pub fn dummy() {}\n");
    let loaded = load_program("root.cyt", &sources).expect("load must succeed");
    let diags = cytlus::validated::validate_program(&loaded.program)
        .expect_err("m.wrapping_add must not resolve to intrinsic");
    assert!(
        diags
            .iter()
            .any(|d| d.message.contains("undefined function `wrapping_add`"))
    );
}

#[test]
fn qualified_struct_literal_and_type_resolve_and_record_struct_id() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import a;\nfn inspect(p: a.Point) -> i32 { return p.x; }\nfn main() -> i32 { let pt = a.Point { x: 10, y: 20 }; return inspect(pt); }\n",
    );
    sources.add_file("a.cyt", "pub struct Point { x: i32, y: i32 }\n");
    let loaded = load_program("root.cyt", &sources).expect("load must succeed");
    let validated = cytlus::validated::validate_program(&loaded.program)
        .expect("qualified struct and type must validate");

    let Statement::Let { value, .. } = &loaded.program.functions[1].body.statements[0] else {
        panic!("expected let statement");
    };
    let lit_span = value.span();
    assert!(validated.struct_literal_at(lit_span).is_some());
}

#[test]
fn value_and_assignment_use_of_function_and_struct_gives_diagnostic() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "a.cyt",
        "pub fn f() -> i32 { return 0; }\npub struct S { x: i32 }\n",
    );

    // Value use of function
    {
        sources.add_file(
            "root.cyt",
            "import a;\nfn main() -> i32 { let v = a.f; return 0; }\n",
        );
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("value use of function must error");
        assert!(
            diags
                .iter()
                .any(|d| d.message.contains("function") && d.message.contains("not a value"))
        );
    }
    // Value use of struct
    {
        sources.add_file(
            "root.cyt",
            "import a;\nfn main() -> i32 { let v = a.S; return 0; }\n",
        );
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("value use of struct must error");
        assert!(
            diags
                .iter()
                .any(|d| d.message.contains("struct") && d.message.contains("not a value"))
        );
    }
    // Assignment to function
    {
        sources.add_file(
            "root.cyt",
            "import a;\nfn main() -> i32 { a.f = 1; return 0; }\n",
        );
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("assignment to function must error");
        assert!(diags.iter().any(|d| d.message.contains("function")));
    }
    // Assignment to struct
    {
        sources.add_file(
            "root.cyt",
            "import a;\nfn main() -> i32 { a.S = 1; return 0; }\n",
        );
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("assignment to struct must error");
        assert!(diags.iter().any(|d| d.message.contains("struct")));
    }
}

fn assert_one_root_diagnostic(
    sources: &mut InMemoryModuleSource,
    source: &str,
    message: &str,
    marker: &str,
) {
    sources.add_file("root.cyt", source);
    let failure = compile_program("root.cyt", sources, TargetProfile::Hosted)
        .expect_err("rejected input must prevent C output");
    assert_eq!(failure.diagnostics.len(), 1, "{:?}", failure.diagnostics);
    let diagnostic = &failure.diagnostics[0];
    assert_eq!(diagnostic.message, message);
    let (file, span) = failure.sources.locate(diagnostic.span);
    assert_eq!(file.display_path, "root.cyt");
    let start = source.find(marker).expect("diagnostic marker");
    assert_eq!(span, Span::new(start, start + marker.len()));
}

#[test]
fn undefined_variable_for_non_import_expression_and_unknown_module_for_type() {
    let mut sources = InMemoryModuleSource::new();
    assert_one_root_diagnostic(
        &mut sources,
        "fn main() -> i32 { let v = x.f; return 0; }\n",
        "undefined variable `x`",
        "x",
    );
    assert_one_root_diagnostic(
        &mut sources,
        "fn f(p: x.T) {}\nfn main() -> i32 { return 0; }\n",
        "unknown module `x`",
        "x",
    );
}

#[test]
fn no_reexport_transitive_module_is_unreachable() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("a.cyt", "import b;\npub fn dummy() {}\n");
    sources.add_file(
        "b.cyt",
        "pub fn f() -> i32 { return 0; }\npub struct T {}\n",
    );
    assert_one_root_diagnostic(
        &mut sources,
        "import a;\nfn main() -> i32 { let v = b.f; return 0; }\n",
        "undefined variable `b`",
        "b",
    );
    assert_one_root_diagnostic(
        &mut sources,
        "import a;\nfn check(p: b.T) {}\nfn main() -> i32 { return 0; }\n",
        "unknown module `b`",
        "b",
    );
}

#[test]
fn undefined_name_in_imported_module_reports_undefined() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("a.cyt", "pub fn dummy() {}\n");
    assert_one_root_diagnostic(
        &mut sources,
        "import a;\nfn main() -> i32 { a.missing(); return 0; }\n",
        "undefined function `missing`",
        "missing",
    );
    assert_one_root_diagnostic(
        &mut sources,
        "import a;\nfn main() -> i32 { let p = a.Missing { x: 1 }; return 0; }\n",
        "undefined struct `Missing`",
        "Missing",
    );
    assert_one_root_diagnostic(
        &mut sources,
        "import a;\nfn check(p: a.Missing) {}\nfn main() -> i32 { return 0; }\n",
        "undefined type name `Missing`",
        "a.Missing",
    );
}

#[test]
fn non_pub_function_call_in_imported_module_is_rejected_at_reference() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("a.cyt", "fn secret() -> i32 { return 1; }\n");
    sources.add_file(
        "root.cyt",
        "import a;\nfn main() -> i32 { return a.secret(); }\n",
    );
    let loaded = load_program("root.cyt", &sources).expect("load must succeed");
    let diags = cytlus::validated::validate_program(&loaded.program)
        .expect_err("non-pub function call must be rejected");
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(
        diags[0].message.contains("not public") && diags[0].message.contains("secret"),
        "{diags:?}"
    );

    let Statement::Return {
        return_value: Some(Expression::Call { function, .. }),
        ..
    } = &loaded.program.functions[0].body.statements[0]
    else {
        panic!("expected return call statement");
    };
    let Expression::QualifiedName { name, .. } = function.as_ref() else {
        panic!("expected qualified callee");
    };
    assert_eq!(diags[0].span, name.token.span);
    assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
}

#[test]
fn non_pub_struct_literal_and_type_in_imported_module_are_rejected_at_reference() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("a.cyt", "struct Secret { x: i32 }\n");

    {
        sources.add_file(
            "root.cyt",
            "import a;\nfn main() -> i32 { let s = a.Secret { x: 1 }; return s.x; }\n",
        );
        let loaded = load_program("root.cyt", &sources).expect("load must succeed");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("non-pub struct literal must be rejected");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0].message.contains("not public") && diags[0].message.contains("Secret"),
            "{diags:?}"
        );
        let Statement::Let { value, .. } = &loaded.program.functions[0].body.statements[0] else {
            panic!("expected let statement");
        };
        let Expression::StructLiteral { name, .. } = value else {
            panic!("expected struct literal");
        };
        assert_eq!(diags[0].span, name.token.span);
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }

    {
        sources.add_file(
            "root.cyt",
            "import a;\nfn check(s: a.Secret) -> i32 { return s.x; }\nfn main() -> i32 { return 0; }\n",
        );
        let loaded = load_program("root.cyt", &sources).expect("load must succeed");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("non-pub struct type annotation must be rejected");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0].message.contains("not public") && diags[0].message.contains("Secret"),
            "{diags:?}"
        );
        let param_type_span = loaded.program.functions[0].params[0].param_type.span();
        assert_eq!(diags[0].span, param_type_span);
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }
}

#[test]
fn non_pub_value_and_assignment_use_give_not_public_diagnostic() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "a.cyt",
        "fn secret() -> i32 { return 0; }\nstruct Hidden { x: i32 }\n",
    );

    {
        sources.add_file(
            "root.cyt",
            "import a;\nfn main() -> i32 { let v = a.secret; return 0; }\n",
        );
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("value use of non-pub function must error");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0].message.contains("not public") && diags[0].message.contains("secret"),
            "{diags:?}"
        );
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }

    {
        sources.add_file(
            "root.cyt",
            "import a;\nfn main() -> i32 { a.secret = 1; return 0; }\n",
        );
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("assignment to non-pub function must error");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0].message.contains("not public") && diags[0].message.contains("secret"),
            "{diags:?}"
        );
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }

    {
        sources.add_file(
            "root.cyt",
            "import a;\nfn main() -> i32 { let v = a.Hidden; return 0; }\n",
        );
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("value use of non-pub struct must error");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0].message.contains("not public") && diags[0].message.contains("Hidden"),
            "{diags:?}"
        );
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }

    {
        sources.add_file(
            "root.cyt",
            "import a;\nfn main() -> i32 { a.Hidden = 1; return 0; }\n",
        );
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("assignment to non-pub struct must error");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0].message.contains("not public") && diags[0].message.contains("Hidden"),
            "{diags:?}"
        );
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }
}

#[test]
fn pub_items_of_imported_module_are_referenceable() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "a.cyt",
        "pub fn add(x: i32, y: i32) -> i32 { return x + y; }\npub struct Pair { a: i32, b: i32 }\n",
    );
    sources.add_file(
        "root.cyt",
        "import a;\nfn main() -> i32 { let p = a.Pair { a: 10, b: 20 }; return a.add(p.a, p.b); }\n",
    );
    let loaded = load_program("root.cyt", &sources).expect("load must succeed");
    cytlus::validated::validate_program(&loaded.program).expect("pub items should validate");
}

#[test]
fn pub_fn_and_pub_struct_leaking_non_pub_struct_of_same_module_are_rejected() {
    let mut sources = InMemoryModuleSource::new();

    {
        sources.add_file(
            "a.cyt",
            "struct Secret { val: i32 }\npub fn leak_param(s: Secret) {}\n",
        );
        sources.add_file("root.cyt", "import a;\nfn main() -> i32 { return 0; }\n");
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("leaking param type must error");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0].message.contains("not public") && diags[0].message.contains("Secret"),
            "{diags:?}"
        );
        let expected_span = loaded.program.functions[1].params[0].param_type.span();
        assert_eq!(diags[0].span, expected_span);
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }

    {
        sources.add_file(
            "a.cyt",
            "struct Secret { val: i32 }\npub fn leak_ret() -> Secret { return Secret { val: 0 }; }\n",
        );
        sources.add_file("root.cyt", "import a;\nfn main() -> i32 { return 0; }\n");
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("leaking return type must error");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0].message.contains("not public") && diags[0].message.contains("Secret"),
            "{diags:?}"
        );
        let expected_span = loaded.program.functions[1]
            .return_type
            .as_ref()
            .unwrap()
            .span();
        assert_eq!(diags[0].span, expected_span);
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }

    {
        sources.add_file(
            "a.cyt",
            "struct Secret { val: i32 }\npub fn leak_arr(s: [Secret; 2]) {}\n",
        );
        sources.add_file("root.cyt", "import a;\nfn main() -> i32 { return 0; }\n");
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("leaking array param type must error");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0].message.contains("not public") && diags[0].message.contains("Secret"),
            "{diags:?}"
        );
        let expected_span = loaded.program.functions[1].params[0].param_type.span();
        assert_eq!(diags[0].span, expected_span);
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }

    {
        sources.add_file(
            "a.cyt",
            "struct Secret { val: i32 }\npub struct Container { s: Secret }\n",
        );
        sources.add_file("root.cyt", "import a;\nfn main() -> i32 { return 0; }\n");
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("leaking field type must error");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0].message.contains("not public") && diags[0].message.contains("Secret"),
            "{diags:?}"
        );
        let expected_span = loaded.program.structs[1].fields[0].field_type.span();
        assert_eq!(diags[0].span, expected_span);
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }

    {
        sources.add_file(
            "a.cyt",
            "struct Secret { val: i32 }\nfn internal(s: Secret) -> Secret { return s; }\nstruct InternalContainer { s: Secret }\n",
        );
        sources.add_file("root.cyt", "import a;\nfn main() -> i32 { return 0; }\n");
        let loaded = load_program("root.cyt", &sources).expect("load");
        cytlus::validated::validate_program(&loaded.program)
            .expect("internal use of non-pub struct should be accepted");
    }

    {
        sources.add_file(
            "a.cyt",
            "pub struct PublicData { val: i32 }\npub fn ok_fn(p: PublicData) -> PublicData { return p; }\npub struct OkContainer { p: PublicData }\n",
        );
        sources.add_file("root.cyt", "import a;\nfn main() -> i32 { return 0; }\n");
        let loaded = load_program("root.cyt", &sources).expect("load");
        cytlus::validated::validate_program(&loaded.program)
            .expect("pub using pub struct should be accepted");
    }
}

#[test]
fn values_of_unimported_struct_can_be_bound_passed_and_accessed_but_type_cannot_be_named() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("types.cyt", "pub struct Point { x: i32, y: i32 }\n");
    sources.add_file(
        "provider.cyt",
        "import types;\npub fn make(x: i32, y: i32) -> types.Point { return types.Point { x: x, y: y }; }\npub fn get_x(p: types.Point) -> i32 { return p.x; }\n",
    );

    {
        sources.add_file(
            "root.cyt",
            "import provider;\nfn main() -> i32 {\n    let mut p = provider.make(10, 20);\n    let x = p.x;\n    p.y = 30;\n    return provider.get_x(p);\n}\n",
        );
        let loaded = load_program("root.cyt", &sources).expect("load");
        cytlus::validated::validate_program(&loaded.program)
            .expect("unimported struct value operations must validate");
    }

    {
        sources.add_file(
            "root.cyt",
            "import provider;\nfn inspect(p: types.Point) {}\nfn main() -> i32 { return 0; }\n",
        );
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("naming unimported struct type must be rejected");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0].message.contains("unknown module `types`"),
            "{diags:?}"
        );
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }
}

#[test]
fn pub_in_root_accepted_with_no_effect_and_root_without_main_allowed() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "pub struct LocalData { x: i32 }\nstruct PrivateData { y: i32 }\npub fn leak(p: PrivateData) -> PrivateData { return p; }\npub struct Outer { p: PrivateData }\npub fn calc(d: LocalData) -> i32 { return d.x; }\n",
    );
    let loaded = load_program("root.cyt", &sources).expect("load");
    cytlus::validated::validate_program(&loaded.program)
        .expect("pub in root has no effect and root without main is allowed");
}

#[test]
fn top_level_declaration_param_and_local_named_like_import_are_rejected() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("geom.cyt", "pub fn dummy() {}\n");

    {
        sources.add_file(
            "root.cyt",
            "import geom;\nstruct geom { x: i32 }\nfn main() -> i32 { return 0; }\n",
        );
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("struct named like import must error");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0]
                .message
                .contains("conflicts with imported module `geom`"),
            "{diags:?}"
        );
        assert_eq!(diags[0].span, loaded.program.structs[0].name.token.span);
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }

    {
        sources.add_file(
            "root.cyt",
            "import geom;\nfn geom() {}\nfn main() -> i32 { return 0; }\n",
        );
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("fn named like import must error");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0]
                .message
                .contains("conflicts with imported module `geom`"),
            "{diags:?}"
        );
        assert_eq!(diags[0].span, loaded.program.functions[0].name.token.span);
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }

    {
        sources.add_file(
            "root.cyt",
            "import geom;\nextern \"C\" fn geom();\nfn main() -> i32 { return 0; }\n",
        );
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("extern fn named like import must error");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0]
                .message
                .contains("conflicts with imported module `geom`"),
            "{diags:?}"
        );
        assert_eq!(
            diags[0].span,
            loaded.program.extern_functions[0].name.token.span
        );
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }

    {
        sources.add_file(
            "root.cyt",
            "import geom;\nfn f(geom: i32) {}\nfn main() -> i32 { return 0; }\n",
        );
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("parameter named like import must error");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0]
                .message
                .contains("conflicts with imported module `geom`"),
            "{diags:?}"
        );
        assert_eq!(diags[0].span, loaded.program.functions[0].params[0].span());
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }

    {
        sources.add_file(
            "root.cyt",
            "import geom;\nfn main() -> i32 { let geom = 1; return 0; }\n",
        );
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("local variable named like import must error");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0]
                .message
                .contains("conflicts with imported module `geom`"),
            "{diags:?}"
        );
        let Statement::Let { name, .. } = &loaded.program.functions[0].body.statements[0] else {
            panic!("expected let statement");
        };
        assert_eq!(diags[0].span, name.token.span);
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }

    {
        sources.add_file(
            "root.cyt",
            "import geom;\nfn main() -> i32 { let mut geom = 1; return 0; }\n",
        );
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("mutable local variable named like import must error");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0]
                .message
                .contains("conflicts with imported module `geom`"),
            "{diags:?}"
        );
        let Statement::Let { name, .. } = &loaded.program.functions[0].body.statements[0] else {
            panic!("expected let statement");
        };
        assert_eq!(diags[0].span, name.token.span);
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }

    {
        sources.add_file(
            "other.cyt",
            "pub fn geom() -> i32 { return 0; }\npub fn f(geom: i32) -> i32 { let local_geom = 1; return geom + local_geom; }\n",
        );
        sources.add_file(
            "root.cyt",
            "import other;\nfn main() -> i32 { return 0; }\n",
        );
        let loaded = load_program("root.cyt", &sources).expect("load");
        cytlus::validated::validate_program(&loaded.program)
            .expect("module not importing geom can use the name freely");
    }
}

#[test]
fn function_named_main_in_non_root_module_is_rejected() {
    let mut sources = InMemoryModuleSource::new();

    {
        sources.add_file("a.cyt", "fn main() -> i32 { return 0; }\n");
        sources.add_file("root.cyt", "import a;\nfn main() -> i32 { return 0; }\n");
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("main in non-root module must be rejected");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0].message.contains("main") && diags[0].message.contains("non-root"),
            "{diags:?}"
        );
        assert_eq!(diags[0].span, loaded.program.functions[1].name.token.span);
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }

    {
        sources.add_file("a.cyt", "extern \"C\" fn main();\n");
        sources.add_file("root.cyt", "import a;\nfn main() -> i32 { return 0; }\n");
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("extern main in non-root module must be rejected");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(
            diags[0].message.contains("main") && diags[0].message.contains("non-root"),
            "{diags:?}"
        );
        assert_eq!(
            diags[0].span,
            loaded.program.extern_functions[0].name.token.span
        );
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }

    {
        sources.add_file("a.cyt", "pub fn dummy() {}\n");
        sources.add_file("root.cyt", "import a;\nfn main() -> i32 { return 0; }\n");
        let loaded = load_program("root.cyt", &sources).expect("load");
        cytlus::validated::validate_program(&loaded.program)
            .expect("root with main must be accepted");
    }

    {
        sources.add_file("a.cyt", "pub fn dummy() {}\n");
        sources.add_file("root.cyt", "import a;\nfn helper() -> i32 { return 0; }\n");
        let loaded = load_program("root.cyt", &sources).expect("load");
        cytlus::validated::validate_program(&loaded.program)
            .expect("root without main must be accepted");
    }
}

#[test]
fn extern_c_with_identical_signatures_in_different_modules_are_merged() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import a;\nextern \"C\" fn c_func(x: i32) -> i32;\nfn main() -> i32 { return 0; }\n",
    );
    sources.add_file("a.cyt", "extern \"C\" fn c_func(x: i32) -> i32;\n");
    let loaded = load_program("root.cyt", &sources).expect("load");
    let validated =
        cytlus::validated::validate_program(&loaded.program).expect("validation must succeed");

    let root_ext_id = cytlus::types::FunctionId(1);
    let a_ext_id = cytlus::types::FunctionId(2);
    assert!(!validated.is_merged_extern(root_ext_id));
    assert!(validated.is_merged_extern(a_ext_id));
    assert_eq!(validated.canonical_function(a_ext_id), root_ext_id);
}

#[test]
fn extern_c_with_identical_signatures_using_struct_across_modules_are_merged() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import a;\nextern \"C\" fn handle(p: a.Point);\nfn main() -> i32 { return 0; }\n",
    );
    sources.add_file(
        "a.cyt",
        "#[repr(C)] pub struct Point { x: i32, y: i32 }\nextern \"C\" fn handle(p: Point);\n",
    );
    let loaded = load_program("root.cyt", &sources).expect("load");
    let validated =
        cytlus::validated::validate_program(&loaded.program).expect("validation must succeed");

    let root_ext_id = cytlus::types::FunctionId(1);
    let a_ext_id = cytlus::types::FunctionId(2);
    assert!(!validated.is_merged_extern(root_ext_id));
    assert!(validated.is_merged_extern(a_ext_id));
    assert_eq!(validated.canonical_function(a_ext_id), root_ext_id);
}

#[test]
fn extern_c_with_differing_signatures_in_different_modules_are_rejected_at_later_declaration() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import a;\nextern \"C\" fn c_func(x: i32) -> i32;\nfn main() -> i32 { return 0; }\n",
    );
    sources.add_file("a.cyt", "extern \"C\" fn c_func(x: i64) -> i32;\n");
    let loaded = load_program("root.cyt", &sources).expect("load");
    let diags = cytlus::validated::validate_program(&loaded.program)
        .expect_err("differing signatures must fail");
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(
        diags[0].message.contains("conflicting signature")
            || diags[0].message.contains("signature"),
        "{diags:?}"
    );
    assert_eq!(
        diags[0].span,
        loaded.program.extern_functions[1].name.token.span
    );
    assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
}

#[test]
fn differing_signatures_with_different_struct_of_same_name_rejected_at_later_declaration() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import a;\n#[repr(C)] struct PointA { x: i32 }\nextern \"C\" fn handle(p: PointA);\nfn main() -> i32 { return 0; }\n",
    );
    sources.add_file(
        "a.cyt",
        "#[repr(C)] pub struct PointB { x: i32 }\nextern \"C\" fn handle(p: PointB);\n",
    );
    let loaded = load_program("root.cyt", &sources).expect("load");
    let diags = cytlus::validated::validate_program(&loaded.program)
        .expect_err("structs with same name in different modules are different types");
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(
        diags[0].message.contains("conflicting signature")
            || diags[0].message.contains("signature"),
        "{diags:?}"
    );
    assert_eq!(
        diags[0].span,
        loaded.program.extern_functions[1].name.token.span
    );
    assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
}

#[test]
fn extern_vs_export_with_same_name_is_rejected_at_later_declaration() {
    {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "root.cyt",
            "import a;\nextern \"C\" fn shared();\nfn main() -> i32 { return 0; }\n",
        );
        sources.add_file("a.cyt", "#[export] pub fn shared() {}\n");
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("extern vs export must error");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert_eq!(diags[0].span, loaded.program.functions[1].name.token.span);
        assert!(
            diags[0].message.contains("exported function")
                && diags[0].message.contains("external function"),
            "{diags:?}"
        );
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }

    {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "root.cyt",
            "import a;\n#[export] fn shared() {}\nfn main() -> i32 { return 0; }\n",
        );
        sources.add_file("a.cyt", "extern \"C\" fn shared();\n");
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("export vs extern must error");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert_eq!(
            diags[0].span,
            loaded.program.extern_functions[0].name.token.span
        );
        assert!(
            diags[0].message.contains("extern") && diags[0].message.contains("exported function"),
            "{diags:?}"
        );
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }
}

#[test]
fn export_vs_export_with_same_name_is_rejected_at_later_declaration() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import a;\n#[export] fn shared() {}\nfn main() -> i32 { return 0; }\n",
    );
    sources.add_file("a.cyt", "#[export] pub fn shared() {}\n");
    let loaded = load_program("root.cyt", &sources).expect("load");
    let diags = cytlus::validated::validate_program(&loaded.program)
        .expect_err("export vs export must error");
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].span, loaded.program.functions[2].name.token.span);
    assert!(
        diags[0].message.contains("exported function") && diags[0].message.contains("shared"),
        "{diags:?}"
    );
    assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
}

#[test]
fn repr_c_vs_repr_c_with_same_name_is_rejected_at_later_declaration() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import a;\n#[repr(C)] struct Point { x: i32 }\nfn main() -> i32 { return 0; }\n",
    );
    sources.add_file("a.cyt", "#[repr(C)] pub struct Point { x: i32 }\n");
    let loaded = load_program("root.cyt", &sources).expect("load");
    let diags = cytlus::validated::validate_program(&loaded.program)
        .expect_err("repr(C) vs repr(C) must error");
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].span, loaded.program.structs[1].name.token.span);
    assert!(
        diags[0].message.contains("`#[repr(C)]` struct `Point`"),
        "{diags:?}"
    );
    assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
}

#[test]
fn repr_c_vs_fixed_function_with_same_name_is_rejected_at_later_declaration() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import a;\n#[repr(C)] struct Collide { x: i32 }\nfn main() -> i32 { return 0; }\n",
    );
    sources.add_file("a.cyt", "extern \"C\" fn Collide();\n");
    let loaded = load_program("root.cyt", &sources).expect("load");
    let diags = cytlus::validated::validate_program(&loaded.program)
        .expect_err("repr(C) vs extern must error");
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(
        diags[0].span,
        loaded.program.extern_functions[0].name.token.span
    );
    assert_eq!(
        diags[0].message,
        "extern \"C\" function `Collide` conflicts with a `#[repr(C)]` struct of the same name"
    );
    assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
}

#[test]
fn fixed_names_31_char_exact_names_across_modules_are_rejected_at_later_declaration() {
    let name = "abcdefghijklmnopqrstuvwxyzabcde";

    // 5a. repr(C) vs extern 31-char collision
    {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "root.cyt",
            format!(
                "import a;\n#[repr(C)] struct {name} {{ x: i32 }}\nfn main() -> i32 {{ return 0; }}\n"
            ),
        );
        sources.add_file("a.cyt", format!("extern \"C\" fn {name}();\n"));
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("31-char collision must error");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert_eq!(
            diags[0].span,
            loaded.program.extern_functions[0].name.token.span
        );
        assert_eq!(
            diags[0].message,
            format!(
                "extern \"C\" function `{name}` conflicts with a `#[repr(C)]` struct of the same name"
            )
        );
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }

    // 5b. extern vs repr(C) 31-char collision
    {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "root.cyt",
            format!("import a;\nextern \"C\" fn {name}();\nfn main() -> i32 {{ return 0; }}\n"),
        );
        sources.add_file(
            "a.cyt",
            format!("#[repr(C)] pub struct {name} {{ x: i32 }}\n"),
        );
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("31-char collision must error");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert_eq!(diags[0].span, loaded.program.structs[0].name.token.span);
        assert_eq!(
            diags[0].message,
            format!(
                "`#[repr(C)]` struct `{name}` conflicts with an external function of the same name"
            )
        );
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }

    // 5c. repr(C) vs export 31-char collision
    {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "root.cyt",
            format!(
                "import a;\n#[repr(C)] struct {name} {{ x: i32 }}\nfn main() -> i32 {{ return 0; }}\n"
            ),
        );
        sources.add_file("a.cyt", format!("#[export] pub fn {name}() {{}}\n"));
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("31-char collision must error");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert_eq!(diags[0].span, loaded.program.functions[1].name.token.span);
        assert_eq!(
            diags[0].message,
            format!(
                "exported function `{name}` conflicts with a `#[repr(C)]` struct of the same name"
            )
        );
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }

    // 5d. export vs repr(C) 31-char collision
    {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "root.cyt",
            format!("import a;\n#[export] fn {name}() {{}}\nfn main() -> i32 {{ return 0; }}\n"),
        );
        sources.add_file(
            "a.cyt",
            format!("#[repr(C)] pub struct {name} {{ x: i32 }}\n"),
        );
        let loaded = load_program("root.cyt", &sources).expect("load");
        let diags = cytlus::validated::validate_program(&loaded.program)
            .expect_err("31-char collision must error");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert_eq!(diags[0].span, loaded.program.structs[0].name.token.span);
        assert_eq!(
            diags[0].message,
            format!(
                "`#[repr(C)]` struct `{name}` conflicts with an exported function of the same name"
            )
        );
        assert!(compile_program("root.cyt", &sources, TargetProfile::Hosted).is_err());
    }
}

#[test]
fn ordinary_declarations_in_other_module_do_not_collide_with_fixed_names() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import a;\nextern \"C\" fn foo();\n#[repr(C)] struct Point { x: i32 }\nfn main() -> i32 { return 0; }\n",
    );
    sources.add_file(
        "a.cyt",
        "pub fn foo_more() {}\npub struct Point_more { x: i32 }\n",
    );
    let loaded = load_program("root.cyt", &sources).expect("load");
    cytlus::validated::validate_program(&loaded.program)
        .expect("ordinary declarations in other modules do not collide with fixed names");
}

fn compile_c_with_gcc_and_clang(c_code: &str, test_name: &str) {
    let out_dir = std::path::Path::new("target/test_c_task25").join(test_name);
    std::fs::create_dir_all(&out_dir).expect("create test c dir");
    let c_file = out_dir.join("generated.c");
    let o_gcc = out_dir.join("gcc_out.o");
    let o_clang = out_dir.join("clang_out.o");
    std::fs::write(&c_file, c_code).expect("write generated c");

    let gcc_status = std::process::Command::new("gcc")
        .args([
            "-std=c11",
            "-c",
            c_file.to_str().unwrap(),
            "-o",
            o_gcc.to_str().unwrap(),
        ])
        .status()
        .expect("run gcc");
    assert!(
        gcc_status.success(),
        "gcc compilation failed for {test_name}:\n{c_code}"
    );

    let clang_status = std::process::Command::new("clang")
        .args([
            "-std=c11",
            "-c",
            c_file.to_str().unwrap(),
            "-o",
            o_clang.to_str().unwrap(),
        ])
        .status()
        .expect("run clang");
    assert!(
        clang_status.success(),
        "clang compilation failed for {test_name}:\n{c_code}"
    );
}

#[test]
fn same_named_functions_and_structs_in_different_modules() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        r#"import a;
import b;
fn main() -> i32 {
    let s1 = a.get_dup();
    let s2 = b.get_dup();
    return a.duplicate_name() + b.duplicate_name() + s1.a + s2.a;
}
"#,
    );
    sources.add_file(
        "a.cyt",
        r#"pub struct DupStruct { a: i32 }
pub fn duplicate_name() -> i32 { return 1; }
pub fn get_dup() -> DupStruct { return DupStruct { a: 10 }; }
"#,
    );
    sources.add_file(
        "b.cyt",
        r#"pub struct DupStruct { a: i32 }
pub fn duplicate_name() -> i32 { return 2; }
pub fn get_dup() -> DupStruct { return DupStruct { a: 20 }; }
"#,
    );
    let c_code = compile_program("root.cyt", &sources, TargetProfile::Hosted)
        .expect("compile same named functions and structs");
    compile_c_with_gcc_and_clang(&c_code, "same_named_functions_and_structs");
}

#[test]
fn root_ordinary_fn_vs_module_extern_and_export_of_same_name() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        r#"import a;
import b;
fn shared_export() -> i32 { return 10; }
fn shared_extern() -> i32 { return 20; }
fn main() -> i32 {
    return shared_export() + shared_extern() + a.shared_export() + b.call_ext();
}
"#,
    );
    sources.add_file(
        "a.cyt",
        r#"#[export]
pub fn shared_export() -> i32 { return 100; }
"#,
    );
    sources.add_file(
        "b.cyt",
        r#"extern "C" fn shared_extern() -> i32;
pub fn call_ext() -> i32 { return shared_extern(); }
"#,
    );
    let c_code = compile_program("root.cyt", &sources, TargetProfile::Hosted)
        .expect("compile root ordinary vs module fixed");
    compile_c_with_gcc_and_clang(&c_code, "root_ordinary_vs_module_fixed");
}

#[test]
fn module_repr_c_struct_vs_root_struct_of_same_name() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        r#"import a;
struct Config { mode: i32 }
fn main() -> i32 {
    let c1 = Config { mode: 1 };
    let c2 = a.Config { mode: 2 };
    return c1.mode + c2.mode;
}
"#,
    );
    sources.add_file(
        "a.cyt",
        r#"#[repr(C)]
pub struct Config { mode: i32 }
"#,
    );
    let c_code = compile_program("root.cyt", &sources, TargetProfile::Hosted)
        .expect("compile module repr_c vs root struct");
    compile_c_with_gcc_and_clang(&c_code, "module_repr_c_vs_root_struct");
}

#[test]
fn root_local_or_param_named_like_module_declarations() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        r#"import geometry;
import service;
fn test_params(area: i32, Point: i32, ping: i32, Status: i32) -> i32 {
    let p = geometry.Point { x: Point, y: area };
    return geometry.area() + service.ping() + p.x + p.y + ping + Status;
}
fn test_locals() -> i32 {
    let area = 5;
    let Point = 6;
    let ping = 7;
    let Status = 8;
    let p = geometry.Point { x: Point, y: area };
    return geometry.area() + service.ping() + p.x + p.y + ping + Status;
}
fn main() -> i32 {
    return test_params(1, 2, 3, 4) + test_locals();
}
"#,
    );
    sources.add_file(
        "geometry.cyt",
        r#"pub struct Point { x: i32, y: i32 }
pub fn area() -> i32 { return 42; }
"#,
    );
    sources.add_file(
        "service.cyt",
        r#"#[export]
pub fn ping() -> i32 { return 1; }
#[repr(C)]
pub struct Status { code: i32 }
"#,
    );
    let c_code = compile_program("root.cyt", &sources, TargetProfile::Hosted)
        .expect("compile root local/param named like module decls");
    compile_c_with_gcc_and_clang(&c_code, "root_local_or_param_named_like_module_decls");
}

#[test]
fn struct_used_across_modules_definition_order() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        r#"import a;
import b;
fn main() -> i32 {
    let o = b.Outer { inner: a.Inner { val: 99 } };
    return o.inner.val;
}
"#,
    );
    sources.add_file(
        "a.cyt",
        r#"pub struct Inner { val: i32 }
"#,
    );
    sources.add_file(
        "b.cyt",
        r#"import a;
pub struct Outer { inner: a.Inner }
"#,
    );
    let c_code = compile_program("root.cyt", &sources, TargetProfile::Hosted)
        .expect("compile struct used across modules");
    compile_c_with_gcc_and_clang(&c_code, "struct_used_across_modules_definition_order");
}

#[test]
fn merged_same_signature_externs_emit_single_prototype() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        r#"import a;
import b;
fn main() -> i32 {
    return a.call_ext(1) + b.call_ext(2);
}
"#,
    );
    sources.add_file(
        "a.cyt",
        r#"extern "C" fn common_extern(x: i32) -> i32;
pub fn call_ext(x: i32) -> i32 { return common_extern(x); }
"#,
    );
    sources.add_file(
        "b.cyt",
        r#"extern "C" fn common_extern(x: i32) -> i32;
pub fn call_ext(x: i32) -> i32 { return common_extern(x); }
"#,
    );
    let c_code = compile_program("root.cyt", &sources, TargetProfile::Hosted)
        .expect("compile merged externs");
    assert_eq!(
        c_code.matches("common_extern").count(),
        3,
        "single prototype emitted for merged externs"
    );
    compile_c_with_gcc_and_clang(&c_code, "merged_same_signature_externs");
}
