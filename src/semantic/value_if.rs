use super::*;
use typing::{Expectation, ExpressionUse, TypeResult, TypingContext};

pub(super) fn type_if(
    expression: &Expression,
    usage: ExpressionUse<'_>,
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
    let mut results = Vec::with_capacity(2);
    for branch in [consequence, alternative] {
        cx.scopes.enter_scope();
        cx.defer_names.push_frame();
        let ty = tagged_unions::resolve_branch(branch, usage.expectation(), cx);
        results.push((branch.span(), ty));
        cx.defer_names.pop_frame();
        cx.scopes.leave_scope();
    }
    let ty = tagged_unions::unify_results(expression.span(), &results, usage, cx);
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
    let result = tagged_unions::resolve_branch(body, expectation, cx);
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
