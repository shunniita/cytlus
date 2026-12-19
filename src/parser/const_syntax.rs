use super::*;

// Windowsの通常スタックに既存parserの再帰フレームが収まるように制限する。
pub(super) const CONST_PARSE_MAX_DEPTH: usize = 32;
pub(super) const CONST_EXPRESSION_MAX_HEIGHT: usize = 128;

impl Parser {
    pub(super) fn is_const_start(&self) -> bool {
        matches!(self.cur_token.token_type, TokenType::Ident(_))
            && self.cur_token.literal == "const"
    }

    pub(super) fn consumed_const_identifier(&self) -> bool {
        self.is_const_start()
            && !Self::const_declaration_tail(
                &self.peek_token.token_type,
                self.lookahead_after_peek(),
            )
    }

    pub(super) fn peek_starts_const_declaration(&self) -> bool {
        if !matches!(self.peek_token.token_type, TokenType::Ident(_))
            || self.peek_token.literal != "const"
        {
            return false;
        }
        let mut tail = self.lookahead_after_peek();
        let next = tail.next_token();
        Self::const_declaration_tail(&next.token_type, tail)
    }

    fn const_declaration_tail(next: &TokenType, mut tail: super::generic_types::Lookahead) -> bool {
        match next {
            TokenType::Function => true,
            TokenType::Ident(_) => matches!(
                tail.next_token().token_type,
                TokenType::Colon | TokenType::Assign
            ),
            _ => false,
        }
    }

    pub(super) fn parse_const_definition(
        &mut self,
        token: Token,
        public: Option<Span>,
    ) -> PResult<ConstDef> {
        if !self.cur_token_is(&TokenType::Ident(String::new())) {
            return Err(ParseAbort::Unreported(Diagnostic::new(
                format!(
                    "expected a constant name, found {}",
                    describe(&self.cur_token)
                ),
                self.cur_token.span,
            )));
        }
        let name = Identifier {
            token: self.cur_token.clone(),
            value: self.cur_token.literal.clone(),
        };
        self.expect_peek(TokenType::Colon, "`:` after the constant name")?;
        let declared_type = self.parse_type_syntax("a constant type")?;
        self.expect_peek(TokenType::Assign, "`=` after the constant type")?;
        self.next_token();
        let initializer = self.parse_enclosed_expression()?;
        self.expect_peek(TokenType::Semicolon, "`;` after the constant initializer")?;
        self.next_token();
        Ok(ConstDef {
            token,
            name,
            module: ModuleId(0),
            public,
            declared_type,
            initializer,
        })
    }

    pub(super) fn parse_array_length(&mut self) -> PResult<ArrayLengthSyntax> {
        self.next_token();
        if let TokenType::Int(parsed) = self.cur_token.token_type
            && self.peek_token_is(&TokenType::RBracket)
        {
            if !parsed.magnitude.fits_legacy_signed_range() {
                return Err(ParseAbort::Unreported(Diagnostic::new(
                    LexErrorKind::NumericLiteralOutOfRange.message(),
                    self.cur_token.span,
                )));
            }
            return Ok(ArrayLengthSyntax::Literal {
                magnitude: parsed.magnitude,
                span: self.cur_token.span,
            });
        }
        if matches!(
            self.cur_token.token_type,
            TokenType::RBracket | TokenType::Semicolon | TokenType::Eof
        ) {
            return Err(ParseAbort::Unreported(Diagnostic::new(
                format!(
                    "expected an array size, found {}",
                    describe(&self.cur_token)
                ),
                self.cur_token.span,
            )));
        }
        let start = self.cur_token.span.start;
        let saved = std::mem::replace(&mut self.const_context, true);
        let expression = self.parse_enclosed_expression();
        self.const_context = saved;
        let expression = expression?;
        let span = Span::new(start, self.cur_token.span.end);
        self.const_syntax
            .get_or_insert_default()
            .array_length_expressions
            .insert((span.start, span.end), expression);
        Ok(ArrayLengthSyntax::Expression { span })
    }

