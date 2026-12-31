//! 型付けの必要事実から、診断0件・数値型確定後の評価計画を作ります。
//!
//! 全式の型表を作らず、scopeや名前も再解決しません。内部の候補と完成計画を
//! 分離し、感受性・選択的capture・既存backingの再利用はこのmoduleを正本にします。

mod closures;
mod iterator_foreach;
mod propagation;
pub(super) use closures::plan_bodies;

#[cfg(test)]
use crate::ast::Program;
use crate::ast::{
    BlockStatement, DeferBody, Expression, ForEachSource, Identifier, MatchArm, Statement,
};
use crate::diagnostic::Span;
use crate::types::{
    BoundsLength, BoundsSite, CallOperandKey, EvaluationPlan, EvaluationPlanKind,
    EvaluationTempKind, EvaluationTempRequest, FloatOp, ForEachPlan, ForEachSourcePlan, IntWidth,
    IteratorForEachPlan, IteratorReceiverPlan, MatchArmPlan, MatchBindingCapture, MatchMode,
    MatchPlan, MatchSubjectCapture, OperandCapture, ParameterPassing, PlaceAnchor, PlaceCapture,
    ReferenceAccess, ReferenceArgument, ReferenceArgumentKind, RepeatFill, ResolvedType, TempKey,
    TempRole, ValueCapture,
};
use std::collections::HashMap;

