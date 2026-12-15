use cytlus::ast::{Expression, Program, Statement};
use cytlus::diagnostic::{Diagnostic, Span};
use cytlus::lexer::Lexer;
use cytlus::modules::{InMemoryModuleSource, load_program};
use cytlus::parser::Parser;
use cytlus::types::TypeSyntax;
use cytlus::{CompileInput, compile};

fn parse(source: &str) -> (Program, Vec<Diagnostic>) {
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    (program, parser.diagnostics)
}

#[test]
fn unused_templates_accept_unit_fields_and_type_arguments() {
    for source in [
        "struct Bad<T> { value: Unit }",
        "struct Box<T> {} struct Bad<U> { value: Box<Unit> }",
    ] {
        compile(CompileInput {
            source_name: "unused-template.cyt",
            source,
        })
        .unwrap();
    }
}

#[test]
fn unused_templates_report_declaration_errors() {
    for (source, expected) in [
        (
            "struct Bad<T, T> {}",
            "duplicate type parameter declaration `T`",
        ),
        (
            "struct Bad<Bad> {}",
            "type parameter `Bad` conflicts with its template name",
        ),
        ("struct Bad<str> {}", "reserved type name `str`"),
        (
            "struct Bad<T> { value: Missing }",
            "undefined type name `Missing`",
        ),
        (
            "struct Box<T> {} struct Bad<U> { value: Box }",
            "expected 1 type argument for `Box`, found 0",
        ),
        (
            "struct Plain {} struct Bad<U> { value: Plain<i32> }",
            "expected 0 type arguments for `Plain`, found 1",
        ),
        (
            "struct Bad<T> { value: T<i32> }",
            "type parameter `T` does not accept type arguments",
        ),
        (
            "struct Bad<T> { value: [T; 0] }",
            "an array type cannot declare zero elements",
        ),
        (
            "struct Bad<T> { value: &T }",
            "reference types are only allowed as function parameter types",
        ),
        (
            "#[repr(C)] struct Bad<T> {}",
            "generic structs cannot have `#[repr(C)]`",
        ),
        (
            "struct Bad<T> { value: T, value: i32 }",
            "duplicate field declaration `value`",
        ),
        (
            "enum Bad<T> { Value(T), Value(i32) }",
            "duplicate variant declaration `Value`",
        ),
        (
            "struct Clash<T> {} enum Clash<U> { Value }",
            "enum name `Clash` conflicts with struct name `Clash`",
        ),
        (
            "struct Clash<T> {} fn Clash() {}",
            "function name `Clash` conflicts with struct name `Clash`",
        ),
        (
            "struct Box<T> {} struct Bad<U> { value: Box<&i32> }",
            "reference types are only allowed as function parameter types",
        ),
    ] {
        let failure = compile(CompileInput {
            source_name: "unused-template.cyt",
            source,
        })
        .unwrap_err();
        assert!(
            failure
                .diagnostics
                .iter()
                .any(|d| d.message.contains(expected)),
            "{source}: {failure:?}"
        );
    }
}

#[test]
fn closed_template_uses_reject_unbounded_type_expansion() {
    for source in [
        "struct Grow<T> { value: Grow<[T; 1]> } struct Root<U> { value: Grow<i32> }",
        "enum Grow<T> { Value(Grow<[T; 1]>) } struct Root<U> { value: Grow<i32> }",
        "struct Grow<T> { value: Grow<[T; 1]> } struct Phantom<V> {} struct Root<U> { value: Phantom<Grow<i32>> }",
    ] {
        let failure = compile(CompileInput {
            source_name: "closed-growth.cyt",
            source,
        })
        .unwrap_err();
        assert!(
            failure
                .diagnostics
                .iter()
                .any(|d| d.message == "unbounded generic type expansion for `Grow`"),
            "{failure:?}"
        );
    }
}

#[test]
fn all_static_type_uses_are_checked_including_unused_and_short_circuit_code() {
    for body in [
        "fn unused(p: Box<i32, bool>) {}",
        "fn unused() -> Box<i32, bool> { return make(); }",
        "fn unused() { let value: Box<i32, bool> = make(); }",
        "fn unused() { let value = Box::<i32, bool>{ value: 1 }; }",
        "fn unused() { let value = Maybe::<i32, bool>::Some(1); }",
        "fn unused() { let value = false && Box::<i32, bool>{ value: 1 }.value; }",
        "fn unused() -> i32 { return 0; let value: Box<i32, bool> = make(); }",
    ] {
        let source = format!("struct Box<T> {{ value: T }} enum Maybe<T> {{ Some(T) }} {body}");
        let failure = compile(CompileInput {
            source_name: "all-type-uses.cyt",
            source: &source,
        })
        .unwrap_err();
        assert!(
            failure
                .diagnostics
                .iter()
                .any(|d| d.message.contains("expected 1 type argument")
                    && d.message.ends_with("found 2")),
            "{body}: {failure:?}"
        );
    }
}

#[test]
fn invalid_templates_keep_independent_errors_and_suppress_rejected_name_cascades() {
    let source = "struct auto<T> { bad: MissingA, next: auto<T> } struct Other<U> { value: MissingB, value: MissingC }";
    let failure = compile(CompileInput {
        source_name: "independent-template-errors.cyt",
        source,
    })
    .unwrap_err();
    for name in ["MissingA", "MissingB", "MissingC"] {
        assert_eq!(
            failure
                .diagnostics
                .iter()
                .filter(|d| d.message == format!("undefined type name `{name}`"))
                .count(),
            1
        );
    }
    assert!(
        !failure
            .diagnostics
            .iter()
            .any(|d| d.message == "undefined type name `auto`")
    );
    assert!(
        failure
            .diagnostics
            .iter()
            .any(|d| d.message.contains("duplicate field declaration"))
    );
    assert!(
        failure
            .diagnostics
            .windows(2)
            .all(|pair| pair[0].span.start <= pair[1].span.start)
    );
}

