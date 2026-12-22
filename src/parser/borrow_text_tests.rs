use super::*;

#[test]
fn borrow_text_syntax_acceptance() {
    for body in [
        "if let t = s[0..3] {} else e {}",
        "if let t = (s[0..3]) {} else {}",
        "if let t = strview::from_utf8(&buf[0..n]) {} else {}",
        "if let t = s[2..1] { if let u = t[0..1] {} else {} } else {}",
        "defer if let t = s[0..3] {} else {}",
        "defer { if let t = strview::from_utf8(&buf) {} else {} }",
    ] {
        let source = format!("fn f() {{ {body} }}");
        let mut parser = Parser::new(Lexer::new(source));
        parser.parse_program();
        assert!(
            parser.diagnostics.is_empty(),
            "{body}: {:?}",
            parser.diagnostics
        );
    }
}

#[test]
fn borrow_text_rejections() {
    for (body, message, start, end) in [
        (
            "if let t = s[0..3] {}",
            "expected `else` after the borrowed string success block, found `}`",
            31,
            32,
        ),
        (
            "if let t = s[..3] {} else {}",
            "subslice ranges require a start expression before `..`",
            22,
            24,
        ),
        (
            "if let t = s[0..] {} else {}",
            "subslice ranges require an end expression after `..`",
            25,
            26,
        ),
        (
            "let x = if let t = s[0..3] {} else {};",
            "expected an expression, found `let`",
            20,
            23,
        ),
        (
            "if true {} else if let t = s[0..3] {} else {}",
            "expected an expression, found `let`",
            28,
            31,
        ),
        (
            "if let t = s[0..3] {} else if let u = s[0..1] {} else {}",
            "expected `{` after the borrowed string `else`, found `if`",
            36,
            38,
        ),
        (
            "if let t = strview::from_utf8(&buf) {} else err {}",
            "UTF-8 validation does not accept a failure name",
            53,
            56,
        ),
        (
            "if let t = foo {} else {}",
            "expected a substring range or `strview::from_utf8` input after `if let`",
            20,
            23,
        ),
        (
            "if let t = strview::from_utf8() {} else {}",
            "expected a substring range or `strview::from_utf8` input after `if let`",
            20,
            40,
        ),
        (
            "if let t = strview::from_utf8(&a, &b) {} else {}",
            "expected a substring range or `strview::from_utf8` input after `if let`",
            20,
            46,
        ),
    ] {
        let source = format!("fn f() {{ {body} }}");
        let mut parser = Parser::new(Lexer::new(source));
        parser.parse_program();
        assert_eq!(
            parser.diagnostics,
            vec![Diagnostic::new(message, Span::new(start, end))],
            "{body}"
        );
    }
}

#[test]
fn borrow_text_ast_preserves_forms_names_and_continuation() {
    let source = "fn f() { if let t = (s[lo..hi]) { return 1; } else err { return 2; } if let u = strview::from_utf8(&buf) {} else {} return 3; }";
    let mut parser = Parser::new(Lexer::new(source.into()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    let [
        Statement::BorrowText {
            token,
            name,
            source: crate::ast::TextSource::Substring { place, start, end },
            success,
            failure_name: Some(error),
            failure,
        },
        Statement::BorrowText {
            source: crate::ast::TextSource::Utf8 { argument },
            failure_name: None,
            ..
        },
        Statement::Return { .. },
    ] = program.functions[0].body.statements.as_slice()
    else {
        panic!("unexpected AST");
    };
    assert_eq!(token.span, Span::new(9, 11));
    assert_eq!(name.value, "t");
    assert_eq!(error.value, "err");
    for (expression, spelling) in [(place, "s"), (start, "lo"), (end, "hi")] {
        assert!(
            matches!(expression.as_ref(), Expression::Identifier(name) if name.value == spelling)
        );
    }
    assert!(matches!(
        argument.as_ref(),
        Expression::ReferenceArgument { .. }
    ));
    assert!(matches!(
        success.statements.as_slice(),
        [Statement::Return { .. }]
    ));
    assert!(matches!(
        failure.statements.as_slice(),
        [Statement::Return { .. }]
    ));
}