/// 親の使用位置において型確定したoperandです。比較の結果型とは区別します。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TypedOperand {
    pub span: Span,
    pub ty: ResolvedType,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum CallOperand {
    Value(TypedOperand),
    Reference {
        argument: Span,
        ty: ResolvedType,
        access: ReferenceAccess,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ValueCandidate {
    Comparison {
        left: TypedOperand,
        right: TypedOperand,
    },
    /// 接尾辞なし式はPendingFloatのまま型付けを抜ける場合があります。
    /// Known経路でも型を複製せず、親siteの最終FloatPlanを必ず参照します。
    FloatArithmetic {
        left: Span,
        right: Span,
        capture_left: bool,
    },
    Call {
        arguments: Vec<CallOperand>,
    },
    // 引数と戻り値の型が共通なので、確定後の整数演算計画から型を引く
    IntegerCall {
        arguments: Vec<Span>,
    },
}

impl ValueCandidate {
    fn required_left_capture(&self) -> Option<Span> {
        match self {
            Self::FloatArithmetic {
                left,
                capture_left: true,
                ..
            } => Some(*left),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AggregateCandidate {
    pub ty: ResolvedType,
    /// 配列要素/struct field値のソース記述順です。宣言順へ並べ替えません。
    pub members: Vec<TypedOperand>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AccessCandidate {
    pub array: TypedOperand,
    pub index: TypedOperand,
    /// 場所anchorのpointer先型にも使える、添字適用後の型です。
    pub result: ResolvedType,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SubsliceCandidate {
    pub access: ReferenceAccess,
    pub base: TypedOperand,
    pub start: TypedOperand,
    pub end: TypedOperand,
}

impl SubsliceCandidate {
    fn base_kind(&self) -> EvaluationTempKind {
        match self.base.ty {
            ResolvedType::Array { .. } | ResolvedType::Struct(_) => {
                reference_pointer_kind(self.access)
            }
            _ => EvaluationTempKind::Value,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AssignmentCandidate {
    pub place: TypedOperand,
    pub value: Span,
    pub capture_old_value: bool,
}

/// 型付けpassだけが書く用途別候補。複数の役割をspanだけで上書きしません。
///
/// 配列代入・値位置配列literal・call-resultの既存計画は正本のまま保持します。
/// 非配列代入だけをassignmentsへ記録し、accessはread/placeのどちらでも共有します。
/// 最大chainの選別と感受性の判定は、型確定後にASTと既存計画を読む段の責務です。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct EvaluationCandidates {
    pub subslices: Vec<(Span, SubsliceCandidate)>,
    pub values: Vec<(Span, ValueCandidate)>,
    pub aggregates: Vec<(Span, AggregateCandidate)>,
    pub accesses: Vec<(Span, AccessCandidate)>,
    pub assignments: Vec<(Span, AssignmentCandidate)>,
}

/// 診断0件・数値型確定後の完成計画だけを持つ表です。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct EvaluationTable {
    entries: Vec<(Span, Vec<EvaluationPlan>)>,
    requests: Vec<EvaluationTempRequest>,
    foreach: Vec<(Span, ForEachPlan)>,
    iterator_foreach: Vec<IteratorForEachPlan>,
    creations: Vec<(Span, crate::types::ClosureCreationPlan)>,
    propagations: Vec<crate::types::PropagationEvaluationPlan>,
}

impl EvaluationTable {
    pub(super) fn propagation_at(
        &self,
        site: Span,
    ) -> Option<&crate::types::PropagationEvaluationPlan> {
        self.propagations.iter().find(|plan| plan.site == site)
    }
    pub(crate) fn creation_at(&self, site: Span) -> Option<&crate::types::ClosureCreationPlan> {
        self.creations
            .iter()
            .find_map(|(owner, plan)| (*owner == site).then_some(plan))
    }

    pub(super) fn foreach_plan_at(&self, site: Span) -> Option<&ForEachPlan> {
        self.foreach
            .iter()
            .find_map(|(owner, plan)| (*owner == site).then_some(plan))
    }

    pub(super) fn iterator_foreach_at(&self, site: Span) -> Option<&IteratorForEachPlan> {
        self.iterator_foreach.iter().find(|plan| plan.site == site)
    }
    pub(super) fn plans_at(&self, site: Span) -> &[EvaluationPlan] {
        self.entries
            .iter()
            .find(|(owner, _)| *owner == site)
            .map_or(&[], |(_, plans)| plans)
    }

    pub(super) fn temp_requests(&self) -> &[EvaluationTempRequest] {
        &self.requests
    }

    pub(super) fn plan_sites(&self) -> impl Iterator<Item = (Span, EvaluationPlanKind)> + '_ {
        self.entries
            .iter()
            .flat_map(|(site, plans)| plans.iter().map(|plan| (*site, plan.kind())))
            .chain(
                self.creations
                    .iter()
                    .map(|(site, _)| (*site, EvaluationPlanKind::ClosureCreation)),
            )
            .chain(
                self.propagations
                    .iter()
                    .map(|plan| (plan.site, EvaluationPlanKind::Propagation)),
            )
            .chain(
                self.iterator_foreach
                    .iter()
                    .map(|plan| (plan.site, EvaluationPlanKind::IteratorForEach)),
            )
    }
}

/// 診断のない、数値型確定済みの入力からだけ完成計画を作ります。
/// local readの安定性はglobal/alias/FFI/volatile/値位置の代入の導入時に再検証します。
#[cfg(test)]
pub(super) fn plan_evaluation(
    functions: &[crate::ast::FunctionDef],
    model: &super::SemanticModel,
) -> EvaluationTable {
    let roots: Vec<_> = functions
        .iter()
        .map(|function| {
            let index = model
                .signature_spans
                .iter()
                .position(|span| *span == function.name.token.span)
                .expect("planned function has a signature");
            (
                crate::types::BodyId::Function(crate::types::BodyOwner::Concrete(
                    crate::types::FunctionId(index),
                )),
                &function.body,
            )
        })
        .collect();
    plan_blocks(&roots, model, &model.body_analyses)
}

fn plan_blocks(
    roots: &[(crate::types::BodyId, &BlockStatement)],
    model: &super::SemanticModel,
    facts: &super::bodies::BodyTable,
) -> EvaluationTable {
    let mut planner = EvaluationPlanner {
        model,
        facts,
        body: roots.first().map(|(id, _)| *id),
        table: EvaluationTable::default(),
        visited_values: Vec::new(),
        visited_aggregates: Vec::new(),
        visited_accesses: Vec::new(),
        visited_assignments: Vec::new(),
        visited_matches: Vec::new(),
    };
    for &(id, body) in roots {
        planner.body = Some(id);
        planner.block(body);
    }
    planner.table.propagations = propagation::plans(roots, model, facts, &planner.table);
    planner.table.requests.extend(
        planner
            .table
            .propagations
            .iter()
            .flat_map(propagation::requests),
    );
    // stale/余分な候補も拒否する。候補が必要なAST位置ではunique_atが欠落を検出する。
    assert_eq!(
        planner.visited_values.len(),
        model.evaluation_candidates.values.len(),
        "unconsumed value candidates"
    );
    assert_eq!(
        planner.visited_aggregates.len(),
        model.evaluation_candidates.aggregates.len(),
        "unconsumed aggregate candidates"
    );
    assert_eq!(
        planner.visited_accesses.len(),
        model.evaluation_candidates.accesses.len(),
        "unconsumed access candidates"
    );
    assert_eq!(
        planner.visited_assignments.len(),
        model.evaluation_candidates.assignments.len(),
        "unconsumed assignment candidates"
    );
    assert_eq!(
        planner.visited_matches.len(),
        model.match_sites().len(),
        "unconsumed match sites"
    );
    planner
        .table
        .entries
        .sort_by_key(|(site, _)| (site.start, site.end));
    planner.table.requests.sort_by_key(|request| {
        (
            request.key.owner.start,
            request.key.owner.end,
            request.key.role,
            request.key.ordinal,
        )
    });
    planner.table.validate_blocks(roots, model, facts);
    planner.table
}

fn unique_at<T>(entries: &[(Span, T)], site: Span) -> &T {
    let mut matching = entries.iter().filter(|(owner, _)| *owner == site);
    let result = &matching
        .next()
        .unwrap_or_else(|| panic!("missing typed evaluation candidate at {site:?}"))
        .1;
    assert!(
        matching.next().is_none(),
        "duplicate typed evaluation candidate at {site:?}"
    );
    result
}

fn method_operand(expression: &Expression, index: usize) -> Option<CallOperandKey> {
    matches!(expression, Expression::MethodCall { .. }).then(|| CallOperandKey {
        call: expression.span(),
        index,
    })
}

fn operand_reference(
    model: &super::SemanticModel,
    key: Option<CallOperandKey>,
    span: Span,
) -> Option<&ReferenceArgument> {
    key.filter(|key| key.index == 0)
        .and_then(|key| model.implicit_reference_at(key))
        .or_else(|| model.reference_argument_at(span))
}

fn ordered_operand_sensitive(
    key: Option<CallOperandKey>,
    reference: Option<&ReferenceArgument>,
    sensitive: bool,
) -> bool {
    // 後続引数の副作用や早期返却より先に借用先のアドレスを確定する
    sensitive || key.is_some() && reference.is_some()
}

fn operand_temp_key(operand: Option<CallOperandKey>, span: Span, role: TempRole) -> TempKey {
    match operand {
        Some(operand) => key(operand.call, role, operand.index),
        None => key(span, role, 0),
    }
}

/// 所有する連続領域の全体の貸し出しは同じ場所からデータと長さを読むので、添字がなくても基底を捕捉します。
fn buffer_anchor(site: Span, model: &super::SemanticModel) -> Option<PlaceCapture> {
    let reference = model
        .reference_argument_at(site)
        .filter(|reference| reference.kind == ReferenceArgumentKind::BufferSlice)?;
    let (anchor, path) = reference
        .anchors
        .split_last()
        .expect("a lent buffer has a base anchor");
    Some(PlaceCapture {
        anchor: anchor.clone(),
        key: key(site, TempRole::ReferenceAnchor, path.len()),
    })
}

fn reference_anchor_role(operand: Option<CallOperandKey>) -> TempRole {
    if operand.is_some() {
        TempRole::ReceiverAnchor
    } else {
        TempRole::ReferenceAnchor
    }
}

fn value_operands(
    site: Span,
    candidate: &ValueCandidate,
    model: &super::SemanticModel,
) -> Vec<TypedOperand> {
    match candidate {
        ValueCandidate::Comparison { left, right } => vec![left.clone(), right.clone()],
        ValueCandidate::Call { arguments } => arguments
            .iter()
            .enumerate()
            .map(|(index, argument)| {
                let operand = Some(CallOperandKey { call: site, index });
                match argument {
                    CallOperand::Value(value) => {
                        assert!(operand_reference(model, operand, value.span).is_none());
                        value.clone()
                    }
                    CallOperand::Reference {
                        argument,
                        ty,
                        access,
                    } => {
                        let reference = operand_reference(model, operand, *argument)
                            .expect("typed reference operand");
                        assert_eq!((&reference.ty, reference.access), (ty, *access));
                        TypedOperand {
                            span: *argument,
                            ty: ty.clone(),
                        }
                    }
                }
            })
            .collect(),
        ValueCandidate::IntegerCall { arguments } => {
            let (width, signed) = model
                .wrapping_plan_at(site)
                .map(|plan| (plan.width, plan.signed))
                .or_else(|| {
                    model
                        .saturating_plan_at(site)
                        .map(|plan| (plan.width, plan.signed))
                })
                .expect("an integer call candidate requires its finalized plan");
            let ty = ResolvedType::Int { width, signed };
            arguments
                .iter()
                .map(|span| TypedOperand {
                    span: *span,
                    ty: ty.clone(),
                })
                .collect()
        }
        ValueCandidate::FloatArithmetic { left, right, .. } => {
            let plan = model
                .float_plan_at(site)
                .expect("a float candidate requires a final FloatPlan");
            assert!(matches!(
                plan.op,
                FloatOp::Add | FloatOp::Sub | FloatOp::Mul
            ));
            [left, right]
                .into_iter()
                .map(|span| TypedOperand {
                    span: *span,
                    ty: ResolvedType::Float(plan.width),
                })
                .collect()
        }
    }
}

/// 演算自体の停止・非終了可能性です。子のORは走査側が加えます。
/// 新しいAST種別、bounds check、cast/helper変更時はこの分類を再検証します。
fn intrinsic_sensitive(expression: &Expression, model: &super::SemanticModel) -> bool {
    if extern_check_sensitive(model, expression.span()) {
        return true;
    }
    match expression {
        Expression::SliceAccess { .. } => true,
        Expression::Propagate { .. } => true,
        Expression::FunctionLiteral { .. } => true,
        Expression::Call { .. } | Expression::MethodCall { .. } => true,
        Expression::Prefix { .. }
        | Expression::Infix { .. }
        | Expression::CompoundAssign { .. } => {
            model.arithmetic_plan_at(expression.span()).is_some()
                || owned_string_comparison_sensitive(expression.span(), model)
                || model
                    .float_plan_at(expression.span())
                    .is_some_and(|plan| plan.op == FloatOp::Div)
        }
        Expression::Cast { .. } => model.cast_plan_at(expression.span()).needs_check(),
        Expression::IndexAccess { .. } => {
            model.strings().index_at(expression.span()).is_some()
                || runtime_bounds(model, expression.span())
        }
        Expression::ReferenceArgument { .. } => model
            .reference_argument_at(expression.span())
            .is_some_and(|reference| {
                matches!(
                    reference.kind,
                    ReferenceArgumentKind::OwnedStringView
                        | ReferenceArgumentKind::OwnedStringBytes
                )
            }),
        Expression::Identifier(_)
        | Expression::IntegerLiteral { .. }
        | Expression::FloatLiteral { .. }
        | Expression::UnitLiteral { .. }
        | Expression::Boolean { .. }
        | Expression::StringLiteral { .. }
        | Expression::CharLiteral { .. }
        | Expression::QualifiedName { .. }
        | Expression::TraitFunction { .. }
        | Expression::AssociatedFunction { .. } => false,
        Expression::Constructor { .. }
        | Expression::StructLiteral { .. }
        | Expression::ArrayLiteral { .. }
        | Expression::TupleLiteral { .. }
        | Expression::MemberAccess { .. }
        | Expression::Assign { .. }
        | Expression::If { .. } => false,
        Expression::Match { .. } | Expression::ValueIf { .. } | Expression::LetIn { .. } => true,
    }
}

fn owned_string_comparison_sensitive(site: Span, model: &super::SemanticModel) -> bool {
    let Some((_, owned)) = model.owned_string_binding() else {
        return false;
    };
    model
        .string_comparison_operand_types(site)
        .is_some_and(|types| types.contains(&&ResolvedType::Struct(owned)))
}

fn runtime_bounds(model: &super::SemanticModel, site: Span) -> bool {
    matches!(model.bounds_site_at(site), Some(BoundsSite::Runtime { .. }))
}

fn extern_check_sensitive(model: &super::SemanticModel, site: Span) -> bool {
    model.extern_argument_check_at(site).is_some()
}

fn key(owner: Span, role: TempRole, ordinal: usize) -> TempKey {
    TempKey {
        owner,
        role,
        ordinal,
    }
}

fn uses_legacy_arithmetic_temp(site: Span, model: &super::SemanticModel) -> bool {
    model.arithmetic_plan_at(site).is_some()
        || model
            .float_plan_at(site)
            .is_some_and(|plan| plan.op == FloatOp::Div)
}

fn compound_assignment_plan(
    expression: &Expression,
    candidate: &AssignmentCandidate,
    model: &super::SemanticModel,
) -> Option<EvaluationPlan> {
    if !candidate.capture_old_value {
        return None;
    }
    let Expression::CompoundAssign { left, .. } = expression else {
        unreachable!("an old-value capture requires a compound assignment");
    };
    let request = |role, kind| EvaluationTempRequest {
        key: key(expression.span(), role, 0),
        ty: candidate.place.ty.clone(),
        kind,
    };
    let needs_address = !matches!(left.as_ref(), Expression::Identifier(_))
        || model.reference_parameter_use_at(left.span()).is_some();
    let old_role = if uses_legacy_arithmetic_temp(expression.span(), model) {
        TempRole::Legacy
    } else {
        TempRole::CompoundOldValue
    };
    Some(EvaluationPlan::CompoundAssignment {
        address: needs_address
            .then(|| request(TempRole::CompoundAddress, EvaluationTempKind::PlacePointer)),
        old_value: request(old_role, EvaluationTempKind::Value),
    })
}

/// 最大chainの主経路だけをroot→leafで集めます。添字内部へは降りません。
fn access_path<'a>(
    expression: &'a Expression,
    indices: &mut Vec<&'a Expression>,
) -> &'a Expression {
    match expression {
        Expression::SliceAccess { array, .. } => access_path(array, indices),
        Expression::MemberAccess { object, .. } => access_path(object, indices),
        Expression::IndexAccess { array, .. } => {
            let root = access_path(array, indices);
            indices.push(expression);
            root
        }
        _ => expression,
    }
}

struct EvaluationPlanner<'a> {
    model: &'a super::SemanticModel,
    facts: &'a super::bodies::BodyTable,
    body: Option<crate::types::BodyId>,
    table: EvaluationTable,
    visited_values: Vec<Span>,
    visited_aggregates: Vec<Span>,
    visited_accesses: Vec<Span>,
    visited_assignments: Vec<Span>,
    visited_matches: Vec<Span>,
}

impl EvaluationPlanner<'_> {
    fn reference_place(
        &mut self,
        place: &Expression,
        site: Span,
        operand: Option<CallOperandKey>,
        access: ReferenceAccess,
    ) -> bool {
        let (sensitive, indices) = self.access(place, false);
        let mut anchors = self.place_anchors(site, reference_anchor_role(operand), &indices);
        if operand.is_none() {
            anchors.extend(buffer_anchor(site, self.model));
        }
        self.table.insert(
            site,
            EvaluationPlan::ReferencePlace {
                operand,
                access,
                anchors,
            },
        );
        sensitive
    }

    fn place_anchors(
        &self,
        site: Span,
        role: TempRole,
        indices: &[(Span, bool)],
    ) -> Vec<PlaceCapture> {
        indices
            .iter()
            .enumerate()
            .filter(|(_, (_, sensitive))| *sensitive)
            .map(|(ordinal, (access, _))| PlaceCapture {
                anchor: PlaceAnchor {
                    access: *access,
                    ty: unique_at(&self.model.evaluation_candidates.accesses, *access)
                        .result
                        .clone(),
                },
                key: key(site, role, ordinal),
            })
            .collect()
    }

    fn plan_match(
        &mut self,
        site: Span,
        scrutinee: &Expression,
        visit_arms: impl FnOnce(&mut Self),
    ) -> bool {
        let match_site = self
            .model
            .match_at(site)
            .expect("accepted match must have MatchSite");
        self.visited_matches.push(site);
        let subject = match (match_site.mode, &match_site.subject_type, scrutinee) {
            (
                MatchMode::Observe,
                ResolvedType::Enum(enum_id),
                Expression::ReferenceArgument { access, place, .. },
            ) => {
                assert_eq!(*access, ReferenceAccess::Shared);
                let (_, indices) = self.access(place, false);
                let anchors =
                    self.place_anchors(scrutinee.span(), TempRole::ReferenceAnchor, &indices);
                MatchSubjectCapture::ObservedPlace {
                    enum_id: *enum_id,
                    access: *access,
                    anchors,
                    key: key(site, TempRole::MatchSubject, 0),
                }
            }
            (MatchMode::Observe, ResolvedType::Enum(enum_id), Expression::Identifier(_)) => {
                self.expression(scrutinee);
                let declaration = self
                    .model
                    .binding_declaration_at(scrutinee.span())
                    .expect("observed match identifier must resolve to a binding");
                let Some(ParameterPassing::Reference(access)) =
                    self.model.parameter_passing_at(declaration)
                else {
                    panic!("observed match identifier must be a reference parameter");
                };
                MatchSubjectCapture::ObservedPlace {
                    enum_id: *enum_id,
                    access,
                    anchors: Vec::new(),
                    key: key(site, TempRole::MatchSubject, 0),
                }
            }
            (MatchMode::Owned, ty, _) => {
                self.expression(scrutinee);
                MatchSubjectCapture::OwnedValue {
                    ty: ty.clone(),
                    key: key(site, TempRole::MatchSubject, 0),
                }
            }
            other => panic!("unexpected match scrutinee and mode combination: {other:?}"),
        };
        visit_arms(self);
        let arms = match_site
            .arms
            .iter()
            .map(|arm| MatchArmPlan {
                pattern: arm.pattern.clone(),
                guard: arm.guard.clone(),
                bindings: arm
                    .bindings
                    .iter()
                    .map(|binding| MatchBindingCapture {
                        declaration: binding.declaration,
                        ty: binding.ty.clone(),
                        key: key(binding.declaration, TempRole::MatchBinding, 0),
                    })
                    .collect(),
            })
            .collect();
        self.table.insert(
            site,
            EvaluationPlan::Match(MatchPlan {
                subject,
                arms,
                result_type: match_site.result_type.clone(),
            }),
        );
        true
    }

    fn block(&mut self, block: &BlockStatement) -> bool {
        let mut sensitive = false;
        for statement in &block.statements {
            sensitive |= self.statement(statement);
        }
        sensitive
    }

    fn statement(&mut self, statement: &Statement) -> bool {
        match statement {
            Statement::BorrowText {
                source,
                success,
                failure,
                ..
            } => {
                let mut sensitive = false;
                for value in source.expressions() {
                    sensitive |= self.expression(value);
                }
                sensitive |= self.block(success);
                sensitive |= self.block(failure);
                sensitive
            }
            Statement::Match {
                token,
                scrutinee,
                arms,
                close,
            } => self.plan_match(
                Span::new(token.span.start, close.end),
                scrutinee,
                |planner| {
                    for arm in arms {
                        if let Some(guard) = &arm.guard {
                            planner.expression(guard);
                        }
                        planner.block(&arm.body);
                    }
                },
            ),
            Statement::Defer { body, .. } => match body {
                DeferBody::Statement(statement) => self.statement(statement),
                DeferBody::Block(block) => self.block(block),
            },
            Statement::Let { value, .. } => self.expression(value),
            Statement::PatternLet { token, value, .. } => {
                let sensitive = self.expression(value);
                self.table
                    .requests
                    .push(pattern_let_subject_request(token.span, self.model));
                sensitive
            }
            Statement::LetElse {
                token,
                value,
                alternative,
                ..
            } => {
                let sensitive = self.expression(value) | self.block(alternative);
                self.table
                    .requests
                    .push(pattern_let_subject_request(token.span, self.model));
                sensitive
            }
            Statement::TupleLet {
                token,
                names,
                value,
            }
            | Statement::TupleAssign {
                token,
                names,
                value,
            } => {
                let sensitive = self.expression(value);
                self.table
                    .requests
                    .push(tuple_binding_request(token.span, names, self.model));
                sensitive
            }
            Statement::Return { return_value, .. } => return_value
                .as_ref()
                .is_some_and(|value| self.expression(value)),
            Statement::Expression { expression, .. } => self.expression(expression),
            Statement::While {
                condition, body, ..
            } => {
                let condition = self.expression(condition);
                let body = self.block(body);
                condition | body
            }
            Statement::ForEach {
                token,
                header,
                binding,
                source,
                body,
            } => {
                if let Some(typed) = self.model.iterator_headers.resolved.get(header) {
                    let ForEachSource::Array { expression } = source.as_ref() else {
                        unreachable!("iterator for-each requires a non-range source");
                    };
                    let plan = iterator_foreach::plan(*header, expression, typed, self.model);
                    assert_eq!(Some(plan.body), self.body);
                    let sensitive = match plan.receiver {
                        IteratorReceiverPlan::Place(_) => self.access(expression, false).0,
                        IteratorReceiverPlan::Owned(_) => self.expression(expression),
                    };
                    self.table
                        .requests
                        .extend(iterator_foreach::requests(&plan));
                    self.table.iterator_foreach.push(plan);
                    return sensitive | self.block(body);
                }
                let mut sensitive = false;
                for expression in source.expressions() {
                    sensitive |= self.expression(expression);
                }
                let site = token.span;
                let plan = foreach_plan(site, binding.legacy_identifier(), source, self.model);
                self.table.requests.extend(foreach_requests(&plan));
                self.table.foreach.push((site, plan));
                sensitive | self.block(body)
            }
            Statement::For {
                initializer,
                condition,
                update,
                body,
                ..
            } => {
                let initializer = initializer
                    .as_deref()
                    .is_some_and(|value| self.statement(value));
                let condition = condition
                    .as_ref()
                    .is_some_and(|value| self.expression(value));
                let update = update.as_ref().is_some_and(|value| self.expression(value));
                let body = self.block(body);
                initializer | condition | update | body
            }
            Statement::Break { .. } | Statement::Continue { .. } => false,
        }
    }

    fn infix_chain(&mut self, expression: &Expression) -> bool {
        enum Frame<'a> {
            Operand(&'a Expression),
            Finish(&'a Expression, &'a Expression, &'a str, &'a Expression),
        }
        let mut pending = vec![Frame::Operand(expression)];
        let mut sensitive = Vec::new();
        while let Some(frame) = pending.pop() {
            match frame {
                Frame::Operand(expression) => {
                    if let Expression::Infix {
                        left,
                        operator,
                        right,
                        ..
                    } = expression
                    {
                        pending.push(Frame::Finish(expression, left, operator, right));
                        pending.push(Frame::Operand(right));
                        pending.push(Frame::Operand(left));
                    } else {
                        sensitive.push(self.expression(expression));
                    }
                }
                Frame::Finish(expression, left, operator, right) => {
                    let right_sensitive = sensitive.pop().expect("planned right operand");
                    let left_sensitive = sensitive.pop().expect("planned left operand");
                    let float = self.model.float_plan_at(expression.span());
                    let is_new_group = matches!(operator, "==" | "!=" | "<" | "<=" | ">" | ">=")
                        || float.is_some_and(|p| {
                            matches!(p.op, FloatOp::Add | FloatOp::Sub | FloatOp::Mul)
                        });
                    if is_new_group {
                        self.values(
                            expression,
                            &[left.span(), right.span()],
                            &[left_sensitive, right_sensitive],
                        );
                    }
                    sensitive.push(
                        left_sensitive
                            || right_sensitive
                            || intrinsic_sensitive(expression, self.model),
                    );
                }
            }
        }
        sensitive.pop().expect("planned infix expression")
    }

    fn call_chain(&mut self, root: &Expression) -> bool {
        enum Frame<'a> {
            Operand(&'a Expression),
            Call(&'a Expression, &'a [Expression]),
        }
        let mut frames = vec![Frame::Operand(root)];
        let mut sensitive = Vec::new();
        while let Some(frame) = frames.pop() {
            match frame {
                Frame::Operand(expression) => {
                    if let Expression::Call {
                        function,
                        arguments,
                        ..
                    } = expression
                    {
                        assert!(
                            matches!(
                                function.as_ref(),
                                Expression::Identifier(_)
                                    | Expression::QualifiedName { .. }
                                    | Expression::TraitFunction { .. }
                                    | Expression::AssociatedFunction { .. }
                            ),
                            "accepted calls have a named callee"
                        );
                        frames.push(Frame::Call(expression, arguments));
                        frames.extend(arguments.iter().rev().map(Frame::Operand));
                    } else {
                        sensitive.push(self.expression(expression));
                    }
                }
                Frame::Call(expression, arguments) => {
                    let first = sensitive.len() - arguments.len();
                    self.values(
                        expression,
                        &arguments.iter().map(Expression::span).collect::<Vec<_>>(),
                        &sensitive[first..],
                    );
                    sensitive.truncate(first);
                    sensitive.push(true);
                }
            }
        }
        sensitive.pop().expect("planned call")
    }

    /// 全AST種別を列挙し、新しい式を暗黙にstable扱いしない。
    fn expression(&mut self, expression: &Expression) -> bool {
        let site = expression.span();
        let sensitive = match expression {
            Expression::SliceAccess { .. } => {
                unreachable!("subslice requires a reference argument")
            }
            Expression::ValueIf {
                condition,
                consequence,
                alternative,
                ..
            } => {
                self.expression(condition);
                self.expression(consequence);
                self.expression(alternative);
                true
            }
            Expression::LetIn { value, body, .. } => {
                self.expression(value);
                self.expression(body);
                true
            }
            Expression::FunctionLiteral { .. } => {
                let plan = closures::creation_plan(
                    self.body.expect("expression has a body"),
                    site,
                    self.facts,
                );
                assert!(
                    self.table.creation_at(site).is_none(),
                    "duplicate creation plan"
                );
                self.table.creations.push((site, plan));
                true
            }
            Expression::Constructor { arguments, .. } => {
                let sensitive: Vec<_> = arguments
                    .iter()
                    .map(|argument| self.expression(argument))
                    .collect();
                self.aggregate(
                    site,
                    &arguments.iter().map(Expression::span).collect::<Vec<_>>(),
                    &sensitive,
                );
                sensitive.into_iter().any(|s| s)
            }
            Expression::Identifier(_)
            | Expression::IntegerLiteral { .. }
            | Expression::FloatLiteral { .. }
            | Expression::UnitLiteral { .. }
            | Expression::Boolean { .. }
            | Expression::StringLiteral { .. }
            | Expression::CharLiteral { .. }
            | Expression::QualifiedName { .. }
            | Expression::TraitFunction { .. }
            | Expression::AssociatedFunction { .. } => false,
            Expression::ReferenceArgument { access, place, .. } => {
                let reference = self
                    .model
                    .reference_argument_at(site)
                    .expect("typed reference argument");
                assert_eq!(*access, reference.access);
                let (base, range) = match place.as_ref() {
                    Expression::SliceAccess {
                        array, start, end, ..
                    } => (array.as_ref(), Some((start.as_ref(), end.as_ref()))),
                    _ => (place.as_ref(), None),
                };
                let base = self.model.strings().byte_view_base(base).unwrap_or(base);
                let sensitive = self.reference_place(base, site, None, *access);
                if let Some((start, end)) = range {
                    self.expression(start);
                    self.expression(end);
                    let candidate = unique_at(&self.model.evaluation_candidates.subslices, site);
                    let capture = |operand: &TypedOperand, role| ValueCapture {
                        operand: operand.span,
                        ty: operand.ty.clone(),
                        key: key(site, role, 0),
                        bounds_checked: false,
                    };
                    self.table.insert(
                        site,
                        EvaluationPlan::Subslice(Box::new(crate::types::SubslicePlan {
                            base: EvaluationTempRequest {
                                key: key(site, TempRole::SubsliceBase, 0),
                                ty: candidate.base.ty.clone(),
                                kind: candidate.base_kind(),
                            },
                            start: capture(&candidate.start, TempRole::SubsliceStart),
                            end: capture(&candidate.end, TempRole::SubsliceEnd),
                            unsigned: std::array::from_fn(|ordinal| {
                                key(site, TempRole::SubsliceUnsigned, ordinal)
                            }),
                        })),
                    );
                    true
                } else {
                    sensitive
                        || matches!(
                            reference.kind,
                            ReferenceArgumentKind::OwnedStringView
                                | ReferenceArgumentKind::OwnedStringBytes
                        )
                }
            }
            Expression::Prefix { right, .. } => {
                let child = self.expression(right.innermost_prefix_operand());
                child
                    || expression
                        .prefix_chain()
                        .take_while(|node| matches!(node, Expression::Prefix { .. }))
                        .any(|node| intrinsic_sensitive(node, self.model))
            }
            Expression::Cast { operand, .. } | Expression::Propagate { operand, .. } => {
                let child = self.expression(operand);
                child || intrinsic_sensitive(expression, self.model)
            }
            Expression::Infix { .. } => self.infix_chain(expression),
            Expression::MethodCall {
                receiver,
                arguments,
                ..
            } => {
                let operand = CallOperandKey {
                    call: site,
                    index: 0,
                };
                let receiver_sensitive = match self.model.implicit_reference_at(operand) {
                    Some(reference) => {
                        self.reference_place(receiver, site, Some(operand), reference.access)
                    }
                    None => self.expression(receiver),
                };
                let sensitive: Vec<_> = std::iter::once(receiver_sensitive)
                    .chain(arguments.iter().map(|argument| self.expression(argument)))
                    .collect();
                self.values(
                    expression,
                    &expression
                        .call_operands()
                        .unwrap()
                        .map(Expression::span)
                        .collect::<Vec<_>>(),
                    &sensitive,
                );
                true
            }
            Expression::Call { .. } => self.call_chain(expression),
            Expression::ArrayLiteral { elements, .. }
            | Expression::TupleLiteral { elements, .. } => {
                let sensitive: Vec<_> = elements
                    .iter()
                    .map(|element| self.expression(element))
                    .collect();
                self.aggregate(
                    site,
                    &elements.iter().map(Expression::span).collect::<Vec<_>>(),
                    &sensitive,
                );
                sensitive.into_iter().any(|s| s)
            }
            Expression::StructLiteral { fields, .. } => {
                let sensitive: Vec<_> = fields
                    .iter()
                    .map(|(_, value)| self.expression(value))
                    .collect();
                self.aggregate(
                    site,
                    &fields
                        .iter()
                        .map(|(_, value)| value.span())
                        .collect::<Vec<_>>(),
                    &sensitive,
                );
                sensitive.into_iter().any(|s| s)
            }
            Expression::IndexAccess { .. } | Expression::MemberAccess { .. } => {
                self.access(expression, true).0
            }
            Expression::Assign { left, value, .. }
            | Expression::CompoundAssign {
                left, right: value, ..
            } => {
                // place主経路には使用しないReadAccessのslotを要求しない。
                // 添字内部は通常の値として訪問し、独立したReadAccessを保持する。
                let (place_sensitive, indices) = match left.as_ref() {
                    Expression::IndexAccess { .. } | Expression::MemberAccess { .. } => {
                        self.access(left, false)
                    }
                    Expression::Identifier(_) => (false, Vec::new()),
                    _ => panic!("accepted assignment has no place"),
                };
                let value_sensitive = self.expression(value);
                if self.model.array_assignment_at(site).is_none() {
                    let candidate = unique_at(&self.model.evaluation_candidates.assignments, site);
                    self.visited_assignments.push(site);
                    assert_eq!(candidate.place.span, left.span());
                    assert_eq!(candidate.value, value.span());
                    assert_value_type(&candidate.place.ty);
                    assert!(!matches!(candidate.place.ty, ResolvedType::Array { .. }));
                    let sensitive: Vec<_> =
                        indices.iter().filter(|(_, sensitive)| *sensitive).collect();
                    let count = sensitive
                        .len()
                        .saturating_sub(usize::from(!value_sensitive));
                    let anchors: Vec<_> = sensitive
                        .into_iter()
                        .enumerate()
                        .filter(|(ordinal, (access, _))| {
                            (*ordinal < count || runtime_bounds(self.model, *access))
                                && !(candidate.capture_old_value && *access == left.span())
                        })
                        .map(|(_, (access, _))| {
                            let typed =
                                unique_at(&self.model.evaluation_candidates.accesses, *access);
                            PlaceCapture {
                                anchor: PlaceAnchor {
                                    access: *access,
                                    ty: typed.result.clone(),
                                },
                                key: key(*access, TempRole::PlaceAnchor, 0),
                            }
                        })
                        .collect();
                    if !anchors.is_empty() {
                        self.table
                            .insert(site, EvaluationPlan::AssignmentPlace { anchors });
                    }
                    if let Some(plan) = compound_assignment_plan(expression, candidate, self.model)
                    {
                        self.table.insert(site, plan);
                    }
                }
                place_sensitive || value_sensitive
            }
            Expression::If {
                condition,
                consequence,
                alternative,
                ..
            } => {
                let condition = self.expression(condition);
                let consequence = self.block(consequence);
                let alternative = alternative.as_ref().is_some_and(|block| self.block(block));
                condition | consequence | alternative
            }
            Expression::Match {
                scrutinee, arms, ..
            } => self.plan_match(site, scrutinee, |planner| {
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        planner.expression(guard);
                    }
                    planner.expression(&arm.body);
                }
            }),
        };
        sensitive || extern_check_sensitive(self.model, site)
    }

    fn values(&mut self, expression: &Expression, spans: &[Span], sensitive: &[bool]) {
        let site = expression.span();
        let candidate = unique_at(&self.model.evaluation_candidates.values, site);
        self.visited_values.push(site);
        let operands = value_operands(site, candidate, self.model);
        assert_eq!(
            operands
                .iter()
                .map(|operand| operand.span)
                .collect::<Vec<_>>(),
            spans
        );
        assert_eq!(operands.len(), sensitive.len());
        let mut captures = Vec::new();
        let mut pending = None;
        for (index, (operand, &sensitive)) in operands.into_iter().zip(sensitive).enumerate() {
            if matches!(operand.ty, ResolvedType::CCallback { .. }) {
                continue;
            }
            let call_operand = method_operand(expression, index);
            let reference = operand_reference(self.model, call_operand, operand.span);
            if reference.is_some_and(|reference| {
                !matches!(
                    reference.kind,
                    ReferenceArgumentKind::Address | ReferenceArgumentKind::OwnedStringView
                )
            }) {
                assert_slice_type(&operand.ty);
            } else if operand.ty != ResolvedType::StrView {
                assert_value_type(&operand.ty);
            }
            if candidate.required_left_capture() == Some(operand.span) {
                captures.push(operand_capture(operand, call_operand, reference));
            } else if ordered_operand_sensitive(call_operand, reference, sensitive)
                && let Some((prior, key, reference)) =
                    pending.replace((operand, call_operand, reference))
            {
                captures.push(operand_capture(prior, key, reference));
            }
        }
        if !captures.is_empty() {
            self.table
                .insert(site, EvaluationPlan::OrderedValues { captures });
        }
    }

    fn aggregate(&mut self, site: Span, spans: &[Span], sensitive: &[bool]) {
        let candidate = unique_at(&self.model.evaluation_candidates.aggregates, site);
        self.visited_aggregates.push(site);
        assert_eq!(
            candidate
                .members
                .iter()
                .map(|member| member.span)
                .collect::<Vec<_>>(),
            spans
        );
        assert_value_type(&candidate.ty);
        for member in &candidate.members {
            assert_value_type(&member.ty);
        }
        if matches!(candidate.ty, ResolvedType::Tuple(_))
            || sensitive.iter().filter(|s| **s).count() >= 2
        {
            self.ensure_aggregate(site);
        }
    }

    fn ensure_aggregate(&mut self, site: Span) {
        if self
            .table
            .plans_at(site)
            .iter()
            .any(|plan| matches!(plan, EvaluationPlan::OrderedAggregate { .. }))
        {
            return;
        }
        let candidate = unique_at(&self.model.evaluation_candidates.aggregates, site);
        // 同じliteralの既存構築slotだけを再利用する。親や兄弟のslotへ併合しない。
        let legacy = self
            .model
            .array_literal_value_at(site)
            .map(|plan| &plan.ty)
            .or_else(|| {
                self.model
                    .array_assignment_sites()
                    .iter()
                    .find(|(_, plan)| plan.literal == Some(site))
                    .map(|(_, plan)| &plan.ty)
            });
        let role = if let Some(ty) = legacy {
            assert_eq!(ty, &candidate.ty);
            TempRole::Legacy
        } else {
            TempRole::AggregateValue
        };
        self.table.insert(
            site,
            EvaluationPlan::OrderedAggregate {
                ty: candidate.ty.clone(),
                key: key(site, role, 0),
            },
        );
    }

    /// 最大chainを一度だけ訪問し、rootの構築と各indexの独立した子計画を保つ。
    fn access(&mut self, expression: &Expression, read: bool) -> (bool, Vec<(Span, bool)>) {
        let site = expression.span();
        let mut accesses = Vec::new();
        let root = access_path(expression, &mut accesses);
        let root_sensitive = self.expression(root);
        let mut indices = Vec::new();
        let mut runtime_index_sensitive = false;
        for access in accesses {
            let Expression::IndexAccess { array, index, .. } = access else {
                unreachable!()
            };
            let typed = unique_at(&self.model.evaluation_candidates.accesses, access.span());
            self.visited_accesses.push(access.span());
            assert_eq!(typed.array.span, array.span());
            assert_eq!(typed.index.span, index.span());
            if matches!(typed.array.ty, ResolvedType::Slice { .. }) {
                assert_slice_type(&typed.array.ty);
            } else if typed.array.ty != ResolvedType::StrView {
                assert_value_type(&typed.array.ty);
            }
            assert_value_type(&typed.index.ty);
            assert_value_type(&typed.result);
            match &typed.array.ty {
                ResolvedType::Array { element, .. } | ResolvedType::Slice { element, .. } => {
                    assert_eq!(element.as_ref(), &typed.result)
                }
                ResolvedType::Str | ResolvedType::StrView => assert!(typed.result.is_integer()),
                ResolvedType::Struct(_)
                    if self.model.strings().index_at(access.span()).is_some() =>
                {
                    assert!(typed.result.is_integer());
                }
                ResolvedType::Struct(_) => {
                    assert_eq!(
                        self.model.buffer_element(&typed.array.ty).as_ref(),
                        Some(&typed.result)
                    );
                    assert!(matches!(
                        self.model.bounds_site_at(access.span()),
                        Some(BoundsSite::Runtime { length: BoundsLength::Buffer(base), .. })
                            if *base == array.span()
                    ));
                }
                _ => panic!("index base is neither an array nor a str"),
            }
            assert!(typed.index.ty.is_integer());
            let sensitive = self.expression(index);
            let runtime = runtime_bounds(self.model, access.span());
            runtime_index_sensitive |= runtime && sensitive;
            indices.push((access.span(), sensitive || runtime));
        }
        let index_count = indices.iter().filter(|(_, sensitive)| *sensitive).count();
        let runtime = indices
            .iter()
            .any(|(site, _)| runtime_bounds(self.model, *site));
        // `str` の添字は範囲外で停止する。chainの末尾にしか現れないので、chain全体を感受的にする。
        let string_index = intrinsic_sensitive(expression, self.model);
        // literal rootの評価がindexと競合するときも、安定したstorageから射影する。
        if (runtime || root_sensitive && index_count > 0)
            && matches!(
                root,
                Expression::StructLiteral { .. } | Expression::ArrayLiteral { .. }
            )
        {
            self.ensure_aggregate(root.span());
        }
        let backed = self.model.call_result_at(site).is_some()
            || self
                .table
                .plans_at(root.span())
                .iter()
                .any(|plan| matches!(plan, EvaluationPlan::OrderedAggregate { .. }));
        if read
            && (backed
                || index_count + usize::from(root_sensitive) >= 2
                || runtime && (indices.len() > 1 || runtime_index_sensitive))
        {
            let last_sensitive = indices.iter().rposition(|(_, sensitive)| *sensitive);
            let captures = indices
                .iter()
                .enumerate()
                .filter(|(ordinal, (site, sensitive))| {
                    *sensitive
                        && (Some(*ordinal) < last_sensitive
                            || runtime_bounds(self.model, *site) && *ordinal + 1 < indices.len())
                })
                .map(|(ordinal, (access, _))| {
                    let typed = unique_at(&self.model.evaluation_candidates.accesses, *access);
                    ValueCapture {
                        operand: typed.index.span,
                        ty: typed.index.ty.clone(),
                        key: key(site, TempRole::AccessIndex, ordinal),
                        bounds_checked: runtime_bounds(self.model, *access),
                    }
                })
                .collect();
            // 空indicesはmember-onlyを含むroot backing/prefix統合の指示でもある。
            self.table
                .insert(site, EvaluationPlan::ReadAccess { indices: captures });
        }
        (root_sensitive || index_count > 0 || string_index, indices)
    }
}

/// 不変条件検査用のAST位置索引です。型・scopeの再解決は行いません。
#[cfg(test)]
fn expressions(functions: &[crate::ast::FunctionDef]) -> Vec<&Expression> {
    functions
        .iter()
        .flat_map(|function| body_expressions(&function.body))
        .collect()
}

pub(crate) fn body_foreach_loops(body: &BlockStatement) -> Vec<&Statement> {
    let mut result = Vec::new();
    walk_body(body, &mut |node| {
        if let BodyNode::Statement(statement @ Statement::ForEach { .. }) = node {
            result.push(statement);
        }
    });
    result
}

pub(crate) fn body_text_borrows(body: &BlockStatement) -> Vec<&Statement> {
    let mut result = Vec::new();
    walk_body(body, &mut |node| {
        if let BodyNode::Statement(statement @ Statement::BorrowText { .. }) = node {
            result.push(statement);
        }
    });
    result
}

pub(crate) fn body_expressions(body: &BlockStatement) -> Vec<&Expression> {
    let mut result = Vec::new();
    walk_body(body, &mut |node| {
        if let BodyNode::Expression(expression) = node {
            result.push(expression);
        }
    });
    result
}

pub(super) enum BodyNode<'a> {
    Statement(&'a Statement),
    Expression(&'a Expression),
}

pub(super) fn walk_body<'a>(body: &'a BlockStatement, visit: &mut impl FnMut(BodyNode<'a>)) {
    for statement in &body.statements {
        walk_node(BodyNode::Statement(statement), visit);
    }
}

pub(super) fn walk_node<'a>(node: BodyNode<'a>, visit: &mut impl FnMut(BodyNode<'a>)) {
    walk_node_pruned(node, &mut |node| {
        visit(node);
        true
    });
}

pub(super) fn walk_node_pruned<'a>(
    node: BodyNode<'a>,
    visit: &mut impl FnMut(BodyNode<'a>) -> bool,
) {
    fn block<'a>(value: &'a BlockStatement, result: &mut impl FnMut(BodyNode<'a>) -> bool) {
        for value in &value.statements {
            statement(value, result);
        }
    }
    fn statement<'a>(value: &'a Statement, result: &mut impl FnMut(BodyNode<'a>) -> bool) {
        if !result(BodyNode::Statement(value)) {
            return;
        }
        match value {
            Statement::BorrowText {
                source,
                success,
                failure,
                ..
            } => {
                for value in source.expressions() {
                    expression(value, result);
                }
                block(success, result);
                block(failure, result);
            }
            Statement::Match {
                scrutinee, arms, ..
            } => {
                expression(scrutinee, result);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        expression(guard, result);
                    }
                    block(&arm.body, result);
                }
            }
            Statement::Defer { body, .. } => match body {
                DeferBody::Statement(value) => statement(value, result),
                DeferBody::Block(value) => block(value, result),
            },
            Statement::Let { value, .. }
            | Statement::PatternLet { value, .. }
            | Statement::TupleLet { value, .. }
            | Statement::TupleAssign { value, .. } => expression(value, result),
            Statement::LetElse {
                value, alternative, ..
            } => {
                expression(value, result);
                block(alternative, result);
            }
            Statement::Return { return_value, .. } => {
                if let Some(value) = return_value {
                    expression(value, result);
                }
            }
            Statement::Expression {
                expression: value, ..
            } => expression(value, result),
            Statement::While {
                condition, body, ..
            } => {
                expression(condition, result);
                block(body, result);
            }
            Statement::ForEach { source, body, .. } => {
                for value in source.expressions() {
                    expression(value, result);
                }
                block(body, result);
            }
            Statement::For {
                initializer,
                condition,
                update,
                body,
                ..
            } => {
                if let Some(value) = initializer {
                    statement(value, result);
                }
                if let Some(value) = condition {
                    expression(value, result);
                }
                if let Some(value) = update {
                    expression(value, result);
                }
                block(body, result);
            }
            Statement::Break { .. } | Statement::Continue { .. } => {}
        }
    }
    fn expression<'a>(value: &'a Expression, result: &mut impl FnMut(BodyNode<'a>) -> bool) {
        if !result(BodyNode::Expression(value)) {
            return;
        }
        match value {
            Expression::ValueIf {
                condition,
                consequence,
                alternative,
                ..
            } => {
                expression(condition, result);
                expression(consequence, result);
                expression(alternative, result);
            }
            Expression::LetIn { value, body, .. } => {
                expression(value, result);
                expression(body, result);
            }
            Expression::FunctionLiteral { .. } => {}
            Expression::Constructor { arguments, .. } => {
                for argument in arguments {
                    expression(argument, result);
                }
            }
            Expression::Identifier(_)
            | Expression::IntegerLiteral { .. }
            | Expression::FloatLiteral { .. }
            | Expression::UnitLiteral { .. }
            | Expression::Boolean { .. }
            | Expression::StringLiteral { .. }
            | Expression::CharLiteral { .. }
            | Expression::QualifiedName { .. }
            | Expression::TraitFunction { .. }
            | Expression::AssociatedFunction { .. } => {}
            Expression::ReferenceArgument { place, .. } => expression(place, result),
            Expression::Prefix { right, .. } => {
                for operand in right.prefix_chain() {
                    if !matches!(operand, Expression::Prefix { .. }) {
                        expression(operand, result);
                        break;
                    }
                    if !result(BodyNode::Expression(operand)) {
                        break;
                    }
                }
            }
            Expression::Cast { operand, .. } | Expression::Propagate { operand, .. } => {
                expression(operand, result)
            }
            Expression::Infix { left, right, .. } => {
                let mut pending = vec![right.as_ref(), left.as_ref()];
                while let Some(operand) = pending.pop() {
                    if let Expression::Infix { left, right, .. } = operand {
                        if result(BodyNode::Expression(operand)) {
                            pending.push(right);
                            pending.push(left);
                        }
                    } else {
                        expression(operand, result);
                    }
                }
            }
            Expression::Call {
                function,
                arguments,
                ..
            }
            | Expression::MethodCall {
                receiver: function,
                arguments,
                ..
            } => {
                expression(function, result);
                for argument in arguments {
                    expression(argument, result);
                }
            }
            Expression::StructLiteral { fields, .. } => {
                for (_, value) in fields {
                    expression(value, result);
                }
            }
            Expression::ArrayLiteral { elements, .. }
            | Expression::TupleLiteral { elements, .. } => {
                for element in elements {
                    expression(element, result);
                }
            }
            Expression::MemberAccess { object, .. } => expression(object, result),
            Expression::IndexAccess { array, index, .. } => {
                expression(array, result);
                expression(index, result);
            }
            Expression::SliceAccess {
                array, start, end, ..
            } => {
                expression(array, result);
                expression(start, result);
                expression(end, result);
            }
            Expression::Assign { left, value, .. } => {
                expression(left, result);
                expression(value, result);
            }
            Expression::CompoundAssign { left, right, .. } => {
                expression(left, result);
                expression(right, result);
            }
            Expression::If {
                condition,
                consequence,
                alternative,
                ..
            } => {
                expression(condition, result);
                block(consequence, result);
                if let Some(value) = alternative {
                    block(value, result);
                }
            }
            Expression::Match {
                scrutinee, arms, ..
            } => {
                expression(scrutinee, result);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        expression(guard, result);
                    }
                    expression(&arm.body, result);
                }
            }
        }
    }
    match node {
        BodyNode::Statement(value) => statement(value, visit),
        BodyNode::Expression(value) => expression(value, visit),
    }
}

