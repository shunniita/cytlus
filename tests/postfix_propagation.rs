use cytlus::{
    CompileInput, TargetProfile,
    ast::{Expression, Statement},
    compile_program, compile_with_profile,
    lexer::Lexer,
    modules::InMemoryModuleSource,
    parser::Parser,
    validated::validate_program,
};

fn parse(source: &str) -> cytlus::ast::Program {
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    assert!(
        parser.diagnostics.is_empty(),
        "{source}: {:?}",
        parser.diagnostics
    );
    program
}

fn parse_expression(source: &str) -> Expression {
    let program = parse(&format!("fn main() -> i32 {{ {source}; return 0; }}"));
    let Statement::Expression { expression, .. } = &program.functions[0].body.statements[0] else {
        panic!("expression")
    };
    expression.clone()
}

fn shape(expression: &Expression) -> String {
    match expression {
        Expression::Propagate { operand, .. } => format!("({}?)", shape(operand)),
        Expression::Identifier(name) => name.value.clone(),
        Expression::IntegerLiteral { token, .. } => token.literal.clone(),
        Expression::Call {
            function,
            arguments,
            ..
        } => format!(
            "{}({})",
            shape(function),
            arguments.iter().map(shape).collect::<Vec<_>>().join(",")
        ),
        Expression::MemberAccess { object, member, .. } => {
            format!("{}.{}", shape(object), member.value)
        }
        Expression::IndexAccess { array, index, .. } => {
            format!("{}[{}]", shape(array), shape(index))
        }
        Expression::Infix {
            left,
            operator,
            right,
            ..
        } => format!("({} {operator} {})", shape(left), shape(right)),
        Expression::Prefix {
            operator, right, ..
        } => format!("({operator}{})", shape(right)),
        _ => panic!("unexpected expression {expression:?}"),
    }
}

#[test]
fn postfix_syntax_is_parsed_instead_of_lexically_rejected() {
    for (source, expected) in [
        ("f()?.field", "(f()?).field"),
        ("xs[i]?", "(xs[i]?)"),
        ("(r)?", "(r?)"),
        ("r??", "((r?)?)"),
        ("a + f()?", "(a + (f()?))"),
        ("f?()", "(f?)()"),
        ("r?.x[0]??", "(((r?).x[0]?)?)"),
        ("-f()? * b", "((-(f()?)) * b)"),
        ("(a + b)?", "((a + b)?)"),
        ("f(r?, xs[i]?)?", "(f((r?),(xs[i]?))?)"),
    ] {
        assert_eq!(shape(&parse_expression(source)), expected, "{source}");
    }
}

#[test]
fn grouped_and_chained_spans_include_the_operand_but_operator_spans_are_exact() {
    for source in ["r?", "(r)?", "((r))??", "(f()?.x[0])?"] {
        let wrapped = format!("fn main() -> i32 {{ {source}; return 0; }}");
        let offset = wrapped.find(source).unwrap();
        let expression = parse_expression(source);
        assert_eq!(expression.span().start, offset, "{source}");
        assert_eq!(expression.span().end, offset + source.len(), "{source}");
        let Expression::Propagate { token, .. } = expression else {
            panic!("propagate")
        };
        assert_eq!(token.span.start, offset + source.len() - 1);
        assert_eq!(token.span.end, offset + source.len());
        assert_eq!(token.literal, "?");
    }
    let Expression::Propagate { operand, token, .. } = parse_expression("(r)??") else {
        panic!()
    };
    let Expression::Propagate { token: inner, .. } = operand.as_ref() else {
        panic!()
    };
    assert_eq!(inner.span.end, token.span.start);
}

#[test]
fn provisional_diagnostics_only_remove_the_consumed_suffix() {
    let source = "fn ?() {} fn good() { f((r?)?, xs[i]?)?; } fn bad() { ?; @; } fn okay() { x??; }";
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    let actual = parser
        .diagnostics
        .iter()
        .map(|d| (d.span.start, d.message.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        actual,
        vec![
            (3, "unknown character `?`"),
            (source.find("{ ?").unwrap() + 2, "unknown character `?`"),
            (source.find('@').unwrap(), "unknown character `@`")
        ]
    );
    assert_eq!(
        program
            .functions
            .iter()
            .map(|f| f.name.value.as_str())
            .collect::<Vec<_>>(),
        ["good", "okay"]
    );
}

fn assert_operand_diagnostics(source: &str, diagnostics: &[cytlus::diagnostic::Diagnostic]) {
    let expected = source
        .match_indices('?')
        .map(|(position, _)| (position, position + 1))
        .collect::<Vec<_>>();
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| (d.span.start, d.span.end))
            .collect::<Vec<_>>(),
        expected
    );
    assert!(
        diagnostics
            .iter()
            .all(|d| d.message == "postfix `?` requires a bundled std.Result or std.Option operand")
    );
}

