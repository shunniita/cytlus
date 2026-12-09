use super::*;
use crate::ast::{EnumDef, EnumVariant, MatchArm};
use patterns::peek_first_arm;

impl Parser {
    pub(super) fn parse_enum_definition(&mut self) -> PResult<EnumDef> {
        let token = self.cur_token.clone();
        self.expect_peek(TokenType::Ident(String::new()), "an enum name")?;
        let name = self.current_identifier();
        let (type_parameters, _) = self.parse_type_parameters(false)?;
        self.expect_peek(TokenType::LBrace, "`{` after the enum name")?;
        let mut variants = Vec::new();
        loop {
            if self.peek_token_is(&TokenType::Hash) {
                return self.reject_variant_attributes();
            }
            self.expect_peek(TokenType::Ident(String::new()), "a variant name")?;
            let name = self.current_identifier();
            let mut payload = Vec::new();
            if self.peek_token_is(&TokenType::LParen) {
                self.next_token();
                loop {
                    payload.push(self.parse_type_syntax("a variant payload type")?);
                    if !self.peek_token_is(&TokenType::Comma) {
                        break;
                    }
                    self.next_token();
                    if self.peek_token_is(&TokenType::RParen) {
                        break;
                    }
                }
                self.expect_peek(TokenType::RParen, "`)` after the variant payload types")?;
            }
            let span = Span::new(name.token.span.start, self.cur_token.span.end);
            variants.push(EnumVariant {
                name,
                payload,
                span,
            });
            if !self.peek_token_is(&TokenType::Comma) {
                break;
            }
            self.next_token();
            if self.peek_token_is(&TokenType::RBrace) {
                break;
            }
        }
        self.expect_peek(TokenType::RBrace, "`,` or `}` after the variant")?;
        let close = self.cur_token.span;
        self.next_token();
        Ok(EnumDef {
            token,
            name,
            type_parameters,
            module: ModuleId(0),
            public: None,
            move_span: None,
            variants,
            close,
        })
    }

    fn reject_variant_attributes(&mut self) -> PResult<EnumDef> {
        let span = self.peek_token.span;
        let mut lookahead = self.lookahead_after_peek();
        let target = loop {
            let mut token = lookahead.next_token();
            while !matches!(
                token.token_type,
                TokenType::RBracket
                    | TokenType::Eof
                    | TokenType::Function
                    | TokenType::Struct
                    | TokenType::Enum
            ) {
                token = lookahead.next_token();
            }
            if token.token_type != TokenType::RBracket {
                break token;
            }
            let token = lookahead.next_token();
            if token.token_type != TokenType::Hash {
                break token;
            }
        };
        let independent = matches!(
            target.token_type,
            TokenType::Function
                | TokenType::Struct
                | TokenType::Enum
                | TokenType::Extern
                | TokenType::Eof
        ) || if target.literal == "pub" {
            let next = lookahead.next_token();
            matches!(
                next.token_type,
                TokenType::Function | TokenType::Struct | TokenType::Enum
            ) || self.at_contextual_declaration(&next, &lookahead.next_token(), lookahead)
        } else {
            self.at_contextual_declaration(&target, &lookahead.next_token(), lookahead)
        };
        if !independent {
            while self.cur_token.span.start < target.span.start {
                self.next_token();
            }
        }
        Err(ParseAbort::Unreported(Diagnostic::new(
            "attributes are not allowed on enum variants",
            span,
        )))
    }

    pub(super) fn is_constructor_start(&self) -> bool {
        if self.peek_token_is(&TokenType::ColonColon) {
            return true;
        }
        if !self.peek_token_is(&TokenType::Dot) {
            return false;
        }
        let mut lookahead = self.lookahead_after_peek();
        let name = lookahead.next_token();
        self.token_matches_kind(&name.token_type, &TokenType::Ident(String::new()))
            && lookahead.next_token().token_type == TokenType::ColonColon
    }

    pub(super) fn current_identifier(&self) -> Identifier {
        Identifier {
            token: self.cur_token.clone(),
            value: self.cur_token.literal.clone(),
        }
    }

    pub(super) fn parse_named_path(&mut self) -> PResult<(Identifier, Option<Identifier>)> {
        let mut name = self.current_identifier();
        let mut module = None;
        if self.peek_token_is(&TokenType::Dot) {
            self.next_token();
            self.expect_peek(TokenType::Ident(String::new()), "a type name after `.`")?;
            module = Some(std::mem::replace(&mut name, self.current_identifier()));
        }
        Ok((name, module))
    }