    pub(super) fn with_const_depth<T>(
        &mut self,
        parse: impl FnOnce(&mut Self) -> PResult<T>,
    ) -> PResult<T> {
        if !self.const_context {
            return parse(self);
        }
        if self.const_depth >= CONST_PARSE_MAX_DEPTH {
            return Err(self.const_depth_error(CONST_PARSE_MAX_DEPTH));
        }
        self.const_depth += 1;
        let result = parse(self);
        self.const_depth -= 1;
        result
    }

    fn const_depth_error(&self, limit: usize) -> ParseAbort {
        ParseAbort::Unreported(Diagnostic::new(
            format!("constant syntax exceeds the depth limit of {limit}"),
            self.cur_token.span,
        ))
    }

    pub(super) fn check_const_height(&self, expression: &Expression) -> PResult<()> {
        if !self.const_context {
            return Ok(());
        }
        // 左結合の式はPratt parserの再帰深さに現れないため、構築のたびに木の高さも確認する。
        let mut pending = vec![(expression, 1)];
        while let Some((expression, depth)) = pending.pop() {
            if depth > CONST_EXPRESSION_MAX_HEIGHT {
                return Err(self.const_depth_error(CONST_EXPRESSION_MAX_HEIGHT));
            }
            let mut push = |child| pending.push((child, depth + 1));
            match expression {
                Expression::ValueIf {
                    condition,
                    consequence,
                    alternative,
                    ..
                } => {
                    push(condition.as_ref());
                    push(consequence.as_ref());
                    push(alternative.as_ref());
                }
                Expression::LetIn { value, body, .. } => {
                    push(value.as_ref());
                    push(body.as_ref());
                }
                Expression::Infix { left, right, .. }
                | Expression::CompoundAssign { left, right, .. } => {
                    push(left.as_ref());
                    push(right.as_ref());
                }
                Expression::Assign { left, value, .. } => {
                    push(left.as_ref());
                    push(value.as_ref());
                }
                Expression::Prefix { right, .. } => push(right.as_ref()),
                Expression::ReferenceArgument { place, .. } => push(place.as_ref()),
                Expression::Propagate { operand, .. } | Expression::Cast { operand, .. } => {
                    push(operand.as_ref())
                }
                Expression::MemberAccess { object, .. } => push(object.as_ref()),
                Expression::IndexAccess { array, index, .. } => {
                    push(array.as_ref());
                    push(index.as_ref());
                }
                Expression::SliceAccess {
                    array, start, end, ..
                } => {
                    push(array);
                    push(start);
                    push(end);
                }
                Expression::MethodCall {
                    receiver,
                    arguments,
                    ..
                } => {
                    // フィールド呼び出しと同じ上限にするため、レシーバの上にメンバ式1段を数える
                    pending.push((receiver.as_ref(), depth + 2));
                    pending.extend(arguments.iter().map(|argument| (argument, depth + 1)));
                }
                Expression::Call {
                    function,
                    arguments,
                    ..
                } => {
                    push(function.as_ref());
                    for argument in arguments {
                        push(argument);
                    }
                }
                Expression::Constructor { arguments, .. } => {
                    for argument in arguments {
                        push(argument);
                    }
                }
                Expression::TupleLiteral { elements, .. }
                | Expression::ArrayLiteral { elements, .. } => {
                    for element in elements {
                        push(element);
                    }
                }
                Expression::StructLiteral { fields, .. } => {
                    for (_, value) in fields {
                        push(value);
                    }
                }
                Expression::Match {
                    scrutinee, arms, ..
                } => {
                    push(scrutinee.as_ref());
                    for arm in arms {
                        if let Some(guard) = &arm.guard {
                            push(guard.as_ref());
                        }
                        push(arm.body.as_ref());
                    }
                }
                Expression::If { condition, .. } => push(condition.as_ref()),
                Expression::FunctionLiteral { .. }
                | Expression::Identifier(_)
                | Expression::QualifiedName { .. }
                | Expression::TraitFunction { .. }
                | Expression::AssociatedFunction { .. }
                | Expression::IntegerLiteral { .. }
                | Expression::FloatLiteral { .. }
                | Expression::UnitLiteral { .. }
                | Expression::Boolean { .. }
                | Expression::StringLiteral { .. }
                | Expression::CharLiteral { .. } => {}
            }
        }
        Ok(())
    }
}
