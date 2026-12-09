use super::Parser;
use crate::ast::{Identifier, ImplId};
use crate::diagnostic::{Diagnostic, Span};
use crate::types::TypeSyntax;

#[derive(Default, Clone)]
pub(crate) struct AssociatedPathRecovery {
    pub(super) active_impl: Option<(ImplId, bool)>,
    pub(crate) impl_headers: Vec<ImplRecoveryHeader>,
    pub(crate) function_headers: Vec<FunctionRecoveryHeader>,
    pub(crate) self_calls: Vec<SelfCallRecovery>,
    pub(crate) self_trait_diagnostics: Vec<usize>,
}

#[derive(Clone)]
pub(crate) struct ImplRecoveryHeader {
    pub(crate) id: ImplId,
    pub(crate) type_impl: bool,
    pub(crate) target: TypeSyntax,
    #[cfg(test)]
    pub(crate) span: Span,
}

#[derive(Clone)]
pub(crate) struct FunctionRecoveryHeader {
    pub(crate) owner: ImplId,
    pub(crate) name: Identifier,
}

#[derive(Clone)]
pub(crate) struct SelfCallRecovery {
    pub(crate) owner: ImplId,
    pub(crate) diagnostic_index: usize,
    pub(crate) member: Identifier,
    pub(crate) close: Span,
}

impl AssociatedPathRecovery {
    fn header_is_clean(&self, diagnostics: &[Diagnostic], span: Span) -> bool {
        diagnostics.iter().enumerate().all(|(index, diagnostic)| {
            !(span.start..span.end).contains(&diagnostic.span.start)
                || self
                    .self_calls
                    .iter()
                    .any(|call| call.diagnostic_index == index)
        })
    }
}

impl Parser {
    pub(super) fn record_impl_header(
        &mut self,
        id: ImplId,
        type_impl: bool,
        target: &TypeSyntax,
        span: Span,
    ) {
        let recovery = &mut self.associated_path_recovery;
        if recovery.header_is_clean(
            &self.diagnostics,
            Span::new(span.start, self.cur_token.span.end),
        ) {
            recovery.impl_headers.push(ImplRecoveryHeader {
                id,
                type_impl,
                target: target.clone(),
                #[cfg(test)]
                span,
            });
            recovery.active_impl = Some((id, type_impl));
        }
    }

    pub(super) fn record_type_function_header(&mut self, token: Span, name: &Identifier) {
        let recovery = &mut self.associated_path_recovery;
        if let Some((owner, true)) = recovery.active_impl
            && recovery.header_is_clean(
                &self.diagnostics,
                Span::new(token.start, self.cur_token.span.end),
            )
        {
            recovery.function_headers.push(FunctionRecoveryHeader {
                owner,
                name: name.clone(),
            });
        }
    }

