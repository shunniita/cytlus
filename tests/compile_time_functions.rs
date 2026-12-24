use cytlus::{CompileInput, TargetProfile, compile_with_profile};

fn diagnostics(source: &str) -> Vec<cytlus::diagnostic::Diagnostic> {
    compile_with_profile(
        CompileInput {
            source_name: "declarations.cyt",
            source,
        },
        TargetProfile::Freestanding,
    )
    .unwrap_err()
    .diagnostics
}

#[test]
fn unused_initializers_report_evaluation_errors_in_both_apis_and_profiles() {
    use cytlus::{compile_program, modules::InMemoryModuleSource};
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        for (source, message) in [
            ("const N: i8 = 127i8 + 1i8;", "constant evaluation overflow"),
            (
                "const fn f(n: i32) -> i32 { return 1 / n; } const N: i32 = f(0);",
                "constant evaluation division by zero",
            ),
            (
                "const A: i32 = B; const B: i32 = A;",
                "cyclic constant dependency",
            ),
            (
                "const fn f() -> i32 { return if true { 1 } else { f() }; }",
                "cyclic constant dependency",
            ),
        ] {
            let single = compile_with_profile(
                CompileInput {
                    source_name: "bad.cyt",
                    source,
                },
                profile,
            )
            .unwrap_err();
            let mut sources = InMemoryModuleSource::new();
            sources.add_file("main.cyt", source);
            let modules = compile_program("main.cyt", &sources, profile).unwrap_err();
            for errors in [&single.diagnostics, &modules.diagnostics] {
                assert!(
                    errors.iter().any(|d| d.message.contains(message)),
                    "{source}: {errors:?}"
                );
                assert!(
                    !errors
                        .iter()
                        .any(|d| d.message.contains("not yet implemented")),
                    "{errors:?}"
                );
            }
        }
    }
}

#[test]
fn invalid_array_lengths_report_the_original_expression_in_both_apis_and_profiles() {
    use cytlus::{compile_program, modules::InMemoryModuleSource};
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        for (expression, message) in [
            ("true", "array length must be an integer"),
            ("(0)", "an array type cannot declare zero elements"),
            ("-1", "array length must be positive"),
            (
                "(9223372036854775808u64)",
                "array length cannot exceed i64::MAX",
            ),
            ("2147483647 + 1", "constant evaluation overflow"),
        ] {
            let source = format!("struct S {{ a: [u8; {expression}] }}");
            let single = compile_with_profile(
                CompileInput {
                    source_name: "length.cyt",
                    source: &source,
                },
                profile,
            )
            .unwrap_err();
            let mut sources = InMemoryModuleSource::new();
            sources.add_file("main.cyt", "import support;");
            sources.add_file("support.cyt", &source);
            let modules = compile_program("main.cyt", &sources, profile).unwrap_err();
            assert_eq!(
                single.diagnostics.len(),
                1,
                "{source}: {:?}",
                single.diagnostics
            );
            assert_eq!(
                modules.diagnostics.len(),
                1,
                "{source}: {:?}",
                modules.diagnostics
            );
            assert_eq!(single.diagnostics[0].message, message);
            assert_eq!(modules.diagnostics[0].message, message);
            let span = single.diagnostics[0].span;
            let expected = expression;
            assert_eq!(&source[span.start..span.end], expected);
            let (file, local) = modules.sources.locate(modules.diagnostics[0].span);
            assert!(file.display_path.ends_with("support.cyt"));
            assert_eq!(&file.source[local.start..local.end], expected);
        }
    }
}

#[test]
fn constant_expressions_check_unselected_branches_and_operand_types() {
    for (source, message, offending) in [
        (
            "const N: i32 = if true { 6 } else { missing };",
            "undefined name `missing`",
            "missing",
        ),
        (
            "const N: i32 = if true { 6 } else { 1 / 0 };",
            "division by zero",
            "0",
        ),
        (
            "const N: i32 = if true { 6 } else { false };",
            "expected `i32`, found `bool`",
            "false",
        ),
        (
            "const fn f() -> bool { return false && (1i8 == 2u8); }",
            "expected `i8`, found `u8`",
            "==",
        ),
        ("const N: u8 = -1;", "unary `-` does not accept `u8`", "1"),
    ] {
        let errors = diagnostics(source);
        assert!(
            errors
                .iter()
                .any(|d| d.message.contains(message)
                    && &source[d.span.start..d.span.end] == offending),
            "{source}: {errors:?}"
        );
        assert!(
            !errors
                .iter()
                .any(|d| d.message.contains("not yet implemented")),
            "{errors:?}"
        );
    }
}