#[test]
fn unused_public_templates_check_fixed_type_visibility_including_phantom_arguments() {
    for definition in [
        "pub struct Bad<T> { value: Secret }",
        "pub enum Bad<T> { Value(Secret) }",
        "pub struct Bad<T> { value: Box<Secret> }",
        "pub struct Bad<T> { value: [Secret; 1] }",
    ] {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("root.cyt", "import library; fn main() {}");
        sources.add_file(
            "library.cyt",
            format!("struct Secret {{}} pub struct Box<U> {{}} {definition}"),
        );
        let loaded = load_program("root.cyt", &sources).unwrap();
        let diagnostics = cytlus::validated::validate_program(&loaded.program).unwrap_err();
        assert!(
            diagnostics.iter().any(|d| d.message
                == "struct `Secret` is not public and cannot be used in a public declaration"),
            "{definition}: {diagnostics:?}"
        );
    }
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import library; struct Bad<U> { value: library.Secret<U> } fn main() {}",
    );
    sources.add_file("library.cyt", "struct Secret<T> {}");
    let loaded = load_program("root.cyt", &sources).unwrap();
    let diagnostics = cytlus::validated::validate_program(&loaded.program).unwrap_err();
    assert!(
        diagnostics
            .iter()
            .any(|d| d.message == "struct `Secret` is not public in module `library`")
    );
}

#[test]
fn explicit_generic_constructions_parse() {
    for value in [
        "Pair::<i32, bool>{ first: 1, second: true }",
        "library.Pair::<[i32; 2], Box<bool>>{ first: [1, 2], second: make() }",
        "Empty::<Box<Box<i32>>>{}",
        "Maybe::<i32>::Some(1)",
        "library.Outcome::<Box<i32>, bool>::Error(false)",
        "Maybe::<Box<Box<i32>>>::None()",
    ] {
        let source =
            format!("import library; fn first() {{ let value = {value}; }} fn later() {{}}");
        let (program, diagnostics) = parse(&source);
        assert!(diagnostics.is_empty(), "{value}: {diagnostics:?}");
        assert_eq!(program.functions.len(), 2);
        assert_eq!(program.functions[1].name.value, "later");
        let Statement::Let {
            value: expression, ..
        } = &program.functions[0].body.statements[0]
        else {
            panic!("expected a local construction");
        };
        let span = expression.span();
        assert_eq!(&source[span.start..span.end], value);
        let (name, module, arguments) = match expression {
            Expression::StructLiteral {
                name,
                module,
                type_arguments,
                fields,
                ..
            } => {
                assert_eq!(fields.len(), if name.value == "Empty" { 0 } else { 2 });
                (
                    name.value.as_str(),
                    module.as_ref().map(|m| m.value.as_str()),
                    type_arguments,
                )
            }
            Expression::Constructor {
                type_name:
                    TypeSyntax::Named {
                        name,
                        module,
                        arguments,
                        span,
                    },
                variant,
                arguments: values,
                ..
            } => {
                assert_eq!(values.len(), usize::from(variant.value != "None"));
                assert_eq!(
                    &source[span.start..span.end],
                    value.rsplit_once("::").unwrap().0
                );
                (name.as_str(), module.as_deref(), arguments)
            }
            _ => panic!("expected a struct or enum construction"),
        };
        assert_eq!(module, value.starts_with("library.").then_some("library"));
        assert_eq!(
            arguments.len(),
            if name == "Pair" || name == "Outcome" {
                2
            } else {
                1
            }
        );
        for argument in arguments {
            let span = argument.span();
            assert!(!source[span.start..span.end].is_empty());
        }
    }
}

#[test]
fn malformed_constructions_and_explicit_pattern_arguments_recover() {
    for value in [
        "Pair::<>{}",
        "Pair::<i32,>{}",
        "Pair::<i32{}",
        "Maybe::<i32>::(1)",
        "Maybe::<Box<i32>::Some(1)",
        "Maybe::<i32>::Some(1",
        "Pair::<i32>{ field: }",
        "Pair<i32>{ field: 1 }",
        "Maybe<i32>::Some(1)",
        "match (subject) { Maybe::<i32>::Some(x) => x }",
        "match (subject) { Maybe<i32>::Some(x) => x }",
        "match (subject) { library.Maybe::<i32>::Some(x) => x }",
    ] {
        let source =
            format!("import library; fn broken() {{ let value = {value}; }} fn later() {{}}");
        let (program, diagnostics) = parse(&source);
        assert!(!diagnostics.is_empty(), "accepted {value}");
        assert_eq!(
            program.functions.last().unwrap().name.value,
            "later",
            "{value}: {diagnostics:?}"
        );
        assert!(
            diagnostics
                .iter()
                .all(|d| d.span.start <= d.span.end && d.span.end <= source.len())
        );
    }
}

#[test]
fn generic_constructions_keep_conditions_and_unparameterized_patterns() {
    let source = concat!(
        "import library; fn first() { ",
        "if (Empty::<Box<Box<i32>>>{}.ready) {} ",
        "match (Maybe::<i32>::Some(1)) { Maybe::Some(x) => { use(x); }, Maybe::None() => {} } ",
        "let result = match (library.Maybe::<i32>::Some(1)) { library.Maybe::Some(x) => x, library.Maybe::None() => 0 }; ",
        "let compare = a < b > (c); ordinary(a); match(a); } fn later() {}",
    );
    let (program, diagnostics) = parse(source);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(program.functions.len(), 2);
}

