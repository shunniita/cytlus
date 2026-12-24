use super::*;
#[path = "owned_string/bytes.rs"]
mod bytes;
#[path = "owned_string/comparison.rs"]
mod comparison;
#[path = "owned_string/substring.rs"]
mod substring;
use crate::ast::Expression;
use crate::types::{BodyOwner, StringAccess};
#[path = "owned_string/foreach.rs"]
mod foreach;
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
        self.check_string_views();
        self.check_string_bytes();
        self.check_string_substrings();
        self.check_string_comparisons();
        self.check_string_foreach();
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
    fn check_string_views(&self) {
        use crate::types::{CallTarget, ParameterPassing, ReferenceAccess, ReferenceArgumentKind};
        let mut recorded = HashMap::new();
        for ((body, site), reference) in self.body_uses(|model| model.owned_string_views()) {
            assert!(
                recorded.insert((body, site), ()).is_none(),
                "internal error: duplicate owned string view plan"
            );
            assert_eq!(
                reference.ty,
                ResolvedType::StrView,
                "internal error: inconsistent owned string view type"
            );
            assert_eq!(
                reference.access,
                ReferenceAccess::Shared,
                "internal error: inconsistent owned string view access"
            );
            assert_eq!(reference.kind, ReferenceArgumentKind::OwnedStringView);
        }
        let Some(owned) = self.owned_string_type().map(ResolvedType::Struct) else {
            assert!(
                recorded.is_empty(),
                "internal error: owned string view has no bundled type"
            );
            return;
        };
        let mut planned = HashMap::new();
        for (body, facts) in self.semantic.concrete_bodies() {
            for expression in crate::semantic::body_expressions(self.body_ast(body).1) {
                let Some(operands) = expression.call_operands() else {
                    continue;
                };
                let Some((_, target)) = facts
                    .calls
                    .iter()
                    .find(|(site, _)| *site == expression.span())
                else {
                    continue;
                };
                let parameters: Vec<_> = match target {
                    CallTarget::Direct(id) => self
                        .function_signature(*id)
                        .params
                        .iter()
                        .map(|p| (p.ty.clone(), p.passing))
                        .collect(),
                    CallTarget::Callable {
                        signature: ResolvedType::Function { parameters, .. },
                        ..
                    } => parameters
                        .iter()
                        .map(|ty| (ty.clone(), ParameterPassing::Value))
                        .collect(),
                    _ => unreachable!("validated callable has a function type"),
                };
                for (argument, (ty, passing)) in operands.zip(parameters) {
                    if ty != ResolvedType::StrView || passing != ParameterPassing::Value {
                        continue;
                    }
                    let Expression::ReferenceArgument { place, access, .. } = argument else {
                        continue;
                    };
                    assert_eq!(
                        *access,
                        ReferenceAccess::Shared,
                        "internal error: mutable owned string view expression"
                    );
                    let types: Vec<_> = facts
                        .expression_types
                        .iter()
                        .filter(|(span, _)| *span == place.span())
                        .collect();
                    assert!(
                        !types.is_empty() && types.iter().all(|(_, ty)| *ty == owned),
                        "internal error: inconsistent owned string view base type"
                    );
                    assert!(
                        planned.insert((body, argument.span()), ()).is_none(),
                        "internal error: duplicate owned string view expression"
                    );
                }
            }
        }
        assert_eq!(
            recorded, planned,
            "internal error: inconsistent owned string view plans"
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
        let (object, access) = match expression {
            Expression::IndexAccess { array, .. } => (array.as_ref(), StringAccess::Element),
            Expression::MemberAccess { object, member, .. } if function.module != module => {
                let access = match member.value.as_str() {
                    "len" => StringAccess::Length,
                    "capacity" => StringAccess::Capacity,
                    _ => return None,
                };
                (object.as_ref(), access)
            }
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
        let result = if let Expression::IndexAccess { index, .. } = expression {
            let types: Vec<_> = facts
                .expression_types
                .iter()
                .filter(|(span, _)| *span == index.span())
                .map(|(_, ty)| ty)
                .collect();
            assert!(
                !types.is_empty() && types.iter().all(|ty| ty.is_integer() && *ty == types[0]),
                "internal error: inconsistent owned string index type"
            );
            let plans: Vec<_> = self
                .body_semantics(body)
                .expect("concrete body has semantics")
                .strings()
                .index_sites()
                .iter()
                .filter(|(span, _)| *span == expression.span())
                .collect();
            assert!(
                plans.len() == 1 && plans[0].1.signed == types[0].is_signed_integer(),
                "internal error: inconsistent owned string index plan"
            );
            ResolvedType::Int {
                width: crate::types::IntWidth::W8,
                signed: false,
            }
        } else {
            ResolvedType::Int {
                width: crate::types::IntWidth::W64,
                signed: true,
            }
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
