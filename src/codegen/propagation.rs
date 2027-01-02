use super::{
    CExpr, CExprContext, CExprForm, CodeGenerator, Demand, OperandSide, UNIT_VALUE, expression_at,
    in_context,
};
use std::collections::HashSet;

use crate::ast::Expression;
use crate::types::{
    CallOperandKey, EvaluationPlanKind, EvaluationTempKind, EvaluationTempRequest,
    PropagationAction, PropagationOperand, TempKey, TempRole,
};

fn uses_legacy_left(operands: &[PropagationOperand]) -> bool {
    matches!(operands, [left, _] if left.storage.as_ref().is_some_and(|storage| storage.key.role == TempRole::Legacy))
}

impl CodeGenerator<'_> {
    pub(super) fn evaluate_expression(&mut self, expression: &Expression) -> CExpr {
        self.evaluate_expression_for(expression, Demand::Value)
    }

    pub(super) fn evaluate_expression_for(
        &mut self,
        expression: &Expression,
        demand: Demand,
    ) -> CExpr {
        let Some(plan) = self
            .validated
            .propagation_evaluation_at(self.body_context(), expression.span())
            .cloned()
        else {
            if expression.listed_elements().is_some()
                && self.ordered_aggregate_key(expression).is_none()
                && self
                    .body()
                    .array_literal_value_at(expression.span())
                    .is_none()
            {
                return self.render_propagation_array(expression, &[]);
            }
            return self.render_expression_for(expression, &[], true, demand);
        };
        self.record_plan(expression.span(), EvaluationPlanKind::Propagation);
        if let Some(call) = self.fixed_init_call(expression) {
            return call;
        }
        let value = match &plan.action {
            PropagationAction::Subslice { base, start, end } => {
                self.evaluate_subslice(expression, *base, *start, *end)
            }
            PropagationAction::ValueIf {
                condition,
                consequence,
                alternative,
            } => {
                let condition = in_context(
                    self.evaluate_expression(expression_at(expression, *condition).unwrap()),
                    CExprContext::AssignmentValue,
                );
                self.emit(&format!("if ({condition}) {{"));
                self.indent_level += 1;
                let result = self.evaluate_value_tail(
                    expression_at(expression, *consequence).unwrap(),
                    plan.result.as_ref(),
                    CExprContext::Value,
                );
                self.indent_level -= 1;
                self.emit("} else {");
                self.indent_level += 1;
                self.evaluate_value_tail(
                    expression_at(expression, *alternative).unwrap(),
                    plan.result.as_ref(),
                    CExprContext::Value,
                );
                self.indent_level -= 1;
                self.emit("}");
                result
            }
            PropagationAction::LetIn {
                binding,
                initializer,
                storage,
                body,
            } => {
                let value =
                    self.evaluate_expression(expression_at(expression, *initializer).unwrap());
                let value = self.save_propagation_value(storage, value, false);
                let Expression::LetIn { name, .. } = expression else {
                    unreachable!("validated local binding plan")
                };
                debug_assert_eq!(binding.body, self.body_context());
                debug_assert_eq!(binding.declaration, name.token.span);
                let name = self
                    .names
                    .c_name(&name.value, crate::creserved::NamePosition::BlockScope)
                    .to_owned();
                let declaration = self.c_const_decl(&storage.ty, &name);
                self.emit("{");
                self.indent_level += 1;
                self.emit(&format!("{declaration} = {};", value.text));
                self.emit(&format!("(void){name};"));
                let result = self.evaluate_value_tail(
                    expression_at(expression, *body).unwrap(),
                    plan.result.as_ref(),
                    CExprContext::Value,
                );
                self.indent_level -= 1;
                self.emit("}");
                result
            }
            PropagationAction::Input { .. } => self.evaluate_propagation_input(expression, plan),
            PropagationAction::Ordered { operands } => {
                if Self::large_infix_tree(expression, |operand, _| {
                    self.numeric_ordered_propagation_operands(operand).is_some()
                }) {
                    self.evaluate_numeric_propagation_tree(
                        expression,
                        operands
                            .as_slice()
                            .try_into()
                            .expect("two numeric operands"),
                    )
                } else {
                    self.evaluate_propagation_ordered(expression, operands)
                }
            }
            PropagationAction::Index { base, index } => {
                self.evaluate_propagation_index(expression, base, *index, &plan.reuses)
            }
            PropagationAction::Assignment {
                address, old_value, ..
            } => self.evaluate_propagation_assignment(
                expression,
                address,
                old_value.as_ref(),
                &plan.reuses,
            ),
            PropagationAction::Unary { operand } => {
                self.evaluate_propagation_unary(expression, *operand, &plan.reuses)
            }
            PropagationAction::ShortCircuit {
                left,
                right,
                evaluate_right_when,
            } => {
                let storage = plan.result.as_ref().expect("short circuit result");
                if Self::large_infix_tree(expression, |operand, _| {
                    self.short_circuit_propagation_result(operand).is_some()
                }) {
                    return self.evaluate_short_circuit_tree(expression, storage);
                }
                let left = self.evaluate_expression(expression_at(expression, *left).unwrap());
                let result = self.save_propagation_value(storage, left, false);
                let test = if *evaluate_right_when {
                    result.text.clone()
                } else {
                    format!("!{}", result.text)
                };
                self.emit(&format!("if ({test}) {{"));
                self.indent_level += 1;
                let right = self.evaluate_expression(expression_at(expression, *right).unwrap());
                self.save_propagation_value(storage, right, false);
                self.indent_level -= 1;
                self.emit("}");
                result
            }
            PropagationAction::Branch { .. } => {
                let Expression::If {
                    condition,
                    consequence,
                    alternative,
                    ..
                } = expression
                else {
                    unreachable!()
                };
                self.generate_if_statement(
                    expression.span(),
                    condition,
                    consequence,
                    alternative.as_ref(),
                );
                CExpr {
                    text: "(void)0".into(),
                    form: CExprForm::Atom,
                }
            }
            PropagationAction::Match { .. } => {
                let Expression::Match {
                    scrutinee, arms, ..
                } = expression
                else {
                    unreachable!()
                };
                let storage = plan.result.as_ref();
                self.evaluate_match_expression(expression.span(), scrutinee, arms, storage)
            }
        };
        // 伝播時は先行引数が退避済みなので、呼び出しを文にして括弧の入れ子を増やさない。
        let value = if self.needs_unit_value(expression, demand) {
            self.emit(&format!("{};", value.text));
            CExpr {
                text: UNIT_VALUE.into(),
                form: CExprForm::Atom,
            }
        } else {
            value
        };
        self.wrap_extern_argument(expression.span(), value)
    }

    fn short_circuit_propagation_result(
        &self,
        expression: &Expression,
    ) -> Option<(&EvaluationTempRequest, bool)> {
        let plan = self
            .validated
            .propagation_evaluation_at(self.body_context(), expression.span())?;
        if let PropagationAction::ShortCircuit {
            evaluate_right_when,
            ..
        } = plan.action
        {
            Some((
                plan.result.as_ref().expect("short circuit result"),
                evaluate_right_when,
            ))
        } else {
            None
        }
    }

    fn evaluate_short_circuit_tree(
        &mut self,
        expression: &Expression,
        storage: &EvaluationTempRequest,
    ) -> CExpr {
        enum Frame<'a> {
            Evaluate {
                operand: &'a Expression,
                enabled: Option<String>,
                destination: String,
            },
            Right {
                operand: &'a Expression,
                enabled: Option<String>,
                result: String,
                evaluate_when: bool,
            },
            Copy {
                enabled: Option<String>,
                source: String,
                destination: String,
            },
        }
        let result = self.temp_for(storage.key).to_owned();
        // 条件不成立時に一時変数の値を保持できるよう、先に全結果を初期化する。
        let mut nodes = vec![expression];
        while let Some(node) = nodes.pop() {
            if let Expression::Infix { left, right, .. } = node
                && let Some((storage, _)) = self.short_circuit_propagation_result(node)
            {
                self.emit(&format!("{} = false;", self.temp_for(storage.key)));
                nodes.push(right);
                nodes.push(left);
            }
        }
        let mut pending = vec![Frame::Evaluate {
            operand: expression,
            enabled: None,
            destination: result.clone(),
        }];
        while let Some(frame) = pending.pop() {
            match frame {
                Frame::Evaluate {
                    operand,
                    enabled,
                    destination,
                } => {
                    if let Expression::Infix { left, right, .. } = operand
                        && let Some((storage, evaluate_when)) =
                            self.short_circuit_propagation_result(operand)
                    {
                        if !std::ptr::eq(operand, expression) {
                            self.record_plan(operand.span(), EvaluationPlanKind::Propagation);
                        }
                        let slot = self.temp_for(storage.key).to_owned();
                        if slot != destination {
                            pending.push(Frame::Copy {
                                enabled: enabled.clone(),
                                source: slot.clone(),
                                destination,
                            });
                        }
                        pending.push(Frame::Right {
                            operand: right,
                            enabled: enabled.clone(),
                            result: slot.clone(),
                            evaluate_when,
                        });
                        pending.push(Frame::Evaluate {
                            operand: left,
                            enabled,
                            destination: slot,
                        });
                    } else if let Expression::Boolean { value, .. } = operand {
                        self.select_when_enabled(
                            enabled.as_deref(),
                            &destination,
                            &value.to_string(),
                        );
                    } else {
                        self.assign_when_enabled(enabled.as_deref(), &destination, |generator| {
                            in_context(
                                generator.evaluate_expression(operand),
                                CExprContext::AssignmentValue,
                            )
                        });
                    }
                }
                Frame::Right {
                    operand,
                    enabled,
                    result,
                    evaluate_when,
                } => {
                    let guard = self.next_expression_spill(crate::cnames::ExpressionSpill::Bool);
                    let negate = if evaluate_when { "" } else { "!" };
                    let condition = match enabled {
                        Some(parent) => format!("{parent} & {negate}{result}"),
                        None => format!("{negate}{result}"),
                    };
                    self.emit(&format!("{guard} = {condition};"));
                    pending.push(Frame::Evaluate {
                        operand,
                        enabled: Some(guard),
                        destination: result,
                    });
                }
                Frame::Copy {
                    enabled,
                    source,
                    destination,
                } => {
                    self.select_when_enabled(enabled.as_deref(), &destination, &source);
                }
            }
        }
        CExpr {
            text: result,
            form: CExprForm::Atom,
        }
    }

    fn select_when_enabled(&mut self, enabled: Option<&str>, destination: &str, value: &str) {
        if let Some(guard) = enabled {
            self.emit(&format!(
                "{destination} = {guard} ? {value} : {destination};"
            ));
        } else {
            self.emit(&format!("{destination} = {value};"));
        }
    }

    fn assign_when_enabled(
        &mut self,
        enabled: Option<&str>,
        destination: &str,
        evaluate: impl FnOnce(&mut Self) -> String,
    ) {
        if let Some(guard) = enabled {
            self.emit(&format!("if ({guard}) {{"));
            self.indent_level += 1;
        }
        let value = evaluate(self);
        self.emit(&format!("{destination} = {value};"));
        if enabled.is_some() {
            self.indent_level -= 1;
            self.emit("}");
        }
    }

    fn numeric_ordered_propagation_operands(
        &self,
        expression: &Expression,
    ) -> Option<&[PropagationOperand; 2]> {
        let site = expression.span();
        if !matches!(expression, Expression::Infix { .. })
            || (self.body().float_plan_at(site).is_none()
                && self.sequenced_infix_helper(site).is_none())
        {
            return None;
        }
        match &self
            .validated
            .propagation_evaluation_at(self.body_context(), site)?
            .action
        {
            PropagationAction::Ordered { operands } => Some(
                operands
                    .as_slice()
                    .try_into()
                    .expect("two numeric operands"),
            ),
            _ => None,
        }
    }

    fn evaluate_numeric_propagation_tree(
        &mut self,
        expression: &Expression,
        operands: &[PropagationOperand; 2],
    ) -> CExpr {
        enum Frame<'a> {
            Operand(&'a Expression),
            Save(EvaluationTempRequest),
            Finish {
                operation: &'a Expression,
                operand_spans: [crate::diagnostic::Span; 2],
                legacy_left: bool,
            },
        }
        fn push_operands<'a>(
            pending: &mut Vec<Frame<'a>>,
            expression: &'a Expression,
            operands: &[PropagationOperand; 2],
        ) {
            let Expression::Infix { left, right, .. } = expression else {
                unreachable!("numeric propagation belongs to an infix operation");
            };
            assert_eq!(operands[0].expression, left.span());
            assert_eq!(operands[1].expression, right.span());
            pending.push(Frame::Finish {
                operation: expression,
                operand_spans: [operands[0].expression, operands[1].expression],
                legacy_left: uses_legacy_left(operands),
            });
            for (operand, plan) in [left, right].into_iter().zip(operands).rev() {
                if let Some(storage) = &plan.storage {
                    pending.push(Frame::Save(storage.clone()));
                }
                pending.push(Frame::Operand(operand));
            }
        }
        let mut pending = Vec::new();
        push_operands(&mut pending, expression, operands);
        let mut values = Vec::new();
        while let Some(frame) = pending.pop() {
            match frame {
                Frame::Operand(child) => {
                    if let Some(operands) = self.numeric_ordered_propagation_operands(child) {
                        self.record_plan(child.span(), EvaluationPlanKind::Propagation);
                        push_operands(&mut pending, child, operands);
                    } else {
                        values.push(self.evaluate_expression(child));
                    }
                }
                Frame::Save(storage) => {
                    let value = values.pop().expect("evaluated operand");
                    values.push(self.save_propagation_value(&storage, value, false));
                }
                Frame::Finish {
                    operation,
                    operand_spans,
                    legacy_left,
                } => {
                    let right = values.pop().expect("evaluated right operand");
                    let left = values.pop().expect("evaluated left operand");
                    let replacements = operand_spans.into_iter().zip([left, right]).collect();
                    let value = self.finish_propagation_ordered(
                        operation,
                        legacy_left,
                        replacements,
                        Vec::new(),
                    );
                    let site = operation.span();
                    let slot = if self.sequenced_infix_helper(site).is_some() {
                        self.temp_at(site).to_owned()
                    } else {
                        self.next_float_spill(self.body().float_plan_at(site).unwrap().width)
                    };
                    self.emit(&format!(
                        "{slot} = {};",
                        in_context(value, CExprContext::AssignmentValue)
                    ));
                    values.push(CExpr {
                        text: slot,
                        form: CExprForm::Postfix,
                    });
                }
            }
        }
        values.pop().expect("evaluated numeric operation")
    }

    fn evaluate_propagation_ordered(
        &mut self,
        expression: &Expression,
        operands: &[PropagationOperand],
    ) -> CExpr {
        let mut replacements = Vec::new();
        let mut operand_replacements = Vec::new();
        for operand in operands {
            let value = if let Some(key) = operand.call_operand {
                let child = expression.call_operands().unwrap().nth(key.index).unwrap();
                self.evaluate_method_operand(key, child)
            } else {
                let child = expression_at(expression, operand.expression).unwrap();
                self.evaluate_expression(child)
            };
            let value = match &operand.storage {
                Some(storage) => self.save_propagation_value(storage, value, false),
                None => value,
            };
            if let Some(key) = operand.call_operand {
                operand_replacements.push((key, value));
            } else {
                replacements.push((operand.expression, value));
            }
        }
        self.finish_propagation_ordered(
            expression,
            uses_legacy_left(operands),
            replacements,
            operand_replacements,
        )
    }

    fn finish_propagation_ordered(
        &self,
        expression: &Expression,
        legacy_left: bool,
        replacements: Vec<(crate::diagnostic::Span, CExpr)>,
        operand_replacements: Vec<(CallOperandKey, CExpr)>,
    ) -> CExpr {
        // OrderedValuesの退避は上で実行済み。集成値の構築は自身の旧計画に任せる
        self.record_plan_if_present(expression.span(), EvaluationPlanKind::OrderedValues);
        if matches!(expression, Expression::MethodCall { .. }) {
            return self.render_method_call(expression, &[], &operand_replacements);
        }
        if legacy_left {
            let [(_, lhs), (_, rhs)] = replacements
                .try_into()
                .unwrap_or_else(|_| unreachable!("a sequenced binary operation has two operands"));
            let value = |operand| in_context(operand, CExprContext::AssignmentValue);
            return CExpr {
                text: self.call_numeric_helper(expression.span(), value(lhs), value(rhs)),
                form: CExprForm::Postfix,
            };
        }
        if expression.listed_elements().is_some()
            && self.ordered_aggregate_key(expression).is_none()
        {
            return self.render_propagation_array(expression, &replacements);
        }
        self.render_expression_without_ordered_values(expression, &replacements, true)
    }

    fn evaluate_method_operand(&mut self, key: CallOperandKey, operand: &Expression) -> CExpr {
        if self.body().implicit_reference_plan_at(key).is_none() {
            return self.evaluate_expression(operand);
        }
        if self
            .validated
            .propagation_evaluation_at(self.body_context(), operand.span())
            .is_none()
        {
            return self.render_method_operand(key, operand, &[]);
        }

        self.record_plan(key.call, EvaluationPlanKind::ReferencePlace);
        super::sequencing::AccessRender {
            prefix: Vec::new(),
            rooted_tail: self.evaluate_expression(operand),
        }
        .address()
    }

    fn render_propagation_array(
        &self,
        expression: &Expression,
        replacements: &[(crate::diagnostic::Span, CExpr)],
    ) -> CExpr {
        let ty = self
            .expression_type(expression.span())
            .expect("typed array literal");
        let initializer = self.generate_initializer_with(expression, replacements);
        CExpr {
            text: format!("({}){initializer}", self.names.array_type(ty)),
            form: CExprForm::Postfix,
        }
    }

    fn evaluate_propagation_index(
        &mut self,
        expression: &Expression,
        base: &crate::types::PropagationOperand,
        index: crate::diagnostic::Span,
        reuses: &[EvaluationPlanKind],
    ) -> CExpr {
        for kind in reuses {
            self.record_plan(expression.span(), *kind);
        }
        let array = expression_at(expression, base.expression).unwrap();
        let index_expression = expression_at(expression, index).unwrap();
        let storage = base.storage.as_ref().expect("index retains its base");
        let indices = self.propagation_read_indices(index_expression.span());
        let prefix_indices: Vec<_> = indices
            .iter()
            .filter(|capture| expression_at(array, capture.operand).is_some())
            .cloned()
            .collect();
        let prefix_anchors = self.propagation_place_anchors(array);
        let value = if storage.kind != EvaluationTempKind::Value
            && (!prefix_indices.is_empty() || !prefix_anchors.is_empty())
            && self
                .validated
                .propagation_evaluation_at(self.body_context(), array.span())
                .is_none()
        {
            let address = if prefix_indices.is_empty() {
                self.render_place_access(array, prefix_anchors.into_iter(), &[])
                    .address()
            } else {
                self.build_read_access(array, &prefix_indices, &[])
                    .address()
            };
            let pointer = self.save_propagation_value(storage, address, false);
            CExpr {
                text: format!("(*{})", pointer.text),
                form: CExprForm::Atom,
            }
        } else {
            let value = self.evaluate_expression(array);
            self.save_propagation_value(storage, value, true)
        };
        let index = self.evaluate_expression(index_expression);
        let replacements = vec![
            (base.expression, value.clone()),
            (index_expression.span(), index),
        ];
        if let Some(value) = self.string_index(
            expression.span(),
            || in_context(value.clone(), CExprContext::AssignmentValue),
            index_expression,
            &replacements,
        ) {
            return value;
        }
        let mut index = self.array_index(
            expression.span(),
            array,
            index_expression,
            &replacements,
            false,
        );
        if let Some(capture) = indices
            .iter()
            .find(|capture| capture.operand == index_expression.span())
        {
            let name = self.temp_for(capture.key).to_owned();
            self.emit(&format!("{name} = {index};"));
            index = name;
        }
        let array = in_context(
            value,
            CExprContext::Operand {
                parent: CExprForm::Postfix,
                side: OperandSide::Left,
            },
        );
        CExpr {
            text: format!("{array}.{}[{index}]", self.index_member(expression.span())),
            form: CExprForm::Postfix,
        }
    }

    fn evaluate_propagation_assignment(
        &mut self,
        expression: &Expression,
        address: &EvaluationTempRequest,
        old_value: Option<&EvaluationTempRequest>,
        reuses: &[EvaluationPlanKind],
    ) -> CExpr {
        let (place, value) = match expression {
            Expression::Assign { left, value, .. } => (left.as_ref(), value.as_ref()),
            Expression::CompoundAssign { left, right, .. } => (left.as_ref(), right.as_ref()),
            _ => unreachable!(),
        };
        for kind in reuses {
            self.record_plan(expression.span(), *kind);
        }
        let place = if self
            .validated
            .propagation_evaluation_at(self.body_context(), place.span())
            .is_some()
        {
            let place = self.evaluate_expression(place);
            self.save_propagation_value(address, place, true)
        } else {
            let anchors: Vec<_> = if let Some(array) =
                self.body().array_assignment_at(expression.span())
            {
                array
                    .anchors
                    .iter()
                    .map(|anchor| (anchor.access, crate::cnames::legacy_temp_key(anchor.access)))
                    .collect()
            } else {
                self.body()
                    .evaluation_plans_at(expression.span())
                    .iter()
                    .filter_map(|plan| match plan {
                        crate::types::EvaluationPlan::AssignmentPlace { anchors } => Some(anchors),
                        _ => None,
                    })
                    .flatten()
                    .map(|capture| (capture.anchor.access, capture.key))
                    .collect()
            };
            let (prefix, pointer) =
                self.render_place_pointer_parts(place, anchors.into_iter(), &[]);
            for part in prefix {
                self.emit(&format!("{part};"));
            }
            let name = self.temp_for(address.key).to_owned();
            self.emit(&format!("{name} = {pointer};"));
            CExpr {
                text: format!("(*{name})"),
                form: CExprForm::Atom,
            }
        };
        let old =
            old_value.map(|storage| self.save_propagation_value(storage, place.clone(), false));
        let rhs = in_context(
            self.evaluate_expression(value),
            CExprContext::AssignmentValue,
        );
        let rhs = match old {
            Some(old) => self.call_numeric_helper(
                expression.span(),
                in_context(old, CExprContext::AssignmentValue),
                rhs,
            ),
            None => rhs,
        };
        CExpr {
            text: format!("{} = {rhs}", place.text),
            form: CExprForm::Assign,
        }
    }

    fn evaluate_propagation_unary(
        &mut self,
        expression: &Expression,
        operand: crate::diagnostic::Span,
        reuses: &[EvaluationPlanKind],
    ) -> CExpr {
        if let Expression::Prefix { right, .. } = expression {
            let mut child = right.as_ref();
            while let Expression::Prefix { right, .. } = child {
                let site = child.span();
                if self
                    .validated
                    .propagation_evaluation_at(self.body_context(), site)
                    .is_none()
                {
                    break;
                }
                self.record_plan(site, EvaluationPlanKind::Propagation);
                child = right;
            }
            let value = self.evaluate_expression(child);
            return self.render_expression_before_extern_check(
                expression,
                &[(child.span(), value)],
                true,
            );
        }
        let child = expression_at(expression, operand).unwrap();
        let value = self.evaluate_expression(child);
        if let Expression::MemberAccess { object, member, .. } = expression {
            for kind in reuses {
                self.record_plan(expression.span(), *kind);
            }
            let member = self.member_name(expression.span(), object, &member.value);
            let object = in_context(
                value,
                CExprContext::Operand {
                    parent: CExprForm::Postfix,
                    side: OperandSide::Left,
                },
            );
            CExpr {
                text: format!("{object}.{member}"),
                form: CExprForm::Postfix,
            }
        } else if matches!(expression, Expression::ReferenceArgument { .. }) {
            for kind in reuses {
                self.record_plan(expression.span(), *kind);
            }
            self.render_reference_value(
                expression.span(),
                super::sequencing::AccessRender {
                    prefix: Vec::new(),
                    rooted_tail: value,
                },
            )
        } else {
            self.render_expression_before_extern_check(expression, &[(operand, value)], true)
        }
    }

    fn current_propagation_plans(
        &self,
    ) -> impl Iterator<Item = &crate::types::PropagationEvaluationPlan> {
        let facts = self.validated.body_analysis(self.body_context()).unwrap();
        facts.expressions.iter().filter_map(|site| {
            self.validated
                .propagation_evaluation_at(self.body_context(), *site)
        })
    }

    fn propagation_read_indices(
        &self,
        index: crate::diagnostic::Span,
    ) -> Vec<crate::types::ValueCapture> {
        self.current_propagation_plans()
            .find_map(|plan| {
                let site = plan.site;
                self.body()
                    .evaluation_plans_at(site)
                    .iter()
                    .find_map(|plan| match plan {
                        crate::types::EvaluationPlan::ReadAccess { indices }
                            if indices.iter().any(|capture| capture.operand == index) =>
                        {
                            Some(indices.clone())
                        }
                        _ => None,
                    })
            })
            .unwrap_or_default()
    }

    fn propagation_place_anchors(
        &self,
        array: &Expression,
    ) -> Vec<(crate::diagnostic::Span, crate::types::TempKey)> {
        let mut anchors = Vec::new();
        for plan in self.current_propagation_plans() {
            for reused in self.body().evaluation_plans_at(plan.site) {
                if let crate::types::EvaluationPlan::AssignmentPlace { anchors: captures }
                | crate::types::EvaluationPlan::ReferencePlace {
                    anchors: captures, ..
                } = reused
                {
                    anchors.extend(
                        captures
                            .iter()
                            .filter(|capture| expression_at(array, capture.anchor.access).is_some())
                            .map(|capture| (capture.anchor.access, capture.key)),
                    );
                }
            }
            if let Some(plan) = self.body().array_assignment_at(plan.site) {
                anchors.extend(
                    plan.anchors
                        .iter()
                        .filter(|anchor| expression_at(array, anchor.access).is_some())
                        .map(|anchor| {
                            (anchor.access, crate::cnames::legacy_temp_key(anchor.access))
                        }),
                );
            }
        }
        anchors
    }

    pub(super) fn superseded_propagation_temps(&self) -> HashSet<TempKey> {
        let body = self.body_context();
        let mut keys = HashSet::new();
        for plan in self.current_propagation_plans() {
            let site = plan.site;
            for reused in self.body().evaluation_plans_at(site) {
                if let crate::types::EvaluationPlan::ReferencePlace { anchors, .. }
                | crate::types::EvaluationPlan::AssignmentPlace { anchors } = reused
                {
                    keys.extend(
                        anchors
                            .iter()
                            .filter(|capture| {
                                self.validated
                                    .propagation_evaluation_at(body, capture.anchor.access)
                                    .is_some()
                            })
                            .map(|capture| capture.key),
                    );
                }
            }
            if matches!(plan.action, PropagationAction::Unary { .. })
                && self.body().reference_argument_at(site).is_none()
            {
                keys.extend(
                    self.validated
                        .body_evaluation_temp_requests(body)
                        .unwrap()
                        .iter()
                        .filter(|request| {
                            request.key.owner == site
                                && request.key.role == crate::types::TempRole::ReferenceAnchor
                        })
                        .map(|request| request.key),
                );
            }
            if matches!(
                plan.action,
                PropagationAction::Index { .. } | PropagationAction::Unary { .. }
            ) && self.body().call_result_at(site).is_some()
            {
                keys.insert(crate::cnames::legacy_temp_key(site));
            }
            // 要素の順序を保つ一時領域が要らない配列リテラルは、C の初期化子で直接作る。
            if self.body().array_literal_value_at(site).is_some()
                && self.body().repeat_literal_at(site).is_none()
                && !self
                    .body()
                    .evaluation_plans_at(site)
                    .iter()
                    .any(|plan| plan.kind() == EvaluationPlanKind::OrderedAggregate)
            {
                keys.insert(crate::cnames::legacy_temp_key(site));
            }
            if let PropagationAction::Assignment { old_value, .. } = &plan.action {
                if old_value
                    .as_ref()
                    .is_some_and(|old| old.key.role != TempRole::Legacy)
                {
                    keys.insert(crate::cnames::legacy_temp_key(site));
                }
                if let Some(array) = self.body().array_assignment_at(site) {
                    keys.extend(
                        array
                            .anchors
                            .iter()
                            .filter(|anchor| {
                                self.validated
                                    .propagation_evaluation_at(body, anchor.access)
                                    .is_some()
                            })
                            .map(|anchor| crate::cnames::legacy_temp_key(anchor.access)),
                    );
                    if let Some(literal) = array.literal
                        && !self
                            .body()
                            .evaluation_plans_at(literal)
                            .iter()
                            .any(|plan| plan.kind() == EvaluationPlanKind::OrderedAggregate)
                    {
                        keys.insert(crate::cnames::legacy_temp_key(literal));
                    }
                }
            }
        }
        keys
    }

    fn save_propagation_value(
        &mut self,
        storage: &EvaluationTempRequest,
        value: CExpr,
        take_address: bool,
    ) -> CExpr {
        let pointer = storage.kind != EvaluationTempKind::Value;
        let value = if pointer && take_address {
            format!(
                "&{}",
                in_context(
                    value,
                    CExprContext::Operand {
                        parent: CExprForm::Prefix,
                        side: OperandSide::Right
                    }
                )
            )
        } else {
            in_context(value, CExprContext::AssignmentValue)
        };
        let name = self.temp_for(storage.key).to_owned();
        self.emit(&format!("{name} = {value};"));
        CExpr {
            text: if pointer && take_address {
                format!("(*{name})")
            } else {
                name
            },
            form: CExprForm::Atom,
        }
    }

    pub(super) fn evaluate_value_tail(
        &mut self,
        expression: &Expression,
        storage: Option<&EvaluationTempRequest>,
        discard_context: CExprContext,
    ) -> CExpr {
        if let Some(storage) = storage {
            let value = self.evaluate_expression(expression);
            if value.text == self.temp_for(storage.key) {
                return value;
            }
            self.save_propagation_value(storage, value, false)
        } else {
            let value = self.evaluate_expression_for(expression, Demand::Discard);
            self.emit(&format!("(void)({});", in_context(value, discard_context)));
            CExpr {
                text: "(void)0".into(),
                form: CExprForm::Atom,
            }
        }
    }

    fn evaluate_propagation_input(
        &mut self,
        expression: &Expression,
        plan: crate::types::PropagationEvaluationPlan,
    ) -> CExpr {
        let Expression::Propagate { operand, .. } = expression else {
            unreachable!()
        };
        let PropagationAction::Input { storage, proof, .. } = plan.action else {
            unreachable!("propagation owns an input plan")
        };
        // 入力地点自身に旧計画はない。オペランドの旧計画は従来の描画が消費する
        assert!(
            plan.reuses.is_empty(),
            "propagation input cannot reuse parent plans"
        );
        let input = self.temp_for(storage.key).to_owned();
        let value = in_context(
            self.evaluate_expression(operand),
            CExprContext::AssignmentValue,
        );
        self.emit(&format!("{input} = {value};"));
        self.emit(&format!(
            "if ({input}.{} == UINT64_C({})) {{",
            self.names.enum_tag_member(),
            proof.input.failure_variant.0
        ));
        self.indent_level += 1;
        let arguments = match proof.failure {
            crate::types::PropagationFailure::None => Vec::new(),
            crate::types::PropagationFailure::Error(_) => {
                vec![self.enum_payload_value(&input, proof.input.failure_variant, 0)]
            }
        };
        let value = self.render_enum_value(
            proof.output.enum_id,
            proof.output.failure_variant,
            &arguments,
        );
        self.generate_prepared_return(Some(CExpr {
            text: value,
            form: CExprForm::Postfix,
        }));
        self.indent_level -= 1;
        self.emit("}");
        CExpr {
            text: self.enum_payload_value(&input, proof.input.success_variant, 0),
            form: CExprForm::Postfix,
        }
    }
}
