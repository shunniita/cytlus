use super::*;
use crate::modules::{InMemoryModuleSource, LoadedProgram, load_for_compilation};

fn loaded(source: &str) -> (LoadedProgram, Option<crate::modules::BundledStd>) {
    let mut modules = InMemoryModuleSource::new();
    modules.add_file("main.cyt", source);
    load_for_compilation("main.cyt", &modules).unwrap()
}

fn analyze_loaded_instances(
    loaded: &mut LoadedProgram,
    standard: Option<crate::modules::BundledStd>,
) -> Result<FunctionInstances, Vec<crate::diagnostic::Diagnostic>> {
    let (checked, formats) = standard
        .map(|std| crate::synthesize_helpers(loaded, std))
        .unzip();
    analyze_function_instances_with_sources(
        &loaded.program,
        checked,
        None,
        Some(&loaded.sources),
        formats.as_ref(),
        false,
    )
}

fn ownership_source(body: &str, result: &str) -> String {
    format!(
        "import std; #[move] struct Handle {{ n: i32 }}
        struct Boxed {{ h: Handle }}
        fn consume(h: Handle) {{}} fn inspect(h: &Handle) {{}}
        fn inspect_box(b: &Boxed) {{}}
        fn helper(h: Handle) -> Handle {{ return h; }}
        fn choose(flag: bool) -> std.Result<i32, i32> {{
            if flag {{ return std.Result::<i32, i32>::Ok(1); }}
            return std.Result::<i32, i32>::Err(2);
        }}
        fn run(h: Handle, flag: bool) -> std.Result<{result}> {{ {body} }}"
    )
}

fn ownership_diagnostics(source: &str) -> Vec<crate::diagnostic::Diagnostic> {
    let (mut loaded, standard) = loaded(source);
    analyze_loaded_instances(&mut loaded, standard)
        .err()
        .unwrap_or_default()
}

#[test]
fn result_errdefer_move_accepts_direct_ok_and_checks_only_executing_cleanups() {
    for (result, body) in [
        (
            "Handle, i32",
            "errdefer consume(h); return std.Result::<Handle, i32>::Ok(h);",
        ),
        (
            "Handle, i32",
            "errdefer inspect(&h); return ((std.Result::<Handle, i32>::Ok(((h)))));",
        ),
        (
            "i32, i32",
            "errdefer inspect(&h); defer consume(h); return std.Result::<i32, i32>::Ok(11);",
        ),
        (
            "i32, i32",
            "defer consume(h); errdefer inspect(&h); return choose(flag);",
        ),
        (
            "i32, i32",
            "errdefer consume(h); defer inspect(&h); return std.Result::<i32, i32>::Err(0);",
        ),
        (
            "i32, i32",
            "errdefer consume(h); errdefer inspect(&h); return choose(flag);",
        ),
        (
            "i32, i32",
            "errdefer consume(h); errdefer consume(h); return std.Result::<i32, i32>::Ok(0);",
        ),
        (
            "i32, i32",
            "if flag { consume(h); return std.Result::<i32, i32>::Err(0); } errdefer consume(h); return choose(flag);",
        ),
        (
            "i32, i32",
            "if flag { let h = Handle { n: 2 }; consume(h); } errdefer consume(h); return std.Result::<i32, i32>::Err(0);",
        ),
        (
            "i32, i32",
            "let mut local = h; errdefer { inspect(&local); local.n = 2; consume(local); } local = Handle { n: 3 }; return choose(flag);",
        ),
        (
            "i32, i32",
            "errdefer consume(h); while flag { let local = Handle { n: 2 }; defer consume(local); if flag { break; } continue; } return choose(flag);",
        ),
        (
            "Handle, i32",
            "errdefer { let h = Handle { n: 2 }; consume(h); } return std.Result::<Handle, i32>::Ok(h);",
        ),
        (
            "i32, i32",
            "defer { while true {} } errdefer consume(h); errdefer inspect(&h); return choose(flag);",
        ),
        (
            "i32, i32",
            "errdefer inspect(&h); inspect(&h); let n = h.n; return std.Result::<i32, i32>::Ok(n);",
        ),
        (
            "Handle, i32",
            "errdefer consume(h); let result = std.Result::<Handle, i32>::Ok(Handle { n: 2 }); return result;",
        ),
        (
            "i32, i32",
            "errdefer consume(h); if flag { defer inspect(&h); return choose(flag); } return choose(flag);",
        ),
        (
            "Handle, i32",
            "errdefer consume(h); while flag { let local = Handle { n: 2 }; defer consume(local); if flag { return std.Result::<Handle, i32>::Ok(h); } break; } return std.Result::<Handle, i32>::Ok(h);",
        ),
        (
            "i32, i32",
            "errdefer consume(h); while flag { defer inspect(&h); if flag { return choose(flag); } continue; } return choose(flag);",
        ),
        (
            "i32, i32",
            "errdefer consume(h); let result = match(flag) { true => std.Result::<i32, i32>::Ok(1), false => std.Result::<i32, i32>::Err(2) }; return result;",
        ),
        (
            "i32, i32",
            "errdefer consume(h); let std.Option::Some(n) = std.Option::<i32>::Some(1) else { return choose(flag); }; return std.Result::<i32, i32>::Ok(n);",
        ),
    ] {
        let source = ownership_source(body, result);
        let diagnostics = ownership_diagnostics(&source);
        assert!(diagnostics.is_empty(), "{source}\n{diagnostics:?}");
    }
}