fn is_access_base(site: Span, expressions: &[&Expression]) -> bool {
    expressions.iter().any(|expression| match expression {
        Expression::SliceAccess { array, .. } => array.span() == site,
        Expression::MemberAccess { object, .. } => object.span() == site,
        Expression::IndexAccess { array, .. } => array.span() == site,
        _ => false,
    })
}

fn assert_slice_type(ty: &ResolvedType) {
    let ResolvedType::Slice { element, .. } = ty else {
        panic!("slice descriptor requires a slice type");
    };
    assert_ne!(**element, ResolvedType::Unit);
    assert_value_type(element);
}

fn assert_temp_type(request: &EvaluationTempRequest) {
    if matches!(
        request.key.role,
        TempRole::OperandValue | TempRole::SubsliceBase | TempRole::PropagationValue
    ) && request.ty == ResolvedType::StrView
    {
        assert_eq!(request.kind, EvaluationTempKind::Value);
    } else if request.key.role == TempRole::SliceDescriptor
        || request.key.role == TempRole::SubsliceBase
            && matches!(request.ty, ResolvedType::Slice { .. })
        || matches!(
            request.key.role,
            TempRole::PropagationValue | TempRole::IteratorProjectionBase
        ) && matches!(request.ty, ResolvedType::Slice { .. })
    {
        assert_eq!(request.kind, EvaluationTempKind::Value);
        assert_slice_type(&request.ty);
    } else {
        assert_value_type(&request.ty);
    }
}

fn assert_value_type(ty: &ResolvedType) {
    match ty {
        ResolvedType::StrView
        | ResolvedType::Slice { .. }
        | ResolvedType::CCallback { .. }
        | ResolvedType::Unknown
        | ResolvedType::OpaqueParameter { .. } => {
            panic!("evaluation storage requires a resolved value type")
        }
        ResolvedType::Function {
            parameters,
            return_type,
        } => {
            for parameter in parameters {
                assert_ne!(*parameter, ResolvedType::Unit);
                assert_value_type(parameter);
            }
            assert_value_type(return_type);
        }
        ResolvedType::Tuple(elements) => {
            assert!(elements.len() >= 2);
            for element in elements {
                assert_value_type(element);
            }
        }
        ResolvedType::Array { element, length } => {
            assert!(*length > 0);
            assert_value_type(element);
        }
        ResolvedType::OpaqueHandle(_)
        | ResolvedType::Unit
        | ResolvedType::Bool
        | ResolvedType::Int { .. }
        | ResolvedType::CInt(_)
        | ResolvedType::Float(_)
        | ResolvedType::Str
        | ResolvedType::Char
        | ResolvedType::Struct(_)
        | ResolvedType::Enum(_) => {}
    }
}

fn tuple_binding_request(
    site: Span,
    names: &[Identifier],
    model: &super::SemanticModel,
) -> EvaluationTempRequest {
    EvaluationTempRequest {
        key: TempKey {
            owner: site,
            role: TempRole::TupleBinding,
            ordinal: 0,
        },
        ty: ResolvedType::Tuple(
            names
                .iter()
                .map(|name| {
                    let declaration = model
                        .binding_declaration_at(name.token.span)
                        .unwrap_or(name.token.span);
                    model.resolved_type_at(declaration).clone()
                })
                .collect(),
        ),
        kind: EvaluationTempKind::Value,
    }
}

fn pattern_let_subject_request(site: Span, model: &super::SemanticModel) -> EvaluationTempRequest {
    EvaluationTempRequest {
        key: TempKey {
            owner: site,
            role: TempRole::PatternLetSubject,
            ordinal: 0,
        },
        ty: model.resolved_type_at(site).clone(),
        kind: EvaluationTempKind::Value,
    }
}

fn reference_pointer_kind(access: ReferenceAccess) -> EvaluationTempKind {
    match access {
        ReferenceAccess::Shared => EvaluationTempKind::ReadOnlyPlacePointer,
        ReferenceAccess::Mutable => EvaluationTempKind::PlacePointer,
    }
}

fn operand_capture(
    operand: TypedOperand,
    call_operand: Option<CallOperandKey>,
    reference: Option<&ReferenceArgument>,
) -> OperandCapture {
    let storage = |role| operand_temp_key(call_operand, operand.span, role);
    let reference =
        reference.filter(|reference| reference.kind != ReferenceArgumentKind::OwnedStringView);
    match reference {
        Some(reference) if reference.kind != ReferenceArgumentKind::Address => {
            OperandCapture::SliceDescriptor {
                argument: operand.span,
                ty: operand.ty,
                kind: reference.kind,
                key: storage(TempRole::SliceDescriptor),
                call_operand,
            }
        }
        Some(reference) => OperandCapture::ReferenceAddress {
            argument: operand.span,
            ty: operand.ty,
            access: reference.access,
            key: storage(TempRole::ReferenceAddress),
            call_operand,
        },
        None => OperandCapture::Value {
            value: ValueCapture {
                key: storage(TempRole::OperandValue),
                operand: operand.span,
                ty: operand.ty,
                bounds_checked: false,
            },
            call_operand,
        },
    }
}

fn plan_requests(plan: &EvaluationPlan) -> Vec<EvaluationTempRequest> {
    let value = |capture: &ValueCapture| EvaluationTempRequest {
        key: capture.key,
        // 境界検査を通した添字は検査関数の戻り値（u64）を退避する
        ty: if capture.bounds_checked {
            ResolvedType::Int {
                width: IntWidth::W64,
                signed: false,
            }
        } else {
            capture.ty.clone()
        },
        kind: EvaluationTempKind::Value,
    };
    match plan {
        EvaluationPlan::OrderedValues { captures } => captures
            .iter()
            .map(|capture| match capture {
                OperandCapture::Value { value: capture, .. } => value(capture),
                OperandCapture::SliceDescriptor { ty, key, .. } => EvaluationTempRequest {
                    key: *key,
                    ty: ty.clone(),
                    kind: EvaluationTempKind::Value,
                },
                OperandCapture::ReferenceAddress {
                    ty, access, key, ..
                } => EvaluationTempRequest {
                    key: *key,
                    ty: ty.clone(),
                    kind: reference_pointer_kind(*access),
                },
            })
            .collect(),
        EvaluationPlan::Subslice(plan) => std::iter::once(plan.base.clone())
            .chain([value(&plan.start), value(&plan.end)])
            .chain(plan.unsigned.iter().map(|key| EvaluationTempRequest {
                key: *key,
                ty: ResolvedType::Int {
                    width: IntWidth::W64,
                    signed: false,
                },
                kind: EvaluationTempKind::Value,
            }))
            .collect(),
        EvaluationPlan::ReadAccess { indices } => indices.iter().map(value).collect(),
        EvaluationPlan::OrderedAggregate { ty, key } => vec![EvaluationTempRequest {
            key: *key,
            ty: ty.clone(),
            kind: EvaluationTempKind::Value,
        }],
        EvaluationPlan::ReferencePlace {
            access, anchors, ..
        } => anchors
            .iter()
            .map(|capture| EvaluationTempRequest {
                key: capture.key,
                ty: capture.anchor.ty.clone(),
                kind: reference_pointer_kind(*access),
            })
            .collect(),
        EvaluationPlan::AssignmentPlace { anchors } => anchors
            .iter()
            .map(|capture| EvaluationTempRequest {
                key: capture.key,
                ty: capture.anchor.ty.clone(),
                kind: EvaluationTempKind::PlacePointer,
            })
            .collect(),
        EvaluationPlan::CompoundAssignment { address, old_value } => address
            .iter()
            .chain((old_value.key.role != TempRole::Legacy).then_some(old_value))
            .cloned()
            .collect(),
        EvaluationPlan::Match(plan) => match_plan_requests(plan),
    }
}

fn foreach_plan(
    site: Span,
    binding: &Identifier,
    source: &ForEachSource,
    model: &super::SemanticModel,
) -> ForEachPlan {
    let ty = unique_at(model.foreach_sources(), site).clone();
    let binding_type = model.resolved_type_at(binding.token.span).clone();
    let source = match source {
        ForEachSource::Range { step, .. } => {
            assert!(ty.is_integer());
            assert_eq!(binding_type, ty);
            ForEachSourcePlan::Range {
                ty,
                current: key(site, TempRole::ForEachCurrent, 0),
                end: key(site, TempRole::ForEachEnd, 0),
                stride: key(site, TempRole::ForEachStride, 0),
                check_zero: step
                    .as_deref()
                    .is_some_and(|step| super::typing::eval_integer_const(step).is_none()),
            }
        }
        ForEachSource::Array { .. } if model.is_text_foreach_source(&ty) => {
            assert_eq!(binding_type, ResolvedType::Char);
            ForEachSourcePlan::Text {
                snapshot: key(site, TempRole::ForEachArray, 0),
                index: key(site, TempRole::ForEachIndex, 0),
            }
        }
        ForEachSource::Array { .. } if matches!(ty, ResolvedType::Struct(_)) => {
            assert_eq!(model.buffer_element(&ty).as_ref(), Some(&binding_type));
            ForEachSourcePlan::Buffer {
                ty,
                snapshot: key(site, TempRole::ForEachArray, 0),
                index: key(site, TempRole::ForEachIndex, 0),
            }
        }
        ForEachSource::Array { .. } => {
            let (ResolvedType::Array { element, .. } | ResolvedType::Slice { element, .. }) = &ty
            else {
                panic!("for-each requires a concrete array or slice type")
            };
            assert_eq!(&binding_type, element.as_ref());
            let index = key(site, TempRole::ForEachIndex, 0);
            if matches!(ty, ResolvedType::Slice { .. }) {
                ForEachSourcePlan::Slice {
                    element: binding_type.clone(),
                    index,
                }
            } else {
                ForEachSourcePlan::Array {
                    ty,
                    snapshot: key(site, TempRole::ForEachArray, 0),
                    index,
                }
            }
        }
    };
    ForEachPlan {
        binding: ValueCapture {
            operand: binding.token.span,
            ty: binding_type,
            key: key(binding.token.span, TempRole::ForEachBinding, 0),
            bounds_checked: false,
        },
        source,
    }
}

fn foreach_requests(plan: &ForEachPlan) -> Vec<EvaluationTempRequest> {
    let value = |key, ty: &ResolvedType| EvaluationTempRequest {
        key,
        ty: ty.clone(),
        kind: EvaluationTempKind::Value,
    };
    let mut requests = match &plan.source {
        ForEachSourcePlan::Text { snapshot, index } => vec![
            value(*snapshot, &ResolvedType::Str),
            value(
                *index,
                &ResolvedType::Int {
                    width: IntWidth::W64,
                    signed: true,
                },
            ),
        ],
        ForEachSourcePlan::Range {
            ty,
            current,
            end,
            stride,
            ..
        } => [*current, *end, *stride]
            .into_iter()
            .map(|key| value(key, ty))
            .collect(),
        // スライスの長さは符号付きなので、比較で符号が混ざらないようにそろえる。
        ForEachSourcePlan::Slice { index, .. } => vec![value(
            *index,
            &ResolvedType::Int {
                width: IntWidth::W64,
                signed: true,
            },
        )],
        ForEachSourcePlan::Array {
            ty,
            snapshot,
            index,
        }
        | ForEachSourcePlan::Buffer {
            ty,
            snapshot,
            index,
        } => vec![
            value(*snapshot, ty),
            value(
                *index,
                &ResolvedType::Int {
                    width: IntWidth::W64,
                    signed: false,
                },
            ),
        ],
    };
    requests.push(value(plan.binding.key, &plan.binding.ty));
    requests
}

fn match_plan_requests(plan: &MatchPlan) -> Vec<EvaluationTempRequest> {
    let mut requests = Vec::new();
    match &plan.subject {
        MatchSubjectCapture::OwnedValue { ty, key } => {
            requests.push(EvaluationTempRequest {
                key: *key,
                ty: ty.clone(),
                kind: EvaluationTempKind::Value,
            });
        }
        MatchSubjectCapture::ObservedPlace {
            enum_id,
            access,
            anchors,
            key,
        } => {
            for capture in anchors {
                requests.push(EvaluationTempRequest {
                    key: capture.key,
                    ty: capture.anchor.ty.clone(),
                    kind: reference_pointer_kind(*access),
                });
            }
            requests.push(EvaluationTempRequest {
                key: *key,
                ty: ResolvedType::Enum(*enum_id),
                kind: EvaluationTempKind::ReadOnlyPlacePointer,
            });
        }
    }
    for binding in plan.arms.iter().flat_map(|arm| &arm.bindings) {
        requests.push(EvaluationTempRequest {
            key: binding.key,
            ty: binding.ty.clone(),
            kind: EvaluationTempKind::Value,
        });
    }
    requests
}

impl EvaluationTable {
    fn insert(&mut self, site: Span, plan: EvaluationPlan) {
        self.requests.extend(
            plan_requests(&plan)
                .into_iter()
                .filter(|request| request.key.role != TempRole::Legacy),
        );
        if let Some((_, plans)) = self.entries.iter_mut().find(|(owner, _)| *owner == site) {
            assert!(
                !plans
                    .iter()
                    .any(|other| std::mem::discriminant(other) == std::mem::discriminant(&plan)),
                "duplicate evaluation plan role"
            );
            plans.push(plan);
        } else {
            self.entries.push((site, vec![plan]));
        }
    }

    /// 必要なplanとrequestをまとめて落としても通過させない。
    /// 感受性は子のORなので、型を再解決せず同じAST内のintrinsic site包含から検査できる。
    #[cfg(test)]
    fn validate_completeness(&self, expressions: &[&Expression], model: &super::SemanticModel) {
        let intrinsic = intrinsic_sensitive_spans(expressions, model);
        let sensitive = |site: Span| {
            intrinsic
                .iter()
                .any(|child| site.start <= child.start && child.end <= site.end)
        };
        self.validate_completeness_with(expressions, &[], model, &sensitive);
    }

