use super::functions::{FunctionSizeLimits, GenericCallTarget};
use super::instances::TypeOwner;
use super::instances::{Builder, SignatureUse, SubstitutedSignature};
use super::*;
use crate::semantic::evaluation::{BodyNode, walk_body};

pub(in crate::semantic) fn requires_instantiation(program: &Program) -> bool {
    if program.structs.iter().any(|s| {
        !s.type_parameters.is_empty() || s.fields.iter().any(|f| has_arguments(&f.field_type))
    }) || program.enums.iter().any(|e| {
        !e.type_parameters.is_empty()
            || e.variants
                .iter()
                .flat_map(|v| &v.payload)
                .any(has_arguments)
    }) || program
        .traits
        .iter()
        .flat_map(|t| &t.signatures)
        .any(|signature| {
            signature
                .params
                .iter()
                .any(|p| has_arguments(&p.param_type))
                || signature.return_type.as_ref().is_some_and(has_arguments)
        })
        || program.impls.iter().any(|i| has_arguments(&i.self_type))
    {
        return true;
    }
    for (parameters, result) in program
        .functions
        .iter()
        .map(|f| (&f.params, &f.return_type))
        .chain(
            program
                .extern_functions
                .iter()
                .map(|f| (&f.params, &f.return_type)),
        )
    {
        if parameters.iter().any(|p| has_arguments(&p.param_type))
            || result.as_ref().is_some_and(has_arguments)
        {
            return true;
        }
    }
    program.functions.iter().any(|function| {
        let mut found = false;
        walk_body(&function.body, &mut |node| {
            found |= match node {
                BodyNode::Statement(
                    Statement::Let {
                        value_type: Some(syntax),
                        ..
                    }
                    | Statement::PatternLet {
                        value_type: Some(syntax),
                        ..
                    }
                    | Statement::LetElse {
                        value_type: Some(syntax),
                        ..
                    },
                )
                | BodyNode::Expression(Expression::Constructor {
                    type_name: syntax, ..
                })
                | BodyNode::Expression(Expression::Cast { target: syntax, .. }) => {
                    has_arguments(syntax)
                }
                BodyNode::Expression(Expression::StructLiteral { type_arguments, .. }) => {
                    !type_arguments.is_empty()
                }
                BodyNode::Expression(Expression::TraitFunction { type_arguments, .. }) => {
                    type_arguments.iter().any(has_arguments)
                }
                _ => false,
            };
        });
        found
    })
}

fn has_arguments(syntax: &TypeSyntax) -> bool {
    match syntax {
        TypeSyntax::Function {
            parameters,
            return_type,
            ..
        } => parameters.iter().any(has_arguments) || has_arguments(return_type),
        TypeSyntax::Tuple { elements, .. } => elements.iter().any(has_arguments),
        TypeSyntax::Named { arguments, .. } => !arguments.is_empty(),
        TypeSyntax::Array { element, .. } | TypeSyntax::Slice { element, .. } => {
            has_arguments(element)
        }
        TypeSyntax::Reference { referent, .. } => has_arguments(referent),
    }
}

