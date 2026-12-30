use super::{CExprContext, CodeGenerator, in_context, integer_bits, integer_is_signed};
use crate::ast::{BlockStatement, ForEachSource, RangeEnd};
use crate::diagnostic::Span;
use crate::types::{ForEachSourcePlan, TempKey};

impl CodeGenerator<'_> {
    pub(super) fn generate_range_foreach(
        &mut self,
        site: Span,
        source: &ForEachSource,
        body: &BlockStatement,
    ) {
        let plan = self
            .body()
            .foreach_plan_at(site)
            .expect("validated for-each plan")
            .clone();
        if let ForEachSourcePlan::Slice { index, .. } = plan.source {
            return self.generate_slice_foreach(index, plan.binding.key, source, body);
        }
        if let ForEachSourcePlan::Text { snapshot, index } = plan.source {
            let ForEachSource::Array { expression } = source else {
                unreachable!("text source");
            };
            self.enter_loop();
            let snapshot = self.temp_for(snapshot).to_string();
            let index = self.temp_for(index).to_string();
            let binding = self.temp_for(plan.binding.key).to_string();
            let owned = self.validated.owned_string_type().is_some_and(|id| {
                self.body().foreach_sources().iter().any(|(owner, ty)| {
                    *owner == site && *ty == crate::types::ResolvedType::Struct(id)
                })
            });
            let value = if owned {
                let access = self.render_place_access(expression, std::iter::empty(), &[]);
                assert!(
                    access.prefix.is_empty(),
                    "text place has no pending captures"
                );
                in_context(
                    self.owned_string_view(access.address()),
                    CExprContext::AssignmentValue,
                )
            } else {
                in_context(
                    self.evaluate_expression(expression),
                    CExprContext::AssignmentValue,
                )
            };
            let names = self.names.string_names();
            let len = names.len.clone();
            let next = names.next_char.as_ref().expect("text decoder").clone();
            self.emit("{");
            self.indent_level += 1;
            self.emit(&format!("{snapshot} = {value};"));
            self.emit(&format!("{index} = 0;"));
            self.emit(&format!("while ({index} < {snapshot}.{len}) {{"));
            self.indent_level += 1;
            self.emit(&format!("{binding} = {next}({snapshot}, &{index});"));
            self.emit(&format!("(void){binding};"));
            self.emit_block_body(body);
            let context = self.finish_loop_body();
            self.indent_level -= 1;
            self.emit("}");
            self.indent_level -= 1;
            self.emit("}");
            self.emit_break_target(context);
            return;
        }
        if let ForEachSourcePlan::Array {
            ref ty,
            snapshot,
            index,
        }
        | ForEachSourcePlan::Buffer {
            ref ty,
            snapshot,
            index,
        } = plan.source
        {
            let ForEachSource::Array { expression } = source else {
                unreachable!("array plan requires an array source");
            };
            self.enter_loop();
            let snapshot = self.temp_for(snapshot).to_string();
            let index = self.temp_for(index).to_string();
            let binding = self.temp_for(plan.binding.key).to_string();
            let (length, items) = match ty {
                crate::types::ResolvedType::Array { length, .. } => {
                    (length.to_string(), self.names.array_items().to_string())
                }
                _ => (
                    self.block_length(&snapshot),
                    self.buffer_members().data.clone(),
                ),
            };
            let value = in_context(
                self.evaluate_expression(expression),
                CExprContext::AssignmentValue,
            );
            self.emit("{");
            self.indent_level += 1;
            self.emit(&format!("{snapshot} = {value};"));
            self.emit(&format!(
                "for ({index} = 0; {index} < {length}; ++{index}) {{"
            ));
            self.indent_level += 1;
            self.emit(&format!("{binding} = {snapshot}.{items}[{index}];"));
            self.emit(&format!("(void){binding};"));
            self.emit_block_body(body);
            let context = self.finish_loop_body();
            self.indent_level -= 1;
            self.emit("}");
            self.indent_level -= 1;
            self.emit("}");
            self.emit_break_target(context);
            return;
        }
        let ForEachSourcePlan::Range {
            ty,
            current,
            end,
            stride,
            check_zero,
        } = plan.source
        else {
            unreachable!("non-array for-each requires a range plan");
        };
        let ForEachSource::Range {
            start,
            end: end_expr,
            step,
            endpoint,
        } = source
        else {
            unreachable!("range plan requires a range source");
        };
        self.enter_loop();
        let current = self.temp_for(current).to_string();
        let end = self.temp_for(end).to_string();
        let stride = self.temp_for(stride).to_string();
        let binding = self.temp_for(plan.binding.key).to_string();
        self.emit("{");
        self.indent_level += 1;
        let start = in_context(
            self.evaluate_expression(start),
            CExprContext::AssignmentValue,
        );
        self.emit(&format!("{current} = {start};"));
        let end_expr = in_context(
            self.evaluate_expression(end_expr),
            CExprContext::AssignmentValue,
        );
        self.emit(&format!("{end} = {end_expr};"));
        let step = step
            .as_deref()
            .map(|step| {
                in_context(
                    self.evaluate_expression(step),
                    CExprContext::AssignmentValue,
                )
            })
            .unwrap_or_else(|| format!("({})1", crate::cnames::integer_name(&ty)));
        self.emit(&format!("{stride} = {step};"));
        if check_zero {
            self.emit(&format!(
                "if ({stride} == 0) {{ {}(); }}",
                self.names.trap()
            ));
        }
        let bits = integer_bits(&ty);
        let signed = integer_is_signed(&ty);
        let max = format!("{}{bits}_MAX", if signed { "INT" } else { "UINT" });
        let (ascending, descending) = match endpoint {
            RangeEnd::Exclusive => ("<", ">"),
            RangeEnd::Inclusive => ("<=", ">="),
        };
        let condition = if signed {
            format!("{stride} > 0 ? {current} {ascending} {end} : {current} {descending} {end}")
        } else {
            format!("{current} {ascending} {end}")
        };
        self.emit(&format!("while ({condition}) {{"));
        self.indent_level += 1;
        self.emit(&format!("{binding} = {current};"));
        self.emit(&format!("(void){binding};"));
        self.emit("{");
        self.emit_block_body(body);
        self.emit("}");
        let context = self.finish_loop_body();
        if signed {
            self.emit(&format!("if ({stride} > 0) {{"));
            self.indent_level += 1;
            self.emit(&format!("if ({current} > {max} - {stride}) {{ break; }}"));
            self.indent_level -= 1;
            self.emit("} else {");
            self.indent_level += 1;
            self.emit(&format!(
                "if ({current} < INT{bits}_MIN - {stride}) {{ break; }}"
            ));
            self.indent_level -= 1;
            self.emit("}");
        } else {
            self.emit(&format!("if ({current} > {max} - {stride}) {{ break; }}"));
        }
        self.emit(&format!(
            "{current} = ({})({current} + {stride});",
            crate::cnames::integer_name(&ty)
        ));
        self.indent_level -= 1;
        self.emit("}");
        self.indent_level -= 1;
        self.emit("}");
        self.emit_break_target(context);
    }

    fn generate_slice_foreach(
        &mut self,
        index: TempKey,
        binding: TempKey,
        source: &ForEachSource,
        body: &BlockStatement,
    ) {
        let ForEachSource::Array { expression } = source else {
            unreachable!("a slice plan requires a named source");
        };
        self.enter_loop();
        let index = self.temp_for(index).to_string();
        let binding = self.temp_for(binding).to_string();
        let slice = in_context(
            self.evaluate_expression(expression),
            CExprContext::Operand {
                parent: super::CExprForm::Postfix,
                side: super::OperandSide::Left,
            },
        );
        let (data, len) = self.names.slice_members();
        let head = format!("for ({index} = 0; {index} < {slice}.{len}; ++{index}) {{");
        let item = format!("{binding} = {slice}.{data}[{index}];");
        self.emit(&head);
        self.indent_level += 1;
        self.emit(&item);
        self.emit(&format!("(void){binding};"));
        self.emit_block_body(body);
        let context = self.finish_loop_body();
        self.indent_level -= 1;
        self.emit("}");
        self.emit_break_target(context);
    }
}
