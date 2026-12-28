use super::sequencing::AccessRender;
use super::{CExpr, CExprContext, CExprForm, CodeGenerator, in_context};
use crate::ast::Expression;
use crate::diagnostic::Span;
use crate::types::{
    EvaluationPlan, EvaluationPlanKind, EvaluationTempKind, ResolvedType, SubslicePlan,
};

impl CodeGenerator<'_> {
    pub(super) fn subslice_plan(&self, site: Span) -> &SubslicePlan {
        self.body()
            .evaluation_plans_at(site)
            .iter()
            .find_map(|plan| match plan {
                EvaluationPlan::Subslice(plan) => Some(plan),
                _ => None,
            })
            .expect("subslice argument requires a typed plan")
    }

    pub(super) fn subslice_base_capture(&self, site: Span, access: AccessRender) -> Vec<String> {
        let plan = self.subslice_plan(site);
        let base = self.temp_for(plan.base.key);
        let owned = self
            .body()
            .reference_argument_at(site)
            .is_some_and(|reference| {
                reference.kind
                    == crate::types::ReferenceArgumentKind::Subslice {
                        source: crate::types::SubsliceSource::OwnedStringBytes,
                    }
            });
        let value = if owned {
            self.owned_string_view(access.address())
        } else {
            match plan.base.kind {
                EvaluationTempKind::PlacePointer | EvaluationTempKind::ReadOnlyPlacePointer => {
                    access.address()
                }
                EvaluationTempKind::Value => access.into_expression(),
            }
        };
        let value = in_context(value, CExprContext::AssignmentValue);
        let length = match &plan.base.ty {
            ResolvedType::Array { length, .. } => format!("{length}u"),
            ResolvedType::Slice { .. } => format!("{base}.{}", self.names.slice_members().1),
            ResolvedType::Str | ResolvedType::StrView => {
                format!("{base}.{}", self.names.string_names().len)
            }
            ResolvedType::Struct(_) => self.block_length(&format!("(*{base})")),
            _ => unreachable!("subslice base must have a length"),
        };
        vec![
            format!("{base} = {value}"),
            format!("{} = {length}", self.temp_for(plan.unsigned[2])),
        ]
    }

    pub(super) fn subslice_result(&self, site: Span) -> CExpr {
        let plan = self.subslice_plan(site);
        let reference = self.body().reference_argument_at(site).unwrap();
        let start = self.temp_for(plan.start.key);
        let end = self.temp_for(plan.end.key);
        let [unsigned_start, unsigned_end, length] = plan.unsigned.map(|key| self.temp_for(key));
        let mut parts = Vec::new();
        let negative = [(&plan.start.ty, start), (&plan.end.ty, end)]
            .into_iter()
            .filter(|(ty, _)| ty.is_signed_integer())
            .map(|(_, name)| format!("{name} < 0"))
            .collect::<Vec<_>>();
        let trap = self.names.trap();
        if !negative.is_empty() {
            parts.push(format!("({}) ? {trap}() : (void)0", negative.join(" || ")));
        }
        parts.push(format!("{unsigned_start} = {start}"));
        parts.push(format!("{unsigned_end} = {end}"));
        parts.push(format!(
            "({unsigned_start} > {unsigned_end} || {unsigned_end} > {length}) ? {trap}() : (void)0"
        ));
        let base = self.temp_for(plan.base.key);
        let data = match plan.base.ty {
            ResolvedType::Array { .. } => format!("{base}->{}", self.names.array_items()),
            ResolvedType::Slice { .. } => format!("{base}.{}", self.names.slice_members().0),
            ResolvedType::Str | ResolvedType::StrView => {
                format!("{base}.{}", self.names.string_names().bytes)
            }
            ResolvedType::Struct(_) => format!("{base}->{}", self.buffer_members().data),
            _ => unreachable!("subslice base must have data"),
        };
        let descriptor = self.names.slice_type(&reference.ty);
        let (data_member, len_member) = self.names.slice_members();
        parts.push(format!("({descriptor}){{ .{data_member} = {data} + {unsigned_start}, .{len_member} = {unsigned_end} - {unsigned_start} }}"));
        CExpr {
            text: parts.join(", "),
            form: CExprForm::Comma,
        }
    }

    pub(super) fn evaluate_subslice(
        &mut self,
        expression: &Expression,
        base: Span,
        start: Span,
        end: Span,
    ) -> CExpr {
        let site = expression.span();
        let base = super::expression_at(expression, base).unwrap();
        let access = if self
            .validated
            .propagation_evaluation_at(self.body_context(), base.span())
            .is_some()
        {
            AccessRender {
                prefix: Vec::new(),
                rooted_tail: self.evaluate_expression(base),
            }
        } else {
            let anchors = self
                .body()
                .evaluation_plans_at(site)
                .iter()
                .find_map(|plan| match plan {
                    EvaluationPlan::ReferencePlace { anchors, .. } => Some(anchors),
                    _ => None,
                })
                .unwrap();
            self.render_place_access(
                base,
                anchors
                    .iter()
                    .map(|capture| (capture.anchor.access, capture.key)),
                &[],
            )
        };
        for assignment in self.subslice_base_capture(site, access) {
            self.emit(&format!("{assignment};"));
        }
        let plan = self.subslice_plan(site).clone();
        for (span, capture) in [(start, &plan.start), (end, &plan.end)] {
            let value = self.evaluate_expression(super::expression_at(expression, span).unwrap());
            let value = in_context(value, CExprContext::AssignmentValue);
            self.emit(&format!("{} = {value};", self.temp_for(capture.key)));
        }
        self.record_plan(site, EvaluationPlanKind::ReferencePlace);
        self.record_plan(site, EvaluationPlanKind::Subslice);
        self.subslice_result(site)
    }
}
