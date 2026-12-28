use super::{
    CExpr, CExprContext, CExprForm, CodeGenerator, OperandSide, expression_at, in_context,
};
use crate::ast::Expression;
use crate::creserved::NamePosition;
use crate::diagnostic::Span;
use crate::reachability::KeepSet;
use crate::types::{
    BodyId, CallOperandKey, EvaluationPlan, EvaluationPlanKind, FloatOp, OperandCapture,
    PlaceCapture, ReferenceArgumentKind, TempKey,
};
use crate::validated::ValidatedProgram;
use std::cell::RefCell;
use std::collections::HashSet;

/// 計画ごとに、Cへ反映した場所で記録する台帳です。計画を引けた式だけを順序付けする
/// 描画では、反映されない計画が出ても出力から気付けず、順序付けされないCが黙って出る。
/// 件数ではなく計画ごとに数えるのは、使い忘れと二重利用が打ち消し合うのを防ぐため。
#[derive(Default)]
pub(super) struct PlanLedger {
    rendered: RefCell<HashSet<(BodyId, Span, EvaluationPlanKind)>>,
}

impl PlanLedger {
    pub(super) fn record(&self, function: BodyId, site: Span, kind: EvaluationPlanKind) {
        assert!(
            self.rendered.borrow_mut().insert((function, site, kind)),
            "evaluation plan {kind:?} at {site:?} was rendered twice"
        );
    }

    #[cfg(test)]
    pub(super) fn assert_all_rendered(&self, validated: &ValidatedProgram<'_>) {
        self.assert_kept_rendered(validated, &KeepSet::compute(validated));
    }

    /// 生成の最後に呼ぶ。release buildでも検査する。
    pub(super) fn assert_kept_rendered(&self, validated: &ValidatedProgram<'_>, keep: &KeepSet) {
        self.assert_rendered_uses(
            validated
                .evaluation_plan_uses()
                .filter(|&((body, site), _)| !validated.in_fixed_capacity(body, site)),
            keep,
        );
    }

    fn assert_rendered_uses(
        &self,
        uses: impl IntoIterator<Item = ((BodyId, Span), EvaluationPlanKind)>,
        keep: &KeepSet,
    ) {
        let rendered = self.rendered.borrow();
        for ((function, site), kind) in uses
            .into_iter()
            .filter(|((body, _), _)| keep.keeps_body(*body))
        {
            assert!(
                rendered.contains(&(function, site, kind)),
                "evaluation plan {kind:?} at {site:?} was never rendered"
            );
        }
    }
}

/// 構築prefixと名前付きstorageからの射影を、C文字列の分解なしで運ぶ。
pub(super) struct AccessRender {
    pub(super) prefix: Vec<String>,
    pub(super) rooted_tail: CExpr,
}

impl AccessRender {
    fn capture_address(&mut self, temp: &str) {
        let tail = in_context(
            self.rooted_tail.clone(),
            CExprContext::Operand {
                parent: CExprForm::Prefix,
                side: OperandSide::Right,
            },
        );
        self.prefix.push(format!("{temp} = &{tail}"));
        self.rooted_tail = CExpr {
            text: format!("(*{temp})"),
            form: CExprForm::Atom,
        };
    }

    pub(super) fn address(mut self) -> CExpr {
        let tail = in_context(
            self.rooted_tail,
            CExprContext::Operand {
                parent: CExprForm::Prefix,
                side: OperandSide::Right,
            },
        );
        self.rooted_tail = CExpr {
            text: format!("&{tail}"),
            form: CExprForm::Prefix,
        };
        self.into_expression()
    }

    pub(super) fn assign(mut self, rhs: String) -> CExpr {
        let place = in_context(
            self.rooted_tail,
            CExprContext::Operand {
                parent: CExprForm::Assign,
                side: OperandSide::Left,
            },
        );
        self.rooted_tail = CExpr {
            text: format!("{place} = {rhs}"),
            form: CExprForm::Assign,
        };
        self.into_expression()
    }