#[test]
fn public_validation_and_single_file_compilation_check_each_operand() {
    for source in [
        "fn main() -> i32 { return 1?; }",
        "fn unused<T>(x: T) { x?; } fn main() -> i32 { return 0; }",
        "fn main() -> i32 { defer { let f = fn() -> i32 { return 1?; }; } return 0; }",
        "fn unused() { if false { 1?; } } fn main() -> i32 { return 0; }",
        "fn main() -> i32 { let f = fn() -> i32 { let g = fn() -> i32 { return 1?; }; return 2?; }; return 0; }",
    ] {
        let program = parse(source);
        assert_operand_diagnostics(source, &validate_program(&program).unwrap_err());
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let failure = compile_with_profile(
                CompileInput {
                    source_name: "main.cyt",
                    source,
                },
                profile,
            )
            .unwrap_err();
            assert_operand_diagnostics(source, &failure.diagnostics);
        }
    }
}

#[test]
fn loaded_unused_module_and_its_valid_closure_stay_unreachable() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", "import unused; fn main() -> i32 { return 0; }");
    sources.add_file(
        "unused.cyt",
        "import std; fn ignored<T>(x: T) { defer { let f = fn(r: std.Result<i32,i32>) -> std.Result<bool,i32> { let n = r?; return std.Result::<bool,i32>::Ok(n > 0); }; } }",
    );
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let output = compile_program("main.cyt", &sources, profile).unwrap();
        assert!(!output.contains("ignored"));
    }
}

#[test]
fn result_payload_and_destination_types_are_checked_before_emission() {
    let cases = [
        (
            "std.Result<i32,u8>",
            "std.Result<bool,i32>",
            "postfix `?` cannot propagate error type `u8` into `i32`",
        ),
        (
            "std.Option<i32>",
            "std.Result<bool,u8>",
            "postfix `?` cannot propagate between bundled std.Option and std.Result",
        ),
        (
            "std.Result<i32,u8>",
            "std.Option<bool>",
            "postfix `?` cannot propagate between bundled std.Option and std.Result",
        ),
    ];
    for (input, output, message) in cases {
        let source = format!(
            "import std; fn check(r: {input}, fallback: {output}) -> {output} {{ let v: i32 = r?; return fallback; }}"
        );
        only_error_at(&source, &[], message, "?");
    }
    for operand in ["unit()", "()"] {
        only_error_at(
            &format!(
                "import std; fn unit() {{}} fn f(r:std.Result<i32,i32>) -> std.Result<i32,i32> {{ {operand}?; return r; }}"
            ),
            &[],
            "postfix `?` requires a bundled std.Result or std.Option operand",
            "?",
        );
    }
}

fn accepts(source: &str) {
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        compile_with_profile(
            CompileInput {
                source_name: "main.cyt",
                source,
            },
            profile,
        )
        .unwrap();
    }
}

fn only_error_at(source: &str, extra_files: &[(&str, &str)], text: &str, site: &str) {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    for &(name, contents) in extra_files {
        sources.add_file(name, contents);
    }
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let failure = compile_program("main.cyt", &sources, profile).unwrap_err();
        assert_eq!(failure.diagnostics.len(), 1, "{:?}", failure.diagnostics);
        let diagnostic = &failure.diagnostics[0];
        assert_eq!(diagnostic.message, text);
        let (file, span) = failure.sources.locate(diagnostic.span);
        assert_eq!(file.display_path, "main.cyt");
        assert_eq!(&file.source[span.start..span.end], site);
    }
}

#[test]
fn only_the_bundled_result_has_propagation_identity() {
    let source = "import std; fn f(r:std.Result<i32,i32>) -> std.Result<i32,i32> { r?; return r; }";
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    let loaded = cytlus::modules::load_program("main.cyt", &files).unwrap();
    let text = "postfix `?` requires a bundled std.Result or std.Option operand";
    let diagnostics = validate_program(&loaded.program).unwrap_err();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].message, text);
    let (file, span) = loaded.sources.locate(diagnostics[0].span);
    assert_eq!(&file.source[span.start..span.end], "?");
    only_error_at(
        source,
        &[("std.cyt", &loaded.sources.files()[1].source)],
        "module name `std` is reserved and cannot be defined by local file `std.cyt`",
        "std",
    );
    only_error_at(
        "import custom; fn f(r:custom.Result<i32,i32>) -> custom.Result<i32,i32> { r?; return r; }",
        &[(
            "custom.cyt",
            "pub enum Option<T> { None, Some(T) }\npub enum Result<T, E> { Ok(T), Err(E) }",
        )],
        text,
        "?",
    );
    for (declaration, ty) in [
        ("enum Result { Ok(i32), Err(i32) }", "Result"),
        ("struct Wrapper { value: std.Result<i32,i32> }", "Wrapper"),
    ] {
        let source = format!(
            "import std; {declaration} fn f(r:{ty}, fallback:std.Result<i32,i32>) -> std.Result<i32,i32> {{ r?; return fallback; }}"
        );
        only_error_at(&source, &[], text, "?");
    }
}

#[test]
fn mismatched_nominal_errors_name_both_modules() {
    let source = "import std; import left; import right; fn f(r:std.Result<i32,left.Error>, fallback:std.Result<bool,right.Error>) -> std.Result<bool,right.Error> { r?; return fallback; }";
    let declaration = "pub struct Error { code:i32 }";
    only_error_at(
        source,
        &[("left.cyt", declaration), ("right.cyt", declaration)],
        "postfix `?` cannot propagate error type `left.Error` into `right.Error`",
        "?",
    );
}

