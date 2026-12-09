use super::generic_types::Lookahead;
use super::*;
use crate::ast::{ImplDef, ImplId, TraitDef, TraitSignature};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ContextualDeclaration {
    Trait,
    TraitImpl,
    TypeImpl,
}

impl Parser {
    pub(super) fn is_trait_start(&self) -> bool {
        self.cur_token.literal == "trait" && self.at_trait_declaration_start()
    }

    pub(super) fn is_impl_start(&self) -> bool {
        self.cur_token.literal == "impl" && self.at_trait_declaration_start()
    }

    pub(super) fn at_trait_declaration_start(&self) -> bool {
        if matches!(self.cur_token.token_type, TokenType::Ident(_))
            && self.cur_token.literal == "pub"
        {
            let mut lookahead = self.lookahead_after_peek();
            let name = lookahead.next_token();
            return self.at_contextual_declaration(&self.peek_token, &name, lookahead);
        }
        self.current_contextual_declaration().is_some()
    }

    fn current_contextual_declaration(&self) -> Option<ContextualDeclaration> {
        self.contextual_declaration(
            &self.cur_token,
            &self.peek_token,
            self.lookahead_after_peek(),
        )
    }

    pub(super) fn at_contextual_declaration(
        &self,
        token: &Token,
        first: &Token,
        lookahead: Lookahead,
    ) -> bool {
        self.contextual_declaration(token, first, lookahead)
            .is_some()
    }

    fn contextual_declaration(
        &self,
        token: &Token,
        first: &Token,
        mut lookahead: Lookahead,
    ) -> Option<ContextualDeclaration> {
        if !matches!(token.token_type, TokenType::Ident(_)) {
            return None;
        }
        let named = matches!(first.token_type, TokenType::Ident(_));
        match token.literal.as_str() {
            "trait"
                if named
                    && matches!(
                        lookahead.next_token().token_type,
                        TokenType::LBrace | TokenType::Lt
                    ) =>
            {
                Some(ContextualDeclaration::Trait)
            }
            "impl" => {
                let type_probe = lookahead.clone();
                let after_name = lookahead.next_token().token_type;
                if named
                    && (after_name == TokenType::For
                        || (after_name == TokenType::Dot
                            && matches!(lookahead.next_token().token_type, TokenType::Ident(_))
                            && lookahead.next_token().token_type == TokenType::For))
                {
                    return Some(ContextualDeclaration::TraitImpl);
                }
                let mut probe = type_probe.into_parser(token.clone(), first.clone());
                probe.import_names.clone_from(&self.import_names);
                if probe.parse_type_syntax("an impl type").is_ok()
                    && probe.peek_token_is(&TokenType::LBrace)
                {
                    return Some(ContextualDeclaration::TypeImpl);
                }
                (named
                    && matches!(
                        after_name,
                        TokenType::For | TokenType::Dot | TokenType::Lt | TokenType::LBrace
                    ))
                .then_some(ContextualDeclaration::TraitImpl)
            }
            _ => None,
        }
    }

    pub(super) fn parse_trait_ref(&mut self) -> PResult<TraitRef> {
        self.expect_peek(TokenType::Ident(String::new()), "a trait name")?;
        let start = self.cur_token.span.start;
        let (name, module) = self.parse_named_path()?;
        let span = Span::new(start, name.token.span.end);
        Ok(TraitRef { module, name, span })
    }

    pub(super) fn parse_trait(&mut self, public: Option<Span>) -> PResult<TraitDef> {
        let token = self.cur_token.clone();
        self.next_token();
        let name = self.current_identifier();
        if self.peek_token_is(&TokenType::Lt) {
            self.diagnostics.push(Diagnostic::new(
                "traits cannot declare type parameters",
                self.peek_token.span,
            ));
            self.skip_trait_type_parameters();
        }
        self.expect_peek(TokenType::LBrace, "`{` after the trait name")?;
        let mut signatures = Vec::new();
        self.in_trait = true;
        let result = self.parse_trait_members(false, |parser| {
            parser.parse_trait_signature().map(|s| signatures.push(s))
        });
        self.in_trait = false;
        result?;
        Ok(TraitDef {
            token,
            module: ModuleId(0),
            public,
            name,
            signatures,
        })
    }

    fn skip_trait_type_parameters(&mut self) {
        let mut depth: usize = 0;
        while !matches!(
            self.peek_token.token_type,
            TokenType::Eof | TokenType::LBrace | TokenType::RBrace
        ) {
            self.next_token();
            match self.cur_token.token_type {
                TokenType::Lt => depth += 1,
                TokenType::Gt => depth -= 1,
                TokenType::Shr => depth = depth.saturating_sub(2),
                _ => {}
            }
            if depth == 0 {
                break;
            }
        }
    }

