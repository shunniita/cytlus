use super::*;
use crate::types::{BindingIdentity, BodyId, CallTarget, ClosureCapture};
use typing::{TypeResult, TypingContext};

#[derive(Debug, Clone, PartialEq)]
pub(super) struct LiteralTyping {
    pub declarations: DeclarationTypes,
    pub references: references::ReferenceTable,
    pub results: Box<AnalyzedBodies>,
    pub moves: moves::MoveCheck,
}

fn copy_type(
    ty: &ResolvedType,
    cx: &TypingContext<'_>,
    seen: &mut HashSet<NamedTypeId>,
    copy_arguments: bool,
) -> bool {
    if copy_arguments && cx.move_kinds.contains_move(ty) {
        return false;
    }
    let (id, arguments, fields): (_, &[_], Vec<_>) = match ty {
        ResolvedType::Struct(id) => (
            NamedTypeId::Struct(*id),
            cx.globals
                .struct_origins
                .get(id.0)
                .map_or(&[], |origin| origin.arguments.as_slice()),
            cx.globals.structs[id.0]
                .fields
                .iter()
                .map(|field| &field.ty)
                .collect(),
        ),
        ResolvedType::Enum(id) => (
            NamedTypeId::Enum(*id),
            cx.globals
                .enum_origins
                .get(id.0)
                .map_or(&[], |origin| origin.arguments.as_slice()),
            cx.globals.enums[id.0]
                .variants
                .iter()
                .flat_map(|v| &v.payload)
                .map(|field| &field.ty)
                .collect(),
        ),
        ResolvedType::Tuple(elements) => {
            return elements
                .iter()
                .all(|ty| copy_type(ty, cx, seen, copy_arguments));
        }
        ResolvedType::Array { element, .. } => return copy_type(element, cx, seen, copy_arguments),
        ResolvedType::StrView
        | ResolvedType::Function { .. }
        | ResolvedType::Slice { .. }
        | ResolvedType::OpaqueParameter { .. }
        | ResolvedType::Unknown => return false,
        _ => return true,
    };
    if !seen.insert(id) {
        return true;
    }
    arguments
        .iter()
        .chain(fields)
        .all(|ty| copy_type(ty, cx, seen, copy_arguments))
}

