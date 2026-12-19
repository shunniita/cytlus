use super::*;
use crate::ast::{IntegerPatternLiteral, Pattern};

const UNSUPPORTED_BINDING: &str = "`mut`, `ref`, and reference patterns are not supported";

impl Parser {
    pub(super) fn parse_match_pattern(&mut self) -> PResult<Pattern> {
        self.with_const_depth(|parser| parser.parse_match_pattern_inner())
    }

    fn parse_match_pattern_inner(&mut self) -> PResult<Pattern> {
        let first = self.parse_match_alternative()?;
        if !self.peek_token_is(&TokenType::BitOr) {
            return Ok(first);
        }

        let mut alternatives = vec![first];
        while self.peek_token_is(&TokenType::BitOr) {
            self.next_token();
            self.next_token();
            if matches!(
                self.cur_token.token_type,
                TokenType::FatArrow
                    | TokenType::Comma
                    | TokenType::RParen
                    | TokenType::RBrace
                    | TokenType::Eof
                    | TokenType::BitOr
            ) {
                return Err(pattern_error(
                    "expected a pattern after `|`",
                    self.cur_token.span,
                ));
            }
            alternatives.push(self.parse_match_alternative()?);
        }
        Ok(Pattern::Or(alternatives))
    }

    fn parse_match_alternative(&mut self) -> PResult<Pattern> {
        let span = self.cur_token.span;
        let pattern = match self.cur_token.token_type {
            TokenType::Ident(_) | TokenType::Enum => self.parse_named_pattern()?,
            TokenType::LParen => self.parse_tuple_pattern()?,
            TokenType::Minus if matches!(self.peek_token.token_type, TokenType::Float { .. }) => {
                self.next_token();
                Pattern::Float {
                    minus: Some(span),
                    token: self.cur_token.clone(),
                }
            }
            TokenType::Minus | TokenType::Int(_) => self.parse_integer_pattern()?,
            TokenType::Char(_) => self.parse_char_pattern()?,
            TokenType::Float { .. } => Pattern::Float {
                minus: None,
                token: self.cur_token.clone(),
            },
            TokenType::True | TokenType::False => Pattern::Bool {
                value: self.cur_token_is(&TokenType::True),
                span,
            },
            TokenType::BitOr => return Err(pattern_error("a pattern cannot start with `|`", span)),
            TokenType::Or => {
                return Err(pattern_error(
                    "use `|` to separate pattern alternatives",
                    span,
                ));
            }
            TokenType::DotDot => {
                return Err(pattern_error("rest patterns are not supported", span));
            }
            TokenType::DotDotEq => {
                return Err(pattern_error(
                    "expected an integer literal before `..=`",
                    span,
                ));
            }
            TokenType::String(ref value) => Pattern::String {
                value: value.clone(),
                span,
            },
            TokenType::LBracket => self.parse_array_pattern()?,
            TokenType::Mut | TokenType::BitAnd | TokenType::And => {
                return Err(pattern_error(UNSUPPORTED_BINDING, span));
            }
            TokenType::Invalid(LexErrorKind::UnknownCharacter('@')) => {
                return Err(self.reject_at_pattern(span));
            }
            TokenType::Invalid(_) => return Err(ParseAbort::Reported),
            _ => return Err(pattern_error("expected a pattern", span)),
        };
        let next = self.peek_token.span;
        match self.peek_token.token_type {
            TokenType::Or => {
                return Err(pattern_error(
                    "use `|` to separate pattern alternatives",
                    next,
                ));
            }
            TokenType::Invalid(LexErrorKind::UnknownCharacter('@')) => {
                return Err(self.reject_at_pattern(next));
            }
            TokenType::DotDot | TokenType::DotDotEq => {
                let message = if matches!(
                    pattern,
                    Pattern::IntegerRange { .. } | Pattern::CharRange { .. }
                ) {
                    "a range pattern cannot have more than two endpoints"
                } else {
                    "expected an integer literal before the range operator"
                };
                return Err(pattern_error(message, next));
            }
            _ => {}
        }
        Ok(pattern)
    }

