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
        calls
            .get(print)
            .map(|entry| entry.map(|helper| &helper.plan)),
        Some(Ok(&FormatPlan {
            kind: FormatKind::Print,
            pieces: vec![Piece::Literal(b"ok%".to_vec())],
        }))
    );
    let plan = &calls.get(buffer).unwrap().unwrap().plan;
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
        let expected = Diagnostic::new(message, span(&source, target));
        assert_eq!(calls.get(key), Some(Err(&expected)), "{call}");
        assert_eq!(calls.get(key), Some(Err(&expected)), "{call}");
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

fn load_with_std(source: &str) -> (LoadedProgram, BundledStd) {
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    let (loaded, std) = crate::modules::load_for_compilation("main.cyt", &files).unwrap();
    (loaded, std.unwrap())
}

#[test]
fn shares_helpers_by_kind_and_decoded_bytes_only() {
    let source = concat!(
        "import std; import io; fn main() { checked_add(1, 2); ",
        "io.printf(\"\\t%.d\", 1); io.printf(\"\t%.d\", 2); ",
        "io.sprintf(b, \"\\t%.d\", 3); io.printf(\"\\t%.0d\", 4); }",
    );
    let (mut loaded, std) = load_with_std(source);
    let (checked, calls) = crate::attach_helpers(&mut loaded, std);
    assert_eq!(checked.helper_module, Some(std.next_module));
    let module = calls.helper_module.unwrap();
    assert_eq!(module, ModuleId(std.next_module.0 + 1));
    let helper = |call| calls.get(span(source, call)).unwrap().unwrap();
    let print = helper(r#"io.printf("\t%.d", 1)"#);
    assert!(std::ptr::eq(print, helper("io.printf(\"\t%.d\", 2)")));
    let buffer = helper(r#"io.sprintf(b, "\t%.d", 3)"#);
    let other = helper(r#"io.printf("\t%.0d", 4)"#);
    assert_eq!(other.plan, print.plan);
    assert_ne!(print.name, other.name);
    assert_ne!(print.name, buffer.name);
    let names: Vec<_> = loaded
        .program
        .functions
        .iter()
        .filter(|f| f.module == module)
        .map(|f| f.name.value.as_str())
        .collect();
    assert_eq!(
        names,
        [
            print.name.as_str(),
            buffer.name.as_str(),
            other.name.as_str()
        ]
    );
}

#[test]
fn synthesized_stand_ins_type_check_without_callers() {
    for (call, signature, body) in [
        (
            r#"io.printf("%d%i%u%x%X%o%s%f%F%e%E%g%G", 0,1,2,3,4,5,6,7,8,9,10,11,12)"#,
            "fn print_0(format: str, a0: i64, a1: i64, a2: u64, a3: u64, a4: u64, a5: u64, a6: str, a7: f64, a8: f64, a9: f64, a10: f64, a11: f64, a12: f64) -> std.Result<Unit, io.Error>",
            "return std.Result::<Unit, io.Error>::Err(io.Error::Write());",
        ),
        (
            r#"io.sprintf(&mut b, "%x", 1)"#,
            "fn buffer_0(buffer: &mut [u8], format: str, a0: u64) -> std.Result<i64, io.SprintfError>",
            "return std.Result::<i64, io.SprintfError>::Err(io.SprintfError::BufferTooSmall());",
        ),
    ] {
        let (mut loaded, std) = load_with_std(&format!("import io; fn caller() {{ {call}; }}"));
        let (checked, calls) = crate::attach_helpers(&mut loaded, std);
        assert_eq!(calls.helper_module, Some(std.next_module));
        let imports = &loaded.program.imports;
        assert_eq!(
            crate::ast::Import::resolve(imports, std.next_module, "std"),
            Some(std.module)
        );
        assert_eq!(
            crate::ast::Import::resolve(imports, std.next_module, "io"),
            loaded.bundled_io_module
        );
        let file = loaded.sources.files().last().unwrap();
        assert_eq!(file.display_path, "<cytlus:io-format>");
        assert!(file.source.contains(signature), "{}", file.source);
        assert!(file.source.contains(body), "{}", file.source);
        loaded.program.functions.retain(|f| f.module != ModuleId(0));
        crate::validated::analyze_program_with_sources(
            &loaded.program,
            Some(checked),
            None,
            Some(&loaded.sources),
            Some(&calls),
        )
        .unwrap();
    }
}

#[test]
fn inconsistent_format_bindings_block_validation() {
    for damage in ["index", "signature", "module", "error"] {
        let (mut loaded, std) =
            load_with_std(r#"import io; fn f(b: &mut [u8]) { io.sprintf(&mut b, "%d", 1); }"#);
        let (checked, mut calls) = crate::attach_helpers(&mut loaded, std);
        let table = std::sync::Arc::get_mut(&mut calls).unwrap();
        match damage {
            "index" => *table.entries.values_mut().next().unwrap() = Ok(99),
            "signature" => loaded
                .program
                .functions
                .last_mut()
                .unwrap()
                .params
                .swap(1, 2),
            "module" => table.helper_module = None,
            "error" => loaded.program.enums.last_mut().unwrap().public = None,
            _ => unreachable!(),
        }
        let errors = crate::validated::analyze_program_with_sources(
            &loaded.program,
            Some(checked),
            None,
            Some(&loaded.sources),
            Some(&calls),
        )
        .expect_err("damaged bindings must prevent code generation");
        assert!(
            errors
                .iter()
                .any(|d| d.message == "internal error: inconsistent bundled io declarations"),
            "{damage}: {errors:?}"
        );
    }
}

#[test]
fn no_valid_calls_add_no_helper_module() {
    for body in ["io.print(1);", "io.printf();"] {
        let (mut loaded, std) = load_with_std(&format!("import io; fn main() {{ {body} }}"));
        std.omit_unused_functions(&mut loaded.program);
        let checked = crate::checked_operations::attach(&mut loaded, std);
        let program = loaded.program.clone();
        let sources = loaded.sources.clone();
        let calls = attach(&mut loaded, std, checked);
        assert!(calls.helper_module.is_none());
        assert!(calls.helpers.is_empty());
        assert_eq!(loaded.program, program);
        assert_eq!(loaded.sources, sources);
    }
}

#[test]
fn unlowered_float_helper_blocks_rendering_even_when_unreachable() {
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", "import other; fn main() {}");
    files.add_file(
        "other.cyt",
        r#"import io; pub fn unused() { io.printf("%f", 1.0); }"#,
    );
    let (loaded, std) = crate::modules::load_for_compilation("main.cyt", &files).unwrap();
    let error = crate::compile_loaded_with(loaded, std, TargetProfile::Hosted, true, |_| {
        panic!("rendered stand-in")
    })
    .unwrap_err();
    assert_eq!(error.diagnostics.len(), 1);
    let diagnostic = &error.diagnostics[0];
    assert_eq!(
        diagnostic.message,
        "internal error: bundled io leaf cannot be lowered"
    );
    let (file, local) = error.sources.locate(diagnostic.span);
    assert_eq!(file.display_path, "<cytlus:io-format>");
    assert_eq!(&file.source[local.start..local.end], "print_0");
}

fn type_check(source: &str) -> Result<(), Vec<Diagnostic>> {
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    let (mut loaded, std) =
        crate::iterator_syntax::resolve_modules("main.cyt", &files, TargetProfile::Hosted)
            .map_err(|error| error.diagnostics)?;
    let (checked, formats) = std
        .map(|std| crate::attach_helpers(&mut loaded, std))
        .unzip();
    crate::validated::analyze_program_with_sources(
        &loaded.program,
        checked,
        None,
        Some(&loaded.sources),
        formats.as_ref(),
    )
    .map(|_| ())
}

#[test]
fn format_calls_select_direct_helpers_and_their_result_types() {
    let source = r#"import std; import io;
        fn show(name: str, n: i64) -> std.Result<Unit, io.Error> {
            return io.printf("%s=%d", name, n);
        }
        fn label(buf: &mut [u8], n: u64) -> std.Result<i64, io.SprintfError> {
            return io.sprintf(&mut buf, "%x", n);
        }"#;
    let (mut loaded, std) = load_with_std(source);
    let validated = crate::validated::analyze_loaded(&mut loaded, Some(std)).unwrap();
    for (site, target) in [
        (r#"io.printf("%s=%d", name, n)"#, "print_0"),
        (r#"io.sprintf(&mut buf, "%x", n)"#, "buffer_1"),
    ] {
        let id = validated.call_function_at(span(source, site)).unwrap();
        assert_eq!(validated.program().functions[id.0].name.value, target);
    }
}

#[test]
fn malformed_calls_recover_without_spurious_buffer_or_generic_diagnostics() {
    for (body, target, message) in [
        (
            r#"fn f(buf: &mut [u8]) { io.sprintf(&mut buf, "%q"); }"#,
            "q",
            "unknown format conversion `q`",
        ),
        (
            r#"fn f(arr: &mut [u8; 4]) { io.sprintf(&mut arr[0..4], "%q"); }"#,
            "q",
            "unknown format conversion `q`",
        ),
        (
            r#"fn f() { let mut b: [u8; 2] = [0, 0]; io.printf("%q", &b[0..1]); }"#,
            "q",
            "unknown format conversion `q`",
        ),
        (
            "fn f(buf: &mut [u8]) { io.sprintf(&mut buf); }",
            "io.sprintf(&mut buf)",
            "`sprintf` requires a format string",
        ),
        (
            "fn f() { io.printf::<i32>(); }",
            "<i32>",
            "`printf` does not accept type arguments",
        ),
        (
            r#"fn f<T>(x: T) { io.printf("%q", x); } fn main() { f(1); f(true); }"#,
            "q",
            "unknown format conversion `q`",
        ),
        (
            "fn f() { let p = io.printf; }",
            "io.printf",
            "undefined name `printf` in module `io`",
        ),
        (
            "fn f() { let p = io.sprintf; }",
            "io.sprintf",
            "undefined name `sprintf` in module `io`",
        ),
    ] {
        let source = format!("import io; {body}");
        assert_eq!(
            type_check(&source).unwrap_err(),
            [Diagnostic::new(message, span(&source, target))],
            "{body}"
        );
    }
}

#[test]
fn format_values_keep_their_own_expression_types() {
    use crate::types::{BodyId, BodyOwner, IntWidth, ResolvedType};
    let source = r#"import io;
        fn f(x: i32, c: bool, b: &mut [u8]) {
            io.printf("%d%i", if c { x } else { 0 }, (1 + 2) + x);
            io.sprintf(&mut b, "%d%i%d%i%u%x%X%o%s%f%F%e%E%g%G",
                1i8, 2i16, 3i32, 4i64, 1u8, 2u16, 3u32, 4u64, "str", 1.0f32, 1.0f64, 1.0, 1.0, 1.0, 1.0);
        }"#;
    let (mut loaded, std) = load_with_std(source);
    let validated = crate::validated::analyze_loaded(&mut loaded, Some(std)).unwrap();
    let (id, function) = validated
        .defined_functions()
        .find(|(_, f)| f.name.value == "f")
        .unwrap();
    let facts = validated
        .body_analysis(BodyId::Function(BodyOwner::Concrete(id)))
        .unwrap();
    let i32_type = ResolvedType::Int {
        width: IntWidth::W32,
        signed: true,
    };
    let crate::ast::Statement::Expression {
        expression: Expression::Call { arguments, .. },
        ..
    } = &function.body.statements[0]
    else {
        panic!("expected printf call")
    };
    assert_eq!(arguments.len(), 3);
    for argument in &arguments[1..] {
        assert!(
            facts
                .expression_types
                .contains(&(argument.span(), i32_type.clone()))
        );
    }
}

#[test]
fn format_value_errors_identify_the_conversion_type_and_argument() {
    for (spec, argument, expected, found) in [
        ("d", "7u32", "a signed integer", "u32"),
        ("i", "&x", "a signed integer", "&i32"),
        ("d", "&x", "a signed integer", "&i32"),
        ("u", "7i32", "an unsigned integer", "i32"),
        ("X", "true", "an unsigned integer", "bool"),
        ("s", "&buf", "a string", "&[u8]"),
        ("s", "&mut buf[0..4]", "a string", "&mut [u8]"),
        ("s", "&name.bytes", "a string", "&[u8]"),
        ("s", "42", "a string", "i32"),
        ("g", "1", "a floating-point number", "i32"),
        ("E", "false", "a floating-point number", "bool"),
        ("f", "value", "a floating-point number", "T"),
    ] {
        let source = format!(
            r#"import io; fn f<T>(x: i32, buf: &mut [u8], name: str, value: T) {{ io.printf("%{spec}", {argument}); }}"#
        );
        let start = source.rfind(argument).unwrap();
        let message = format!("`%{spec}` expects {expected}, found `{found}`");
        assert_eq!(
            type_check(&source).unwrap_err(),
            [Diagnostic::new(
                message,
                Span::new(start, start + argument.len())
            )],
            "{source}"
        );
    }
}

#[test]
fn format_calls_in_generic_bodies_and_subslices_preserve_borrow_checks() {
    type_check(
        r#"import io;
        fn show<T>(unused: T, n: i16) { io.printf("%d", n); }
        fn f(b: &mut [u8; 4]) {
            show(true, 3i16);
            show("str", 4i16);
            io.sprintf(&mut b[0..4], "%x", 7u8);
        }"#,
    )
    .unwrap();
    let source = r#"import io; fn f(b: &[u8]) { io.sprintf(&b, "%d", 1); }"#;
    assert_eq!(
        type_check(source).unwrap_err(),
        [Diagnostic::new(
            "reference argument access does not match the parameter",
            span(source, "&b")
        )]
    );
}

#[test]
fn pending_format_integers_use_the_full_signed_or_unsigned_range() {
    type_check(
        r#"import io; fn f() {
        io.printf("%d%i%u%X", -9223372036854775808, 9223372036854775807, 0, 18446744073709551615);
    }"#,
    )
    .unwrap();
    for (spec, value, target, message) in [
        (
            "d",
            "-9223372036854775809",
            "-9223372036854775809",
            "`-9223372036854775809` does not fit in `i64`",
        ),
        (
            "i",
            "9223372036854775808",
            "9223372036854775808",
            "`9223372036854775808` does not fit in `i64`",
        ),
        (
            "u",
            "18446744073709551616",
            "18446744073709551616",
            "numeric literal is out of range for its type",
        ),
        ("u", "-1", "1", "unary `-` does not accept `u64`"),
    ] {
        let source = format!(r#"import io; fn f() {{ io.printf("%{spec}", {value}); }}"#);
        assert_eq!(
            type_check(&source).unwrap_err(),
            [Diagnostic::new(message, span(&source, target))],
            "{source}"
        );
    }
}
