use super::super::typing::{TypeResult, TypingContext, TypingOwner};
use super::{
    ConstantUse,
    evaluate::ConstantValue,
    index::{ConstLookup, ConstTarget},
};
use crate::ast::{Expression, Identifier};
use crate::diagnostic::Span;

pub(in crate::semantic) fn type_name(
    module: Option<&Identifier>,
    name: &Identifier,
    cx: &mut TypingContext<'_>,
) -> Option<TypeResult> {
    let facts = &cx.globals.constants;
    match facts.index.lookup(
        cx.current_module,
        module.map(|m| m.value.as_str()),
        &name.value,
    ) {
        ConstLookup::Found(ConstTarget::Constant(id)) => {
            let ty = facts.index.constants[id.0]
                .ty
                .clone()
                .expect("constant has a declared scalar type");
            if let ConstantValue::Ready(value) = facts.values[id.0] {
                let site = module.map_or(name.token.span, |m| {
                    Span::new(m.token.span.start, name.token.span.end)
                });
                let TypingOwner::Body(body) = cx.owner else {
                    unreachable!()
                };
                cx.body_analyses
                    .get_mut(body)
                    .constants
                    .entry(site)
                    .or_insert(ConstantUse { id, value });
            }
            Some(TypeResult::Known(ty))
        }
        ConstLookup::Private => {
            cx.report(
                format!(
                    "name `{}` is not public in module `{}`",
                    name.value,
                    module.unwrap().value
                ),
                name.token.span,
            );
            Some(TypeResult::Poisoned)
        }
        ConstLookup::Rejected => Some(TypeResult::Poisoned),
        _ => None,
    }
}

pub(in crate::semantic) fn reject_place(
    expression: &Expression,
    operation: &str,
    cx: &mut TypingContext<'_>,
) -> bool {
    let (module, name) = match expression {
        Expression::Identifier(name) if cx.scopes.binding_kind(&name.value).is_none() => {
            (None, name)
        }
        Expression::QualifiedName { module, name } => (Some(module), name),
        _ => return false,
    };
    if !matches!(
        cx.globals.constants.index.lookup(
            cx.current_module,
            module.map(|m| m.value.as_str()),
            &name.value
        ),
        ConstLookup::Found(ConstTarget::Constant(_))
    ) {
        return false;
    }
    cx.report(
        format!("cannot {operation} constant `{}`", name.value),
        expression.span(),
    );
    true
}