#[test]
fn constant_calls_keep_argument_rules_and_lexical_shadowing() {
    for (source, message, offending) in [
        (
            "const fn f(n: i8) -> i8 { return n; } const N: i8 = f(true);",
            "expected `i8`, found `bool`",
            "true",
        ),
        (
            "const fn f(n: i8) -> i8 { return n; } const N: i8 = f();",
            "`f` takes 1 argument(s) but 0 were supplied",
            "f",
        ),
        (
            "const fn f(n: i8) -> i8 { return n; } const fn g(f: i8) -> i8 { return f(1); }",
            "`f` is a variable, not a function",
            "f",
        ),
        (
            "const N: bool = if true { let n = false in n } else { n };",
            "undefined name `n`",
            "n",
        ),
        (
            "const fn f() -> i32 { return 1; } const fn g() -> i32 { return if true { let f = 1 in f() } else { 0 }; }",
            "`f` is a variable, not a function",
            "f",
        ),
    ] {
        let errors = diagnostics(source);
        assert_eq!(errors.len(), 1, "{source}: {errors:?}");
        assert_eq!(errors[0].message, message, "{source}");
        assert_eq!(&source[errors[0].span.start..errors[0].span.end], offending);
    }
}

#[test]
fn unused_constant_bodies_refuse_unsupported_syntax_and_nonconstant_calls() {
    for source in [
        "fn ordinary() -> i32 { return 1; } const fn unused() -> i32 { return ordinary(); }",
        "extern \"C\" fn external() -> i32; const fn unused() -> i32 { return external(); }",
        "fn generic<T>(n: T) -> T { return n; } const fn unused() -> i32 { return generic<i32>(1); }",
        "const N: i32 = if true { 1 } else { wrapping_add(1, 2) };",
        "const N: i32 = if true { 1 } else { 1 as i32 };",
        "const N: i32 = if true { 1 } else { [1, 2][0] };",
        "const N: bool = false && (1.0 == 2.0);",
        "const fn f() -> i32 { return 1; } const N: i32 = f;",
    ] {
        let errors = diagnostics(source);
        assert!(!errors.is_empty(), "{source}");
        assert!(
            !errors
                .iter()
                .any(|d| d.message.contains("not yet implemented")),
            "{source}: {errors:?}"
        );
    }
}

#[test]
fn invalid_dependencies_do_not_produce_secondary_errors_or_partial_ir() {
    for source in [
        "const BAD: f64 = 1.0; const N: i32 = BAD;",
        "const fn bad() -> f64 { return 1.0; } const N: i32 = bad();",
    ] {
        let errors = diagnostics(source);
        assert_eq!(errors.len(), 1, "{source}: {errors:?}");
        assert!(
            errors[0]
                .message
                .ends_with("must be a concrete integer or bool")
        );
    }
}

#[test]
fn a_rejected_declaration_inside_a_typed_expression_reports_only_its_cause() {
    let function = (
        "const fn bad(n: u32) -> u32 { let m = n; return m; }",
        "const function body must contain a single return expression",
        "let",
    );
    let constant = (
        "const BAD: f64 = 1.0;",
        "constant type must be a concrete integer or bool",
        "f64",
    );
    for (declaration, message, offending, condition) in [
        (function.0, function.1, function.2, "bad(1) == 2u32"),
        (function.0, function.1, function.2, "true && bad(1) == 2u32"),
        (constant.0, constant.1, constant.2, "BAD"),
    ] {
        for expression in [
            format!("if ({condition}) {{ 4 }} else {{ 8 }}"),
            format!("if (true) {{ let c = {condition} in 4 }} else {{ 8 }}"),
            format!("1 + if (true) {{ if ({condition}) {{ 1 }} else {{ 2 }} }} else {{ 3 }}"),
        ] {
            for source in [
                format!("{declaration} const N: i32 = {expression}; fn main() {{}}"),
                format!("{declaration} fn f(x: &[u8; {expression}]) {{}} fn main() {{}}"),
                format!(
                    "import alloc; {declaration} fn f() {{ alloc.fixed({expression}); }} fn main() {{}}"
                ),
            ] {
                let actual: Vec<_> = diagnostics(&source)
                    .into_iter()
                    .map(|d| (d.message, source[d.span.start..d.span.end].to_owned()))
                    .collect();
                assert_eq!(
                    actual,
                    [(message.to_owned(), offending.to_owned())],
                    "{source}"
                );
            }
        }
    }
}