#[test]
fn construction_lookahead_keeps_one_lexical_error_and_later_declarations() {
    for value in [
        "library.Pair::<Box<i32>>{ field: \"\\q\" }",
        "library.Maybe::<Box<i32>>::Some(\"\\q\")",
        "Pair::<Box<i32>>{ field: @ }",
        "Maybe::<Box<i32>>::Some(@)",
    ] {
        let source =
            format!("import library; fn broken() {{ let value = {value}; }} fn later() {{}}");
        let (program, diagnostics) = parse(&source);
        assert_eq!(diagnostics.len(), 1, "{value}: {diagnostics:?}");
        assert_eq!(program.functions.last().unwrap().name.value, "later");
        let location = if value.contains("\\q") { "\\q" } else { "@" };
        let start = source.find(location).unwrap();
        assert_eq!(
            diagnostics[0].span,
            Span::new(start, start + location.len())
        );
    }
}

#[test]
fn generic_declarations_and_nested_type_arguments_parse() {
    let source = concat!(
        "import library; ",
        "#[move] pub struct Pair<A, B> { first: A, second: B } ",
        "pub enum Maybe<T> { None, Some(T) } ",
        "fn take(p: &library.Pair<[i32; 2], Maybe<bool>>) -> Pair<i32, bool> { ",
        "let value: Pair<i32, bool>=make(); return value; }",
    );
    let (program, diagnostics) = parse(source);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(program.structs.len(), 1);
    assert_eq!(program.enums.len(), 1);
    assert_eq!(program.functions.len(), 1);
    let pair = &program.structs[0];
    assert!(pair.public.is_some() && pair.move_span.is_some());
    assert_eq!(
        pair.type_parameters
            .iter()
            .map(|p| p.value.as_str())
            .collect::<Vec<_>>(),
        ["A", "B"]
    );
    for parameter in &pair.type_parameters {
        assert_eq!(
            &source[parameter.token.span.start..parameter.token.span.end],
            parameter.value
        );
    }
    assert_eq!(program.enums[0].type_parameters[0].value, "T");
    let TypeSyntax::Reference { referent, .. } = &program.functions[0].params[0].param_type else {
        panic!("expected reference");
    };
    let TypeSyntax::Named {
        name,
        module,
        arguments,
        span,
    } = &**referent
    else {
        panic!("expected named type");
    };
    assert_eq!(name, "Pair");
    assert_eq!(module.as_deref(), Some("library"));
    assert_eq!(
        &source[span.start..span.end],
        "library.Pair<[i32; 2], Maybe<bool>>"
    );
    assert_eq!(arguments.len(), 2);
    assert!(matches!(&arguments[0], TypeSyntax::Array { element, .. }
        if matches!(&**element, TypeSyntax::Named { name, arguments, .. } if name=="i32" && arguments.is_empty())));
    assert_eq!(
        &source[arguments[1].span().start..arguments[1].span().end],
        "Maybe<bool>"
    );
}

#[test]
fn nested_type_closers_keep_assignment_and_following_declarations() {
    for annotation in ["Box<i32>", "Box<Box<i32>>", "Box<Box<Box<i32>>>"] {
        let source = format!("fn first() {{ let value: {annotation}=make(); }} fn later() {{}}");
        let (program, diagnostics) = parse(&source);
        assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
        assert_eq!(program.functions.len(), 2);
        assert_eq!(program.functions[1].name.value, "later");
        let Statement::Let {
            value_type: Some(ty),
            ..
        } = &program.functions[0].body.statements[0]
        else {
            panic!("expected annotated local");
        };
        assert_eq!(&source[ty.span().start..ty.span().end], annotation);
    }
}

#[test]
fn primitive_casts_keep_comparison_and_shift_operators() {
    let source = "fn main() -> i32 { let x = 8i32 >> 1i32; if (x as i32 < 5i32 && x >= 4i32) { return 0; } return 1; }";
    compile(CompileInput {
        source_name: "cast-operators.cyt",
        source,
    })
    .unwrap();
}

#[test]
fn casts_keep_legacy_type_grammar_at_every_depth() {
    for (target, message, location) in [
        (
            "Plain",
            "a conversion from `i32` to `Plain` is unsupported",
            "x as Plain",
        ),
        ("Missing", "undefined type name `Missing`", "Missing"),
        (
            "str",
            "a conversion from `i32` to `str` is unsupported",
            "x as str",
        ),
        (
            "Unit",
            "`Unit` is not allowed in this type position",
            "Unit",
        ),
        (
            "&Plain",
            "reference types are only allowed as function parameter types",
            "&",
        ),
        (
            "&&Plain",
            "reference types are only allowed as function parameter types",
            "&&",
        ),
        (
            "[Plain < y; 1]",
            "expected `;` after the array element type, found `<`",
            "<",
        ),
    ] {
        let source =
            format!("struct Plain {{}} fn f(x: i32, y: i32) {{ let z = x as {target} < y; }}");
        let failure = compile(CompileInput {
            source_name: "legacy-cast.cyt",
            source: &source,
        })
        .unwrap_err();
        let cast_start = source.find("x as").unwrap();
        let start = cast_start + source[cast_start..].find(location).unwrap();
        assert_eq!(
            failure.diagnostics,
            vec![Diagnostic::new(
                message,
                Span::new(start, start + location.len())
            )],
            "{source}"
        );
    }
}

