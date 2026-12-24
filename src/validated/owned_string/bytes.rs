use super::*;
use crate::types::{EvaluationTempKind, ReferenceAccess, ReferenceArgumentKind, SubsliceSource};

impl ValidatedProgram<'_> {
    pub(super) fn check_string_bytes(&self) {
        let mut recorded = HashMap::new();
        for ((body, site), reference) in self.body_uses(|model| model.owned_string_bytes()) {
            assert!(
                recorded.insert((body, site), reference.kind).is_none(),
                "internal error: duplicate owned string bytes plan"
            );
            assert_eq!(
                reference.access,
                ReferenceAccess::Shared,
                "internal error: inconsistent owned string bytes access"
            );
            assert_eq!(
                reference.ty,
                byte_slice(),
                "internal error: inconsistent owned string bytes type"
            );
        }
        let Some(owned) = self.owned_string_type().map(ResolvedType::Struct) else {
            assert!(
                recorded.is_empty(),
                "internal error: owned string bytes have no bundled type"
            );
            return;
        };
        let mut planned = HashMap::new();
        for (body, facts) in self.semantic.concrete_bodies() {
            for expression in crate::semantic::body_expressions(self.body_ast(body).1) {
                let Expression::ReferenceArgument { access, place, .. } = expression else {
                    continue;
                };
                let (view, range) = match place.as_ref() {
                    Expression::SliceAccess {
                        array, start, end, ..
                    } => (array.as_ref(), Some((start.as_ref(), end.as_ref()))),
                    base => (base, None),
                };
                let Expression::MemberAccess { object, member, .. } = view else {
                    continue;
                };
                if member.value != "bytes" {
                    continue;
                }
                let types: Vec<_> = facts
                    .expression_types
                    .iter()
                    .filter(|(site, _)| *site == object.span())
                    .map(|(_, ty)| ty)
                    .collect();
                let site = expression.span();
                if !types.contains(&&owned) && !recorded.contains_key(&(body, site)) {
                    continue;
                }
                assert!(
                    !types.is_empty() && types.iter().all(|ty| **ty == owned),
                    "internal error: inconsistent owned string bytes base type"
                );
                assert_eq!(
                    *access,
                    ReferenceAccess::Shared,
                    "internal error: mutable owned string bytes expression"
                );
                let model = self
                    .body_semantics(body)
                    .expect("concrete body has semantics");
                assert!(
                    model.strings().byte_view_base(view).is_some(),
                    "internal error: missing owned string bytes projection"
                );
                let kind = if let Some((start, end)) = range {
                    let plans: Vec<_> = model
                        .evaluation_plans_at(site)
                        .iter()
                        .filter_map(|plan| {
                            if let EvaluationPlan::Subslice(plan) = plan {
                                Some(plan)
                            } else {
                                None
                            }
                        })
                        .collect();
                    assert_eq!(
                        plans.len(),
                        1,
                        "internal error: missing or duplicate owned string bytes range"
                    );
                    let plan = plans[0];
                    assert_eq!(
                        plan.base.ty,
                        ResolvedType::Str,
                        "internal error: owned string bytes must capture a view"
                    );
                    assert_eq!(
                        plan.base.kind,
                        EvaluationTempKind::Value,
                        "internal error: owned string bytes must capture a value"
                    );
                    for (endpoint, capture) in [(start, &plan.start), (end, &plan.end)] {
                        let types: Vec<_> = facts
                            .expression_types
                            .iter()
                            .filter(|(span, _)| *span == endpoint.span())
                            .map(|(_, ty)| ty)
                            .collect();
                        assert!(
                            !types.is_empty()
                                && types.iter().all(|ty| ty.is_integer() && **ty == capture.ty)
                                && capture.operand == endpoint.span(),
                            "internal error: inconsistent owned string bytes endpoint"
                        );
                    }
                    ReferenceArgumentKind::Subslice {
                        source: SubsliceSource::OwnedStringBytes,
                    }
                } else {
                    ReferenceArgumentKind::OwnedStringBytes
                };
                assert!(
                    planned.insert((body, site), kind).is_none(),
                    "internal error: duplicate owned string bytes expression"
                );
            }
        }
        assert_eq!(
            recorded, planned,
            "internal error: inconsistent owned string bytes plans"
        );
    }
}
fn byte_slice() -> ResolvedType {
    ResolvedType::Slice {
        element: Box::new(ResolvedType::Int {
            width: crate::types::IntWidth::W8,
            signed: false,
        }),
        access: ReferenceAccess::Shared,
    }
}
