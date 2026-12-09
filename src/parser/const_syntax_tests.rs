use super::*;

#[test]
fn const_syntax_declarations_and_lengths_parse() {
    let source = "const N: i32 = 2 + 3; pub const M: bool = true; const fn count(n: i32) -> i32 { return n + N; } pub const fn flag() -> bool { return true; } fn main() { let a: [u8; count(N)] = [1, 2]; }";
    let mut parser = Parser::new(Lexer::new(source.to_owned()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    assert_eq!(program.functions.len(), 3);
}

#[test]
fn const_syntax_parenthesized_length_parses() {
    let mut parser = Parser::new(Lexer::new(
        "fn main() { let a: [u8; (300u8)] = [1]; }".to_owned(),
    ));
    parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
}

fn parsed(source: &str) -> (Program, Vec<Diagnostic>) {
    let mut parser = Parser::new(Lexer::new(source.to_owned()));
    let program = parser.parse_program();
    (program, parser.diagnostics)
}

#[test]
fn const_syntax_records_declaration_visibility_and_function_name_spans() {
    let source = "const N: i32 = 3; pub const FLAG: bool = true; #[export] pub const fn count(n: i32) -> i32 { return n; }";
    let (program, diagnostics) = parsed(source);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let syntax = program.const_syntax.as_ref().unwrap();
    assert_eq!(syntax.constants.len(), 2);
    assert_eq!(syntax.constants[0].name.value, "N");
    assert_eq!(syntax.constants[0].token.literal, "const");
    assert_eq!(syntax.constants[0].module, ModuleId(0));
    assert_eq!(syntax.constants[0].public, None);
    assert_eq!(
        &source[syntax.constants[1].public.unwrap().start..syntax.constants[1].public.unwrap().end],
        "pub"
    );
    let function = &program.functions[0];
    assert!(function.export.is_some());
    assert!(function.public.is_some());
    let marker = syntax.const_function(function.name.token.span).unwrap();
    assert_eq!(&source[marker.start..marker.end], "const");
    assert_eq!(syntax.const_functions.len(), 1);
    assert!(syntax.array_length_expressions.is_empty());
}

#[test]
fn const_syntax_preserves_legacy_literals_and_parenthesized_source_ranges() {
    for (length, legacy) in [
        ("300u8", true),
        ("(300u8)", false),
        ("300u8 + 0u8", false),
        ("N", false),
        ("count(2)", false),
    ] {
        let source = format!("fn f(a: [u8; {length}]) {{}} ");
        let (program, diagnostics) = parsed(&source);
        assert!(diagnostics.is_empty(), "{length}: {diagnostics:?}");
        let TypeSyntax::Array { length: syntax, .. } = &program.functions[0].params[0].param_type
        else {
            panic!("array expected")
        };
        let span = syntax.span();
        assert_eq!(&source[span.start..span.end], length);
        if legacy {
            assert_eq!(syntax.literal_magnitude().unwrap().value(), 300);
            assert!(program.const_syntax.is_none());
        } else {
            assert!(matches!(syntax, ArrayLengthSyntax::Expression { .. }));
            assert!(
                program
                    .const_syntax
                    .as_ref()
                    .unwrap()
                    .array_length_expression(span)
                    .is_some()
            );
        }
    }
}

#[test]
fn const_syntax_collects_nested_and_body_type_lengths() {
    let (program, diagnostics) = parsed(
        "struct S { a: [[u8; N]; f(2)], } fn f(a: [i32; (2)]) -> [i32; N + 1] { let b: [i32; N] = [1]; return b; }",
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(
        program.const_syntax.unwrap().array_length_expressions.len(),
        5
    );
}

#[test]
fn const_syntax_recovers_after_invalid_declarations_and_attributes() {
    for bad in [
        "const N = 1;",
        "pub const N: = 1;",
        "const fn broken( {}",
        "#[repr(C)] const N: i32 = 1;",
        "#[export] const N: i32 = 1;",
    ] {
        let (program, diagnostics) =
            parsed(&format!("{bad} pub const KEEP: i32 = 2; fn after() {{}}"));
        assert!(!diagnostics.is_empty(), "{bad}");
        assert_eq!(
            program.functions.last().unwrap().name.value,
            "after",
            "{bad}"
        );
        assert!(
            program
                .const_syntax
                .as_ref()
                .unwrap()
                .constants
                .iter()
                .any(|constant| constant.name.value == "KEEP"),
            "{bad}"
        );
    }
}

#[test]
fn const_syntax_bounds_left_associative_expression_height() {
    let limit = const_syntax::CONST_EXPRESSION_MAX_HEIGHT;
    for count in [limit, limit + 1, 3000] {
        let expression = vec!["1"; count].join(" + ");
        for source in [
            format!("const N: i32 = {expression}; fn after() {{}}"),
            format!("const fn n() -> i32 {{ return {expression}; }} fn after() {{}}"),
            format!("fn f(a: [u8; {expression}]) {{}} fn after() {{}} "),
        ] {
            let (program, diagnostics) = parsed(&source);
            assert_eq!(
                diagnostics.is_empty(),
                count == limit,
                "count {count}: {diagnostics:?}"
            );
            if count > limit {
                assert!(
                    diagnostics
                        .iter()
                        .any(|d| d.message.contains("depth limit")),
                    "{diagnostics:?}"
                );
            }
            assert_eq!(program.functions.last().unwrap().name.value, "after");
        }
    }
}

#[test]
fn const_syntax_bounds_parentheses_and_recovers_context() {
    for count in [31, 32, 3000] {
        let source = format!(
            "const N: i32 = {}1{}; fn after() {{ return 1; }}",
            "(".repeat(count),
            ")".repeat(count)
        );
        let (program, diagnostics) = parsed(&source);
        assert_eq!(
            diagnostics.is_empty(),
            count == 31,
            "count {count}: {diagnostics:?}"
        );
        assert_eq!(program.functions.last().unwrap().name.value, "after");
    }
}

#[test]
fn const_syntax_bounds_nested_const_function_bodies() {
    let source = format!(
        "const fn n() -> i32 {{ {} return 1; {} }} fn after() {{}}",
        "if true {".repeat(3000),
        "}".repeat(3000)
    );
    let (program, diagnostics) = parsed(&source);
    assert!(
        diagnostics
            .iter()
            .any(|d| d.message.contains("depth limit")),
        "{diagnostics:?}"
    );
    assert_eq!(program.functions.last().unwrap().name.value, "after");
}

#[test]
fn const_used_as_a_type_is_not_reparsed_during_error_recovery() {
    for (bad, expected) in [
        (
            "fn f(x: const N) {}",
            "expected `)` after the parameter list, found `N`",
        ),
        (
            "fn f() -> const N {}",
            "expected `{` to start the function body, found `N`",
        ),
        (
            "fn f(x: [const N; 2]) {}",
            "expected `;` after the array element type, found `N`",
        ),
    ] {
        let source = format!("{bad} const BAD: i32; const KEEP: i32 = 1;");
        let (program, diagnostics) = parsed(&source);
        assert_eq!(diagnostics.len(), 2, "{source}: {diagnostics:?}");
        assert_eq!(diagnostics[0].message, expected);
        let start = source.find('N').unwrap();
        assert_eq!(diagnostics[0].span, Span::new(start, start + 1));
        assert_eq!(
            diagnostics[1].message,
            "expected `=` after the constant type, found `;`"
        );
        assert_eq!(
            program.const_syntax.unwrap().constants[0].name.value,
            "KEEP"
        );
    }
}

#[test]
fn recovers_a_constant_declaration_after_a_missing_closer() {
    for prefix in ["fn unfinished() {", "struct Unfinished<T"] {
        let source = format!("{prefix} const BAD: i32; const KEEP: i32 = 1;");
        let (program, diagnostics) = parsed(&source);
        assert_eq!(diagnostics.len(), 2, "{source}: {diagnostics:?}");
        assert_eq!(
            diagnostics[1].message,
            "expected `=` after the constant type, found `;`"
        );
        let constants = program.const_syntax.unwrap().constants;
        assert_eq!(constants.len(), 1);
        assert_eq!(constants[0].name.value, "KEEP");
    }
}

#[test]
fn missing_return_type_preserves_the_next_const_declaration() {
    for declaration in [
        "const KEEP: i32 = 1;",
        "const fn keep() -> i32 { return 1; }",
    ] {
        let source = format!("fn unfinished() ->\n{declaration}");
        let (program, diagnostics) = parsed(&source);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "expected a return type after `->`, found `const`"
        );
        let start = source.find("const").unwrap();
        assert_eq!(diagnostics[0].span, Span::new(start, start + "const".len()));
        let syntax = program
            .const_syntax
            .expect("the const declaration must survive recovery");
        if declaration.starts_with("const fn") {
            assert_eq!(program.functions[0].name.value, "keep");
            assert!(
                syntax
                    .const_function(program.functions[0].name.token.span)
                    .is_some()
            );
        } else {
            assert_eq!(syntax.constants[0].name.value, "KEEP");
        }
    }
}

#[test]
fn missing_nested_type_preserves_the_next_const_declaration() {
    for (prefix, expected) in [
        (
            "fn unfinished(x:",
            "expected a parameter type, found `const`",
        ),
        (
            "fn unfinished() -> [",
            "expected an array element type, found `const`",
        ),
    ] {
        let source = format!("{prefix}\nconst KEEP: i32 = 1;");
        let (program, diagnostics) = parsed(&source);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        assert_eq!(diagnostics[0].message, expected);
        let start = source.find("const").unwrap();
        assert_eq!(diagnostics[0].span, Span::new(start, start + "const".len()));
        let constants = program.const_syntax.unwrap().constants;
        assert_eq!(constants.len(), 1);
        assert_eq!(constants[0].name.value, "KEEP");
    }
}

#[test]
fn const_syntax_old_identifier_diagnostics_stay_in_semantics() {
    for source in [
        "fn const() {}",
        "fn f(const: i32) {}",
        "fn f() { let const = 1; }",
    ] {
        let (program, diagnostics) = parsed(source);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert!(program.const_syntax.is_none());
        let errors = crate::semantic::analyze_semantics(&program).unwrap_err();
        assert!(
            errors.iter().any(|d| d.message.contains("C keyword")),
            "{errors:?}"
        );
    }
}

#[test]
fn const_syntax_all_semantic_entries_accept_prepared_facts() {
    for source in [
        "const N: i32 = 2; fn main() {}",
        "const fn n() -> i32 { return 2; } fn main() {}",
        "fn f(a: [u8; (2)]) {}",
        "const N: i32 = 2; fn id<T>(n: T) -> T { return n; }",
    ] {
        let (program, diagnostics) = parsed(source);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let ordinary = if program
            .functions
            .iter()
            .any(|f| !f.type_parameters.is_empty())
        {
            crate::semantic::analyze_function_instances(&program, None, None).err()
        } else {
            crate::semantic::analyze_semantics(&program).err()
        };
        let checks = [
            ordinary,
            crate::semantic::analyze_function_instances(&program, None, None).err(),
            crate::validated::validate_program(&program).err(),
            crate::compile(crate::CompileInput {
                source_name: "input.cyt",
                source,
            })
            .err()
            .map(|e| e.diagnostics),
        ];
        for diagnostics in checks {
            assert!(diagnostics.is_none(), "{source}: {diagnostics:?}");
        }
    }
}

#[test]
fn const_syntax_module_entry_accepts_and_preserves_feature_markers() {
    for library in [
        "pub const N: i32 = 2;",
        "pub const fn n() -> i32 { return 2; }",
        "pub fn f(a: [u8; (2)]) {}",
    ] {
        let mut sources = crate::modules::InMemoryModuleSource::new();
        sources.add_file("main.cyt", "import library; fn main() {}");
        sources.add_file("library.cyt", library);
        crate::compile_program("main.cyt", &sources, crate::TargetProfile::Hosted).unwrap();
        let loaded = crate::modules::load_program("main.cyt", &sources).unwrap();
        assert!(loaded.program.const_syntax.is_some());
    }
}

#[test]
fn const_syntax_bounds_recursive_calls_conditionals_and_invalid_body_forms() {
    let mut cases = vec![];
    for depth in [4, 3000] {
        cases.push((
            depth,
            format!(
                "const N: i32 = {}1{};",
                "f(".repeat(depth),
                ")".repeat(depth)
            ),
        ));
        cases.push((depth, format!("const N: bool = {}true;", "!".repeat(depth))));
        cases.push((
            depth,
            format!(
                "const N: i32 = {}1{};",
                "if true { 1 } else { ".repeat(depth),
                "}".repeat(depth)
            ),
        ));
        cases.push((
            depth,
            format!(
                "const fn n() -> i32 {{ {} return 1; {} }}",
                "if true {".repeat(depth),
                "}".repeat(depth)
            ),
        ));
        cases.push((
            depth,
            format!(
                "const fn n() -> i32 {{ {}return 1; {} }}",
                "defer {".repeat(depth),
                "}".repeat(depth)
            ),
        ));
        cases.push((
            depth,
            format!(
                "const fn n(a: {}i32{}) -> i32 {{ return 1; }}",
                "[".repeat(depth),
                "; 1]".repeat(depth)
            ),
        ));
        cases.push((
            depth,
            format!(
                "const fn n() -> i32 {{ let {}a{} = 1; return 1; }}",
                "[".repeat(depth),
                "]".repeat(depth)
            ),
        ));
    }
    for (depth, source) in cases {
        let source = format!("{source} fn after() {{}}");
        let (program, diagnostics) = parsed(&source);
        if depth == 4 {
            assert!(
                diagnostics.is_empty(),
                "{}: {diagnostics:?}",
                &source[..source.len().min(100)]
            );
        } else {
            assert!(
                diagnostics
                    .iter()
                    .any(|d| d.message.contains("depth limit")),
                "{}: {diagnostics:?}",
                &source[..source.len().min(100)]
            );
        }
        assert_eq!(program.functions.last().unwrap().name.value, "after");
    }
}

#[test]
fn const_syntax_accepts_value_if_and_let_in_with_original_precedence() {
    let source =
        "const N: i32 = if !false { let x = 2 in x + 3 * 4 } else if true { 0 } else { -1 };";
    let (program, diagnostics) = parsed(source);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let initializer = &program.const_syntax.as_ref().unwrap().constants[0].initializer;
    let Expression::ValueIf {
        consequence,
        alternative,
        ..
    } = initializer
    else {
        panic!("value if expected")
    };
    let Expression::LetIn { body, .. } = consequence.as_ref() else {
        panic!("let-in expected")
    };
    let Expression::Infix {
        operator, right, ..
    } = body.as_ref()
    else {
        panic!("infix expected")
    };
    assert_eq!(operator, "+");
    assert!(matches!(right.as_ref(), Expression::Infix { operator, .. } if operator == "*"));
    assert!(matches!(alternative.as_ref(), Expression::ValueIf { .. }));
}

#[test]
fn const_syntax_empty_and_invalid_lengths_keep_positions_and_recovery() {
    for (length, message) in [
        ("", "expected an array size, found `]`".to_owned()),
        (";", "expected an array size, found `;`".to_owned()),
        ("1foo", LexErrorKind::MalformedNumericLiteral.message()),
        (
            "9223372036854775808",
            LexErrorKind::NumericLiteralOutOfRange.message(),
        ),
    ] {
        let source =
            format!("fn broken(a: [u8; {length}]) {{}} const KEEP: i32 = 1; fn after() {{}}");
        let (program, diagnostics) = parsed(&source);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        assert_eq!(diagnostics[0].message, message);
        assert_eq!(diagnostics[0].span.start, "fn broken(a: [u8; ".len());
        assert_eq!(program.functions.last().unwrap().name.value, "after");
        assert_eq!(program.const_syntax.unwrap().constants.len(), 1);
    }
}

#[test]
fn const_syntax_legacy_literals_keep_semantic_length_and_ordinary_chains_stay_unbounded() {
    let source = "fn f(a: [u8; 300u8]) {} fn main() {}";
    let (program, diagnostics) = parsed(source);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert!(program.const_syntax.is_none());
    let validated = crate::validated::validate_program(&program).unwrap();
    let parameter = program.functions[0].params[0]
        .binding_name()
        .unwrap()
        .token
        .span;
    assert!(matches!(
        validated.resolved_type_at(parameter),
        crate::types::ResolvedType::Array { length: 300, .. }
    ));
    assert!(
        crate::compile(crate::CompileInput {
            source_name: "input.cyt",
            source
        })
        .is_ok()
    );
    let expression = vec!["1"; 300].join(" + ");
    let (program, diagnostics) = parsed(&format!("fn f() -> i32 {{ return {expression}; }}"));
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert!(program.const_syntax.is_none());
}