#[test]
fn unsupported_constant_types_are_diagnosed_at_the_type() {
    let source = "const N: f64 = 1.0;";
    let errors = diagnostics(source);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(
        errors[0].message,
        "constant type must be a concrete integer or bool"
    );
    assert_eq!(&source[errors[0].span.start..errors[0].span.end], "f64");
}

#[test]
fn const_function_declarations_check_signature_and_body_without_evaluating() {
    for (source, message, offending) in [
        (
            "const fn f<T>(n: T) -> i32 { return 1; }",
            "const functions cannot have type parameters",
            "T",
        ),
        (
            "const fn f(n: &i32) -> i32 { return 1; }",
            "const function parameter type must be a concrete integer or bool",
            "&i32",
        ),
        (
            "const fn f(_: i32) -> i32 { return 1; }",
            "const function parameters must be named bindings",
            "_",
        ),
        (
            "const fn f() { return 1; }",
            "const functions require an explicit integer or bool return type",
            "f",
        ),
        (
            "const fn f() -> f32 { return 1.0; }",
            "const function return type must be a concrete integer or bool",
            "f32",
        ),
        (
            "const fn f() -> i32 { let n = 1; return n; }",
            "const function body must contain a single return expression",
            "let",
        ),
        (
            "const fn f() -> i32 {}",
            "const function body must contain a single return expression",
            "{",
        ),
    ] {
        let errors = diagnostics(source);
        assert!(
            errors
                .iter()
                .any(|d| d.message == message && &source[d.span.start..d.span.end] == offending),
            "{source}: {errors:?}"
        );
        assert!(
            !errors
                .iter()
                .any(|d| d.message.contains("not yet implemented")),
            "{errors:?}"
        );
    }
}

#[test]
fn constant_conflicts_report_the_later_declaration_once_in_both_routes() {
    for prefix in ["", "fn id<T>(n: T) -> T { return n; } "] {
        for other in [
            "fn N() {}",
            "struct N {}",
            "enum N { Value }",
            "extern \"C\" fn N();",
            "const N: i32 = 2;",
        ] {
            for (first, last) in [("const N: i32 = 1;", other), (other, "const N: i32 = 1;")] {
                let source = format!("{prefix}{first} {last}");
                let errors = diagnostics(&source);
                assert_eq!(errors.len(), 1, "{source}: {errors:?}");
                assert!(errors[0].message.contains("`N`"), "{source}: {errors:?}");
                assert_eq!(
                    errors[0].span.start,
                    prefix.len() + first.len() + 1 + last.find('N').unwrap(),
                    "{source}: {errors:?}"
                );
            }
        }
    }
}

#[test]
fn declaration_errors_remain_independent_and_are_not_reported_twice() {
    let source =
        "const str: f32 = 1.0; const str: bool = true; const fn auto(mut n: i32, n: i32) -> i32 {}";
    let errors = diagnostics(source);
    for (message, count) in [
        (
            "reserved type name `str` cannot be used as a constant name",
            1,
        ),
        ("duplicate constant declaration `str`", 1),
        ("constant type must be a concrete integer or bool", 1),
        (
            "`auto` is a C keyword and cannot be used as a function name",
            1,
        ),
        ("mutable parameter is unsupported", 1),
        ("duplicate parameter declaration `n`", 1),
        (
            "const function body must contain a single return expression",
            1,
        ),
    ] {
        assert_eq!(
            errors.iter().filter(|d| d.message == message).count(),
            count,
            "{errors:?}"
        );
    }
    assert_eq!(errors.len(), 7, "{errors:?}");
}

