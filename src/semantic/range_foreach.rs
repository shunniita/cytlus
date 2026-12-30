use super::*;
use crate::ast::{ForEachBinding, ForEachSource};
use typing::{Expectation, TypeResult};

pub(super) fn analyze(
    (site, header, binding, source, body): (
        Span,
        Span,
        &ForEachBinding,
        &ForEachSource,
        &BlockStatement,
    ),
    scopes: &mut ScopeStack,
    globals: &ResolvedGlobals,
    names: &ModuleScopeNames<'_>,
    return_type: &ResolvedType,
    out: &mut BodyOutputs<'_>,
) {
    let Some(typed) = check_header((site, header, source), scopes, globals, names, out) else {
        return;
    };
    scopes.enter_scope();
    out.defer_names.frames.push(HashMap::new());
    match (typed, binding) {
        (BodyBinding::Legacy(ty), ForEachBinding::Identifier(binding)) => {
            declare_binding(binding, ty, scopes, names, out);
        }
        (BodyBinding::Legacy(_), ForEachBinding::Pattern(pattern)) => {
            iterator_for::recover_pattern_bindings(
                pattern,
                &mut context(scopes, globals, names, out),
            );
        }
        (BodyBinding::Iterator(selected), binding) => {
            let resolver = &mut context(scopes, globals, names, out);
            if let Some(resolved) = iterator_for::bind_payload(header, binding, selected, resolver)
            {
                out.iterator_headers.resolved.insert(header, resolved);
            }
        }
    }
    out.loop_depth += 1;
    analyze_statements(&body.statements, scopes, globals, names, return_type, out);
    out.loop_depth -= 1;
    scopes.leave_scope();
    out.defer_names.frames.pop();
}

enum BodyBinding {
    Legacy(ResolvedType),
    Iterator(Option<iterator_for::Selected>),
}

fn check_header(
    (site, header, source): (Span, Span, &ForEachSource),
    scopes: &mut ScopeStack,
    globals: &ResolvedGlobals,
    names: &ModuleScopeNames<'_>,
    out: &mut BodyOutputs<'_>,
) -> Option<BodyBinding> {
    let checking = out.iterator_check;
    let cx = &mut context(scopes, globals, names, out);
    let source_type = match source {
        ForEachSource::Range {
            start, end, step, ..
        } => range_type(start, end, step.as_deref(), cx),
        ForEachSource::Array { expression } => {
            let ty = typing::foreach_operand(expression, cx);
            let deferred_step = checking.has_deferred_step(site.start);
            let binding = checking
                .source_selection((header, deferred_step), expression, ty.as_ref(), cx)
                .and_then(|selection| {
                    let eligible = matches!(
                        selection.source,
                        iterator_for::SourceClassification::Eligible(_)
                    );
                    let next = selection.next;
                    let body = cx.body();
                    cx.body_analyses
                        .iterator_selections
                        .insert((body, header), selection);
                    (eligible && !deferred_step).then(|| {
                        BodyBinding::Iterator(next.zip(ty.as_ref()).and_then(
                            |(function, receiver)| {
                                iterator_for::select_receiver(
                                    function, receiver, expression, checking, cx,
                                )
                            },
                        ))
                    })
                });
            if deferred_step || binding.is_some() {
                return binding;
            }
            array_type(ty, expression, &mut context(scopes, globals, names, out))
        }
    };
    let binding_type = match &source_type {
        Some(ResolvedType::Array { element, .. } | ResolvedType::Slice { element, .. }) => {
            element.as_ref().clone()
        }
        Some(ty)
            if matches!(ty, ResolvedType::Str | ResolvedType::StrView)
                || globals.is_owned_string(ty) =>
        {
            ResolvedType::Char
        }
        Some(ty) if globals.is_owned_array(ty) => {
            globals.buffer_element(ty).expect("an array has an element")
        }
        Some(ty) => ty.clone(),
        None => ResolvedType::Unknown,
    };
    if let Some(ty) = source_type {
        out.foreach_sources.push((site, ty));
    }
    Some(BodyBinding::Legacy(binding_type))
}