#[test]
fn malformed_type_lists_recover_to_independent_declarations() {
    for prefix in [
        "struct Bad<> {}",
        "struct Bad<T,> {}",
        "enum Bad<> { End }",
        "enum Bad<T,> { End }",
        "struct Bad<i32> {}",
        "struct Bad<T {}",
        "fn bad(p: Box<>) {}",
        "fn bad(p: Box<i32,>) {}",
        "fn bad(p: Box<Box<i32>) {}",
        "fn bad(p: Box<i32 bool>) {}",
    ] {
        let source = format!("{prefix} fn later() {{}}");
        let (program, diagnostics) = parse(&source);
        assert!(!diagnostics.is_empty(), "{source}");
        assert_eq!(
            program.functions.last().unwrap().name.value,
            "later",
            "{source}"
        );
        assert!(
            diagnostics.iter().all(|d| d.span.end <= source.len()),
            "{source}"
        );
    }
}

#[test]
fn nested_closers_do_not_duplicate_or_drop_lexical_diagnostics() {
    for (invalid, offending) in [("@", "@"), ("\"\\q\"", "\\q")] {
        let source = format!("fn bad() {{ let x: Box<Box<i32>>={invalid}; }} fn later() {{}}");
        let (program, diagnostics) = parse(&source);
        let start = source.find(offending).unwrap();
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        assert_eq!(
            diagnostics[0].span,
            Span::new(start, start + offending.len())
        );
        assert_eq!(program.functions.last().unwrap().name.value, "later");
    }
    let source = "fn bad(p: Box<Box<@>>) {} fn later() {}";
    let (program, diagnostics) = parse(source);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(
        diagnostics[0].span,
        Span::new(source.find('@').unwrap(), source.find('@').unwrap() + 1)
    );
    assert_eq!(program.functions.last().unwrap().name.value, "later");
}

#[test]
fn generic_tokens_keep_absolute_module_spans() {
    let mut sources = InMemoryModuleSource::new();
    let root = "import kinds; fn main() {}";
    let library = concat!(
        "pub struct Box<T> { value: kinds.Pair<T, [T; 2]> } pub enum Maybe<U> { None, Some(Box<Box<U>>) } ",
        "pub fn make() { let s = kinds.Pair::<Box<Box<i32>>, bool>{ first: make(), second: true }; ",
        "let e = kinds.Maybe::<Box<Box<i32>>>::Some(make()); }",
    );
    sources.add_file("root.cyt", root);
    sources.add_file("kinds.cyt", library);
    let loaded = load_program("root.cyt", &sources).unwrap();
    let base = root.len() + 1;
    let item = &loaded.program.structs[0];
    let parameter = &item.type_parameters[0];
    assert_eq!(
        parameter.token.span,
        Span::new(
            base + library.find("<T>").unwrap() + 1,
            base + library.find("<T>").unwrap() + 2
        )
    );
    let field = &item.fields[0].field_type;
    let TypeSyntax::Named {
        arguments, span, ..
    } = field
    else {
        panic!("expected named type")
    };
    let start = library.find("kinds.Pair").unwrap();
    assert_eq!(
        *span,
        Span::new(base + start, base + start + "kinds.Pair<T, [T; 2]>".len())
    );
    for argument in arguments {
        assert!(argument.span().start >= base && argument.span().end <= base + library.len());
    }
    let payload = &loaded.program.enums[0].variants[1].payload[0];
    assert_eq!(
        &library[payload.span().start - base..payload.span().end - base],
        "Box<Box<U>>"
    );
    let function = loaded
        .program
        .functions
        .iter()
        .find(|f| f.name.value == "make")
        .unwrap();
    for statement in &function.body.statements {
        let Statement::Let { value, .. } = statement else {
            panic!("expected local");
        };
        let span = value.span();
        assert!(span.start >= base && span.end <= base + library.len());
        let arguments = match value {
            Expression::StructLiteral {
                module: Some(module),
                name,
                type_arguments,
                ..
            } => {
                assert_eq!(
                    &library[module.token.span.start - base..module.token.span.end - base],
                    "kinds"
                );
                assert_eq!(
                    &library[name.token.span.start - base..name.token.span.end - base],
                    "Pair"
                );
                type_arguments
            }
            Expression::Constructor {
                type_name:
                    TypeSyntax::Named {
                        arguments, span, ..
                    },
                ..
            } => {
                assert_eq!(
                    &library[span.start - base..span.end - base],
                    "kinds.Maybe::<Box<Box<i32>>>"
                );
                arguments
            }
            _ => panic!("expected qualified construction"),
        };
        let span = arguments[0].span();
        assert_eq!(
            &library[span.start - base..span.end - base],
            "Box<Box<i32>>"
        );
    }
}

#[test]
fn arrays_and_reference_positions_keep_nested_arguments() {
    let source = "fn f(p: &mut Box<Box<i32>>, a: [Box<bool>; 2]) -> [Box<i32>; 2] { let value: Box<[i32; 2]> = make(); }";
    let (program, diagnostics) = parse(source);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let Statement::Let {
        value_type: Some(target),
        ..
    } = &program.functions[0].body.statements[0]
    else {
        panic!("expected annotated local");
    };
    assert_eq!(
        &source[target.span().start..target.span().end],
        "Box<[i32; 2]>"
    );
}