    fn parse_integer_pattern(&mut self) -> PResult<Pattern> {
        let first =
            self.parse_integer_pattern_literal("expected an integer literal in a pattern")?;
        let endpoint = match self.peek_token.token_type {
            TokenType::DotDot => RangeEnd::Exclusive,
            TokenType::DotDotEq => RangeEnd::Inclusive,
            _ => {
                return Ok(Pattern::Integer {
                    minus: first.minus,
                    token: first.token,
                    magnitude: first.magnitude,
                });
            }
        };
        self.next_token();
        self.next_token();
        let last = self.parse_integer_pattern_literal(
            "expected an integer literal after the range operator",
        )?;
        Ok(Pattern::IntegerRange {
            first,
            last,
            endpoint,
        })
    }

    fn parse_char_pattern(&mut self) -> PResult<Pattern> {
        let start = self.cur_token.span;
        let TokenType::Char(first) = self.cur_token.token_type else {
            unreachable!("the caller checked for a character literal");
        };
        let endpoint = match self.peek_token.token_type {
            TokenType::DotDot => RangeEnd::Exclusive,
            TokenType::DotDotEq => RangeEnd::Inclusive,
            _ => {
                return Ok(Pattern::Char {
                    value: first,
                    span: start,
                });
            }
        };
        self.next_token();
        self.next_token();
        match self.cur_token.token_type {
            TokenType::Char(last) => Ok(Pattern::CharRange {
                first,
                last,
                endpoint,
                span: Span::new(start.start, self.cur_token.span.end),
            }),
            TokenType::Invalid(_) => Err(ParseAbort::Reported),
            _ => Err(pattern_error(
                "expected a character literal after the range operator",
                self.cur_token.span,
            )),
        }
    }

    fn parse_integer_pattern_literal(&mut self, expected: &str) -> PResult<IntegerPatternLiteral> {
        let minus = if self.cur_token_is(&TokenType::Minus) {
            let span = self.cur_token.span;
            self.next_token();
            Some(span)
        } else {
            None
        };
        match self.cur_token.token_type {
            TokenType::Int(parsed) => Ok(IntegerPatternLiteral {
                minus,
                token: self.cur_token.clone(),
                magnitude: parsed.magnitude,
            }),
            TokenType::Invalid(_) => Err(ParseAbort::Reported),
            _ => Err(pattern_error(
                if minus.is_some() {
                    "expected an integer literal after `-` in a pattern"
                } else {
                    expected
                },
                self.cur_token.span,
            )),
        }
    }

    fn reject_at_pattern(&mut self, span: Span) -> ParseAbort {
        // `@` の字句診断は先読みによって報告済みなので、同じ位置の文言を置き換える。
        let diagnostic = self
            .diagnostics
            .iter_mut()
            .rev()
            .find(|diagnostic| diagnostic.span == span)
            .expect("invalid pattern token already has a lexical diagnostic");
        diagnostic.message = "`@` patterns are not supported".into();
        ParseAbort::Reported
    }

    fn parse_named_pattern(&mut self) -> PResult<Pattern> {
        let span = self.cur_token.span;
        if self.cur_token.literal == "_" {
            return Ok(Pattern::Wildcard(span));
        }
        match self.peek_token.token_type {
            TokenType::Ident(_) | TokenType::Enum | TokenType::Mut
                if self.cur_token.literal == "ref" =>
            {
                Err(pattern_error(UNSUPPORTED_BINDING, span))
            }
            TokenType::LParen => Err(pattern_error(
                "a variant pattern must be written as `Type::Variant(...)`",
                span,
            )),
            TokenType::LBrace | TokenType::Dot | TokenType::ColonColon => self.parse_path_pattern(),
            _ => Ok(Pattern::Binding(self.current_identifier())),
        }
    }

