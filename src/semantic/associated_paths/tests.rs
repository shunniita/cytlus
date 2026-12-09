use super::*;
use crate::modules::{InMemoryModuleSource, load_program, load_with_associated_paths};
use crate::semantic::evaluation::{BodyNode, walk_body};

fn span_of(source: &str, text: &str) -> Span {
    let start = source.find(text).unwrap();
    Span::new(start, start + text.len())
}

const SELF_DIAGNOSTIC: &str = "`Self` can only be used as a type here";
const LET_DIAGNOSTIC: &str = "expected a variable name after `let`, found `=`";

fn self_diagnostic(source: &str) -> ParseDiagnostic {
    let span = span_of(source, "Self::");
    ParseDiagnostic::new(SELF_DIAGNOSTIC, Span::new(span.start, span.start + 4))
}

#[test]
fn recovered_member_header_matches_even_when_its_body_was_discarded() {
    for (target, called) in [("P", "f"), ("P", "missing"), ("Rejected", "f")] {
        let source = format!(
            "const Rejected: i32 = 0; struct Rejected {{}} struct P {{}}
             impl {target} {{ fn f(p: Self) {{ Self::{called}(p); let = ; }} }}"
        );
        let mut expected = Vec::new();
        if (target, called) != ("P", "f") {
            expected.push(self_diagnostic(&source));
        }
        let equals = source.rfind('=').unwrap();
        expected.push(ParseDiagnostic::new(
            LET_DIAGNOSTIC,
            Span::new(equals, equals + 1),
        ));
        assert_eq!(
            parse_with_recovery(&source).unwrap_err(),
            expected,
            "{source}"
        );
    }
}

#[test]
fn a_broken_function_header_cannot_match_a_self_path() {
    let source = "struct P {} impl P {
        fn f(p: Self) -> {}
        fn g(p: Self) { Self::f(p); }
    }";
    let brace = source.find("-> {").unwrap() + 3;
    assert_eq!(
        parse_with_recovery(source).unwrap_err(),
        [
            ParseDiagnostic::new(
                "expected a return type after `->`, found `{`",
                Span::new(brace, brace + 1),
            ),
            self_diagnostic(source),
        ]
    );
}

#[test]
fn unresolved_import_does_not_match_the_root_type() {
    let source = "import missing;
        struct P {}
        impl P { fn f(p: Self) {} }
        trait Mark { fn mark(p: Self); }
        impl Mark for missing.P { fn mark(p: Self) { Self::f(p); let = ; } }";
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", source);
    let failure = load_with_associated_paths("root.cyt", &sources).unwrap_err();
    let expected = [
        ParseDiagnostic::new(
            "module file `missing.cyt` was not found",
            span_of(source, "missing"),
        ),
        self_diagnostic(source),
        ParseDiagnostic::new(LET_DIAGNOSTIC, span_of(source, "=")),
    ];
    assert_eq!(failure.diagnostics, expected);
    assert_eq!(
        load_program("root.cyt", &sources).unwrap_err().diagnostics,
        expected
    );
}

#[test]
fn resolved_import_matches_the_other_modules_header_after_body_recovery() {
    let root = "import support;
        struct P {}
        trait Mark { fn mark(p: Self); }
        impl Mark for support.P { fn mark(p: Self) { Self::f(p); } }";
    let support = "pub struct P {} impl P { fn f(p: Self) { Self::f(p); let = ; } }";
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", root);
    sources.add_file("support.cyt", support);
    let failure = load_with_associated_paths("root.cyt", &sources).unwrap_err();
    let [diagnostic] = failure.diagnostics.as_slice() else {
        panic!("{:?}", failure.diagnostics);
    };
    assert_eq!(diagnostic.message, LET_DIAGNOSTIC);
    let (file, local) = failure.sources.locate(diagnostic.span);
    assert_eq!(file.display_path, "support.cyt");
    assert_eq!(local, span_of(support, "="));
}