#[test]
fn repr_c_field_name_checks_survive_an_independent_field_type_error() {
    let source = "struct G<T>{} #[repr(C)] struct C { value:Missing, _x:i32 }";
    let failure = compile(CompileInput {
        source_name: "generic-repr-field-errors.cyt",
        source,
    })
    .unwrap_err();
    assert_eq!(
        failure
            .diagnostics
            .iter()
            .filter(|d| d.message == "undefined type name `Missing`")
            .count(),
        1
    );
    assert!(failure.diagnostics.iter().any(|d| d.message == "`#[repr(C)]` field name `_x` must be ASCII letters, digits and underscores, start with a letter and be at most 31 characters"), "{failure:?}");
}

#[test]
fn public_signatures_reject_private_arguments_including_phantom_arguments() {
    for declaration in [
        "pub fn expose(p: Box<Secret>) {}",
        "pub fn expose(p: &Box<Secret>) {}",
        "pub fn expose() -> Box<Secret> {}",
        "pub fn expose(p: Box<Box<Secret>>) {}",
    ] {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("root.cyt", "import library; fn main() {}");
        sources.add_file(
            "library.cyt",
            format!("struct Secret {{}} pub struct Box<T> {{}} {declaration}"),
        );
        let loaded = load_program("root.cyt", &sources).unwrap();
        let diagnostics = cytlus::validated::validate_program(&loaded.program).unwrap_err();
        assert!(
            diagnostics.iter().any(|d| d.message
                == "struct `Secret` is not public and cannot be used in a public declaration"),
            "{declaration}: {diagnostics:?}"
        );
    }
}

#[test]
fn c_boundaries_reject_direct_and_wrapped_generic_instances() {
    for boundary in [
        "extern \"C\" fn take(p: Box<i32>);",
        "extern \"C\" fn take() -> Box<i32>;",
        "#[export] fn take(p: Box<i32>) {}",
        "struct Wrap { value: Box<i32> } extern \"C\" fn take(p: Wrap);",
        "#[repr(C)] struct Wrap { value: Box<i32> }",
        "enum E { Some(Box<i32>) } extern \"C\" fn take(p: E);",
        "struct Ph<T> {} extern \"C\" fn take(p: Ph<Box<i32>>);",
    ] {
        let source = format!("struct Box<T> {{}} {boundary}");
        let failure = compile(CompileInput {
            source_name: "generic-c-boundary.cyt",
            source: &source,
        })
        .unwrap_err();
        assert!(
            failure
                .diagnostics
                .iter()
                .any(|d| d.message.contains("generic types cannot be used")),
            "{boundary}: {failure:?}"
        );
    }
}

#[test]
fn move_arrays_are_rejected_after_substitution_and_in_unused_closed_types() {
    for body in [
        "struct Box<T> { value: [T; 1] } fn f(p: Box<Owned>) {}",
        "struct Hold<T> { value: T } fn f(p: Hold<[Owned; 1]>) {}",
        "struct Phantom<T> {} fn f(p: Phantom<[Owned; 1]>) {}",
        "struct G<T> { value: [Owned; 1] }",
        "enum E<T> { Some([T; 1]) } fn f(p: E<Owned>) {}",
        "struct Box<T> { value: T } fn f(p: [Box<Owned>; 1]) {}",
    ] {
        let source = format!("#[move] struct Owned {{}} {body}");
        let failure = compile(CompileInput {
            source_name: "generic-move-array.cyt",
            source: &source,
        })
        .unwrap_err();
        assert_eq!(
            failure
                .diagnostics
                .iter()
                .filter(|d| d.message == "array element types cannot contain move types")
                .count(),
            1,
            "{source}: {failure:?}"
        );
    }
}

#[test]
fn concrete_value_containment_cycles_are_rejected_separately_from_growth() {
    for source in [
        "struct A<T> { value: A<T> } fn f(p: A<i32>) {}",
        "struct A<T> { value: E<T> } enum E<T> { End, More([A<T>; 1]) } fn f(p: A<i32>) {}",
        "struct A<T, U> { value: A<U, T> } fn f(p: A<i32, bool>) {}",
    ] {
        let failure = compile(CompileInput {
            source_name: "generic-value-cycle.cyt",
            source,
        })
        .unwrap_err();
        assert!(
            failure.diagnostics.iter().any(|d| d.message
                == "recursive value containment gives this structure an infinite size"),
            "{source}: {failure:?}"
        );
        assert!(
            !failure
                .diagnostics
                .iter()
                .any(|d| d.message.contains("unbounded generic type expansion")),
            "{source}: {failure:?}"
        );
    }
}

#[test]
fn object_size_checks_concrete_and_closed_array_uses() {
    let template = "struct Box<T> { value: [T; 1152921504606846976] }";
    for source in [
        template.to_owned(),
        format!("{template} fn unused(x: Box<u8>) {{}}"),
    ] {
        compile(CompileInput {
            source_name: "object-size.cyt",
            source: &source,
        })
        .unwrap();
    }
    for (source, location) in [
        (
            format!("{template} fn unused(x: Box<i64>) {{}}"),
            "[T; 1152921504606846976]",
        ),
        (
            "struct Box<T> { value: [i64; 1152921504606846976] }".to_owned(),
            "[i64; 1152921504606846976]",
        ),
        (
            "struct Phantom<T> {} fn unused(x: Phantom<[i64; 1152921504606846976]>) {}".to_owned(),
            "[i64; 1152921504606846976]",
        ),
    ] {
        let actual = compile(CompileInput {
            source_name: "object-size.cyt",
            source: &source,
        })
        .unwrap_err()
        .diagnostics;
        let start = source.find(location).unwrap();
        assert_eq!(
            actual,
            [Diagnostic::new(
                "object size exceeds the Cytlus limit of 9223372036854775807 bytes",
                Span::new(start, start + location.len()),
            )],
            "{source}"
        );
    }
}