pub(super) fn collect(
    program: &Program,
    builder: &mut Builder<'_, '_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for definition in &program.traits {
        let scope = FunctionTypeScope {
            module: definition.module,
            declaration: FunctionId(0),
            parameters: &[],
            concrete: None,
        };
        for signature in &definition.signatures {
            let parameters = signature
                .params
                .iter()
                .map(|p| (&p.param_type, TypePosition::Parameter));
            let result = signature
                .return_type
                .iter()
                .map(|syntax| (syntax, TypePosition::ReturnType));
            for (syntax, position) in parameters.chain(result) {
                if let traits::SignatureType::Concrete(inner, position, _) =
                    traits::signature_type(syntax, position)
                {
                    builder.scoped_type(inner, position, &scope, diagnostics);
                }
            }
        }
    }
    for definition in &program.impls {
        if !builder.ignores_type(definition.self_type.span())
            && traits::impl_type_has_supported_shape(&definition.self_type)
        {
            let scope = FunctionTypeScope {
                module: definition.module,
                declaration: FunctionId(0),
                parameters: &[],
                concrete: None,
            };
            builder.scoped_type(
                &definition.self_type,
                TypePosition::ReturnType,
                &scope,
                diagnostics,
            );
        }
    }
    for (index, function) in program.functions.iter().enumerate() {
        if builder.output.source_uses.concrete_check && !function.type_parameters.is_empty() {
            continue;
        }
        let scope = FunctionTypeScope {
            module: function.module,
            declaration: FunctionId(index),
            parameters: &function.type_parameters,
            concrete: None,
        };
        // RawSignature::abi_kind と同じく、ジェネリック関数は公開してもABIを持たない
        let abi =
            FunctionAbi::of_definition(function).filter(|_| function.type_parameters.is_empty());
        signature(
            &function.params,
            function.return_type.as_ref(),
            abi,
            &scope,
            builder,
            diagnostics,
        );
        collect_body(function, &scope, builder, diagnostics);
    }
    for function in &program.extern_functions {
        let scope = FunctionTypeScope {
            module: function.module,
            declaration: FunctionId(0),
            parameters: &[],
            concrete: None,
        };
        signature(
            &function.params,
            function.return_type.as_ref(),
            Some(FunctionAbi::External),
            &scope,
            builder,
            diagnostics,
        );
    }
}

pub(super) fn collect_body(
    function: &crate::ast::FunctionDef,
    scope: &FunctionTypeScope<'_>,
    builder: &mut Builder<'_, '_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    collect_block(&function.body, scope, builder, diagnostics);
}

fn collect_block(
    body: &crate::ast::BlockStatement,
    scope: &FunctionTypeScope<'_>,
    builder: &mut Builder<'_, '_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    walk_body(body, &mut |node| match node {
        BodyNode::Statement(
            Statement::Let {
                value_type: Some(syntax),
                ..
            }
            | Statement::PatternLet {
                value_type: Some(syntax),
                ..
            }
            | Statement::LetElse {
                value_type: Some(syntax),
                ..
            },
        ) => builder.scoped_type(syntax, TypePosition::LetAnnotation, scope, diagnostics),
        BodyNode::Expression(Expression::Constructor { type_name, .. }) => {
            let opaque = match type_name {
                TypeSyntax::Named {
                    name,
                    module,
                    arguments,
                    span,
                } => builder.reject_opaque_constructor(
                    &NamedTypeUse {
                        name,
                        module: module.as_deref(),
                        arguments,
                        span: *span,
                    },
                    scope,
                    diagnostics,
                ),
                _ => false,
            };
            if opaque {
                builder
                    .output
                    .source_uses
                    .record(type_name.span(), ResolvedType::Unknown);
            } else {
                builder.scoped_type(type_name, TypePosition::ConstructorPath, scope, diagnostics);
            }
        }
        BodyNode::Expression(Expression::TraitFunction { type_arguments, .. }) => {
            for syntax in type_arguments {
                builder.scoped_type(syntax, TypePosition::TypeArgument, scope, diagnostics);
            }
        }
        BodyNode::Expression(
            expression @ Expression::StructLiteral {
                name,
                module,
                type_arguments,
                ..
            },
        ) => {
            let start = module.as_ref().unwrap_or(name).token.span.start;
            builder.source_struct(
                NamedTypeUse {
                    name: &name.value,
                    module: module.as_ref().map(|m| m.value.as_str()),
                    arguments: type_arguments,
                    span: Span::new(start, name.token.span.end),
                },
                expression.span(),
                scope,
                diagnostics,
            );
        }
        BodyNode::Expression(Expression::FunctionLiteral {
            params,
            return_type,
            body,
            ..
        }) => {
            for parameter in params {
                builder.scoped_type(
                    &parameter.param_type,
                    TypePosition::ClosureParameter,
                    scope,
                    diagnostics,
                );
            }
            builder.scoped_type(return_type, TypePosition::ClosureReturn, scope, diagnostics);
            collect_block(body, scope, builder, diagnostics);
        }
        BodyNode::Expression(Expression::Cast { target, .. }) => {
            builder.scoped_type(target, TypePosition::ConversionTarget, scope, diagnostics)
        }
        _ => {}
    });
}