#[test]
fn self_recovery_preserves_other_diagnostics_at_the_same_span() {
    let source = "struct P {} impl P { fn f(p: Self) { Self::f(p); } }";
    let lexer = crate::lexer::Lexer::new(source.to_owned());
    let mut parser = crate::parser::Parser::new(lexer);
    let contextual = self_diagnostic(source);
    parser.diagnostics.push(contextual.clone());
    let program = parser.parse_program();
    let recovery = parser.associated_path_recovery;
    let same_span = ParseDiagnostic::new("another diagnostic", contextual.span);
    parser.diagnostics.push(same_span.clone());
    let matches = recover_self_paths(
        &program,
        [(ModuleId(0), 0, &recovery)],
        &HashMap::new(),
        &mut parser.diagnostics,
    );
    assert_eq!(matches.len(), 1);
    assert_eq!(parser.diagnostics, [contextual, same_span]);
}

#[test]
fn matched_self_diagnostic_allows_semantic_analysis() {
    let source = "struct P {} impl P { fn f(p: Self) { Self::f(p); missing; } }";
    let (program, matches) = parse_with_recovery(source).unwrap();
    assert_eq!(matches.len(), 1);
    let errors = analyze_for_compilation(&program, None).err().unwrap();
    assert!(
        errors
            .iter()
            .any(|error| error.span == span_of(source, "missing")
                && error.message.contains("missing"))
    );
}

fn parse_with_recovery(source: &str) -> Result<(Program, SelfPathMatches), Vec<ParseDiagnostic>> {
    let lexer = crate::lexer::Lexer::new(source.to_owned());
    let mut parser = crate::parser::Parser::new(lexer);
    let program = parser.parse_program();
    let recovery = parser.associated_path_recovery;
    let mut diagnostics = parser.diagnostics;
    let matches = recover_self_paths(
        &program,
        [(ModuleId(0), 0, &recovery)],
        &HashMap::new(),
        &mut diagnostics,
    );
    if diagnostics.is_empty() {
        Ok((program, matches))
    } else {
        diagnostics.sort_by_key(|diagnostic| diagnostic.span.start);
        Err(diagnostics)
    }
}

fn call_paths(function: &crate::ast::FunctionDef) -> Vec<&Expression> {
    let mut paths = Vec::new();
    walk_body(&function.body, &mut |node| {
        if let BodyNode::Expression(expression) = node
            && match expression {
                Expression::Constructor { .. } => true,
                Expression::Call { function, .. } => matches!(
                    function.as_ref(),
                    Expression::AssociatedFunction { .. } | Expression::TraitFunction { .. }
                ),
                _ => false,
            }
        {
            paths.push(expression);
        }
    });
    paths
}