#[test]
fn every_supported_scalar_signature_compiles_through_the_public_api() {
    for ty in ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "bool"] {
        let argument = if ty == "bool" { "false" } else { "0" };
        let source = format!(
            "const VALUE: {ty} = later({argument}); const fn later(n: {ty}) -> {ty} {{ return n; }} #[export] fn call_later(n: {ty}) -> {ty} {{ return later(n); }}"
        );
        let c = compile_with_profile(
            CompileInput {
                source_name: "scalar.cyt",
                source: &source,
            },
            TargetProfile::Freestanding,
        )
        .unwrap();
        assert!(c.contains("later("), "{source}: {c}");
    }
}

#[test]
fn import_name_conflicts_keep_the_original_file_location() {
    use cytlus::{compile_program, modules::InMemoryModuleSource};
    for generic in ["", "fn id<T>(n: T) -> T { return n; }"] {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "main.cyt",
            format!("import support; {generic} const support: i32 = 1;"),
        );
        sources.add_file("support.cyt", "const support: i32 = 2;");
        let failure =
            compile_program("main.cyt", &sources, TargetProfile::Freestanding).unwrap_err();
        assert_eq!(failure.diagnostics.len(), 1, "{:?}", failure.diagnostics);
        let error = &failure.diagnostics[0];
        assert_eq!(
            error.message,
            "constant name `support` conflicts with imported module name `support`"
        );
        let (file, local) = failure.sources.locate(error.span);
        assert!(file.display_path.ends_with("main.cyt"));
        assert_eq!(&file.source[local.start..local.end], "support");
    }
}

#[test]
fn runtime_constants_use_the_public_pipeline() {
    let source = "const N: i32 = twice(21); const fn twice(n: i32) -> i32 { return n + n; } fn main() -> i32 { return N - twice(21); }";
    let c = compile_with_profile(
        CompileInput {
            source_name: "runtime.cyt",
            source,
        },
        TargetProfile::Hosted,
    )
    .unwrap();
    assert!(c.contains("42"), "{c}");
    assert!(c.contains("twice"), "{c}");
}

#[test]
fn constants_keep_their_declared_c_scalar_type_and_extreme_literal_spelling() {
    let source = "const LOW: i64 = -9223372036854775808i64; const HIGH: u64 = 18446744073709551615u64; const SMALL: i8 = -7; const YES: bool = true; #[export] fn low() -> i64 { return LOW; } #[export] fn high() -> u64 { return HIGH; } #[export] fn small() -> i8 { return SMALL; } #[export] fn yes() -> bool { return YES; }";
    let c = compile_with_profile(
        CompileInput {
            source_name: "values.cyt",
            source,
        },
        TargetProfile::Freestanding,
    )
    .unwrap();
    for expected in [
        "((i64)(INT64_MIN))",
        "((u64)(UINT64_C(18446744073709551615)))",
        "((i8)(-7))",
        "((bool)(true))",
    ] {
        assert!(c.contains(expected), "missing {expected}: {c}");
    }
    for name in ["LOW", "HIGH", "SMALL", "YES"] {
        assert!(!c.contains(name), "{c}");
    }
}

#[test]
fn runtime_local_parameter_and_let_in_bindings_shadow_constants() {
    for source in [
        "const N: i32 = 42; fn f(N: i32) -> i32 { return N; }",
        "const N: i32 = 42; fn f() -> i32 { let mut N: i32 = 1; N = 2; return N; }",
        "const N: i32 = 42; fn f() -> i32 { return if true { let N = 2 in N } else { 0 }; }",
        "const N: i32 = 42; fn f<T>(N: i32, x: T) -> i32 { return N; } fn use_it() -> i32 { return f::<bool>(1, false); }",
    ] {
        let c = compile_with_profile(
            CompileInput {
                source_name: "shadow.cyt",
                source,
            },
            TargetProfile::Freestanding,
        )
        .unwrap();
        assert!(!c.contains("42"), "{source}: {c}");
    }
    let errors = diagnostics("const N: i32 = 42; fn f() { let N: i32 = N; }");
    assert!(
        errors
            .iter()
            .any(|d| d.message.contains("before") || d.message.contains("initializ")),
        "{errors:?}"
    );
}

