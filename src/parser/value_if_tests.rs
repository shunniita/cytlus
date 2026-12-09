use super::*;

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

fn value(source: &str) -> Expression {
    let program = parse(&format!("fn f() -> i32 {{ return {source}; }}"));
    let Statement::Return {
        return_value: Some(value),
        ..
    } = &program.functions[0].body.statements[0]
    else {
        panic!("expected return value");
    };
    value.clone()
}

#[test]
fn value_branches_compose_bindings_in_enclosed_expressions() {
    for source in [
        "if b { let n = 1 in let m = n + 2 in n + m } else { 0 }",
        "if (b) { f(let n = 1 in n + 2, 3) } else { 0 }",
        "if b { (let n = 1 in n) + 2 } else { 0 }",
        "if b { let n = let m = 1 in m + 2 in n + 3 } else { 0 }",
        "if b { let n = if c { 1 } else { 2 } in n } else if c { 3 } else { 4 }",
        "if b { match(x) { E::A() => let n = 1 in n, E::B() => 0 } } else { 0 }",
        "if b { let n = in(1) in n } else { 0 }",
        "if b { let n = row.in in in(n) } else { 0 }",
        "if b { let in = in in in } else { 0 }",
    ] {
        assert!(
            matches!(value(source), Expression::ValueIf { .. }),
            "{source}"
        );
    }
    for source in [
        include_str!("../../.kiro/specs/value-if-expressions/verification/direct.cyt"),
        include_str!("../../.kiro/specs/value-if-expressions/verification/let-in.cyt"),
        include_str!("../../.kiro/specs/value-if-expressions/verification/reference.cyt"),
    ] {
        parse(source);
    }
}

#[test]
fn bindings_associate_right_and_else_if_is_an_expression() {
    let expression =
        value("if b { let n = 1 in let m = n + 2 in n + m } else if c { 3 } else { 4 }");
    let Expression::ValueIf {
        consequence,
        alternative,
        ..
    } = expression
    else {
        panic!("expected value-if");
    };
    let Expression::LetIn {
        name, value, body, ..
    } = *consequence
    else {
        panic!("expected outer binding");
    };
    assert_eq!(name.value, "n");
    assert!(matches!(*value, Expression::IntegerLiteral { .. }));
    let Expression::LetIn {
        name, value, body, ..
    } = *body
    else {
        panic!("expected inner binding as the whole outer body");
    };
    assert_eq!(name.value, "m");
    assert!(matches!(*value, Expression::Infix { .. }));
    assert!(matches!(*body, Expression::Infix { .. }));
    assert!(matches!(*alternative, Expression::ValueIf { .. }));
}

#[test]
fn value_nodes_keep_real_source_spans() {
    let source =
        "fn f() -> i32 { return if b { let n = in(1) in n + 2 } else if c { 3 } else { 4 }; }";
    let program = parse(source);
    let Statement::Return {
        return_value: Some(expression),
        ..
    } = &program.functions[0].body.statements[0]
    else {
        panic!("expected return value");
    };
    let Expression::ValueIf {
        consequence,
        alternative,
        close,
        ..
    } = expression
    else {
        panic!("expected value-if");
    };
    let Expression::LetIn {
        name,
        value,
        delimiter,
        body,
        ..
    } = consequence.as_ref()
    else {
        panic!("expected binding");
    };
    assert_eq!(
        &source[expression.span().start..expression.span().end],
        "if b { let n = in(1) in n + 2 } else if c { 3 } else { 4 }"
    );
    assert_eq!(
        &source[consequence.span().start..consequence.span().end],
        "let n = in(1) in n + 2"
    );
    assert_eq!(&source[name.token.span.start..name.token.span.end], "n");
    assert_eq!(&source[value.span().start..value.span().end], "in(1)");
    assert_eq!(&source[delimiter.start..delimiter.end], "in");
    assert_eq!(&source[body.span().start..body.span().end], "n + 2");
    assert_eq!(
        &source[alternative.span().start..alternative.span().end],
        "if c { 3 } else { 4 }"
    );
    assert_eq!(&source[close.start..close.end], "}");
    assert_eq!(close.end, alternative.span().end);
}

