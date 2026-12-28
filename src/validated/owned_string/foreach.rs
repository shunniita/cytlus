use super::*;
use crate::ast::{ForEachBinding, ForEachSource, Statement};
use crate::types::{ArrayType, ForEachSourcePlan};

impl ValidatedProgram<'_> {
    /// 所有値を走査するループと、記録した計画が1対1に対応することを確かめます。
    pub(in crate::validated) fn check_owned_foreach(&self) {
        let string = self.owned_string_type().map(ResolvedType::Struct);
        let is_array = |ty: &ResolvedType| {
            matches!(ty, ResolvedType::Struct(id)
                if self.array_type(*id).is_some_and(|(kind, _)| kind == ArrayType::Array))
        };
        let is_owned = |ty: &ResolvedType| string.as_ref() == Some(ty) || is_array(ty);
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
                let mut candidates = types.iter().chain(&sources);
                let Some(&owned) = candidates.find(|ty| is_owned(ty)) else {
                    continue;
                };
                assert!(
                    !types.is_empty() && types.iter().all(|ty| *ty == owned),
                    "internal error: inconsistent owned for-each base type"
                );
                assert_eq!(
                    sources,
                    [owned],
                    "internal error: inconsistent owned for-each source"
                );
                let ForEachBinding::Identifier(binding) = binding else {
                    panic!("owned string for-each requires an identifier");
                };
                let plan = model
                    .foreach_plan_at(token.span)
                    .expect("owned string for-each plan");
                let element = if is_array(owned) {
                    assert!(
                        matches!(&plan.source, ForEachSourcePlan::Buffer { ty, .. } if ty == owned),
                        "owned array for-each plan"
                    );
                    self.semantic.buffer_element(owned)
                } else {
                    assert!(
                        matches!(plan.source, ForEachSourcePlan::Text { .. }),
                        "owned string for-each text plan"
                    );
                    Some(ResolvedType::Char)
                };
                assert_eq!(plan.binding.operand, binding.token.span);
                assert_eq!(Some(&plan.binding.ty), element.as_ref());
            }
        }
    }
}
