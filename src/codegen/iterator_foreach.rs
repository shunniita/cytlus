use super::{CExpr, CExprContext, CExprForm, CodeGenerator, expression_at, in_context};
use crate::ast::{BlockStatement, Expression, ForEachBinding};
use crate::types::{
    BoundsSite, EvaluationPlanKind, EvaluationTempKind, IteratorForEachPlan, IteratorPlacePlan,
    IteratorProjectionKind, IteratorReceiverPlan,
};

#[cfg(test)]
mod tests;

impl CodeGenerator<'_> {
    pub(super) fn generate_iterator_foreach(
        &mut self,
        plan: &IteratorForEachPlan,
        expression: &Expression,
        binding: &ForEachBinding,
        body: &BlockStatement,
    ) {
        self.record_plan(plan.site, EvaluationPlanKind::IteratorForEach);
        self.emit("{");
        self.indent_level += 1;
        self.emit_iterator_start(plan, expression);
        self.enter_loop();
        self.emit("while (1) {");
        self.indent_level += 1;
        let result = self.temp_for(plan.result.key).to_owned();
        let next = self.names.function_c_name(plan.next);
        let address = self.temp_for(plan.address.key);
        self.emit(&format!("{result} = {next}({address});"));
        self.emit(&format!(
            "if ({result}.{} == UINT64_C({})) {{ break; }}",
            self.names.enum_tag_member(),
            plan.none.0,
        ));
        let payload = self.enum_payload_value(&result, plan.some, 0);
        for declaration in
            self.pattern_binding_declarations(&binding.iterator_pattern(), &plan.pattern, &payload)
        {
            self.emit(&declaration);
        }
        self.emit_block_body(body);
        let context = self.finish_loop_body();
        self.indent_level -= 1;
        self.emit("}");
        self.indent_level -= 1;
        self.emit("}");
        self.emit_break_target(context);
    }

    fn emit_iterator_start(&mut self, plan: &IteratorForEachPlan, expression: &Expression) {
        let address = self.temp_for(plan.address.key).to_owned();
        match &plan.receiver {
            IteratorReceiverPlan::Owned(storage) => {
                let value = in_context(
                    self.evaluate_expression(expression),
                    CExprContext::AssignmentValue,
                );
                let storage = self.temp_for(storage.key).to_owned();
                self.emit(&format!("{storage} = {value};"));
                self.emit(&format!("{address} = &{storage};"));
            }
            IteratorReceiverPlan::Place(place) => {
                self.emit_iterator_place(place, expression, &address)
            }
        }
    }

    fn emit_iterator_place(
        &mut self,
        place: &IteratorPlacePlan,
        expression: &Expression,
        address: &str,
    ) {
        let root = expression_at(expression, place.root).expect("validated iterator root");
        let value = self.expression_in(root, CExprContext::Value);
        let Some(storage) = &place.root_storage else {
            self.emit(&format!("{address} = &{value};"));
            return;
        };
        let storage_name = self.temp_for(storage.key);
        let (initializer, mut base) = if storage.kind == EvaluationTempKind::Value {
            (value, storage_name.to_owned())
        } else {
            (format!("&{value}"), format!("(*{storage_name})"))
        };
        self.emit(&format!("{storage_name} = {initializer};"));
        for projection in &place.projections {
            if let Some(propagation) = self
                .validated
                .propagation_evaluation_at(self.body_context(), projection.site)
            {
                // Projecting from the saved base already lowers this part of propagation.
                assert!(propagation.reuses.is_empty() && propagation.result.is_none());
                self.record_plan(projection.site, EvaluationPlanKind::Propagation);
            }
            let access =
                expression_at(expression, projection.site).expect("validated iterator projection");
            let member = match (&projection.kind, access) {
                (IteratorProjectionKind::Field(field), Expression::MemberAccess { object, .. }) => {
                    self.member_name(projection.site, object, field)
                        .into_owned()
                }
                (
                    IteratorProjectionKind::Index { value, bounds, .. },
                    Expression::IndexAccess { array, index, .. },
                ) => {
                    let evaluated = in_context(
                        self.evaluate_expression(index),
                        CExprContext::AssignmentValue,
                    );
                    let index_name = self.temp_for(value.key).to_owned();
                    self.emit(&format!("{index_name} = {evaluated};"));
                    if matches!(bounds, BoundsSite::Runtime { .. }) {
                        let replacements = [
                            (array.span(), base.clone()),
                            (index.span(), index_name.clone()),
                        ]
                        .map(|(site, text)| {
                            (
                                site,
                                CExpr {
                                    text,
                                    form: CExprForm::Atom,
                                },
                            )
                        });
                        let checked =
                            self.array_index(projection.site, array, index, &replacements, false);
                        self.emit(&format!("(void){checked};"));
                    }
                    format!("{}[{index_name}]", self.index_member(projection.site))
                }
                _ => unreachable!("iterator projection must match its source expression"),
            };
            let target = self.temp_for(projection.address.key);
            let assignment = format!("{target} = &{base}.{member};");
            base = format!("(*{target})");
            self.emit(&assignment);
        }
    }
}