#[test]
fn paths_record_the_selected_declarations_and_preserve_call_syntax() {
    let root = "
        import model;
        struct P {}
        impl P { fn before(p: Self) { Self::f(p); } fn f(p: Self) {} }
        struct Self {}
        impl Self { fn f(p: Self) {} }
        trait Mark { fn mark(p: Self); }
        impl Mark for model.P { fn mark(p: Self) { Self::f(p); } }
        fn test(p: P, s: Self, q: model.P, t: model.Self) {
            P::f(p); Self::f(s); defer model /* gap */ . P::f(q); model.Self::f(t,);
        }";
    let model = "
        pub struct P {} impl P { pub fn f(p: Self) {} }
        pub struct Self {} impl Self { pub fn f(p: Self) {} }";
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", root);
    sources.add_file("model.cyt", model);
    let (loaded, self_paths) = load_with_associated_paths("root.cyt", &sources).unwrap();
    let before = loaded.program;
    let mut after = before.clone();
    classify(&mut after, &self_paths);
    for (caller, type_indices, target_indices) in [
        (0, &[0][..], &[1][..]),
        (3, &[2][..], &[5][..]),
        (4, &[0, 1, 2, 3][..], &[1, 2, 5, 6][..]),
    ] {
        let original = call_paths(&before.functions[caller]);
        let classified = call_paths(&after.functions[caller]);
        assert_eq!(original.len(), target_indices.len());
        assert_eq!(classified.len(), target_indices.len());
        for (((old, new), &type_index), &function_index) in original
            .into_iter()
            .zip(classified)
            .zip(type_indices)
            .zip(target_indices)
        {
            let Expression::Constructor {
                name_span,
                variant,
                open,
                arguments: old_args,
                close: old_close,
                ..
            } = old
            else {
                panic!("{old:?}");
            };
            let Expression::Call {
                function,
                token,
                type_arguments: None,
                arguments,
                close,
            } = new
            else {
                panic!("{new:?}");
            };
            let Expression::AssociatedFunction {
                type_declaration,
                function_declaration,
                module,
                type_name,
                name,
            } = function.as_ref()
            else {
                panic!("{function:?}");
            };
            let expected_function = &before.functions[function_index];
            assert_eq!(
                *function_declaration,
                SourceDeclarationId {
                    module: expected_function.module,
                    name_span: expected_function.name.token.span,
                }
            );
            assert_eq!(
                *type_declaration,
                NamedTypeDeclId::Struct(type_index).source_id(&before)
            );
            assert_eq!(new.span(), old.span());
            assert_eq!(token.span, *open);
            assert_eq!(close, old_close);
            assert_eq!(arguments, old_args);
            assert_eq!(type_name.token.span, *name_span);
            assert_eq!(name, variant);
            if let Some(module) = module {
                assert_eq!(
                    &root[module.token.span.start..module.token.span.end],
                    "model"
                );
            }
        }
    }
}

#[test]
fn explicit_enum_paths_keep_variants_including_invalid_arguments() {
    let root = "import model;
        enum E { V(i32) }
        impl E { fn V(e: Self) {
            E::V(); E::V(true); model.E::V(); model.E::V(true);
            Self::V(e); E::<i32>::V(1);
            let x = match (e) { E::V(n) => n };
        } }";
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", root);
    sources.add_file(
        "model.cyt",
        "pub enum E { V(i32) } impl E { fn V(e: Self) {} }",
    );
    let (loaded, self_paths) = load_with_associated_paths("root.cyt", &sources).unwrap();
    let before = loaded.program;
    let mut after = before.clone();
    classify(&mut after, &self_paths);
    let original = call_paths(&before.functions[0]);
    let classified = call_paths(&after.functions[0]);
    assert_eq!(classified.len(), 6);
    for index in [0, 1, 2, 3, 5] {
        assert_eq!(classified[index], original[index]);
    }
    let Expression::Call { function, .. } = classified[4] else {
        panic!("{:?}", classified[4]);
    };
    assert!(matches!(
        function.as_ref(),
        Expression::AssociatedFunction { type_declaration, function_declaration, .. }
        if *type_declaration == NamedTypeDeclId::Enum(0).source_id(&before)
            && function_declaration.name_span == before.functions[0].name.token.span
    ));
    assert_eq!(
        after.functions[0].body.statements.last(),
        before.functions[0].body.statements.last()
    );
}

#[test]
fn trait_claims_keep_the_legacy_arity_and_privacy_checks() {
    let root = "import model; struct Score {} impl Score { fn run(p: Self) {} }
        trait Score { fn run(p: Self); }
        fn test() { Score::run(); model.Hidden::<i32>::run(); }";
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", root);
    sources.add_file("model.cyt", "trait Hidden { fn run(p: Self); }");
    let (loaded, self_paths) = load_with_associated_paths("root.cyt", &sources).unwrap();
    let mut legacy = loaded.program.clone();
    trait_paths::rewrite(&mut legacy);
    let mut classified = loaded.program;
    classify(&mut classified, &self_paths);
    assert_eq!(classified, legacy);
    let errors = analyze_for_compilation(&classified, None).err().unwrap();
    assert_eq!(
        errors
            .iter()
            .map(|error| error.message.as_str())
            .collect::<Vec<_>>(),
        [
            "duplicate trait declaration `Score`",
            "trait function call requires exactly one type argument",
            "trait `Hidden` is not public in module `model`",
        ]
    );
}