#[test]
fn constants_cannot_be_assigned_or_borrowed_in_any_body_kind() {
    for generic in ["", "fn id<T>(x: T) -> T { return x; }"] {
        for (body, message) in [
            ("N = 1;", "cannot assign to constant `N`"),
            ("N += 1;", "cannot assign to constant `N`"),
            (
                "let mut x = 1; (N, x) = (1, 2);",
                "cannot assign to constant `N`",
            ),
            ("read(&N);", "cannot borrow constant `N`"),
            ("write(&mut N);", "cannot borrow constant `N`"),
            (
                "let f = fn() -> i32 { N = 1; return 0; };",
                "cannot assign to constant `N`",
            ),
        ] {
            let source = format!(
                "const N: i32 = 42; fn read(n: &i32) {{}} fn write(n: &mut i32) {{}} {generic} fn f() {{ {body} }}"
            );
            let errors = diagnostics(&source);
            assert!(
                errors.iter().any(|d| d.message == message),
                "{source}: {errors:?}"
            );
            assert!(
                !errors.iter().any(|d| d.message.contains("undefined")),
                "{source}: {errors:?}"
            );
        }
    }
}

#[test]
fn failed_preparation_keeps_independent_runtime_diagnostics_in_both_pipelines() {
    for generic in ["", "fn id<T>(x: T) -> T { return x; }"] {
        let source = format!(
            "const N: i8 = 127i8 + 1i8; struct S {{ data: [u8; false] }} {generic} fn f() -> bool {{ return 1i32; }}"
        );
        let errors = diagnostics(&source);
        for message in [
            "constant evaluation overflow",
            "array length must be an integer",
            "expected `bool`, found `i32`",
        ] {
            assert_eq!(
                errors
                    .iter()
                    .filter(|d| d.message.contains(message))
                    .count(),
                1,
                "{source}: {errors:?}"
            );
        }
    }
}

#[test]
fn computed_lengths_reach_ordinary_generic_and_closure_signatures() {
    for source in [
        "const N: i32 = 2; fn same(x: [i32; N]) -> [i32; 1 + 1] { return x; } fn use_it() -> i32 { return same([1, 2])[1]; }",
        "const N: i32 = 2; struct Box<T> { values: [T; N] } fn count<T>(x: Box<T>) -> i32 { return N; } fn use_it() -> i32 { return count::<i32>(Box::<i32> { values: [1, 2] }); }",
        "const N: i32 = 2; fn same<T>(x: [T; N]) -> [T; N] { return x; } fn use_it() -> i32 { return same::<i32>([1, 2])[0]; }",
        "const N: i32 = 2; fn use_it() -> i32 { let f = fn(x: [i32; N]) -> i32 { return x[0] + N; }; return f([1, 2]); }",
    ] {
        compile_with_profile(
            CompileInput {
                source_name: "arrays.cyt",
                source,
            },
            TargetProfile::Freestanding,
        )
        .unwrap();
    }
}

#[test]
fn module_constants_use_definition_scope_and_do_not_keep_ctfe_only_functions() {
    use cytlus::{compile_program, modules::InMemoryModuleSource};
    for generic in ["", "fn id<T>(x: T) -> T { return x; }"] {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "main.cyt",
            format!("import support; {generic} #[export] fn f() -> i32 {{ return support.N; }}"),
        );
        sources.add_file("support.cyt", "const PRIVATE: i32 = 21; const fn helper(n: i32) -> i32 { return n + n; } pub const fn runtime(n: i32) -> i32 { return helper(n); } pub const N: i32 = runtime(PRIVATE);");
        let c = compile_program("main.cyt", &sources, TargetProfile::Freestanding).unwrap();
        assert!(c.contains("((i32)(42))"), "{c}");
        assert!(
            !c.contains("helper") && !c.contains("runtime") && !c.contains("cytlus_checked_add"),
            "{c}"
        );
        sources.add_file(
            "main.cyt",
            format!(
                "import support; {generic} #[export] fn f(n: i32) -> i32 {{ return support.runtime(n); }}"
            ),
        );
        let c = compile_program("main.cyt", &sources, TargetProfile::Freestanding).unwrap();
        assert!(c.contains("helper") && c.contains("runtime"), "{c}");
        for body in [
            "return support.PRIVATE;",
            "support.N = 0; return 0;",
            "read(&support.N); return 0;",
        ] {
            sources.add_file(
                "main.cyt",
                format!(
                    "import support; {generic} fn read(n: &i32) {{}} fn f() -> i32 {{ {body} }}"
                ),
            );
            let failure =
                compile_program("main.cyt", &sources, TargetProfile::Freestanding).unwrap_err();
            assert_eq!(
                failure.diagnostics.len(),
                1,
                "{body}: {:?}",
                failure.diagnostics
            );
            assert!(
                failure.diagnostics[0].message.contains("not public")
                    || failure.diagnostics[0].message.contains("constant `N`"),
                "{failure:?}"
            );
        }
    }
}

