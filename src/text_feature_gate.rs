use std::collections::{HashSet, VecDeque};

use crate::{
    diagnostic::{Diagnostic, Span},
    lexer::Lexer,
    source_map::SourceMap,
    token::{Token, TokenType},
};

pub(crate) const MESSAGE: &str = "borrowed string features are not yet available";

fn gated_span(
    tokens: &VecDeque<Token>,
    previous: Option<&TokenType>,
    value_if_let_sites: &HashSet<Span>,
) -> Option<Span> {
    let token = tokens.front()?;
    let next = tokens.get(1).map(|t| &t.token_type);
    match &token.token_type {
        TokenType::If
            if next == Some(&TokenType::Let) && !value_if_let_sites.contains(&token.span) =>
        {
            Some(Span::new(token.span.start, tokens[1].span.end))
        }
        TokenType::Ident(name)
            if name == "strview"
                && previous != Some(&TokenType::Dot)
                && next != Some(&TokenType::Colon) =>
        {
            Some(token.span)
        }
        TokenType::Ident(name)
            if name == "std"
                && previous != Some(&TokenType::Dot)
                && next == Some(&TokenType::Dot)
                && tokens.get(2).is_some_and(
                    |t| matches!(&t.token_type, TokenType::Ident(name) if name == "SubstrError"),
                ) =>
        {
            Some(Span::new(token.span.start, tokens[2].span.end))
        }
        _ => None,
    }
}

pub(crate) fn diagnostics(
    sources: &SourceMap,
    value_if_let_sites: &HashSet<Span>,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for file in sources.files() {
        if !["if", "strview", "SubstrError"]
            .iter()
            .any(|name| file.source.contains(name))
        {
            continue;
        }
        let mut lexer = Lexer::with_base(file.source.clone(), file.base);
        let mut tokens = VecDeque::new();
        let mut previous = None;
        loop {
            while tokens.len() < 3 {
                tokens.push_back(lexer.next_token());
            }
            if tokens[0].token_type == TokenType::Eof {
                break;
            }
            if let Some(span) = gated_span(&tokens, previous.as_ref(), value_if_let_sites) {
                diagnostics.push(Diagnostic::new(MESSAGE, span));
            }
            previous = tokens.pop_front().map(|token| token.token_type);
        }
    }
    diagnostics
}