    fn validate_completeness_with(
        &self,
        expressions: &[&Expression],
        statement_matches: &[(Span, &Statement)],
        model: &super::SemanticModel,
        sensitive: &impl Fn(Span) -> bool,
    ) {
        let mut expressions_by_span = HashMap::with_capacity(expressions.len());
        for &expression in expressions {
            expressions_by_span
                .entry(expression.span())
                .or_insert(expression);
        }
        let expression_at = |site| *expressions_by_span.get(&site).expect("evaluation AST site");
        for (site, _) in &model.evaluation_candidates.subslices {
            assert!(
                self.plans_at(*site)
                    .iter()
                    .any(|plan| matches!(plan, EvaluationPlan::Subslice(_))),
                "missing subslice evaluation plan"
            );
        }
        for (site, candidate) in &model.evaluation_candidates.values {
            let expression = expression_at(*site);
            let mut expected: Vec<_> = value_operands(*site, candidate, model)
                .into_iter()
                .enumerate()
                .filter_map(|(index, operand)| {
                    let key = method_operand(expression, index);
                    let reference = operand_reference(model, key, operand.span);
                    ordered_operand_sensitive(key, reference, sensitive(operand.span))
                        .then_some((key, operand.span))
                })
                .collect();
            expected.pop();
            if let Some(left) = candidate.required_left_capture() {
                expected = vec![(None, left)];
            }
            let actual = self
                .plans_at(*site)
                .iter()
                .find_map(|plan| match plan {
                    EvaluationPlan::OrderedValues { captures } => Some(
                        captures
                            .iter()
                            .map(|capture| (capture.call_operand(), capture.operand()))
                            .collect::<Vec<_>>(),
                    ),
                    _ => None,
                })
                .unwrap_or_default();
            assert_eq!(
                actual, expected,
                "missing or unnecessary ordered value captures at {site:?}"
            );
        }
        let chains: Vec<_> = expressions
            .iter()
            .filter(|expression| {
                matches!(
                    expression,
                    Expression::IndexAccess { .. } | Expression::MemberAccess { .. }
                ) && !is_access_base(expression.span(), expressions)
            })
            .map(|expression| {
                let mut path = Vec::new();
                let root = access_path(expression, &mut path);
                (expression.span(), root.span(), path)
            })
            .collect();
        for (site, candidate) in &model.evaluation_candidates.aggregates {
            let needed = matches!(candidate.ty, ResolvedType::Tuple(_)) || candidate
                .members
                .iter()
                .filter(|member| sensitive(member.span))
                .count()
                >= 2
                || chains.iter().any(|(_, root, path)| {
                    *root == *site
                        && path.iter().any(|access| {
                            runtime_bounds(model, access.span())
                                || sensitive(*root)
                                    && matches!(access, Expression::IndexAccess { index, .. } if sensitive(index.span()))
                        })
                });
            assert_eq!(
                self.plans_at(*site)
                    .iter()
                    .any(|plan| matches!(plan, EvaluationPlan::OrderedAggregate { .. })),
                needed,
                "missing or unnecessary aggregate backing at {site:?}"
            );
        }
        for (site, root, path) in chains {
            let place = self.iterator_foreach.iter().any(|plan| {
                plan.expression == site && matches!(plan.receiver, IteratorReceiverPlan::Place(_))
            }) || expressions.iter().any(|expression| match expression {
                Expression::Assign { left, .. } | Expression::CompoundAssign { left, .. } => {
                    left.span() == site
                }
                Expression::ReferenceArgument { place, .. } => place.span() == site,
                Expression::MethodCall { receiver, .. } => {
                    receiver.span() == site
                        && model
                            .implicit_reference_at(method_operand(expression, 0).unwrap())
                            .is_some()
                }
                _ => false,
            });
            let stages: Vec<_> = path
                .iter()
                .enumerate()
                .filter_map(|(ordinal, expression)| match expression {
                    Expression::IndexAccess { index, .. }
                        if sensitive(index.span()) || runtime_bounds(model, expression.span()) =>
                    {
                        Some((
                            ordinal,
                            index.span(),
                            runtime_bounds(model, expression.span()),
                        ))
                    }
                    Expression::IndexAccess { .. } => None,
                    _ => unreachable!(),
                })
                .collect();
            let backed = model.call_result_at(site).is_some()
                || self
                    .plans_at(root)
                    .iter()
                    .any(|plan| matches!(plan, EvaluationPlan::OrderedAggregate { .. }));
            let runtime_needs_plan = stages
                .iter()
                .any(|(_, index, runtime)| *runtime && (path.len() > 1 || sensitive(*index)));
            let needed = !place
                && (backed
                    || stages.len() + usize::from(sensitive(root)) >= 2
                    || runtime_needs_plan);
            let expected: Vec<_> = stages
                .iter()
                .enumerate()
                .filter(|(position, (ordinal, _, runtime))| {
                    *position + 1 < stages.len() || *runtime && *ordinal + 1 < path.len()
                })
                .map(|(_, stage)| *stage)
                .collect();
            let actual = self.plans_at(site).iter().find_map(|plan| match plan {
                EvaluationPlan::ReadAccess { indices } => Some(
                    indices
                        .iter()
                        .map(|capture| {
                            (capture.key.ordinal, capture.operand, capture.bounds_checked)
                        })
                        .collect::<Vec<_>>(),
                ),
                _ => None,
            });
            assert_eq!(
                actual.is_some(),
                needed,
                "missing or unnecessary maximal read plan at {site:?}"
            );
            if let Some(actual) = actual {
                assert_eq!(actual, expected, "missing read index capture");
            }
        }
        for (site, owner, _) in &model.references.arguments {
            let owner_expression = expression_at(*owner);
            let expression = if owner == site
                && matches!(owner_expression, Expression::ReferenceArgument { .. })
            {
                owner_expression
            } else {
                owner_expression
                    .call_operands()
                    .and_then(|mut operands| operands.find(|operand| operand.span() == *site))
                    .expect("reference must be a direct call operand")
            };
            self.validate_reference_completeness(expression, None, model, sensitive);
        }
        for (operand, _) in &model.references.implicit_arguments {
            self.validate_reference_completeness(
                expression_at(operand.call),
                Some(*operand),
                model,
                sensitive,
            );
        }
        for (site, candidate) in &model.evaluation_candidates.assignments {
            let expression = expression_at(candidate.place.span);
            let mut path = Vec::new();
            access_path(expression, &mut path);
            let mut expected: Vec<_> = path
                .into_iter()
                .filter(|access| match access {
                    Expression::IndexAccess { index, .. } => {
                        sensitive(index.span()) || runtime_bounds(model, access.span())
                    }
                    _ => unreachable!(),
                })
                .map(Expression::span)
                .collect();
            if !sensitive(candidate.value)
                && expected
                    .last()
                    .is_some_and(|site| !runtime_bounds(model, *site))
            {
                expected.pop();
            }
            if candidate.capture_old_value && expected.last() == Some(&candidate.place.span) {
                expected.pop();
            }
            let actual = self
                .plans_at(*site)
                .iter()
                .find_map(|plan| match plan {
                    EvaluationPlan::AssignmentPlace { anchors } => Some(
                        anchors
                            .iter()
                            .map(|capture| capture.anchor.access)
                            .collect::<Vec<_>>(),
                    ),
                    _ => None,
                })
                .unwrap_or_default();
            assert_eq!(
                actual, expected,
                "missing or unnecessary place anchors at {site:?}"
            );
            assert_eq!(
                self.plans_at(*site)
                    .iter()
                    .find(|plan| plan.kind() == EvaluationPlanKind::CompoundAssignment),
                compound_assignment_plan(expression_at(*site), candidate, model).as_ref(),
                "missing or mismatched compound assignment captures at {site:?}"
            );
        }
        let expr_matches: Vec<_> = expressions
            .iter()
            .filter_map(|expression| match expression {
                Expression::Match { .. } => Some(expression.span()),
                _ => None,
            })
            .collect();
        let total_ast_matches = expr_matches.len() + statement_matches.len();
        assert_eq!(
            total_ast_matches,
            model.match_sites().len(),
            "accepted AST match count mismatch"
        );
        for site in expr_matches
            .into_iter()
            .chain(statement_matches.iter().map(|(span, _)| *span))
        {
            assert!(
                model.match_at(site).is_some(),
                "missing MatchSite at {site:?}"
            );
            assert!(
                self.plans_at(site)
                    .iter()
                    .any(|plan| matches!(plan, EvaluationPlan::Match(_))),
                "missing EvaluationPlan::Match at {site:?}"
            );
        }
    }

    fn validate_reference_completeness(
        &self,
        expression: &Expression,
        operand: Option<CallOperandKey>,
        model: &super::SemanticModel,
        sensitive: &impl Fn(Span) -> bool,
    ) {
        let site = expression.span();
        let (place, reference) = reference_plan_input(expression, operand, model);
        let mut path = Vec::new();
        let root = access_path(place, &mut path);
        assert!(matches!(root, Expression::Identifier(_)));
        assert_eq!(
            model.references.place_path(place).as_ref(),
            Some(&reference.path)
        );
        let lent = (reference.kind == ReferenceArgumentKind::BufferSlice).then(|| {
            let base = reference.anchors.last().expect("a lent buffer has a base");
            let ResolvedType::Slice { element, .. } = &reference.ty else {
                panic!("a lent buffer must become a slice");
            };
            assert_eq!(model.buffer_element(&base.ty).as_ref(), Some(&**element));
            PlaceAnchor {
                access: place.span(),
                ty: base.ty.clone(),
            }
        });
        assert_eq!(
            path.iter()
                .map(|access| {
                    let site = access.span();
                    PlaceAnchor {
                        access: site,
                        ty: unique_at(&model.evaluation_candidates.accesses, site)
                            .result
                            .clone(),
                    }
                })
                .chain(lent)
                .collect::<Vec<_>>(),
            reference.anchors,
        );
        let mut expected = expected_reference_anchors(site, operand, place, model, sensitive);
        if operand.is_none() {
            expected.extend(buffer_anchor(site, model));
        }
        let actual = self
            .plans_at(site)
            .iter()
            .find_map(|plan| match plan {
                EvaluationPlan::ReferencePlace {
                    operand,
                    access,
                    anchors,
                } => Some((*operand, *access, anchors)),
                _ => None,
            })
            .expect("missing reference place plan");
        assert_eq!(
            actual,
            (operand, reference.access, &expected),
            "reference path, order, type or key mismatch"
        );
    }

    /// 不整合はユーザー診断や未順序fallbackにしない。release buildでも検査する。
    #[cfg(test)]
    fn validate(&self, program: &Program, model: &super::SemanticModel) {
        self.validate_functions(&program.functions, model);
    }

    #[cfg(test)]
    fn validate_functions(
        &self,
        functions: &[crate::ast::FunctionDef],
        model: &super::SemanticModel,
    ) {
        let roots: Vec<_> = functions
            .iter()
            .map(|function| {
                let index = model
                    .signature_spans
                    .iter()
                    .position(|span| *span == function.name.token.span)
                    .unwrap();
                (
                    crate::types::BodyId::Function(crate::types::BodyOwner::Concrete(
                        crate::types::FunctionId(index),
                    )),
                    &function.body,
                )
            })
            .collect();
        self.validate_blocks(&roots, model, &model.body_analyses);
    }

    fn validate_blocks(
        &self,
        roots: &[(crate::types::BodyId, &BlockStatement)],
        model: &super::SemanticModel,
        facts: &super::bodies::BodyTable,
    ) {
        let expressions: Vec<_> = roots
            .iter()
            .flat_map(|(_, body)| body_expressions(body))
            .collect();
        let mut statement_matches = Vec::new();
        let mut expected_creations = Vec::new();
        for &(id, body) in roots {
            walk_body(body, &mut |node| match node {
                BodyNode::Statement(statement @ Statement::Match { token, close, .. }) => {
                    statement_matches.push((Span::new(token.span.start, close.end), statement));
                }
                BodyNode::Expression(expression @ Expression::FunctionLiteral { .. }) => {
                    expected_creations.push((
                        expression.span(),
                        closures::creation_plan(id, expression.span(), facts),
                    ));
                }
                _ => {}
            });
        }
        assert_eq!(
            self.creations, expected_creations,
            "missing, duplicate or misplaced creation plan"
        );
        assert_eq!(
            self.propagations,
            propagation::plans(roots, model, facts, self),
            "missing, duplicate or stale propagation evaluation plan"
        );
        validate_repeats(&expressions, model);
        let intrinsic = intrinsic_sensitive_spans(&expressions, model);
        let sensitive = |site: Span| {
            intrinsic
                .iter()
                .any(|child| site.start <= child.start && child.end <= site.end)
        };
        let mut sites = Vec::new();
        let mut required = Vec::new();
        required.extend(self.propagations.iter().flat_map(propagation::requests));
        for (site, plans) in &self.entries {
            let ast_expression = expressions
                .iter()
                .find(|expression| expression.span() == *site)
                .copied();
            let ast_stmt_match = statement_matches
                .iter()
                .find(|(span, _)| *span == *site)
                .map(|(_, statement)| *statement);
            assert!(
                ast_expression.is_some() || ast_stmt_match.is_some(),
                "evaluation plan site must exist in the AST"
            );
            assert!(!sites.contains(site), "duplicate evaluation site");
            sites.push(*site);
            assert!(!plans.is_empty(), "empty evaluation site");
            let mut roles = Vec::new();
            for plan in plans {
                let role = std::mem::discriminant(plan);
                assert!(!roles.contains(&role), "duplicate evaluation plan role");
                roles.push(role);
                if let EvaluationPlan::Match(plan) = plan {
                    validate_match_plan(
                        *site,
                        plan,
                        ast_expression,
                        ast_stmt_match,
                        &sensitive,
                        model,
                    );
                } else {
                    let expression = ast_expression
                        .expect("non-match evaluation plan requires an AST expression");
                    match plan {
                        EvaluationPlan::OrderedValues { captures } => {
                            validate_ordered_values(expression, captures, model);
                        }
                        EvaluationPlan::OrderedAggregate { ty, key: storage } => {
                            assert_eq!(
                                ty,
                                &unique_at(&model.evaluation_candidates.aggregates, *site).ty
                            );
                            assert!(matches!(
                                ty,
                                ResolvedType::Array { .. }
                                    | ResolvedType::Tuple(_)
                                    | ResolvedType::Struct(_)
                                    | ResolvedType::Enum(_)
                            ));
                            assert_eq!(storage.owner, *site);
                            assert_eq!(storage.ordinal, 0);
                            assert!(matches!(
                                storage.role,
                                TempRole::Legacy | TempRole::AggregateValue
                            ));
                        }
                        EvaluationPlan::ReadAccess { indices } => {
                            assert!(matches!(
                                expression,
                                Expression::MemberAccess { .. } | Expression::IndexAccess { .. }
                            ));
                            assert!(
                                !is_access_base(*site, &expressions),
                                "read plan requires a maximal access chain"
                            );
                            let mut path = Vec::new();
                            let root = access_path(expression, &mut path);
                            if let Some(backing) = model.call_result_at(*site) {
                                assert_eq!(backing.call, root.span());
                                assert_value_type(&backing.ty);
                            }
                            let mut previous = None;
                            for capture in indices {
                                let access_expression = path
                                    .get(capture.key.ordinal)
                                    .expect("index capture ordinal must name a main-path access");
                                let access = (
                                    *access_expression,
                                    unique_at(
                                        &model.evaluation_candidates.accesses,
                                        access_expression.span(),
                                    ),
                                );
                                assert_eq!(
                                    capture.operand, access.1.index.span,
                                    "index capture must belong to the main path"
                                );
                                assert_eq!(capture.ty, access.1.index.ty);
                                assert!(
                                    site.start <= access.0.span().start
                                        && access.0.span().end <= site.end
                                );
                                assert!(
                                    previous.is_none_or(|previous| previous < capture.key.ordinal),
                                    "index capture order or duplication"
                                );
                                previous = Some(capture.key.ordinal);
                                assert_eq!(capture.key.owner, *site);
                                assert_eq!(capture.key.role, TempRole::AccessIndex);
                            }
                        }
                        EvaluationPlan::Subslice(plan) => {
                            let candidate =
                                unique_at(&model.evaluation_candidates.subslices, *site);
                            assert_eq!(plan.base.key, key(*site, TempRole::SubsliceBase, 0));
                            assert_eq!(plan.base.ty, candidate.base.ty);
                            assert_eq!(plan.base.kind, candidate.base_kind());
                            for (capture, operand, role) in [
                                (&plan.start, &candidate.start, TempRole::SubsliceStart),
                                (&plan.end, &candidate.end, TempRole::SubsliceEnd),
                            ] {
                                assert_eq!(capture.operand, operand.span);
                                assert_eq!(capture.ty, operand.ty);
                                assert!(capture.ty.is_integer());
                                assert_eq!(capture.key, key(*site, role, 0));
                                assert!(!capture.bounds_checked);
                            }
                            assert_eq!(
                                plan.unsigned,
                                std::array::from_fn(|ordinal| key(
                                    *site,
                                    TempRole::SubsliceUnsigned,
                                    ordinal
                                ))
                            );
                        }
                        EvaluationPlan::ReferencePlace {
                            operand,
                            access,
                            anchors,
                        } => {
                            let (_, reference) = reference_plan_input(expression, *operand, model);
                            assert_eq!(*access, reference.access);
                            for capture in anchors {
                                assert!(reference.anchors.contains(&capture.anchor));
                            }
                        }
                        EvaluationPlan::AssignmentPlace { anchors } => {
                            assert!(!anchors.is_empty());
                            assert!(model.array_assignment_at(*site).is_none());
                            let place =
                                &unique_at(&model.evaluation_candidates.assignments, *site).place;
                            let (Expression::Assign { left, .. }
                            | Expression::CompoundAssign { left, .. }) = expression
                            else {
                                panic!("place plan requires an assignment")
                            };
                            assert_eq!(place.span, left.span());
                            let mut path = Vec::new();
                            access_path(left, &mut path);
                            let mut previous = None;
                            for capture in anchors {
                                assert!(
                                    path.iter()
                                        .any(|access| access.span() == capture.anchor.access),
                                    "anchor must belong to the place main path"
                                );
                                let access = capture.anchor.access;
                                assert!(
                                    place.span.start <= access.start
                                        && access.end <= place.span.end
                                );
                                assert!(
                                    previous.is_none_or(|previous| previous < access.end),
                                    "anchor order or duplication"
                                );
                                previous = Some(access.end);
                                assert_eq!(
                                    capture.anchor.ty,
                                    unique_at(&model.evaluation_candidates.accesses, access).result
                                );
                                assert_eq!(capture.key, key(access, TempRole::PlaceAnchor, 0));
                            }
                        }
                        EvaluationPlan::CompoundAssignment { .. } => {
                            assert!(
                                unique_at(&model.evaluation_candidates.assignments, *site)
                                    .capture_old_value
                            );
                        }
                        EvaluationPlan::Match(_) => unreachable!(),
                    }
                }
                for request in plan_requests(plan) {
                    assert_temp_type(&request);
                    if request.key.role == TempRole::Legacy {
                        let ty = model
                            .array_literal_value_at(request.key.owner)
                            .map(|plan| &plan.ty)
                            .or_else(|| {
                                model
                                    .array_assignment_sites()
                                    .iter()
                                    .find(|(_, plan)| plan.literal == Some(request.key.owner))
                                    .map(|(_, plan)| &plan.ty)
                            })
                            .expect("missing legacy aggregate backing");
                        assert_eq!(ty, &request.ty);
                    } else {
                        assert!(
                            !required
                                .iter()
                                .any(|other: &EvaluationTempRequest| other.key == request.key),
                            "duplicate evaluation temporary key"
                        );
                        required.push(request);
                    }
                }
            }
        }
        let mut expected_foreach = Vec::new();
        let mut expected_iterators = Vec::new();
        for &(id, body) in roots {
            walk_body(body, &mut |node| {
                if let BodyNode::Statement(
                    Statement::TupleLet { token, names, .. }
                    | Statement::TupleAssign { token, names, .. },
                ) = node
                {
                    required.push(tuple_binding_request(token.span, names, model));
                }
                if let BodyNode::Statement(
                    Statement::PatternLet { token, .. } | Statement::LetElse { token, .. },
                ) = node
                {
                    required.push(pattern_let_subject_request(token.span, model));
                }
                if let BodyNode::Statement(Statement::ForEach {
                    token,
                    header,
                    binding,
                    source,
                    ..
                }) = node
                {
                    if let Some(typed) = model.iterator_headers.resolved.get(header) {
                        let ForEachSource::Array { expression } = source.as_ref() else {
                            unreachable!("iterator for-each requires a non-range source");
                        };
                        let plan = iterator_foreach::plan(*header, expression, typed, model);
                        assert_eq!(plan.body, id);
                        required.extend(iterator_foreach::requests(&plan));
                        expected_iterators.push(plan);
                        return;
                    }
                    let site = token.span;
                    let expected = foreach_plan(site, binding.legacy_identifier(), source, model);
                    assert_eq!(self.foreach_plan_at(site), Some(&expected));
                    required.extend(foreach_requests(&expected));
                    expected_foreach.push(site);
                }
            });
        }
        assert_eq!(
            self.foreach.len(),
            expected_foreach.len(),
            "orphan or duplicate for-each plan"
        );
        assert_eq!(
            expected_iterators.len(),
            model.iterator_headers.resolved.len()
        );
        assert_eq!(
            self.iterator_foreach, expected_iterators,
            "missing, duplicate or stale iterator for-each plan"
        );
        self.validate_completeness_with(&expressions, &statement_matches, model, &sensitive);
        for request in &self.requests {
            assert_temp_type(request);
            let count = self
                .requests
                .iter()
                .filter(|other| other.key == request.key)
                .count();
            assert_eq!(count, 1, "duplicate evaluation temporary request");
            assert!(
                required.contains(request),
                "orphan or mismatched evaluation temporary request"
            );
        }
        for request in required {
            assert!(
                self.requests.contains(&request),
                "missing evaluation temporary request"
            );
        }
    }
}

fn intrinsic_sensitive_spans(
    expressions: &[&Expression],
    model: &super::SemanticModel,
) -> Vec<Span> {
    expressions
        .iter()
        .filter(|expression| intrinsic_sensitive(expression, model))
        .map(|expression| expression.span())
        .collect()
}

fn reference_plan_input<'a>(
    expression: &'a Expression,
    operand: Option<CallOperandKey>,
    model: &'a super::SemanticModel,
) -> (&'a Expression, &'a ReferenceArgument) {
    match (operand, expression) {
        (Some(key), Expression::MethodCall { receiver, .. }) => {
            assert_eq!(Some(key), method_operand(expression, 0));
            let reference = model
                .implicit_reference_at(key)
                .expect("typed implicit reference");
            assert_eq!(reference.kind, ReferenceArgumentKind::Address);
            (receiver, reference)
        }
        (None, Expression::ReferenceArgument { access, place, .. }) => {
            let reference = model
                .reference_argument_at(expression.span())
                .expect("typed reference");
            assert_eq!(*access, reference.access);
            let view = match place.as_ref() {
                Expression::SliceAccess { array, .. } => array.as_ref(),
                _ => place.as_ref(),
            };
            (
                model.strings().byte_view_base(view).unwrap_or(place),
                reference,
            )
        }
        _ => panic!("reference plan requires a reference argument or receiver"),
    }
}

/// 一時領域を持つのは、値の位置で埋める繰り返しリテラルだけです。
fn validate_repeats(expressions: &[&Expression], model: &super::SemanticModel) {
    let mut written = 0;
    for expression in expressions {
        if let Expression::ArrayLiteral {
            repeat: Some(_), ..
        } = expression
        {
            written += 1;
            let site = expression.span();
            let plan = model
                .repeat_literal_at(site)
                .expect("a repeat literal needs a plan");
            assert_eq!(
                plan.fill == RepeatFill::Temporary,
                model.array_literal_value_at(site).is_some(),
                "a repeat literal's storage differs from its plan"
            );
        }
    }
    assert_eq!(written, model.repeat_literal_sites().len());
}

