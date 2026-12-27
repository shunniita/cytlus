use super::*;
use crate::types::{BodyId, BodyOwner, CallTarget, ClosureCreationPlan, FunctionId};

pub(super) fn creation_plan(
    parent: BodyId,
    site: Span,
    facts: &super::super::bodies::BodyTable,
) -> ClosureCreationPlan {
    let parent_facts = facts.get(parent).expect("planned parent has an identity");
    let child = parent_facts
        .children
        .iter()
        .find_map(|&(creation, child)| (creation == site).then_some(child))
        .expect("literal creation has a child body");
    let child_facts = facts.get(child).expect("planned child has an identity");
    assert_eq!(child_facts.parent, Some(parent));
    ClosureCreationPlan {
        parent,
        child,
        signature: child_facts
            .signature
            .clone()
            .expect("typed literal has a signature"),
        captures: child_facts.captures.clone(),
    }
}

pub(in crate::semantic) fn plan_bodies(
    functions: &[crate::ast::FunctionDef],
    external: std::ops::Range<usize>,
    owner: Option<FunctionId>,
    model: &mut super::super::SemanticModel,
    facts: &mut super::super::bodies::BodyTable,
) {
    let roots: Vec<_> = functions
        .iter()
        .map(|function| {
            let id = owner.unwrap_or_else(|| {
                FunctionId(
                    model
                        .signature_spans
                        .iter()
                        .position(|span| *span == function.name.token.span)
                        .expect("planned function has a signature"),
                )
            });
            (BodyId::Function(BodyOwner::Concrete(id)), &function.body)
        })
        .collect();
    model.extern_arguments =
        super::super::extern_buffers::ExternArgumentTable::for_body(model, &external);
    model.evaluation = plan_blocks(&roots, model, facts);
    register_iterator_calls(&model.evaluation, facts);
    let mut pending = roots;
    let mut models = std::collections::HashMap::new();
    while let Some((parent, block)) = pending.pop() {
        for expression in body_expressions(block) {
            if let Expression::FunctionLiteral { body, .. } = expression {
                let plan = creation_plan(parent, expression.span(), facts);
                let typed = &facts.typed_literals[&plan.child];
                let mut child_model = literal_model(model, typed, &plan.captures);
                child_model.extern_arguments =
                    super::super::extern_buffers::ExternArgumentTable::for_body(
                        &child_model,
                        &external,
                    );
                child_model.evaluation = plan_blocks(&[(plan.child, body)], &child_model, facts);
                register_iterator_calls(&child_model.evaluation, facts);
                assert!(
                    models.insert(plan.child, child_model).is_none(),
                    "duplicate planned body"
                );
                pending.push((plan.child, body));
            }
        }
    }
    model.literal_models = models;
}

fn register_iterator_calls(table: &EvaluationTable, facts: &mut super::super::bodies::BodyTable) {
    for plan in &table.iterator_foreach {
        let body = facts.get_mut(plan.body);
        body.calls.push((plan.site, CallTarget::Direct(plan.next)));
        for ty in [&plan.result.ty, &plan.payload] {
            if !body.used_types.contains(ty) {
                body.used_types.push(ty.clone());
            }
        }
    }
}

fn literal_model(
    parent: &super::super::SemanticModel,
    typed: &super::super::closure_typing::LiteralTyping,
    captures: &[crate::types::ClosureCapture],
) -> super::super::SemanticModel {
    let results = &typed.results;
    let mut declarations = typed.declarations.clone();
    for capture in captures {
        declarations.register(capture.from.declaration, capture.ty.clone());
    }
    super::super::SemanticModel {
        io: parent.io.clone(),
        alloc: parent.alloc.clone(),
        string: parent.string.clone(),
        array: parent.array.clone(),
        extern_layouts: parent.extern_layouts.clone(),
        extern_arguments: Default::default(),
        nullable_opaque_returns: parent.nullable_opaque_returns.clone(),
        opaque_tags: parent.opaque_tags.clone(),
        standard_results: Vec::new(),
        body_analyses: Default::default(),
        literal_models: Default::default(),
        declarations,
        references: typed.references.clone(),
        moves: typed.moves.clone(),
        literals: results.literals.clone(),
        casts: results.casts.clone(),
        arithmetic: results.arithmetic.clone(),
        array_assignments: results.array_assignments.clone(),
        array_literal_values: results.array_literal_values.clone(),
        call_results: results.call_results.clone(),
        call_functions: results.call_functions.clone(),
        struct_literals: results.struct_literals.clone(),
        constructors: results.constructors.clone(),
        matches: results.matches.clone(),
        strings: results.strings.clone(),
        bounds_sites: results.bounds_sites.clone(),
        foreach_sources: results.foreach_sources.clone(),
        iterator_headers: results.iterator_headers.clone(),
        evaluation_candidates: results.evaluation_candidates.clone(),
        evaluation: Default::default(),
        used_types: results.used_types.clone(),
        signatures: parent.signatures.clone(),
        signature_spans: parent.signature_spans.clone(),
        enums: parent.enums.clone(),
        structs: parent.structs.clone(),
        struct_origins: parent.struct_origins.clone(),
        enum_origins: parent.enum_origins.clone(),
        type_definitions: parent.type_definitions.clone(),
        merged_externs: parent.merged_externs.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creation_completeness_rejects_missing_duplicate_and_wrong_parent() {
        let source = "fn main() { let x = 3; let f = fn() -> i32 { return x; }; }";
        let mut parser = crate::parser::Parser::new(crate::lexer::Lexer::new(source.into()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty());
        let model = crate::semantic::analyze_for_compilation(&program, None).unwrap();
        let roots = [(
            BodyId::Function(BodyOwner::Concrete(FunctionId(0))),
            &program.functions[0].body,
        )];
        let valid = model.evaluation.clone();
        valid.validate_blocks(&roots, &model, &model.body_analyses);
        for changed in 0..3 {
            let mut table = valid.clone();
            match changed {
                0 => table.creations.clear(),
                1 => table.creations.push(table.creations[0].clone()),
                _ => {
                    table.creations[0].1.parent =
                        BodyId::Function(BodyOwner::Concrete(FunctionId(1)))
                }
            }
            assert!(
                std::panic::catch_unwind(|| table.validate_blocks(
                    &roots,
                    &model,
                    &model.body_analyses
                ))
                .is_err()
            );
        }
    }
}
