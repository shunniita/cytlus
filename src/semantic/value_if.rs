use super::*;
use typing::{Expectation, TypeResult, TypingContext, resolve_value};

pub(super) fn type_if(
    expression: &Expression,
    expectation: Expectation<'_>,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let Expression::ValueIf {
        condition,
        consequence,
        alternative,
        ..
    } = expression
    else {
        unreachable!()
    };
    let before = cx.diagnostics.len();
    check_condition(condition, cx);
    let branch_expectation = tagged_unions::branch_expectation(expectation);
    let mut results = Vec::with_capacity(2);
    for branch in [consequence, alternative] {
        cx.scopes.enter_scope();
        cx.defer_names.push_frame();
        let ty = resolve_value(branch, branch_expectation, cx);
        results.push((branch.span(), ty));
        cx.defer_names.pop_frame();
        cx.scopes.leave_scope();
    }
    let ty = tagged_unions::unify_branch_types(expression.span(), &results, expectation, cx);
    if cx.diagnostics.len() != before {
        return TypeResult::Poisoned;
    }
    match ty {
        Some(ty) => {
            for branch in [consequence, alternative] {
                if matches!(branch.as_ref(), Expression::ArrayLiteral { .. }) {
                    cx.array_literal_values.record(branch.span(), ty.clone());
                }
            }
            TypeResult::Known(ty)
        }
        None => TypeResult::Poisoned,
    }
}

pub(super) fn type_binding(
    name: &Identifier,
    value: &Expression,
    body: &Expression,
    expectation: Expectation<'_>,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let before = cx.diagnostics.len();
    let ty = if matches!(value, Expression::FunctionLiteral { .. }) {
        closure_typing::type_literal(value, cx)
    } else {
        resolve_let_type(value, None, cx)
    };
    cx.scopes.enter_scope();
    cx.defer_names.push_frame();
    typing::declare_immutable_binding(name, ty, cx);
    let result = resolve_value(body, expectation, cx);
    cx.defer_names.pop_frame();
    cx.scopes.leave_scope();
    if cx.diagnostics.len() != before {
        return TypeResult::Poisoned;
    }
    let Some(ty) = result else {
        return TypeResult::Poisoned;
    };
    if matches!(body, Expression::ArrayLiteral { .. }) {
        cx.array_literal_values.record(body.span(), ty.clone());
    }
    TypeResult::Known(ty)
}