pub(super) fn type_literal(expression: &Expression, cx: &mut TypingContext<'_>) -> ResolvedType {
    let errors_before = cx.diagnostics.len();
    let Expression::FunctionLiteral {
        params,
        return_type,
        body,
        ..
    } = expression
    else {
        unreachable!()
    };
    let id = BodyId::Literal {
        owner: cx.body().owner(),
        site: expression.span(),
    };
    let syntax = TypeSyntax::Function {
        parameters: params
            .iter()
            .map(|parameter| parameter.param_type.clone())
            .collect(),
        return_type: Box::new(return_type.clone()),
        span: expression.span(),
    };
    let parameters: Vec<_> = params
        .iter()
        .map(|parameter| {
            resolve_type(
                &parameter.param_type,
                TypePosition::ClosureParameter,
                cx.current_module,
                cx.globals,
                cx.diagnostics,
            )
        })
        .collect();
    let result = resolve_type(
        return_type,
        TypePosition::ClosureReturn,
        cx.current_module,
        cx.globals,
        cx.diagnostics,
    );
    let mut signature =
        if parameters.iter().any(ResolvedType::contains_unknown) || result.contains_unknown() {
            ResolvedType::Unknown
        } else {
            ResolvedType::Function {
                parameters,
                return_type: Box::new(result),
            }
        };
    let mut signature_errors = Vec::new();
    closures::check_signature(
        &syntax,
        &mut signature,
        &|ty| copy_type(ty, cx, &mut HashSet::new(), true),
        &mut signature_errors,
    );
    cx.diagnostics.extend(signature_errors);
    cx.body_analyses.get_mut(id).signature = Some(signature.clone());
    let (parameters, result) = match &signature {
        ResolvedType::Function {
            parameters,
            return_type,
        } => (parameters.clone(), *return_type.clone()),
        _ => (
            vec![ResolvedType::Unknown; params.len()],
            ResolvedType::Unknown,
        ),
    };
    let standard_result = cx
        .checked_operations
        .and_then(|checked| cx.globals.standard_result(&result, checked.standard_module));
    cx.body_analyses.get_mut(id).standard_result = standard_result;
    cx.body_analyses.get_mut(id).standard_propagation = cx.checked_operations.and_then(|checked| {
        cx.globals
            .standard_propagation(&result, checked.standard_module)
    });
    let mut scopes = cx.scopes.for_literal();
    scopes.enter_scope();
    let mut declarations = DeclarationTypes::default();
    let mut used_types = Vec::new();
    record_used_type(&mut used_types, &result);
    for (parameter, ty) in params.iter().zip(&parameters) {
        let Some(name) = parameter.binding_name() else {
            cx.report(
                "function literal parameters must be named".into(),
                parameter.span(),
            );
            continue;
        };
        let binding = scopes.declare_binding(
            name,
            Mutability::Immutable,
            cx.struct_names,
            cx.import_names,
            cx.diagnostics,
        );
        if let Some(span) = parameter.mut_span {
            cx.report(
                "mutable function literal parameters are not supported".into(),
                span,
            );
        }
        if let Some(binding) = binding {
            if ty.contains_unknown() {
                scopes.invalidate_binding(binding);
            } else {
                scopes.complete_binding(binding, ty.clone());
            }
        }
        declarations.register(name.token.span, ty.clone());
        record_used_type(&mut used_types, ty);
    }
    let mut references = references::ReferenceTable::default();
    let mut results = AnalyzedBodies::default();
    let names = ModuleScopeNames {
        module: cx.current_module,
        struct_names: cx.struct_names,
        import_names: cx.import_names,
    };
    {
        let mut out = BodyOutputs {
            body: id,
            standard_result,
            loop_depth: 0,
            statement_depth: 0,
            body_analyses: cx.body_analyses,
            checked_operations: cx.checked_operations,
            instance_typing: cx.instance_typing,
            iterator_check: cx.iterator_check,
            move_kinds: cx.move_kinds,
            defer_names: DeferShadowFrames::default(),
            declarations: &mut declarations,
            references: &mut references,
            used_types: &mut used_types,
            literals: &mut results.literals,
            casts: &mut results.casts,
            arithmetic: &mut results.arithmetic,
            array_assignments: &mut results.array_assignments,
            array_literal_values: &mut results.array_literal_values,
            call_results: &mut results.call_results,
            call_functions: &mut results.call_functions,
            struct_literals: &mut results.struct_literals,
            constructors: &mut results.constructors,
            matches: &mut results.matches,
            strings: &mut results.strings,
            bounds_sites: &mut results.bounds_sites,
            foreach_sources: &mut results.foreach_sources,
            iterator_headers: &mut results.iterator_headers,
            evaluation: &mut results.evaluation_candidates,
            diagnostics: cx.diagnostics,
        };
        out.defer_names.push_frame();
        analyze_statements(
            &body.statements,
            &mut scopes,
            cx.globals,
            &names,
            &result,
            &mut out,
        );
    }
    for root in scopes.captures {
        let Some(ty) = root.ty.filter(|ty| !ty.contains_unknown()) else {
            continue;
        };
        if let Some(kind) = ty.first_c_int() {
            cx.diagnostics
                .push(c_int_position_diagnostic(kind.cytlus_name(), root.uses[0]));
            continue;
        }
        // 捕捉は実storageのcopy分類を使い、phantom型引数には具体性だけを要求する
        if matches!(root.origin, BindingOrigin::ReferenceParameter(_))
            || cx.move_kinds.contains_move(&ty)
            || !copy_type(&ty, cx, &mut HashSet::new(), false)
        {
            cx.report("captured bindings must be initialized concrete copy values, not references or callable bindings".into(), root.uses[0]);
            continue;
        }
        let source_body = cx.body_analyses.binding_body(cx.body(), root.declaration);
        let source = BindingIdentity {
            body: source_body,
            declaration: root.declaration,
        };
        let from = BindingIdentity {
            body: cx.body(),
            declaration: root.declaration,
        };
        for &usage in &root.uses {
            cx.scopes.capture(root.declaration, usage);
        }
        cx.references
            .record_capture_read(expression.span(), root.declaration, root.uses[0]);
        cx.defer_names.record_binding(&root.name, root.declaration);
        cx.body_analyses.get_mut(id).captures.push(ClosureCapture {
            source,
            from,
            ty,
            uses: root.uses,
        });
    }
    if result != ResolvedType::Unit
        && !result.contains_unknown()
        && !returns::block_always_returns(body)
    {
        cx.report(
            "function literal does not return a value on every path".into(),
            expression.span(),
        );
    }
    cx.diagnostics
        .append(&mut results.matches.coverage_diagnostics);
    cx.body_analyses.get_mut(id).used_types = used_types.clone();
    results.used_types.push((
        match cx.body().owner() {
            crate::types::BodyOwner::Concrete(id) | crate::types::BodyOwner::Declaration(id) => id,
        },
        used_types,
    ));
    references.check_block(body, cx.diagnostics);
    let has_errors = cx.diagnostics.len() != errors_before;
    let moves = if !has_errors || !results.iterator_headers.resolved.is_empty() {
        let mut flow_declarations = declarations.clone();
        for capture in &cx.body_analyses.get(id).unwrap().captures {
            flow_declarations.register(capture.from.declaration, capture.ty.clone());
        }
        moves::check_literal(
            body,
            standard_result,
            &moves::FlowInputs {
                body_analyses: cx.body_analyses,
                body_facts: cx.body_analyses.get(id),
                standard_results: &results.standard_results,
                kinds: cx.move_kinds,
                globals: cx.globals,
                declarations: &flow_declarations,
                references: &references,
                calls: &results.call_functions,
                literals: &results.struct_literals,
                constructors: &results.constructors,
                matches: &results.matches,
                iterator_headers: &results.iterator_headers,
                arithmetic: &results.arithmetic,
                used_types: &results.used_types,
            },
            cx.diagnostics,
            has_errors,
        )
    } else {
        moves::MoveCheck::default()
    };
    cx.body_analyses.typed_literals.insert(
        id,
        LiteralTyping {
            declarations,
            references,
            results: Box::new(results),
            moves,
        },
    );
    if cx.diagnostics.len() == errors_before {
        signature
    } else {
        ResolvedType::Unknown
    }
}

