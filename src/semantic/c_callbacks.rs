use super::{
    Diagnostic, FunctionAbi, FunctionOwner, ParameterPassing, ParameterType, Program, ResolvedType,
    TypePosition, TypeSyntax, parameter_type_syntax,
};

pub(super) fn definition_ids(
    signatures: &[super::RawSignature],
) -> std::collections::HashSet<crate::types::FunctionId> {
    signatures
        .iter()
        .enumerate()
        .filter_map(|(index, signature)| {
            (signature.abi_kind == Some(FunctionAbi::Callback)
                && signature.type_parameters.is_empty()
                && !signature.is_type_function)
                .then_some(crate::types::FunctionId(index))
        })
        .collect()
}

pub(super) fn state_type_syntax<'a>(
    syntax: &'a TypeSyntax,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<(&'a TypeSyntax, TypePosition, ParameterPassing)> {
    if !matches!(syntax, TypeSyntax::Reference { .. }) {
        diagnostics.push(Diagnostic::new(
            "callback state must be a mutable object reference (`&mut T`), not a shared reference or slice",
            syntax.span(),
        ));
        return None;
    }
    parameter_type_syntax(syntax, Some(FunctionAbi::Callback), diagnostics)
}

pub(super) fn check_bindings(
    signature: &super::RawSignature,
    parameters: &[ParameterType],
    diagnostics: &mut Vec<Diagnostic>,
) {
    if signature.abi_kind != Some(FunctionAbi::External) {
        return;
    }
    let mut bound = vec![false; parameters.len()];
    for (index, attribute) in signature.callback_data.iter().enumerate() {
        let Some(attribute) = attribute else { continue };
        let name = &attribute.target.value;
        let target = signature.params.iter().position(|(pattern, _)| {
            pattern
                .binding_name()
                .is_some_and(|binding| binding.value == *name)
        });
        let Some(target) = target.filter(|&target| {
            target != index && matches!(signature.params[target].1, TypeSyntax::Function { .. })
        }) else {
            diagnostics.push(Diagnostic::new(
                format!("`#[callback_data({name})]` must name a callback parameter of the same declaration"),
                attribute.target.token.span,
            ));
            continue;
        };
        if std::mem::replace(&mut bound[target], true) {
            diagnostics.push(Diagnostic::new(
                format!("callback parameter `{name}` already has a state parameter"),
                attribute.span,
            ));
            continue;
        }
        let syntax = &signature.params[index].1;
        if has_type_error(&signature.params[target].1, diagnostics)
            || parameters[target].ty.contains_unknown()
        {
            continue;
        }
        let ResolvedType::CCallback {
            parameters: callback,
            ..
        } = &parameters[target].ty
        else {
            continue;
        };
        let Some(state) = callback
            .iter()
            .find(|p| p.passing != ParameterPassing::Value)
        else {
            diagnostics.push(Diagnostic::new(
                format!("callback parameter `{name}` does not accept state"),
                attribute.span,
            ));
            continue;
        };
        if has_type_error(syntax, diagnostics) || parameters[index].ty.contains_unknown() {
            continue;
        }
        if &parameters[index] != state {
            diagnostics.push(Diagnostic::new(
                format!("state parameter type must match the mutable state of callback `{name}`"),
                syntax.span(),
            ));
        }
    }
    for (index, parameter) in parameters.iter().enumerate() {
        if bound[index]
            || has_type_error(&signature.params[index].1, diagnostics)
            || parameter.ty.contains_unknown()
        {
            continue;
        }
        if let ResolvedType::CCallback { parameters, .. } = &parameter.ty
            && parameters
                .iter()
                .any(|p| p.passing != ParameterPassing::Value)
        {
            let (pattern, _) = &signature.params[index];
            let name = &pattern
                .binding_name()
                .expect("external C parameters have names")
                .value;
            diagnostics.push(Diagnostic::new(
                format!("callback parameter `{name}` needs a state parameter marked `#[callback_data({name})]`"),
                super::Span::new(pattern.span().start, signature.params[index].1.span().end),
            ));
        }
    }
}

fn has_type_error(syntax: &TypeSyntax, diagnostics: &[Diagnostic]) -> bool {
    let span = syntax.span();
    diagnostics
        .iter()
        .any(|diagnostic| diagnostic.span.start >= span.start && diagnostic.span.end <= span.end)
}

pub(super) fn resolve_type(
    syntax: &TypeSyntax,
    mut resolve: impl FnMut(&TypeSyntax, TypePosition, &mut Vec<Diagnostic>) -> ResolvedType,
    diagnostics: &mut Vec<Diagnostic>,
) -> ResolvedType {
    let TypeSyntax::Function {
        parameters,
        return_type,
        ..
    } = syntax
    else {
        unreachable!("only an external C function parameter creates a callback type")
    };
    let mut state_seen = false;
    let parameters = parameters
        .iter()
        .map(|syntax| {
            let Some((inner, position, passing)) =
                parameter_type_syntax(syntax, Some(FunctionAbi::Callback), diagnostics)
            else {
                return ParameterType {
                    ty: ResolvedType::Unknown,
                    passing: ParameterPassing::Value,
                };
            };
            if passing != ParameterPassing::Value {
                if state_seen {
                    diagnostics.push(Diagnostic::new(
                        "callback functions can have at most one mutable state reference",
                        syntax.span(),
                    ));
                }
                state_seen = true;
            }
            ParameterType {
                ty: resolve(inner, position, diagnostics),
                passing,
            }
        })
        .collect();
    ResolvedType::CCallback {
        parameters,
        return_type: Box::new(resolve(
            return_type,
            TypePosition::BoundaryReturn,
            diagnostics,
        )),
    }
}

pub(super) fn check_type(
    syntax: &TypeSyntax,
    ty: &ResolvedType,
    mut check: impl FnMut(&TypeSyntax, &ResolvedType, bool, ParameterPassing, &mut Vec<Diagnostic>),
    diagnostics: &mut Vec<Diagnostic>,
) {
    let (
        TypeSyntax::Function {
            parameters: syntax_params,
            return_type: syntax_return,
            ..
        },
        ResolvedType::CCallback {
            parameters,
            return_type,
        },
    ) = (syntax, ty)
    else {
        return;
    };
    for (syntax, parameter) in syntax_params.iter().zip(parameters) {
        check(syntax, &parameter.ty, false, parameter.passing, diagnostics);
    }
    check(
        syntax_return,
        return_type,
        true,
        ParameterPassing::Value,
        diagnostics,
    );
}

pub(super) fn check_definitions(program: &Program, diagnostics: &mut Vec<Diagnostic>) {
    for function in &program.functions {
        let Some(attribute) = function.callback else {
            continue;
        };
        if !function.type_parameters.is_empty() || function.owner != FunctionOwner::TopLevel {
            diagnostics.push(Diagnostic::new(
                "`#[callback]` requires a non-generic named top-level function definition",
                attribute,
            ));
        }
        let mut state_seen = false;
        for parameter in &function.params {
            if !matches!(
                parameter.param_type,
                TypeSyntax::Reference {
                    mut_span: Some(_),
                    ..
                }
            ) {
                continue;
            }
            if state_seen {
                diagnostics.push(Diagnostic::new(
                    "callback functions can have at most one mutable state reference",
                    parameter.param_type.span(),
                ));
            }
            state_seen = true;
        }
    }
}