#[test]
fn malformed_value_branches_report_the_offending_token() {
    for (expression, fragment, message) in [
        ("if b { } else { 0 }", "}", "expected an expression"),
        ("if b { 1 }", ";", "expected `else`"),
        (
            "if b { f(); 1 } else { 0 }",
            ";",
            "after the value-if branch expression",
        ),
        (
            "if b { 1 2 } else { 0 }",
            "2",
            "after the value-if branch expression",
        ),
        ("if b { let n = f(); n } else { 0 }", ";", "expected `in`"),
        ("if b { let n = 1 n } else { 0 }", "n }", "expected `in`"),
        ("if b { let n = in(1) } else { 0 }", "}", "expected `in`"),
        ("if b { let n = in n } else { 0 }", "n }", "expected `in`"),
        ("if b { let n = } else { 0 }", "}", "expected an expression"),
        (
            "if b { let n = 1 in } else { 0 }",
            "}",
            "expected an expression",
        ),
        (
            "if b { let mut n = 1 in n } else { 0 }",
            "mut",
            "a name after `let`",
        ),
        (
            "if b { let n: i32 = 1 in n } else { 0 }",
            ":",
            "`=` after the local binding name",
        ),
        (
            "if b { x = 1 } else { 0 }",
            "=",
            "assignment is not allowed",
        ),
        (
            "if b { f(x += 1) } else { 0 }",
            "+=",
            "assignment is not allowed",
        ),
        (
            "if b { return 1; } else { 0 }",
            "return",
            "expected an expression",
        ),
        (
            "if b { break; } else { 0 }",
            ";",
            "after the value-if branch expression",
        ),
        (
            "if b { continue; } else { 0 }",
            ";",
            "after the value-if branch expression",
        ),
        (
            "if b { defer f(); } else { 0 }",
            "defer",
            "expected an expression",
        ),
        (
            "if b { errdefer f(); } else { 0 }",
            "errdefer",
            "expected an expression",
        ),
        ("if b { 1 } else if c { 2 }", ";", "expected `else`"),
    ] {
        let source = format!("fn f() -> i32 {{ return {expression}; }}");
        let mut parser = Parser::new(Lexer::new(source.clone()));
        parser.parse_program();
        let diagnostic = parser
            .diagnostics
            .first()
            .expect("must reject malformed branch");
        assert!(
            diagnostic.message.contains(message),
            "{source}: {diagnostic:?}"
        );
        let start =
            "fn f() -> i32 { return ".len() + expression.find(fragment).unwrap_or(expression.len());
        assert_eq!(diagnostic.span.start, start, "{source}: {diagnostic:?}");
        let token_length = fragment.split_whitespace().next().unwrap().len();
        assert_eq!(
            diagnostic.span.end,
            start + token_length,
            "{source}: {diagnostic:?}"
        );
    }
}

#[test]
fn bindings_are_confined_to_branches_and_function_bodies_use_statements() {
    value(
        "if b { apply(fn(x: i32) -> i32 { let mut y = x; y += 1; if b { return y; } return 0; }) } else { 0 }",
    );
    value(
        "if b { apply(fn() -> i32 { for n in 0..2 {} return if c { let n = 1 in n } else { 0 }; }) } else { 0 }",
    );
    for source in [
        "fn f() -> i32 { return let n = 1 in n; }",
        "fn f() -> i32 { return if b { apply(fn() -> i32 { return let n = 1 in n; }) } else { 0 }; }",
        "fn f() -> i32 { return if b { apply(fn() -> i32 { let n = 1 in n; return n; }) } else { 0 }; }",
        "fn f() -> i32 { return if b { apply(fn() -> i32 { if c { 1 } else { 2 } }) } else { 0 }; }",
    ] {
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        parser.parse_program();
        assert!(!parser.diagnostics.is_empty(), "{source}");
    }
}
