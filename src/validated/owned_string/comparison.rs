use super::*;
use crate::types::StringComparison;

impl ValidatedProgram<'_> {
    pub(super) fn check_string_comparisons(&self) {
        let mut recorded = HashMap::new();
        for (body, facts) in self.semantic.concrete_bodies() {
            for &(site, kind) in &facts.string_comparisons {
                assert!(
                    recorded.insert((body, site), kind).is_none(),
                    "internal error: duplicate owned string comparison plan"
                );
            }
        }
        let Some(owned) = self.owned_string_type().map(ResolvedType::Struct) else {
            assert!(
                recorded.is_empty(),
                "internal error: owned string comparison has no bundled type"
            );
            return;
        };
        let mut planned = HashMap::new();
        for (body, facts) in self.semantic.concrete_bodies() {
            for expression in crate::semantic::body_expressions(self.body_ast(body).1) {
                let Expression::Infix {
                    left,
                    operator,
                    right,
                    ..
                } = expression
                else {
                    continue;
                };
                let kind = match operator.as_str() {
                    "==" | "!=" => StringComparison::Equality,
                    "<" | "<=" | ">" | ">=" => StringComparison::Ordering,
                    _ => continue,
                };
                let site = expression.span();
                let types = [left, right].map(|operand| {
                    facts
                        .expression_types
                        .iter()
                        .filter(|(span, _)| *span == operand.span())
                        .map(|(_, ty)| ty)
                        .collect::<Vec<_>>()
                });
                if !types.iter().flatten().any(|ty| **ty == owned)
                    && !recorded.contains_key(&(body, site))
                {
                    continue;
                }
                for found in &types {
                    assert!(
                        !found.is_empty()
                            && found.iter().all(|ty| *ty == found[0])
                            && (found[0] == &owned
                                || matches!(found[0], ResolvedType::Str | ResolvedType::StrView)),
                        "internal error: inconsistent owned string comparison operand type"
                    );
                }
                assert_eq!(
                    self.body_semantics(body)
                        .unwrap()
                        .string_comparison_operand_types(site),
                    Some([types[0][0], types[1][0]]),
                    "internal error: inconsistent typed string comparison operands"
                );
                let results: Vec<_> = facts
                    .expression_types
                    .iter()
                    .filter(|(span, _)| *span == site)
                    .collect();
                assert!(
                    !results.is_empty() && results.iter().all(|(_, ty)| *ty == ResolvedType::Bool),
                    "internal error: inconsistent owned string comparison result type"
                );
                let comparisons: Vec<_> = self
                    .body_semantics(body)
                    .unwrap()
                    .strings()
                    .comparison_sites()
                    .iter()
                    .filter(|(span, _)| *span == site)
                    .collect();
                assert!(
                    comparisons.len() == 1 && comparisons[0].1 == kind,
                    "internal error: inconsistent string comparison runtime plan"
                );
                assert!(
                    planned.insert((body, site), kind).is_none(),
                    "internal error: duplicate owned string comparison expression"
                );
            }
        }
        assert_eq!(
            recorded, planned,
            "internal error: inconsistent owned string comparison plans"
        );
    }
}
