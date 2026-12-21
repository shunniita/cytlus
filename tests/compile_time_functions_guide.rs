use cytlus::modules::InMemoryModuleSource;
use cytlus::{CompileInput, TargetProfile, compile_program, compile_with_profile};

fn guide() -> &'static str {
    include_str!("../docs/LANGUAGE_SPEC.md")
        .split("<!-- ctfe-guide: shared -->")
        .nth(1)
        .expect("the executable guide must exist")
        .split("```cytlus")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap()
        .trim()
}

#[test]
fn executable_guide_uses_both_public_apis_and_profiles() {
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let single = compile_with_profile(
            CompileInput {
                source_name: "guide.cyt",
                source: guide(),
            },
            profile,
        )
        .unwrap();
        let mut modules = InMemoryModuleSource::new();
        modules.add_file("guide.cyt", guide());
        let multiple = compile_program("guide.cyt", &modules, profile).unwrap();
        assert_eq!(single, multiple);
        assert!(single.contains("cells(r, c)"), "{single}");
        // `choose` is reached only from a constant, so no runtime function is emitted for it.
        assert!(!single.contains("choose("), "{single}");
        assert!(!single.contains("CAPACITY"), "{single}");
    }
}

#[test]
fn guide_failure_points_to_the_imported_unicode_source_expression() {
    let source = "// 寸法の誤り\nstruct Buffer { data: [i32; (0)] }\n";
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let single = compile_with_profile(
            CompileInput {
                source_name: "support.cyt",
                source,
            },
            profile,
        )
        .unwrap_err();
        let mut modules = InMemoryModuleSource::new();
        modules.add_file("main.cyt", "import support;");
        modules.add_file("support.cyt", source);
        let multiple = compile_program("main.cyt", &modules, profile).unwrap_err();
        assert_eq!(single.diagnostics.len(), 1);
        assert_eq!(multiple.diagnostics.len(), 1);
        let diagnostic = &single.diagnostics[0];
        assert_eq!(
            diagnostic.message,
            "an array type cannot declare zero elements"
        );
        assert_eq!(&source[diagnostic.span.start..diagnostic.span.end], "(0)");
        let (file, span) = multiple.sources.locate(multiple.diagnostics[0].span);
        assert!(file.display_path.ends_with("support.cyt"));
        assert_eq!(multiple.diagnostics[0].message, diagnostic.message);
        assert_eq!(span, diagnostic.span);
        assert_eq!(&file.source[span.start..span.end], "(0)");
    }
}