    pub(super) fn parse_constructor(&mut self) -> PResult<Expression> {
        let start = self.cur_token.span.start;
        let (name, module) = self.parse_named_path()?;
        let mut type_end = name.token.span.end;
        self.expect_peek(TokenType::ColonColon, "`::` before the variant name")?;
        let separator = self.cur_token.span;
        let arguments_start = self.peek_token.span.start;
        let type_arguments = self.parse_type_arguments()?;
        let type_arguments_span = if type_arguments.is_empty() {
            None
        } else {
            type_end = self.cur_token.span.end;
            let span = Span::new(arguments_start, type_end);
            if self.peek_token_is(&TokenType::LBrace) {
                return self.parse_struct_literal_body(name, module, type_arguments);
            }
            if self.peek_token_is(&TokenType::LParen) {
                return self.parse_explicit_function_call(name, module, type_arguments, span);
            }
            if !self.peek_token_is(&TokenType::ColonColon) {
                if matches!(self.peek_token.token_type, TokenType::Invalid(_)) {
                    return Err(ParseAbort::Reported);
                }
                return Err(ParseAbort::Unreported(Diagnostic::new(
                    "explicit type arguments must be followed by a call or a constructor",
                    span,
                )));
            }
            self.expect_peek(TokenType::ColonColon, "`::` before the variant name")?;
            Some(Span::new(separator.start, type_end))
        };
        let self_diagnostic =
            (name.value == "Self" && module.is_none()).then_some(self.diagnostics.len());
        self.check_self_value_path(&name, module.as_ref());
        let type_name = TypeSyntax::Named {
            name: name.value,
            module: module.map(|module| module.value),
            arguments: type_arguments,
            span: Span::new(start, type_end),
        };
        self.expect_peek(TokenType::Ident(String::new()), "a variant name after `::`")?;
        let variant = self.current_identifier();
        self.expect_peek(TokenType::LParen, "`(` after the variant name")?;
        let open = self.cur_token.span;
        let mut arguments = Vec::new();
        if !self.peek_token_is(&TokenType::RParen) {
            loop {
                self.next_token();
                arguments.push(self.parse_enclosed_expression()?);
                if !self.peek_token_is(&TokenType::Comma) {
                    break;
                }
                self.next_token();
                if self.peek_token_is(&TokenType::RParen) {
                    break;
                }
            }
        }
        self.expect_peek(TokenType::RParen, "`)` after the constructor arguments")?;
        self.record_self_call(self_diagnostic, type_arguments_span.is_some(), &variant);
        Ok(Expression::Constructor {
            type_name,
            name_span: name.token.span,
            type_arguments_span,
            variant,
            open,
            arguments,
            close: self.cur_token.span,
        })
    }

    fn parse_explicit_function_call(
        &mut self,
        name: Identifier,
        module: Option<Identifier>,
        type_arguments: Vec<TypeSyntax>,
        span: Span,
    ) -> PResult<Expression> {
        if let Some(span) = type_arguments.iter().find_map(inferred_type_argument) {
            return Err(ParseAbort::Unreported(Diagnostic::new(
                "`_` is not allowed in explicit function type arguments",
                span,
            )));
        }
        let callee = match module {
            Some(module) => Expression::QualifiedName { module, name },
            None => Expression::Identifier(name),
        };
        self.next_token();
        self.parse_call(
            callee,
            Some(CallTypeArguments {
                arguments: type_arguments,
                span,
            }),
        )
    }

    pub(super) fn is_match_start(&self) -> bool {
        let Some(mut lexer) = self.peek_match_opening_lbrace() else {
            return false;
        };
        !self.in_condition || peek_first_arm(&mut lexer).is_some()
    }

    pub(super) fn is_statement_match_start(&self) -> bool {
        let Some(mut lexer) = self.peek_match_opening_lbrace() else {
            return false;
        };
        peek_first_arm(&mut lexer) == Some(TokenType::LBrace)
    }

    fn peek_match_opening_lbrace(&self) -> Option<generic_types::Lookahead> {
        if !matches!(self.cur_token.token_type, TokenType::Ident(ref name) if name == "match")
            || !self.peek_token_is(&TokenType::LParen)
        {
            return None;
        }
        let mut lexer = self.lookahead_after_peek();
        if !skip_balanced_parens(&mut lexer) || lexer.next_token().token_type != TokenType::LBrace {
            return None;
        }
        Some(lexer)
    }

    pub(super) fn parse_match_expression(&mut self) -> PResult<Expression> {
        let (token, scrutinee) = self.parse_match_header()?;
        let (arms, close) = self.parse_match_arms(|parser, first| {
            if parser.cur_token_is(&TokenType::LBrace) {
                let message = if first {
                    "block arms are not allowed in a `match` expression"
                } else {
                    "cannot mix block arms into an expression `match`"
                };
                return Err(ParseAbort::Unreported(Diagnostic::new(
                    message,
                    parser.cur_token.span,
                )));
            }
            Ok(Box::new(parser.parse_enclosed_expression()?))
        })?;
        Ok(Expression::Match {
            token,
            scrutinee: Box::new(scrutinee),
            arms,
            close,
        })
    }