#[test]
fn result_errdefer_move_rejects_protected_moves_and_invalid_cleanup_order() {
    for (result, body, message, snippet) in [
        (
            "Handle, i32",
            "errdefer consume(h); defer inspect(&h); return std.Result::<Handle, i32>::Ok(h);",
            "cannot move a value protected by defer",
            "h",
        ),
        (
            "i32, Handle",
            "errdefer consume(h); return std.Result::<i32, Handle>::Err(h);",
            "cannot move a value protected by errdefer",
            "h",
        ),
        (
            "Handle, i32",
            "errdefer consume(h); return std.Result::<Handle, i32>::Ok(helper(h));",
            "cannot move a value protected by errdefer",
            "h",
        ),
        (
            "i32, i32",
            "errdefer consume(h); consume(h); return choose(flag);",
            "cannot move a value protected by errdefer",
            "h",
        ),
        (
            "Handle, i32",
            "errdefer consume(h); return match(flag) { true => std.Result::<Handle, i32>::Ok(h), false => std.Result::<Handle, i32>::Err(0) };",
            "cannot move a value protected by errdefer",
            "h",
        ),
        (
            "i32, i32",
            "errdefer inspect(&h); defer consume(h); return choose(flag);",
            "cannot move a value protected by errdefer",
            "h",
        ),
        (
            "i32, i32",
            "errdefer inspect(&h); defer consume(h); return std.Result::<i32, i32>::Err(0);",
            "cannot move a value protected by errdefer",
            "h",
        ),
        (
            "i32, i32",
            "errdefer inspect(&h); errdefer consume(h); return choose(flag);",
            "cannot move a value protected by errdefer",
            "h",
        ),
        (
            "i32, i32",
            "errdefer consume(h); errdefer consume(h); return std.Result::<i32, i32>::Err(0);",
            "cannot move a value protected by errdefer",
            "h",
        ),
        (
            "i32, i32",
            "defer inspect(&h); defer consume(h); errdefer { while true {} } return choose(flag);",
            "cannot move a value protected by defer",
            "h",
        ),
        (
            "Handle, i32",
            "consume(h); errdefer {} return std.Result::<Handle, i32>::Ok(h);",
            "use of moved value",
            "h",
        ),
        (
            "i32, i32",
            "consume(h); errdefer inspect(&h); return choose(flag);",
            "use of moved value",
            "h",
        ),
        (
            "Handle, i32",
            "errdefer consume(h); while flag { if flag { consume(h); continue; } break; } return std.Result::<Handle, i32>::Ok(h);",
            "cannot move a value protected by errdefer",
            "h",
        ),
        (
            "Handle, i32",
            "errdefer consume(h); if flag { defer inspect(&h); } consume(h); return std.Result::<Handle, i32>::Err(0);",
            "cannot move a value protected by errdefer",
            "h",
        ),
        (
            "i32, i32",
            "defer inspect(&h); defer consume(h); errdefer {} return choose(flag);",
            "cannot move a value protected by defer",
            "h",
        ),
        (
            "Handle, i32",
            "let b = Boxed { h: h }; errdefer inspect_box(&b); return std.Result::<Handle, i32>::Ok(b.h);",
            "cannot move a field out of a struct",
            "b.h",
        ),
        (
            "Handle, i32",
            "errdefer consume(h); while flag { defer inspect(&h); return std.Result::<Handle, i32>::Ok(h); } return std.Result::<Handle, i32>::Err(0);",
            "cannot move a value protected by defer",
            "h",
        ),
    ] {
        let source = ownership_source(body, result);
        let diagnostics = ownership_diagnostics(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains(message),
            "{source}\n{diagnostics:?}"
        );
        let span = diagnostics[0].span;
        assert_eq!(
            &source[span.start..span.end],
            snippet,
            "{source}\n{diagnostics:?}"
        );
    }
}