    pub(super) fn record_self_call(
        &mut self,
        diagnostic_index: Option<usize>,
        explicit_type_arguments: bool,
        member: &Identifier,
    ) {
        let recovery = &mut self.associated_path_recovery;
        if let Some(diagnostic_index) = diagnostic_index
            && let Some((owner, _)) = recovery.active_impl
        {
            if explicit_type_arguments {
                recovery.self_trait_diagnostics.push(diagnostic_index);
                return;
            }
            recovery.self_calls.push(SelfCallRecovery {
                owner,
                diagnostic_index,
                member: member.clone(),
                close: self.cur_token.span,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Program;
    use crate::lexer::Lexer;

    fn parse(source: &str) -> (Program, Vec<Diagnostic>, AssociatedPathRecovery) {
        let mut parser = Parser::new(Lexer::new(source.into()));
        let program = parser.parse_program();
        (program, parser.diagnostics, parser.associated_path_recovery)
    }

    fn spelling(source: &str, span: Span) -> &str {
        &source[span.start..span.end]
    }

    #[test]
    fn completed_headers_and_self_calls_survive_a_discarded_body() {
        let source = "struct P {} impl P { fn f(p: Self) { Self::f(p?)?; let = ; } }";
        let (program, diagnostics, recovery) = parse(source);
        assert!(program.functions.is_empty());
        let [header] = recovery.impl_headers.as_slice() else {
            panic!("expected one impl header");
        };
        assert_eq!(header.id, ImplId(0));
        assert!(header.type_impl);
        assert_eq!(spelling(source, header.span), "impl P");
        assert_eq!(spelling(source, header.target.span()), "P");
        let [function] = recovery.function_headers.as_slice() else {
            panic!("expected one function header");
        };
        assert_eq!(function.owner, header.id);
        assert_eq!(function.name.value, "f");
        assert_eq!(spelling(source, function.name.token.span), "f");
        let [call] = recovery.self_calls.as_slice() else {
            panic!("expected one closed call");
        };
        assert_eq!(call.owner, header.id);
        assert_eq!(call.member.value, "f");
        assert_eq!(call.close.start, source.find(")?;").unwrap());
        let [contextual, independent] = diagnostics.as_slice() else {
            panic!("{diagnostics:?}");
        };
        assert_eq!(call.diagnostic_index, 0);
        assert_eq!(contextual.message, "`Self` can only be used as a type here");
        assert_eq!(contextual.span.start, source.find("Self::").unwrap());
        assert_eq!(spelling(source, contextual.span), "Self");
        assert_eq!(
            independent.message,
            "expected a variable name after `let`, found `=`"
        );
        assert_eq!(spelling(source, independent.span), "=");
    }

    #[test]
    fn incomplete_or_non_call_self_paths_stay_out_of_recovery() {
        for body in [
            "Self::f;",
            "Self::f(,);",
            "Self::<i32>::f(p);",
            "Self {};",
            "let v = match (0) { Self::V() => 1, _ => 0 };",
        ] {
            let source = format!("struct P {{}} impl P {{ fn f(p: Self) {{ {body} }} }}");
            let (_, diagnostics, recovery) = parse(&source);
            assert!(recovery.self_calls.is_empty(), "{source}");
            assert!(
                diagnostics.iter().any(
                    |diagnostic| diagnostic.message == "`Self` can only be used as a type here"
                ),
                "{source}: {diagnostics:?}"
            );
        }
        let (_, diagnostics, recovery) =
            parse("import model; struct P {} impl P { fn f(p: Self) { model.Self::f(p); } }");
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert!(recovery.self_calls.is_empty());
    }

    #[test]
    fn array_length_self_call_retains_a_valid_header_but_not_a_broken_one() {
        let source = "struct P {} impl P {
            fn broken(p: [i32; Self::f()]) -> @ {}
            pub fn kept(p: Self, a: [i32; Self::f()]) {}
        }";
        let (program, diagnostics, recovery) = parse(source);
        assert_eq!(recovery.impl_headers.len(), 1);
        assert_eq!(program.functions.len(), 1);
        let [function] = recovery.function_headers.as_slice() else {
            panic!("expected just the complete function header");
        };
        assert_eq!(function.name, program.functions[0].name);
        assert_eq!(function.name.value, "kept");
        assert_eq!(recovery.self_calls.len(), 2);
        for call in recovery.self_calls {
            let diagnostic = &diagnostics[call.diagnostic_index];
            assert_eq!(diagnostic.message, "`Self` can only be used as a type here");
            assert_eq!(spelling(source, diagnostic.span), "Self");
        }
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| spelling(source, diagnostic.span) == "@")
        );
    }

    #[test]
    fn trait_impl_records_the_target_and_self_call_without_a_type_function() {
        let source = "impl model.Mark for model.P { fn run(p: Self) { Self::f(p); } }";
        let (_, diagnostics, recovery) = parse(source);
        let [header] = recovery.impl_headers.as_slice() else {
            panic!("{diagnostics:?}");
        };
        assert!(!header.type_impl);
        assert_eq!(spelling(source, header.target.span()), "model.P");
        assert!(recovery.function_headers.is_empty());
        assert_eq!(recovery.self_calls[0].owner, header.id);
    }
}
