use super::typing::TypingOwner;
use super::*;
use crate::ast::TextSource;

pub(super) fn analyze(
    statement: &Statement,
    scopes: &mut ScopeStack,
    globals: &ResolvedGlobals,
    names: &ModuleScopeNames<'_>,
    return_type: &ResolvedType,
    out: &mut BodyOutputs<'_>,
) {
    let Statement::BorrowText {
        name,
        source,
        success,
        failure_name,
        failure,
        ..
    } = statement
    else {
        unreachable!()
    };
    match source {
        TextSource::Substring { place, start, end } => {
            let mut cx = context(scopes, globals, names, out);
            let ty = typing::text_operand(place, &mut cx);
            let owned = ty.as_ref().is_some_and(|ty| cx.globals.is_owned_string(ty));
            if let Some(ty) = ty {
                if owned {
                    if cx.references.place_path(place).is_none() {
                        cx.report(
                            "bind the `string.String` to a variable before borrowing a substring"
                                .into(),
                            place.span(),
                        );
                    } else if let TypingOwner::Body(body) = cx.owner {
                        let plan = crate::types::StringSubstring {
                            base: place.span(),
                            start: start.span(),
                            end: end.span(),
                        };
                        let plans = &mut cx.body_analyses.get_mut(body).string_substrings;
                        if let Some((_, recorded)) =
                            plans.iter().find(|(site, _)| *site == name.token.span)
                        {
                            assert_eq!(
                                *recorded, plan,
                                "internal error: inconsistent owned string substring"
                            );
                        } else {
                            plans.push((name.token.span, plan));
                        }
                    }
                } else if !matches!(ty, ResolvedType::Str | ResolvedType::StrView) {
                    cx.report(
                        format!("expected `str` or `strview`, found `{}`", cx.show(&ty)),
                        place.span(),
                    );
                } else if cx.references.place_path(place).is_none()
                    || (ty == ResolvedType::StrView
                        && !matches!(place.as_ref(), Expression::Identifier(_)))
                {
                    cx.report(
                        "bind the `str` to a variable before borrowing a substring".into(),
                        place.span(),
                    );
                }
            }
            let i64_type = ResolvedType::Int {
                width: IntWidth::W64,
                signed: true,
            };
            for endpoint in [start, end] {
                if let Some(actual) = typing::operand_type(endpoint, Some(&i64_type), &mut cx) {
                    if actual != i64_type {
                        cx.report(
                            format!("expected `i64`, found `{}`", cx.show(&actual)),
                            endpoint.span(),
                        );
                    } else if owned && let TypingOwner::Body(body) = cx.owner {
                        cx.body_analyses
                            .get_mut(body)
                            .expression_types
                            .push((endpoint.span(), actual));
                    }
                }
            }
        }
        TextSource::Utf8 { argument } => {
            let expected = ParameterType {
                ty: ResolvedType::Slice {
                    element: Box::new(ResolvedType::Int {
                        width: IntWidth::W8,
                        signed: false,
                    }),
                    access: ReferenceAccess::Shared,
                },
                passing: ParameterPassing::Reference(ReferenceAccess::Shared),
            };
            let mut cx = context(scopes, globals, names, out);
            if let Some(actual) = typing::type_argument(argument, Some(&expected), false, &mut cx)
                && actual != expected.ty
            {
                cx.report(
                    format!("expected `&[u8]`, found `{}`", cx.show(&actual)),
                    argument.span(),
                );
            }
        }
    }
    analyze_branch(
        success,
        Some((name, ResolvedType::StrView)),
        scopes,
        globals,
        names,
        return_type,
        out,
    );
    let failure_binding = failure_name.as_ref().map(|name| {
        let ty = crate::ast::Import::resolve(&globals.imports, names.module, "std")
            .and_then(|module| {
                globals
                    .enum_names
                    .iter()
                    .find(|((m, n), _)| *m == module && n == "SubstrError")
                    .map(|(_, id)| ResolvedType::Enum(*id))
            })
            .unwrap_or(ResolvedType::Unknown);
        (name, ty)
    });
    analyze_branch(
        failure,
        failure_binding,
        scopes,
        globals,
        names,
        return_type,
        out,
    );
}

fn analyze_branch(
    block: &BlockStatement,
    binding: Option<(&Identifier, ResolvedType)>,
    scopes: &mut ScopeStack,
    globals: &ResolvedGlobals,
    names: &ModuleScopeNames<'_>,
    return_type: &ResolvedType,
    out: &mut BodyOutputs<'_>,
) {
    scopes.enter_scope();
    out.defer_names.frames.push(HashMap::new());
    if let Some((name, ty)) = binding {
        let id = declare_local_binding(name, Mutability::Immutable, scopes, names, out);
        finish_local_binding(name, id, ty, scopes, out);
    }
    analyze_statements(&block.statements, scopes, globals, names, return_type, out);
    out.defer_names.frames.pop();
    scopes.leave_scope();
}
