use super::MoveCheck;
use crate::ast::{BlockStatement, Expression, Statement};
use crate::diagnostic::SemanticDiagnostic as Diagnostic;
use crate::semantic::bodies::BodyTable;
use crate::semantic::evaluation::{BodyNode, walk_body};
use crate::types::{BodyId, BodyOwner};

pub(super) fn record(moves: &mut MoveCheck, body: &BlockStatement) {
    #[cfg(test)]
    if tests::OMIT_COMPLETION.get() {
        return;
    }
    moves.completed_bodies.insert(body.token.span);
}

pub(in crate::semantic) fn check(
    body: &BlockStatement,
    owner: BodyOwner,
    moves: &MoveCheck,
    bodies: &BodyTable,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if !diagnostics.is_empty() {
        return;
    }
    collect(body, owner, moves, bodies, diagnostics);
}

fn collect(
    body: &BlockStatement,
    owner: BodyOwner,
    moves: &MoveCheck,
    bodies: &BodyTable,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut borrow = None;
    walk_body(body, &mut |node| match node {
        BodyNode::Statement(Statement::BorrowText { token, .. }) => {
            borrow.get_or_insert(token.span);
        }
        BodyNode::Expression(expression @ Expression::FunctionLiteral { body, .. }) => {
            let id = BodyId::Literal {
                owner,
                site: expression.span(),
            };
            let empty = MoveCheck::default();
            let moves = bodies
                .typed_literals
                .get(&id)
                .map_or(&empty, |typed| &typed.moves);
            collect(body, owner, moves, bodies, diagnostics);
        }
        _ => {}
    });
    if let Some(span) = borrow
        && !moves.completed_bodies.contains(&body.token.span)
    {
        diagnostics.push(Diagnostic::new(
            "internal error: borrow text move analysis did not complete",
            span,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::FunctionId;

    thread_local! {
        pub(super) static OMIT_COMPLETION: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    fn assert_entry_rejects_incomplete(source: &str, generic_path: bool) {
        let mut files = crate::modules::InMemoryModuleSource::new();
        files.add_file("main.cyt", source);
        let (loaded, _, _) = crate::modules::load_with_recovery("main.cyt", &files).unwrap();
        let program = &loaded.program;
        assert_eq!(
            crate::validated::requires_function_instances(program),
            generic_path
        );
        let analyze = || crate::validated::analyze_program(program, None, None).err();
        assert_eq!(analyze(), None);
        OMIT_COMPLETION.set(true);
        let errors = analyze();
        OMIT_COMPLETION.set(false);
        let expected = source
            .match_indices("if let")
            .map(|(start, _)| {
                crate::diagnostic::Diagnostic::new(
                    "internal error: borrow text move analysis did not complete",
                    crate::diagnostic::Span::new(start, start + 2),
                )
            })
            .collect();
        assert_eq!(errors, Some(expected));
    }

    #[test]
    fn completion_entry_reports_both_incomplete_functions_in_order() {
        let source = "fn f(s: str) { if let t = s[0..1] {} else {} } fn g(s: str) { if let u = s[0..1] {} else {} }";
        assert_entry_rejects_incomplete(source, false);
        assert_entry_rejects_incomplete(&format!("{source} fn unused<T>(x: T) {{}}"), true);
    }

    #[test]
    fn completion_entry_ordinary_function() {
        assert_entry_rejects_incomplete("fn f(s: str) { if let t = s[0..1] {} else {} }", false);
    }

    #[test]
    fn completion_entry_ordinary_function_on_instance_path() {
        assert_entry_rejects_incomplete(
            "fn g<T>(x: T) {} fn f(s: str) { if let t = s[0..1] {} else {} }",
            true,
        );
    }

    #[test]
    fn completion_entry_generic_instance() {
        assert_entry_rejects_incomplete(
            "fn f<T>(s: str, x: T) { if let t = s[0..1] {} else {} } fn main() { f(\"a\", 1); }",
            true,
        );
    }

    #[test]
    fn completion_entry_literal() {
        assert_entry_rejects_incomplete(
            "fn f() { let cb = fn(s: str) -> Unit { if let t = s[0..1] {} else {} }; cb(\"a\"); }",
            false,
        );
    }

    fn instances(source: &str) -> (crate::ast::Program, crate::semantic::FunctionInstances) {
        let mut files = crate::modules::InMemoryModuleSource::new();
        files.add_file("main.cyt", source);
        let (loaded, _, _) = crate::modules::load_with_recovery("main.cyt", &files).unwrap();
        let instances =
            crate::semantic::analyze_function_instances(&loaded.program, None, None).unwrap();
        (loaded.program, instances)
    }

    fn expected(source: &str) -> Diagnostic {
        let start = source.find("if let").unwrap();
        Diagnostic::new(
            "internal error: borrow text move analysis did not complete",
            crate::diagnostic::Span::new(start, start + 2),
        )
    }

    #[test]
    fn ordinary_missing_completion_is_rejected_and_existing_errors_are_preserved() {
        let source = "fn f(s: str) { if let t = s[0..1] {} else {} }";
        let (program, instances) = instances(source);
        let body = &program.functions[0].body;
        let mut diagnostics = Vec::new();
        check(
            body,
            BodyOwner::Concrete(FunctionId(0)),
            &MoveCheck::default(),
            &instances.semantic.body_analyses,
            &mut diagnostics,
        );
        assert_eq!(diagnostics, vec![expected(source)]);
        let original = Diagnostic::new("existing type error", body.token.span);
        let mut diagnostics = vec![original.clone()];
        check(
            body,
            BodyOwner::Concrete(FunctionId(0)),
            &MoveCheck::default(),
            &instances.semantic.body_analyses,
            &mut diagnostics,
        );
        assert_eq!(diagnostics, vec![original]);
    }

    #[test]
    fn generic_instances_with_same_spans_have_independent_completion() {
        let source = "fn f<T>(s: str, x: T) { if let t = s[0..1] {} else {} } fn main() { f(\"a\", 1); f(\"b\", true); }";
        let (program, mut instances) = instances(source);
        let ids: Vec<_> = instances
            .bodies
            .keys()
            .copied()
            .filter(|id| id.0 >= 2)
            .collect();
        assert_eq!(ids.len(), 2);
        instances
            .bodies
            .get_mut(&ids[1])
            .unwrap()
            .moves
            .completed_bodies
            .clear();
        let mut diagnostics = Vec::new();
        for id in ids {
            check(
                &program.functions[0].body,
                BodyOwner::Concrete(id),
                &instances.bodies[&id].moves,
                &instances.semantic.body_analyses,
                &mut diagnostics,
            );
        }
        assert_eq!(diagnostics, vec![expected(source)]);
    }

    #[test]
    fn closures_in_distinct_instances_do_not_share_completion() {
        let source = "fn f<T>(x: T) { let cb = fn(s: str) -> Unit { if let t = s[0..1] {} else {} }; cb(\"a\"); } fn main() { f(1); f(true); }";
        let (program, mut instances) = instances(source);
        let mut ids: Vec<_> = instances
            .semantic
            .body_analyses
            .typed_literals
            .keys()
            .copied()
            .filter(|id| matches!(id.owner(), BodyOwner::Concrete(owner) if owner.0 >= 2))
            .collect();
        ids.sort_by_key(|id| match id.owner() {
            BodyOwner::Concrete(id) | BodyOwner::Declaration(id) => id,
        });
        assert_eq!(ids.len(), 2);
        instances
            .semantic
            .body_analyses
            .typed_literals
            .get_mut(&ids[1])
            .unwrap()
            .moves
            .completed_bodies
            .clear();
        let mut diagnostics = Vec::new();
        for id in ids {
            let BodyOwner::Concrete(owner) = id.owner() else {
                unreachable!()
            };
            check(
                &program.functions[0].body,
                id.owner(),
                &instances.bodies[&owner].moves,
                &instances.semantic.body_analyses,
                &mut diagnostics,
            );
        }
        assert_eq!(diagnostics, vec![expected(source)]);
    }
}