fn validate_ordered_values(
    expression: &Expression,
    captures: &[OperandCapture],
    model: &super::SemanticModel,
) {
    assert!(!captures.is_empty());
    let site = expression.span();
    let operands = value_operands(
        site,
        unique_at(&model.evaluation_candidates.values, site),
        model,
    );
    let mut previous = None;
    for capture in captures {
        let index = capture.call_operand().map_or_else(
            || {
                operands
                    .iter()
                    .position(|operand| operand.span == capture.operand())
                    .expect("capture must be a typed direct operand")
            },
            |key| key.index,
        );
        let operand = operands
            .get(index)
            .expect("capture must be a typed direct operand");
        assert_eq!(capture.call_operand(), method_operand(expression, index));
        assert!(
            previous.is_none_or(|previous| previous < index),
            "capture order or operand duplication"
        );
        previous = Some(index);
        let reference = operand_reference(model, capture.call_operand(), operand.span);
        if capture.call_operand().is_some() || reference.is_some() {
            let argument = expression
                .call_operands()
                .and_then(|mut operands| operands.nth(index))
                .expect("capture must be a direct call operand");
            assert_eq!(argument.span(), operand.span);
            if let Some(reference) = reference {
                let implicit = capture.call_operand().filter(|key| key.index == 0);
                let reference_expression = if implicit.is_some() {
                    expression
                } else {
                    argument
                };
                assert_eq!(
                    reference_plan_input(reference_expression, implicit, model).1,
                    reference
                );
                if reference.kind == ReferenceArgumentKind::OwnedStringView {
                    assert_eq!(reference.ty, ResolvedType::StrView);
                    assert_eq!(reference.access, ReferenceAccess::Shared);
                } else if reference.kind != ReferenceArgumentKind::Address {
                    let ResolvedType::Slice { access, .. } = &reference.ty else {
                        panic!("slice descriptor requires a slice type");
                    };
                    assert_eq!(reference.access, *access);
                }
            }
        }
        assert_eq!(
            *capture,
            operand_capture(operand.clone(), capture.call_operand(), reference)
        );
    }
}

fn expected_reference_anchors(
    site: Span,
    operand: Option<CallOperandKey>,
    place: &Expression,
    model: &super::SemanticModel,
    sensitive: &impl Fn(Span) -> bool,
) -> Vec<PlaceCapture> {
    let mut path = Vec::new();
    access_path(place, &mut path);
    path.iter()
        .enumerate()
        .filter(|(_, access)| {
            let Expression::IndexAccess { index, .. } = access else {
                unreachable!()
            };
            sensitive(index.span()) || runtime_bounds(model, access.span())
        })
        .map(|(ordinal, access)| PlaceCapture {
            anchor: PlaceAnchor {
                access: access.span(),
                ty: unique_at(&model.evaluation_candidates.accesses, access.span())
                    .result
                    .clone(),
            },
            key: key(site, reference_anchor_role(operand), ordinal),
        })
        .collect()
}

fn validate_match_plan(
    site: Span,
    plan: &MatchPlan,
    ast_expression: Option<&Expression>,
    ast_stmt_match: Option<&Statement>,
    sensitive: &impl Fn(Span) -> bool,
    model: &super::SemanticModel,
) {
    let (scrutinee, is_statement, guard_spans) = match (ast_expression, ast_stmt_match) {
        (
            Some(Expression::Match {
                scrutinee, arms, ..
            }),
            None,
        ) => (scrutinee.as_ref(), false, match_guard_spans(arms)),
        (
            None,
            Some(Statement::Match {
                scrutinee, arms, ..
            }),
        ) => (scrutinee, true, match_guard_spans(arms)),
        _ => panic!("EvaluationPlan::Match requires a Statement::Match or Expression::Match site"),
    };
    let match_site = model.match_at(site).expect("MatchPlan requires MatchSite");
    assert!(!plan.result_type.contains_unknown());
    if is_statement {
        assert_eq!(plan.result_type, ResolvedType::Unit);
    } else {
        assert_value_type(&plan.result_type);
    }
    assert_eq!(plan.result_type, match_site.result_type);

    match &plan.subject {
        MatchSubjectCapture::OwnedValue { ty, key: sub_key } => {
            assert_eq!(match_site.mode, MatchMode::Owned);
            assert_eq!(*ty, match_site.subject_type);
            assert_eq!(*sub_key, key(site, TempRole::MatchSubject, 0));
        }
        MatchSubjectCapture::ObservedPlace {
            enum_id,
            access,
            anchors,
            key: sub_key,
        } => {
            assert_eq!(match_site.mode, MatchMode::Observe);
            assert_eq!(ResolvedType::Enum(*enum_id), match_site.subject_type);
            assert_eq!(*sub_key, key(site, TempRole::MatchSubject, 0));
            match scrutinee {
                Expression::ReferenceArgument {
                    access: actual,
                    place,
                    ..
                } => {
                    assert_eq!((*access, *actual), (ReferenceAccess::Shared, *access));
                    let expected =
                        expected_reference_anchors(scrutinee.span(), None, place, model, sensitive);
                    assert_eq!(anchors, &expected);
                }
                Expression::Identifier(_) => {
                    assert!(anchors.is_empty());
                    let decl = model
                        .binding_declaration_at(scrutinee.span())
                        .expect("observed match identifier binding");
                    assert_eq!(
                        model.parameter_passing_at(decl),
                        Some(ParameterPassing::Reference(*access))
                    );
                }
                other => panic!("unexpected observed match scrutinee: {other:?}"),
            }
        }
    }

    assert_eq!(plan.arms.len(), match_site.arms.len());
    assert_eq!(plan.arms.len(), guard_spans.len());
    assert!(plan.arms.last().is_some_and(|arm| arm.guard.is_none()));
    for ((planned_arm, resolved_arm), guard_span) in
        plan.arms.iter().zip(&match_site.arms).zip(guard_spans)
    {
        assert_eq!(planned_arm.pattern, resolved_arm.pattern);
        assert_eq!(planned_arm.guard, resolved_arm.guard);
        assert_eq!(
            planned_arm.guard.as_ref().map(|guard| guard.span),
            guard_span
        );
        if let Some(guard) = &planned_arm.guard {
            assert!(guard.captures.iter().all(|capture| {
                planned_arm
                    .bindings
                    .iter()
                    .any(|binding| binding.declaration == *capture)
            }));
        }
        assert_eq!(planned_arm.bindings.len(), resolved_arm.bindings.len());
        for (capture, binding) in planned_arm.bindings.iter().zip(&resolved_arm.bindings) {
            assert_eq!(capture.declaration, binding.declaration);
            assert_eq!(capture.ty, binding.ty);
            assert_eq!(
                capture.key,
                key(binding.declaration, TempRole::MatchBinding, 0)
            );
        }
    }
}