#[test]
fn object_size_deduplicates_the_same_array_across_concrete_instantiations() {
    let array = "[[T; 2]; 9223372036854775807]";
    let source =
        format!("struct Box<T> {{ value: {array} }} fn unused(a: Box<u8>, b: Box<i64>) {{}}");
    let actual = compile(CompileInput {
        source_name: "object-size.cyt",
        source: &source,
    })
    .unwrap_err()
    .diagnostics;
    let start = source.find(array).unwrap();
    assert_eq!(
        actual,
        [Diagnostic::new(
            "object size exceeds the Cytlus limit of 9223372036854775807 bytes",
            Span::new(start, start + array.len()),
        )]
    );
}

#[test]
fn object_size_preserves_the_existing_cycle_diagnostic_before_size_checks() {
    let payload = "[Loop<T>; 1]";
    let source = format!(
        "enum Loop<T> {{ Again({payload}), Huge([i64; 1152921504606846976]) }}
                          fn unused(x: Loop<u8>) {{}}"
    );
    let actual = compile(CompileInput {
        source_name: "object-size.cyt",
        source: &source,
    })
    .unwrap_err()
    .diagnostics;
    let start = source.find(payload).unwrap();
    assert_eq!(
        actual,
        [Diagnostic::new(
            "recursive value containment gives this structure an infinite size",
            Span::new(start, start + payload.len()),
        )]
    );
}

#[test]
fn unused_templates_compile_and_nongeneric_arguments_still_fail() {
    for source in ["struct Marker<T> {}", "enum Maybe<T> { None, Some(T) }"] {
        compile(CompileInput {
            source_name: "unused-generic.cyt",
            source,
        })
        .unwrap();
    }
    for source in [
        "struct Plain {} fn f(p: Plain<i32>) {}",
        "struct Plain {} struct S { v: Plain<bool> }",
        "enum E { Item(Plain<bool>) } struct Plain {}",
        "struct Plain {} fn f() { let p: [Plain<bool>; 1] = [Plain {}]; }",
        "struct Plain {} fn f() { let p = Plain::<i32>{}; }",
        "enum Plain { Empty } fn f() { let p = Plain::<i32>::Empty(); }",
    ] {
        let failure = compile(CompileInput {
            source_name: "nongeneric-arguments.cyt",
            source,
        })
        .unwrap_err();
        assert!(
            failure
                .diagnostics
                .iter()
                .any(|d| d.message == "expected 0 type arguments for `Plain`, found 1"),
            "{source}: {failure:?}"
        );
    }
}

#[test]
fn generic_body_errors_use_the_selected_concrete_schema() {
    for (source, reason) in [
        (
            "struct Box<T>{ value:T } fn f(){ let x=Box::<i32>{value:true}; }",
            "expected `i32`, found `bool`",
        ),
        (
            "struct Box<T>{ value:T } fn f(){ let x=Box::<i8>{value:128}; }",
            "does not fit in `i8`",
        ),
        (
            "enum Maybe<T>{ None,Some(T) } fn f(){ let x=Maybe::<i32>::Some(true); }",
            "expected `i32`, found `bool`",
        ),
        (
            "struct Box<T>{ value:T } fn f(a:Box<i32>,b:Box<bool>){ let x:Box<i32>=b; }",
            "expected `Box<i32>`, found `Box<bool>`",
        ),
        (
            "enum Maybe<T>{ None,Some(T) } fn f(a:Maybe<i32>,b:Maybe<bool>)->Maybe<i32>{return b;}",
            "expected `Maybe<i32>`, found `Maybe<bool>`",
        ),
        (
            "struct Ph<A,B>{} fn f(a:Ph<i32,bool>,b:Ph<bool,i32>){let x:Ph<i32,bool>=b;}",
            "expected `Ph<i32, bool>`, found `Ph<bool, i32>`",
        ),
        (
            "struct Box<T>{value:T} fn take(x:Box<i32>){} fn f(x:Box<bool>){take(x);}",
            "expected `Box<i32>`, found `Box<bool>`",
        ),
    ] {
        let failure = compile(CompileInput {
            source_name: "generic-body-error.cyt",
            source,
        })
        .unwrap_err();
        assert!(
            failure
                .diagnostics
                .iter()
                .any(|d| d.message.contains(reason)),
            "{source}: {failure:?}"
        );
    }
}

#[test]
fn generic_struct_syntax_rejects_enum_instances() {
    for (source, reason) in [
        (
            "enum E<T>{V} fn f(){let x=E::<i32>{};}",
            "`E<i32>` is not a struct",
        ),
        (
            "struct G<T>{} enum E{V} fn f(){let x=E{};}",
            "`E` is not a struct",
        ),
    ] {
        let failure = compile(CompileInput {
            source_name: "enum-as-struct.cyt",
            source,
        })
        .unwrap_err();
        assert_eq!(
            failure
                .diagnostics
                .iter()
                .filter(|d| d.message == reason)
                .count(),
            1,
            "{source}: {failure:?}"
        );
    }
    let failure = compile(CompileInput {
        source_name: "enum-as-struct.cyt",
        source: "enum E<T>{V} fn f(){let x=E::<i32>{bad:unknown};}",
    })
    .unwrap_err();
    assert_eq!(failure.diagnostics.len(), 2, "{failure:?}");
    assert!(
        failure
            .diagnostics
            .iter()
            .any(|d| d.message == "`E<i32>` is not a struct")
    );
    assert!(
        failure
            .diagnostics
            .iter()
            .any(|d| d.message.contains("undefined variable `unknown`"))
    );
}

