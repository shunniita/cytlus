//! 配列の繰り返しリテラル `[値; 長さ]` の型検査と、C での埋め方の選択です。

use super::evaluation::{AggregateCandidate, TypedOperand};
use super::typing::{TypeResult, TypingContext, operand_type};
use super::{NamedTypeResolver, const_eval};
use crate::ast::Expression;
use crate::diagnostic::Span;
use crate::types::{ArrayLengthSyntax, RepeatFill, RepeatPlan, ResolvedType};

pub(super) fn type_repeat_literal(
    literal: Span,
    value: &Expression,
    repeat: ArrayLengthSyntax,
    element: &ResolvedType,
    expected_length: u64,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    // 式の長さの誤りは定数評価が診断済み。ここで新しく診断されるのはリテラルの0だけ。
    let length = const_eval::array_length(
        repeat,
        cx.globals.array_length(repeat.span()),
        cx.diagnostics,
    );
    let mut complete = length.is_some();
    match operand_type(value, Some(element), cx) {
        Some(actual) if actual == *element => {}
        Some(actual) => {
            let (expected, found) = (cx.show(element), cx.show(&actual));
            cx.report(
                format!("expected `{expected}`, found `{found}`"),
                value.span(),
            );
            complete = false;
        }
        None => complete = false,
    }
    if let Some(length) = length
        && length != expected_length
    {
        cx.report(
            format!("expected {expected_length} elements, found {length}"),
            literal,
        );
        complete = false;
    }
    if cx.move_kinds.contains_move(element) {
        // move 型の要素は、期待型を書いた位置が配列の型として診断済み。
        if !cx.move_kinds.aggregate_element_is_forbidden(element) {
            let element = cx.show(element);
            cx.report(
                format!("a repeated array element must be copyable, but `{element}` is not"),
                value.span(),
            );
        }
        complete = false;
    }
    if !complete {
        return TypeResult::Poisoned;
    }
    let fill = if is_zero(value, cx) {
        RepeatFill::Zero
    } else if let Some(name) = cx.array_literal_values.declared_name(literal) {
        RepeatFill::Declared(name.to_owned())
    } else {
        cx.report(
            "a repeated array element other than zero is unsupported here".into(),
            value.span(),
        );
        return TypeResult::Poisoned;
    };

    let ty = ResolvedType::Array {
        element: Box::new(element.clone()),
        length: expected_length,
    };
    cx.array_literal_values.record_repeat(
        literal,
        RepeatPlan {
            ty: ty.clone(),
            fill,
        },
    );
    cx.evaluation.aggregates.push((
        literal,
        AggregateCandidate {
            ty: ty.clone(),
            members: vec![TypedOperand {
                span: value.span(),
                ty: element.clone(),
            }],
        },
    ));
    TypeResult::Known(ty)
}

/// C が初期化子を省いた要素に入れる値と、書かれた値が同じか。
fn is_zero(value: &Expression, cx: &TypingContext<'_>) -> bool {
    match value {
        Expression::IntegerLiteral { magnitude, .. } => magnitude.value() == 0,
        Expression::FloatLiteral { value, .. } => value.to_bits() == 0,
        Expression::Boolean { value, .. } => !value,
        Expression::ArrayLiteral { .. } => cx
            .array_literal_values
            .repeat_at(value.span())
            .is_some_and(|plan| plan.fill == RepeatFill::Zero),
        _ => false,
    }
}