fn signature(
    parameters: &[Parameter],
    result: Option<&TypeSyntax>,
    abi: Option<FunctionAbi>,
    scope: &FunctionTypeScope<'_>,
    builder: &mut Builder<'_, '_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for parameter in parameters {
        if abi == Some(FunctionAbi::External) && parameter.length_of.is_some() {
            continue;
        }
        if parameter.callback_data.is_some() {
            if let Some((syntax, position, _)) =
                c_callbacks::state_type_syntax(&parameter.param_type, &mut Vec::new())
            {
                builder.scoped_type(syntax, position, scope, diagnostics);
            }
            continue;
        }
        if abi == Some(FunctionAbi::External)
            && let TypeSyntax::Function {
                parameters,
                return_type,
                ..
            } = &parameter.param_type
        {
            for syntax in parameters {
                if let Some((inner, position, _)) =
                    parameter_type_syntax(syntax, Some(FunctionAbi::Callback), &mut Vec::new())
                {
                    builder.scoped_type(inner, position, scope, diagnostics);
                }
            }
            builder.scoped_type(
                return_type,
                TypePosition::BoundaryReturn,
                scope,
                diagnostics,
            );
            continue;
        }
        let parameter_abi = abi.filter(|kind| *kind == FunctionAbi::Callback);
        if let Some((syntax, position, _)) =
            parameter_type_syntax(&parameter.param_type, parameter_abi, &mut Vec::new())
        {
            let position = match position {
                TypePosition::Parameter => signature_type_position(abi, SignatureSlot::Parameter),
                TypePosition::ReferenceTarget => {
                    signature_type_position(abi, SignatureSlot::ReferenceTarget)
                }
                other => other,
            };
            builder.scoped_type(syntax, position, scope, diagnostics);
        }
    }
    if let Some(result) = result {
        builder.scoped_type(
            result,
            signature_type_position(abi, SignatureSlot::Return),
            scope,
            diagnostics,
        );
    }
}
pub(super) fn collect_calls(
    program: &Program,
    raw: &RawFunctions,
    targets: &HashMap<Span, GenericCallTarget>,
    builder: &mut Builder<'_, '_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for (index, function) in program.functions.iter().enumerate() {
        let scope = FunctionTypeScope {
            module: function.module,
            declaration: FunctionId(index),
            parameters: &function.type_parameters,
            concrete: None,
        };
        let deferred = collect_body_calls(function, &scope, raw, targets, builder, diagnostics);
        debug_assert!(deferred.is_empty());
    }
}

pub(super) struct CollectedCall<'a> {
    target: &'a GenericCallTarget,
    site: Span,
    syntax: &'a crate::ast::CallTypeArguments,
    type_arguments: Vec<ResolvedType>,
}

pub(super) fn collect_body_calls<'a>(
    function: &'a crate::ast::FunctionDef,
    scope: &FunctionTypeScope<'_>,
    raw: &RawFunctions,
    targets: &'a HashMap<Span, GenericCallTarget>,
    builder: &mut Builder<'_, '_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<CollectedCall<'a>> {
    let mut deferred = Vec::new();
    collect_block_calls(
        &function.body,
        scope,
        raw,
        targets,
        builder,
        &mut deferred,
        diagnostics,
    );
    deferred
}

fn collect_block_calls<'a>(
    body: &'a crate::ast::BlockStatement,
    scope: &FunctionTypeScope<'_>,
    raw: &RawFunctions,
    targets: &'a HashMap<Span, GenericCallTarget>,
    builder: &mut Builder<'_, '_>,
    deferred: &mut Vec<CollectedCall<'a>>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for expression in body_expressions(body) {
        if let Expression::FunctionLiteral { body, .. } = expression {
            collect_block_calls(body, scope, raw, targets, builder, deferred, diagnostics);
        }
        let site = expression.span();
        if let Expression::Call {
            type_arguments: Some(syntax),
            ..
        } = expression
            && let Some(target) = targets.get(&site)
            && builder.output.source_uses.call_at(site).is_none()
        {
            let substituted = scope.arguments();
            let type_arguments = syntax
                .arguments
                .iter()
                .map(|argument| {
                    builder.resolve_source(
                        argument,
                        TypePosition::TypeArgument,
                        scope,
                        &substituted,
                        diagnostics,
                    )
                })
                .collect();
            let call = CollectedCall {
                target,
                site,
                syntax,
                type_arguments,
            };
            if builder.bound_globals.as_ref().is_some_and(|globals| {
                globals.checks_builtin_call_bounds(Some(scope.declaration), target.function)
            }) {
                deferred.push(call);
            } else {
                prepare_call(builder, scope, raw, call, None, diagnostics);
            }
        }
    }
}