    pub(super) fn into_expression(mut self) -> CExpr {
        if self.prefix.is_empty() {
            return self.rooted_tail;
        }
        self.prefix
            .push(in_context(self.rooted_tail, CExprContext::AssignmentValue));
        CExpr {
            text: self.prefix.join(", "),
            form: CExprForm::Comma,
        }
    }
}

impl CodeGenerator<'_> {
    /// 計画が付いている式を、計画の種類以外の経路で描画するときに台帳へ記録する。
    pub(super) fn record_plan(&self, site: Span, kind: EvaluationPlanKind) {
        self.plan_ledger.record(self.body_context(), site, kind);
    }

    pub(super) fn record_plan_if_present(&self, site: Span, kind: EvaluationPlanKind) {
        if self
            .body()
            .evaluation_plans_at(site)
            .iter()
            .any(|plan| plan.kind() == kind)
        {
            self.record_plan(site, kind);
        }
    }

    pub(super) fn ordered_aggregate_key(&self, expr: &Expression) -> Option<TempKey> {
        self.body()
            .evaluation_plans_at(expr.span())
            .iter()
            .find_map(|plan| match plan {
                EvaluationPlan::OrderedAggregate { key, .. } => Some(*key),
                _ => None,
            })
    }

    fn build_ordered_aggregate(
        &self,
        expr: &Expression,
        key: TempKey,
        replacements: &[(Span, CExpr)],
    ) -> AccessRender {
        self.record_plan(expr.span(), EvaluationPlanKind::OrderedAggregate);
        let target = self.temp_for(key);
        let mut prefix = Vec::new();
        match expr {
            Expression::ArrayLiteral { .. } => {
                self.render_array_literal_assignments(expr, target, replacements, &mut prefix);
            }
            Expression::TupleLiteral { elements, .. } => {
                for (index, value) in elements.iter().enumerate() {
                    self.render_aggregate_member(
                        value,
                        &format!("{target}.{}", self.names.tuple_member(index)),
                        replacements,
                        &mut prefix,
                    );
                }
            }
            Expression::StructLiteral { fields, .. } => {
                for (field, value) in fields {
                    let field = self.names.c_name(&field.value, NamePosition::Member);
                    self.render_aggregate_member(
                        value,
                        &format!("{target}.{field}"),
                        replacements,
                        &mut prefix,
                    );
                }
            }
            Expression::Constructor { arguments, .. } => {
                self.render_ordered_constructor(
                    expr.span(),
                    arguments,
                    target,
                    replacements,
                    &mut prefix,
                );
            }
            _ => unreachable!("an ordered aggregate plan belongs to a literal"),
        }
        AccessRender {
            prefix,
            rooted_tail: CExpr {
                text: target.to_string(),
                form: CExprForm::Atom,
            },
        }
    }

    pub(super) fn render_ordered_aggregate(
        &self,
        expr: &Expression,
        key: TempKey,
        replacements: &[(Span, CExpr)],
    ) -> CExpr {
        self.build_ordered_aggregate(expr, key, replacements)
            .into_expression()
    }

    pub(super) fn render_aggregate_member(
        &self,
        value: &Expression,
        target: &str,
        replacements: &[(Span, CExpr)],
        parts: &mut Vec<String>,
    ) {
        if matches!(value, Expression::ArrayLiteral { .. })
            && self.ordered_aggregate_key(value).is_none()
            && !replacements.iter().any(|(site, _)| *site == value.span())
        {
            // 計画のないnested配列だけを直接構築する。
            self.render_array_literal_assignments(value, target, replacements, parts);
        } else {
            // nested計画は自身のslotで1回完成させ、wrapper/struct値としてコピーする。
            let value =
                self.expression_in_with(value, CExprContext::AssignmentValue, replacements, true);
            parts.push(format!("{target} = {value}"));
        }
    }

    pub(super) fn render_read_access(
        &self,
        chain: &Expression,
        replacements: &[(Span, CExpr)],
    ) -> Option<CExpr> {
        let indices = self
            .body()
            .evaluation_plans_at(chain.span())
            .iter()
            .find_map(|plan| match plan {
                EvaluationPlan::ReadAccess { indices } => Some(indices),
                _ => None,
            })?;
        self.record_plan(chain.span(), EvaluationPlanKind::ReadAccess);
        Some(
            self.build_read_access(chain, indices, replacements)
                .into_expression(),
        )
    }

    pub(super) fn build_read_access(
        &self,
        chain: &Expression,
        indices: &[crate::types::ValueCapture],
        replacements: &[(Span, CExpr)],
    ) -> AccessRender {
        let mut root = chain;
        let mut stages = Vec::new();
        loop {
            root = match root {
                Expression::MemberAccess { object, .. } => object,
                Expression::IndexAccess { array, .. } => {
                    stages.push(root.span());
                    array
                }
                _ => break,
            };
        }
        let mut access = if let Some(plan) = self.body().call_result_at(chain.span()) {
            assert_eq!(root.span(), plan.call);
            let temp = self.temp_at(chain.span());
            // このchainのCallResultだけをここで消費する。call自身の実引数captureや
            // その内部の独立したbackingは通常の入口で完成させる。
            let call =
                self.expression_in_with(root, CExprContext::AssignmentValue, replacements, true);
            AccessRender {
                prefix: vec![format!("{temp} = {call}")],
                rooted_tail: CExpr {
                    text: temp.to_string(),
                    form: CExprForm::Atom,
                },
            }
        } else if let Some(key) = self.ordered_aggregate_key(root) {
            self.build_ordered_aggregate(root, key, replacements)
        } else {
            // bindingは元のstorageを使い、配列全体のコピーもread pointerも作らない。
            AccessRender {
                prefix: Vec::new(),
                rooted_tail: self.render_expression_with(root, replacements, true),
            }
        };
        stages.reverse();
        let mut index_replacements = replacements.to_vec();
        let mut checked_indices = Vec::new();
        for capture in indices {
            let index = expression_at(chain, capture.operand)
                .expect("a read-access capture belongs to its chain");
            let value = if capture.bounds_checked {
                let site = stages[capture.key.ordinal];
                checked_indices.push(site);
                let Expression::IndexAccess { array, .. } = expression_at(chain, site).unwrap()
                else {
                    unreachable!()
                };
                self.array_index(site, array, index, &index_replacements, false)
            } else {
                self.expression_in_with(
                    index,
                    CExprContext::AssignmentValue,
                    &index_replacements,
                    true,
                )
            };
            let temp = self.temp_for(capture.key);
            access.prefix.push(format!("{temp} = {value}"));
            index_replacements.push((
                capture.operand,
                CExpr {
                    text: temp.to_string(),
                    form: CExprForm::Atom,
                },
            ));
        }
        access.rooted_tail = self.render_rooted_projection(
            chain,
            root.span(),
            &access.rooted_tail,
            &index_replacements,
            &checked_indices,
        );
        access
    }

    pub(super) fn render_assignment(
        &self,
        site: Span,
        place: &Expression,
        value: &Expression,
        replacements: &[(Span, CExpr)],
    ) -> CExpr {
        self.record_plan_if_present(site, EvaluationPlanKind::AssignmentPlace);
        let anchors = self
            .body()
            .evaluation_plans_at(site)
            .iter()
            .filter_map(|plan| match plan {
                EvaluationPlan::AssignmentPlace { anchors } => Some(anchors),
                _ => None,
            })
            .flatten()
            .map(|capture| (capture.anchor.access, capture.key));
        let access = self.render_place_access(place, anchors, replacements);
        // 場所のbackingはこの描画だけに閉じる。右辺は元の文脈で完成させてから書く。
        let mut rhs =
            self.expression_in_with(value, CExprContext::AssignmentValue, replacements, true);
        if self.body().is_move_self_assignment(site) {
            // Clangの自己代入警告を避けつつ、RHS評価とstoreを保持する
            rhs = format!("((void)0, {rhs})");
        }
        access.assign(rhs)
    }

    pub(super) fn render_compound_assignment(
        &self,
        site: Span,
        place: &Expression,
        value: &Expression,
        replacements: &[(Span, CExpr)],
    ) -> CExpr {
        self.record_plan_if_present(site, EvaluationPlanKind::AssignmentPlace);
        let anchors = self
            .body()
            .evaluation_plans_at(site)
            .iter()
            .filter_map(|plan| match plan {
                EvaluationPlan::AssignmentPlace { anchors } => Some(anchors),
                _ => None,
            })
            .flatten()
            .map(|capture| (capture.anchor.access, capture.key));
        let mut access = self.render_place_access(place, anchors, replacements);
        let rhs = self.expression_in_with(value, CExprContext::AssignmentValue, replacements, true);
        if let Some((address, old_value)) =
            self.body()
                .evaluation_plans_at(site)
                .iter()
                .find_map(|plan| match plan {
                    EvaluationPlan::CompoundAssignment { address, old_value } => {
                        Some((address, old_value))
                    }
                    _ => None,
                })
        {
            self.record_plan(site, EvaluationPlanKind::CompoundAssignment);
            if let Some(address) = address {
                access.capture_address(self.temp_for(address.key));
            }
            let old = self.temp_for(old_value.key);
            let lhs = in_context(access.rooted_tail.clone(), CExprContext::AssignmentValue);
            access.prefix.push(format!("{old} = {lhs}"));
            return access.assign(self.call_numeric_helper(site, old.to_owned(), rhs));
        }

        let lhs = in_context(access.rooted_tail.clone(), CExprContext::AssignmentValue);
        let integer = self.body().arithmetic_plan_at(site);
        let float = self.body().float_plan_at(site);
        let bitwise = self.body().bitwise_plan_at(site);

        let (helper, needs_temp) = if let Some(plan) = bitwise {
            (
                self.names.bitwise_helper_names(plan).function.as_str(),
                true,
            )
        } else if let Some(plan) = integer {
            (self.names.arithmetic_helper(plan), true)
        } else if let Some(plan) = float {
            (self.names.float_helper(plan), plan.op == FloatOp::Div)
        } else {
            unreachable!("compound assignment requires an arithmetic, bitwise, or float plan");
        };

        if needs_temp {
            let temp = self.temp_at(site);
            access.assign(format!("({temp} = {lhs}, {helper}({temp}, {rhs}))"))
        } else {
            access.assign(format!("{helper}({lhs}, {rhs})"))
        }
    }

    pub(super) fn call_numeric_helper(&self, site: Span, lhs: String, rhs: String) -> String {
        let helper = if let Some(plan) = self.body().bitwise_plan_at(site) {
            self.names.bitwise_helper_names(plan).function.as_str()
        } else if let Some(plan) = self.body().arithmetic_plan_at(site) {
            self.names.arithmetic_helper(plan)
        } else {
            self.names.float_helper(
                self.body()
                    .float_plan_at(site)
                    .expect("typed numeric operation"),
            )
        };
        format!("{helper}({lhs}, {rhs})")
    }

    /// read経路へ戻らずmutable bindingからaddressableな主経路だけを射影する。
    /// anchor間はpointerで元storageを保持し、添字内部は通常の値計画を全て適用する。
    pub(super) fn render_place_access(
        &self,
        place: &Expression,
        anchors: impl Iterator<Item = (Span, TempKey)>,
        replacements: &[(Span, CExpr)],
    ) -> AccessRender {
        let mut root = place;
        loop {
            root = match root {
                Expression::MemberAccess { object, .. } => object,
                Expression::IndexAccess { array, .. } => array,
                Expression::Identifier(_) => break,
                _ => unreachable!("an assignment place is rooted in a mutable binding"),
            };
        }
        let mut root_span = root.span();
        let mut access = AccessRender {
            prefix: Vec::new(),
            rooted_tail: self.render_expression_with(root, replacements, true),
        };
        for (site, key) in anchors {
            let anchor =
                expression_at(place, site).expect("an assignment anchor belongs to its place");
            access.rooted_tail = self.render_rooted_projection(
                anchor,
                root_span,
                &access.rooted_tail,
                replacements,
                &[],
            );
            access.capture_address(self.temp_for(key));
            root_span = site;
        }
        access.rooted_tail =
            self.render_rooted_projection(place, root_span, &access.rooted_tail, replacements, &[]);
        access
    }

    pub(super) fn render_place_pointer_parts(
        &self,
        place: &Expression,
        anchors: impl Iterator<Item = (Span, TempKey)>,
        replacements: &[(Span, CExpr)],
    ) -> (Vec<String>, String) {
        let access = self.render_place_access(place, anchors, replacements);
        let tail = in_context(
            access.rooted_tail,
            CExprContext::Operand {
                parent: CExprForm::Prefix,
                side: OperandSide::Right,
            },
        );
        (access.prefix, format!("&{tail}"))
    }

    pub(super) fn render_reference_argument(
        &self,
        site: Span,
        place: &Expression,
        replacements: &[(Span, CExpr)],
    ) -> CExpr {
        let anchors = self
            .body()
            .evaluation_plans_at(site)
            .iter()
            .find_map(|plan| match plan {
                EvaluationPlan::ReferencePlace { anchors, .. } => Some(anchors),
                _ => None,
            })
            .expect("reference argument requires a place plan");
        self.record_plan(site, EvaluationPlanKind::ReferencePlace);
        let base = match place {
            Expression::SliceAccess { array, .. } => array.as_ref(),
            _ => place,
        };
        let base = self.body().strings().byte_view_base(base).unwrap_or(base);
        let access = self.render_reference_access(base, anchors, replacements);
        if let Expression::SliceAccess { start, end, .. } = place {
            self.record_plan(site, EvaluationPlanKind::Subslice);
            let mut parts = self.subslice_base_capture(site, access);
            let plan = self.subslice_plan(site);
            for (expression, capture) in [(start.as_ref(), &plan.start), (end.as_ref(), &plan.end)]
            {
                let value = self.expression_in_with(
                    expression,
                    CExprContext::AssignmentValue,
                    replacements,
                    true,
                );
                parts.push(format!("{} = {value}", self.temp_for(capture.key)));
            }
            parts.push(self.subslice_result(site).text);
            CExpr {
                text: parts.join(", "),
                form: CExprForm::Comma,
            }
        } else {
            self.render_reference_value(site, access)
        }
    }

    fn render_reference_access(
        &self,
        place: &Expression,
        anchors: &[PlaceCapture],
        replacements: &[(Span, CExpr)],
    ) -> AccessRender {
        self.render_place_access(
            place,
            anchors
                .iter()
                .map(|capture| (capture.anchor.access, capture.key)),
            replacements,
        )
    }

    pub(super) fn render_method_operand(
        &self,
        key: CallOperandKey,
        operand: &Expression,
        replacements: &[(Span, CExpr)],
    ) -> CExpr {
        if let Some(EvaluationPlan::ReferencePlace { anchors, .. }) =
            self.body().implicit_reference_plan_at(key)
        {
            self.record_plan(key.call, EvaluationPlanKind::ReferencePlace);
            self.render_reference_access(operand, anchors, replacements)
                .address()
        } else {
            self.render_expression_with(operand, replacements, true)
        }
    }

    pub(super) fn render_method_call(
        &self,
        call: &Expression,
        replacements: &[(Span, CExpr)],
        operand_replacements: &[(CallOperandKey, CExpr)],
    ) -> CExpr {
        let site = call.span();
        let function = self
            .body()
            .call_function_at(site)
            .expect("validated method target");
        let name = self.names.function_c_name(function);
        let arguments: Vec<_> = call
            .call_operands()
            .expect("method call operands")
            .enumerate()
            .map(|(index, operand)| {
                let key = CallOperandKey { call: site, index };
                let value = operand_replacements
                    .iter()
                    .find(|(operand, _)| *operand == key)
                    .map_or_else(
                        || self.render_method_operand(key, operand, replacements),
                        |(_, value)| value.clone(),
                    );
                in_context(value, CExprContext::AssignmentValue)
            })
            .collect();
        CExpr {
            text: format!("{name}({})", arguments.join(", ")),
            form: CExprForm::Postfix,
        }
    }

    pub(super) fn render_reference_value(&self, site: Span, mut access: AccessRender) -> CExpr {
        let reference = self
            .body()
            .reference_argument_at(site)
            .expect("typed reference argument");
        match reference.kind {
            ReferenceArgumentKind::OwnedStringView => {
                let helper = &self
                    .names
                    .string_names()
                    .owned_view
                    .as_ref()
                    .expect("owned view helper is named")
                    .helper;
                let address = in_context(access.address(), CExprContext::AssignmentValue);
                CExpr {
                    text: format!("{helper}({address})"),
                    form: CExprForm::Postfix,
                }
            }
            ReferenceArgumentKind::OwnedStringBytes => {
                let view = self.owned_string_view(access.address());
                let helper = self
                    .names
                    .string_names()
                    .bytes_view
                    .as_deref()
                    .expect("the byte view helper is named");
                CExpr {
                    text: format!(
                        "{helper}({})",
                        in_context(view, CExprContext::AssignmentValue)
                    ),
                    form: CExprForm::Postfix,
                }
            }
            ReferenceArgumentKind::StrBytes => {
                let helper = self
                    .names
                    .string_names()
                    .bytes_view
                    .as_deref()
                    .expect("the byte view helper is named");
                let place = in_context(access.rooted_tail, CExprContext::AssignmentValue);
                access.rooted_tail = CExpr {
                    text: format!("{helper}({place})"),
                    form: CExprForm::Postfix,
                };
                access.into_expression()
            }
            ReferenceArgumentKind::Subslice { .. } => {
                unreachable!("subslice requires its typed evaluation plan")
            }
            ReferenceArgumentKind::Address => access.address(),
            ReferenceArgumentKind::ForwardedSlice => access.into_expression(),
            ReferenceArgumentKind::SharedSliceReborrow | ReferenceArgumentKind::BufferSlice => {
                let place = in_context(
                    access.rooted_tail,
                    CExprContext::Operand {
                        parent: CExprForm::Postfix,
                        side: OperandSide::Left,
                    },
                );
                let descriptor = self.names.slice_type(&reference.ty);
                let (data, len) = self.names.slice_members();
                let (source_data, source_len) = match reference.kind {
                    ReferenceArgumentKind::BufferSlice => (
                        self.buffer_members().data.as_str(),
                        self.block_length(&place),
                    ),
                    _ => (data, format!("{place}.{len}")),
                };
                access.rooted_tail = CExpr {
                    text: format!(
                        "({descriptor}){{ .{data} = {place}.{source_data}, .{len} = {source_len} }}"
                    ),
                    form: CExprForm::Postfix,
                };
                access.into_expression()
            }
            ReferenceArgumentKind::ArraySlice { length } => {
                let place = in_context(
                    access.rooted_tail,
                    CExprContext::Operand {
                        parent: CExprForm::Postfix,
                        side: OperandSide::Left,
                    },
                );
                let descriptor = self.names.slice_type(&reference.ty);
                let (data, len) = self.names.slice_members();
                let items = self.names.array_items();
                access.rooted_tail = CExpr {
                    text: format!(
                        "({descriptor}){{ .{data} = {place}.{items}, .{len} = {length} }}"
                    ),
                    form: CExprForm::Postfix,
                };
                access.into_expression()
            }
        }
    }

    /// 最大chainの主経路だけを一度消費する。添字は通常入口へ戻すため、その内部の
    /// 独立ReadAccess・OrderedValues・CallResultを抑止しない。
    fn render_rooted_projection(
        &self,
        chain: &Expression,
        root: Span,
        backing: &CExpr,
        replacements: &[(Span, CExpr)],
        checked_indices: &[Span],
    ) -> CExpr {
        if chain.span() == root {
            return backing.clone();
        }
        if let Expression::IndexAccess { array, index, .. } = chain
            && let Some(call) = self.string_index(
                chain.span(),
                || {
                    in_context(
                        self.render_rooted_projection(
                            array,
                            root,
                            backing,
                            replacements,
                            checked_indices,
                        ),
                        CExprContext::AssignmentValue,
                    )
                },
                index,
                replacements,
            )
        {
            return call;
        }
        let (object, projection) = match chain {
            Expression::MemberAccess { object, member, .. } => (
                object,
                format!(".{}", self.member_name(chain.span(), object, &member.value)),
            ),
            Expression::IndexAccess { array, index, .. } => (
                array,
                format!(
                    ".{}[{}]",
                    self.index_member(chain.span()),
                    self.array_index(
                        chain.span(),
                        array,
                        index,
                        replacements,
                        checked_indices.contains(&chain.span())
                    ),
                ),
            ),
            _ => unreachable!("a rooted projection contains only member/index accesses"),
        };
        let object = in_context(
            self.render_rooted_projection(object, root, backing, replacements, checked_indices),
            CExprContext::Operand {
                parent: CExprForm::Postfix,
                side: OperandSide::Left,
            },
        );
        CExpr {
            text: format!("{object}{projection}"),
            form: CExprForm::Postfix,
        }
    }

    pub(super) fn render_ordered_values(
        &self,
        expr: &Expression,
        captures: &[OperandCapture],
        replacements: &[(Span, CExpr)],
        recognize_current_call_result: bool,
    ) -> CExpr {
        self.record_plan(expr.span(), EvaluationPlanKind::OrderedValues);
        let mut parts = Vec::with_capacity(captures.len() + 1);
        let mut scoped_replacements = replacements.to_vec();
        let mut operand_replacements = Vec::new();
        for capture in captures {
            // 子式は通常の入口を通す。子のcapture・call-result backingはここで一度だけ
            // 完成させ、その後のtailでは値の名前へ置換する。
            let value = if let Some(key) = capture.call_operand() {
                let operand = expr.call_operands().unwrap().nth(key.index).unwrap();
                self.render_method_operand(key, operand, &scoped_replacements)
            } else {
                let operand = expression_at(expr, capture.operand())
                    .expect("an ordered-value capture belongs to its expression");
                self.render_expression_with(operand, &scoped_replacements, true)
            };
            let value = in_context(value, CExprContext::AssignmentValue);
            let temp = self.temp_for(capture.key());
            parts.push(format!("{temp} = {value}"));
            let replacement = CExpr {
                text: temp.to_string(),
                form: CExprForm::Atom,
            };
            if let Some(key) = capture.call_operand() {
                operand_replacements.push((key, replacement));
            } else {
                scoped_replacements.push((capture.operand(), replacement));
            }
        }

        // 現在のOrderedValuesだけを消費する。call-resultの認識状態を保ち、独立した
        // 子式は通常の入口へ戻す。span共通の抑止で別種のplanまで止めない。
        let tail = if matches!(expr, Expression::MethodCall { .. }) {
            self.render_method_call(expr, &scoped_replacements, &operand_replacements)
        } else {
            self.render_expression_without_ordered_values(
                expr,
                &scoped_replacements,
                recognize_current_call_result,
            )
        };
        parts.push(in_context(tail, CExprContext::AssignmentValue));
        CExpr {
            text: parts.join(", "),
            form: CExprForm::Comma,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::BodyOwner;

    #[test]
    fn indexed_method_calls_render_one_check_and_capture_the_address_before_an_argument() {
        for (call, parameter) in [
            ("xs[index()].get()", ""),
            ("xs[index()].get(amount())", ", n: i32"),
        ] {
            let source = format!(
                "pub struct Point {{ x: i32 }}
                 impl Point {{
                     pub fn unused(p: &Self) -> i32 {{ return p.x; }}
                     fn get(p: &Self{parameter}) -> i32 {{ return p.x; }}
                 }}
                 fn index() -> i32 {{ return 0; }}
                 fn amount() -> i32 {{ return 1; }}
                 fn get(xs: &[Point; 1]) -> i32 {{ return {call}; }}
                 fn main() -> i32 {{ let xs: [Point; 1] = [Point {{ x: 1 }}]; return get(&xs); }}"
            );
            let c = crate::compile(crate::CompileInput {
                source_name: "main.cyt",
                source: &source,
            })
            .unwrap();
            let line = c
                .lines()
                .find(|line| line.starts_with("    ") && line.contains("cytlus_impl_fn_"))
                .unwrap();
            assert_eq!(line.matches("index()").count(), 1, "{c}");
            assert_eq!(line.matches("cytlus_index_i64(").count(), 1, "{c}");
            if !parameter.is_empty() {
                let address = line.find(" = &").expect("captured receiver address");
                assert!(address < line.find("amount()").unwrap(), "{line}");
            }
            assert_eq!(
                c.lines()
                    .filter(|line| line.starts_with("static ")
                        && line.contains("cytlus_impl_fn_")
                        && line.ends_with(" {"))
                    .count(),
                1,
                "{c}",
            );
        }
    }

    #[test]
    fn shared_span_requires_rendering_each_kept_function() {
        let ledger = PlanLedger::default();
        let site = Span::new(10, 20);
        let first = BodyId::Function(BodyOwner::Concrete(crate::types::FunctionId(0)));
        let second = BodyId::Function(BodyOwner::Concrete(crate::types::FunctionId(1)));
        let kind = EvaluationPlanKind::Match;
        let uses = [((first, site), kind), ((second, site), kind)];
        let keep = KeepSet::selected_for_test(
            vec![true, false],
            [first].into_iter().collect(),
            vec![site],
        );
        let both = KeepSet::selected_for_test(
            vec![true, true],
            [first, second].into_iter().collect(),
            vec![site],
        );

        ledger.record(first, site, kind);
        ledger.assert_rendered_uses(uses, &keep);
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ledger.assert_rendered_uses(uses, &both);
            }))
            .is_err()
        );
        ledger.record(second, site, kind);
        ledger.assert_rendered_uses(uses, &both);
    }
    #[test]
    fn same_owner_body_ledger_distinguishes_missing_and_duplicate_uses() {
        let owner = BodyOwner::Concrete(crate::types::FunctionId(0));
        let root = BodyId::Function(owner);
        let first = BodyId::Literal {
            owner,
            site: Span::new(1, 10),
        };
        let second = BodyId::Literal {
            owner,
            site: Span::new(11, 20),
        };
        let site = Span::new(5, 6);
        let kind = EvaluationPlanKind::OrderedValues;
        let uses = [
            ((root, site), kind),
            ((first, site), kind),
            ((second, site), kind),
        ];
        let keep = KeepSet::selected_for_test(
            vec![true],
            [root, first, second].into_iter().collect(),
            vec![site],
        );
        let ledger = PlanLedger::default();
        ledger.record(root, site, kind);
        ledger.record(first, site, kind);
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                || ledger.assert_rendered_uses(uses, &keep)
            ))
            .is_err()
        );
        ledger.record(second, site, kind);
        ledger.assert_rendered_uses(uses, &keep);
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                || ledger.record(first, site, kind)
            ))
            .is_err()
        );
        ledger.assert_rendered_uses(uses, &keep);
    }

    #[test]
    fn selected_without_literals_still_requires_every_normal_body_plan() {
        let root = BodyId::Function(BodyOwner::Concrete(crate::types::FunctionId(0)));
        let site = Span::new(1, 2);
        let uses = [((root, site), EvaluationPlanKind::OrderedValues)];
        let keep = KeepSet::selected_for_test(vec![true], [root].into_iter().collect(), vec![site]);
        let ledger = PlanLedger::default();
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                || ledger.assert_rendered_uses(uses, &keep)
            ))
            .is_err()
        );
        ledger.record(root, site, EvaluationPlanKind::OrderedValues);
        ledger.assert_rendered_uses(uses, &keep);
    }
}
