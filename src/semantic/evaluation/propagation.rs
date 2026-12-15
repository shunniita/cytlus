use super::*;
use crate::types::{
    BodyId, CallTarget, PropagationAction, PropagationArm, PropagationEvaluationPlan,
    PropagationOperand,
};

pub(super) fn requests(plan: &PropagationEvaluationPlan) -> Vec<EvaluationTempRequest> {
    let requests: Vec<_> = match &plan.action {
        PropagationAction::Input { storage, .. } => vec![storage.clone()],
        PropagationAction::LetIn { storage, .. } => vec![storage.clone()],
        PropagationAction::Ordered { operands } => operands
            .iter()
            .filter_map(|operand| operand.storage.clone())
            .collect(),
        PropagationAction::Assignment {
            address, old_value, ..
        } => std::iter::once(address.clone())
            .chain(old_value.clone())
            .collect(),
        PropagationAction::Index { base, .. } => base.storage.clone().into_iter().collect(),
        _ => Vec::new(),
    };
    requests
        .into_iter()
        .chain(
            plan.result
                .clone()
                .filter(|request| request.key.owner == plan.site),
        )
        .filter(|request| {
            matches!(
                request.key.role,
                TempRole::PropagationInput
                    | TempRole::PropagationValue
                    | TempRole::PropagationAddress
                    | TempRole::PropagationOldValue
                    | TempRole::PropagationResult
                    | TempRole::BindingInitializer
            )
        })
        .collect()
}

pub(super) fn plans(
    roots: &[(BodyId, &BlockStatement)],
    model: &super::super::SemanticModel,
    facts: &super::super::bodies::BodyTable,
    table: &EvaluationTable,
) -> Vec<PropagationEvaluationPlan> {
    let mut result = Vec::new();
    for &(body, block) in roots {
        let expressions = body_expressions(block);
        let mut discarded = Vec::new();
        walk_body(block, &mut |node| match node {
            BodyNode::Statement(Statement::Expression { expression, .. }) => {
                discarded.push(expression.span())
            }
            BodyNode::Statement(Statement::For {
                update: Some(update),
                ..
            }) => discarded.push(update.span()),
            _ => {}
        });
        let body_facts = facts.get(body).expect("planned body has facts");
        let propagations: Vec<_> = expressions
            .iter()
            .filter_map(|expression| {
                matches!(expression, Expression::Propagate { .. }).then_some(expression.span())
            })
            .collect();
        assert_eq!(
            propagations.len(),
            body_facts.propagations.len(),
            "propagation proofs belong to their body"
        );
        let lowering_sites: Vec<_> = expressions
            .iter()
            .filter_map(|expression| {
                matches!(
                    expression,
                    Expression::Propagate { .. }
                        | Expression::ValueIf { .. }
                        | Expression::LetIn { .. }
                )
                .then_some(expression.span())
            })
            .collect();
        for expression in &expressions {
            if matches!(
                expression,
                Expression::FunctionLiteral { .. } | Expression::SliceAccess { .. }
            ) || model.strings().byte_view_base(expression).is_some()
                || !lowering_sites
                    .iter()
                    .any(|site| contains(expression.span(), *site))
            {
                continue;
            }
            let planner = Planner {
                body,
                facts: body_facts,
                model,
                table,
            };
            let site = expression.span();
            let reuses = table
                .plans_at(site)
                .iter()
                .map(EvaluationPlan::kind)
                .collect();
            let result_type = match expression {
                Expression::Infix { operator, .. } if matches!(operator.as_str(), "&&" | "||") => {
                    Some(ResolvedType::Bool)
                }
                Expression::Match { .. } => Some(model.match_at(site).unwrap().result_type.clone()),
                Expression::ValueIf { .. } | Expression::LetIn { .. } => {
                    Some(planner.typed(expression))
                }
                _ => None,
            };
            let storage = result_type.and_then(|ty| {
                let owner = value_result_owner(expression, &ty, &expressions, &discarded)?;
                Some(planner.storage(
                    owner,
                    TempRole::PropagationResult,
                    0,
                    ty,
                    EvaluationTempKind::Value,
                ))
            });
            result.push(PropagationEvaluationPlan {
                body,
                site,
                action: planner.action(expression, &expressions),
                result: storage,
                reuses,
            });
        }
    }
    result
}

