use super::*;
use crate::lexer::Lexer;
use crate::parser::Parser;

fn parse(source: &str) -> Program {
    let mut parser = Parser::new(Lexer::new(source.to_owned()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    program
}

#[test]
fn array_lengths_reject_invalid_values_and_runtime_shadows() {
    for (source, message) in [
        (
            "struct S { x: [u8; true] }",
            "array length must be an integer",
        ),
        ("struct S { x: [u8; (0)] }", "zero elements"),
        ("struct S { x: [u8; -1] }", "array length must be positive"),
        ("struct S { x: [u8; (9223372036854775808u64)] }", "i64::MAX"),
        (
            "const N: i32 = 2; fn f(N: i32) { let a: [u8; N] = [1, 2]; }",
            "runtime name `N`",
        ),
        (
            "const N: i32 = 2; fn f() { let N: [u8; N] = [1, 2]; }",
            "runtime name `N`",
        ),
    ] {
        let prepared = prepare(&parse(source));
        assert!(
            prepared
                .diagnostics
                .iter()
                .any(|d| d.message.contains(message)),
            "{source}: {:?}",
            prepared.diagnostics
        );
    }
}

fn prepared(source: &str) -> (Program, std::sync::Arc<ConstFacts>) {
    let program = parse(source);
    let prepared = prepare(&program);
    assert!(
        prepared.diagnostics.is_empty(),
        "{source}: {:?}",
        prepared.diagnostics
    );
    (program, prepared.facts)
}

#[test]
fn type_sites_include_every_nested_type_and_expression_position_once() {
    for body in [
        "struct S { a: [[u8; N]; N + 1] }",
        "struct S<T> { a: [T; N] }",
        "enum E<T> { V([T; N]) }",
        "fn f(a: &[u8; N]) -> [u8; N] { return [1, 2]; }",
        "extern \"C\" fn f(a: &[u8; N]) -> [u8; N];",
        "fn f() { let a: ([u8; N], [bool; N]) = ([1, 2], [true, false]); }",
        "fn f(a: &[[u8; N]]) {}",
        "fn f(a: fn([u8; N]) -> [u8; N]) {}",
        "fn f() { let g = fn(a: [u8; N]) -> [u8; N] { return a; }; }",
        "fn f() { let a = 1 as [u8; N]; }",
        "struct S<T> { a: T } fn f() { let s = S::<[u8; N]> { a: [1, 2] }; }",
        "enum E<T> { V(T) } fn f() { let e = E::<[u8; N]>::V([1, 2]); }",
        "fn id<T>(a: T) -> T { return a; } fn f() { id::<[u8; N]>([1, 2]); }",
        "fn f<T>(x: T) { let a: [u8; N] = [1, 2]; }",
    ] {
        let source = format!("const N: i32 = 2; {body}");
        let program = parse(&source);
        let syntax = program.const_syntax.as_ref().unwrap();
        let sites = uses::collect(&program, &Default::default());
        assert_eq!(
            sites.keys().collect::<Vec<_>>(),
            syntax.array_length_expressions.keys().collect::<Vec<_>>(),
            "{source}"
        );
        let prepared = prepare(&program);
        assert_eq!(
            prepared.facts.array_lengths.len(),
            sites.len(),
            "{source}: {:?}",
            prepared.diagnostics
        );
        assert!(
            prepared.facts.array_lengths.values().all(Option::is_some),
            "{source}: {:?}",
            prepared.diagnostics
        );
    }
}

#[test]
fn lexical_type_sites_keep_initializing_pattern_loop_and_closure_shadows() {
    for body in [
        "fn f(N: i32) -> [u8; N] { return [1, 2]; }",
        "fn f() { let N = 2; let a: [u8; N] = [1, 2]; }",
        "fn f() { let N: [u8; N] = [1, 2]; }",
        "fn f() { let [N, x] = [1, 2]; let a: [u8; N] = [1, 2]; }",
        "fn f() { let (N, x) = (1, 2); let a: [u8; N] = [1, 2]; }",
        "fn f() { for N in 0..2 { let a: [u8; N] = [1, 2]; } }",
        "fn f() { for (let N = 0; N < 2; N += 1) { let a: [u8; N] = [1, 2]; } }",
        "fn f() { let N = 2; let g = fn() -> [u8; N] { return [1, 2]; }; }",
        "fn f() { let g = if true { let N = 2 in fn() -> [u8; N] { return [1, 2]; } } else { fn() -> [u8; 2] { return [1, 2]; } }; }",
        "fn f(x: i32) { match(x) { N => { let a: [u8; N] = [1, 2]; } } }",
        "struct S<N> { a: [u8; N] }",
        "fn f<N>() { let a: [u8; N] = [1, 2]; }",
    ] {
        let source = format!("const N: i32 = 2; {body}");
        let result = prepare(&parse(&source));
        assert!(
            result
                .diagnostics
                .iter()
                .any(|d| d.message.contains("runtime name `N`")),
            "{source}: {:?}",
            result.diagnostics
        );
        assert!(
            result.facts.array_lengths.values().any(Option::is_none),
            "{source}"
        );
    }
}

#[test]
fn exited_scopes_later_locals_and_length_internal_let_do_not_shadow_constants() {
    for body in [
        "fn f() { let a: [u8; N] = [1, 2]; let N = 1; }",
        "fn f() { if true { let N = 1; } let a: [u8; N] = [1, 2]; }",
        "fn f() { for N in 0..2 {} let a: [u8; N] = [1, 2]; }",
        "fn f() { let N = 1; let a: [u8; if true { let N = 2 in N } else { 2 }] = [1, 2]; }",
    ] {
        let source = format!("const N: i32 = 2; {body}");
        let (_, facts) = prepared(&source);
        assert_eq!(
            facts.array_lengths.values().copied().collect::<Vec<_>>(),
            vec![Some(2)],
            "{source}"
        );
    }
}

#[test]
fn regular_type_resolution_uses_lengths_for_nested_arrays_and_type_identity() {
    let (program, facts) = prepared(
        "const N: i32 = twice(1); const fn twice(n: i32) -> i32 { return n + n; } struct S { a: [[u8; N]; 1 + 2] } fn f(a: [u8; N]) -> [u8; 2] { return a; } fn g() { let a: [u8; N] = [1, 2]; f(a); }",
    );
    let mut diagnostics = Vec::new();
    let raw = super::super::collect_globals_with_constants(
        &program,
        &facts.index,
        facts.array_lengths.clone(),
        &mut diagnostics,
    );
    let mut declarations = super::super::DeclarationTypes::default();
    let (globals, moves) =
        super::super::resolve_globals(&program, &raw, &mut declarations, &mut diagnostics);
    let mut references = super::super::references::ReferenceTable::default();
    super::super::analyze_bodies(
        &program,
        &globals,
        &moves,
        &mut declarations,
        &mut references,
        &mut diagnostics,
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let signature = globals.signature_of("f").unwrap();
    assert_eq!(signature.params[0].ty, signature.return_type);
    let ResolvedType::Array { element, length } = &globals.structs[0].fields[0].ty else {
        panic!("array expected")
    };
    assert_eq!(*length, 3);
    assert_eq!(**element, signature.return_type);
}

#[test]
fn generic_type_resolution_preserves_lengths_in_templates_signatures_and_locals() {
    let (program, facts) = prepared(
        "const N: i32 = 1 + 1; struct S<T> { a: [T; N] } enum E<T> { V([T; N]) } fn f<T>(a: [T; N]) -> [T; 2] { let b: [u8; N + 1] = [1, 2, 3]; return a; } fn use_types(a: S<u8>, b: S<u8>, e: E<u8>) {}",
    );
    let mut diagnostics = Vec::new();
    let types = super::super::generic_types::collect_with_constants(
        &program,
        &facts.index,
        facts.array_lengths.clone(),
        &mut diagnostics,
    );
    let functions = super::super::generic_types::collect_function_declarations_with_constants(
        &program,
        &types,
        &facts.index,
        &mut diagnostics,
    );
    let instances = super::super::generic_types::instantiate(&program, &types, &mut diagnostics);
    let functions = super::super::generic_types::check_globals(
        &program,
        &types,
        &instances,
        functions,
        &mut diagnostics,
    );
    let frozen =
        super::super::generic_types::freeze(&program, instances, &mut diagnostics).unwrap();
    let inputs = super::super::generic_types::finish_globals(
        &program,
        &types,
        frozen,
        functions,
        &mut diagnostics,
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let signature = inputs.globals.signature_of("f").unwrap();
    assert_eq!(signature.params[0].ty, signature.return_type);
    let local = program.functions[0].body.statements.first().unwrap();
    let crate::ast::Statement::Let {
        value_type: Some(syntax),
        ..
    } = local
    else {
        panic!("annotation expected")
    };
    let expected = ResolvedType::Array {
        element: Box::new(super::super::primitive_type("u8").unwrap()),
        length: 3,
    };
    assert_eq!(
        inputs.globals.source_types.checked_type_at(syntax.span()),
        Some(&expected)
    );
    let use_signature = inputs.globals.signature_of("use_types").unwrap();
    assert_eq!(use_signature.params[0].ty, use_signature.params[1].ty);
    let ResolvedType::Struct(id) = use_signature.params[0].ty else {
        panic!("struct expected")
    };
    assert_eq!(
        inputs.globals.structs[id.0].fields[0].ty,
        ResolvedType::Array {
            element: Box::new(super::super::primitive_type("u8").unwrap()),
            length: 2
        }
    );
}

#[test]
fn concrete_object_size_limits_and_legacy_literals_reach_the_existing_pipeline() {
    for (element, count, oversized) in [
        ("u8", "9223372036854775807i64", false),
        ("u16", "4611686018427387903i64", false),
        ("u16", "4611686018427387904i64", true),
    ] {
        for body in [
            format!("struct S {{ a: [{element}; N] }}"),
            format!("struct S<T> {{ a: [T; N] }} fn f(a: S<{element}>) {{}}"),
            format!("fn f(a: [{element}; N]) {{}}"),
        ] {
            let source = format!("const N: i64 = {count}; {body}");
            let (program, facts) = prepared(&source);
            let result = super::super::analyze_pipeline_with_constants(&program, None, &facts);
            if oversized {
                let errors = result.unwrap_err();
                assert!(
                    errors
                        .iter()
                        .any(|d| d.message.contains("object size exceeds")),
                    "{source}: {errors:?}"
                );
            } else {
                assert!(result.is_ok(), "{source}: {result:?}");
            }
        }
    }
    let old = parse("struct S { a: [u8; 300u8] }");
    assert!(old.const_syntax.is_none());
    let model = super::super::analyze_pipeline(&old, None).unwrap();
    assert!(matches!(
        model.structs[0].fields[0].ty,
        ResolvedType::Array { length: 300, .. }
    ));
    let old_zero = parse("struct S { a: [u8; 0] }");
    let errors = super::super::analyze_pipeline(&old_zero, None).unwrap_err();
    assert_eq!(errors.len(), 1);
    assert_eq!(
        errors[0].message,
        "an array type cannot declare zero elements"
    );
}

#[test]
fn invalid_lengths_are_poisoned_once_and_keep_original_arithmetic_spans() {
    for (source, expected, offending) in [
        (
            "const BAD: i32 = 1 / 0; struct S { a: [u8; BAD], b: [u8; BAD] }",
            "division by zero",
            "0",
        ),
        (
            "const BAD: bool = 1; struct S { a: [u8; BAD] }",
            "expected `bool`",
            "1",
        ),
        (
            "const fn bad() -> i32 { return missing; } struct S { a: [u8; bad()] }",
            "undefined name",
            "missing",
        ),
        (
            "const fn bad() -> i32 { return missing; } struct S { a: [u8; if true { 2 } else { bad() }] }",
            "undefined name",
            "missing",
        ),
        (
            "struct S { a: [u8; 2147483647 + 1] }",
            "constant evaluation overflow",
            "2147483647 + 1",
        ),
        (
            "const fn div(n: i32) -> i32 { return 1 / n; } struct S { a: [u8; div(0)] }",
            "constant evaluation division by zero",
            "1 / n",
        ),
    ] {
        let program = parse(source);
        let prepared = prepare(&program);
        assert_eq!(
            prepared.diagnostics.len(),
            1,
            "{source}: {:?}",
            prepared.diagnostics
        );
        let error = &prepared.diagnostics[0];
        assert!(error.message.contains(expected), "{source}: {error:?}");
        assert_eq!(
            &source[error.span.start..error.span.end],
            offending,
            "{source}"
        );
        assert!(prepared.facts.array_lengths.values().all(Option::is_none));
        let mut diagnostics = Vec::new();
        let raw = super::super::collect_globals_with_constants(
            &program,
            &prepared.facts.index,
            prepared.facts.array_lengths.clone(),
            &mut diagnostics,
        );
        super::super::resolve_globals(&program, &raw, &mut Default::default(), &mut diagnostics);
        assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
    }
}

#[test]
fn long_binding_sequences_keep_linear_storage_and_can_be_dropped_on_the_test_stack() {
    let mut source = String::from("fn f() {");
    for i in 0..20_000 {
        source.push_str(&format!("let x{i} = 1;"));
    }
    source.push_str("let a: [u8; 1 + 1] = [1, 2]; }");
    let (program, facts) = prepared(&source);
    assert_eq!(
        facts.array_lengths.values().copied().collect::<Vec<_>>(),
        vec![Some(2)]
    );
    assert_eq!(
        uses::collect(&program, &Default::default())
            .values()
            .next()
            .unwrap()
            .shadows
            .len(),
        20_001
    );
    let legacy = parse("fn f() { let a = 1; }");
    assert!(uses::collect(&legacy, &Default::default()).is_empty());
    let constants_only = parse("const N: i32 = 2; fn f() { let a = 1; }");
    assert!(uses::collect(&constants_only, &Default::default()).is_empty());
}

#[test]
fn module_type_sites_use_their_own_constants_and_qualified_names_bypass_local_shadows() {
    use crate::modules::{InMemoryModuleSource, load_for_compilation};
    let mut modules = InMemoryModuleSource::new();
    modules.add_file("main.cyt", "import support; const N: i32 = 2; struct S { a: [u8; N] } fn f(N: i32) { let a: [u8; support.N] = [1, 2, 3]; }");
    modules.add_file("support.cyt", "pub const N: i32 = hidden(1); const fn hidden(n: i32) -> i32 { return n + 2; } pub struct S { a: [u8; N] }");
    let (loaded, _) = load_for_compilation("main.cyt", &modules).unwrap();
    let prepared = prepare(&loaded.program);
    assert!(
        prepared.diagnostics.is_empty(),
        "{:?}",
        prepared.diagnostics
    );
    let sites = uses::collect(&loaded.program, &prepared.facts.index.type_impl_headers);
    for (key, site) in sites {
        let expression = &loaded
            .program
            .const_syntax
            .as_ref()
            .unwrap()
            .array_length_expressions[&key];
        let expected = if matches!(expression, crate::ast::Expression::QualifiedName { .. })
            || site.module != crate::ast::ModuleId(0)
        {
            3
        } else {
            2
        };
        assert_eq!(prepared.facts.array_lengths[&key], Some(expected));
    }
    let model =
        super::super::analyze_pipeline_with_constants(&loaded.program, None, &prepared.facts);
    assert!(model.is_ok(), "{model:?}");
}

#[test]
fn bitwise_and_shift_array_lengths_resolve_equivalence_and_bounds() {
    let valid_source = "
        struct Wrap<T> { inner: T }
        const COUNT: i32 = (1 << 3) | 2;
        fn main() -> i32 {
            let a: [i32; 1 << 3] = [1, 2, 3, 4, 5, 6, 7, 8];
            let b: [i32; 8] = a;
            let w: Wrap<[u8; 8 >> 1]> = Wrap::<[u8; 4]> { inner: [1u8, 2u8, 3u8, 4u8] };
            let n: [i32; COUNT] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
            return b[0] + n[9] + (w.inner[3] as i32);
        }
    ";
    let (_program, facts) = prepared(valid_source);
    let mut lengths: Vec<_> = facts.array_lengths.values().copied().flatten().collect();
    lengths.sort();
    assert_eq!(lengths, vec![4, 8, 10]);

    let struct_source = "
        struct Wrap<T> { inner: T }
        struct Buf { bytes: [u8; ~0u8], w: Wrap<[u8; 8 >> 1]>, exact: Wrap<[u8; 4]> }
        fn f(a: [i32; 1 << 3], x: Wrap<[u8; 8 >> 1]>) {
            let b: [i32; 8] = a;
            let y: Wrap<[u8; 4]> = x;
            let z: [u8; (1 << 2) ^ 0] = x.inner;
            let m: i32 = b[0] + (y.inner[0] as i32) + (z[0] as i32);
        }
    ";
    let (program, facts) = prepared(struct_source);
    let model = super::super::analyze_pipeline_with_constants(&program, None, &facts);
    assert!(model.is_ok(), "{model:?}");
    assert!(facts.array_lengths.values().any(|&v| v == Some(255)));

    for (source, expected) in [
        (
            "struct S { a: [u8; (1 & 1) == 1] }",
            "array length must be an integer",
        ),
        (
            "struct S { a: [u8; 1u8 >> 1] }",
            "an array type cannot declare zero elements",
        ),
        (
            "struct S { a: [u8; 1i32 << 31] }",
            "array length must be positive",
        ),
        (
            "struct S { a: [u8; ~0i32] }",
            "array length must be positive",
        ),
        (
            "struct S { a: [u8; 1u64 << 63] }",
            "array length cannot exceed i64::MAX",
        ),
        ("struct S { a: [i32; 1i64 << 62] }", "object size exceeds"),
        (
            "struct S { a: [u8; 1i8 << (4 + 4)] }",
            "constant evaluation shift count out of range",
        ),
        (
            "struct S { a: [u8; 1 << (32)] }",
            "shift count `32` is out of range for `i32`: expected 0 to 31",
        ),
        (
            "struct S { a: [u8; -(~127i8)] }",
            "constant evaluation overflow",
        ),
        (
            "struct S { a: [u8; 1 / (~(-1i32))] }",
            "constant evaluation division by zero",
        ),
    ] {
        let program = parse(source);
        let prep = prepare(&program);
        let messages: Vec<String> = if prep.diagnostics.is_empty() {
            super::super::analyze_pipeline_with_constants(&program, None, &prep.facts)
                .unwrap_err()
                .into_iter()
                .map(|d| d.message)
                .collect()
        } else {
            prep.diagnostics
                .into_iter()
                .map(|d| d.message.clone())
                .collect()
        };
        assert!(
            messages.iter().any(|msg| msg.contains(expected)),
            "{source}: expected `{expected}`, got {messages:?}"
        );
    }
}