    fn parse_path_pattern(&mut self) -> PResult<Pattern> {
        let start = self.cur_token.span.start;
        let separator = self.peek_token.span;
        let (name, module) = self.parse_named_path()?;
        if module.is_some()
            && !matches!(
                self.peek_token.token_type,
                TokenType::LBrace | TokenType::ColonColon
            )
        {
            return Err(pattern_error(
                "constant patterns are not supported",
                separator,
            ));
        }
        self.check_self_value_path(&name, module.as_ref());
        let type_name = TypeSyntax::Named {
            name: name.value,
            module: module.map(|module| module.value),
            arguments: Vec::new(),
            span: Span::new(start, self.cur_token.span.end),
        };
        if self.peek_token_is(&TokenType::LBrace) {
            return self.parse_struct_pattern(type_name);
        }
        self.expect_peek(TokenType::ColonColon, "`::` before the variant name")?;
        self.expect_peek(TokenType::Ident(String::new()), "a variant name after `::`")?;
        let variant = Box::new(self.current_identifier());
        if self.peek_token_is(&TokenType::LBrace) {
            return Err(pattern_error(
                "named payload patterns are not supported",
                self.peek_token.span,
            ));
        }
        self.expect_peek(TokenType::LParen, "`(` after the pattern variant")?;
        let open = self.cur_token.span;
        let mut payload = Vec::new();
        let mut rest = None;
        while !self.peek_token_is(&TokenType::RParen) {
            self.next_token();
            if self.cur_token_is(&TokenType::DotDot) {
                if rest.is_some() {
                    return Err(pattern_error(
                        "a variant pattern can have only one `..`",
                        self.cur_token.span,
                    ));
                }
                rest = Some((payload.len(), self.cur_token.span));
            } else {
                payload.push(self.parse_match_pattern()?);
            }
            if self.peek_token_is(&TokenType::Colon) {
                return Err(pattern_error(
                    "named payload patterns are not supported",
                    self.peek_token.span,
                ));
            }
            if !self.peek_token_is(&TokenType::Comma) {
                break;
            }
            self.next_token();
        }
        self.expect_peek(TokenType::RParen, "`)` after pattern bindings")?;
        Ok(Pattern::Variant {
            type_name,
            variant,
            payload,
            rest,
            open,
            close: self.cur_token.span,
        })
    }

    fn parse_struct_pattern(&mut self, type_name: TypeSyntax) -> PResult<Pattern> {
        self.next_token();
        let mut fields = Vec::new();
        let mut rest = None;
        while !self.peek_token_is(&TokenType::RBrace) {
            if self.peek_token_is(&TokenType::DotDot) {
                self.next_token();
                rest = Some(self.cur_token.span);
                if self.peek_token_is(&TokenType::Comma) {
                    self.next_token();
                }
                break;
            }
            self.expect_peek(
                TokenType::Ident(String::new()),
                "a field name in the struct pattern",
            )?;
            let name = self.current_identifier();
            self.expect_peek(TokenType::Colon, "`:` after the struct pattern field name")?;
            self.next_token();
            fields.push((name, self.parse_match_pattern()?));
            if !self.peek_token_is(&TokenType::Comma) {
                break;
            }
            self.next_token();
        }
        let closing = if rest.is_some() {
            "`}` after `..` in a struct pattern"
        } else {
            "`}` after the struct pattern fields"
        };
        self.expect_peek(TokenType::RBrace, closing)?;
        Ok(Pattern::Struct {
            type_name,
            fields,
            rest,
            close: self.cur_token.span,
        })
    }

    fn parse_array_pattern(&mut self) -> PResult<Pattern> {
        let open = self.cur_token.span;
        let mut elements = Vec::new();
        let mut rest = None;
        while !self.peek_token_is(&TokenType::RBracket) {
            self.next_token();
            if self.cur_token_is(&TokenType::DotDot) {
                let span = self.cur_token.span;
                if rest.is_some() {
                    return Err(pattern_error(
                        "an array pattern can have only one `..`",
                        span,
                    ));
                }
                rest = Some((elements.len(), span));
            } else {
                elements.push(self.parse_match_pattern()?);
            }
            if !self.peek_token_is(&TokenType::Comma) {
                break;
            }
            self.next_token();
        }
        self.expect_peek(TokenType::RBracket, "`]` after the array pattern")?;
        let close = self.cur_token.span;
        if rest.is_none() && elements.is_empty() {
            return Err(pattern_error(
                "an array pattern needs at least one element",
                Span::new(open.start, close.end),
            ));
        }
        Ok(Pattern::Array {
            elements,
            rest,
            open,
            close,
        })
    }