fn declare_binding(
    binding: &Identifier,
    binding_type: ResolvedType,
    scopes: &mut ScopeStack,
    names: &ModuleScopeNames<'_>,
    out: &mut BodyOutputs<'_>,
) {
    let mut declaration_diagnostics = Vec::new();
    let id = scopes.declare_binding(
        binding,
        Mutability::Immutable,
        names.struct_names,
        names.import_names,
        &mut declaration_diagnostics,
    );
    if let Some(keyword) = out.defer_names.conflicts_with_earlier_defer(&binding.value) {
        out.diagnostics.push(Diagnostic::new(
            format!(
                "`{}` is used by an earlier `{keyword}` in this block and cannot be declared again",
                binding.value
            ),
            binding.token.span,
        ));
    } else {
        out.diagnostics.extend(declaration_diagnostics);
    }
    out.declarations
        .register(binding.token.span, binding_type.clone());
    record_used_type(out.used_types, &binding_type);
    if let Some(id) = id {
        if binding_type.contains_unknown() {
            scopes.invalidate_binding(id);
        } else {
            scopes.complete_binding(id, binding_type);
        }
    }
}

fn array_type(
    ty: Option<ResolvedType>,
    expression: &Expression,
    cx: &mut typing::TypingContext<'_>,
) -> Option<ResolvedType> {
    let ty = ty?;
    let owned = if cx.globals.is_owned_string(&ty) {
        Some("string.String")
    } else {
        cx.globals.is_owned_array(&ty).then_some("array.Array")
    };
    if let Some(name) = owned {
        if cx.references.place_path(expression).is_none() {
            cx.diagnostics.push(Diagnostic::new(
                format!("bind the `{name}` to a variable before iterating over it"),
                expression.span(),
            ));
            return None;
        }
        return Some(ty);
    }
    match &ty {
        ResolvedType::Str | ResolvedType::StrView => Some(ty),
        ResolvedType::Array { element, .. } | ResolvedType::Slice { element, .. } => {
            if let Some(kind) = element.first_c_int() {
                cx.diagnostics.push(c_int_position_diagnostic(
                    kind.cytlus_name(),
                    expression.span(),
                ));
                None
            } else if cx.move_kinds.aggregate_element_is_forbidden(element) {
                cx.diagnostics
                    .push(moves::array_move_diagnostic(expression.span()));
                None
            } else {
                Some(ty)
            }
        }
        _ => {
            cx.diagnostics.push(Diagnostic::new(
                "for-each requires a fixed-length array or an integer range",
                expression.span(),
            ));
            None
        }
    }
}

