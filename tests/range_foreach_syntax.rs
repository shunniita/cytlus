use cytlus::ast::{Expression, ForEachBinding, ForEachSource, Program, RangeEnd, Statement};
use cytlus::diagnostic::Span;
use cytlus::lexer::Lexer;
use cytlus::parser::Parser;
use cytlus::token::TokenType;

fn parse(source: &str) -> Program {
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    assert!(
        parser.diagnostics.is_empty(),
        "{source}: {:?}",
        parser.diagnostics
    );
    program
}

#[test]
fn range_tokens_preserve_decimals_and_member_access() {
    let source = "0..6 1.25..3.5 point.x step in";
    let mut lexer = Lexer::new(source.to_string());
    let expected = [
        "0", "..", "6", "1.25", "..", "3.5", "point", ".", "x", "step", "in",
    ];
    let mut offset = 0;
    for literal in expected {
        let token = lexer.next_token();
        assert_eq!(token.literal, literal);
        let start = offset + source[offset..].find(literal).unwrap();
        assert_eq!(token.span, Span::new(start, start + literal.len()));
        if literal == ".." {
            assert_eq!(token.token_type, TokenType::DotDot);
        }
        if matches!(literal, "step" | "in") {
            assert_eq!(token.token_type, TokenType::Ident(literal.to_string()));
        }
        offset = token.span.end;
    }
    assert_eq!(lexer.next_token().token_type, TokenType::Eof);
}

#[test]
fn ast_distinguishes_iteration_sources_and_preserves_header_spans() {
    let source = "fn run() { for i in 0..step step step { return i; } for value in items {} for j in 1..=3 {} }";
    let program = parse(source);
    let statements = &program.functions[0].body.statements;
    let Statement::ForEach {
        token,
        header,
        binding: ForEachBinding::Identifier(binding),
        source: iteration,
        body,
    } = &statements[0]
    else {
        panic!("expected for-each");
    };
    assert_eq!(&source[token.span.start..token.span.end], "for");
    assert_eq!(
        &source[header.start..header.end],
        "for i in 0..step step step"
    );
    assert_eq!(binding.value, "i");
    assert_eq!(
        &source[binding.token.span.start..binding.token.span.end],
        "i"
    );
    let ForEachSource::Range {
        start,
        end,
        step: Some(step),
        endpoint: RangeEnd::Exclusive,
    } = iteration.as_ref()
    else {
        panic!("expected range with an explicit step");
    };
    assert_eq!(&source[start.span().start..start.span().end], "0");
    let first_step = source.find("step").unwrap();
    assert_eq!(end.span(), Span::new(first_step, first_step + 4));
    assert_eq!(step.span(), Span::new(first_step + 10, first_step + 14));
    assert!(
        matches!(&body.statements[0], Statement::Return { return_value: Some(Expression::Identifier(name)), .. } if name.value == "i")
    );
    let Statement::ForEach {
        source: iteration, ..
    } = &statements[1]
    else {
        panic!("expected for-each");
    };
    assert!(
        matches!(iteration.as_ref(), ForEachSource::Array { expression: Expression::Identifier(name) } if name.value == "items")
    );
    let Statement::ForEach {
        source: iteration, ..
    } = &statements[2]
    else {
        panic!("expected for-each");
    };
    assert!(matches!(
        iteration.as_ref(),
        ForEachSource::Range {
            step: None,
            endpoint: RangeEnd::Inclusive,
            ..
        }
    ));
}

#[test]
fn ranges_arrays_empty_bodies_and_contextual_identifiers_are_accepted() {
    for header in [
        "i in 0..6",
        "i in 5..0 step -2",
        "i in 0..step step step",
        "step in in..step step step",
        "item in items",
        "item in [1, 2, 3]",
        "item in make_items()",
        "item in (Items {})",
        "i in limits.start..limits.end step strides[0]",
        "i in limits.start..=limits.end step strides[0]",
        "i in 1..=step step step",
    ] {
        let program = parse(&format!("fn run() {{ for {header} {{}} let kept = 1; }}"));
        assert_eq!(program.functions[0].body.statements.len(), 2, "{header}");
    }
}

#[test]
fn nested_foreach_and_existing_for_keep_following_statements() {
    let program = parse(
        "fn run() { for (let mut i = 0; i < 2; i = i + 1) { for item in items { for j in 0..item {} } } for (;; ) {} let step = 1.25; let in = point.x; }",
    );
    assert_eq!(program.functions[0].body.statements.len(), 4);
}