#[test]
fn contextual_self_takes_precedence_over_the_trait_named_self() {
    let source = "trait Self { fn f(p: Self); } struct P {}
        impl P { fn f(p: Self) { Self::f(p); } }
        fn outside(p: P) { Self::f(p); }";
    let (mut program, self_paths) = parse_with_recovery(source).unwrap();
    classify(&mut program, &self_paths);
    for (function, contextual) in program.functions.iter().zip([true, false]) {
        let paths = call_paths(function);
        let [Expression::Call { function, .. }] = paths.as_slice() else {
            panic!("{paths:?}");
        };
        if contextual {
            assert!(matches!(
                function.as_ref(),
                Expression::AssociatedFunction { .. }
            ));
        } else {
            assert!(matches!(
                function.as_ref(),
                Expression::TraitFunction { .. }
            ));
        }
    }
}

#[test]
fn unresolved_paths_retain_the_original_constructor_and_diagnostics() {
    let root = "import model; const Rejected: i32 = 0; struct Rejected {}
        impl Rejected { fn f(p: Self) {} }
        struct P {} enum E { V } struct Box<T> {}
        fn test() {
            P::missing(); E::missing(); model.P::missing();
            Rejected::f(); Box::f(); Box::<i32>::f(); hidden.P::f(); absent.P::f();
        }";
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", root);
    sources.add_file("model.cyt", "import hidden; pub struct P {}");
    sources.add_file(
        "hidden.cyt",
        "pub struct P {} impl P { pub fn f(p: Self) {} }",
    );
    let (loaded, self_paths) = load_with_associated_paths("root.cyt", &sources).unwrap();
    let mut classified = loaded.program.clone();
    classify(&mut classified, &self_paths);
    assert_eq!(classified, loaded.program);

    let source = "struct P {} enum E { V } fn f() { P::missing(); E::missing(); }";
    let (mut program, self_paths) = parse_with_recovery(source).unwrap();
    classify(&mut program, &self_paths);
    let point = source.find("P::").unwrap();
    let pos = source.rfind("missing").unwrap();
    assert_eq!(
        analyze_for_compilation(&program, None).err().unwrap(),
        [
            ParseDiagnostic::new("`P` is a struct, not an enum", Span::new(point, point + 1)),
            ParseDiagnostic::new("enum `E` has no variant `missing`", Span::new(pos, pos + 7)),
        ]
    );
}

#[test]
fn declaration_type_parameter_shadows_the_concrete_type_before_instantiation() {
    let source = "struct T {} impl T { fn f(value: Self) {} } fn unused<T>() { T::f(); }";
    let (mut program, self_paths) = parse_with_recovery(source).unwrap();
    let original = program.clone();
    classify(&mut program, &self_paths);
    assert_eq!(program, original);
    let start = source.find("T::").unwrap();
    assert_eq!(
        crate::validated::analyze_program(&program, None, None)
            .err()
            .unwrap(),
        [ParseDiagnostic::new(
            "cannot construct opaque type parameter `T`",
            Span::new(start, start + 1)
        )]
    );
}