#[test]
fn generic_pattern_bindings_use_the_subject_instance() {
    for source in [
        "enum Maybe<T>{None,Some(T)} fn first(p:Maybe<i32>){} fn f(p:Maybe<bool>)->bool{return match(p){Maybe::Some(x)=>x,Maybe::None()=>false};}",
        "enum Maybe<T>{None,Some(T)} fn first(p:Maybe<bool>){} fn f(p:Maybe<i32>)->i32{match(p){Maybe::Some(x)=>{return x+1;},Maybe::None()=>{return 0;}}}",
        "struct Box<T>{value:T} enum Maybe<T>{None,Some(T)} fn take(p:Box<i32>)->i32{return p.value;} fn f()->bool{let a=Box::<i32>{value:7};let b=Box::<bool>{value:true};let c=Maybe::<Box<bool>>::Some(b);let n=take(a);return match(c){Maybe::Some(x)=>x.value,Maybe::None()=>false};}",
    ] {
        compile(CompileInput {
            source_name: "generic-body-pending.cyt",
            source,
        })
        .unwrap();
    }
}

#[test]
fn generic_patterns_keep_declaration_and_arm_checks() {
    for (source, reason) in [
        (
            "enum Maybe<T>{None,Some(T)} fn f(p:Maybe<i32>){match(p){Missing::Some(x)=>{}}}",
            "undefined type name `Missing`",
        ),
        (
            "enum Maybe<T>{None,Some(T)} fn f(p:Maybe<i32>){match(p){i32::Some(x)=>{}}}",
            "expected a pattern",
        ),
        (
            "enum Maybe<T>{None,Some(T)} fn f(p:Maybe<i32>){match(p){missing.Maybe::Some(x)=>{}}}",
            "unknown module `missing`",
        ),
        (
            "enum Maybe<T>{None,Some(T)} enum Other<T>{Some(T)} fn f(p:Maybe<i32>){match(p){Other::Some(x)=>{}}}",
            "expected enum `Maybe<i32>`, found `Other`",
        ),
        (
            "enum Maybe<T>{None,Some(T)} fn f(p:Maybe<i32>){match(p){Maybe::Wrong()=>{}}}",
            "has no variant `Wrong`",
        ),
        (
            "enum Maybe<T>{None,Some(T)} fn f(p:Maybe<i32>){match(p){Maybe::Some()=>{},Maybe::None()=>{}}}",
            "expects 1 binding(s), found 0",
        ),
        (
            "enum Maybe<T>{None,Some(T)} fn f(p:Maybe<i32>){match(p){Maybe::Some(x)=>{},Maybe::Some(y)=>{},Maybe::None()=>{}}}",
            "variant `Maybe::Some` is already covered",
        ),
        (
            "enum Maybe<T>{None,Some(T)} fn f(p:Maybe<i32>){match(p){_=>{},Maybe::Some(x)=>{}}}",
            "unreachable `match` arm",
        ),
        (
            "enum Maybe<T>{None,Some(T)} fn f(p:Maybe<i32>){match(p){Maybe::Some(x)=>{}}}",
            "missing variant(s): None",
        ),
        (
            "struct Unused<T>{} fn f(){let Unused=1;}",
            "conflicts with struct name `Unused`",
        ),
        (
            "enum Maybe<T>{None,Some(T)} fn need(p:i32){} fn first(p:Maybe<i32>){} fn f(p:Maybe<bool>){match(p){Maybe::Some(x)=>{need(x);},Maybe::None()=>{}}}",
            "expected `i32`, found `bool`",
        ),
    ] {
        let failure = compile(CompileInput {
            source_name: "generic-pattern-error.cyt",
            source,
        })
        .unwrap_err();
        assert!(
            failure
                .diagnostics
                .iter()
                .any(|d| d.message.contains(reason)),
            "{source}: {failure:?}"
        );
    }
}

#[test]
fn generic_patterns_resolve_uninstantiated_foreign_declarations() {
    for (other, reason) in [
        (
            "pub enum Maybe<T>{Some(T)}",
            "expected enum `a.Maybe<i32>`, found `b.Maybe`",
        ),
        (
            "enum Maybe<T>{Some(T)}",
            "enum `Maybe` is not public in module `b`",
        ),
        ("pub struct Maybe<T>{}", "`Maybe` is a struct, not an enum"),
    ] {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "root.cyt",
            "import a; import b; fn f(p:a.Maybe<i32>){match(p){b.Maybe::Some(x)=>{}}}",
        );
        sources.add_file("a.cyt", "pub enum Maybe<T>{Some(T)}");
        sources.add_file("b.cyt", other);
        let loaded = load_program("root.cyt", &sources).unwrap();
        let diagnostics = cytlus::validated::validate_program(&loaded.program).unwrap_err();
        assert!(
            diagnostics.iter().any(|d| d.message.contains(reason)),
            "{other}: {diagnostics:?}"
        );
        assert!(
            !diagnostics
                .iter()
                .any(|d| d.message.contains("undefined type name")),
            "{diagnostics:?}"
        );
    }
}