pub(super) fn prepare_call(
    builder: &mut Builder<'_, '_>,
    caller: &FunctionTypeScope<'_>,
    raw: &RawFunctions,
    collected: CollectedCall<'_>,
    snapshot: Option<(&GlobalInputs, &FunctionSizeLimits)>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let CollectedCall {
        target:
            GenericCallTarget {
                function: target,
                deferred_after_error,
            },
        site,
        syntax,
        type_arguments,
    } = collected;
    let target = *target;
    let argument_states: Option<Vec<_>> = snapshot.map(|(inputs, sizes)| {
        type_arguments
            .iter()
            .map(|ty| sizes.argument_state(ty, &inputs.globals, &inputs.moves))
            .collect()
    });
    let missing = match snapshot.zip(argument_states.as_deref()) {
        Some(((inputs, _), states)) => missing_valid_bound(
            inputs,
            target,
            &type_arguments,
            states,
            deferred_after_error.as_deref(),
        ),
        None => missing_impl(builder, target, &type_arguments),
    };
    let bound_failed = missing.is_some_and(|message| {
        diagnostics.push(Diagnostic::new(message, site));
        true
    });
    let unready_arguments = argument_states.as_ref().is_some_and(|states| {
        states
            .iter()
            .any(|state| *state != TypeArgumentState::Valid)
    });
    let declaration_rejected = deferred_after_error.is_some();
    let signature = if declaration_rejected || bound_failed || unready_arguments {
        FunctionSignature {
            params: Vec::new(),
            return_type: ResolvedType::Unknown,
        }
    } else {
        prepare_signature(
            builder,
            caller,
            &raw.raw_signatures[target.0],
            target,
            &type_arguments,
            syntax.span,
            diagnostics,
        )
    };
    builder.output.source_uses.active_calls_mut().insert(
        site,
        GenericCall {
            target,
            instance: None,
            explicit_span: syntax.span,
            type_arguments,
            bound_failed,
            declaration_rejected,
            argument_states,
            signature,
        },
    );
}

fn prepare_signature(
    builder: &mut Builder<'_, '_>,
    caller: &FunctionTypeScope<'_>,
    raw: &RawSignature,
    target: FunctionId,
    type_arguments: &[ResolvedType],
    explicit_span: Span,
    diagnostics: &mut Vec<Diagnostic>,
) -> FunctionSignature {
    let key = (builder.output.source_uses.concrete_check
        && !type_arguments.iter().any(ResolvedType::contains_unknown))
    .then(|| super::functions::InstanceKey {
        declaration: target,
        arguments: type_arguments.to_vec(),
    });
    let check_signature_at_call = !caller.parameters.is_empty();
    let substituted = match key
        .as_ref()
        .and_then(|key| builder.function_signatures.get(key))
    {
        Some(substituted) => substituted.clone(),
        None => {
            let previous = builder.output.provenance.active.clone();
            if let Some(key) = &key {
                builder.output.provenance.active = Some(TypeOwner::Signature(key.clone()));
            } else if !builder.output.source_uses.concrete_check {
                builder.output.provenance.active = Some(if check_signature_at_call {
                    TypeOwner::Call(explicit_span)
                } else {
                    TypeOwner::DeferredSignature
                });
            }
            let substituted = substituted_signature(
                builder,
                target,
                raw,
                type_arguments,
                explicit_span,
                diagnostics,
            );
            if !builder.output.source_uses.concrete_check && check_signature_at_call {
                builder.output.provenance.active =
                    Some(TypeOwner::CallSignatureAggregate(explicit_span));
            }
            for (site, ty) in &substituted.aggregates {
                builder.record_aggregate_use(*site, ty.clone());
            }
            builder.output.provenance.active = previous;
            if let Some(key) = key {
                builder.function_signatures.insert(key, substituted.clone());
            }
            substituted
        }
    };
    substituted.signature
}