#[test]
fn array_lengths_use_the_owning_modules_and_type_parameter_scopes() {
    let root = "import model;
        struct P {} impl P { fn size() -> i32 { return 1; } }
        struct Owned { values: [u8; P::size()] }
        struct Generic<P> { values: [u8; P::size()] }
        enum Tagged<P> { Values([u8; P::size()]) }
        fn generic<P>(values: [u8; P::size()]) {
            let nested = fn() -> i32 { let a: [u8; P::size()] = [1]; return 0; };
        }
        fn value_only(P: i32, values: [u8; P::size()]) {}
        fn qualified<P>(values: [u8; model.P::size()]) {}";
    let model = "pub struct P {} impl P { pub fn size() -> i32 { return 2; } }
        struct Owned { values: [u8; P::size()] }";
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", root);
    sources.add_file("model.cyt", model);
    let (loaded, self_paths) = load_with_associated_paths("root.cyt", &sources).unwrap();
    let mut program = loaded.program;
    classify(&mut program, &self_paths);
    let lengths = &program
        .const_syntax
        .as_ref()
        .unwrap()
        .array_length_expressions;
    let expected = [Some(0), None, None, None, None, Some(0), Some(1), Some(1)];
    assert_eq!(lengths.len(), expected.len());
    for (expression, expected) in lengths.values().zip(expected) {
        if let Some(expected) = expected {
            let Expression::Call { function, .. } = expression else {
                panic!("{expression:?}");
            };
            let owner = program
                .functions
                .iter()
                .find(|function| {
                    function.module == ModuleId(expected) && function.name.value == "size"
                })
                .unwrap();
            assert!(matches!(
                function.as_ref(),
                Expression::AssociatedFunction { type_declaration, function_declaration, .. }
                if type_declaration.module == ModuleId(expected)
                    && function_declaration.name_span == owner.name.token.span
            ));
        } else {
            assert!(
                matches!(expression, Expression::Constructor { .. }),
                "{expression:?}"
            );
        }
    }
}

#[test]
fn self_type_copies_keep_the_original_impl_headers_array_length_environment() {
    let source = "const N: i32 = 1;
        struct P {} impl P { fn size() -> i32 { return 1; } }
        struct Box<T> {}
        trait Mark { fn mark(N: i32, p: Self); }
        impl Mark for Box<[u8; N]> { fn mark(N: i32, p: Self) {} }
        impl Box<[u8; P::size()]> { fn ignored(p: Self) {} }";
    let (mut program, self_paths) = parse_with_recovery(source).unwrap();
    let before = program
        .const_syntax
        .as_ref()
        .unwrap()
        .array_length_expressions
        .clone();
    classify(&mut program, &self_paths);
    assert_eq!(
        program
            .const_syntax
            .as_ref()
            .unwrap()
            .array_length_expressions,
        before
    );
    let preparation = const_eval::prepare(&program);
    assert!(
        preparation.diagnostics.is_empty(),
        "{:?}",
        preparation.diagnostics
    );
    assert_eq!(
        preparation
            .facts
            .array_lengths
            .values()
            .copied()
            .collect::<Vec<_>>(),
        [Some(1), None]
    );
}

#[test]
fn constant_uses_of_matched_paths_are_rejected_at_the_callee() {
    for (body, path) in [
        ("const N: i32 = P::size();", "P::size"),
        ("struct Container { a: [i32; P::size()] }", "P::size"),
        ("const fn len() -> i32 { return P::size(); }", "P::size"),
        (
            "impl P { fn f(p: Self, a: [i32; Self::size()]) {} }",
            "Self::size",
        ),
    ] {
        let source = format!("struct P {{}} impl P {{ fn size() -> i32 {{ return 1; }} }} {body}");
        let (mut program, self_paths) = parse_with_recovery(&source).unwrap();
        classify(&mut program, &self_paths);
        let errors = const_eval::prepare(&program).diagnostics;
        let [error] = errors.as_slice() else {
            panic!("{source}: {errors:?}");
        };
        assert_eq!(
            error.message,
            "constant expressions require a direct const function call"
        );
        assert_eq!(error.span, span_of(&source, path));
    }
}