    fn parse_tuple_pattern(&mut self) -> PResult<Pattern> {
        let open = self.cur_token.span;
        let mut elements = Vec::new();
        let mut rest = None;
        if !self.peek_token_is(&TokenType::RParen) {
            loop {
                self.next_token();
                if self.cur_token_is(&TokenType::DotDot) {
                    let span = self.cur_token.span;
                    if rest.is_some() {
                        return Err(pattern_error(
                            "a tuple pattern can have only one `..`",
                            span,
                        ));
                    }
                    rest = Some((elements.len(), span));
                } else {
                    elements.push(self.parse_match_pattern()?);
                }
                if !self.peek_token_is(&TokenType::Comma) {
                    break;
                }
                self.next_token();
                if self.peek_token_is(&TokenType::RParen) {
                    return Err(pattern_error(
                        "a tuple pattern cannot end with `,`",
                        self.cur_token.span,
                    ));
                }
            }
        }
        self.expect_peek(TokenType::RParen, "`)` after the tuple pattern")?;
        let close = self.cur_token.span;
        if rest.is_none() && elements.len() < 2 {
            return Err(pattern_error(
                "a tuple pattern needs at least two elements",
                Span::new(open.start, close.end),
            ));
        }
        Ok(Pattern::Tuple {
            elements,
            rest,
            open,
            close,
        })
    }
}

fn pattern_error(message: &str, span: Span) -> ParseAbort {
    ParseAbort::Unreported(Diagnostic::new(message, span))
}