#[test]
fn generic_values_compile_through_the_public_entry() {
    let source = "struct Pair<A, B> { first: A, second: B } fn main() -> i32 { let p = Pair::<i32, bool> { first: 7, second: true }; return p.first; }";
    compile(CompileInput {
        source_name: "generic-value.cyt",
        source,
    })
    .unwrap();
}

const GENERIC_OWNERSHIP_PRELUDE: &str = concat!(
    "#[move] struct Owned{value:i32} struct Box<T>{value:T} struct Ph<T>{} ",
    "enum Maybe<T>{None,Some(T)} fn use_owned(x:Box<Owned>){} fn use_copy(x:Box<i32>){} ",
    "fn take_owned(x:Owned){} fn copy_enum(x:Maybe<i32>){} ",
    "fn read_owned(x:&Box<Owned>)->i32{return x.value.value;} ",
    "fn make()->Box<Owned>{return Box::<Owned>{value:Owned{value:1}};} ",
    "fn mutate(p:&mut Box<i32>)->i32{p.value=2;return p.value;}",
);

#[test]
fn generic_moves_and_defer_use_concrete_ownership() {
    for (function, reason) in [
        (
            "fn f(x:Box<Owned>){use_owned(x);use_owned(x);}",
            "use of moved value",
        ),
        (
            "fn f(){let x=Box::<Owned>{value:Owned{value:1}};use_owned(x);use_owned(x);}",
            "use of moved value",
        ),
        (
            "fn f(x:Box<Owned>){let y=x;use_owned(x);}",
            "use of moved value",
        ),
        (
            "fn f(x:Box<Owned>)->Box<Owned>{use_owned(x);return x;}",
            "use of moved value",
        ),
        (
            "fn f(x:Box<Owned>,b:bool){if b{use_owned(x);}use_owned(x);}",
            "use of moved value",
        ),
        (
            "fn f(x:Maybe<Owned>){match(x){Maybe::Some(_)=>{},Maybe::None()=>{}}let y=x;}",
            "use of moved value",
        ),
        (
            "fn f(x:Maybe<Owned>){match(x){Maybe::Some(v)=>{take_owned(v);take_owned(v);},Maybe::None()=>{}}}",
            "use of moved value",
        ),
        (
            "fn f(a:Box<i32>,b:Box<Owned>){use_copy(a);use_copy(a);use_owned(b);use_owned(b);}",
            "use of moved value",
        ),
        (
            "fn f(x:Box<Owned>){defer use_owned(x);use_owned(x);}",
            "cannot move a value protected by defer",
        ),
        (
            "fn f(x:Box<Owned>){defer read_owned(&x);defer use_owned(x);}",
            "cannot move a value protected by defer",
        ),
        (
            "fn f(x:Box<Owned>){use_owned(x);defer read_owned(&x);}",
            "use of moved value",
        ),
    ] {
        let source = format!("{GENERIC_OWNERSHIP_PRELUDE}{function}");
        let failure = compile(CompileInput {
            source_name: "generic-ownership.cyt",
            source: &source,
        })
        .unwrap_err();
        assert!(
            failure.diagnostics.iter().any(|d| d.message == reason),
            "{function}: {failure:?}"
        );
    }
}

#[test]
fn generic_references_preserve_places_permissions_and_observation() {
    for (function, reason) in [
        (
            "fn f(){let mut x=Box::<i32>{value:1};let n=mutate(&mut x)+x.value;}",
            "place overlaps a mutable reference call in the same full expression",
        ),
        (
            "fn f(x:&Box<Owned>){use_owned(x);}",
            "cannot move a value through a reference parameter",
        ),
        (
            "fn f(x:Box<Owned>){take_owned(x.value);}",
            "cannot move a field out of a struct",
        ),
        (
            "fn both(a:&mut Box<i32>,b:&Box<i32>){} fn f(){let mut x=Box::<i32>{value:1};both(&mut x,&x);}",
            "overlapping reference",
        ),
        (
            "fn f(x:&Maybe<Owned>){match(x){Maybe::Some(v)=>{},Maybe::None()=>{}}}",
            "cannot bind a move payload in an observed `match`",
        ),
    ] {
        let source = format!("{GENERIC_OWNERSHIP_PRELUDE}{function}");
        let failure = compile(CompileInput {
            source_name: "generic-reference.cyt",
            source: &source,
        })
        .unwrap_err();
        assert!(
            failure
                .diagnostics
                .iter()
                .any(|d| d.message.contains(reason)),
            "{function}: {failure:?}"
        );
    }
}

#[test]
fn generic_copy_move_reference_and_defer_compile() {
    for function in [
        "fn f(a:Box<i32>,b:Box<Owned>){use_copy(a);use_copy(a);use_owned(b);}",
        "fn f(p:Ph<Owned>){let a=p;let b=p;}",
        "fn f(){let mut x=make();use_owned(x);x=make();use_owned(x);}",
        "fn f(x:Box<Owned>){read_owned(&x);read_owned(&x);use_owned(x);}",
        "fn f(x:&Maybe<i32>)->i32{return match(x){Maybe::Some(v)=>v,Maybe::None()=>0};}",
        "fn f(x:&Maybe<Owned>){match(x){Maybe::Some(_)=>{},Maybe::None()=>{}}}",
        "fn f(x:Box<Owned>){defer use_owned(x);defer read_owned(&x);}",
        "fn f(){let mut x=Box::<i32>{value:1};mutate(&mut x);let n=x.value;}",
    ] {
        let source = format!("{GENERIC_OWNERSHIP_PRELUDE}{function}");
        compile(CompileInput {
            source_name: "generic-flow-pending.cyt",
            source: &source,
        })
        .unwrap();
    }
}