#[test]
fn unmatched_constant_path_and_parse_depth_keep_the_existing_diagnostics() {
    let source = "struct P {} const N: i32 = P::missing();";
    let (mut program, self_paths) = parse_with_recovery(source).unwrap();
    classify(&mut program, &self_paths);
    let errors = const_eval::prepare(&program).diagnostics;
    let [error] = errors.as_slice() else {
        panic!("{errors:?}");
    };
    assert_eq!(
        error.message,
        "expression is not allowed in a constant context"
    );
    assert_eq!(error.span, span_of(source, "P::missing()"));

    let source = format!(
        "struct P {{}} impl P {{ fn f() -> i32 {{ return 1; }} }}
         const N: i32 = {}P::f(){};",
        "(".repeat(40),
        ")".repeat(40)
    );
    let mut parser = crate::parser::Parser::new(crate::lexer::Lexer::new(source.clone()));
    parser.parse_program();
    parser
        .diagnostics
        .sort_by_key(|diagnostic| diagnostic.span.start);
    let [error] = parser.diagnostics.as_slice() else {
        panic!("{:?}", parser.diagnostics);
    };
    assert_eq!(
        error.message,
        "constant syntax exceeds the depth limit of 32"
    );
    assert_eq!(
        parse_with_recovery(&source).unwrap_err(),
        parser.diagnostics
    );
}

fn analyze_associated_paths(
    root: &str,
    support: &[(&str, &str)],
) -> Result<SemanticModel, Vec<ParseDiagnostic>> {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", root);
    for &(path, source) in support {
        sources.add_file(path, source);
    }
    let (loaded, _) = crate::modules::load_for_compilation("main.cyt", &sources).unwrap();
    let checked = Import::resolve(&loaded.program.imports, ModuleId(0), "std")
        .filter(|id| loaded.sources.files()[id.0].display_path == "<cytlus:std>")
        .map(|standard_module| CheckedOperations {
            standard_module,
            helper_module: None,
        });
    analyze_for_compilation(&loaded.program, checked)
}

#[test]
fn associated_call_arity_and_explicit_argument_diagnostics_match_ordinary_calls() {
    for generic in ["", "struct Template<T> {}"] {
        for (arguments, marked, expected) in [
            (
                "&mut p",
                "read",
                "`read` takes 2 argument(s) but 1 were supplied",
            ),
            (
                "missing",
                "read",
                "`read` takes 2 argument(s) but 1 were supplied",
            ),
            (
                "p, 0",
                "p",
                "reference parameter requires an explicit reference argument with matching access",
            ),
            ("&p, false", "false", "expected `i32`, found `bool`"),
        ] {
            for (declaration, callee) in [
                (
                    "impl Point { fn read(p: &Self, n: i32) -> i32 { return n; } }",
                    "Point::read",
                ),
                ("fn read(p: &Point, n: i32) -> i32 { return n; }", "read"),
            ] {
                let prefix = format!(
                    "{generic} struct Point {{}} {declaration} fn check() {{ let mut p = Point {{}}; "
                );
                let call = format!("{callee}({arguments});");
                let source = format!("{prefix}{call} }}");
                let argument_span = |text: &str| {
                    let start = prefix.len() + call.find(text).unwrap();
                    Span::new(start, start + text.len())
                };
                let mut diagnostics = vec![ParseDiagnostic::new(expected, argument_span(marked))];
                if arguments == "missing" {
                    diagnostics.push(ParseDiagnostic::new(
                        "undefined variable `missing`",
                        argument_span("missing"),
                    ));
                }
                assert_eq!(
                    analyze_associated_paths(&source, &[]).err().unwrap(),
                    diagnostics,
                    "{source}"
                );
            }
        }
    }
}