pub(super) fn peek_first_arm(lexer: &mut generic_types::Lookahead) -> Option<TokenType> {
    use TokenType::*;

    let mut depth = 0usize;
    let mut type_depth = 0usize;
    let mut after_path_separator = false;
    loop {
        let kind = lexer.next_token().token_type;
        match kind {
            Eof => return None,
            RBrace if depth == 0 => return None,
            FatArrow if depth == 0 && type_depth == 0 => {
                return Some(lexer.next_token().token_type);
            }
            Comma if depth == 0 && type_depth == 0 => return None,
            LParen | LBracket | LBrace => depth += 1,
            RParen | RBracket | RBrace => depth = depth.saturating_sub(1),
            // 型引数の外側では `<` は比較演算子にもなる。
            Lt if after_path_separator || type_depth > 0 => type_depth += 1,
            Gt => type_depth = type_depth.saturating_sub(1),
            Shr => type_depth = type_depth.saturating_sub(2),
            _ => {}
        }
        after_path_separator = kind == ColonColon;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_body(body: &str) -> Vec<Statement> {
        let mut parser = Parser::new(Lexer::new(format!("fn f() {{ {body} }}")));
        let mut program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        program.functions.pop().unwrap().body.statements
    }

    #[test]
    fn match_calls_in_if_and_for_each_headers() {
        let statements = parse_body(
            "if match(1) {}
             if match (b) { x; }
             for i in 0..match(1) { x; }",
        );
        let [
            Statement::Expression {
                expression:
                    Expression::If {
                        condition: empty,
                        consequence: empty_body,
                        ..
                    },
                ..
            },
            Statement::Expression {
                expression:
                    Expression::If {
                        condition: nonempty,
                        consequence: nonempty_body,
                        ..
                    },
                ..
            },
            Statement::ForEach { source, .. },
        ] = statements.as_slice()
        else {
            panic!("unexpected statements: {statements:?}");
        };
        let ForEachSource::Range { end, .. } = source.as_ref() else {
            panic!("expected a for-each range: {source:?}");
        };
        for expression in [empty, nonempty, end] {
            assert!(matches!(
                expression.as_ref(),
                Expression::Call { function, .. }
                    if matches!(function.as_ref(), Expression::Identifier(name) if name.value == "match")
            ));
        }
        assert!(empty_body.statements.is_empty());
        assert!(matches!(
            nonempty_body.statements.as_slice(),
            [Statement::Expression { expression: Expression::Identifier(name), .. }] if name.value == "x"
        ));
    }

    #[test]
    fn match_expressions_in_if_while_and_c_style_for_conditions() {
        let statements = parse_body(
            "if match (b) { true => true, false => false } {}
             while match (b) { true => true, false => false } {}
             for (; match (b) { _ => true };) {}",
        );
        let [
            Statement::Expression {
                expression:
                    Expression::If {
                        condition: if_condition,
                        ..
                    },
                ..
            },
            Statement::While {
                condition: while_condition,
                ..
            },
            Statement::For {
                condition: Some(for_condition),
                ..
            },
        ] = statements.as_slice()
        else {
            panic!("unexpected statements: {statements:?}");
        };
        assert!(matches!(if_condition.as_ref(), Expression::Match { .. }));
        assert!(matches!(while_condition, Expression::Match { .. }));
        assert!(matches!(for_condition, Expression::Match { .. }));
    }

    #[test]
    fn match_at_statement_start_uses_the_first_arm_body() {
        let statements = parse_body("match (b) { x => {} } match (b) { x => 1 };");
        assert!(matches!(
            statements.as_slice(),
            [
                Statement::Match { .. },
                Statement::Expression {
                    expression: Expression::Match { .. },
                    ..
                },
            ]
        ));
    }

    #[test]
    fn match_parses_guards_in_expression_and_statement_arms() {
        let statements = parse_body(
            "match (b) { true if pred::<i32, Box<bool>>(1) => {} }
             if match (b) { true if pred::<i32, bool>(1) => true, _ => false } {}",
        );
        let [
            Statement::Match {
                arms: statement_arms,
                ..
            },
            Statement::Expression {
                expression: Expression::If { condition, .. },
                ..
            },
        ] = statements.as_slice()
        else {
            panic!("unexpected statements: {statements:?}");
        };
        assert!(matches!(
            statement_arms[0].guard.as_deref(),
            Some(Expression::Call { .. })
        ));
        let Expression::Match { arms, .. } = condition.as_ref() else {
            panic!("expected an expression match, found {condition:?}");
        };
        assert!(matches!(
            arms[0].guard.as_deref(),
            Some(Expression::Call { .. })
        ));
        assert!(arms[1].guard.is_none());
    }

    #[test]
    fn variant_rest_accepts_all_positions_and_nested_ranges() {
        for (source, expected_offset) in [
            ("V::Data(.., Inner::Item(1..=2), n)", 0),
            ("V::Data(0..1, .., n)", 1),
            ("V::Data(n, ..,)", 1),
            ("V::Empty(..)", 0),
        ] {
            let statements = parse_body(&format!("match (v) {{ {source} => {{}} }}"));
            let Statement::Match { arms, .. } = &statements[0] else {
                panic!("expected a match");
            };
            let Pattern::Variant { rest, .. } = &arms[0].pattern else {
                panic!("expected a variant");
            };
            assert_eq!(rest.map(|(offset, _)| offset), Some(expected_offset));
        }
        parse_body(
            "if match (v) { V::Data(n, ..) | V::Data(.., n) => true, V::Empty(..) => false } {}",
        );
    }

    #[test]
    fn array_rest_accepts_all_positions_and_an_optional_trailing_comma() {
        let statements = parse_body(
            "match (v) { [.., n] | [n, ..,] => {} }
             if match (v) { [true, .., 7] => true, [..] => false } {}",
        );
        assert_eq!(statements.len(), 2);
    }

    #[test]
    fn tuple_rest_accepts_all_positions_and_match_headers() {
        let statements = parse_body(
            "match (v) { (.., n) | (n, ..) => {} }
             if match (v) { (true, .., 7) => true, (..) => false } {}",
        );
        assert_eq!(statements.len(), 2);
    }

    #[test]
    fn struct_rest_accepts_a_final_marker_and_optional_comma() {
        let statements = parse_body(
            "match (v) { S { .. } => {} }
             match (v) { module.S { n: value, .., } => {} }",
        );
        assert_eq!(statements.len(), 2);
    }

    #[test]
    fn array_patterns_parse_nested_positions_candidates_and_headers() {
        let statements = parse_body(
            "match (v) { [[true | false,], _] | [[_,], false] => {} }
             if match (v) { [[true,], _] => true, _ => false } {}",
        );
        assert!(matches!(
            statements.as_slice(),
            [
                Statement::Match { .. },
                Statement::Expression {
                    expression: Expression::If { .. },
                    ..
                }
            ]
        ));
    }

    #[test]
    fn struct_patterns_preserve_named_fields_and_match_headers() {
        let statements = parse_body(
            "match (value) { package.Item { flag: true, data: Empty {}, } => {} }
             if match (value) { Item { data: _, flag: true } => true, _ => false } {}",
        );
        let [
            Statement::Match { arms, .. },
            Statement::Expression {
                expression: Expression::If { condition, .. },
                ..
            },
        ] = statements.as_slice()
        else {
            panic!("{statements:?}");
        };
        assert!(matches!(condition.as_ref(), Expression::Match { .. }));
        let Pattern::Struct {
            type_name: TypeSyntax::Named { name, module, .. },
            fields,
            ..
        } = &arms[0].pattern
        else {
            panic!("{arms:?}");
        };
        assert_eq!(name, "Item");
        assert_eq!(module.as_deref(), Some("package"));
        let [
            (flag, Pattern::Bool { value: true, .. }),
            (data, Pattern::Struct { fields, .. }),
        ] = fields.as_slice()
        else {
            panic!("{fields:?}");
        };
        assert_eq!(flag.value, "flag");
        assert_eq!(data.value, "data");
        assert!(fields.is_empty());
    }

    #[test]
    fn float_patterns_parse_in_statements_and_nested_alternatives() {
        parse_body(
            "match (value) { -1.5f32 => {}, _ => {} }
             if match (value) { 0.5 => true, _ => false } {}",
        );
        let source = "(-1.25f32 | 1.5f32, true) =>";
        let mut parser = Parser::new(Lexer::new(source.into()));
        let Pattern::Tuple { elements, .. } = parser.parse_match_pattern().unwrap() else {
            panic!("expected a tuple");
        };
        let Pattern::Or(items) = &elements[0] else {
            panic!("expected alternatives");
        };
        let [
            Pattern::Float {
                minus: Some(minus),
                token: negative,
            },
            Pattern::Float {
                minus: None,
                token: positive,
            },
        ] = items.as_slice()
        else {
            panic!("expected negative and positive literals: {items:?}");
        };
        assert_eq!(&source[minus.start..negative.span.end], "-1.25f32");
        assert_eq!(&source[positive.span.start..positive.span.end], "1.5f32");
        assert!(parser.peek_token_is(&TokenType::FatArrow));
    }

    #[test]
    fn integer_range_patterns_parse_in_match_headers_and_nested_alternatives() {
        parse_body(
            "match (i) { 0..10 => {}, _ => {} }
             if match (i) { 0..=10 => true, _ => false } {}
             for j in 0..match (i) { 0..10 => 1, _ => 2 } {}",
        );
        let source = "(-10..=-1 | 0..10, true) =>";
        let mut parser = Parser::new(Lexer::new(source.into()));
        let Pattern::Tuple { elements, .. } = parser.parse_match_pattern().unwrap() else {
            panic!("expected a tuple pattern");
        };
        let Pattern::Or(alternatives) = &elements[0] else {
            panic!("expected two alternatives");
        };
        let [
            Pattern::IntegerRange {
                first,
                last,
                endpoint: RangeEnd::Inclusive,
            },
            Pattern::IntegerRange {
                first: unsigned,
                last: end,
                endpoint: RangeEnd::Exclusive,
            },
        ] = alternatives.as_slice()
        else {
            panic!("expected a closed and a half-open range: {alternatives:?}");
        };
        assert_eq!(first.magnitude.value(), 10);
        assert_eq!(last.magnitude.value(), 1);
        assert!(first.minus.is_some() && last.minus.is_some());
        assert_eq!(unsigned.magnitude.value(), 0);
        assert_eq!(end.magnitude.value(), 10);
        assert!(unsigned.minus.is_none() && end.minus.is_none());
        assert!(parser.peek_token_is(&TokenType::FatArrow));
    }

    #[test]
    fn string_patterns_parse_in_nested_alternatives_and_match_headers() {
        parse_body(
            r#"match (value) { ("a\0b" | "", true) => {}, _ => {} }
               if match (value) { "é" => true, _ => false } {}"#,
        );
        let source = r#"("é\0" | "", true) =>"#;
        let mut parser = Parser::new(Lexer::new(source.into()));
        let Pattern::Tuple { elements, .. } = parser.parse_match_pattern().unwrap() else {
            panic!("expected a tuple pattern");
        };
        let Pattern::Or(alternatives) = &elements[0] else {
            panic!("expected alternatives");
        };
        let [
            Pattern::String { value, span },
            Pattern::String {
                value: empty,
                span: empty_span,
            },
        ] = alternatives.as_slice()
        else {
            panic!("expected two strings: {alternatives:?}");
        };
        assert_eq!(value.as_bytes(), "é\0".as_bytes());
        assert_eq!(&source[span.start..span.end], r#""é\0""#);
        assert!(empty.is_empty());
        assert_eq!(&source[empty_span.start..empty_span.end], "\"\"");
        assert!(parser.peek_token_is(&TokenType::FatArrow));
    }

    #[test]
    fn an_invalid_escape_in_a_string_pattern_reports_once_and_recovers() {
        let source = r#"fn broken() { match (x) { "\q" => {}, _ => {} } } fn later() {}"#;
        let mut parser = Parser::new(Lexer::new(source.into()));
        let program = parser.parse_program();
        let [diagnostic] = parser.diagnostics.as_slice() else {
            panic!("expected one diagnostic: {:?}", parser.diagnostics);
        };
        assert!(
            diagnostic.message.contains("unknown escape"),
            "{diagnostic:?}"
        );
        assert_eq!(&source[diagnostic.span.start..diagnostic.span.end], r"\q");
        assert_eq!(program.functions.len(), 1);
        assert_eq!(program.functions[0].name.value, "later");
    }

    #[test]
    fn match_lookahead_preserves_single_guard_and_range_diagnostics() {
        for (statement, token, message) in [
            (
                "if match (b) { true if => true } {}",
                "=>",
                "expected a guard expression before `=>`",
            ),
            (
                "if match (1) { 0..=false => true, _ => true } {}",
                "false",
                "expected an integer literal after the range operator",
            ),
        ] {
            let source = format!("fn f() {{ {statement} }}");
            let start = source.rfind(token).unwrap();
            let mut parser = Parser::new(Lexer::new(source));
            parser.parse_program();
            assert_eq!(
                parser.diagnostics,
                [Diagnostic::new(
                    message,
                    Span::new(start, start + token.len())
                )],
                "{statement}"
            );
        }
    }

    #[test]
    fn match_pattern_preserves_nesting_precedence_and_delimiters() {
        let source = "lib.Read::Item(Inner::Value((0xffu8 | -9223372036854775808, true)), ref, false,) | _ =>";
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let Pattern::Or(alternatives) = parser.parse_match_pattern().unwrap() else {
            panic!("expected alternatives");
        };
        let [
            Pattern::Variant {
                type_name,
                variant,
                payload,
                rest: None,
                open,
                close,
            },
            wildcard,
        ] = alternatives.as_slice()
        else {
            panic!("unexpected alternatives: {alternatives:?}");
        };
        assert_eq!(
            *wildcard,
            Pattern::Wildcard(Span::new(source.len() - 4, source.len() - 3))
        );
        assert_eq!(
            *type_name,
            TypeSyntax::Named {
                name: "Read".into(),
                module: Some("lib".into()),
                arguments: Vec::new(),
                span: Span::new(0, 8),
            }
        );
        assert_eq!(variant.value, "Item");
        assert_eq!(*open, Span::new(14, 15));
        let outer_close = source.rfind(')').unwrap();
        assert_eq!(*close, Span::new(outer_close, outer_close + 1));
        let [
            Pattern::Variant { payload: inner, .. },
            Pattern::Binding(binding),
            Pattern::Bool { value: false, .. },
        ] = payload.as_slice()
        else {
            panic!("unexpected payload: {payload:?}");
        };
        assert_eq!(binding.value, "ref");
        let [Pattern::Tuple { elements, .. }] = inner.as_slice() else {
            panic!("unexpected nested payload: {inner:?}");
        };
        let [Pattern::Or(numbers), Pattern::Bool { value: true, .. }] = elements.as_slice() else {
            panic!("unexpected tuple elements: {elements:?}");
        };
        let [
            Pattern::Integer {
                minus: None,
                token,
                magnitude,
            },
            Pattern::Integer {
                minus: Some(minus),
                magnitude: negative,
                ..
            },
        ] = numbers.as_slice()
        else {
            panic!("unexpected integer alternatives: {numbers:?}");
        };
        assert_eq!(token.literal, "0xffu8");
        assert_eq!(magnitude.value(), 255);
        assert_eq!(negative.value(), 1_u64 << 63);
        assert_eq!(&source[minus.start..minus.end], "-");
        assert_eq!(parser.cur_token.literal, "_");
        assert!(parser.peek_token_is(&TokenType::FatArrow));
        assert!(parser.diagnostics.is_empty());
    }

    #[test]
    fn unsupported_match_patterns_report_once_at_the_offending_token_and_recover() {
        let prefix = "fn broken(e: E) -> i32 { return match (e) { ";
        for (arm, token, message) in [
            (
                "() => 0",
                "()",
                "a tuple pattern needs at least two elements",
            ),
            (
                "(p) => 0",
                "(p)",
                "a tuple pattern needs at least two elements",
            ),
            ("(p,) => 0", ",", "a tuple pattern cannot end with `,`"),
            ("(p, q,) => 0", ",", "a tuple pattern cannot end with `,`"),
            ("| x => 0", "|", "a pattern cannot start with `|`"),
            ("x | => 0", "=>", "expected a pattern after `|`"),
            ("E::V(x |, y) => 0", ",", "expected a pattern after `|`"),
            ("E::V(x |) => 0", ")", "expected a pattern after `|`"),
            ("x | | y => 0", "|", "expected a pattern after `|`"),
            (
                "x || y => 0",
                "||",
                "use `|` to separate pattern alternatives",
            ),
            (
                "|| x => 0",
                "||",
                "use `|` to separate pattern alternatives",
            ),
            (
                "-true => 0",
                "true",
                "expected an integer literal after `-` in a pattern",
            ),
            (
                "- -1 => 0",
                "-",
                "expected an integer literal after `-` in a pattern",
            ),
            (
                "0.. => 0",
                "=>",
                "expected an integer literal after the range operator",
            ),
            (
                "-1..=x => 0",
                "x",
                "expected an integer literal after the range operator",
            ),
            (
                "0..1..2 => 0",
                "..",
                "a range pattern cannot have more than two endpoints",
            ),
            (
                "0..1 + 2 => 0",
                "+",
                "expected `=>` after the pattern, found `+`",
            ),
            (
                "true..1 => 0",
                "..",
                "expected an integer literal before the range operator",
            ),
            (
                "E::V(.., ..) => 0",
                "..",
                "a variant pattern can have only one `..`",
            ),
            (
                "1.0..2.0 => 0",
                "..",
                "expected an integer literal before the range operator",
            ),
            (
                "[] => 0",
                "[]",
                "an array pattern needs at least one element",
            ),
            (
                "[.., ..] => 0",
                "..",
                "an array pattern can have only one `..`",
            ),
            (
                "(.., ..) => 0",
                "..",
                "a tuple pattern can have only one `..`",
            ),
            (
                "S { .., n: _ } => 0",
                "n",
                "expected `}` after `..` in a struct pattern, found `n`",
            ),
            (
                "S { .., .. } => 0",
                "..",
                "expected `}` after `..` in a struct pattern, found `..`",
            ),
            (
                "Record { value } => 0",
                "}",
                "expected `:` after the struct pattern field name, found `}`",
            ),
            (
                "E::V { value } => 0",
                "{",
                "named payload patterns are not supported",
            ),
            (
                "E::V(value: x) => 0",
                ":",
                "named payload patterns are not supported",
            ),
            ("E::V(@) => 0", "@", "`@` patterns are not supported"),
            ("x @ _ => 0", "@", "`@` patterns are not supported"),
            ("E::V(mut x) => 0", "mut", UNSUPPORTED_BINDING),
            ("E::V(ref x) => 0", "ref", UNSUPPORTED_BINDING),
            ("E::V(ref mut x) => 0", "ref", UNSUPPORTED_BINDING),
            ("E::V(&x) => 0", "&", UNSUPPORTED_BINDING),
            ("m.NAME => 0", ".", "constant patterns are not supported"),
            (
                "Name(x) => 0",
                "Name",
                "a variant pattern must be written as `Type::Variant(...)`",
            ),
            ("i32::Some(x) => 0", "i32", "expected a pattern"),
            (
                "E::<T>::V() => 0",
                "<",
                "expected a variant name after `::`, found `<`",
            ),
            (
                "E::V() = > 0",
                "=",
                "expected `=>` after the pattern, found `=`",
            ),
            (
                "E::V() =/*comment*/> 0",
                "=",
                "expected `=>` after the pattern, found `=`",
            ),
        ] {
            let source = format!("{prefix}{arm} }}; }} fn later() {{}}");
            let start = prefix.len() + arm.rfind(token).unwrap();
            let end = start + token.len();
            let mut parser = Parser::new(Lexer::new(source));
            let program = parser.parse_program();
            assert_eq!(
                parser.diagnostics,
                [Diagnostic::new(message, Span::new(start, end))],
                "{arm}"
            );
            assert_eq!(program.functions.len(), 1, "{arm}");
            assert_eq!(program.functions[0].name.value, "later", "{arm}");
        }
    }
}
