use super::{resolve_expected_enum, written_name};
use crate::ast::{Expression, Identifier};
use crate::semantic::typing::{Expectation, TypingContext};
use crate::semantic::{ResolvedGlobals, TypeDeclarationInfo};
use crate::types::{EnumId, ResolvedType, TypeSyntax};

/// 型引数を省略した、型引数付き列挙型の構築子なら、その宣言を返します。
///
/// 名前の解決と公開の検査は、型の具体化を集める段階で済ませてあります。
pub(super) fn omitted_enum<'g>(
    type_name: &TypeSyntax,
    globals: &'g ResolvedGlobals,
) -> Option<&'g TypeDeclarationInfo> {
    let id = globals.source_types.omitted_enums.get(&type_name.span())?;
    globals
        .type_declarations
        .iter()
        .find(|declaration| declaration.id == *id)
}

pub(in crate::semantic) fn is_omitted(expression: &Expression, globals: &ResolvedGlobals) -> bool {
    matches!(expression, Expression::Constructor { type_name, .. }
        if omitted_enum(type_name, globals).is_some())
}

/// 省略した構築子が、`ty` とは別の宣言を指すか。
pub(in crate::semantic) fn names_another_enum(
    expression: &Expression,
    ty: &ResolvedType,
    globals: &ResolvedGlobals,
) -> bool {
    let Expression::Constructor { type_name, .. } = expression else {
        return false;
    };
    omitted_enum(type_name, globals).is_some_and(|declaration| {
        !matches!(ty, ResolvedType::Enum(id)
            if globals.enum_origins[id.0].declaration == declaration.id)
    })
}

/// 省略した構築子の列挙型を、期待型から決めます。
///
/// 決まらない場合は、`Expectation::Failed` のように原因が別に診断されるときを除いて、理由を示します。
pub(super) fn resolve_omitted(
    declaration: &TypeDeclarationInfo,
    type_name: &TypeSyntax,
    variant: &Identifier,
    supplied: usize,
    expectation: Expectation<'_>,
    cx: &mut TypingContext<'_>,
) -> Option<EnumId> {
    match expectation {
        Expectation::Value(ty) if !ty.contains_unknown() => {
            if let ResolvedType::Enum(id) = ty {
                return resolve_expected_enum(type_name, declaration.id, *id, cx);
            }
            let expected = cx.show(ty);
            let found = written_name(type_name);
            cx.report(
                format!("expected `{expected}`, found enum `{found}`"),
                type_name.span(),
            );
        }
        Expectation::Value(_) | Expectation::Failed | Expectation::Undetermined => {
            check_variant(declaration, variant, supplied, cx);
        }
        Expectation::AnyValue | Expectation::Statement => {
            if check_variant(declaration, variant, supplied, cx) {
                report_undetermined(declaration, type_name, variant, cx);
            }
        }
    }
    None
}

/// 省略した構築子の、型引数によらない誤りだけを調べます。
pub(in crate::semantic) fn check_omitted_variant(
    type_name: &TypeSyntax,
    variant: &Identifier,
    supplied: usize,
    cx: &mut TypingContext<'_>,
) {
    if let Some(declaration) = omitted_enum(type_name, cx.globals) {
        check_variant(declaration, variant, supplied, cx);
    }
}

fn check_variant(
    declaration: &TypeDeclarationInfo,
    variant: &Identifier,
    supplied: usize,
    cx: &mut TypingContext<'_>,
) -> bool {
    let Some((_, expected)) = declaration
        .variants
        .iter()
        .find(|(name, _)| *name == variant.value)
    else {
        super::report_unknown_variant(&declaration.name, variant, cx);
        return false;
    };
    if *expected != supplied {
        super::report_payload_count(&declaration.name, variant, *expected, supplied, cx);
        return false;
    }
    true
}

fn report_undetermined(
    declaration: &TypeDeclarationInfo,
    type_name: &TypeSyntax,
    variant: &Identifier,
    cx: &mut TypingContext<'_>,
) {
    let name = written_name(type_name);
    let noun = if declaration.type_parameters == 1 {
        "argument"
    } else {
        "arguments"
    };
    cx.report(
        format!(
            "cannot determine the type {noun} of `{name}`; add a type annotation or write `{name}::<...>::{}`",
            variant.value
        ),
        type_name.span(),
    );
}