#[test]
fn parent_expression_checks_the_success_type_and_keeps_operand_errors() {
    let source = "import std; fn f(r:std.Result<i32,u8>, fallback:std.Result<bool,u8>) -> std.Result<bool,u8> { let v: bool = r?; return fallback; }";
    only_error_at(source, &[], "expected `bool`, found `i32`", "r?");
    let source =
        "import std; fn f(r:std.Result<i32,i32>) -> std.Result<i32,i32> { missing?; return r; }";
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    let failure = compile_program("main.cyt", &files, TargetProfile::Hosted).unwrap_err();
    assert_eq!(failure.diagnostics.len(), 1, "{:?}", failure.diagnostics);
    let (file, span) = failure.sources.locate(failure.diagnostics[0].span);
    assert_eq!(&file.source[span.start..span.end], "missing");
}

#[test]
fn typed_success_values_in_larger_expressions_reach_emission() {
    let body = "struct Pair { n:i32 }
        fn sink(a:i32, b:i32) -> i32 { return a + b; }
        fn work(r:std.Result<Pair,u8>, nested:std.Result<std.Result<i32,u8>,u8>,
                a:std.Result<[i32;2],u8>, fallback:std.Result<bool,u8>) -> std.Result<bool,u8> {
            let n = sink(r?.n, a?[1]);
            let sum = n + nested??;
            return std.Result::<bool,u8>::Ok(sum > 0);
        }";
    let source = format!("import std; {body}");
    accepts(&source);
}

#[test]
fn cleanup_rejects_propagation_even_when_known_ok_or_unreachable() {
    for keyword in ["defer", "errdefer"] {
        for expression in [
            "std.Result::<i32,u8>::Ok(1)?;",
            "if false { std.Result::<i32,u8>::Ok(1)?; }",
        ] {
            let source = format!(
                "import std; fn f() -> std.Result<i32,u8> {{ {keyword} {{ {expression} }} return std.Result::<i32,u8>::Ok(0); }}"
            );
            only_error_at(
                &source,
                &[],
                &format!("postfix `?` is not allowed inside `{keyword}`"),
                "?",
            );
        }
    }
}

#[test]
fn opaque_generic_errors_are_checked_without_instantiation() {
    let source = "import std; fn unused<T,E,F>(r:std.Result<T,E>, fallback:std.Result<T,F>) -> std.Result<T,F> { r?; return fallback; }";
    only_error_at(
        source,
        &[],
        "postfix `?` cannot propagate error type `E` into `F`",
        "?",
    );
    let source = "import std; fn unused<T,E>(r:std.Result<T,E>, fallback:std.Result<bool,E>) -> std.Result<bool,E> { r?; return fallback; }";
    accepts(source);
}

#[test]
fn cleanup_literal_has_an_independent_propagation_destination() {
    for keyword in ["defer", "errdefer"] {
        let source = format!(
            "import std; fn outer() -> std.Result<i32,i64> {{ {keyword} {{ let f = fn(r:std.Result<i32,u8>) -> std.Result<bool,u8> {{ let n = r?; return std.Result::<bool,u8>::Ok(n > 0); }}; }} return std.Result::<i32,i64>::Ok(0); }}"
        );
        accepts(&source);
        let source = format!(
            "import std; fn outer() -> std.Result<i32,u8> {{ {keyword} {{ let f = fn(r:std.Result<i32,u8>) -> std.Result<bool,i64> {{ let n = r?; return std.Result::<bool,i64>::Ok(n > 0); }}; }} return std.Result::<i32,u8>::Ok(0); }}"
        );
        only_error_at(
            &source,
            &[],
            "postfix `?` cannot propagate error type `u8` into `i64`",
            "?",
        );
    }
}

#[test]
fn only_the_body_with_a_mismatched_error_is_diagnosed() {
    for (outer_error, inner_error, operand) in [("u8", "i64", "x?"), ("i64", "u8", "r?")] {
        let source = format!(
            "import std; fn outer(r:std.Result<i32,{outer_error}>) -> std.Result<bool,u8> {{ let n = r?; let f = fn(x:std.Result<i32,{inner_error}>) -> std.Result<bool,u8> {{ let v = x?; return std.Result::<bool,u8>::Ok(v > 0); }}; return std.Result::<bool,u8>::Ok(n > 0); }}"
        );
        let mut modules = InMemoryModuleSource::new();
        modules.add_file("main.cyt", &source);
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let failure = compile_program("main.cyt", &modules, profile).unwrap_err();
            assert_eq!(failure.diagnostics.len(), 1, "{:?}", failure.diagnostics);
            let diagnostic = &failure.diagnostics[0];
            assert_eq!(
                diagnostic.message,
                "postfix `?` cannot propagate error type `i64` into `u8`"
            );
            let (_, site) = failure.sources.locate(diagnostic.span);
            let operator = source.find(operand).unwrap() + 1;
            assert_eq!((site.start, site.end), (operator, operator + 1));
        }
    }
}