fn missing_valid_bound(
    inputs: &GlobalInputs,
    target: FunctionId,
    arguments: &[ResolvedType],
    states: &[TypeArgumentState],
    deferred_after_error: Option<&[bool]>,
) -> Option<String> {
    let globals = &inputs.globals;
    let (ty, bound) =
        globals.first_missing_bound(target, arguments, Some(&inputs.moves), |index, _| {
            states[index] == TypeArgumentState::Valid
                && deferred_after_error.is_none_or(|deferred| deferred[index])
        })?;
    Some(globals.concrete_bound_failure(&typing::display_type_in(ty, globals, false), bound))
}

fn missing_impl(
    builder: &Builder<'_, '_>,
    target: FunctionId,
    type_arguments: &[ResolvedType],
) -> Option<String> {
    let globals = builder.bound_globals.as_ref()?;
    let (ty, missing) = globals.first_missing_bound(target, type_arguments, None, |_, _| true)?;
    let ty = typing::display_type_with(ty, globals, false, &|id| builder.named_type_parts(id));
    Some(globals.concrete_bound_failure(&ty, missing))
}

fn substituted_signature(
    builder: &mut Builder<'_, '_>,
    target: FunctionId,
    raw: &RawSignature,
    type_arguments: &[ResolvedType],
    site: Span,
    diagnostics: &mut Vec<Diagnostic>,
) -> SubstitutedSignature {
    let scope = FunctionTypeScope {
        module: raw.module,
        declaration: target,
        parameters: &raw.type_parameters,
        concrete: None,
    };
    let mut use_site = SignatureUse {
        site,
        aggregates: Vec::new(),
    };
    let mut resolve = |syntax: &TypeSyntax, position| {
        builder.substituted_type(
            syntax,
            position,
            &scope,
            type_arguments,
            &mut use_site,
            diagnostics,
        )
    };
    let params = raw
        .params
        .iter()
        .map(|(_, syntax)| {
            let Some((syntax, position, passing)) =
                parameter_type_syntax(syntax, raw.abi_kind, &mut Vec::new())
            else {
                return ParameterType {
                    ty: ResolvedType::Unknown,
                    passing: ParameterPassing::Value,
                };
            };
            let parameter = ParameterType {
                ty: resolve(syntax, position),
                passing,
            };
            parameter.assert_slice_passing();
            parameter
        })
        .collect();
    let return_type = raw
        .return_type
        .as_ref()
        .map_or(ResolvedType::Unit, |syntax| {
            resolve(
                syntax,
                signature_type_position(raw.abi_kind, SignatureSlot::Return),
            )
        });
    SubstitutedSignature {
        signature: FunctionSignature {
            params,
            return_type,
        },
        aggregates: use_site.aggregates,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concrete_slice_elements_survive_generic_signature_substitution() {
        let mut parser = crate::parser::Parser::new(crate::lexer::Lexer::new(
            "struct Box<T> { value: T } fn f<U>(xs: &[Box<i32>], u: U) {}".into(),
        ));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let mut diagnostics = Vec::new();
        let declarations = super::super::collect(&program, &mut diagnostics);
        let raw = collect_function_declarations(&program, &declarations, &mut diagnostics);
        let mut builder = Builder::new(&program, &declarations, &mut diagnostics);
        collect(&program, &mut builder, &mut diagnostics);
        let parameter = &raw.raw_signatures[0].params[0].1;
        let TypeSyntax::Reference { referent, .. } = parameter else {
            panic!("{parameter:?}")
        };
        let abstract_type = builder
            .output
            .source_uses
            .type_at(referent.span())
            .unwrap()
            .clone();
        let substituted = substituted_signature(
            &mut builder,
            FunctionId(0),
            &raw.raw_signatures[0],
            &[ResolvedType::Bool],
            Span::new(0, 0),
            &mut diagnostics,
        );
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(
            substituted.signature.params[0],
            ParameterType {
                ty: abstract_type,
                passing: ParameterPassing::Reference(ReferenceAccess::Shared)
            }
        );
        assert!(matches!(
            substituted.signature.params[0].ty,
            ResolvedType::Slice { .. }
        ));
        assert_eq!(substituted.signature.params[1].ty, ResolvedType::Bool);
        let concrete_arguments = [ResolvedType::Bool];
        let concrete_scope = FunctionTypeScope {
            module: ModuleId(0),
            declaration: FunctionId(0),
            parameters: &program.functions[0].type_parameters,
            concrete: Some(&concrete_arguments),
        };
        let concrete_type = builder.resolve_source(
            referent,
            TypePosition::SliceTarget(ReferenceAccess::Shared),
            &concrete_scope,
            &concrete_arguments,
            &mut diagnostics,
        );
        assert_eq!(concrete_type, substituted.signature.params[0].ty);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }
    #[test]
    fn symbolic_slice_binding_and_substitution_preserve_both_access_permissions() {
        let mut parser = crate::parser::Parser::new(crate::lexer::Lexer::new(
            "struct Box<T> { value:T } fn f<U>(a:&[Box<i32>], b:&[[str;2]], c:&[(i32,bool)], bad: U) {}".into(),
        ));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty());
        let mut diagnostics = Vec::new();
        let declarations = super::super::collect(&program, &mut diagnostics);
        let raw = collect_function_declarations(&program, &declarations, &mut diagnostics);
        let mut builder = Builder::new(&program, &declarations, &mut diagnostics);
        let scope = FunctionTypeScope {
            module: ModuleId(0),
            declaration: FunctionId(0),
            parameters: &program.functions[0].type_parameters,
            concrete: None,
        };
        for access in [ReferenceAccess::Shared, ReferenceAccess::Mutable] {
            for (_, parameter) in &raw.raw_signatures[0].params[..3] {
                let TypeSyntax::Reference { referent, .. } = parameter else {
                    panic!()
                };
                let symbolic = declarations
                    .bind(
                        referent,
                        ModuleId(0),
                        scope.parameters,
                        TypePosition::SliceTarget(access),
                        false,
                        &mut diagnostics,
                    )
                    .unwrap();
                assert!(
                    matches!(symbolic, SymbolicType::Slice { access: actual, .. } if actual == access)
                );
                let concrete = builder.resolve_source(
                    referent,
                    TypePosition::SliceTarget(access),
                    &scope,
                    &[ResolvedType::Bool],
                    &mut diagnostics,
                );
                let mut use_site = SignatureUse {
                    site: Span::new(0, 0),
                    aggregates: Vec::new(),
                };
                let substituted = builder.substituted_type(
                    referent,
                    TypePosition::SliceTarget(access),
                    &scope,
                    &[ResolvedType::Bool],
                    &mut use_site,
                    &mut diagnostics,
                );
                assert_eq!(substituted, concrete);
                assert!(
                    matches!(substituted, ResolvedType::Slice { access: actual, .. } if actual == access)
                );
                assert!(use_site.aggregates.iter().any(|(_, ty)| ty == &substituted));
            }
        }
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let mut parser =
            crate::parser::Parser::new(crate::lexer::Lexer::new("fn f<U>(bad: &[U]) {}".into()));
        let dependent = parser.parse_program();
        let TypeSyntax::Reference { referent, .. } = &dependent.functions[0].params[0].param_type
        else {
            panic!()
        };
        for access in [ReferenceAccess::Shared, ReferenceAccess::Mutable] {
            let mut errors = Vec::new();
            assert!(
                declarations
                    .bind(
                        referent,
                        ModuleId(0),
                        scope.parameters,
                        TypePosition::SliceTarget(access),
                        false,
                        &mut errors
                    )
                    .is_none()
            );
            assert_eq!(errors.len(), 1);
            assert_eq!(
                errors[0].message,
                "slice element types cannot depend on type parameters"
            );
        }
    }
}