fn match_guard_spans<B>(arms: &[MatchArm<B>]) -> Vec<Option<Span>> {
    arms.iter()
        .map(|arm| arm.guard.as_deref().map(Expression::span))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn method_validation_rejects_stale_operand_keys_and_duplicate_anchors() {
        let source = "
                struct Cell {}
                impl Cell { fn put(c: &mut Self, n: i32) {} }
                fn effect() -> i32 { return 1; }
                fn set(cells: &mut [Cell], i: i32) { cells[i].put(effect()); }";
        let mut parser = crate::parser::Parser::new(crate::lexer::Lexer::new(source.into()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty());
        let model = crate::semantic::analyze_for_compilation(&program, None).unwrap();
        let call = span(source, "cells[i].put(effect())");
        for duplicate_anchor in [false, true] {
            let mut invalid = model.evaluation.clone();
            let (_, plans) = invalid
                .entries
                .iter_mut()
                .find(|(site, _)| *site == call)
                .unwrap();
            let [
                EvaluationPlan::ReferencePlace { anchors, .. },
                EvaluationPlan::OrderedValues { captures },
            ] = plans.as_mut_slice()
            else {
                panic!("expected a reference plan and ordered capture");
            };
            if duplicate_anchor {
                anchors.push(anchors[0].clone());
            } else {
                let OperandCapture::ReferenceAddress { call_operand, .. } = &mut captures[0] else {
                    panic!("expected receiver address");
                };
                *call_operand = Some(CallOperandKey { call, index: 1 });
            }
            assert!(std::panic::catch_unwind(|| invalid.validate(&program, &model)).is_err());
        }
    }
    use crate::lexer::Lexer;
    use crate::parser::Parser;
    use crate::semantic::{SemanticModel, analyze_semantics};
    use crate::types::{FloatWidth, IntWidth, StructId};

    #[test]
    fn subslice_validation_rejects_missing_plans_copies_and_endpoint_storage_mismatches() {
        let source = "fn take(xs: &[i32]) {} fn f(a: &[i32; 2], start: i8, end: u64) { take(&a[start..end]); }";
        let program = parse(source);
        let model = analyze(source);
        for mutation in 0..5 {
            let mut table = model.evaluation.clone();
            if mutation == 0 {
                for (_, plans) in &mut table.entries {
                    plans.retain(|plan| !matches!(plan, EvaluationPlan::Subslice(_)));
                }
                table.requests.retain(|request| {
                    !matches!(
                        request.key.role,
                        TempRole::SubsliceBase
                            | TempRole::SubsliceStart
                            | TempRole::SubsliceEnd
                            | TempRole::SubsliceUnsigned
                    )
                });
            } else if mutation == 1 {
                table
                    .requests
                    .retain(|request| request.key.role != TempRole::SubsliceEnd);
            } else {
                let plan = table
                    .entries
                    .iter_mut()
                    .flat_map(|(_, plans)| plans)
                    .find_map(|plan| match plan {
                        EvaluationPlan::Subslice(plan) => Some(plan),
                        _ => None,
                    })
                    .unwrap();
                match mutation {
                    2 => plan.base.kind = EvaluationTempKind::Value,
                    3 => plan.start.ty = ResolvedType::Bool,
                    4 => plan.unsigned[1] = plan.unsigned[0],
                    _ => unreachable!(),
                }
            }
            assert!(
                std::panic::catch_unwind(|| table.validate(&program, &model)).is_err(),
                "mutation {mutation}"
            );
        }
    }

    #[test]
    fn range_foreach_plan_and_temporary_validation_rejects_missing_or_mismatched_facts() {
        let source = "fn f(items: [i8; 2]) { for item in items { for i in 0..2 {} } }";
        let program = parse(source);
        let model = analyze(source);
        for mutation in 0..5 {
            let mut table = model.evaluation.clone();
            match mutation {
                0 => {
                    table.foreach.clear();
                    table.requests.clear();
                }
                1 => {
                    table.foreach.push(table.foreach[0].clone());
                }
                2 => {
                    table.foreach[0].1.binding.ty = ResolvedType::Bool;
                }
                3 => {
                    table.requests.pop();
                }
                4 => {
                    table.requests[0].kind = EvaluationTempKind::PlacePointer;
                }
                _ => unreachable!(),
            }
            assert!(
                std::panic::catch_unwind(|| table.validate(&program, &model)).is_err(),
                "mutation {mutation}"
            );
        }
    }

    #[test]
    fn mutable_slice_captures_preserve_destination_permissions_and_reject_mismatches() {
        let source = "fn tick() -> i32 { return 0; } fn take(xs: &mut [i32], n: i32) {} fn view(xs: &[i32], n: i32) {} fn f(rows: &mut [[i32; 2]]) { take(&mut rows[tick()], tick()); view(&rows[tick()], tick()); }";
        let (program, model) = super::super::readonly_array_slices::evaluation_model(source);
        for (call, access, kind) in [
            (
                "take(&mut rows[tick()], tick())",
                ReferenceAccess::Mutable,
                ReferenceArgumentKind::ArraySlice { length: 2 },
            ),
            (
                "view(&rows[tick()], tick())",
                ReferenceAccess::Shared,
                ReferenceArgumentKind::ArraySlice { length: 2 },
            ),
        ] {
            let [EvaluationPlan::OrderedValues { captures }] =
                model.evaluation.plans_at(span(source, call))
            else {
                panic!("ordered slice call");
            };
            let OperandCapture::SliceDescriptor {
                ty,
                kind: actual,
                key,
                ..
            } = &captures[0]
            else {
                panic!("slice descriptor capture");
            };
            assert_eq!(*actual, kind);
            assert!(matches!(ty, ResolvedType::Slice { access: actual, .. } if *actual == access));
            assert_eq!(
                &model
                    .evaluation_temp_requests()
                    .iter()
                    .find(|r| r.key == *key)
                    .unwrap()
                    .ty,
                ty
            );
        }
        model.evaluation.validate(&program, &model);
        for argument in ["&mut rows[tick()]", "&rows[tick()]"] {
            let mut invalid = model.clone();
            let argument = span(source, argument);
            let wrong = match invalid
                .references
                .reference_argument_at(argument)
                .unwrap()
                .access
            {
                ReferenceAccess::Mutable => ReferenceAccess::Shared,
                ReferenceAccess::Shared => ReferenceAccess::Mutable,
            };
            invalid
                .references
                .arguments
                .iter_mut()
                .find(|(site, _, _)| *site == argument)
                .unwrap()
                .2
                .access = wrong;
            for (_, candidate) in &mut invalid.evaluation_candidates.values {
                if let ValueCandidate::Call { arguments } = candidate {
                    for operand in arguments {
                        if let CallOperand::Reference {
                            argument: site,
                            access,
                            ..
                        } = operand
                            && *site == argument
                        {
                            *access = wrong;
                        }
                    }
                }
            }
            assert!(
                std::panic::catch_unwind(|| invalid.evaluation.validate(&program, &invalid))
                    .is_err()
            );
        }
    }

    #[test]
    fn slice_plan_orders_descriptor_address_and_values_without_array_copies() {
        let source = "fn tick() -> i32 { return 0; } fn take(n: i32, a: &[i32], b: &i32, m: i32) {} fn f(rows: &[[i32; 2]], xs: &[i32]) { take(tick(), &rows[tick()], &xs[tick()], tick()); }";
        let (program, model) = super::super::readonly_array_slices::evaluation_model(source);
        let call = span(source, "take(tick(), &rows[tick()], &xs[tick()], tick())");
        let [EvaluationPlan::OrderedValues { captures }] = model.evaluation.plans_at(call) else {
            panic!("ordered call");
        };
        assert_eq!(
            captures
                .iter()
                .map(OperandCapture::operand)
                .collect::<Vec<_>>(),
            [
                Span::new(call.start + 5, call.start + 11),
                span(source, "&rows[tick()]"),
                span(source, "&xs[tick()]")
            ]
        );
        assert!(matches!(captures[0], OperandCapture::Value { .. }));
        assert!(matches!(
            captures[1],
            OperandCapture::SliceDescriptor {
                kind: ReferenceArgumentKind::ArraySlice { length: 2 },
                ..
            }
        ));
        let requests = model.evaluation_temp_requests();
        let descriptor = requests
            .iter()
            .find(|request| request.key == captures[1].key())
            .unwrap();
        assert_eq!(descriptor.kind, EvaluationTempKind::Value);
        assert!(matches!(descriptor.ty, ResolvedType::Slice { .. }));
        assert!(matches!(
            captures[2],
            OperandCapture::ReferenceAddress { .. }
        ));
        assert!(
            requests
                .iter()
                .filter(|request| request.kind == EvaluationTempKind::Value)
                .all(|request| !matches!(request.ty, ResolvedType::Array { .. }))
        );
        model.evaluation.validate(&program, &model);
    }

    #[test]
    fn slice_plan_checks_outer_constant_before_inner_effect_and_borrows_in_defer() {
        let source = "fn tick() -> u64 { return 0; } fn read(x: &i32) {} fn take(xs: &[i32]) {} fn f(xs: &[[i32; 2]]) { let a = xs[0][tick()]; let b = xs[18446744073709551615u64][0]; let c = xs[tick()][tick()]; read(&xs[0][tick()]); defer read(&xs[0][0]); defer take(&xs[0]); }";
        let (program, model) = super::super::readonly_array_slices::evaluation_model(source);
        for needle in [
            "xs[0][tick()]",
            "xs[18446744073709551615u64][0]",
            "xs[tick()][tick()]",
        ] {
            let site = Span::new(
                source.find(needle).unwrap(),
                source.find(needle).unwrap() + needle.len(),
            );
            let [EvaluationPlan::ReadAccess { indices }] = model.evaluation.plans_at(site) else {
                panic!("outer check before next index");
            };
            assert_eq!(indices.len(), 1);
            assert!(indices[0].bounds_checked);
        }
        for needle in ["&xs[0][tick()]", "&xs[0][0]", "&xs[0]"] {
            let [EvaluationPlan::ReferencePlace { anchors, .. }] =
                model.evaluation.plans_at(span(source, needle))
            else {
                panic!("borrow plan");
            };
            assert_eq!(
                anchors[0].anchor.access,
                Span::new(
                    span(source, needle).start + 1,
                    span(source, needle).start + 6
                )
            );
        }
        let forwarded = "fn take(xs: &[i32]) {} fn relay(xs: &[i32]) { take(&xs); }";
        let (_, relay) = super::super::readonly_array_slices::evaluation_model(forwarded);
        assert!(
            matches!(relay.evaluation.plans_at(span(forwarded, "&xs")), [EvaluationPlan::ReferencePlace { anchors, .. }] if anchors.is_empty())
        );
        model.evaluation.validate(&program, &model);
    }

    #[test]
    fn slice_plan_validation_rejects_wrong_capture_kind_storage_and_missing_checks() {
        let source = "fn tick() -> i32 { return 0; } fn take(a: &[i32], n: i32) {} fn f(rows: &[[i32; 2]]) { take(&rows[0], tick()); let v = rows[0][tick()]; }";
        let (program, model) = super::super::readonly_array_slices::evaluation_model(source);
        let call = span(source, "take(&rows[0], tick())");
        let argument = span(source, "&rows[0]");
        let reject = |table: EvaluationTable| {
            assert!(std::panic::catch_unwind(|| table.validate(&program, &model)).is_err())
        };
        for mutation in 0..6 {
            let mut table = model.evaluation.clone();
            match mutation {
                0 => {
                    table.entries.retain(|(site, _)| *site != call);
                    table
                        .requests
                        .retain(|request| request.key.role != TempRole::SliceDescriptor);
                }
                1..=3 => {
                    let (_, plans) = table
                        .entries
                        .iter_mut()
                        .find(|(site, _)| *site == call)
                        .unwrap();
                    let EvaluationPlan::OrderedValues { captures } = &mut plans[0] else {
                        panic!("ordered call");
                    };
                    let ty = captures[0].ty().clone();
                    captures[0] = match mutation {
                        1 => OperandCapture::ReferenceAddress {
                            call_operand: None,
                            argument,
                            ty,
                            access: ReferenceAccess::Shared,
                            key: key(argument, TempRole::ReferenceAddress, 0),
                        },
                        2 => OperandCapture::Value {
                            call_operand: None,
                            value: ValueCapture {
                                operand: argument,
                                ty,
                                key: key(argument, TempRole::OperandValue, 0),
                                bounds_checked: false,
                            },
                        },
                        _ => OperandCapture::SliceDescriptor {
                            call_operand: None,
                            argument,
                            ty,
                            kind: ReferenceArgumentKind::ForwardedSlice,
                            key: key(argument, TempRole::SliceDescriptor, 0),
                        },
                    };
                    table.requests = table
                        .entries
                        .iter()
                        .flat_map(|(_, plans)| plans.iter().flat_map(plan_requests))
                        .collect();
                }
                4 => {
                    table
                        .requests
                        .iter_mut()
                        .find(|request| request.key.role == TempRole::SliceDescriptor)
                        .unwrap()
                        .kind = EvaluationTempKind::ReadOnlyPlacePointer;
                }
                5 => {
                    let site = span(source, "rows[0][tick()]");
                    table.entries.retain(|(owner, _)| *owner != site);
                    table.requests.retain(|request| request.key.owner != site);
                }
                _ => unreachable!(),
            }
            reject(table);
        }
    }

    fn analyze(source: &str) -> SemanticModel {
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        analyze_semantics(&program).unwrap_or_else(|errors| panic!("{source}: {errors:?}"))
    }

    fn span(source: &str, text: &str) -> Span {
        let start = source
            .rfind(text)
            .unwrap_or_else(|| panic!("{text} is absent"));
        Span::new(start, start + text.len())
    }

    fn int(width: IntWidth, signed: bool) -> ResolvedType {
        ResolvedType::Int { width, signed }
    }

    fn array(element: ResolvedType, length: u64) -> ResolvedType {
        ResolvedType::Array {
            element: Box::new(element),
            length,
        }
    }

    fn value_at(model: &SemanticModel, site: Span) -> &ValueCandidate {
        let entries: Vec<_> = model
            .evaluation_candidates
            .values
            .iter()
            .filter(|(owner, _)| *owner == site)
            .collect();
        assert_eq!(
            entries.len(),
            1,
            "a value site must have exactly one candidate: {site:?}"
        );
        &entries[0].1
    }

    #[test]
    fn completed_plans_select_only_sensitive_operands_before_the_last() {
        let source = "fn a() -> i32 { return 1; } fn b() -> i32 { return 2; } fn c() -> i32 { return 3; } fn take(x: i32, y: i32, z: i32) {} fn f() { take(1, 2, 3); take(1, a(), 3); take(a(), 2, b()); take(a(), b(), c()); let same = a() < b(); }";
        let model = analyze(source);
        for text in ["take(1, 2, 3)", "take(1, a(), 3)"] {
            assert!(model.evaluation.plans_at(span(source, text)).is_empty());
        }
        for (text, expected) in [
            ("take(a(), 2, b())", vec!["a()"]),
            ("take(a(), b(), c())", vec!["a()", "b()"]),
            ("a() < b()", vec!["a()"]),
        ] {
            let plans = model.evaluation.plans_at(span(source, text));
            assert_eq!(plans.len(), 1, "missing completed plan for {text}");
            let EvaluationPlan::OrderedValues { captures } = &plans[0] else {
                panic!("wrong plan");
            };
            assert_eq!(
                captures
                    .iter()
                    .map(|c| &source[c.operand().start..c.operand().end])
                    .collect::<Vec<_>>(),
                expected
            );
            assert!(captures.iter().all(|c| c.ty() == &int(IntWidth::W32, true)));
        }
    }

    fn parse(source: &str) -> Program {
        let mut parser = Parser::new(Lexer::new(source.to_owned()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        program
    }

    #[test]
    fn external_argument_checks_order_sensitive_arguments() {
        use crate::types::{CIntKind, ExternArgumentCheck};
        let source = r#"
extern "C" fn g() -> i32;
extern "C" fn buffer_first(data: &[u8], x: i32, #[length_of(data)] n: size_t);
extern "C" fn buffer_last(x: i32, #[length_of(data)] n: i16, data: &[u8]);
extern "C" fn text_first(text: str, x: i32);
extern "C" fn text_last(x: i32, text: str);
extern "C" fn wide_length(data: &[u8], #[length_of(data)] n: i64, x: i32);
fn local_text(text: str, x: i32) {}
fn test(text: str) {
    let data: [u8; 2] = [1, 2];
    buffer_first(&data, g());
    buffer_last(g(), &data);
    text_first(text, g());
    text_first("a\0b", g());
    text_last(g(), text);
    wide_length(&data, g());
    local_text(text, g());
}
"#;
        let model = analyze(source);
        for (call, expected) in [
            ("buffer_first(&data, g())", vec!["&data"]),
            ("buffer_last(g(), &data)", vec!["g()"]),
            ("text_first(text, g())", vec!["text"]),
            ("text_first(\"a\\0b\", g())", vec!["\"a\\0b\""]),
            ("text_last(g(), text)", vec!["g()"]),
            ("wide_length(&data, g())", vec![]),
            ("local_text(text, g())", vec![]),
        ] {
            let actual = model
                .evaluation
                .plans_at(span(source, call))
                .iter()
                .find_map(|plan| match plan {
                    EvaluationPlan::OrderedValues { captures } => Some(
                        captures
                            .iter()
                            .map(|capture| {
                                let operand = capture.operand();
                                &source[operand.start..operand.end]
                            })
                            .collect::<Vec<_>>(),
                    ),
                    _ => None,
                })
                .unwrap_or_default();
            assert_eq!(actual, expected, "{call}");
        }
        for (call, operand, length) in [
            (
                "buffer_first(&data, g())",
                "&data",
                ResolvedType::CInt(CIntKind::SizeT),
            ),
            ("buffer_last(g(), &data)", "&data", int(IntWidth::W16, true)),
        ] {
            let start = span(source, call).start + call.find(operand).unwrap();
            let site = Span::new(start, start + operand.len());
            assert!(matches!(
                model.extern_argument_check_at(site),
                Some(ExternArgumentCheck::Length { slice: ResolvedType::Slice { .. }, length: expected })
                    if *expected == length,
            ));
        }
        let text_call = span(source, "text_last(g(), text)");
        for operand in [
            span(source, "\"a\\0b\""),
            Span::new(text_call.end - 5, text_call.end - 1),
        ] {
            assert_eq!(
                model.extern_argument_check_at(operand),
                Some(&ExternArgumentCheck::CString),
            );
        }
        let text_first = model
            .call_function_at(span(source, "text_first(text, g())"))
            .unwrap();
        assert!(!model.extern_layouts.contains_key(&text_first));
        assert_eq!(model.extern_argument_check_at(span(source, "&data")), None);
    }

    fn value_captures(model: &SemanticModel, site: Span) -> Vec<ValueCapture> {
        model
            .evaluation
            .plans_at(site)
            .iter()
            .find_map(|plan| match plan {
                EvaluationPlan::OrderedValues { captures } => Some(
                    captures
                        .iter()
                        .map(|capture| match capture {
                            OperandCapture::Value { value, .. } => value.clone(),
                            _ => panic!("expected value capture"),
                        })
                        .collect(),
                ),
                _ => None,
            })
            .expect("an ordered value plan")
    }

    fn read_indices(model: &SemanticModel, site: Span) -> Vec<ValueCapture> {
        model
            .evaluation
            .plans_at(site)
            .iter()
            .find_map(|plan| match plan {
                EvaluationPlan::ReadAccess { indices } => Some(indices.clone()),
                _ => None,
            })
            .expect("a maximal read access plan")
    }

    fn aggregate_key(model: &SemanticModel, site: Span) -> TempKey {
        model
            .evaluation
            .plans_at(site)
            .iter()
            .find_map(|plan| match plan {
                EvaluationPlan::OrderedAggregate { key, .. } => Some(*key),
                _ => None,
            })
            .expect("an ordered aggregate plan")
    }

    #[test]
    fn runtime_checks_select_read_captures_and_all_assignment_anchors() {
        let source = "fn f() -> i32 { return 0; } fn g() -> i32 { return 0; } fn rhs() -> i32 { return 1; } fn run(i: i32) { let mut m: [[i32; 1]; 1] = [[0]]; m[f()][g()]; m[i][0]; m[i][0] = rhs(); m[i] = [rhs()]; m[i][0] = 1; }";
        let model = analyze(source);
        for chain in ["m[f()][g()]", "m[i][0]"] {
            let site = Span::new(
                source.find(chain).unwrap(),
                source.find(chain).unwrap() + chain.len(),
            );
            let captures = read_indices(&model, site);
            assert_eq!(captures.len(), 1);
            assert!(captures[0].bounds_checked);
            assert_eq!(captures[0].key.ordinal, 0);
        }
        for assignment in ["m[i][0] = rhs()", "m[i][0] = 1"] {
            let [EvaluationPlan::AssignmentPlace { anchors }] =
                model.evaluation.plans_at(span(source, assignment))
            else {
                panic!("missing place anchors")
            };
            assert_eq!(anchors.len(), 1);
            assert_eq!(
                &source[anchors[0].anchor.access.start..anchors[0].anchor.access.end],
                "m[i]"
            );
        }
        let anchors = &model
            .array_assignment_at(span(source, "m[i] = [rhs()]"))
            .unwrap()
            .anchors;
        assert_eq!(anchors.len(), 1);
        assert_eq!(
            &source[anchors[0].access.start..anchors[0].access.end],
            "m[i]"
        );
    }

    #[test]
    fn assignment_place_lookup_uses_first_expression_at_duplicate_span() {
        let program = parse("fn run(i: i32) { let mut m: [[i32; 1]; 1] = [[0]]; m[i][0] = 1; }");
        let model = analyze_semantics(&program).unwrap();
        let mut expressions = expressions(&program.functions);
        let place = expressions
            .iter()
            .find_map(|expression| match expression {
                Expression::Assign { left, .. } => Some(left.as_ref()),
                _ => None,
            })
            .unwrap();
        let Expression::Identifier(mut duplicate) = access_path(place, &mut Vec::new()).clone()
        else {
            panic!("identifier root")
        };
        duplicate.token.span = place.span();
        let duplicate = Expression::Identifier(duplicate);
        expressions.push(&duplicate);
        model.evaluation.validate_completeness(&expressions, &model);
        expressions.pop();
        expressions.insert(0, &duplicate);
        assert!(
            std::panic::catch_unwind(|| {
                model.evaluation.validate_completeness(&expressions, &model);
            })
            .is_err()
        );
    }

    #[test]
    fn runtime_checks_propagate_to_values_aggregates_and_literal_roots() {
        let source = "struct Box { items: [i32; 1] } fn mark() -> i32 { return 0; } fn take(a: i32, b: i32) {} fn run(a: [i32; 1], i: i32) { take(a[i], mark()); let values: [i32; 2] = [a[i], mark()]; Box { items: [mark()] }.items[i]; Box { items: [0] }.items[i]; }";
        let model = analyze(source);
        let captures = value_captures(&model, span(source, "take(a[i], mark())"));
        assert_eq!(captures.len(), 1);
        assert!(!captures[0].bounds_checked);
        aggregate_key(&model, span(source, "[a[i], mark()]"));
        for root in ["Box { items: [mark()] }", "Box { items: [0] }"] {
            aggregate_key(&model, span(source, root));
            assert!(read_indices(&model, span(source, &format!("{root}.items[i]"))).is_empty());
        }
    }

    #[test]
    fn runtime_check_plan_cannot_lose_its_checked_marker_or_capture() {
        let program = parse("fn run(m: [[i32; 1]; 1], i: i32) -> i32 { return m[i][0]; }");
        let model = analyze_semantics(&program).unwrap();
        let mut table = model.evaluation.clone();
        let EvaluationPlan::ReadAccess { indices } = &mut table.entries[0].1[0] else {
            panic!("read plan")
        };
        indices[0].bounds_checked = false;
        assert!(std::panic::catch_unwind(|| table.validate(&program, &model)).is_err());
        let mut table = model.evaluation.clone();
        table.entries.clear();
        table.requests.clear();
        assert!(std::panic::catch_unwind(|| table.validate(&program, &model)).is_err());
    }

    #[test]
    fn only_runtime_index_captures_are_bounds_checked() {
        let source = "fn i() -> i32 { return 0; } fn j() -> i32 { return 1; } fn f(a: [[i32; 3]; 3]) -> i32 { i() < j(); return a[i()][j()]; }";
        let model = analyze(source);
        for (captures, checked) in [
            (value_captures(&model, span(source, "i() < j()")), false),
            (read_indices(&model, span(source, "a[i()][j()]")), true),
        ] {
            assert!(!captures.is_empty());
            assert!(
                captures
                    .iter()
                    .all(|capture| capture.bounds_checked == checked)
            );
        }
    }

    #[test]
    fn completed_plans_use_final_nested_pending_float_widths() {
        for (annotation, width) in [("", FloatWidth::F64), (": f32", FloatWidth::F32)] {
            let source = format!(
                "fn f() {{ let x{annotation} = ((1.0 / 2.0) * (3.0 / 4.0)) + (5.0 / 6.0); }}"
            );
            let model = analyze(&source);
            for text in [
                "1.0 / 2.0) * (3.0 / 4.0",
                "1.0 / 2.0) * (3.0 / 4.0)) + (5.0 / 6.0",
            ] {
                let captures = value_captures(&model, span(&source, text));
                assert_eq!(captures.len(), 1);
                assert_eq!(captures[0].ty, ResolvedType::Float(width));
            }
            assert_eq!(model.float_operation_sites().len(), 5);
            assert!(
                model
                    .float_operation_sites()
                    .iter()
                    .all(|(_, plan)| plan.width == width)
            );
            assert_eq!(model.evaluation.requests.len(), 2);
        }
    }

    #[test]
    fn sensitivity_propagates_through_stable_operations_without_folding_checks() {
        let source = "fn called() -> i32 { return 1; } fn f(a: i32, b: i32, small: u8) { let pure = (a & b) < (small as i32); let one = (a + b) < (small as i32); let checked = (1 + 2) < (a << b); let inherited = ((called() & a) as i64) < ((a + b) as i64); let narrowed = (a as u8) == (b as u8); let neg = (-a) < (-b); let shorted = (called() < called()) && (called() < called()); }";
        let model = analyze(source);
        for text in [
            "a & b) < (small as i32",
            "a + b) < (small as i32",
            "called() < called()) && (called() < called()",
        ] {
            assert!(
                model.evaluation.plans_at(span(source, text)).is_empty(),
                "{text}"
            );
        }
        for text in [
            "1 + 2) < (a << b",
            "called() & a) as i64) < ((a + b) as i64",
            "a as u8) == (b as u8",
            "-a) < (-b",
        ] {
            assert_eq!(
                value_captures(&model, span(source, text)).len(),
                1,
                "{text}"
            );
        }
        assert_eq!(
            model
                .evaluation
                .entries
                .iter()
                .filter(|(_, plans)| plans
                    .iter()
                    .any(|plan| matches!(plan, EvaluationPlan::OrderedValues { .. })))
                .count(),
            6
        );
    }

    #[test]
    fn integer_cast_sensitivity_agrees_with_actual_helper_guards_for_all_pairs() {
        let types = [
            ("i8", IntWidth::W8, true),
            ("i16", IntWidth::W16, true),
            ("i32", IntWidth::W32, true),
            ("i64", IntWidth::W64, true),
            ("u8", IntWidth::W8, false),
            ("u16", IntWidth::W16, false),
            ("u32", IntWidth::W32, false),
            ("u64", IntWidth::W64, false),
        ];
        for (source_name, source_width, source_signed) in types {
            for (target_name, target_width, target_signed) in types {
                let plan = crate::types::CastPlan {
                    source: int(source_width, source_signed),
                    target: int(target_width, target_signed),
                };
                let source = format!(
                    "#[export] fn convert(n: {source_name}) -> {target_name} {{ return n as {target_name}; }}"
                );
                let output = crate::compile(crate::CompileInput {
                    source_name: "cast-pair.cyt",
                    source: &source,
                })
                .unwrap();
                // この入力には条件文がないので、実生成helperのifが検査の独立したoracle。
                assert_eq!(
                    plan.needs_check(),
                    output.contains("if ("),
                    "{source_name} -> {target_name}: {output}"
                );
                let source = format!(
                    "fn compare(a: {source_name}, b: {source_name}) -> bool {{ return (a as {target_name}) == (b as {target_name}); }}"
                );
                let model = analyze(&source);
                let expression = format!("a as {target_name}) == (b as {target_name}");
                assert_eq!(
                    !model
                        .evaluation
                        .plans_at(span(&source, &expression))
                        .is_empty(),
                    plan.needs_check(),
                    "{source_name} -> {target_name}"
                );
            }
        }
    }

    #[test]
    fn aggregate_plans_preserve_source_order_and_reuse_exact_legacy_storage() {
        let source = "struct P { a: i32, b: i32 } fn a() -> i32 { return 1; } fn b() -> i32 { return 2; } fn returned() -> [i32; 2] { return [a(), b()]; } fn f() { let pure = P { b: 1, a: 2 }; let single = P { b: a(), a: 3 }; let p = P { b: b(), a: a() }; let mut values: [i32; 2] = [b(), a()]; values = [a(), a()]; let grid: [[i32; 2]; 2] = [[a(), b()], [b(), b()]]; }";
        let model = analyze(source);
        for text in ["P { b: 1, a: 2 }", "P { b: a(), a: 3 }"] {
            assert!(model.evaluation.plans_at(span(source, text)).is_empty());
        }
        let p = span(source, "P { b: b(), a: a() }");
        assert_eq!(aggregate_key(&model, p).role, TempRole::AggregateValue);
        let members = &unique_at(&model.evaluation_candidates.aggregates, p).members;
        assert_eq!(
            members
                .iter()
                .map(|member| &source[member.span.start..member.span.end])
                .collect::<Vec<_>>(),
            ["b()", "a()"]
        );
        for text in ["[b(), a()]", "[[a(), b()], [b(), b()]]", "[b(), b()]"] {
            assert_eq!(
                aggregate_key(&model, span(source, text)).role,
                TempRole::AggregateValue,
                "{text}"
            );
        }
        let returned = model.array_literal_value_sites()[0].0;
        let assigned = model.array_assignment_sites()[0].1.literal.unwrap();
        for site in [returned, assigned] {
            assert_eq!(aggregate_key(&model, site), key(site, TempRole::Legacy, 0));
            assert!(
                !model
                    .evaluation
                    .requests
                    .iter()
                    .any(|request| request.key.owner == site)
            );
        }
    }

    #[test]
    fn read_access_plans_are_maximal_and_keep_independent_index_plans() {
        let source = "struct P { grid: [[i32; 2]; 2] } fn i() -> i32 { return 0; } fn j() -> i32 { return 1; } fn pick() -> [i32; 2] { return [0, 1]; } fn make() -> P { return P { grid: [[1, 2], [3, 4]] }; } fn f(m: [[i32; 2]; 2]) -> i32 { let pure = m[0][1]; let single = m[i()][0]; let pair = m[i()][j()]; return make().grid[i()][pick()[j()]]; }";
        let model = analyze(source);
        for text in ["m[0][1]", "make().grid", "make().grid[i()]"] {
            assert!(
                model.evaluation.plans_at(span(source, text)).is_empty(),
                "{text}"
            );
        }
        for text in ["m[i()][0]", "m[i()][j()]", "make().grid[i()][pick()[j()]]"] {
            let site = span(source, text);
            let indices = read_indices(&model, site);
            assert_eq!(indices.len(), 1);
            assert_eq!(
                &source[indices[0].operand.start..indices[0].operand.end],
                "i()"
            );
            assert_eq!(indices[0].key, key(site, TempRole::AccessIndex, 0));
        }
        assert!(read_indices(&model, span(source, "pick()[j()]")).is_empty());
        assert_eq!(model.call_result_sites().len(), 2);
    }

    #[test]
    fn literal_and_call_roots_have_read_plans_even_without_index_captures() {
        let source = "struct P { a: i32, b: i32, row: [i32; 2] } fn a() -> i32 { return 0; } fn b() -> i32 { return 1; } fn make() -> P { return P { a: 0, b: 1, row: [1, 2] }; } fn f() -> i32 { let member = P { b: b(), a: a(), row: [1, 2] }.a; let forced = P { a: a(), b: 0, row: [1, 2] }.row[b()]; return make().a; }";
        let model = analyze(source);
        for (chain, root) in [
            (
                "P { b: b(), a: a(), row: [1, 2] }.a",
                "P { b: b(), a: a(), row: [1, 2] }",
            ),
            (
                "P { a: a(), b: 0, row: [1, 2] }.row[b()]",
                "P { a: a(), b: 0, row: [1, 2] }",
            ),
        ] {
            assert!(read_indices(&model, span(source, chain)).is_empty());
            assert_eq!(
                aggregate_key(&model, span(source, root)).role,
                TempRole::AggregateValue
            );
        }
        assert!(read_indices(&model, span(source, "make().a")).is_empty());
        assert!(
            !model
                .evaluation
                .requests
                .iter()
                .any(|request| request.key.role == TempRole::AccessIndex)
        );
    }

    #[test]
    fn same_site_backing_and_projected_capture_have_distinct_roles() {
        let source = "struct P { row: [i32; 2] } fn a() -> i32 { return 0; } fn b() -> i32 { return 1; } fn make() -> P { return P { row: [1, 2] }; } fn take(x: [i32; 2], y: [i32; 2]) {} fn objects(x: P, y: P) {} fn f() { take(make().row, make().row); objects(P { row: [a(), b()] }, make()); }";
        let model = analyze(source);
        let captured = &value_captures(&model, span(source, "take(make().row, make().row)"))[0];
        let backing = model.call_result_at(captured.operand).unwrap();
        assert_eq!(backing.ty, ResolvedType::Struct(StructId(0)));
        assert_eq!(captured.ty, array(int(IntWidth::W32, true), 2));
        assert_eq!(captured.key.owner, captured.operand);
        assert_ne!(captured.key, key(captured.operand, TempRole::Legacy, 0));
        assert_eq!(
            model
                .evaluation
                .requests
                .iter()
                .filter(|request| request.key.owner == captured.operand)
                .count(),
            1
        );
    }

    #[test]
    fn assignment_places_select_needed_anchors_and_preserve_index_read_context() {
        let source = "fn i() -> i32 { return 0; } fn j() -> i32 { return 1; } fn value() -> i32 { return 3; } fn pick() -> [i32; 2] { return [0, 1]; } fn f() { let mut m: [[i32; 2]; 2] = [[1, 2], [3, 4]]; m[0][1] = value(); m[i()][0] = 1; m[i()][j()] = value(); m[pick()[i()]][j()] = value(); m[i()] = [value(), value()]; }";
        let model = analyze(source);
        assert!(
            model
                .evaluation
                .plans_at(span(source, "m[0][1] = value()"))
                .is_empty()
        );
        let [EvaluationPlan::AssignmentPlace { anchors }] =
            model.evaluation.plans_at(span(source, "m[i()][0] = 1"))
        else {
            panic!("runtime place plan")
        };
        assert_eq!(anchors.len(), 1);
        assert_eq!(
            &source[anchors[0].anchor.access.start..anchors[0].anchor.access.end],
            "m[i()]"
        );
        for text in ["m[i()][j()] = value()", "m[pick()[i()]][j()] = value()"] {
            let site = span(source, text);
            let [EvaluationPlan::AssignmentPlace { anchors }] = model.evaluation.plans_at(site)
            else {
                panic!("missing place plan")
            };
            assert_eq!(anchors.len(), 2);
            assert_eq!(anchors[0].anchor.ty, array(int(IntWidth::W32, true), 2));
            assert_eq!(anchors[1].anchor.ty, int(IntWidth::W32, true));
            assert!(anchors[0].anchor.access.end < anchors[1].anchor.access.end);
            assert!(
                anchors
                    .iter()
                    .all(|capture| capture.key.role == TempRole::PlaceAnchor)
            );
        }
        assert!(
            model
                .evaluation
                .plans_at(span(source, "m[i()][j()]"))
                .is_empty(),
            "place main path must not request unused read storage"
        );
        assert!(
            read_indices(&model, span(source, "pick()[i()]")).is_empty(),
            "the independent index keeps its call backing"
        );
        let array_assign = span(source, "m[i()] = [value(), value()]");
        assert!(model.array_assignment_at(array_assign).is_some());
        assert!(model.evaluation.plans_at(array_assign).is_empty());
        assert!(
            model
                .evaluation
                .requests
                .iter()
                .filter(|request| request.key.role == TempRole::PlaceAnchor)
                .all(|request| request.kind == EvaluationTempKind::PlacePointer)
        );
    }

    #[test]
    fn evaluation_storage_accepts_unit_and_unit_arrays() {
        assert_value_type(&ResolvedType::Unit);
        assert_value_type(&array(ResolvedType::Unit, 2));
    }

    #[test]
    fn evaluation_storage_rejects_unresolved_and_invalid_types() {
        for ty in [
            ResolvedType::Unknown,
            array(ResolvedType::Unknown, 2),
            array(ResolvedType::Unit, 0),
            ResolvedType::Tuple(vec![ResolvedType::Unit]),
        ] {
            assert!(std::panic::catch_unwind(|| assert_value_type(&ty)).is_err());
        }
    }

    #[test]
    fn evaluation_storage_keeps_slice_and_function_parameter_restrictions() {
        for element in [ResolvedType::Unit, array(ResolvedType::Unit, 2)] {
            let slice = ResolvedType::Slice {
                element: Box::new(element.clone()),
                access: ReferenceAccess::Shared,
            };
            let function = ResolvedType::Function {
                parameters: vec![element.clone()],
                return_type: Box::new(ResolvedType::Unit),
            };
            let allowed = element != ResolvedType::Unit;
            assert_eq!(
                std::panic::catch_unwind(|| assert_slice_type(&slice)).is_ok(),
                allowed
            );
            assert_eq!(
                std::panic::catch_unwind(|| assert_value_type(&function)).is_ok(),
                allowed
            );
        }
    }

    #[test]
    fn completed_plans_capture_unit_and_unit_arrays() {
        let source = "fn a() -> i32 { return 1; } fn b() -> i32 { return 2; }
                      fn take(x: i32, y: i32) {} fn f() { take(a(), b()); }";
        let program = parse(source);
        let mut model = analyze_semantics(&program).unwrap();
        let site = span(source, "take(a(), b())");
        for ty in [ResolvedType::Unit, array(ResolvedType::Unit, 2)] {
            // 型検査でUnitの引数を許す前に、計画への入力だけを差し替える。
            let (_, ValueCandidate::Call { arguments }) = model
                .evaluation_candidates
                .values
                .iter_mut()
                .find(|(owner, _)| *owner == site)
                .unwrap()
            else {
                panic!("expected a call candidate");
            };
            let CallOperand::Value(first) = &mut arguments[0] else {
                panic!("expected a value argument");
            };
            first.ty = ty.clone();
            let table = plan_evaluation(&program.functions, &model);
            let [EvaluationPlan::OrderedValues { captures }] = table.plans_at(site) else {
                panic!("expected ordered argument evaluation");
            };
            assert_eq!(captures.len(), 1);
            assert_eq!(captures[0].operand(), span(source, "a()"));
            assert_eq!(captures[0].ty(), &ty);
            assert_eq!(table.requests.len(), 1);
            assert_eq!(table.requests[0].ty, ty);
        }
    }

    #[test]
    fn completed_plans_reject_mismatched_unit_requests() {
        let program = parse("fn a() -> i32 { return 1; } fn f() -> bool { return a() < a(); }");
        let model = analyze_semantics(&program).unwrap();
        assert_eq!(model.evaluation.requests[0].ty, int(IntWidth::W32, true));
        for ty in [ResolvedType::Unit, array(ResolvedType::Unit, 2)] {
            let mut invalid = model.evaluation.clone();
            invalid.requests[0].ty = ty;
            let error =
                std::panic::catch_unwind(|| invalid.validate(&program, &model)).unwrap_err();
            assert_eq!(
                error.downcast_ref::<&str>(),
                Some(&"orphan or mismatched evaluation temporary request")
            );
        }
    }

    #[test]
    fn completed_plan_invariants_reject_missing_duplicate_and_invalid_storage() {
        let source = "fn a() -> i32 { return 1; } fn f() -> bool { return a() < a(); }";
        let program = parse(source);
        let model = analyze_semantics(&program).unwrap();
        let reject = |table: EvaluationTable| {
            assert!(std::panic::catch_unwind(|| table.validate(&program, &model)).is_err());
        };
        let mut missing_request = model.evaluation.clone();
        missing_request.requests.clear();
        reject(missing_request);
        let mut missing_plan = model.evaluation.clone();
        missing_plan.entries.clear();
        reject(missing_plan);
        reject(EvaluationTable::default());
        let mut duplicate_request = model.evaluation.clone();
        duplicate_request
            .requests
            .push(duplicate_request.requests[0].clone());
        reject(duplicate_request);
        let mut duplicate_role = model.evaluation.clone();
        let duplicate = duplicate_role.entries[0].1[0].clone();
        duplicate_role.entries[0].1.push(duplicate);
        reject(duplicate_role);
        let mut wrong_role = model.evaluation.clone();
        wrong_role.requests[0].key.role = TempRole::AggregateValue;
        reject(wrong_role);
        for ty in [ResolvedType::Unknown, array(ResolvedType::Unknown, 2)] {
            let mut invalid = model.evaluation.clone();
            invalid.requests[0].ty = ty;
            reject(invalid);
        }
        for duplicate in [false, true] {
            let mut invalid = model.clone();
            if duplicate {
                invalid
                    .evaluation_candidates
                    .values
                    .push(invalid.evaluation_candidates.values[0].clone());
            } else {
                invalid.evaluation_candidates.values.clear();
            }
            assert!(
                std::panic::catch_unwind(|| plan_evaluation(&program.functions, &invalid)).is_err()
            );
        }
    }

    #[test]
    fn completed_plan_invariants_reject_missing_empty_read_plan_and_off_path_index() {
        let source = "fn i() -> i32 { return 0; } fn make() -> [[i32; 2]; 2] { return [[1, 2], [3, 4]]; } fn f() -> i32 { return make()[i()][make()[i()][0]]; }";
        let program = parse(source);
        let model = analyze_semantics(&program).unwrap();
        let root = span(source, "make()[i()][make()[i()][0]]");
        let nested = span(source, "make()[i()][0]");
        let mut missing = model.evaluation.clone();
        missing.entries.retain(|(site, _)| *site != nested);
        assert!(std::panic::catch_unwind(|| missing.validate(&program, &model)).is_err());
        let mut wrong_path = model.evaluation.clone();
        let (_, plans) = wrong_path
            .entries
            .iter_mut()
            .find(|(site, _)| *site == root)
            .unwrap();
        let EvaluationPlan::ReadAccess { indices } = &mut plans[0] else {
            panic!("read plan")
        };
        indices[0].operand = span(source, "i()");
        assert!(std::panic::catch_unwind(|| wrong_path.validate(&program, &model)).is_err());
    }

    #[test]
    fn validated_boundary_exposes_only_completed_plans_and_preserves_error_gate() {
        let source = "fn a() -> i32 { return 1; } fn f() -> bool { return a() == a(); }";
        let program = parse(source);
        let validated = crate::validated::validate_program(&program).unwrap();
        let site = span(source, "a() == a()");
        let [EvaluationPlan::OrderedValues { captures }] = validated.evaluation_plans_at(site)
        else {
            panic!("completed plan missing")
        };
        assert_eq!(
            validated.evaluation_temp_requests(),
            &[EvaluationTempRequest {
                key: captures[0].key(),
                ty: int(IntWidth::W32, true),
                kind: EvaluationTempKind::Value,
            }]
        );
        for (source, expected) in [
            (
                "fn f() { let n = (1.0 / 0.0) + absent(); }",
                "undefined function",
            ),
            ("fn f() { let x = true; x = false; }", "immutable"),
            (
                "fn make() -> [i32; 2] { return [1, 2]; } fn f() { make()[0] = 3; }",
                "invalid left-hand side",
            ),
            (
                "fn f() { let x: [i32; 2] = [1, 2]; let y = x == x; }",
                "does not accept",
            ),
        ] {
            let program = parse(source);
            let errors = crate::validated::validate_program(&program).unwrap_err();
            assert!(
                errors.iter().any(|error| error.message.contains(expected)),
                "{source}: {errors:?}"
            );
        }
    }

    #[test]
    fn completed_comparisons_and_float_arithmetic_capture_original_operand_types() {
        for (ty_name, ty, operators, literal) in [
            (
                "u64",
                int(IntWidth::W64, false),
                &["==", "!=", "<", "<=", ">", ">="][..],
                "1",
            ),
            ("bool", ResolvedType::Bool, &["==", "!="][..], "true"),
            (
                "f32",
                ResolvedType::Float(FloatWidth::F32),
                &["+", "-", "*", "==", "!=", "<", "<=", ">", ">="][..],
                "1.0",
            ),
            (
                "f64",
                ResolvedType::Float(FloatWidth::F64),
                &["+", "-", "*", "==", "!=", "<", "<=", ">", ">="][..],
                "1.0",
            ),
        ] {
            for operator in operators {
                let source = format!(
                    "fn a() -> {ty_name} {{ return {literal}; }} fn f() {{ let result = a() {operator} a(); }}"
                );
                let model = analyze(&source);
                let captures =
                    value_captures(&model, span(&source, &format!("a() {operator} a()")));
                assert_eq!(captures.len(), 1);
                assert_eq!(captures[0].ty, ty);
            }
        }
    }

    #[test]
    fn literal_backing_and_outer_value_capture_share_a_site_but_not_a_key() {
        let source = "struct P { a: i32, b: i32 } fn a() -> i32 { return 1; } fn take(x: P, y: P) {} fn f() { take(P { a: a(), b: a() }, P { a: a(), b: 0 }); }";
        let model = analyze(source);
        let literal = span(source, "P { a: a(), b: a() }");
        let storage = aggregate_key(&model, literal);
        let captures = value_captures(
            &model,
            span(source, "take(P { a: a(), b: a() }, P { a: a(), b: 0 })"),
        );
        assert_eq!(captures[0].key.owner, literal);
        assert_eq!(storage.owner, literal);
        assert_ne!(captures[0].key, storage);
        assert_eq!(
            model
                .evaluation
                .requests
                .iter()
                .filter(|request| request.key.owner == literal)
                .count(),
            2
        );
    }

    #[test]
    fn indices_keep_source_ordinals_and_place_anchors_every_runtime_stage() {
        let source = "fn i() -> i32 { return 0; } fn j() -> i32 { return 1; } fn f(m: [[[i32; 2]; 2]; 2]) { let v = m[0][i()][j()]; let mut n: [[i32; 2]; 2] = [[1, 2], [3, 4]]; n[i()][j()] = 1; }";
        let model = analyze(source);
        let chain = span(source, "m[0][i()][j()]");
        assert_eq!(
            read_indices(&model, chain)[0].key,
            key(chain, TempRole::AccessIndex, 1)
        );
        let assignment = span(source, "n[i()][j()] = 1");
        let [EvaluationPlan::AssignmentPlace { anchors }] = model.evaluation.plans_at(assignment)
        else {
            panic!("place plan")
        };
        assert_eq!(anchors.len(), 2);
        assert_eq!(
            &source[anchors[0].anchor.access.start..anchors[0].anchor.access.end],
            "n[i()]"
        );
        assert_eq!(
            &source[anchors[1].anchor.access.start..anchors[1].anchor.access.end],
            "n[i()][j()]"
        );
    }

    #[test]
    fn comparison_candidates_keep_operand_types_instead_of_bool_result() {
        for (ty_name, ty, operators) in [
            (
                "u64",
                int(IntWidth::W64, false),
                &["==", "!=", "<", "<=", ">", ">="][..],
            ),
            (
                "f32",
                ResolvedType::Float(FloatWidth::F32),
                &["==", "!=", "<", "<=", ">", ">="][..],
            ),
            ("bool", ResolvedType::Bool, &["==", "!="][..]),
        ] {
            for op in operators {
                let expression = format!("left {op} right");
                let source = format!(
                    "fn compare(left: {ty_name}, right: {ty_name}) -> bool {{ return {expression}; }}"
                );
                let model = analyze(&source);
                assert_eq!(
                    value_at(&model, span(&source, &expression)),
                    &ValueCandidate::Comparison {
                        left: TypedOperand {
                            span: span(&source, "left"),
                            ty: ty.clone()
                        },
                        right: TypedOperand {
                            span: span(&source, "right"),
                            ty: ty.clone()
                        },
                    }
                );
                assert_eq!(
                    model.resolved_type_at(span(&source, "compare")),
                    &ResolvedType::Bool
                );
            }
        }
    }

    #[test]
    fn float_candidates_include_pending_nested_and_known_paths() {
        let source = "fn f(x: f32) { let a = (1.0 + 2.0) * (3.0 - 4.0); let b = (5.0 + 6.0) + x; let c: f32 = x * 7.0; let d = (8.0 + 9.0) < 10.0; }";
        let model = analyze(source);
        for (expression, width) in [
            ("1.0 + 2.0", FloatWidth::F64),
            ("3.0 - 4.0", FloatWidth::F64),
            ("(1.0 + 2.0) * (3.0 - 4.0)", FloatWidth::F64),
            ("5.0 + 6.0", FloatWidth::F32),
            ("(5.0 + 6.0) + x", FloatWidth::F32),
            ("x * 7.0", FloatWidth::F32),
            ("8.0 + 9.0", FloatWidth::F64),
        ] {
            // 括弧はASTに残らないので、式の端の括弧だけ取り除いたspanを使います。
            let site = span(
                source,
                expression.trim_start_matches('(').trim_end_matches(')'),
            );
            let ValueCandidate::FloatArithmetic { left, right, .. } = value_at(&model, site) else {
                panic!("expected a float candidate at {site:?}");
            };
            assert_eq!(
                model
                    .float_plan_at(site)
                    .expect("final FloatPlan is authoritative")
                    .width,
                width
            );
            assert!(site.start <= left.start && left.end < right.start && right.end <= site.end);
        }
        assert_eq!(model.evaluation_candidates.values.len(), 8);
    }

    #[test]
    fn call_candidates_keep_zero_one_and_mixed_argument_types() {
        let source = "struct P { x: i16 } fn zero() {} fn one(x: bool) {} fn take(n: u8, p: P, a: [i64; 2]) {} fn f() { zero(); one(true); take(1u8, P { x: 2 }, [3, 4]); }";
        let model = analyze(source);
        assert_eq!(
            value_at(&model, span(source, "zero()")),
            &ValueCandidate::Call { arguments: vec![] }
        );
        assert_eq!(
            value_at(&model, span(source, "one(true)")),
            &ValueCandidate::Call {
                arguments: vec![CallOperand::Value(TypedOperand {
                    span: span(source, "true"),
                    ty: ResolvedType::Bool
                })],
            }
        );
        assert_eq!(
            value_at(&model, span(source, "take(1u8, P { x: 2 }, [3, 4])")),
            &ValueCandidate::Call {
                arguments: vec![
                    CallOperand::Value(TypedOperand {
                        span: span(source, "1u8"),
                        ty: int(IntWidth::W8, false)
                    }),
                    CallOperand::Value(TypedOperand {
                        span: span(source, "P { x: 2 }"),
                        ty: ResolvedType::Struct(StructId(0))
                    }),
                    CallOperand::Value(TypedOperand {
                        span: span(source, "[3, 4]"),
                        ty: array(int(IntWidth::W64, true), 2)
                    }),
                ],
            }
        );
        assert_eq!(model.array_literal_values.sites().len(), 1);
        assert_eq!(
            model.array_literal_values.sites()[0].0,
            span(source, "[3, 4]")
        );
    }

    #[test]
    fn reference_plans_keep_addresses_const_and_anchor_every_runtime_stage() {
        let source = "fn i() -> i32 { return 0; } fn g(p: &i32, n: i32) {} fn f(p: &[[i32; 2]; 2]) { g(&p[i()][i()], i()); g(&p[0][0], i()); }";
        let model = analyze(source);
        let argument = span(source, "&p[i()][i()]");
        let plans = model.evaluation.plans_at(argument);
        let [
            EvaluationPlan::ReferencePlace {
                access, anchors, ..
            },
        ] = plans
        else {
            panic!("reference place plan");
        };
        assert_eq!(*access, ReferenceAccess::Shared);
        assert_eq!(anchors.len(), 2);
        assert_eq!(anchors[0].anchor.access, span(source, "p[i()]"));
        assert_eq!(anchors[1].anchor.access, span(source, "p[i()][i()]"));
        for (ordinal, anchor) in anchors.iter().enumerate() {
            assert_eq!(
                anchor.key,
                key(argument, TempRole::ReferenceAnchor, ordinal)
            );
        }
        let [EvaluationPlan::OrderedValues { captures }] = model
            .evaluation
            .plans_at(span(source, "g(&p[i()][i()], i())"))
        else {
            panic!("ordered reference call");
        };
        assert_eq!(
            captures,
            &[OperandCapture::ReferenceAddress {
                call_operand: None,
                argument,
                ty: int(IntWidth::W32, true),
                access: ReferenceAccess::Shared,
                key: key(argument, TempRole::ReferenceAddress, 0),
            }]
        );
        assert!(
            model
                .evaluation
                .plans_at(span(source, "g(&p[0][0], i())"))
                .is_empty()
        );
        assert!(
            matches!(model.evaluation.plans_at(span(source, "&p[0][0]")), [EvaluationPlan::ReferencePlace { anchors, .. }] if anchors.is_empty())
        );
        assert!(
            model
                .evaluation
                .requests
                .iter()
                .all(|request| request.kind == EvaluationTempKind::ReadOnlyPlacePointer)
        );
    }

    #[test]
    fn reference_plan_invariants_reject_missing_addresses_wrong_const_and_path_keys() {
        let source = "fn i() -> i32 { return 0; } fn g(p: &i32, n: i32) {} fn f(p: &[[i32; 2]; 2]) { g(&p[i()][i()], i()); g(&p[0][0], 0); }";
        let program = parse(source);
        let model = analyze_semantics(&program).unwrap();
        let argument = span(source, "&p[i()][i()]");
        let reject = |table: EvaluationTable| {
            assert!(std::panic::catch_unwind(|| table.validate(&program, &model)).is_err())
        };
        for site in [
            argument,
            span(source, "&p[0][0]"),
            span(source, "g(&p[i()][i()], i())"),
        ] {
            let mut missing = model.evaluation.clone();
            missing.entries.retain(|(owner, _)| *owner != site);
            missing
                .requests
                .retain(|request| request.key.owner != argument);
            reject(missing);
        }
        let mut wrong_const = model.evaluation.clone();
        wrong_const.requests[0].kind = EvaluationTempKind::PlacePointer;
        reject(wrong_const);
        let mut wrong_path = model.evaluation.clone();
        let (_, plans) = wrong_path
            .entries
            .iter_mut()
            .find(|(site, _)| *site == argument)
            .unwrap();
        let EvaluationPlan::ReferencePlace { anchors, .. } = &mut plans[0] else {
            panic!("reference place")
        };
        anchors.swap(0, 1);
        wrong_path.requests = wrong_path
            .entries
            .iter()
            .flat_map(|(_, plans)| plans.iter().flat_map(plan_requests))
            .collect();
        reject(wrong_path);
        let mut wrong_ordinal = model.evaluation.clone();
        let (_, plans) = wrong_ordinal
            .entries
            .iter_mut()
            .find(|(site, _)| *site == argument)
            .unwrap();
        let EvaluationPlan::ReferencePlace { anchors, .. } = &mut plans[0] else {
            panic!("reference place")
        };
        anchors[0].key.ordinal = 3;
        wrong_ordinal.requests = wrong_ordinal
            .entries
            .iter()
            .flat_map(|(_, plans)| plans.iter().flat_map(plan_requests))
            .collect();
        reject(wrong_ordinal);
        let mut wrong_value = model.evaluation.clone();
        let (_, plans) = wrong_value
            .entries
            .iter_mut()
            .find(|(site, _)| *site == span(source, "g(&p[i()][i()], i())"))
            .unwrap();
        let EvaluationPlan::OrderedValues { captures } = &mut plans[0] else {
            panic!("ordered call")
        };
        captures[0] = OperandCapture::Value {
            call_operand: None,
            value: ValueCapture {
                operand: argument,
                ty: int(IntWidth::W32, true),
                key: key(argument, TempRole::OperandValue, 0),
                bounds_checked: false,
            },
        };
        wrong_value.requests = wrong_value
            .entries
            .iter()
            .flat_map(|(_, plans)| plans.iter().flat_map(plan_requests))
            .collect();
        reject(wrong_value);
    }

    #[test]
    fn aggregate_candidates_keep_nested_types_and_source_field_order() {
        let source = "struct P { first: i16, second: [[u8; 2]; 2] } fn f() -> P { return P { second: [[1, 2], [3, 4]], first: 5 }; }";
        let model = analyze(source);
        let candidates = &model.evaluation_candidates.aggregates;
        let at = |text| {
            &candidates
                .iter()
                .find(|(owner, _)| *owner == span(source, text))
                .unwrap()
                .1
        };
        let row = array(int(IntWidth::W8, false), 2);
        assert_eq!(
            at("P { second: [[1, 2], [3, 4]], first: 5 }"),
            &AggregateCandidate {
                ty: ResolvedType::Struct(StructId(0)),
                members: vec![
                    TypedOperand {
                        span: span(source, "[[1, 2], [3, 4]]"),
                        ty: array(row.clone(), 2)
                    },
                    TypedOperand {
                        span: span(source, "5"),
                        ty: int(IntWidth::W16, true)
                    },
                ],
            }
        );
        assert_eq!(
            at("[[1, 2], [3, 4]]")
                .members
                .iter()
                .map(|m| (&source[m.span.start..m.span.end], &m.ty))
                .collect::<Vec<_>>(),
            vec![("[1, 2]", &row), ("[3, 4]", &row)]
        );
        for literal in ["[1, 2]", "[3, 4]"] {
            assert_eq!(at(literal).ty, row);
            assert!(
                at(literal)
                    .members
                    .iter()
                    .all(|m| m.ty == int(IntWidth::W8, false))
            );
        }
        assert_eq!(candidates.len(), 4);
    }

    #[test]
    fn access_candidates_record_each_index_and_preserve_call_result_backing() {
        let source = "struct P { x: i32 } fn grid() -> [[P; 2]; 2] { return [[P { x: 1 }, P { x: 2 }], [P { x: 3 }, P { x: 4 }]]; } fn pick() -> [u16; 1] { return [0]; } fn f(i: u8) -> i32 { return grid()[i][pick()[0u8]].x; }";
        let model = analyze(source);
        let candidates = &model.evaluation_candidates.accesses;
        let p = ResolvedType::Struct(StructId(0));
        for (access, base, base_ty, index, index_ty, result) in [
            (
                "grid()[i]",
                "grid()",
                array(array(p.clone(), 2), 2),
                "i",
                int(IntWidth::W8, false),
                array(p.clone(), 2),
            ),
            (
                "pick()[0u8]",
                "pick()",
                array(int(IntWidth::W16, false), 1),
                "0u8",
                int(IntWidth::W8, false),
                int(IntWidth::W16, false),
            ),
            (
                "grid()[i][pick()[0u8]]",
                "grid()[i]",
                array(p.clone(), 2),
                "pick()[0u8]",
                int(IntWidth::W16, false),
                p,
            ),
        ] {
            assert_eq!(
                candidates
                    .iter()
                    .find(|(owner, _)| *owner == span(source, access))
                    .unwrap()
                    .1,
                AccessCandidate {
                    array: TypedOperand {
                        span: span(source, base),
                        ty: base_ty
                    },
                    index: TypedOperand {
                        span: Span::new(
                            span(source, access).end - index.len() - 1,
                            span(source, access).end - 1,
                        ),
                        ty: index_ty
                    },
                    result,
                }
            );
        }
        assert_eq!(candidates.len(), 3);
        let plan = model
            .call_results
            .plan_at(span(source, "grid()[i][pick()[0u8]].x"))
            .unwrap();
        assert_eq!(plan.call, span(source, "grid()"));
        assert_eq!(
            plan.ty,
            array(array(ResolvedType::Struct(StructId(0)), 2), 2)
        );
    }

    #[test]
    fn assignment_candidates_keep_scalar_and_struct_places_separate_from_legacy_arrays() {
        let source = "struct P { x: i32 } fn f(i: u8) { let mut ps: [P; 2] = [P { x: 1 }, P { x: 2 }]; ps[i].x = 3; ps[i] = P { x: 4 }; ps = [ps[1], ps[0]]; }";
        let model = analyze(source);
        for (assignment, place, ty, value) in [
            ("ps[i].x = 3", "ps[i].x", int(IntWidth::W32, true), "3"),
            (
                "ps[i] = P { x: 4 }",
                "ps[i]",
                ResolvedType::Struct(StructId(0)),
                "P { x: 4 }",
            ),
        ] {
            assert_eq!(
                model
                    .evaluation_candidates
                    .assignments
                    .iter()
                    .find(|(site, _)| *site == span(source, assignment))
                    .unwrap()
                    .1,
                AssignmentCandidate {
                    place: TypedOperand {
                        span: span(source, place),
                        ty
                    },
                    value: span(source, value),
                    capture_old_value: false,
                }
            );
        }
        assert_eq!(model.evaluation_candidates.assignments.len(), 2);
        assert_eq!(model.array_assignments.sites().len(), 1);
        let (site, plan) = &model.array_assignments.sites()[0];
        assert_eq!(*site, span(source, "ps = [ps[1], ps[0]]"));
        assert_eq!(plan.ty, array(ResolvedType::Struct(StructId(0)), 2));
        assert_eq!(plan.literal, Some(span(source, "[ps[1], ps[0]]")));
    }

    #[test]
    fn unrelated_expression_types_are_not_recorded_in_candidates() {
        let model = analyze(
            "fn f(a: i32, b: bool) -> i32 { let n = a + 1; let c = !b; let d = b && c; return -n; }",
        );
        assert_eq!(model.evaluation_candidates, EvaluationCandidates::default());
    }

    #[test]
    fn candidate_recording_preserves_rejected_input_diagnostics() {
        for (source, expected) in [
            (
                "fn f() { let x = 1; x = 2; }",
                "cannot assign to immutable variable `x`",
            ),
            (
                "fn g() -> i32 { return 1; } fn f() { g() = 2; }",
                "invalid left-hand side of assignment",
            ),
            (
                "fn f() { let a = [1, 2]; }",
                "an array literal without a type annotation is unsupported",
            ),
            (
                "fn f() { let x = true < false; }",
                "`<` does not accept `bool`",
            ),
        ] {
            let mut parser = Parser::new(Lexer::new(source.to_string()));
            let program = parser.parse_program();
            assert!(parser.diagnostics.is_empty());
            let errors =
                analyze_semantics(&program).expect_err("diagnostics must still close the gate");
            let count = if source.contains("true < false") {
                2
            } else {
                1
            };
            assert_eq!(errors.len(), count, "{source}: {errors:?}");
            assert!(
                errors.iter().all(|d| d.message == expected),
                "{source}: {errors:?}"
            );
        }
    }

    #[test]
    fn each_wrapping_call_has_one_plan_and_one_candidate_recorded_inner_first() {
        let source = "fn f(x: u8) -> u8 { return wrapping_add(wrapping_mul(x, 2), 3); }";
        let model = analyze(source);
        let inner = span(source, "wrapping_mul(x, 2)");
        let outer = span(source, "wrapping_add(wrapping_mul(x, 2), 3)");

        let sites: Vec<_> = model
            .wrapping_operation_sites()
            .iter()
            .map(|(site, _)| *site)
            .collect();
        assert_eq!(sites, [inner, outer]);
        assert_eq!(
            value_at(&model, inner),
            &ValueCandidate::IntegerCall {
                arguments: vec![span(source, "x"), span(source, "2")]
            }
        );
        assert_eq!(
            value_at(&model, outer),
            &ValueCandidate::IntegerCall {
                arguments: vec![inner, span(source, "3")]
            }
        );
        assert_eq!(model.evaluation_candidates.values.len(), 2);
        assert!(model.checked_operation_sites().is_empty());
    }

    #[test]
    fn wrapping_call_arguments_are_ordered_with_the_plan_type() {
        let source = "fn g() -> u16 { return 1; } fn f() -> u16 { return wrapping_sub(g(), g()); }";
        let model = analyze(source);

        let captures = value_captures(&model, span(source, "wrapping_sub(g(), g())"));
        assert_eq!(captures.len(), 1);
        assert_eq!(captures[0].ty, int(IntWidth::W16, false));
        let first = source.find("g(), g())").unwrap();
        assert_eq!(captures[0].operand, Span::new(first, first + 3));
    }

    #[test]
    fn a_wrapping_call_is_never_a_constant_operand_of_a_checked_operation() {
        for source in [
            "fn f() -> i32 { return 1 / wrapping_sub(1, 1); }",
            "fn f() -> i32 { return 1 % wrapping_sub(1, 1); }",
            "fn f() -> i8 { return 1i8 << wrapping_add(4i8, 4i8); }",
            "fn f() -> i8 { return (wrapping_add(127i16, 1i16)) as i8; }",
        ] {
            let model = analyze(source);
            assert_eq!(model.wrapping_operation_sites().len(), 1, "{source}");
        }
    }
}

#[cfg(test)]
mod match_tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;
    use crate::semantic::analyze_semantics;
    use crate::types::{EnumId, ResolvedBinding, ResolvedMatchArm, ResolvedPattern, VariantId};

    fn parse(source: &str) -> Program {
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        program
    }

    fn analyze_match(source: &str) -> crate::semantic::SemanticModel {
        let program = parse(source);
        analyze_semantics(&program).expect("match test source must analyze")
    }

    fn span(source: &str, needle: &str) -> Span {
        let start = source.find(needle).expect("needle must occur");
        Span::new(start, start + needle.len())
    }

    fn span_after(source: &str, anchor: &str, needle: &str) -> Span {
        let offset = source.find(anchor).expect("anchor must occur") + anchor.len();
        let rel = source[offset..].find(needle).expect("needle after anchor");
        Span::new(offset + rel, offset + rel + needle.len())
    }

    fn int32() -> ResolvedType {
        ResolvedType::Int {
            width: IntWidth::W32,
            signed: true,
        }
    }

    #[test]
    fn owned_statement_and_expression_match_build_complete_plans_and_bindings() {
        let source = concat!(
            "enum E { Pair(i32, i32), Empty }\n",
            "fn make() -> E { return E::Pair(1, 2); }\n",
            "fn stmt_case() -> i32 {\n",
            "  let mut out: i32 = 0;\n",
            "  match (make()) {\n",
            "    E::Pair(_, a) => { out = a; },\n",
            "    E::Empty() => { out = 9; },\n",
            "  }\n",
            "  return out;\n",
            "}\n",
            "fn expr_case(v: E) -> i32 {\n",
            "  return match (v) {\n",
            "    E::Pair(x, y) => x + y,\n",
            "    E::Empty() => 0,\n",
            "  };\n",
            "}\n",
        );
        let model = analyze_match(source);

        let stmt_span = span(
            source,
            "match (make()) {\n    E::Pair(_, a) => { out = a; },\n    E::Empty() => { out = 9; },\n  }",
        );
        let stmt_plan = model.match_plan_at(stmt_span).expect("stmt match plan");
        let a_decl = span_after(source, "E::Pair(_, ", "a");
        let pair = ResolvedPattern::Variant {
            enum_id: EnumId(0),
            variant: VariantId(0),
            payload: vec![
                ResolvedPattern::Wildcard,
                ResolvedPattern::Binding {
                    declaration: a_decl,
                },
            ],
        };
        let stmt_site = model.match_at(stmt_span).expect("stmt match site");
        assert_eq!(stmt_site.subject_type, ResolvedType::Enum(EnumId(0)));
        assert_eq!(
            stmt_site.arms[0],
            ResolvedMatchArm {
                span: span(source, "E::Pair(_, a)"),
                legacy_variant: Some(span_after(source, "match (make()) {\n    E::", "Pair")),
                pattern: pair.clone(),
                bindings: vec![ResolvedBinding {
                    declaration: a_decl,
                    ty: int32()
                }],
                guard: None,
            }
        );
        assert_eq!(
            stmt_plan,
            &MatchPlan {
                subject: MatchSubjectCapture::OwnedValue {
                    ty: ResolvedType::Enum(EnumId(0)),
                    key: TempKey {
                        owner: stmt_span,
                        role: TempRole::MatchSubject,
                        ordinal: 0,
                    },
                },
                arms: vec![
                    MatchArmPlan {
                        pattern: pair,
                        guard: None,
                        bindings: vec![MatchBindingCapture {
                            declaration: a_decl,
                            ty: int32(),
                            key: TempKey {
                                owner: a_decl,
                                role: TempRole::MatchBinding,
                                ordinal: 0,
                            },
                        }],
                    },
                    MatchArmPlan {
                        guard: None,
                        pattern: ResolvedPattern::Variant {
                            enum_id: EnumId(0),
                            variant: VariantId(1),
                            payload: Vec::new(),
                        },
                        bindings: Vec::new(),
                    },
                ],
                result_type: ResolvedType::Unit,
            }
        );

        let expr_span = span(
            source,
            "match (v) {\n    E::Pair(x, y) => x + y,\n    E::Empty() => 0,\n  }",
        );
        let expr_plan = model.match_plan_at(expr_span).expect("expr match plan");
        assert_eq!(expr_plan.result_type, int32());
        let x_span = span_after(source, "match (v) {\n    E::Pair(", "x");
        let y_span = span_after(source, "E::Pair(x, ", "y");
        assert_eq!(
            expr_plan.arms[0],
            MatchArmPlan {
                guard: None,
                pattern: ResolvedPattern::Variant {
                    enum_id: EnumId(0),
                    variant: VariantId(0),
                    payload: vec![
                        ResolvedPattern::Binding {
                            declaration: x_span
                        },
                        ResolvedPattern::Binding {
                            declaration: y_span
                        },
                    ],
                },
                bindings: vec![
                    MatchBindingCapture {
                        declaration: x_span,
                        ty: int32(),
                        key: TempKey {
                            owner: x_span,
                            role: TempRole::MatchBinding,
                            ordinal: 0,
                        },
                    },
                    MatchBindingCapture {
                        declaration: y_span,
                        ty: int32(),
                        key: TempKey {
                            owner: y_span,
                            role: TempRole::MatchBinding,
                            ordinal: 0,
                        },
                    },
                ],
            }
        );
        assert!(
            model
                .evaluation_temp_requests()
                .iter()
                .all(|req| req.kind == EvaluationTempKind::Value)
        );
    }

    #[test]
    fn observed_match_plans_place_pointers_anchors_and_direct_ref_params() {
        let source = concat!(
            "enum Boxed { Val(i32), None }\n",
            "fn idx() -> i32 { return 0; }\n",
            "fn inspect_param(e: &Boxed) -> i32 {\n",
            "  return match (e) {\n",
            "    Boxed::Val(v) => v,\n",
            "    Boxed::None() => 0,\n",
            "  };\n",
            "}\n",
            "fn inspect_arr(arr: [Boxed; 2]) -> i32 {\n",
            "  return match (&arr[idx()]) {\n",
            "    Boxed::Val(n) => n,\n",
            "    _ => 1,\n",
            "  };\n",
            "}\n",
        );
        let model = analyze_match(source);

        let param_match = span(
            source,
            "match (e) {\n    Boxed::Val(v) => v,\n    Boxed::None() => 0,\n  }",
        );
        let param_plan = model.match_plan_at(param_match).expect("param match plan");
        assert!(matches!(
            &param_plan.subject,
            MatchSubjectCapture::ObservedPlace {
                enum_id: EnumId(0),
                anchors,
                key,
                ..
            } if anchors.is_empty() && *key == TempKey { owner: param_match, role: TempRole::MatchSubject, ordinal: 0 }
        ));

        let arr_match = span(
            source,
            "match (&arr[idx()]) {\n    Boxed::Val(n) => n,\n    _ => 1,\n  }",
        );
        let ref_arg = span(source, "&arr[idx()]");
        let arr_plan = model.match_plan_at(arr_match).expect("arr match plan");
        assert_eq!(
            match_plan_requests(arr_plan)
                .iter()
                .map(|request| request.key)
                .collect::<Vec<_>>(),
            [
                key(ref_arg, TempRole::ReferenceAnchor, 0),
                key(arr_match, TempRole::MatchSubject, 0),
                key(
                    span_after(source, "match (&arr[idx()]) {\n    Boxed::Val(", "n"),
                    TempRole::MatchBinding,
                    0
                ),
            ],
        );
        match &arr_plan.subject {
            MatchSubjectCapture::ObservedPlace {
                enum_id,
                access,
                anchors,
                key,
            } => {
                assert_eq!(*enum_id, EnumId(0));
                assert_eq!(*access, ReferenceAccess::Shared);
                assert_eq!(anchors.len(), 1);
                assert_eq!(
                    anchors[0].key,
                    TempKey {
                        owner: ref_arg,
                        role: TempRole::ReferenceAnchor,
                        ordinal: 0,
                    }
                );
                assert_eq!(
                    *key,
                    TempKey {
                        owner: arr_match,
                        role: TempRole::MatchSubject,
                        ordinal: 0,
                    }
                );
            }
            other => panic!("expected ObservedPlace, got {other:?}"),
        }
        assert!(model.evaluation_plans_at(ref_arg).is_empty());
        let ptr_reqs: Vec<_> = model
            .evaluation_temp_requests()
            .iter()
            .filter(|req| req.kind == EvaluationTempKind::ReadOnlyPlacePointer)
            .collect();
        assert_eq!(ptr_reqs.len(), 3);
        assert!(
            model
                .evaluation_temp_requests()
                .iter()
                .all(|req| req.kind != EvaluationTempKind::PlacePointer)
        );
    }

    #[test]
    fn ordered_constructor_and_match_inside_ordered_values_and_projections() {
        let source = concat!(
            "struct S { v: i32 }\n",
            "enum E { Pair(i32, i32), Empty }\n",
            "fn side(n: i32) -> i32 { return n; }\n",
            "fn arr_pair(a: i32, b: i32) -> [i32; 2] { return [a, b]; }\n",
            "fn use_two(a: S, b: i32) -> i32 { return a.v + b; }\n",
            "fn f(flag: E) -> i32 {\n",
            "  let made: E = E::Pair(side(1), side(2));\n",
            "  let nested: i32 = match (made) {\n",
            "    E::Pair(a, b) => match (flag) {\n",
            "      E::Pair(c, _) => a + b + c,\n",
            "      _ => a,\n",
            "    },\n",
            "    E::Empty() => 0,\n",
            "  };\n",
            "  let proj_s: i32 = match (flag) {\n",
            "    E::Pair(p, _) => S { v: p },\n",
            "    E::Empty() => S { v: 1 },\n",
            "  }.v;\n",
            "  let proj_arr: i32 = match (flag) {\n",
            "    E::Pair(q, _) => arr_pair(q, 2),\n",
            "    E::Empty() => arr_pair(3, 4),\n",
            "  }[side(0)];\n",
            "  let proj_str: i64 = match (flag) {\n",
            "    E::Pair(_, _) => \"ok\",\n",
            "    E::Empty() => \"no\",\n",
            "  }.len;\n",
            "  let ordered: i32 = use_two(\n",
            "    match (flag) { E::Pair(x, _) => S { v: x }, E::Empty() => S { v: 2 } },\n",
            "    side(5)\n",
            "  );\n",
            "  return nested + proj_s + proj_arr + (proj_str as i32) + ordered;\n",
            "}\n",
        );
        let model = analyze_match(source);

        assert!(matches!(
            model.evaluation_plans_at(span(source, "E::Pair(side(1), side(2))")),
            [EvaluationPlan::OrderedAggregate {
                ty: ResolvedType::Enum(EnumId(0)),
                ..
            }]
        ));
        let proj_s = span(
            source,
            "match (flag) {\n    E::Pair(p, _) => S { v: p },\n    E::Empty() => S { v: 1 },\n  }.v",
        );
        assert!(model.call_result_at(proj_s).is_some());

        let proj_arr_match = span(
            source,
            "match (flag) {\n    E::Pair(q, _) => arr_pair(q, 2),\n    E::Empty() => arr_pair(3, 4),\n  }",
        );
        let proj_arr = span(
            source,
            "match (flag) {\n    E::Pair(q, _) => arr_pair(q, 2),\n    E::Empty() => arr_pair(3, 4),\n  }[side(0)]",
        );
        assert_eq!(
            model.call_result_at(proj_arr).map(|plan| plan.call),
            Some(proj_arr_match)
        );
        assert!(matches!(
            model.evaluation_plans_at(proj_arr),
            [EvaluationPlan::ReadAccess { indices }] if indices.is_empty()
        ));

        let proj_str = span(
            source,
            "match (flag) {\n    E::Pair(_, _) => \"ok\",\n    E::Empty() => \"no\",\n  }.len",
        );
        assert!(model.call_result_at(proj_str).is_some());

        let ordered_call = span(
            source,
            "use_two(\n    match (flag) { E::Pair(x, _) => S { v: x }, E::Empty() => S { v: 2 } },\n    side(5)\n  )",
        );
        assert!(matches!(
            model.evaluation_plans_at(ordered_call),
            [EvaluationPlan::OrderedValues { captures }] if captures.len() == 1
        ));
    }

    #[test]
    fn match_plan_invariants_reject_missing_site_wrong_role_and_wrong_ptr_kind() {
        let source = concat!(
            "enum E { One(i32), Zero }\n",
            "fn f(e: &E) -> i32 {\n",
            "  return match (e) {\n",
            "    E::One(v) => v,\n",
            "    E::Zero() => 0,\n",
            "  };\n",
            "}\n",
        );
        let program = parse(source);
        let model = analyze_semantics(&program).unwrap();
        let site = span(
            source,
            "match (e) {\n    E::One(v) => v,\n    E::Zero() => 0,\n  }",
        );
        let reject = |table: EvaluationTable| {
            assert!(std::panic::catch_unwind(|| table.validate(&program, &model)).is_err());
        };

        let mut missing = model.evaluation.clone();
        missing.entries.retain(|(owner, _)| *owner != site);
        missing.requests.retain(|req| {
            req.key.role != TempRole::MatchSubject && req.key.role != TempRole::MatchBinding
        });
        reject(missing);

        let mut wrong_ptr_kind = model.evaluation.clone();
        for req in &mut wrong_ptr_kind.requests {
            if req.key.role == TempRole::MatchSubject {
                req.kind = EvaluationTempKind::Value;
            }
        }
        reject(wrong_ptr_kind);

        let mut wrong_role = model.evaluation.clone();
        let (_, plans) = wrong_role
            .entries
            .iter_mut()
            .find(|(owner, _)| *owner == site)
            .unwrap();
        let EvaluationPlan::Match(plan) = &mut plans[0] else {
            panic!("expected MatchPlan");
        };
        let MatchSubjectCapture::ObservedPlace { key, .. } = &mut plan.subject else {
            panic!("expected ObservedPlace");
        };
        key.role = TempRole::OperandValue;
        wrong_role.requests = wrong_role
            .entries
            .iter()
            .flat_map(|(_, plans)| plans.iter().flat_map(plan_requests))
            .collect();
        reject(wrong_role);

        let mut missing_arm = model.evaluation.clone();
        let (_, plans) = missing_arm
            .entries
            .iter_mut()
            .find(|(owner, _)| *owner == site)
            .unwrap();
        let EvaluationPlan::Match(plan) = &mut plans[0] else {
            panic!("expected MatchPlan");
        };
        plan.arms.pop();
        reject(missing_arm);
    }

    #[test]
    fn expression_statement_and_defer_match_allow_unit_result_type() {
        let source = concat!(
            "enum E { One(i32), Zero }\n",
            "fn cleanup(n: i32) {}\n",
            "fn f(a: E, b: E) {\n",
            "  defer match (b) {\n",
            "    E::One(u) => cleanup(u),\n",
            "    E::Zero() => cleanup(0),\n",
            "  };\n",
            "  match (a) {\n",
            "    E::One(v) => cleanup(v),\n",
            "    E::Zero() => cleanup(1),\n",
            "  };\n",
            "}\n",
        );
        let model = analyze_match(source);
        let defer_match = span(
            source,
            "match (b) {\n    E::One(u) => cleanup(u),\n    E::Zero() => cleanup(0),\n  }",
        );
        let expr_stmt_match = span(
            source,
            "match (a) {\n    E::One(v) => cleanup(v),\n    E::Zero() => cleanup(1),\n  }",
        );
        for site in [defer_match, expr_stmt_match] {
            let plan = model
                .match_plan_at(site)
                .expect("unit Expression::Match plan");
            assert_eq!(plan.result_type, ResolvedType::Unit);
            assert!(matches!(
                plan.subject,
                MatchSubjectCapture::OwnedValue { .. }
            ));
        }
    }

    #[test]
    fn pattern_let_emits_evaluation_temp_request() {
        let source = "struct Point { x: i32, y: i32 } fn main() { let p = Point { x: 1, y: 2 }; let Point { x: a, y: b } = p; }";
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let model = super::super::analyze_semantics(&program)
            .unwrap_or_else(|errors| panic!("{source}: {errors:?}"));
        let let_span = span(source, "let Point { x: a, y: b }");
        let let_token_span = Span::new(let_span.start, let_span.start + 3);
        let req = model
            .evaluation
            .temp_requests()
            .iter()
            .find(|r| r.key.owner == let_token_span && r.key.role == TempRole::PatternLetSubject)
            .expect("must have PatternLetSubject request");
        assert_eq!(req.key.ordinal, 0);
        assert_eq!(req.kind, EvaluationTempKind::Value);
        let point_id = match &req.ty {
            ResolvedType::Struct(id) => *id,
            other => panic!("expected Struct, got {other:?}"),
        };
        assert_eq!(model.structs[point_id.0].name, "Point");
    }
}

#[cfg(test)]
mod postfix_syntax_tests {
    use super::*;
    use crate::{lexer::Lexer, parser::Parser};

    #[test]
    fn canonical_walk_reaches_propagation_operands_and_stops_at_literal_bodies() {
        let source = "fn outer() { let f = (fn() -> i32 { return nested?; })?; after?; }";
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let expressions = body_expressions(&program.functions[0].body);
        assert_eq!(
            expressions
                .iter()
                .filter(|expression| matches!(expression, Expression::Propagate { .. }))
                .count(),
            2
        );
        assert!(expressions.iter().any(
            |expression| matches!(expression, Expression::Identifier(name) if name.value == "after")
        ));
        assert!(!expressions.iter().any(|expression| matches!(expression, Expression::Identifier(name) if name.value == "nested")));
        let body = expressions
            .iter()
            .find_map(|expression| match expression {
                Expression::FunctionLiteral { body, .. } => Some(body),
                _ => None,
            })
            .unwrap();
        let nested = body_expressions(body);
        assert_eq!(
            nested
                .iter()
                .filter(|expression| matches!(expression, Expression::Propagate { .. }))
                .count(),
            1
        );
        assert!(nested.iter().any(|expression| matches!(expression, Expression::Identifier(name) if name.value == "nested")));
    }
}

#[cfg(test)]
mod borrow_text_walk_tests {
    use super::*;
    use crate::{lexer::Lexer, parser::Parser};

    #[test]
    fn borrow_text_walk_visits_header_both_blocks_and_defer_in_order() {
        let source = "fn f() { defer if let t = rows[lo..hi] { if let u = strview::from_utf8(&buf) { yes; } else { no; } } else e { failed; } after; }";
        let mut parser = Parser::new(Lexer::new(source.into()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let names: Vec<_> = body_expressions(&program.functions[0].body)
            .into_iter()
            .filter_map(|expr| {
                if let Expression::Identifier(name) = expr {
                    Some(name.value.as_str())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            names,
            ["rows", "lo", "hi", "buf", "yes", "no", "failed", "after"]
        );
        let mut count = 0;
        for statement in &program.functions[0].body.statements {
            walk_node_pruned(BodyNode::Statement(statement), &mut |node| {
                if matches!(node, BodyNode::Statement(Statement::BorrowText { .. })) {
                    count += 1;
                    return false;
                }
                true
            });
        }
        assert_eq!(count, 1);
    }
}

#[cfg(test)]
#[path = "evaluation/owned_string_bytes_tests.rs"]
mod owned_string_bytes_tests;

#[cfg(test)]
#[path = "evaluation/owned_string_comparison_tests.rs"]
mod owned_string_comparison_tests;

#[cfg(test)]
#[path = "evaluation/owned_string_foreach_tests.rs"]
mod owned_string_foreach_tests;