fn value_result_owner(
    expression: &Expression,
    ty: &ResolvedType,
    expressions: &[&Expression],
    discarded: &[Span],
) -> Option<Span> {
    let mut owner = expression.span();
    match expression {
        Expression::Infix { .. } => return Some(owner),
        Expression::Match { .. } if *ty != ResolvedType::Unit => return Some(owner),
        _ => {}
    }
    loop {
        if discarded.contains(&owner) {
            return None;
        }
        let parent = expressions.iter().find(|expression| match expression {
            Expression::ValueIf {
                consequence,
                alternative,
                ..
            } => consequence.span() == owner || alternative.span() == owner,
            Expression::LetIn { body, .. } => body.span() == owner,
            Expression::Match { arms, .. } if *ty == ResolvedType::Unit => {
                arms.iter().any(|arm| arm.body.span() == owner)
            }
            _ => false,
        });
        match parent {
            Some(parent) => owner = parent.span(),
            None => return Some(owner),
        }
    }
}

fn contains(parent: Span, child: Span) -> bool {
    parent.start <= child.start && child.end <= parent.end
}

fn on_place_path(place: &Expression, site: Span) -> bool {
    let mut path = Vec::new();
    access_path(place, &mut path);
    path.iter().any(|access| access.span() == site)
}

struct Planner<'a> {
    body: BodyId,
    facts: &'a crate::types::BodyAnalysis,
    model: &'a super::super::SemanticModel,
    table: &'a EvaluationTable,
}