    fn parse_trait_signature(&mut self) -> PResult<TraitSignature> {
        if !self.cur_token_is(&TokenType::Function) {
            let message = if self.cur_token_is(&TokenType::Hash) {
                "attributes are not allowed on trait signatures"
            } else {
                "expected a function signature in the trait"
            };
            return Err(self.reject_trait_member(message, false));
        }
        self.reject_member_type_parameters("trait signatures cannot declare type parameters")?;
        let token = self.cur_token.clone();
        let FunctionHeader {
            name,
            params,
            return_type,
            ..
        } = self.parse_function_header(true, true, ParameterAttributes::Rejected)?;
        if self.peek_token_is(&TokenType::LBrace) {
            self.next_token();
            return Err(ParseAbort::Unreported(Diagnostic::new(
                "trait signatures cannot have a body",
                self.cur_token.span,
            )));
        }
        self.expect_peek(TokenType::Semicolon, "`;` after the trait signature")?;
        self.next_token();
        Ok(TraitSignature {
            token,
            name,
            params,
            return_type,
        })
    }

    pub(super) fn parse_impl(&mut self, program: &mut Program, header_start: usize) -> PResult<()> {
        let token = self.cur_token.clone();
        let type_impl =
            self.current_contextual_declaration() == Some(ContextualDeclaration::TypeImpl);
        let (trait_ref, self_type) = if type_impl {
            (None, self.parse_type_syntax("an impl type")?)
        } else {
            let Some(trait_ref) = self.parse_impl_trait()? else {
                return Ok(());
            };
            (
                Some(trait_ref),
                self.parse_type_syntax("a type after `for`")?,
            )
        };
        let header_span = Span::new(token.span.start, self_type.span().end);
        self.expect_peek(TokenType::LBrace, "`{` after the impl type")?;
        let id = ImplId(program.impls.len());
        self.record_impl_header(
            id,
            type_impl,
            &self_type,
            Span::new(header_start, header_span.end),
        );
        self.self_type = Some((self_type, Vec::new()));
        let result = self.parse_trait_members(type_impl, |parser| {
            let mut function = parser.parse_impl_function(type_impl)?;
            function.owner = FunctionOwner::Impl(id);
            program.functions.push(function);
            Ok(())
        });
        self.associated_path_recovery.active_impl = None;
        let (self_type, self_type_uses) = self.self_type.take().unwrap();
        program.impls.push(ImplDef {
            token,
            module: ModuleId(0),
            trait_ref,
            self_type,
            self_type_uses,
            header_span,
        });
        result
    }

    fn parse_impl_trait(&mut self) -> PResult<Option<TraitRef>> {
        let span = self.cur_token.span;
        let trait_ref = self.parse_trait_ref()?;
        if !self.peek_token_is(&TokenType::For) {
            self.diagnostics
                .push(Diagnostic::new("`impl` requires `TRAIT for TYPE`", span));
            self.next_token();
            while !matches!(
                self.cur_token.token_type,
                TokenType::LBrace | TokenType::Eof
            ) && (!self.at_declaration_start()
                || (self.cur_token_is(&TokenType::Function)
                    && self.peek_token_is(&TokenType::LParen)))
            {
                self.next_token();
            }
            if self.cur_token_is(&TokenType::LBrace) {
                self.skip_trait_member(MemberDepth::default(), false);
            }
            return Ok(None);
        }
        self.next_token();
        Ok(Some(trait_ref))
    }

    fn parse_impl_function(&mut self, type_impl: bool) -> PResult<FunctionDef> {
        let public = if type_impl
            && self.cur_token.literal == "pub"
            && matches!(self.cur_token.token_type, TokenType::Ident(_))
        {
            let span = self.cur_token.span;
            self.next_token();
            Some(span)
        } else {
            None
        };
        if !self.cur_token_is(&TokenType::Function) {
            let message = match self.cur_token.token_type {
                TokenType::Hash => "attributes are not allowed on impl functions",
                TokenType::Extern => "`extern` is not allowed on impl functions",
                TokenType::Ident(_) if self.cur_token.literal == "pub" => {
                    "`pub` is not allowed on impl functions"
                }
                TokenType::Ident(_) if self.is_const_start() => {
                    "`const` is not allowed on impl functions"
                }
                _ => "expected a function in the impl",
            };
            return Err(self.reject_trait_member(message, type_impl));
        }
        self.reject_member_type_parameters("impl functions cannot declare type parameters")?;
        let mut function = self.parse_function(false)?;
        function.public = public;
        Ok(function)
    }

    fn reject_member_type_parameters(&mut self, message: &str) -> PResult<()> {
        if self.peek_token_is(&TokenType::Ident(String::new())) {
            let next = self.lookahead_after_peek().next_token();
            if next.token_type == TokenType::Lt {
                self.next_token();
                return Err(ParseAbort::Unreported(Diagnostic::new(message, next.span)));
            }
        }
        Ok(())
    }