#[test]
fn result_errdefer_move_preserves_reference_parameter_restrictions() {
    let source = "import std; #[move] struct Handle {} fn inspect(h: &Handle) {}
        fn run(h: &Handle) -> std.Result<Handle, i32> {
            errdefer inspect(&h); return std.Result::<Handle, i32>::Ok(h);
        }";
    let diagnostics = ownership_diagnostics(source);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(
        diagnostics[0].message,
        "cannot move a value through a reference parameter"
    );
    let start = source.rfind("Ok(h)").unwrap() + 3;
    assert_eq!(diagnostics[0].span, Span::new(start, start + 1));
}

#[test]
fn result_errdefer_move_checks_unused_generic_declarations_and_distinct_instances() {
    for calls in ["", "fn main() { run::<Handle>(Handle {}); run::<i32>(1); }"] {
        let source = format!(
            "import std; #[move] struct Handle {{}} fn consume<T>(h: T) {{}}
            fn run<T>(h: T) -> std.Result<T, i32> {{
                errdefer consume::<T>(h); return std.Result::<T, i32>::Ok(h);
            }} {calls}"
        );
        assert!(ownership_diagnostics(&source).is_empty(), "{source}");
    }
    for body in [
        "errdefer consume::<T>(h); return std.Result::<i32, T>::Err(h);",
        "errdefer consume::<T>(h); return std.Result::<i32, T>::Err(helper::<T>(h));",
    ] {
        let source = format!(
            "import std; fn consume<T>(h: T) {{}}
            fn helper<T>(h: T) -> T {{ return h; }}
            fn unused<T>(h: T) -> std.Result<i32, T> {{ {body} }}"
        );
        let diagnostics = ownership_diagnostics(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "cannot move a value protected by errdefer"
        );
        let start = source.rfind("(h)").unwrap() + 1;
        assert_eq!(diagnostics[0].span, Span::new(start, start + 1));
    }
}