impl Planner<'_> {
    fn storage(
        &self,
        owner: Span,
        role: TempRole,
        ordinal: usize,
        ty: ResolvedType,
        kind: EvaluationTempKind,
    ) -> EvaluationTempRequest {
        let request = EvaluationTempRequest {
            key: key(owner, role, ordinal),
            ty,
            kind,
        };
        assert_temp_type(&request);
        request
    }

    fn typed(&self, expression: &Expression) -> ResolvedType {
        let site = expression.span();
        if let Some((_, ty)) = self
            .facts
            .expression_types
            .iter()
            .find(|(span, _)| *span == site)
        {
            return ty.clone();
        }
        if let Some(ty) = self.model.literals.type_at(site) {
            return ty.clone();
        }
        if let Some(plan) = self.model.arithmetic_plan_at(site) {
            return plan.ty.clone();
        }
        if let Some(plan) = self.model.float_plan_at(site) {
            return ResolvedType::Float(plan.width);
        }
        if let Some(plan) = self.model.bitwise_plan_at(site) {
            return ResolvedType::Int {
                width: plan.width,
                signed: plan.signed,
            };
        }
        if let Some((_, candidate)) = self
            .model
            .evaluation_candidates
            .aggregates
            .iter()
            .find(|(span, _)| *span == site)
        {
            return candidate.ty.clone();
        }
        if let Some((_, candidate)) = self
            .model
            .evaluation_candidates
            .accesses
            .iter()
            .find(|(span, _)| *span == site)
        {
            return candidate.result.clone();
        }
        if let Expression::Identifier(_) = expression {
            let declaration = self
                .model
                .binding_declaration_at(site)
                .expect("typed binding has a declaration");
            return self.model.resolved_type_at(declaration).clone();
        }
        panic!(
            "missing concrete expression type in {:?} at {site:?}: {expression:?}",
            self.body
        );
    }

    fn operand(
        &self,
        owner: &Expression,
        ordinal: usize,
        expression: &Expression,
        capture: bool,
        ty: ResolvedType,
    ) -> PropagationOperand {
        let capture = capture && !matches!(ty, ResolvedType::CCallback { .. });
        let site = owner.span();
        let call_operand = method_operand(owner, ordinal);
        let span = expression.span();
        let kind = operand_reference(self.model, call_operand, span)
            .filter(|reference| reference.kind == ReferenceArgumentKind::Address)
            .map_or(EvaluationTempKind::Value, |reference| {
                reference_pointer_kind(reference.access)
            });
        let existing = self
            .table
            .plans_at(site)
            .iter()
            .find_map(|plan| match plan {
                EvaluationPlan::OrderedValues { captures } => captures
                    .iter()
                    .find(|capture| match call_operand {
                        Some(key) => capture.call_operand() == Some(key),
                        None => capture.operand() == span,
                    })
                    .map(|capture| EvaluationTempRequest {
                        key: capture.key(),
                        ty: capture.ty().clone(),
                        kind,
                    }),
                _ => None,
            });
        PropagationOperand {
            expression: span,
            call_operand,
            storage: existing.or_else(|| {
                capture.then(|| {
                    let role = if ordinal == 0
                        && matches!(
                            self.facts.bound_arithmetic.get(&site),
                            Some(crate::types::BoundArithmetic::Binary(_))
                        )
                        && uses_legacy_arithmetic_temp(site, self.model)
                    {
                        TempRole::Legacy
                    } else {
                        TempRole::PropagationValue
                    };
                    self.storage(site, role, ordinal, ty, kind)
                })
            }),
        }
    }

    fn index_base_storage(
        &self,
        site: Span,
        array: &Expression,
        expressions: &[&Expression],
    ) -> EvaluationTempRequest {
        if let Some(base) = iterator_foreach::index_base_at(self.table, site) {
            // 後段の添字の伝播は、前段で境界を検査して確定したアドレスから始める。
            return base.clone();
        }
        let candidate = unique_at(&self.model.evaluation_candidates.accesses, site);
        let root = access_path(array, &mut Vec::new());
        let place = matches!(root, Expression::Identifier(_))
            && matches!(candidate.array.ty, ResolvedType::Array { .. });
        let mutable = expressions.iter().any(|parent| match parent {
            Expression::Assign { left, .. } | Expression::CompoundAssign { left, .. } => {
                on_place_path(left, site)
            }
            Expression::ReferenceArgument {
                place,
                access: ReferenceAccess::Mutable,
                ..
            } => on_place_path(place, site),
            Expression::MethodCall { receiver, .. } => {
                on_place_path(receiver, site)
                    && self
                        .model
                        .implicit_reference_at(method_operand(parent, 0).unwrap())
                        .is_some_and(|reference| reference.access == ReferenceAccess::Mutable)
            }
            _ => false,
        });
        let kind = if place {
            if mutable {
                EvaluationTempKind::PlacePointer
            } else {
                EvaluationTempKind::ReadOnlyPlacePointer
            }
        } else {
            EvaluationTempKind::Value
        };
        self.storage(
            site,
            TempRole::PropagationValue,
            0,
            candidate.array.ty.clone(),
            kind,
        )
    }

    fn ordered(
        &self,
        owner: &Expression,
        expressions: Vec<&Expression>,
        types: Vec<ResolvedType>,
    ) -> PropagationAction {
        let count = expressions.len();
        assert_eq!(count, types.len());
        PropagationAction::Ordered {
            operands: expressions
                .into_iter()
                .zip(types)
                .enumerate()
                .map(|(ordinal, (expression, ty))| {
                    self.operand(owner, ordinal, expression, ordinal + 1 < count, ty)
                })
                .collect(),
        }
    }

    fn action(&self, expression: &Expression, expressions: &[&Expression]) -> PropagationAction {
        let site = expression.span();
        match expression {
            Expression::ValueIf {
                condition,
                consequence,
                alternative,
                ..
            } => PropagationAction::ValueIf {
                condition: condition.span(),
                consequence: consequence.span(),
                alternative: alternative.span(),
            },
            Expression::LetIn {
                name, value, body, ..
            } => PropagationAction::LetIn {
                binding: crate::types::BindingIdentity {
                    body: self.body,
                    declaration: name.token.span,
                },
                initializer: value.span(),
                storage: self.storage(
                    site,
                    TempRole::BindingInitializer,
                    0,
                    self.model.resolved_type_at(name.token.span).clone(),
                    EvaluationTempKind::Value,
                ),
                body: body.span(),
            },
            Expression::Propagate { operand, .. } => {
                let proof = unique_at(&self.facts.propagations, site).clone();
                PropagationAction::Input {
                    operand: operand.span(),
                    storage: self.storage(
                        site,
                        TempRole::PropagationInput,
                        0,
                        ResolvedType::Enum(proof.input.enum_id),
                        EvaluationTempKind::Value,
                    ),
                    proof,
                }
            }
            Expression::Infix {
                left,
                operator,
                right,
                ..
            } if matches!(operator.as_str(), "&&" | "||") => PropagationAction::ShortCircuit {
                left: left.span(),
                right: right.span(),
                evaluate_right_when: operator == "&&",
            },
            Expression::Infix { left, right, .. } => self.ordered(
                expression,
                vec![left, right],
                vec![self.typed(left), self.typed(right)],
            ),
            Expression::Call { .. } | Expression::MethodCall { .. } => {
                let candidate = unique_at(&self.model.evaluation_candidates.values, site);
                let mut types: Vec<_> = value_operands(site, candidate, self.model)
                    .into_iter()
                    .map(|operand| operand.ty)
                    .collect();
                let mut operands: Vec<_> = expression.call_operands().unwrap().collect();
                if let Expression::Call { function, .. } = expression
                    && let Some(CallTarget::Callable { signature, .. }) = self
                        .facts
                        .calls
                        .iter()
                        .find_map(|(span, target)| (*span == site).then_some(target))
                {
                    operands.insert(0, function);
                    types.insert(0, signature.clone());
                }
                self.ordered(expression, operands, types)
            }
            Expression::Constructor { arguments, .. }
            | Expression::ArrayLiteral {
                elements: arguments,
                ..
            }
            | Expression::TupleLiteral {
                elements: arguments,
                ..
            } => {
                let candidate = unique_at(&self.model.evaluation_candidates.aggregates, site);
                self.ordered(
                    expression,
                    arguments.iter().collect(),
                    candidate
                        .members
                        .iter()
                        .map(|member| member.ty.clone())
                        .collect(),
                )
            }
            Expression::StructLiteral { fields, .. } => {
                let candidate = unique_at(&self.model.evaluation_candidates.aggregates, site);
                self.ordered(
                    expression,
                    fields.iter().map(|(_, expression)| expression).collect(),
                    candidate
                        .members
                        .iter()
                        .map(|member| member.ty.clone())
                        .collect(),
                )
            }
            Expression::Assign { left, value, .. }
            | Expression::CompoundAssign {
                left, right: value, ..
            } => {
                let (address, old_value) = self
                    .table
                    .plans_at(site)
                    .iter()
                    .find_map(|plan| match plan {
                        EvaluationPlan::CompoundAssignment { address, old_value } => {
                            Some((address.clone(), Some(old_value.clone())))
                        }
                        _ => None,
                    })
                    .unwrap_or_default();
                let ty = if let Some(plan) = self.model.array_assignment_at(site) {
                    plan.ty.clone()
                } else {
                    unique_at(&self.model.evaluation_candidates.assignments, site)
                        .place
                        .ty
                        .clone()
                };
                PropagationAction::Assignment {
                    place: left.span(),
                    address: address.unwrap_or_else(|| {
                        self.storage(
                            site,
                            TempRole::PropagationAddress,
                            0,
                            ty.clone(),
                            EvaluationTempKind::PlacePointer,
                        )
                    }),
                    old_value: old_value.or_else(|| {
                        matches!(expression, Expression::CompoundAssign { .. }).then(|| {
                            self.storage(
                                site,
                                TempRole::PropagationOldValue,
                                0,
                                ty,
                                EvaluationTempKind::Value,
                            )
                        })
                    }),
                    value: value.span(),
                }
            }
            Expression::IndexAccess { array, index, .. } => PropagationAction::Index {
                base: PropagationOperand {
                    expression: array.span(),
                    call_operand: None,
                    storage: Some(self.index_base_storage(site, array, expressions)),
                },
                index: index.span(),
            },
            Expression::Prefix { right, .. } => PropagationAction::Unary {
                operand: right.span(),
            },
            Expression::Cast { operand, .. } => PropagationAction::Unary {
                operand: operand.span(),
            },
            Expression::MemberAccess { object, .. } => PropagationAction::Unary {
                operand: object.span(),
            },
            Expression::ReferenceArgument { place, .. } => match place.as_ref() {
                Expression::SliceAccess {
                    array, start, end, ..
                } => PropagationAction::Subslice {
                    base: self
                        .model
                        .strings()
                        .byte_view_base(array)
                        .unwrap_or(array)
                        .span(),
                    start: start.span(),
                    end: end.span(),
                },
                _ => PropagationAction::Unary {
                    operand: self
                        .model
                        .strings()
                        .byte_view_base(place)
                        .unwrap_or(place)
                        .span(),
                },
            },
            Expression::If {
                condition,
                consequence,
                alternative,
                ..
            } => PropagationAction::Branch {
                condition: condition.span(),
                consequence: Span::new(consequence.token.span.start, consequence.close.end),
                alternative: alternative
                    .as_ref()
                    .map(|block| Span::new(block.token.span.start, block.close.end)),
            },
            Expression::Match {
                scrutinee, arms, ..
            } => PropagationAction::Match {
                subject: scrutinee.span(),
                arms: arms
                    .iter()
                    .map(|arm| PropagationArm {
                        guard: arm.guard.as_ref().map(|guard| guard.span()),
                        value: arm.body.span(),
                    })
                    .collect(),
            },
            _ => panic!("propagation cannot occur in a leaf or literal creation"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_result_owner_follows_only_branch_tails() {
        let source = concat!(
            "fn f() { x = if rhs { u() } else { v() }; ",
            "return match (if subject { true } else { false }) { ",
            "true if (if guard { true } else { false }) => ",
            "if (if cond { true } else { false }) { ",
            "let x=if init { u() } else { v() } in ",
            "match (true) { _ => if leaf { u() } else { x } } ",
            "} else { take(if arg { u() } else { v() }) }, false => v() }; }",
        );
        let mut parser = crate::parser::Parser::new(crate::lexer::Lexer::new(source.into()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let expressions = body_expressions(&program.functions[0].body);
        let at = |prefix: &str| {
            let start = source.find(prefix).unwrap();
            *expressions
                .iter()
                .find(|e| e.span().start == start)
                .unwrap()
        };
        let outer = at("match (if");
        let branch = at("if (if cond");
        let binding = at("let x");
        let inner = at("match (true)");
        let leaf = at("if leaf");
        let discarded = [outer.span(), at("x =").span()];
        for tail in [outer, branch, binding, inner, leaf] {
            assert_eq!(
                value_result_owner(tail, &ResolvedType::Unit, &expressions, &[]),
                Some(outer.span())
            );
            assert_eq!(
                value_result_owner(tail, &ResolvedType::Unit, &expressions, &discarded),
                None
            );
        }
        for prefix in [
            "if subject",
            "if guard",
            "if cond",
            "if init",
            "if arg",
            "if rhs",
        ] {
            let input = at(prefix);
            assert_eq!(
                value_result_owner(input, &ResolvedType::Unit, &expressions, &discarded),
                Some(input.span()),
                "{prefix}"
            );
        }
        for (tail, owner) in [
            (outer, outer),
            (branch, branch),
            (binding, branch),
            (inner, inner),
            (leaf, leaf),
        ] {
            assert_eq!(
                value_result_owner(tail, &ResolvedType::Bool, &expressions, &discarded),
                Some(owner.span())
            );
        }
    }

    #[test]
    fn value_if_without_propagation_has_a_typed_plan_for_each_parent() {
        let source = "fn sum(a: i32,b: i32)->i32{return a+b;} fn main()->i32{return sum(1,if true { let n = 2 in n } else { 3 });}";
        let mut parser = crate::parser::Parser::new(crate::lexer::Lexer::new(source.into()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty());
        let model = crate::semantic::analyze_for_compilation(&program, None).unwrap();
        let plans = &model.evaluation.propagations;
        assert_eq!(plans.len(), 3);
        assert!(
            plans
                .iter()
                .any(|plan| matches!(plan.action, PropagationAction::Ordered { .. }))
        );
        assert_eq!(plans.iter().filter(|plan| plan.result.is_some()).count(), 2);
        assert!(
            model
                .body_analyses
                .get(plans[0].body)
                .unwrap()
                .propagations
                .is_empty()
        );
    }

    #[test]
    fn value_if_completeness_rejects_stale_scopes_results_and_initializer_storage() {
        let source = "fn main()->i32{return if true {let n=1 in n}else{2};}";
        let mut parser = crate::parser::Parser::new(crate::lexer::Lexer::new(source.into()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty());
        let model = crate::semantic::analyze_for_compilation(&program, None).unwrap();
        let roots = [(
            BodyId::Function(crate::types::BodyOwner::Concrete(crate::types::FunctionId(
                0,
            ))),
            &program.functions[0].body,
        )];
        for mutation in 0..12 {
            let mut table = model.evaluation.clone();
            match mutation {
                0 => {
                    table.propagations.pop();
                }
                1 => table.propagations.push(table.propagations[0].clone()),
                2 => {
                    table.propagations[0].body = BodyId::Function(
                        crate::types::BodyOwner::Concrete(crate::types::FunctionId(1)),
                    )
                }
                3 => {
                    let PropagationAction::ValueIf { consequence, .. } =
                        &mut table.propagations[0].action
                    else {
                        unreachable!()
                    };
                    *consequence = Span::new(0, 1);
                }
                4 => table.propagations[0].result.as_mut().unwrap().ty = ResolvedType::Bool,
                5 => table.propagations[0].result = None,
                6..=9 => {
                    let PropagationAction::LetIn {
                        binding,
                        initializer,
                        storage,
                        body,
                    } = &mut table.propagations[1].action
                    else {
                        unreachable!()
                    };
                    match mutation {
                        6 => binding.declaration = Span::new(0, 1),
                        7 => *initializer = *body,
                        8 => storage.key.role = TempRole::PropagationResult,
                        _ => {
                            binding.body = BodyId::Function(crate::types::BodyOwner::Concrete(
                                crate::types::FunctionId(1),
                            ))
                        }
                    }
                }
                10 => table
                    .requests
                    .retain(|request| request.key.role != TempRole::BindingInitializer),
                _ => table.requests.push(table.requests[0].clone()),
            }
            assert!(
                std::panic::catch_unwind(|| table.validate_blocks(
                    &roots,
                    &model,
                    &model.body_analyses
                ))
                .is_err(),
                "mutation {mutation} escaped"
            );
        }
    }

    #[test]
    fn completeness_rejects_missing_duplicate_stale_body_and_storage() {
        let source = "import std; fn f(r:std.Result<i32,u8>)->std.Result<i32,u8>{return std.Result::<i32,u8>::Ok(r?+r?);}";
        let mut modules = crate::modules::InMemoryModuleSource::new();
        modules.add_file("main.cyt", source);
        let (mut loaded, standard) =
            crate::modules::load_for_compilation("main.cyt", &modules).unwrap();
        let checked =
            standard.map(|standard| crate::checked_operations::attach(&mut loaded, standard));
        let validated = crate::validated::analyze_program(&loaded.program, checked, None).unwrap();
        let (id, function) = validated
            .defined_functions()
            .find(|(_, function)| function.name.value == "f")
            .unwrap();
        let model = validated.body(Some(id));
        let facts = &validated.body(None).body_analyses;
        let roots = [(
            BodyId::Function(crate::types::BodyOwner::Concrete(id)),
            &function.body,
        )];
        model.evaluation.validate_blocks(&roots, model, facts);
        for mutation in 0..7 {
            let mut table = model.evaluation.clone();
            match mutation {
                0 => {
                    table.propagations.pop();
                }
                1 => {
                    table.propagations.push(table.propagations[0].clone());
                }
                2 => {
                    table.propagations[0].body = BodyId::Function(
                        crate::types::BodyOwner::Concrete(crate::types::FunctionId(usize::MAX)),
                    );
                }
                3 => {
                    table
                        .requests
                        .retain(|request| request.key.role != TempRole::PropagationInput);
                }
                4 => {
                    let request = table
                        .requests
                        .iter()
                        .find(|request| request.key.role == TempRole::PropagationInput)
                        .unwrap()
                        .clone();
                    table.requests.push(request);
                }
                5 => {
                    table
                        .requests
                        .iter_mut()
                        .find(|request| request.key.role == TempRole::PropagationInput)
                        .unwrap()
                        .ty = ResolvedType::Bool;
                }
                _ => {
                    let plan = table
                        .propagations
                        .iter_mut()
                        .find(|plan| matches!(plan.action, PropagationAction::Input { .. }))
                        .unwrap();
                    let PropagationAction::Input { storage, .. } = &mut plan.action else {
                        unreachable!()
                    };
                    storage.key.ordinal = 9;
                }
            }
            assert!(
                std::panic::catch_unwind(|| table.validate_blocks(&roots, model, facts)).is_err(),
                "mutation {mutation} escaped"
            );
        }
    }
}
