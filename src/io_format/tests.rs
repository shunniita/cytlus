use super::*;
use crate::TargetProfile;
use crate::modules::{InMemoryModuleSource, load_program};

fn load(source: &str) -> LoadedProgram {
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    load_program("main.cyt", &files).unwrap()
}

fn span(source: &str, text: &str) -> Span {
    let start = source.find(text).unwrap();
    Span::new(start, start + text.len())
}

#[test]
fn collects_plans_by_call_span_including_nested_bodies() {
    let source = r#"import io;
        fn f<T>(x: T) {
            io.printf("ok%%");
            let g = fn() -> i32 { io.sprintf(&mut b, "%d", 42); return 0; };
            io.print("ignored");
            let p = io.printf;
        }"#;
    let calls = FormatCalls::collect(&load(source));
    assert_eq!(calls.entries.len(), 2);
    let print = span(source, r#"io.printf("ok%%")"#);
    let buffer = span(source, r#"io.sprintf(&mut b, "%d", 42)"#);
    assert_eq!(
        calls.get(print),
        Some(&Ok(FormatPlan {
            kind: FormatKind::Print,
            pieces: vec![Piece::Literal(b"ok%".to_vec())],
        }))
    );
    let plan = calls.get(buffer).unwrap().as_ref().unwrap();
    assert_eq!(plan.kind, FormatKind::Buffer);
    assert!(matches!(
        &plan.pieces[..],
        [Piece::Convert { argument: 0, .. }]
    ));
    assert_eq!(calls.get(span(source, "io.printf")), None);
}

#[test]
fn records_one_reusable_diagnostic_at_the_offending_span() {
    for (call, target, message) in [
        (
            "io.printf::<i32>()",
            "<i32>",
            "`printf` does not accept type arguments",
        ),
        (
            "io.sprintf::<u8>(buf, fmt)",
            "<u8>",
            "`sprintf` does not accept type arguments",
        ),
        (
            "io.printf()",
            "io.printf()",
            "`printf` requires a format string",
        ),
        (
            "io.sprintf(&mut b)",
            "io.sprintf(&mut b)",
            "`sprintf` requires a format string",
        ),
        (
            "io.sprintf(b, fmt)",
            "fmt",
            "format must be a string literal",
        ),
        (
            r#"io.sprintf(b, "%#s")"#,
            "#",
            "flag `#` is not allowed with `%s`",
        ),
        (
            r#"io.printf("%4096d")"#,
            "4096",
            "format width exceeds 4095",
        ),
        (
            r#"io.printf("%d")"#,
            r#"io.printf("%d")"#,
            "expected 1 format argument, found 0",
        ),
        (r#"io.printf("\n%q")"#, "q", "unknown format conversion `q`"),
        (
            r#"io.printf("%% %d %s", 1)"#,
            r#"io.printf("%% %d %s", 1)"#,
            "expected 2 format arguments, found 1",
        ),
        (
            r#"io.sprintf(b, "%%", 1)"#,
            r#"io.sprintf(b, "%%", 1)"#,
            "expected 0 format arguments, found 1",
        ),
    ] {
        let source = format!("import io; fn f() {{ {call}; }}");
        let calls = FormatCalls::collect(&load(&source));
        assert_eq!(calls.entries.len(), 1, "{call}");
        let key = span(&source, call);
        let expected = Err(Diagnostic::new(message, span(&source, target)));
        assert_eq!(calls.get(key), Some(&expected), "{call}");
        assert_eq!(calls.get(key), Some(&expected), "{call}");
    }
}

#[test]
fn matches_import_targets_in_the_callers_module() {
    let source = r#"import io; import other; fn f() { other.printf("ok"); io.printf("no"); }"#;
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    files.add_file("other.cyt", "import io; fn g() { io.printf(); }");
    let mut loaded = load_program("main.cyt", &files).unwrap();
    let imports = &mut loaded.program.imports;
    let io = loaded.bundled_io_module.unwrap();
    let other = imports[1].target_module;
    imports[0].target_module = other;
    imports[1].target_module = io;
    let calls = FormatCalls::collect(&loaded);
    assert_eq!(calls.entries.len(), 2);
    assert!(
        calls
            .get(span(source, r#"other.printf("ok")"#))
            .unwrap()
            .is_ok()
    );
    assert!(calls.get(span(source, r#"io.printf("no")"#)).is_none());
}

#[test]
fn no_bundled_io_means_no_entries() {
    let mut files = InMemoryModuleSource::new();
    files.add_file(
        "main.cyt",
        "import io; fn f() { io.printf(); io.sprintf(); }",
    );
    files.add_file("io.cyt", "pub fn printf() {} pub fn sprintf() {}");
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let (loaded, _) =
            crate::iterator_syntax::resolve_modules("main.cyt", &files, profile).unwrap();
        assert_eq!(loaded.bundled_io_module, None);
        assert!(FormatCalls::collect(&loaded).entries.is_empty());
    }
}

fn assert_adds_error(mut loaded: LoadedProgram) {
    let before = loaded.program.enums.clone();
    add_sprintf_error(&mut loaded);
    assert_eq!(
        loaded.program.enums.len(),
        before.len() + 1,
        "{}",
        loaded.sources.files()[0].source
    );
    let (error, original) = loaded.program.enums.split_last().unwrap();
    assert_eq!(original, before);
    assert_eq!(Some(error.module), loaded.bundled_io_module);
    assert!(error.public.is_some());
    assert_eq!(error.name.value, "SprintfError");
    assert!(error.type_parameters.is_empty());
    assert_eq!(error.variants.len(), 1);
    assert_eq!(error.variants[0].name.value, "BufferTooSmall");
    assert!(error.variants[0].payload.is_empty());
}

#[test]
fn adds_error_for_each_declaration_and_body_reference() {
    for item in [
        "enum E { A(io.SprintfError) }",
        "fn f(x: i32) { match (x) { io.SprintfError::BufferTooSmall() => {} } }",
        "fn f(e: io.SprintfError) {}",
        "fn f() -> io.SprintfError { return g(); }",
        "fn f() { g::<Box<Pair<i32, io.SprintfError>>>(); }",
        "fn f() { io.sprintf(&mut b, \"ok\"); }",
        "fn f() { io.sprintf::<i32>(); }",
        "fn f() { io.sprintf(); io.sprintf(); }",
        "fn f() { let e = io.SprintfError::BufferTooSmall(); }",
        "fn f() { let e = io.SprintfError; }",
        "extern \"C\" fn f() -> io.SprintfError;",
        "fn f() { let e: io.SprintfError = g(); }",
        "const E: io.SprintfError = g();",
        "const N: i32 = g::<io.SprintfError>();",
        "const N: i32 = io.sprintf();",
        "struct S { e: io.SprintfError }",
        "struct S { a: [i32; g::<io.SprintfError>()] }",
        "trait T { fn f(p: Self) -> io.SprintfError; }",
        "impl T for io.SprintfError { fn f(p: Self) {} }",
        "fn f() { let g = fn(e: io.SprintfError) -> i32 { return 0; }; }",
        "fn f() { let e = 0 as io.SprintfError; }",
        "fn f() { defer { io.sprintf(); } }",
    ] {
        assert_adds_error(load(&format!("import io; {item}")));
    }
}

#[test]
fn resolves_error_references_by_import_target() {
    let mut files = InMemoryModuleSource::new();
    files.add_file(
        "main.cyt",
        "import io; import other; fn f(x: other.SprintfError) {}",
    );
    files.add_file("other.cyt", "pub enum SprintfError { Other }");
    let mut loaded = load_program("main.cyt", &files).unwrap();
    let before = loaded.program.clone();
    add_sprintf_error(&mut loaded);
    assert_eq!(loaded.program, before);
    loaded.program.imports[1].target_module = loaded.bundled_io_module.unwrap();
    assert_adds_error(loaded);
}

#[test]
fn leaves_non_users_and_local_io_unchanged() {
    let mut local = InMemoryModuleSource::new();
    local.add_file(
        "main.cyt",
        "import io; fn f(e: io.SprintfError) { io.sprintf(); }",
    );
    local.add_file(
        "io.cyt",
        "pub enum SprintfError { Local } pub fn sprintf() {}",
    );
    for mut loaded in [
        load_program("main.cyt", &local).unwrap(),
        load("import io; enum SprintfError { Local } fn f() { io.printf(\"hi\"); }"),
        load("import io; fn f(x: io.Error) { let p = io.sprintf; checked_add(1, 2); }"),
    ] {
        let before = loaded.program.clone();
        let sources = loaded.sources.clone();
        add_sprintf_error(&mut loaded);
        assert_eq!(loaded.program, before);
        assert_eq!(loaded.sources, sources);
    }
}