#[test]
fn associated_calls_use_the_selected_signature_for_references_and_return_types() {
    let source = "
        struct Point {}
        impl Point {
            fn make() -> Self { return Point {}; }
            fn read(p: &Self) -> i32 { return 42; }
            fn forward(p: &Self) -> i32 { return Self::read(&p); }
        }
        fn read() -> bool { return false; }
        fn check() -> i32 {
            let p = Point::make();
            return Point::forward(&p);
        }";
    for generic in ["", "struct Template<T> {}"] {
        let source = format!("{generic}{source}");
        let model = analyze_associated_paths(&source, &[]);
        assert!(model.is_ok(), "{:?}", model.err());
        let wrong_return = source.replace("fn check() -> i32", "fn check() -> bool");
        assert_eq!(
            analyze_associated_paths(&wrong_return, &[]).err().unwrap(),
            [ParseDiagnostic::new(
                "expected `bool`, found `i32`",
                span_of(&wrong_return, "Point::forward(&p)"),
            )]
        );
    }
}

#[test]
fn associated_calls_check_type_and_function_visibility_from_the_caller() {
    let source = "
        import support;
        trait Inspect { fn inspect(); }
        impl Inspect for support.Point { fn inspect() { Self::read(absent); } }
        fn check() {
            support.Hidden::visible(unknown);
            support.Point::read(missing);
            support.Point::visible();
        }";
    let support = "
        enum Hidden { V }
        impl Hidden { pub fn visible() {} }
        pub struct Point {}
        impl Point { fn read(p: &Self, n: i32) {} pub fn visible() {} }";
    for generic in ["", "struct Template<T> {}"] {
        let source = format!("{source}{generic}");
        let read_span = |call: &str| {
            let start = source.find(call).unwrap() + call.find("read").unwrap();
            Span::new(start, start + "read".len())
        };
        let private_read = "function `read` is not public in module `support`";
        assert_eq!(
            analyze_associated_paths(&source, &[("support.cyt", support)])
                .err()
                .unwrap(),
            [
                ParseDiagnostic::new(private_read, read_span("Self::read(absent)")),
                ParseDiagnostic::new("undefined variable `absent`", span_of(&source, "absent"),),
                ParseDiagnostic::new(
                    "enum `Hidden` is not public in module `support`",
                    span_of(&source, "support.Hidden"),
                ),
                ParseDiagnostic::new("undefined variable `unknown`", span_of(&source, "unknown"),),
                ParseDiagnostic::new(private_read, read_span("support.Point::read(missing)")),
                ParseDiagnostic::new("undefined variable `missing`", span_of(&source, "missing"),),
            ]
        );
    }
}

#[test]
fn associated_call_plans_capture_explicit_values_and_reference_places_in_order() {
    use crate::types::{EvaluationPlan, OperandCapture, ReferenceAccess};

    let source = "
        struct Point { x: i32 }
        impl Point { fn update(first: Self, other: &mut Self, n: i32, tail: i32) {} }
        extern \"C\" fn trace(n: i32) -> i32;
        fn first() -> Point { return Point { x: trace(0) }; }
        fn idx() -> i32 { return trace(1); }
        fn next() -> i32 { return trace(2); }
        fn last() -> i32 { return trace(3); }
        fn check(points: &mut [Point; 2]) {
            Point::update(first(), &mut points[idx()], next(), last());
        }";
    let model = analyze_associated_paths(source, &[]).unwrap_or_else(|e| panic!("{e:?}"));
    let call = "Point::update(first(), &mut points[idx()], next(), last())";
    let call_span = span_of(source, call);
    let argument_span = |text: &str| {
        let start = call_span.start + call.find(text).unwrap();
        Span::new(start, start + text.len())
    };
    let place = argument_span("points[idx()]");
    let reference = argument_span("&mut points[idx()]");
    let [EvaluationPlan::OrderedValues { captures }] = model.evaluation_plans_at(call_span) else {
        panic!("missing ordered values for {call}");
    };
    assert_eq!(
        captures
            .iter()
            .map(OperandCapture::operand)
            .collect::<Vec<_>>(),
        [argument_span("first()"), reference, argument_span("next()")]
    );
    assert!(matches!(
        captures.as_slice(),
        [
            OperandCapture::Value {
                call_operand: None,
                ..
            },
            OperandCapture::ReferenceAddress {
                access: ReferenceAccess::Mutable,
                call_operand: None,
                ..
            },
            OperandCapture::Value {
                call_operand: None,
                ..
            }
        ]
    ));
    let [EvaluationPlan::ReferencePlace { anchors, .. }] = model.evaluation_plans_at(reference)
    else {
        panic!("missing reference place for {call}");
    };
    assert_eq!(anchors.len(), 1);
    assert_eq!(anchors[0].anchor.access, place);
}