    pub(super) fn parse_match_statement(&mut self) -> PResult<Statement> {
        let (token, scrutinee) = self.parse_match_header()?;
        let (arms, close) = self.parse_match_arms(|parser, _| {
            if !parser.cur_token_is(&TokenType::LBrace) {
                return Err(ParseAbort::Unreported(Diagnostic::new(
                    "cannot mix expression arms into a statement `match`",
                    parser.cur_token.span,
                )));
            }
            parser.parse_block()
        })?;
        // 文の `match` は閉じ `}` を消費した位置まで進める。
        self.next_token();
        Ok(Statement::Match {
            token,
            scrutinee,
            arms,
            close,
        })
    }

    fn parse_match_header(&mut self) -> PResult<(Token, Expression)> {
        let token = self.cur_token.clone();
        self.expect_peek(TokenType::LParen, "`(` after `match`")?;
        self.next_token();
        let scrutinee = self.parse_enclosed_expression()?;
        self.expect_peek(TokenType::RParen, "`)` after the `match` scrutinee")?;
        self.expect_peek(TokenType::LBrace, "`{` after `match (...)`")?;
        if self.peek_token_is(&TokenType::RBrace) {
            return Err(ParseAbort::Unreported(Diagnostic::new(
                "`match` must have at least one arm",
                Span::new(self.cur_token.span.start, self.peek_token.span.end),
            )));
        }
        Ok((token, scrutinee))
    }

    fn parse_match_arms<B>(
        &mut self,
        mut parse_body: impl FnMut(&mut Self, bool) -> PResult<B>,
    ) -> PResult<(Vec<MatchArm<B>>, Span)> {
        let mut arms = Vec::new();
        loop {
            if self.peek_token_is(&TokenType::RBrace) {
                self.next_token();
                break;
            }
            self.next_token();
            let pattern = self.parse_match_pattern()?;
            let guard = if self.peek_token_is(&TokenType::If) {
                self.next_token();
                self.next_token();
                if self.cur_token_is(&TokenType::FatArrow) {
                    return Err(ParseAbort::Unreported(Diagnostic::new(
                        "expected a guard expression before `=>`",
                        self.cur_token.span,
                    )));
                }
                Some(Box::new(self.parse_enclosed_expression()?))
            } else {
                None
            };
            let expected = if guard.is_some() {
                "`=>` after the guard"
            } else {
                "`=>` after the pattern"
            };
            self.expect_peek(TokenType::FatArrow, expected)?;
            self.next_token();
            let body = parse_body(self, arms.is_empty())?;
            arms.push(MatchArm {
                pattern,
                guard,
                body,
            });
            if self.peek_token_is(&TokenType::Comma) {
                self.next_token();
                continue;
            }
            if self.peek_token_is(&TokenType::RBrace) {
                self.next_token();
                break;
            }
            return Err(ParseAbort::Unreported(Diagnostic::new(
                format!(
                    "expected `,` or `}}` after the `match` arm, found {}",
                    describe(&self.peek_token)
                ),
                self.peek_token.span,
            )));
        }
        Ok((arms, self.cur_token.span))
    }
}

fn inferred_type_argument(ty: &TypeSyntax) -> Option<Span> {
    match ty {
        TypeSyntax::Function {
            parameters,
            return_type,
            ..
        } => parameters
            .iter()
            .find_map(inferred_type_argument)
            .or_else(|| inferred_type_argument(return_type)),
        TypeSyntax::Named {
            name,
            module: None,
            span,
            ..
        } if name == "_" => Some(*span),
        TypeSyntax::Named { arguments, .. } => arguments.iter().find_map(inferred_type_argument),
        TypeSyntax::Tuple { elements, .. } => elements.iter().find_map(inferred_type_argument),
        TypeSyntax::Array { element, .. } | TypeSyntax::Slice { element, .. } => {
            inferred_type_argument(element)
        }
        TypeSyntax::Reference { referent, .. } => inferred_type_argument(referent),
    }
}

fn skip_balanced_parens(lexer: &mut generic_types::Lookahead) -> bool {
    let mut depth = 1usize;
    while depth > 0 {
        match lexer.next_token().token_type {
            TokenType::LParen => depth += 1,
            TokenType::RParen => depth -= 1,
            TokenType::Eof => return false,
            _ => {}
        }
    }
    true
}
