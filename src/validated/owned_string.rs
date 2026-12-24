use super::*;
use crate::ast::Expression;
use crate::types::{BodyOwner, StringAccess};
impl ValidatedProgram<'_> {
    pub(crate) fn owned_string_type(&self) -> Option<StructId> {
        self.semantic.owned_string_binding().map(|(_, ty)| ty)
    }
    pub(crate) fn string_access(&self, body: BodyId, site: Span) -> Option<StringAccess> {
        self.body_analysis(body)?
            .string_accesses
            .iter()
            .find_map(|&(span, access)| (span == site).then_some(access))
    }
    /// AST と本体ごとの型から独立に必要な計画を復元し、記録を生成前に照合します。
    pub(crate) fn check_string_plans(&self) {
        if self.owned_string_type().is_none() {
            assert!(
                self.semantic
                    .concrete_bodies()
                    .all(|(_, facts)| facts.string_accesses.is_empty()),
                "internal error: owned string access plan has no bundled type"
            );
            return;
        }
        let mut planned = HashMap::new();
        let mut recorded = HashMap::new();
        for (body, facts) in self.semantic.concrete_bodies() {
            for &(site, access) in &facts.string_accesses {
                assert!(
                    recorded.insert((body, site), access).is_none(),
                    "internal error: duplicate owned string access plan"
                );
            }
            for expression in crate::semantic::body_expressions(self.body_ast(body).1) {
                if let Some(access) = self.planned_string_access(body, facts, expression) {
                    assert!(
                        planned.insert((body, expression.span()), access).is_none(),
                        "internal error: duplicate owned string access expression"
                    );
                }
            }
        }
        assert_eq!(
            recorded, planned,
            "internal error: inconsistent owned string access plans"
        );
    }
    fn planned_string_access(
        &self,
        body: BodyId,
        facts: &crate::types::BodyAnalysis,
        expression: &Expression,
    ) -> Option<StringAccess> {
        let (module, ty) = self.semantic.owned_string_binding()?;
        let BodyOwner::Concrete(owner) = body.owner() else {
            unreachable!("only concrete bodies are validated");
        };
        let FunctionDeclaration::Defined(function) = self.function(owner) else {
            return None;
        };
        if function.module == module {
            return None;
        }
        let Expression::MemberAccess { object, member, .. } = expression else {
            return None;
        };
        let access = match member.value.as_str() {
            "len" => StringAccess::Length,
            "capacity" => StringAccess::Capacity,
            _ => return None,
        };
        if !facts
            .expression_types
            .iter()
            .any(|(span, found)| *span == object.span() && *found == ResolvedType::Struct(ty))
        {
            return None;
        }
        assert!(
            facts
                .expression_types
                .iter()
                .filter(|(span, _)| *span == object.span())
                .all(|(_, found)| *found == ResolvedType::Struct(ty)),
            "internal error: inconsistent owned string base type"
        );
        let result = ResolvedType::Int {
            width: crate::types::IntWidth::W64,
            signed: true,
        };
        let types: Vec<_> = facts
            .expression_types
            .iter()
            .filter(|(span, _)| *span == expression.span())
            .collect();
        assert!(
            !types.is_empty() && types.iter().all(|(_, found)| *found == result),
            "internal error: inconsistent owned string result type"
        );
        Some(access)
    }
}