#[test]
fn associated_calls_check_reference_places_reborrows_and_moves() {
    let source = "
        struct Point { x: i32, y: i32 }
        impl Point {
            fn touch(p: &mut Self, other: &Self) {}
            fn fields(x: &mut i32, y: &i32) {}
        }
        fn check(p: &mut Point, other: &Point) {
            Point::touch(&mut p, &other);
            Point::touch(&mut p, &other);
            Point::fields(&mut p.x, &p.y);
        }";
    let accepted = analyze_associated_paths(source, &[]);
    assert!(accepted.is_ok(), "{:?}", accepted.err());
    let overlapping = source.replace("&other);", "&p);");
    let expected = overlapping
        .match_indices("&p)")
        .map(|(start, _)| {
            ParseDiagnostic::new(
                "overlapping reference arguments are not allowed when either is mutable",
                Span::new(start, start + "&p".len()),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        analyze_associated_paths(&overlapping, &[]).err().unwrap(),
        expected
    );

    let moved = "
        #[move] struct Handle {}
        impl Handle { fn consume(h: Self) {} }
        fn check(h: Handle) { Handle::consume(h); Handle::consume(h); }";
    let reused = moved.rfind("(h)").unwrap() + 1;
    assert_eq!(
        analyze_associated_paths(moved, &[]).err().unwrap(),
        [ParseDiagnostic::new(
            "use of moved value",
            Span::new(reused, reused + 1)
        )]
    );
}

#[test]
fn associated_calls_in_cleanups_protect_bindings_and_reject_propagation() {
    let template = "
        import std;
        #[move] struct Handle {}
        impl Handle {
            fn read(h: &Self) {}
            fn consume(h: Self) {}
            fn record(n: i32) {}
        }
        fn check(h: Handle, result: std.Result<i32, i32>) -> std.Result<i32, i32> {
            CLEANUP
            return result;
        }";
    let analyze = |source: &str| {
        let mut modules = InMemoryModuleSource::new();
        modules.add_file("main.cyt", source);
        let (mut loaded, standard) =
            crate::modules::load_for_compilation("main.cyt", &modules).unwrap();
        let checked =
            standard.map(|standard| crate::checked_operations::attach(&mut loaded, standard));
        crate::validated::analyze_program(&loaded.program, checked, None).map(|_| ())
    };
    for keyword in ["defer", "errdefer"] {
        let registered = format!("{keyword} Handle::read(&h);");
        let accepted = analyze(&template.replace("CLEANUP", &registered));
        assert!(accepted.is_ok(), "{keyword}: {:?}", accepted.err());

        let moved = template.replace("CLEANUP", &format!("{registered} Handle::consume(h);"));
        let consumed = moved.find("(h);").unwrap() + 1;
        assert_eq!(
            analyze(&moved).unwrap_err(),
            [ParseDiagnostic::new(
                format!("cannot move a value protected by {keyword}"),
                Span::new(consumed, consumed + 1),
            )]
        );

        let propagated =
            template.replace("CLEANUP", &format!("{keyword} Handle::record(result?);"));
        assert_eq!(
            analyze(&propagated).unwrap_err(),
            [ParseDiagnostic::new(
                format!("postfix `?` is not allowed inside `{keyword}`"),
                span_of(&propagated, "?"),
            )]
        );
    }
}