    fn reject_trait_member(&mut self, message: &str, allow_public: bool) -> ParseAbort {
        let abort = ParseAbort::Unreported(Diagnostic::new(message, self.cur_token.span));
        loop {
            match self.cur_token.token_type {
                TokenType::Hash => {
                    self.next_token();
                    if self.cur_token_is(&TokenType::LBracket) {
                        self.next_token();
                        while !matches!(
                            self.cur_token.token_type,
                            TokenType::RBracket | TokenType::RBrace | TokenType::Eof
                        ) && !self.at_named_function()
                        {
                            if allow_public && self.at_public_function() {
                                return abort;
                            }
                            self.next_token();
                        }
                        if self.cur_token_is(&TokenType::RBracket) {
                            self.next_token();
                        }
                    }
                }
                TokenType::Ident(_)
                    if matches!(self.cur_token.literal.as_str(), "pub" | "const") =>
                {
                    self.next_token();
                }
                TokenType::Extern => {
                    self.next_token();
                    if matches!(self.cur_token.token_type, TokenType::String(_)) {
                        self.next_token();
                    }
                }
                _ => break,
            }
        }
        if self.at_named_function() {
            self.next_token();
        }
        abort
    }

    fn parse_trait_members(
        &mut self,
        allow_public: bool,
        mut parse_item: impl FnMut(&mut Self) -> PResult<()>,
    ) -> PResult<()> {
        self.next_token();
        while !matches!(
            self.cur_token.token_type,
            TokenType::RBrace | TokenType::Eof
        ) {
            let start = self.cur_token.clone();
            let peek = self.peek_token.clone();
            let mut tail = self.lookahead_after_peek();
            if let Err(abort) = parse_item(self) {
                self.record(abort);
                let mut depth = MemberDepth::default();
                if self.cur_token.span == start.span {
                    depth.advance(&start.token_type);
                    self.next_token();
                } else {
                    // 失敗した関数本体の閉じ括弧をtraitやimplの終わりと取り違えない
                    for token in [start, peek]
                        .into_iter()
                        .chain(std::iter::from_fn(|| Some(tail.next_token())))
                        .take_while(|token| token.span.start < self.cur_token.span.start)
                    {
                        depth.advance(&token.token_type);
                    }
                }
                self.skip_trait_member(depth, allow_public);
            }
        }
        if !self.cur_token_is(&TokenType::RBrace) {
            return Err(ParseAbort::Unreported(Diagnostic::new(
                "expected `}` to close the trait or impl",
                self.cur_token.span,
            )));
        }
        self.next_token();
        Ok(())
    }

    fn at_named_function(&self) -> bool {
        self.cur_token_is(&TokenType::Function)
            && self.peek_token_is(&TokenType::Ident(String::new()))
    }

    fn at_public_function(&self) -> bool {
        matches!(self.cur_token.token_type, TokenType::Ident(_))
            && self.cur_token.literal == "pub"
            && self.peek_token_is(&TokenType::Function)
    }

    fn skip_trait_member(&mut self, mut depth: MemberDepth, allow_public: bool) {
        while !self.cur_token_is(&TokenType::Eof) {
            let kind = &self.cur_token.token_type;
            if depth.braces == 0
                && (matches!(kind, TokenType::RBrace | TokenType::Hash)
                    || self.at_named_function()
                    || (allow_public && self.at_public_function()))
            {
                break;
            }
            let end = match kind {
                TokenType::RBrace => depth.braces == 1,
                TokenType::Semicolon => {
                    depth.braces == 0 && depth.parens == 0 && depth.brackets == 0
                }
                _ => false,
            };
            depth.advance(kind);
            self.next_token();
            if end {
                break;
            }
        }
    }

    pub(super) fn check_self_value_path(&mut self, name: &Identifier, module: Option<&Identifier>) {
        if name.value == "Self" && module.is_none() && (self.in_trait || self.self_type.is_some()) {
            self.diagnostics.push(Diagnostic::new(
                "`Self` can only be used as a type here",
                name.token.span,
            ));
        }
    }
}

#[derive(Default)]
struct MemberDepth {
    braces: usize,
    parens: usize,
    brackets: usize,
}

impl MemberDepth {
    fn advance(&mut self, kind: &TokenType) {
        match kind {
            TokenType::LBrace => self.braces += 1,
            TokenType::RBrace => self.braces = self.braces.saturating_sub(1),
            TokenType::LParen => self.parens += 1,
            TokenType::RParen => self.parens = self.parens.saturating_sub(1),
            TokenType::LBracket => self.brackets += 1,
            TokenType::RBracket => self.brackets = self.brackets.saturating_sub(1),
            _ => {}
        }
    }
}
