use super::*;

#[derive(Clone)]
pub(super) struct Lookahead {
    lexer: Lexer,
    pending: Option<Token>,
}

impl Lookahead {
    pub(super) fn next_token(&mut self) -> Token {
        self.pending
            .take()
            .unwrap_or_else(|| self.lexer.next_token())
    }

    pub(super) fn into_parser(self, current: Token, next: Token) -> Parser {
        Parser::with_tokens(self.lexer, current, next, self.pending)
    }
}

impl Parser {
    pub(super) fn lookahead_after_peek(&self) -> Lookahead {
        Lookahead {
            lexer: self.l.clone(),
            pending: self.pending_token.clone(),
        }
    }

    pub(super) fn parse_type_parameters(
        &mut self,
        for_function: bool,
    ) -> PResult<(Vec<Identifier>, Vec<Vec<TraitRef>>)> {
        let mut parameters = Vec::new();
        let mut bounds = Vec::new();
        if !self.peek_token_is(&TokenType::Lt) {
            return Ok((parameters, bounds));
        }
        self.next_token();
        loop {
            if for_function
                && self.peek_token.literal == "const"
                && matches!(
                    self.lookahead_after_peek().next_token().token_type,
                    TokenType::Ident(_)
                )
            {
                let span = self.peek_token.span;
                // 引数内のconstをトップレベルの回復境界と誤認しないように消費する。
                self.next_token();
                self.next_token();
                return Err(ParseAbort::Unreported(Diagnostic::new(
                    "const type parameters are not supported",
                    span,
                )));
            }
            self.expect_peek(TokenType::Ident(String::new()), "a type parameter name")?;
            parameters.push(Identifier {
                token: self.cur_token.clone(),
                value: self.cur_token.literal.clone(),
            });
            if for_function {
                bounds.push(self.parse_type_parameter_bounds()?);
            }
            if !self.peek_token_is(&TokenType::Comma) {
                break;
            }
            self.next_token();
        }
        self.expect_type_close()?;
        Ok((parameters, bounds))
    }

    fn parse_type_parameter_bounds(&mut self) -> PResult<Vec<TraitRef>> {
        let mut bounds = Vec::new();
        if self.peek_token_is(&TokenType::Colon) {
            loop {
                self.next_token();
                bounds.push(self.parse_trait_ref()?);
                if !self.peek_token_is(&TokenType::Plus) {
                    break;
                }
            }
        }
        Ok(bounds)
    }

    pub(super) fn parse_type_arguments(&mut self) -> PResult<Vec<TypeSyntax>> {
        let mut arguments = Vec::new();
        if !self.peek_token_is(&TokenType::Lt) {
            return Ok(arguments);
        }
        self.next_token();
        loop {
            arguments.push(self.parse_type_syntax("a type argument")?);
            if !self.peek_token_is(&TokenType::Comma) {
                break;
            }
            self.next_token();
        }
        self.expect_type_close()?;
        Ok(arguments)
    }

    fn expect_type_close(&mut self) -> PResult<()> {
        let remainder = match self.peek_token.token_type {
            TokenType::Shr => Some((TokenType::Gt, ">")),
            TokenType::GtEq => Some((TokenType::Assign, "=")),
            _ => None,
        };
        if let Some((token_type, literal)) = remainder {
            debug_assert!(self.pending_token.is_none());
            let span = self.peek_token.span;
            self.pending_token = Some(Token {
                token_type,
                literal: literal.into(),
                span: Span::new(span.start + 1, span.end),
            });
            self.peek_token = Token {
                token_type: TokenType::Gt,
                literal: ">".into(),
                span: Span::new(span.start, span.start + 1),
            };
        }
        let Err(abort) = self.expect_peek(TokenType::Gt, "`>` after the type arguments") else {
            return Ok(());
        };
        if self.is_const_start() && matches!(self.peek_token.token_type, TokenType::Ident(_)) {
            // 型引数・型パラメーターとして読んだ const からは同期しない。
            self.next_token();
        } else if self.peek_token.literal == "const" {
            self.next_token();
            // コンマが欠けた <T const N: i32> と、閉じ忘れの後の独立した定数宣言を区別する。
            if self.const_parameter_before_delimiter() {
                self.next_token();
            }
        }
        Err(abort)
    }

    fn const_parameter_before_delimiter(&self) -> bool {
        let mut tail = self.lookahead_after_peek();
        matches!(self.peek_token.token_type, TokenType::Ident(_))
            && matches!(tail.next_token().token_type, TokenType::Colon)
            && self.token_starts_type(&tail.next_token().token_type)
            && matches!(
                tail.next_token().token_type,
                TokenType::Comma | TokenType::Gt | TokenType::Shr | TokenType::GtEq
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_const_parameter_preserves_the_next_constant_declaration() {
        for (item, unexpected) in [
            ("struct S<const N: i32> {}", "N"),
            ("struct S<const N: i32, T> {}", "N"),
            ("struct S<const N: [i32; 2]> {}", "N"),
            ("enum E<T, const N: i32> {}", "N"),
            ("struct S<T const N: i32> {}", "const"),
        ] {
            let source = format!("{item} const AFTER: i32 = 3;");
            let mut parser = Parser::new(Lexer::new(source.clone()));
            let program = parser.parse_program();
            let start = source.find(unexpected).unwrap();
            assert_eq!(parser.diagnostics.len(), 1, "{:?}", parser.diagnostics);
            assert_eq!(
                parser.diagnostics[0].span,
                Span::new(start, start + unexpected.len())
            );
            let constants = program.const_syntax.unwrap().constants;
            assert_eq!(constants.len(), 1);
            assert_eq!(constants[0].name.value, "AFTER");
        }
    }

    #[test]
    fn split_closers_keep_literal_absolute_span_and_one_lexical_error() {
        for (source, remainder, literal) in [
            (":>>@", TokenType::Gt, ">"),
            (":>=@", TokenType::Assign, "="),
        ] {
            let mut parser = Parser::new(Lexer::with_base(source.into(), 100));
            parser.expect_type_close().unwrap();
            assert_eq!(parser.cur_token.token_type, TokenType::Gt);
            assert_eq!(parser.cur_token.literal, ">");
            assert_eq!(parser.cur_token.span, Span::new(101, 102));
            assert_eq!(parser.peek_token.token_type, remainder);
            assert_eq!(parser.peek_token.literal, literal);
            assert_eq!(parser.peek_token.span, Span::new(102, 103));
            assert!(parser.diagnostics.is_empty());
            assert!(matches!(
                parser.lookahead_after_peek().next_token().token_type,
                TokenType::Invalid(_)
            ));
            assert!(parser.diagnostics.is_empty());
            parser.next_token();
            assert_eq!(parser.diagnostics.len(), 1);
            assert_eq!(parser.diagnostics[0].span, Span::new(103, 104));
            parser.next_token();
            assert_eq!(parser.diagnostics.len(), 1);
        }
    }

    #[test]
    fn lookahead_and_advancement_both_read_pending_before_the_lexer() {
        let mut parser = Parser::new(Lexer::new(": > tail".into()));
        let pending = Token {
            token_type: TokenType::Assign,
            literal: "=".into(),
            span: Span::new(3, 4),
        };
        parser.pending_token = Some(pending.clone());
        let mut lookahead = parser.lookahead_after_peek();
        assert_eq!(lookahead.next_token(), pending);
        assert_eq!(lookahead.next_token().literal, "tail");
        parser.next_token();
        assert_eq!(parser.peek_token, pending);
        parser.next_token();
        assert_eq!(parser.peek_token.literal, "tail");
    }
}