#[test]
fn generic_instances_and_closures_keep_constant_uses_out_of_captures() {
    use cytlus::{
        lexer::Lexer,
        parser::Parser,
        types::{BodyId, BodyOwner, FunctionId},
        validated::validate_program,
    };
    let source = "const N: i32 = 42; fn make<T>(x: T) -> i32 { let f = fn() -> i32 { return N; }; return f(); } #[export] fn use_it() -> i32 { return make::<bool>(false) + make::<i32>(1); }";
    let mut parser = Parser::new(Lexer::new(source.into()));
    let program = parser.parse_program();
    let validated = validate_program(&program).unwrap();
    for owner in [
        BodyOwner::Declaration(FunctionId(0)),
        BodyOwner::Concrete(FunctionId(2)),
        BodyOwner::Concrete(FunctionId(3)),
    ] {
        let parent = BodyId::Function(owner);
        let parent_analysis = validated.body_analysis(parent).unwrap();
        let child = parent_analysis.children[0].1;
        let child_analysis = validated.body_analysis(child).unwrap();
        assert!(
            child_analysis.captures.is_empty(),
            "{owner:?}: {child_analysis:?}"
        );
        assert!(
            child_analysis
                .expression_types
                .iter()
                .any(|(site, _)| &source[site.start..site.end] == "N")
        );
    }
    let c = compile_with_profile(
        CompileInput {
            source_name: "bodies.cyt",
            source,
        },
        TargetProfile::Freestanding,
    )
    .unwrap();
    assert_eq!(c.matches("((i32)(42))").count(), 2, "{c}");
}

#[test]
fn literal_array_arguments_to_closures_keep_the_value_plan_without_const_syntax() {
    let source =
        "fn use_it() -> i32 { let f = fn(x: [i32; 2]) -> i32 { return x[0]; }; return f([1, 2]); }";
    compile_with_profile(
        CompileInput {
            source_name: "array.cyt",
            source,
        },
        TargetProfile::Freestanding,
    )
    .unwrap();
}

#[test]
fn constant_functions_keep_runtime_direct_targets_and_checked_arithmetic() {
    use cytlus::{
        diagnostic::Span, lexer::Lexer, parser::Parser, types::FunctionId,
        validated::validate_program,
    };
    let source = "extern \"C\" fn observe() -> i32; const fn divide(n: i32) -> i32 { return 20 / n; } #[export] fn runtime() -> i32 { return divide(observe()) + divide(2); }";
    let mut parser = Parser::new(Lexer::new(source.into()));
    let program = parser.parse_program();
    let validated = validate_program(&program).unwrap();
    for call in ["divide(observe())", "divide(2)"] {
        let start = source.find(call).unwrap();
        assert_eq!(
            validated.call_function_at(Span::new(start, start + call.len())),
            Some(FunctionId(0))
        );
    }
    let c = compile_with_profile(
        CompileInput {
            source_name: "runtime.cyt",
            source,
        },
        TargetProfile::Freestanding,
    )
    .unwrap();
    assert!(
        c.contains("divide(observe())") && c.contains("divide(2)"),
        "{c}"
    );
    assert!(c.contains("cytlus_checked_div_i32"), "{c}");
}