fn range_type(
    start: &Expression,
    end: &Expression,
    step: Option<&Expression>,
    cx: &mut typing::TypingContext<'_>,
) -> Option<ResolvedType> {
    let operands: Vec<_> = [Some(start), Some(end), step]
        .into_iter()
        .flatten()
        .collect();
    let results: Vec<_> = operands
        .iter()
        .map(|operand| typing::type_expression(operand, Expectation::AnyValue, cx))
        .collect();
    let target = results.iter().find_map(|result| match result {
        TypeResult::Known(ty) if ty.is_integer() => Some(ty.clone()),
        _ => None,
    });
    let types: Vec<_> = results
        .into_iter()
        .map(|result| typing::finalize_operand(result, target.as_ref(), cx))
        .collect();
    let types = types.into_iter().collect::<Option<Vec<_>>>()?;
    if let Some(index) = types.iter().position(|ty| !ty.is_integer()) {
        cx.diagnostics.push(Diagnostic::new(
            "range operands must have the same integer type",
            operands[index].span(),
        ));
        return None;
    }
    let ty = types[0].clone();
    if let Some(index) = types.iter().position(|other| *other != ty) {
        cx.diagnostics.push(Diagnostic::new(
            "range operands must have the same integer type",
            operands[index].span(),
        ));
        return None;
    }
    if let Some(step) = step.filter(|step| typing::eval_integer_const(step) == Some(0)) {
        cx.diagnostics
            .push(Diagnostic::new("range step cannot be zero", step.span()));
    }
    Some(ty)
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::ast::ForEachBinding;

    #[test]
    fn iterator_ast_reaches_shared_walkers() {
        let source = "
            import domain;
            fn f() {
                let annotation: [i32; PATTERN_LEN] = [1];
                match (subject) {
                    domain.Choice::Pair(domain.Pair { left: a, right: b }) => {},
                }
                for item in make::<[i32; SOURCE_LEN]>()? {
                    let local: [i32; BODY_LEN] = consume();
                }
            }";
        let mut parser = crate::parser::Parser::new(crate::lexer::Lexer::new(source.to_owned()));
        let mut program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);

        let statements = &mut program.functions[0].body.statements;
        let Statement::Let {
            value_type: Some(annotation),
            ..
        } = statements.remove(0)
        else {
            panic!("expected a type use");
        };
        let Statement::Match { mut arms, .. } = statements.remove(0) else {
            panic!("expected a pattern");
        };
        let mut pattern = arms.remove(0).pattern;
        let Pattern::Variant {
            type_name: TypeSyntax::Named { module: outer, .. },
            payload,
            ..
        } = &mut pattern
        else {
            panic!("expected a qualified variant");
        };
        let Pattern::Struct {
            type_name:
                TypeSyntax::Named {
                    module: inner,
                    arguments,
                    ..
                },
            ..
        } = &mut payload[0]
        else {
            panic!("expected a qualified struct");
        };
        assert_eq!(outer.as_deref(), Some("domain"));
        assert_eq!(inner.as_deref(), Some("domain"));
        arguments.push(annotation);

        let owner = crate::types::BodyOwner::Concrete(FunctionId(0));
        for expected in [["item", "local"].as_slice(), ["a", "b", "local"].as_slice()] {
            let mut catalog = bodies::BodyTable::default();
            catalog.analyze(owner, &program.functions[0]);
            let body = catalog.get(crate::types::BodyId::Function(owner)).unwrap();
            let locals: Vec<_> = body
                .locals
                .iter()
                .map(|span| &source[span.start..span.end])
                .collect();
            assert_eq!(locals, expected);
            assert!(crate::validated::requires_function_instances(&program));
            let expressions: Vec<_> = body
                .expressions
                .iter()
                .map(|span| &source[span.start..span.end])
                .collect();
            for expected in [
                "make::<[i32; SOURCE_LEN]>()?",
                "make::<[i32; SOURCE_LEN]>()",
                "consume()",
            ] {
                assert!(expressions.contains(&expected), "{expressions:?}");
            }
            if let Statement::ForEach { binding, .. } = &mut program.functions[0].body.statements[0]
                && matches!(binding, ForEachBinding::Identifier(_))
            {
                *binding = ForEachBinding::Pattern(Box::new(pattern.clone()));
            }
        }

        let type_sites = const_eval::uses::collect(&program, &traits::TypeImplHeaders::default());
        for name in ["PATTERN_LEN", "SOURCE_LEN", "BODY_LEN"] {
            let start = source.find(name).unwrap();
            assert_eq!(
                type_sites[&(start, start + name.len())].module,
                program.functions[0].module,
            );
        }
    }

    fn check(source: &str) -> (AnalyzedBodies, DeclarationTypes, Vec<Diagnostic>) {
        let mut parser = crate::parser::Parser::new(crate::lexer::Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let mut diagnostics = Vec::new();
        let raw = collect_globals(&program, &mut diagnostics);
        let mut declarations = DeclarationTypes::default();
        let (globals, moves) = resolve_globals(&program, &raw, &mut declarations, &mut diagnostics);
        let bodies = analyze_bodies(
            &program,
            &globals,
            &moves,
            &mut declarations,
            &mut references::ReferenceTable::default(),
            &mut diagnostics,
        );
        (bodies, declarations, diagnostics)
    }

    fn accept(source: &str) {
        let (_, _, diagnostics) = check(source);
        assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
    }

    fn reject(source: &str, message: &str) {
        let (_, _, diagnostics) = check(source);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        assert!(
            diagnostics[0].diagnostic.message.contains(message),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn range_foreach_integer_context_reaches_all_header_operands() {
        for (header, ty) in [
            ("0..8i8", "i8"),
            ("0i16..8 step 1", "i16"),
            ("0..8 step 1u64", "u64"),
            ("-128..127i8 step 2", "i8"),
            ("0 + 1..8 step 1i16", "i16"),
            ("0..8 step 1", "i32"),
        ] {
            for header in [header.to_string(), header.replace("..", "..=")] {
                accept(&format!(
                    "fn f() {{ for i in {header} {{ let value: {ty} = i; }} }}"
                ));
            }
        }
    }

    #[test]
    fn range_foreach_retains_literal_arithmetic_and_array_length_types() {
        let source =
            "fn f(items: [[i16; 2]; 3]) { for i in 0 + 1..8 step 1i16 {} for row in items {} }";
        let (bodies, declarations, diagnostics) = check(source);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let integer = ResolvedType::Int {
            width: IntWidth::W16,
            signed: true,
        };
        let row = ResolvedType::Array {
            element: Box::new(integer.clone()),
            length: 2,
        };
        assert_eq!(
            bodies
                .foreach_sources
                .iter()
                .map(|(_, ty)| ty.clone())
                .collect::<Vec<_>>(),
            vec![
                integer.clone(),
                ResolvedType::Array {
                    element: Box::new(row.clone()),
                    length: 3
                }
            ]
        );
        let literal = source.find("0 + 1").unwrap();
        assert_eq!(
            bodies.literals.type_at(Span::new(literal, literal + 1)),
            Some(&integer)
        );
        assert_eq!(
            bodies
                .arithmetic
                .plan_at(Span::new(literal, literal + 5))
                .unwrap()
                .ty,
            integer
        );
        let binding = source.find("row in").unwrap();
        assert_eq!(
            declarations.resolved_type_at(Span::new(binding, binding + 3)),
            &row
        );
    }

    #[test]
    fn range_foreach_rejects_mixed_types_and_invalid_integer_context() {
        for (header, message) in [
            ("0i8..8i16", "same integer type"),
            ("0i8..8 step 1i16", "same integer type"),
            ("0u8..8 step -1", "unary `-` does not accept `u8`"),
            ("0..300u8 step 1", "does not fit in `u8`"),
            ("0..8u8 step 256", "does not fit in `u8`"),
            ("false..true", "integer"),
            ("0.0..8.0", "integer"),
        ] {
            reject(&format!("fn f() {{ for i in {header} {{ i; }} }}"), message);
        }
    }

    #[test]
    fn range_foreach_zero_stride_uses_existing_constant_definition() {
        for step in ["0", "-0", "(0i16)"] {
            reject(
                &format!("fn f() {{ for i in 0..8 step {step} {{}} }}"),
                "step cannot be zero",
            );
        }
        accept("fn f(step: i32) { for i in 0..8 step step {} for j in 0..8 step 2 - 2 {} }");
        let source = "fn f() { for i in 0..8 step (-0) {} }";
        let (_, _, diagnostics) = check(source);
        let start = source.find("-0").unwrap();
        assert_eq!(diagnostics[0].span, Span::new(start, start + 2));
    }

    #[test]
    fn range_foreach_finalizes_independent_header_errors() {
        let (_, _, diagnostics) = check("fn f() { for i in missing..300 step 1u8 {} }");
        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert!(
            diagnostics
                .iter()
                .any(|d| d.diagnostic.message.contains("undefined variable"))
        );
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| d.diagnostic.message.contains("does not fit"))
                .count(),
            1
        );
        let (_, _, diagnostics) = check("fn f() { for i in 300..400 step 1u8 {} }");
        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert!(
            diagnostics
                .iter()
                .all(|d| d.diagnostic.message.contains("does not fit in `u8`"))
        );
    }

    #[test]
    fn range_foreach_header_uses_outer_names_and_binding_is_body_only() {
        accept(
            "fn f(i: i16, step: i16) { for i in i..step step step { let value: i16 = i; } let value: i16 = i; }",
        );
        accept(
            "fn f(items: [[i16; 2]; 3]) { for items in items { let row: [i16; 2] = items; } let original: [[i16; 2]; 3] = items; }",
        );
        accept("fn f() { for i in 0..2 { for i in i..3 { let value: i32 = i; } } }");
        reject("fn f() { for i in 0..2 {} i; }", "undefined variable `i`");
        reject("fn f() { for i in i..2 {} }", "undefined variable `i`");
    }

    #[test]
    fn range_foreach_binding_uses_immutable_local_block_rules() {
        reject("fn f() { for i in 0..2 { i = 1; } }", "immutable");
        reject(
            "fn f(items: [i32; 2]) { for item in items { item = 1; } }",
            "immutable",
        );
        reject(
            "fn f() { for i in 0..2 { let i = 1; } }",
            "duplicate variable declaration `i`",
        );
        accept("fn f() { for i in 0..2 { if true { let i = 1; i; } } }");
        reject(
            "fn use_value(value: i32) {} fn f(i: i32) { defer use_value(i); for i in 0..2 {} }",
            "earlier `defer`",
        );
        reject("struct Item {} fn f() { for Item in 0..2 {} }", "conflicts");
    }

    #[test]
    fn range_foreach_arrays_infer_elements_and_reject_other_sources() {
        accept(
            "fn f(items: [bool; 2], grid: [[i8; 3]; 2]) { for item in items { let value: bool = item; } for row in grid { let value: [i8; 3] = row; } }",
        );
        accept(
            "fn make() -> [i16; 2] { return [1, 2]; } fn f() { for item in make() { let value: i16 = item; } }",
        );
        accept("fn f(items: str) { for item in items { let c: char = item; } }");
        for ty in ["i32", "bool"] {
            reject(
                &format!("fn f(items: {ty}) {{ for item in items {{}} }}"),
                "fixed-length array",
            );
        }
        reject(
            "fn f() { for item in [1, 2] {} }",
            "without a type annotation",
        );
    }

    #[test]
    fn range_foreach_compile_boundary_keeps_semantic_diagnostics() {
        for (source, message) in [
            ("fn f() { for i in 0i8..2i16 {} }", "same integer type"),
            ("fn f() { for i in 0..2 step 0 {} }", "step cannot be zero"),
        ] {
            for profile in [
                crate::TargetProfile::Hosted,
                crate::TargetProfile::Freestanding,
            ] {
                let failure = crate::compile_with_profile(
                    crate::CompileInput {
                        source_name: "range.cyt",
                        source,
                    },
                    profile,
                )
                .unwrap_err();
                assert_eq!(failure.diagnostics.len(), 1, "{:?}", failure.diagnostics);
                assert!(
                    failure.diagnostics[0].message.contains(message),
                    "{:?}",
                    failure.diagnostics
                );
            }
        }
    }

    fn parsed(source: &str) -> Program {
        let mut parser = crate::parser::Parser::new(crate::lexer::Lexer::new(source.to_owned()));
        let program = parser.parse_program();
        assert!(
            parser.diagnostics.is_empty(),
            "{source}: {:?}",
            parser.diagnostics
        );
        program
    }

    #[test]
    fn range_foreach_move_paths_include_header_zero_exit_and_back_edge() {
        let prefix = "#[move] struct Handle {} fn take(h: Handle) -> i32 { return 1; }";
        for body in [
            "for i in take(h)..2 {} h;",
            "for i in 0..2 { h; }",
            "for i in 0..2 { defer { h; } }",
            "h; for i in 0..2 {} h;",
        ] {
            let source = format!("{prefix} fn f(h: Handle) {{ {body} }}");
            let errors = analyze_semantics(&parsed(&source)).unwrap_err();
            assert!(
                errors.iter().any(|error| error.message.contains("moved")),
                "{source}: {errors:?}"
            );
        }
        for body in [
            "for i in take(h)..2 {}",
            "for i in 0..2 { h; return 0; } h;",
            "for i in 0..2 { let local = Handle { n: 0 }; defer { local; } } h;",
            "defer { for i in 0..2 { h.n; } }",
        ] {
            let source = format!(
                "#[move] struct Handle {{ n: i32 }} fn take(h: Handle) -> i32 {{ return 1; }} fn f(h: Handle) -> i32 {{ {body} return 0; }}"
            );
            analyze_semantics(&parsed(&source)).unwrap();
        }
    }

    #[test]
    fn range_foreach_reference_checks_reach_header_body_and_defer() {
        for body in [
            "for i in read(&mut n) + n..4 {}",
            "for i in 0..4 { read(&mut n) + n; }",
            "for i in 0..4 { defer { read(&mut n) + n; } }",
        ] {
            let source = format!(
                "fn read(n: &mut i32) -> i32 {{ return n; }} fn f() {{ let mut n = 0; {body} }}"
            );
            let errors = analyze_semantics(&parsed(&source)).unwrap_err();
            assert!(
                errors
                    .iter()
                    .any(|error| error.message.contains("same full expression")),
                "{source}: {errors:?}"
            );
        }
        analyze_semantics(&parsed("fn read(n: &mut i32) -> i32 { return n; } fn use_value(n: &i32) {} fn f() { let mut n = 0; for i in read(&mut n)..n step read(&mut n) { use_value(&i); } }")).unwrap();
    }

    #[test]
    fn range_foreach_evaluation_and_generic_worklist_reach_nested_bodies() {
        let source = "fn id<T>(x: T) -> T { return x; } fn use_ref<T>(value: &T) {} fn f<T>(items: [T; 2]) { for item in items { let value: T = id::<T>(item); for i in id::<i32>(0)..id::<i32>(2) { defer { use_ref::<T>(&value); } } } } fn main() { let a: [i8; 2] = [1, 2]; let b: [i16; 2] = [1, 2]; f::<i8>(a); f::<i16>(b); }";
        let program = parsed(source);
        let analysis = analyze_function_instances(&program, None, None).unwrap();
        assert_eq!(analysis.declarations.len(), 7);
        let models: Vec<_> = analysis
            .bodies
            .values()
            .filter(|model| !model.foreach_sources().is_empty())
            .collect();
        assert_eq!(models.len(), 2);
        for model in models {
            assert_eq!(model.foreach_sources().len(), 2);
            assert_eq!(model.evaluation_temp_requests().len(), 7);
            let (site, ty) = &model.foreach_sources()[0];
            let plan = model.foreach_plan_at(*site).unwrap();
            let ResolvedType::Array { element, length } = ty else {
                panic!("array source")
            };
            assert_eq!(*length, 2);
            assert_eq!(&plan.binding.ty, element.as_ref());
            assert_eq!(
                model.resolved_type_at(plan.binding.operand),
                element.as_ref()
            );
        }
    }

    #[test]
    fn range_foreach_plans_preserve_concrete_types_and_runtime_step_checks() {
        use crate::types::{ForEachSourcePlan, TempRole};
        let program = parsed(
            "fn f(step: i16, items: [[i8; 2]; 3]) { for i in 0..2i16 {} for i in 0..2i16 step 1 {} for i in 0..2i16 step step {} for row in items { for item in row {} } }",
        );
        let model = analyze_semantics(&program).unwrap();
        let plans: Vec<_> = model
            .foreach_sources()
            .iter()
            .map(|(site, _)| model.foreach_plan_at(*site).unwrap())
            .collect();
        for (plan, check) in plans[..3].iter().zip([false, false, true]) {
            let ForEachSourcePlan::Range {
                ty,
                current,
                end,
                stride,
                check_zero,
            } = &plan.source
            else {
                panic!("range plan")
            };
            assert_eq!(
                *ty,
                ResolvedType::Int {
                    width: IntWidth::W16,
                    signed: true
                }
            );
            assert_eq!(*check_zero, check);
            assert_eq!(current.role, TempRole::ForEachCurrent);
            assert_eq!(end.role, TempRole::ForEachEnd);
            assert_eq!(stride.role, TempRole::ForEachStride);
            assert_eq!(plan.binding.ty, *ty);
        }
        let ForEachSourcePlan::Array { ty, .. } = &plans[3].source else {
            panic!("array plan")
        };
        assert_eq!(ty, &model.foreach_sources()[3].1);
        let ResolvedType::Array { element, length: 3 } = ty else {
            panic!("grid type")
        };
        assert_eq!(&plans[3].binding.ty, element.as_ref());
        let ForEachSourcePlan::Array { ty, .. } = &plans[4].source else {
            panic!("nested array plan")
        };
        assert_eq!(ty, element.as_ref());
    }

    #[test]
    fn range_foreach_preserves_return_and_defer_capture_rules() {
        let errors = analyze_semantics(&parsed("fn f() -> i32 { for i in 0..2 { return i; } }"))
            .unwrap_err();
        assert_eq!(errors.len(), 1);
        assert!(
            errors[0]
                .message
                .contains("does not return a value on every path")
        );
        let source = "#[move] struct Handle { n: i32 } fn f(h: Handle) { defer { for i in 0..2 { h.n; } } h; }";
        let errors = analyze_semantics(&parsed(source)).unwrap_err();
        assert_eq!(errors.len(), 1);
        assert!(
            errors[0].message.contains("protected by defer"),
            "{errors:?}"
        );
    }

    #[test]
    fn range_foreach_opaque_range_headers_keep_generic_category_rejection() {
        let declaration = "fn id<T>(x: T) -> T { return x; } fn f<T>(start: T, end: T, step: T) { for i in id::<T>(start)..end step step { let value: T = i; } }";
        for caller in [
            "",
            "fn main() { f::<i8>(0, 2, 1); f::<i16>(0, 2, 1); }",
            "fn main() { f::<bool>(false, true, true); }",
        ] {
            let source = format!("{declaration} {caller}");
            let errors = analyze_function_instances(&parsed(&source), None, None)
                .err()
                .expect("opaque range requires integer operations");
            assert!(
                errors
                    .iter()
                    .any(|error| error.message == "range operands must have the same integer type"),
                "{errors:?}"
            );
        }
    }

    #[test]
    fn range_foreach_symbolic_binding_owns_its_value_in_each_iteration() {
        for source in [
            "fn f<T>(a: [T; 2]) { for item in a { item; item; } }",
            "fn f<T>(a: [T; 2]) { for item in a { for i in 0..2 { item; } } }",
            "fn f<T>(a: [T; 2]) { for item in a { defer { item; } item; } }",
        ] {
            let errors = analyze_function_instances(&parsed(source), None, None)
                .err()
                .expect("symbolic binding must obey ownership");
            assert!(
                errors.iter().any(|error| error.message.contains("moved")
                    || error.message.contains("protected by defer")),
                "{errors:?}"
            );
        }
    }

    #[test]
    fn range_foreach_walkers_visit_match_and_ordered_call_operands() {
        let source = "enum E { A } fn next() -> i32 { return 1; } fn sum(a: i32, b: i32) -> i32 { return a + b; } fn make() -> [i32; 2] { return [1, 2]; } fn f(e: E) { for i in sum(next(), next())..sum(next(), next()) step sum(next(), next()) { match (e) { E::A() => { sum(next(), next()); }, } } for item in make() { sum(next(), item); } }";
        let program = parsed(source);
        let model = analyze_semantics(&program).unwrap();
        assert_eq!(model.foreach_sources().len(), 2);
        assert_eq!(model.match_sites().len(), 1);
        assert_eq!(
            model
                .evaluation_temp_requests()
                .iter()
                .filter(|request| request.key.role == crate::types::TempRole::OperandValue)
                .count(),
            4
        );
    }
}