#[test]
fn malformed_headers_report_the_missing_component_and_recover() {
    for (header, marker) in [
        ("i 0..2 {}", "0"),
        ("i in ..2 {}", ".."),
        ("i in 0.. {}", "{"),
        ("i in 0..2 step {}", "{"),
        ("item in items step 2 {}", "step"),
        ("i in 0..2 step 1 step 2 {}", "step 2"),
        ("i in 0.. =2 {}", "="),
        ("i in 0..= {}", "{"),
        ("i in 0..=2 step {}", "{"),
    ] {
        let source = format!("fn bad() {{ for {header} }} fn kept() {{}}");
        let mut parser = Parser::new(Lexer::new(source.clone()));
        let program = parser.parse_program();
        assert_eq!(
            parser.diagnostics.len(),
            1,
            "{header}: {:?}",
            parser.diagnostics
        );
        let start = source.find(header).unwrap() + header.find(marker).unwrap();
        let length = marker.split_whitespace().next().unwrap().len();
        assert_eq!(
            parser.diagnostics[0].span,
            Span::new(start, start + length),
            "{header}"
        );
        assert!(
            program
                .functions
                .iter()
                .any(|function| function.name.value == "kept")
        );
    }
}

#[test]
fn range_is_not_a_general_expression() {
    for statement in [
        "let range = 0..2;",
        "consume(0..2);",
        "return 0..2;",
        "let range = 0..=2;",
        "consume(0..=2);",
        "return 0..=2;",
    ] {
        let mut parser = Parser::new(Lexer::new(format!(
            "fn bad() {{ {statement} }} fn kept() {{}}"
        )));
        let program = parser.parse_program();
        assert!(!parser.diagnostics.is_empty(), "{statement}");
        assert!(
            program
                .functions
                .iter()
                .any(|function| function.name.value == "kept")
        );
    }
}

#[test]
fn inclusive_range_tokens_are_contiguous_and_preserve_spans() {
    let source = "0..=6 1.25..=3.5 point.x 0.. =6";
    let mut lexer = Lexer::new(source.to_string());
    let mut offset = 0;
    for literal in [
        "0", "..=", "6", "1.25", "..=", "3.5", "point", ".", "x", "0", "..", "=", "6",
    ] {
        let token = lexer.next_token();
        assert_eq!(token.literal, literal);
        if literal == "..=" {
            assert_eq!(token.token_type, TokenType::DotDotEq);
        }
        let start = offset + source[offset..].find(literal).unwrap();
        assert_eq!(token.span, Span::new(start, start + literal.len()));
        offset = token.span.end;
    }
}

#[test]
fn inclusive_range_headers_accept_contextual_step_and_reject_split_delimiters() {
    for header in [
        "i in 0..=2",
        "i in 5..=0 step -2",
        "step in in..=step step step",
        "i in limits.start..=limits.end step strides[0]",
    ] {
        let program = parse(&format!("fn run() {{ for {header} {{}} let kept = 1; }}"));
        assert_eq!(program.functions[0].body.statements.len(), 2);
    }
    for (header, marker) in [
        ("i in 0.. =2 {}", "="),
        ("i in 0..= {}", "{"),
        ("i in 0..=2 step {}", "{"),
    ] {
        let source = format!("fn bad() {{ for {header} }} fn kept() {{}}");
        let mut parser = Parser::new(Lexer::new(source.clone()));
        let program = parser.parse_program();
        assert_eq!(
            parser.diagnostics.len(),
            1,
            "{header}: {:?}",
            parser.diagnostics
        );
        let start = source.find(header).unwrap() + header.find(marker).unwrap();
        assert_eq!(parser.diagnostics[0].span, Span::new(start, start + 1));
        assert!(
            program
                .functions
                .iter()
                .any(|function| function.name.value == "kept")
        );
    }
    let mut parser = Parser::new(Lexer::new(
        "extern \"C\" fn bad(..=); fn kept() {}".to_string(),
    ));
    let program = parser.parse_program();
    assert!(!parser.diagnostics.is_empty());
    assert!(
        program
            .functions
            .iter()
            .any(|function| function.name.value == "kept")
    );
}
