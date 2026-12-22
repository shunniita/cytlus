use super::*;
use crate::ast::TextSource;

impl Parser {
    pub(super) fn parse_borrow_text(&mut self) -> PResult<Statement> {
        let token = self.cur_token.clone();
        self.next_token();
        self.expect_peek(
            TokenType::Ident(String::new()),
            "a borrowed string name after `if let`",
        )?;
        let name = self.current_identifier();
        self.expect_peek(TokenType::Assign, "`=` after the borrowed string name")?;
        self.next_token();
        let expression = self.parse_condition()?;
        let source = text_source(expression)?;
        self.expect_peek(TokenType::LBrace, "`{` after the borrowed string input")?;
        let success = self.parse_block()?;
        self.expect_peek(
            TokenType::Else,
            "`else` after the borrowed string success block",
        )?;
        let failure_name = if self.peek_token_is(&TokenType::Ident(String::new())) {
            self.next_token();
            if matches!(source, TextSource::Utf8 { .. }) {
                return Err(ParseAbort::Unreported(Diagnostic::new(
                    "UTF-8 validation does not accept a failure name",
                    self.cur_token.span,
                )));
            }
            Some(self.current_identifier())
        } else {
            None
        };
        self.expect_peek(TokenType::LBrace, "`{` after the borrowed string `else`")?;
        let failure = self.parse_block()?;
        self.next_token();
        Ok(Statement::BorrowText {
            token,
            name,
            source,
            success,
            failure_name,
            failure,
        })
    }
}

fn text_source(expression: Expression) -> PResult<TextSource> {
    let span = expression.span();
    match expression {
        Expression::SliceAccess {
            array: place,
            start,
            end,
            ..
        } => Ok(TextSource::Substring { place, start, end }),
        Expression::Constructor {
            type_name:
                TypeSyntax::Named {
                    name,
                    module: None,
                    arguments: types,
                    ..
                },
            variant,
            mut arguments,
            ..
        } if name == "strview"
            && types.is_empty()
            && variant.value == "from_utf8"
            && arguments.len() == 1 =>
        {
            Ok(TextSource::Utf8 {
                argument: Box::new(arguments.remove(0)),
            })
        }
        _ => Err(ParseAbort::Unreported(Diagnostic::new(
            "expected a substring range or `strview::from_utf8` input after `if let`",
            span,
        ))),
    }
}