pub(super) fn type_callable_argument(
    argument: &Expression,
    declared: &ResolvedType,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    match argument {
        Expression::FunctionLiteral { .. } => {
            let ty = type_literal(argument, cx);
            (!ty.contains_unknown()).then_some(ty)
        }
        Expression::Identifier(name) => {
            cx.references.record_use(name, cx.scopes);
            cx.defer_names.record_local(name, cx.scopes);
            cx.scopes
                .resolve(name, cx.diagnostics)
                .filter(|ty| !ty.contains_unknown())
        }
        _ => {
            let supply = typing::yields_omitted(argument, cx.globals).then_some(declared);
            typing::operand_type(argument, supply, cx)
        }
    }
}

pub(super) fn check_untyped_storage(
    expression: &Expression,
    expectation: typing::Expectation<'_>,
    cx: &mut TypingContext<'_>,
) -> Option<TypeResult> {
    let mut callable = false;
    evaluation::walk_node(evaluation::BodyNode::Expression(expression), &mut |node| {
        callable |= match node {
            evaluation::BodyNode::Expression(Expression::FunctionLiteral { .. }) => true,
            evaluation::BodyNode::Expression(Expression::Identifier(name)) => matches!(
                cx.scopes.resolved_binding_type(&name.value),
                Some(ResolvedType::Function { .. })
            ),
            _ => false,
        };
    });
    // 名前の出現だけで拒否せず、calleeと対応する仮引数の文脈を通常の型付けへ渡す
    callable.then(|| typing::type_expression(expression, expectation, cx))
}

