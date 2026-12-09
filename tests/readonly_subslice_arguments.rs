use cytlus::ast::{Expression, Program, Statement};
use cytlus::lexer::Lexer;
use cytlus::modules::InMemoryModuleSource;
use cytlus::parser::Parser;
use cytlus::validated::validate_program;
use cytlus::{CompileInput, TargetProfile, compile, compile_program, compile_with_profile};

fn parse(source: &str) -> Program {
    let mut parser = Parser::new(Lexer::new(source.into()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    program
}

#[test]
fn parser_preserves_subslice_operands_and_delimiter_spans() {
    let source = "fn f() { &matrix[pick()][(start + 1)..finish(other[0])]; }";
    let program = parse(source);
    let Statement::Expression { expression, .. } = &program.functions[0].body.statements[0] else {
        panic!("expected expression")
    };
    let Expression::ReferenceArgument { place, .. } = expression else {
        panic!("expected reference argument")
    };
    let Expression::SliceAccess {
        token,
        array,
        start,
        range,
        end,
        close,
    } = &**place
    else {
        panic!("expected subslice")
    };
    let text = |span: cytlus::diagnostic::Span| &source[span.start..span.end];
    assert_eq!(
        text(place.span()),
        "matrix[pick()][(start + 1)..finish(other[0])]"
    );
    assert_eq!(text(token.span), "[");
    assert_eq!(text(array.span()), "matrix[pick()]");
    assert_eq!(text(start.span()), "start + 1");
    assert_eq!(text(*range), "..");
    assert_eq!(text(end.span()), "finish(other[0])");
    assert_eq!(text(*close), "]");
    assert!(matches!(&**array, Expression::IndexAccess { .. }));
    assert!(matches!(&**end, Expression::Call { .. }));
    parse("fn f() { &a[begin(1, b[0])..(last - 1)]; &a[0..0][0..0]; }");
}

#[test]
fn invalid_subslice_syntax_reports_the_offending_delimiter() {
    for (subscript, message, needle) in [
        (
            "[..2]",
            "subslice ranges require a start expression before `..`",
            "..",
        ),
        (
            "[..]",
            "subslice ranges require a start expression before `..`",
            "..",
        ),
        (
            "[1..]",
            "subslice ranges require an end expression after `..`",
            "]",
        ),
        (
            "[1..=2]",
            "subslice ranges use `..`; inclusive `..=` is not supported",
            "..=",
        ),
    ] {
        let source = format!("fn f() {{ &a{subscript}; }}");
        let mut parser = Parser::new(Lexer::new(source.clone()));
        parser.parse_program();
        let diagnostic = parser.diagnostics.first().expect("syntax must be rejected");
        assert_eq!(
            diagnostic.message, message,
            "{source}: {:?}",
            parser.diagnostics
        );
        assert_eq!(&source[diagnostic.span.start..diagnostic.span.end], needle);
    }
}

#[test]
fn ordinary_indexes_and_both_loop_ranges_still_compile() {
    let source = "fn main() -> i32 { let a: [i32; 2] = [1, 2]; let mut total: i32 = a[0]; for i in 0..2 { total += a[i]; } for i in 0..=1 { total += a[i]; } return total; }";
    compile(CompileInput {
        source_name: "indexes.cyt",
        source,
    })
    .unwrap();
}

#[test]
fn public_compiler_paths_generate_subslices() {
    for body in [
        "fn main() { let a: [i32; 2] = [1, 2]; take(&a[0..1]); }",
        "fn unused<T>(a: &[i32], t: T) { take(&a[0..1]); } fn main() {}",
        "struct Box<T> { item: T } fn unused(a: &[i32]) { take(&a[0..1]); } fn main() {}",
        "fn main() { let f = fn() -> Unit { let a: [i32; 2] = [1, 2]; take(&a[0..1]); }; }",
    ] {
        let source = format!("fn take(xs: &[i32]) {{}} {body}");
        let program = parse(&source);
        validate_program(&program).unwrap();
        compile(CompileInput {
            source_name: "subslice.cyt",
            source: &source,
        })
        .unwrap();
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            compile_with_profile(
                CompileInput {
                    source_name: "subslice.cyt",
                    source: &source,
                },
                profile,
            )
            .unwrap();
            let mut modules = InMemoryModuleSource::new();
            modules.add_file("subslice.cyt", &source);
            compile_program("subslice.cyt", &modules, profile).unwrap();
        }
    }
}

#[test]
fn imported_subslice_reports_its_module_position() {
    let source = "fn take(xs: &[i32]) {} pub fn unused<T>(a: &[i32], t: T) { take(&a[-1..1]); }";
    let mut modules = InMemoryModuleSource::new();
    modules.add_file("root.cyt", "import child; fn main() {}");
    modules.add_file("child.cyt", source);
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let failure = compile_program("root.cyt", &modules, profile).unwrap_err();
        assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
        let diagnostic = &failure.diagnostics[0];
        assert_eq!(
            diagnostic.message,
            "subslice endpoint `-1` cannot be negative"
        );
        let (file, span) = failure.sources.locate(diagnostic.span);
        assert_eq!(file.display_path, "child.cyt");
        assert_eq!(&source[span.start..span.end], "-1");
    }
    compile(CompileInput {
        source_name: "root.cyt",
        source: "import bytes; fn take(xs: &[i32]) {} fn main() { let a: [i32; 2] = [1, 2]; take(&a[0..1]); }",
    })
    .unwrap();
}

#[test]
fn cli_reports_a_subslice_error_without_emitting_c() {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-logs/readonly-subslice-arguments-task1");
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("unsupported.cyt");
    std::fs::write(
        &path,
        "fn take(xs: &[i32]) {} fn main() { let a: [i32; 2] = [1, 2]; take(&a[0..3]); }",
    )
    .unwrap();
    for freestanding in [false, true] {
        let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_cytlusc"));
        if freestanding {
            command.arg("--freestanding");
        }
        let output = command.arg(&path).output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(
            stderr.contains("subslice endpoint `3` is out of range for array of length 2"),
            "{stderr}"
        );
        assert!(!stderr.contains("panicked"), "{stderr}");
    }
}
