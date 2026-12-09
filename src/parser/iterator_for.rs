use std::collections::HashMap;

use super::*;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Replay {
    #[default]
    Unexamined,
    Keep,
    Legacy,
    RejectStep,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub(crate) offset: usize,
    pub(crate) kind: CandidateKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CandidateKind {
    Pattern(Option<Span>),
    Underscore,
}

#[derive(Clone, Default)]
pub(super) struct Options {
    base: usize,
    replay: HashMap<usize, Replay>,
    candidates: Vec<Candidate>,
}

impl Parser {
    pub(crate) fn parse_with_iterator_replay(
        &mut self,
        base: usize,
        replay: Option<&HashMap<usize, Replay>>,
    ) -> (Program, Vec<Candidate>) {
        self.iterator_for = Some(Options {
            base,
            replay: replay.cloned().unwrap_or_default(),
            candidates: Vec::new(),
        });
        let program = self.parse_program();
        (program, self.iterator_for.take().unwrap().candidates)
    }

    pub(super) fn replay_for_each_binding(
        &mut self,
        token: &Token,
        binding: Identifier,
        source: &ForEachSource,
    ) -> ForEachBinding {
        if binding.value == "_"
            && matches!(source, ForEachSource::Array { .. })
            && let Some(options) = &mut self.iterator_for
        {
            let offset = token.span.start - options.base;
            if options.replay.get(&offset) == Some(&Replay::Keep) {
                return ForEachBinding::Pattern(Box::new(Pattern::Wildcard(binding.token.span)));
            }
            options.candidates.push(Candidate {
                offset,
                kind: CandidateKind::Underscore,
            });
        }
        ForEachBinding::Identifier(binding)
    }

    pub(super) fn parse_iterator_candidate(&mut self) -> Option<PResult<Statement>> {
        let options = self.iterator_for.as_ref().unwrap();
        let offset = self.cur_token.span.start - options.base;
        let replay = options.replay.get(&offset).copied().unwrap_or_default();
        if replay == Replay::Legacy {
            return None;
        }

        // 範囲と分かった場合に字句診断や Self の回復記録ごと旧分岐へ戻すため、ヘッダを複製上で読む
        let token = self.cur_token.clone();
        let mut probe = self.clone();
        probe.next_token();
        let pattern = probe.parse_match_pattern().ok()?;
        if matches!(pattern, Pattern::Binding(_) | Pattern::Wildcard(_))
            || !matches!(&probe.peek_token.token_type, TokenType::Ident(name) if name == "in")
        {
            return None;
        }
        let candidates = &mut probe.iterator_for.as_mut().unwrap().candidates;
        let index = candidates.len();
        candidates.push(Candidate {
            offset,
            kind: CandidateKind::Pattern(None),
        });
        probe.next_token();
        probe.next_token();
        let expression = probe.parse_condition();
        if expression.is_ok()
            && matches!(
                probe.peek_token.token_type,
                TokenType::DotDot | TokenType::DotDotEq
            )
        {
            return None;
        }
        *self = probe;
        Some(expression.and_then(|expression| {
            self.finish_iterator_candidate(token, pattern, expression, index, replay)
        }))
    }

    fn finish_iterator_candidate(
        &mut self,
        token: Token,
        pattern: Pattern,
        expression: Expression,
        index: usize,
        replay: Replay,
    ) -> PResult<Statement> {
        if self.peek_for_each_step() {
            self.iterator_for.as_mut().unwrap().candidates[index].kind =
                CandidateKind::Pattern(Some(self.peek_token.span));
            let error = (replay == Replay::RejectStep).then(|| self.non_range_step_error());
            self.skip_iterator_step();
            if let Some(error) = error {
                return Err(error);
            }
        }
        self.finish_for_each(
            token,
            ForEachBinding::Pattern(Box::new(pattern)),
            ForEachSource::Array { expression },
        )
    }

    fn skip_iterator_step(&mut self) {
        self.next_token();
        let mut probe = self.clone();
        probe.next_token();
        if probe.parse_condition().is_ok() && probe.peek_token_is(&TokenType::LBrace) {
            // step の式は構文回復のためだけに読み、型やパスの走査には渡さない
            self.l = probe.l;
            self.cur_token = probe.cur_token;
            self.peek_token = probe.peek_token;
            self.pending_token = probe.pending_token;
            self.peek_question_diagnostic = None;
            self.tokens_read = probe.tokens_read;
            return;
        }
        while !matches!(
            self.peek_token.token_type,
            TokenType::LBrace | TokenType::RBrace | TokenType::Eof | TokenType::Semicolon
        ) && !(self.peek_token_is(&TokenType::Function)
            && self.lookahead_after_peek().next_token().token_type != TokenType::LParen)
        {
            self.next_token();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(source: &str, base: usize, replay: HashMap<usize, Replay>) -> (Program, Parser) {
        let mut parser = Parser::new(Lexer::with_base(source.to_owned(), base));
        parser.iterator_for = Some(Options {
            base,
            replay,
            ..Options::default()
        });
        (parser.parse_program(), parser)
    }

    #[test]
    fn provisional_patterns_keep_source_and_local_candidate_keys() {
        let source = "fn ok() { for /* pat */ (a, E::Pair(b)) /* sep */ in make::<i32>()? {} }";
        let start = source.find("for").unwrap();
        for base in [0, 100] {
            let (program, parser) = parse(source, base, HashMap::new());
            assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
            let options = parser.iterator_for.unwrap();
            assert_eq!(
                options.candidates,
                [Candidate {
                    offset: start,
                    kind: CandidateKind::Pattern(None)
                }]
            );
            let Statement::ForEach {
                header,
                binding: ForEachBinding::Pattern(pattern),
                source: iteration,
                ..
            } = &program.functions[0].body.statements[0]
            else {
                panic!("expected a provisional iterator");
            };
            assert_eq!(
                &source[header.start - base..header.end - base],
                "for /* pat */ (a, E::Pair(b)) /* sep */ in make::<i32>()?"
            );
            assert!(matches!(pattern.as_ref(), Pattern::Tuple { elements, .. }
                if matches!(&elements[1], Pattern::Variant { variant, .. } if variant.value == "Pair")));
            assert!(matches!(
                iteration.as_ref(),
                ForEachSource::Array {
                    expression: Expression::Propagate { .. }
                }
            ));
        }
    }

    #[test]
    fn candidate_survives_recovery_and_can_be_replayed_as_legacy() {
        let source = "fn bad() { for (a, b) in cursor { return +; } } fn kept() {}";
        let offset = source.find("for").unwrap();
        let (program, provisional) = parse(source, 0, HashMap::new());
        assert_eq!(program.functions.len(), 1);
        assert_eq!(program.functions[0].name.value, "kept");
        assert_eq!(
            provisional.iterator_for.unwrap().candidates,
            [Candidate {
                offset,
                kind: CandidateKind::Pattern(None),
            }]
        );
        let (replayed, parser) = parse(source, 0, HashMap::from([(offset, Replay::Legacy)]));
        let mut legacy = Parser::new(Lexer::new(source.to_owned()));
        assert_eq!(replayed, legacy.parse_program());
        assert_eq!(parser.diagnostics, legacy.diagnostics);
        assert_eq!(parser.diagnostics.len(), 1);
        let comma = source.find(',').unwrap();
        assert_eq!(parser.diagnostics[0].span, Span::new(comma, comma + 1));
        assert!(parser.iterator_for.unwrap().candidates.is_empty());
    }

    #[test]
    fn non_range_step_is_deferred_only_for_a_provisional_pattern() {
        for tail in ["missing()", ""] {
            let source = format!(
                "fn f() {{ for (a, b) in cursor step {tail} {{ kept(); }} }} fn after() {{}}"
            );
            let offset = source.find("for").unwrap();
            let step = source.find("step").unwrap();
            let step = Span::new(step, step + 4);
            let (program, parser) = parse(&source, 0, HashMap::new());
            assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
            assert_eq!(
                parser.iterator_for.unwrap().candidates,
                [Candidate {
                    offset,
                    kind: CandidateKind::Pattern(Some(step))
                }]
            );
            let Statement::ForEach {
                source: iteration,
                body,
                ..
            } = &program.functions[0].body.statements[0]
            else {
                panic!("expected provisional for-each");
            };
            assert!(
                matches!(iteration.as_ref(), ForEachSource::Array { expression: Expression::Identifier(name) } if name.value == "cursor")
            );
            assert_eq!(body.statements.len(), 1);
            let (program, parser) =
                parse(&source, 0, HashMap::from([(offset, Replay::RejectStep)]));
            assert_eq!(program.functions.len(), 1);
            assert_eq!(program.functions[0].name.value, "after");
            assert_eq!(
                parser.diagnostics,
                [Diagnostic::new(
                    "`step` is only allowed after an integer range",
                    step
                )]
            );
        }

        let source = "fn f() { for item in cursor step missing() {} } fn after() {}";
        let (program, parser) = parse(source, 0, HashMap::new());
        assert_eq!(program.functions.len(), 1);
        assert_eq!(program.functions[0].name.value, "after");
        let step = source.find("step").unwrap();
        assert_eq!(
            parser.diagnostics,
            [Diagnostic::new(
                "`step` is only allowed after an integer range",
                Span::new(step, step + 4)
            )]
        );
        assert!(parser.iterator_for.unwrap().candidates.is_empty());
    }

    #[test]
    fn failed_lookahead_keeps_legacy_diagnostics_and_ast() {
        for header in [
            "(a, b) in 0..1",
            "(a, b) in 0..=1",
            "(a, b) other source",
            "((a, b);;)",
            "(call(@);;)",
            "(let mut n = 0; n < 2; n = n + 1)",
            "_ in 0..1",
        ] {
            let source = format!("fn f() {{ for {header} {{}} }} fn kept() {{}}");
            let mut legacy = Parser::new(Lexer::new(source.clone()));
            let (program, parser) = parse(&source, 0, HashMap::new());
            assert_eq!(program, legacy.parse_program(), "{header}");
            assert_eq!(parser.diagnostics, legacy.diagnostics, "{header}");
            assert!(parser.iterator_for.unwrap().candidates.is_empty());
            if header.starts_with("(a, b) in 0..") {
                let comma = source.find(',').unwrap();
                assert_eq!(parser.diagnostics[0].span, Span::new(comma, comma + 1));
            }
        }
    }

    #[test]
    fn unexamined_underscore_keeps_the_legacy_ast() {
        let source = "fn f() { for /* a */ _ /* b */ in array {} }";
        let (program, parser) = parse(source, 0, HashMap::new());
        let mut legacy = Parser::new(Lexer::new(source.to_owned()));
        assert_eq!(program, legacy.parse_program());
        assert_eq!(parser.diagnostics, legacy.diagnostics);
        assert_eq!(
            parser.iterator_for.unwrap().candidates,
            [Candidate {
                offset: source.find("for").unwrap(),
                kind: CandidateKind::Underscore,
            }]
        );
    }
}