#[test]
fn result_errdefer_ordinary_body_retains_return_variants() {
    let (mut loaded, standard) = loaded(
        "import std; fn f() -> std.Result<i32, bool> { errdefer {} return std.Result::<i32, bool>::Err(false); }",
    );
    let validated = crate::validated::analyze_loaded(&mut loaded, standard).unwrap();
    let (id, function) = validated
        .defined_functions()
        .find(|(_, function)| function.name.value == "f")
        .unwrap();
    let model = validated.body(Some(id));
    let result = model.standard_result_of_id(id).unwrap();
    assert_eq!(
        model.signatures[id.0].return_type,
        ResolvedType::Enum(result.enum_id)
    );
    let Statement::Return {
        return_value: Some(value),
        ..
    } = &function.body.statements[1]
    else {
        panic!("expected return")
    };
    assert_eq!(
        model.constructor_at(value.span()),
        Some(ConstructorSite {
            enum_id: result.enum_id,
            variant_id: result.err_variant
        })
    );
    assert_eq!(
        model.enum_schema(result.enum_id).variant("Ok").unwrap().id,
        result.ok_variant
    );
}

#[test]
fn result_errdefer_unused_declaration_retains_opaque_result_variants() {
    let (mut loaded, standard) = loaded(
        "import std; fn unused<T, E>(x: T) -> std.Result<T, E> {
            errdefer {} return std.Result::<T, E>::Ok(x);
        }",
    );
    let (bodies, diagnostics, _) = check_loaded_declarations(&mut loaded, standard);
    let program = &loaded.program;
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let (id, definition) = program
        .functions
        .iter()
        .enumerate()
        .find(|(_, function)| function.name.value == "unused")
        .unwrap();
    let id = FunctionId(id);
    let result = bodies
        .standard_results
        .iter()
        .find(|(function, _)| *function == id)
        .unwrap()
        .1;
    let Statement::Return {
        return_value: Some(value),
        ..
    } = &definition.body.statements[1]
    else {
        panic!("expected return")
    };
    assert_eq!(
        bodies.constructors.constructor_at(value.span()),
        Some(ConstructorSite {
            enum_id: result.enum_id,
            variant_id: result.ok_variant
        })
    );
    assert_ne!(result.ok_variant, result.err_variant);
}

#[test]
fn result_errdefer_instance_facts_distinguish_identical_source_spans() {
    let (mut loaded, standard) = loaded(
        "import std; fn f<T, E>(x: T) -> std.Result<T, E> {
            errdefer {} return std.Result::<T, E>::Ok(x);
        } fn normal() -> std.Result<i32, bool> { errdefer {} return std.Result::<i32, bool>::Err(false); }
        fn main() { f::<i32, str>(1); f::<bool, i64>(false); }",
    );
    let analysis = analyze_loaded_instances(&mut loaded, standard).unwrap();
    let first = loaded.program.functions.len() + loaded.program.extern_functions.len();
    let mut results = Vec::new();
    let mut spans = Vec::new();
    for (index, declaration) in analysis.declarations.iter().enumerate() {
        let id = FunctionId(first + index);
        let body = &analysis.bodies[&id];
        let result = body.standard_result_of_id(id).unwrap();
        let definition = &loaded.program.functions[declaration.0];
        let Statement::Return {
            return_value: Some(value),
            ..
        } = &definition.body.statements[1]
        else {
            panic!("expected return")
        };
        assert_eq!(
            body.signatures[id.0].return_type,
            ResolvedType::Enum(result.enum_id)
        );
        assert_eq!(
            body.constructor_at(value.span()),
            Some(ConstructorSite {
                enum_id: result.enum_id,
                variant_id: result.ok_variant
            })
        );
        let schema = body.enum_schema(result.enum_id);
        assert_eq!(schema.variant("Err").unwrap().id, result.err_variant);
        assert!(matches!(
            schema.variant("Ok").unwrap().payload[0].ty,
            ResolvedType::Int { .. } | ResolvedType::Bool
        ));
        results.push(result);
        spans.push(value.span());
    }
    assert_eq!(results.len(), 2);
    assert_eq!(spans[0], spans[1]);
    assert_ne!(results[0].enum_id, results[1].enum_id);
    let normal = loaded
        .program
        .functions
        .iter()
        .position(|function| function.name.value == "normal")
        .unwrap();
    let id = FunctionId(normal);
    assert!(analysis.bodies[&id].standard_result_of_id(id).is_some());
}
