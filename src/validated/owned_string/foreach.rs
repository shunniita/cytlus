use super::*;
use crate::ast::{ForEachBinding, ForEachSource, Statement};
use crate::types::ForEachSourcePlan;

impl ValidatedProgram<'_> {
    pub(super) fn check_string_foreach(&self) {
        let Some(owned) = self.owned_string_type().map(ResolvedType::Struct) else {
            return;
        };
        for (body, facts) in self.semantic.concrete_bodies() {
            let model = self
                .body_semantics(body)
                .expect("concrete body has semantics");
            for statement in crate::semantic::body_foreach_loops(self.body_ast(body).1) {
                let Statement::ForEach {
                    token,
                    binding,
                    source,
                    ..
                } = statement
                else {
                    unreachable!()
                };
                let ForEachSource::Array { expression } = source.as_ref() else {
                    continue;
                };
                let types: Vec<_> = facts
                    .expression_types
                    .iter()
                    .filter(|(site, _)| *site == expression.span())
                    .map(|(_, ty)| ty)
                    .collect();
                let sources: Vec<_> = model
                    .foreach_sources()
                    .iter()
                    .filter(|(site, _)| *site == token.span)
                    .map(|(_, ty)| ty)
                    .collect();
                if !types.contains(&&owned) && !sources.contains(&&owned) {
                    continue;
                }
                assert!(
                    !types.is_empty() && types.iter().all(|ty| **ty == owned),
                    "internal error: inconsistent owned string for-each base type"
                );
                assert_eq!(
                    sources,
                    [&owned],
                    "internal error: inconsistent owned string for-each source"
                );
                let ForEachBinding::Identifier(binding) = binding else {
                    panic!("owned string for-each requires an identifier");
                };
                let plan = model
                    .foreach_plan_at(token.span)
                    .expect("owned string for-each plan");
                assert!(
                    matches!(plan.source, ForEachSourcePlan::Text { .. }),
                    "owned string for-each text plan"
                );
                assert_eq!(plan.binding.operand, binding.token.span);
                assert_eq!(plan.binding.ty, ResolvedType::Char);
            }
        }
    }
}
