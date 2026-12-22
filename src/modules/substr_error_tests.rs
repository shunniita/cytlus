use super::*;

fn load(source: &str) -> (LoadedProgram, Option<BundledStd>) {
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    let (loaded, std, _) = load_with_recovery("main.cyt", &files).unwrap();
    (loaded, std)
}

#[test]
fn substr_error_retained_for_declarations_patterns_expressions_and_failure_names() {
    for import in ["", "import std; "] {
        for item in [
            "fn f(e: std.SubstrError) {}",
            "fn f() -> std.SubstrError { return g(); }",
            "struct S { e: std.SubstrError }",
            "enum E { A(std.SubstrError) }",
            r#"extern "C" fn f() -> std.SubstrError;"#,
            "trait T { fn f(p: Self) -> std.SubstrError; }",
            "impl T for std.SubstrError { fn f(p: Self) {} }",
            "const E: std.SubstrError = g();",
            "const N: i32 = g::<std.SubstrError>();",
            "struct S { a: [i32; g::<std.SubstrError>()] }",
            "fn f() { g::<Box<Pair<i32, std.SubstrError>>>(); }",
            "fn f() { let e: std.SubstrError = g(); }",
            "fn f() { let e = std.SubstrError::OutOfRange(); }",
            "fn f() { let e = std.SubstrError; }",
            "fn f(x: i32) { match (x) { std.SubstrError::NotBoundary() => {} } }",
            "fn f() { let g = fn(e: std.SubstrError) -> i32 { return 0; }; }",
            "fn f() { let e = 0 as std.SubstrError; }",
            "fn f() { if let t = s[0..1] {} else error {} }",
            "fn f() { defer { if let t = s[0..1] {} else error {} } }",
            "fn f() { if let t = s[0..1] { if let u = t[0..1] {} else e {} } else {} }",
            "fn f() { if let t = s[0..1] {} else { if let u = s[0..1] {} else e {} } }",
        ] {
            let (loaded, std) = load(&format!("{import}{item}"));
            let std = std.expect(item);
            let error = loaded
                .program
                .enums
                .iter()
                .find(|e| e.name.value == "SubstrError")
                .expect(item);
            assert_eq!(error.module, std.module, "{item}");
            assert!(error.public.is_some());
            assert_eq!(
                error
                    .variants
                    .iter()
                    .map(|v| v.name.value.as_str())
                    .collect::<Vec<_>>(),
                ["OutOfRange", "NotBoundary"]
            );
            assert!(error.variants.iter().all(|v| v.payload.is_empty()));
            let (file, span) = loaded.sources.locate(error.name.token.span);
            assert_eq!(file.display_path, "<cytlus:std>");
            assert_eq!(&file.source[span.start..span.end], "SubstrError");
        }
    }
}

#[test]
fn substr_error_omitted_without_use_including_explicit_import() {
    for import in ["", "import std; "] {
        for item in [
            "fn f() {}",
            "fn f() { if let t = s[0..1] {} else {} }",
            "fn f() { if let t = strview::from_utf8(b) {} else {} }",
            "fn f(x: strview) {}",
            "fn f() { let x = std.min(1, 2); }",
            "enum SubstrError { Local } fn f() {}",
            "// std.SubstrError\nfn f() {}",
            r#"fn f() { let x = "std.SubstrError"; }"#,
        ] {
            let (loaded, std) = load(&format!("{import}{item}"));
            assert!(
                !loaded
                    .program
                    .enums
                    .iter()
                    .any(|e| e.name.value == "SubstrError"
                        && std.is_some_and(|s| e.module == s.module)),
                "{item}"
            );
        }
    }
}

#[test]
fn substr_error_failure_in_dependency_imports_std() {
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", "import other; fn main() {}");
    files.add_file(
        "other.cyt",
        "fn unused() { if let t = s[0..1] {} else e {} }",
    );
    let (loaded, std, _) = load_with_recovery("main.cyt", &files).unwrap();
    let std = std.unwrap();
    assert_eq!(
        loaded
            .program
            .enums
            .iter()
            .filter(|e| e.name.value == "SubstrError" && e.module == std.module)
            .count(),
        1
    );
    assert!(
        loaded
            .program
            .imports
            .iter()
            .any(|i| i.module == ModuleId(1) && i.target_module == std.module)
    );
}