pub(super) fn type_indirect_call(
    call: Span,
    name: &Identifier,
    arguments: &[Expression],
    type_arguments: Option<&crate::ast::CallTypeArguments>,
    signature: ResolvedType,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let ResolvedType::Function {
        parameters,
        return_type,
    } = &signature
    else {
        unreachable!()
    };
    cx.references.record_use(name, cx.scopes);
    cx.defer_names.record_local(name, cx.scopes);
    cx.scopes.resolve(name, cx.diagnostics);
    let mut valid = true;
    if let Some(types) = type_arguments {
        cx.report(
            "indirect calls do not accept explicit type arguments".into(),
            types.span,
        );
        valid = false;
    }
    if parameters.len() != arguments.len() {
        cx.report(
            format!(
                "`{}` takes {} argument(s) but {} were supplied",
                name.value,
                parameters.len(),
                arguments.len()
            ),
            name.token.span,
        );
        valid = false;
    }
    for (index, argument) in arguments.iter().enumerate() {
        let parameter = parameters.get(index).map(|ty| ParameterType {
            ty: ty.clone(),
            passing: ParameterPassing::Value,
        });
        match typing::type_argument(argument, parameter.as_ref(), false, cx) {
            Some(actual) => {
                if let Some(expected) = parameters.get(index)
                    && actual != *expected
                {
                    cx.report(
                        format!(
                            "expected `{}`, found `{}`",
                            cx.show(expected),
                            cx.show(&actual)
                        ),
                        argument.span(),
                    );
                    valid = false;
                }
            }
            None => valid = false,
        }
    }
    if !valid || signature.contains_unknown() {
        return TypeResult::Poisoned;
    }
    cx.evaluation.values.push((
        call,
        evaluation::ValueCandidate::Call {
            arguments: arguments
                .iter()
                .zip(parameters)
                .map(|(argument, ty)| {
                    evaluation::CallOperand::Value(evaluation::TypedOperand {
                        span: argument.span(),
                        ty: ty.clone(),
                    })
                })
                .collect(),
        },
    ));
    let declaration = cx
        .scopes
        .binding_declaration(&name.value)
        .expect("initialized callable has a declaration");
    let binding = BindingIdentity {
        body: cx.body_analyses.binding_body(cx.body(), declaration),
        declaration,
    };
    cx.body_analyses.get_mut(cx.body()).calls.push((
        call,
        CallTarget::Callable {
            binding,
            signature: signature.clone(),
        },
    ));
    cx.call_functions.indirect.insert(
        call,
        FunctionSignature {
            params: parameters
                .iter()
                .map(|ty| ParameterType {
                    ty: ty.clone(),
                    passing: ParameterPassing::Value,
                })
                .collect(),
            return_type: *return_type.clone(),
        },
    );
    TypeResult::Known(*return_type.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lexer::Lexer, parser::Parser};

    fn parse(source: &str) -> Program {
        let mut parser = Parser::new(Lexer::new(source.into()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        program
    }

    #[test]
    fn literal_bodies_and_indirect_forwarding_are_typed() {
        let source = "fn run(f: fn(i32) -> i32) -> i32 { return f(2); } fn forward(f: fn(i32) -> i32) -> i32 { return run(f); } fn main() -> i32 { let mut limit = 3; let first = fn(x: i32) -> i32 { return x + limit; }; let second = fn(x: i32) -> i32 { return x; }; limit = 9; return forward(first) + run(second); }";
        let result = analyze_for_compilation(&parse(source), None);
        assert!(result.is_ok(), "{:?}", result.err());
    }

    #[test]
    fn literal_body_reports_real_return_and_call_types() {
        for (source, expected) in [
            (
                "fn main() { let f = fn() -> bool { return 7; }; }",
                "expected `bool`, found `i32`",
            ),
            (
                "fn main() { let f = fn(x: i32) -> i32 { return x; }; f(true); }",
                "expected `i32`, found `bool`",
            ),
        ] {
            let errors = analyze_for_compilation(&parse(source), None).unwrap_err();
            assert!(errors.iter().any(|d| d.message == expected), "{errors:?}");
            assert!(
                errors
                    .iter()
                    .all(|d| !d.message.contains("not yet supported")),
                "{errors:?}"
            );
        }
    }

    fn analyze(source: &str) -> SemanticModel {
        analyze_for_compilation(&parse(source), None)
            .unwrap_or_else(|errors| panic!("{source}: {errors:?}"))
    }

    fn literal(source: &str, needle: &str) -> BodyId {
        let start = source.find(needle).unwrap();
        BodyId::Literal {
            owner: crate::types::BodyOwner::Concrete(FunctionId(0)),
            site: Span::new(start, start + needle.len()),
        }
    }

    #[test]
    fn captures_keep_first_use_order_and_original_declarations_across_shadowing() {
        let source = "fn main() { let mut x = 1; let y = 2; let parent = fn() -> i32 { let child = fn() -> i32 { return y + x + y; }; let x = 100; return child(); }; x = 10; parent(); }";
        let model = analyze(source);
        let parent = literal(
            source,
            "fn() -> i32 { let child = fn() -> i32 { return y + x + y; }; let x = 100; return child(); }",
        );
        let child = literal(source, "fn() -> i32 { return y + x + y; }");
        let root = BodyId::Function(parent.owner());
        let outer_x = Span::new(
            source.find("x = 1").unwrap(),
            source.find("x = 1").unwrap() + 1,
        );
        let outer_y = Span::new(
            source.find("y = 2").unwrap(),
            source.find("y = 2").unwrap() + 1,
        );
        for id in [parent, child] {
            let captures = &model.body_analysis(id).unwrap().captures;
            assert_eq!(
                captures.iter().map(|c| c.source).collect::<Vec<_>>(),
                [
                    BindingIdentity {
                        body: root,
                        declaration: outer_y
                    },
                    BindingIdentity {
                        body: root,
                        declaration: outer_x
                    }
                ]
            );
            assert_eq!(captures[0].uses.len(), 2);
            assert_eq!(captures[1].uses.len(), 1);
            assert_eq!(
                captures[1].from.body,
                if id == child { parent } else { root }
            );
        }
        let child_results = &model.body_analyses.typed_literals[&child];
        let use_x = source.find("x + y").unwrap();
        assert_eq!(
            child_results
                .references
                .recorded_declaration(Span::new(use_x, use_x + 1)),
            Some(outer_x)
        );
    }

    #[test]
    fn local_and_parameter_shadowing_exclude_outer_captures() {
        for source in [
            "fn main(x: &i32) { let f = fn(x: i32) -> i32 { return x; }; }",
            "fn main(x: &i32) { let f = fn() -> i32 { let x = 1; return x; }; }",
            "fn main(x: &i32) { let f = fn(x: i32) -> i32 { let g = fn() -> i32 { return x; }; return g(); }; }",
            "fn item() -> i32 { return 1; } fn main() { let f = fn() -> i32 { return item(); }; }",
        ] {
            let model = analyze(source);
            let first = model
                .body_analyses
                .typed_literals
                .keys()
                .min_by_key(|id| match id {
                    BodyId::Literal { site, .. } => site.start,
                    _ => usize::MAX,
                })
                .unwrap();
            assert!(
                model.body_analysis(*first).unwrap().captures.is_empty(),
                "{source}"
            );
        }
    }

    #[test]
    fn arrays_tuples_structs_enums_and_lifted_values_use_existing_copy_rules() {
        for source in [
            "fn main(x: [i32; 2]) { let f = fn() -> i32 { return x[0]; }; }",
            "fn main(x: (i32, bool)) { let f = fn() -> i32 { return x.0; }; }",
            "struct Point { x: i32 } fn main(x: Point) { let f = fn() -> i32 { return x.x; }; }",
            "enum Choice { No, Yes(i32) } fn main(x: Choice) { let f = fn() -> i32 { return match (x) { Choice::Yes(v) => v, Choice::No() => 0 }; }; }",
            "fn main(x: &i32) { let copy = x; let f = fn() -> i32 { return copy; }; }",
            "#[move] struct Resource { x: i32 } fn main(x: Resource) { let copy = x.x; let f = fn() -> i32 { return copy; }; }",
        ] {
            let model = analyze(source);
            assert_eq!(model.body_analyses.typed_literals.len(), 1);
            let id = *model.body_analyses.typed_literals.keys().next().unwrap();
            assert_eq!(
                model.body_analysis(id).unwrap().captures.len(),
                1,
                "{source}"
            );
        }
    }

    #[test]
    fn capture_rejections_check_root_type_and_declaration_origin() {
        for source in [
            "fn main(x: &i32) { let f = fn() -> i32 { return x; }; }",
            "fn main(x: &mut i32) { let f = fn() -> i32 { return x; }; }",
            "struct Point { x: i32 } fn main(x: &Point) { let f = fn() -> i32 { return x.x; }; }",
            "fn main(x: &[i32]) { let f = fn() -> i32 { return x[0]; }; }",
            "#[move] struct Resource { x: i32 } fn main(x: Resource) { let f = fn() -> i32 { return x.x; }; }",
            "#[move] struct Resource { x: i32 } enum Choice { Item(Resource) } fn main(x: Choice) { let f = fn() -> Unit { match (x) { Choice::Item(v) => {} } }; }",
            "fn main(f: fn() -> i32) { let g = fn() -> i32 { return f(); }; }",
        ] {
            let errors = analyze_for_compilation(&parse(source), None).unwrap_err();
            assert!(
                errors
                    .iter()
                    .any(|error| error.message.starts_with("captured bindings must")),
                "{source}: {errors:?}"
            );
            assert!(
                errors
                    .iter()
                    .all(|error| !error.message.contains("not yet supported")),
                "{errors:?}"
            );
        }
        let source = "fn main() { let f = fn() -> i32 { return f(); }; }";
        let errors = analyze_for_compilation(&parse(source), None).unwrap_err();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].message, "`f` is used before it is initialized");
        assert_eq!(&source[errors[0].span.start..errors[0].span.end], "f");
    }

    #[test]
    fn unsupported_callable_positions_and_signature_mismatches_are_diagnosed() {
        for (source, message) in [
            (
                "fn main(f: fn() -> i32) { let alias = f; }",
                "callable bindings are only allowed",
            ),
            (
                "fn main(f: fn() -> i32) -> i32 { return f; }",
                "callable bindings are only allowed",
            ),
            (
                "fn main(f: fn() -> i32) { let xs = [f, f]; }",
                "callable bindings are only allowed",
            ),
            (
                "fn main(f: fn() -> i32) { let xs = [[f]]; }",
                "callable bindings are only allowed",
            ),
            (
                "fn main(f: fn() -> i32) { let xs = [(f, 1)]; }",
                "callable bindings are only allowed",
            ),
            (
                "fn main(f: fn() -> i32) { f == f; }",
                "callable bindings are only allowed",
            ),
            (
                "fn main() { let mut f = fn() -> Unit {}; }",
                "function literals are only allowed",
            ),
            (
                "fn main() { (fn() -> Unit {}); }",
                "function literals are only allowed",
            ),
            (
                "fn main(f: fn(i32) -> i32) { f(); }",
                "takes 1 argument(s) but 0 were supplied",
            ),
            (
                "fn main(f: fn() -> i32) { f::<i32>(); }",
                "indirect calls do not accept",
            ),
            (
                "fn take(f: fn(bool) -> i32) {} fn main() { take(fn(x: i32) -> i32 { return x; }); }",
                "expected `fn(bool) -> i32`, found `fn(i32) -> i32`",
            ),
            (
                "fn take(f: fn(i32) -> bool) {} fn main() { take(fn(x: i32) -> i32 { return x; }); }",
                "expected `fn(i32) -> bool`, found `fn(i32) -> i32`",
            ),
        ] {
            let program = parse(source);
            let result = if program
                .functions
                .iter()
                .any(|f| !f.type_parameters.is_empty())
                || has_generic_calls(&program)
            {
                analyze_function_instances(&program, None, None).map(|r| r.semantic)
            } else {
                analyze_for_compilation(&program, None)
            };
            let errors = result.unwrap_err();
            assert!(
                errors.iter().any(|error| error.message.contains(message)),
                "{source}: {errors:?}"
            );
        }
    }

    #[test]
    fn dependent_generic_captures_are_rejected_before_instantiation() {
        for calls in ["", "make::<i32>(1);", "make::<i32>(1); make::<bool>(true);"] {
            for declaration in [
                "fn make<T>(x: T) { let f = fn() -> Unit { x; }; }",
                "struct Marker<T> {} fn make<T>(x: Marker<T>) { let f = fn() -> Unit { x; }; }",
            ] {
                let source = format!("{declaration} fn main() {{ {calls} }}");
                let (bodies, errors, _) =
                    generic_types::check_function_bodies(&parse(&source), None);
                assert!(
                    errors
                        .iter()
                        .any(|error| error.message.starts_with("captured bindings must")),
                    "{source}: {errors:?}"
                );
                assert!(!bodies.body_analyses.typed_literals.is_empty());
            }
        }
    }

    #[test]
    fn phantom_move_arguments_do_not_turn_copy_storage_into_a_move_capture() {
        let source = "#[move] struct Owned { x: i32 } struct Tag<T> { value: i32 } fn use_it(m: Tag<Owned>) { let first = m; let f = fn() -> i32 { return m.value; }; let second = m; } fn main() {}";
        let model = analyze(source);
        let id = *model.body_analyses.typed_literals.keys().next().unwrap();
        assert_eq!(model.body_analysis(id).unwrap().captures.len(), 1);
        for source in [
            "#[move] struct Owned { x: i32 } struct Tag<T> { value: T } fn use_it(m: Tag<Owned>) { let f = fn() -> i32 { return m.value.x; }; } fn main() {}",
            "#[move] struct Owned { x: i32 } struct Tag<T> { value: i32 } fn use_it() { let f = fn(m: Tag<Owned>) -> i32 { return m.value; }; } fn main() {}",
        ] {
            let errors = analyze_for_compilation(&parse(source), None).unwrap_err();
            assert!(
                errors
                    .iter()
                    .any(|error| error.message.starts_with("captured bindings must")
                        || error.message
                            == "function signature types must be concrete copy values"),
                "{errors:?}"
            );
        }
    }

    #[test]
    fn indirect_calls_keep_callable_identity_and_aggregate_result_types() {
        let source = "fn main(f: fn() -> [i32; 2], pair: fn() -> (bool, i32)) -> i32 { let x = f()[0]; let y = pair().1; return x + y; }";
        let model = analyze(source);
        let facts = model
            .body_analysis(BodyId::Function(crate::types::BodyOwner::Concrete(
                FunctionId(0),
            )))
            .unwrap();
        assert_eq!(facts.calls.len(), 2);
        for (call, target) in &facts.calls {
            assert!(model.call_function_at(*call).is_none());
            let CallTarget::Callable { binding, signature } = target else {
                panic!("{target:?}")
            };
            assert!(matches!(signature, ResolvedType::Function { .. }));
            assert!(facts.parameters.contains(&binding.declaration));
        }
        assert_eq!(model.call_results.sites().len(), 2);
    }

    #[test]
    fn one_literal_source_has_separate_types_and_captures_in_two_instances() {
        let source = "fn make<T>(ignored: T) { let x = 2; let f = fn(y: i32) -> i32 { return x + y; }; f(3); } fn main() { make::<i32>(1); make::<bool>(true); }";
        let program = parse(source);
        let analysis = analyze_function_instances(&program, None, None).unwrap();
        let site = match &program.functions[0].body.statements[1] {
            Statement::Let { value, .. } => value.span(),
            _ => panic!(),
        };
        for owner in [
            crate::types::BodyOwner::Declaration(FunctionId(0)),
            crate::types::BodyOwner::Concrete(FunctionId(2)),
            crate::types::BodyOwner::Concrete(FunctionId(3)),
        ] {
            let id = BodyId::Literal { owner, site };
            let facts = analysis.semantic.body_analysis(id).unwrap();
            assert_eq!(facts.captures.len(), 1);
            assert_eq!(facts.captures[0].source.body, BodyId::Function(owner));
            let typed = &analysis.semantic.body_analyses.typed_literals[&id];
            assert_eq!(typed.declarations.entries.len(), 1);
            assert!(
                !typed
                    .results
                    .arithmetic
                    .checked_operation_sites()
                    .is_empty()
            );
        }
    }

    #[test]
    fn ordinary_evaluation_plans_survive_alongside_literal_bodies() {
        let prefix = "fn stamp() -> i32 { return 1; } fn pair(x: i32, y: i32) -> i32 { return x + y; } fn ordinary() -> i32 { return pair(stamp(), stamp()); } ";
        let plain = analyze(&format!("{prefix} fn main() {{}}"));
        let with_literal = analyze(&format!(
            "{prefix} fn main() {{ let f = fn() -> Unit {{}}; }}"
        ));
        assert!(plain.evaluation.plan_sites().count() > 0);
        for (site, _) in plain.evaluation.plan_sites() {
            assert_eq!(
                plain.evaluation.plans_at(site),
                with_literal.evaluation.plans_at(site)
            );
        }
        assert_eq!(
            plain.evaluation.temp_requests(),
            with_literal.evaluation.temp_requests()
        );
        assert_eq!(
            with_literal.evaluation.plan_sites().count(),
            plain.evaluation.plan_sites().count() + 1
        );
        assert_eq!(with_literal.literal_models.len(), 1);
    }

    #[test]
    fn imported_callbacks_use_resolved_named_types_and_ordinary_direct_targets() {
        let mut sources = crate::modules::InMemoryModuleSource::new();
        sources.add_file("main.cyt", "import library; fn main() { let limit = 2; let f = fn(x: i32) -> i32 { return x + limit; }; library.apply(f, 3); library.apply(fn(x: i32) -> i32 { return x; }, 4); }");
        sources.add_file(
            "library.cyt",
            "pub fn apply(f: fn(i32) -> i32, x: i32) -> i32 { return f(x); }",
        );
        let loaded = crate::modules::load_program("main.cyt", &sources).unwrap();
        let model = analyze_for_compilation(&loaded.program, None).unwrap();
        let mut direct = 0;
        let mut indirect = 0;
        for function in &loaded.program.functions {
            for expression in body_expressions(&function.body) {
                if matches!(expression, Expression::Call { .. }) {
                    if model.call_function_at(expression.span()).is_some() {
                        direct += 1;
                    } else {
                        indirect += 1;
                    }
                }
            }
        }
        assert_eq!((direct, indirect), (2, 1));

        sources.add_file("main.cyt", "import library; import other; fn main() { library.take(fn(x: other.Point) -> i32 { return 1; }); }");
        sources.add_file(
            "library.cyt",
            "pub struct Point { value: i32 } pub fn take(f: fn(Point) -> i32) {}",
        );
        sources.add_file("other.cyt", "pub struct Point { value: i32 }");
        let loaded = crate::modules::load_program("main.cyt", &sources).unwrap();
        let errors = analyze_for_compilation(&loaded.program, None).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|error| error.message.starts_with("expected `fn(")),
            "{errors:?}"
        );
    }

    #[test]
    fn destructuring_loop_and_alternative_pattern_captures_keep_declaration_identity() {
        let source = "fn main() { let (a, b) = (1, 2); let pair = fn() -> i32 { return a + b; }; for element in 0..2 { let item = fn() -> i32 { return element; }; } match ((0, 1)) { (0, chosen) | (chosen, 1) => { let pick = fn() -> i32 { return chosen; }; }, _ => {} } }";
        let model = analyze(source);
        let owner = crate::types::BodyOwner::Concrete(FunctionId(0));
        let root = BodyId::Function(owner);
        let declarations = &model.body_analysis(root).unwrap().locals;
        let chosen = source.find("chosen").unwrap();
        let chosen = Span::new(chosen, chosen + "chosen".len());
        let mut captured = Vec::new();
        for id in model.body_analyses.typed_literals.keys() {
            for capture in &model.body_analysis(*id).unwrap().captures {
                assert_eq!(capture.source.body, root);
                assert!(declarations.contains(&capture.source.declaration));
                captured.push(capture.source.declaration);
            }
        }
        assert_eq!(captured.len(), 4);
        assert!(captured.contains(&chosen));
    }

    #[test]
    fn unannotated_array_elements_use_contextual_callable_checks() {
        for (expression, expected, fragment) in [
            ("f == f", "callable bindings are only allowed", "f"),
            ("-f", "callable bindings are only allowed", "f"),
            ("f + 1", "callable bindings are only allowed", "f"),
            ("num(f == f)", "callable bindings are only allowed", "f"),
            ("xs[f]", "callable bindings are only allowed", "f"),
            ("num(f)", "callable bindings are only allowed", "f"),
            ("(1, f == f)", "callable bindings are only allowed", "f"),
            ("[f + 1]", "callable bindings are only allowed", "f"),
            (
                "match (true) { true => f + 1, false => 0 }",
                "callable bindings are only allowed",
                "f",
            ),
            ("f(1)", "takes 0 argument(s) but 1 were supplied", "f"),
            ("g(true)", "expected `i32`, found `bool`", "true"),
        ] {
            let prefix = "fn num(value: i32) -> i32 { return value; } fn demo(f: fn() -> i32, g: fn(i32) -> i32, xs: [i32; 2]) { let values = [";
            let source = format!("{prefix}{expression}]; }} fn main() {{}}");
            let errors = analyze_for_compilation(&parse(&source), None).unwrap_err();
            assert!(
                errors.iter().any(|error| error.message.contains(expected)
                    && error.span.start >= prefix.len()
                    && &source[error.span.start..error.span.end] == fragment),
                "{expression}: {errors:?}"
            );
            assert!(
                errors
                    .iter()
                    .all(|error| !error.message.contains("array literal without")),
                "{expression}: {errors:?}"
            );
        }
    }

    #[test]
    fn unannotated_arrays_keep_valid_calls_and_forwarding_as_controls() {
        for expression in [
            "f()",
            "take(f)",
            "take(fn() -> i32 { return 1; })",
            "f() + 1",
            "outside()",
            "10 + 1",
            "match (1) { f => f + 1 }",
        ] {
            let source = format!(
                "fn take(cb: fn() -> i32) -> i32 {{ return cb(); }} fn outside() -> i32 {{ return 1; }} fn demo(f: fn() -> i32) {{ let values = [{expression}]; }} fn main() {{}}"
            );
            let errors = analyze_for_compilation(&parse(&source), None).unwrap_err();
            assert_eq!(errors.len(), 1, "{expression}: {errors:?}");
            assert_eq!(
                errors[0].message, "an array literal without a type annotation is unsupported",
                "{expression}"
            );
        }
    }
}
