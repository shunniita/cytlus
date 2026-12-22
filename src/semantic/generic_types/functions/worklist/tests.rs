use super::*;

mod arithmetic_bounds;
use crate::diagnostic::{Diagnostic, SemanticDiagnostic};
use crate::lexer::Lexer;
use crate::parser::Parser;
use std::fmt::Write;
use std::time::{Duration, Instant};

fn parse(source: &str) -> Program {
    let mut parser = Parser::new(Lexer::new(source.into()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    program
}

fn analyze(program: &Program) -> InstanceAnalysis {
    let (bodies, mut diagnostics, signature_errors) = check_function_bodies(program, None);
    let mut result = check_instances(
        program,
        None,
        &bodies,
        &diagnostics,
        &signature_errors,
        None,
    );
    diagnostics.append(&mut result.diagnostics);
    result.diagnostics = diagnostics;
    result
}

#[test]
fn generic_associated_calls_record_only_successful_edges_including_literals() {
    let declaration = concat!(
        "struct Point {} impl Point { fn take(x: i32) -> i32 { return x; } } ",
        "fn take(x: i32) -> i32 { return 0; } ",
        "fn g<T>() { Point::take(1); Point::take(missing); ",
        "let f = fn() -> i32 { Point::take(other); return Point::take(2); }; }",
    );
    for invocation in ["", "fn main() { g::<bool>(); }"] {
        let source = format!("{declaration}{invocation}");
        let mut program = parse(&source);
        associated_paths::classify(&mut program, &Default::default());
        let facts = const_eval::prepare(&program).facts;
        let (bodies, diagnostics, signatures) =
            check_function_bodies_with_constants(&program, None, &facts);
        let span = |text: &str| {
            let start = source.find(text).unwrap();
            Span::new(start, start + text.len())
        };
        assert_eq!(
            diagnostics
                .iter()
                .map(|d| &d.diagnostic)
                .collect::<Vec<_>>(),
            [
                &Diagnostic::new("undefined variable `missing`", span("missing")),
                &Diagnostic::new("undefined variable `other`", span("other")),
            ]
        );
        let targets = bodies.direct_call_targets();
        let target = FunctionId(0);
        for call in ["Point::take(1)", "Point::take(2)"] {
            assert_eq!(targets.get(&span(call)), Some(&target));
        }
        for call in ["Point::take(missing)", "Point::take(other)"] {
            assert!(!targets.contains_key(&span(call)));
        }
        let result = check_instances_with_constants(
            &program,
            None,
            &bodies,
            &diagnostics,
            &signatures,
            None,
            &facts,
        );
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        assert_eq!(result.edges, if invocation.is_empty() { 0 } else { 3 });
        if !invocation.is_empty() {
            let instance = FunctionId(program.functions.len());
            let facts = result
                .body_analyses
                .get(crate::types::BodyId::Function(
                    crate::types::BodyOwner::Concrete(instance),
                ))
                .unwrap();
            assert_eq!(
                facts.calls,
                [(
                    span("Point::take(1)"),
                    crate::types::CallTarget::Direct(target)
                )]
            );
            let literal = result.body_analyses.get(facts.children[0].1).unwrap();
            assert_eq!(
                literal.calls,
                [(
                    span("Point::take(2)"),
                    crate::types::CallTarget::Direct(target)
                )]
            );
        }
    }
}

#[test]
fn associated_call_reentry_uses_the_path_span_and_keeps_same_type_recursion() {
    for argument in ["bool", "i32"] {
        for body in [
            "return Point::hop();",
            "let hop = fn() -> i32 { return Point::hop(); }; return hop();",
        ] {
            let source = format!(
                "struct Point {{}}\n\
                 impl Point {{ fn hop() -> i32 {{ return g::<{argument}>(); }} }}\n\
                 fn g<T>() -> i32 {{ {body} }}\n\
                 fn main() -> i32 {{ return g::<bool>(); }}"
            );
            let mut program = parse(&source);
            associated_paths::classify(&mut program, &Default::default());
            let preparation = const_eval::prepare(&program);
            let locate = |span| crate::diagnostic::source_position(&source, "reentry.cyt", span);
            let result = analyze_prepared_function_instances(
                &program,
                None,
                Some(&locate),
                &preparation.facts,
                &preparation.diagnostics,
                Default::default(),
                false,
            );
            if argument == "bool" {
                let analysis = result.unwrap_or_else(|errors| panic!("{errors:?}"));
                assert_eq!(analysis.declarations, [FunctionId(1)]);
            } else {
                let diagnostics = result.err().unwrap();
                let start = source.find("g::<i32>()").unwrap();
                let call_column = if body.starts_with("return") { 27 } else { 51 };
                assert_eq!(
                    diagnostics,
                    [Diagnostic::new(
                        format!(
                            "generic function re-entry with different type arguments: g::<bool> (requested at reentry.cyt:4:27) --[Point::hop(...) at reentry.cyt:3:{call_column}] -> Point.hop --[reentry.cyt:2:39] -> g::<i32>"
                        ),
                        Span::new(start, start + "g::<i32>()".len()),
                    )]
                );
            }
        }
    }
}

#[test]
fn associated_call_reentry_keeps_qualified_and_self_spellings() {
    let root = concat!(
        "import support;\n",
        "struct Hook {}\n",
        "impl support.Mark for Hook {\n",
        "    fn mark(p: Self) -> i32 { return support.Point::via(); }\n",
        "}\n",
        "fn main() -> i32 { return support.g::<Hook>(Hook {}); }",
    );
    let support = concat!(
        "pub trait Mark { fn mark(p: Self) -> i32; }\n",
        "pub struct Point {}\n",
        "impl Point {\n",
        "    pub fn via() -> i32 { return Self::hop(); }\n",
        "    fn hop() -> i32 { return g::<Point>(Point {}); }\n",
        "}\n",
        "impl Mark for Point { fn mark(p: Self) -> i32 { return 0; } }\n",
        "pub fn g<T: Mark>(p: T) -> i32 { return Mark::<T>::mark(p); }",
    );
    let mut sources = crate::modules::InMemoryModuleSource::new();
    sources.add_file("root.cyt", root);
    sources.add_file("support.cyt", support);
    let (loaded, _) = crate::modules::load_for_compilation("root.cyt", &sources).unwrap();
    let locate = |span| {
        let (file, local) = loaded.sources.locate(span);
        crate::diagnostic::source_position(&file.source, &file.display_path, local)
    };
    let diagnostics = analyze_function_instances(&loaded.program, None, Some(&locate))
        .err()
        .unwrap();
    let [diagnostic] = diagnostics.as_slice() else {
        panic!("{diagnostics:?}");
    };
    assert_eq!(
        diagnostic.message,
        concat!(
            "generic function re-entry with different type arguments: ",
            "g::<Hook> (requested at root.cyt:6:27) --[support.cyt:8:41] ",
            "-> Mark::<Hook>::mark --[support.Point::via(...) at root.cyt:4:38] ",
            "-> support.Point.via --[Self::hop(...) at support.cyt:4:34] ",
            "-> support.Point.hop --[support.cyt:5:30] -> g::<support.Point>"
        )
    );
    let (file, local) = loaded.sources.locate(diagnostic.span);
    assert_eq!(file.display_path, "support.cyt");
    assert_eq!(&file.source[local.start..local.end], "g::<Point>(Point {})");
}

#[test]
fn concrete_match_patterns_keep_type_parameter_shadowing() {
    let source = concat!(
        "enum Other { W } enum E { V } ",
        "fn f<E>(x: Other) { match (x) { E::V() => {} } } ",
        "fn main() { f::<i32>(Other::W()); }",
    );
    let pattern = source.find("E::V").unwrap();
    assert_eq!(
        check_generic_function_declarations(&parse(source), None),
        [Diagnostic::new(
            "opaque type parameter `E` cannot name a match pattern",
            Span::new(pattern, pattern + 1),
        )]
    );
}

#[test]
fn opaque_match_scrutinee_is_diagnosed_at_declaration_only() {
    let source = concat!(
        "enum E { V } fn f<E>(x: E) { match (x) { E::V() => {} } } ",
        "fn main() { f::<i32>(1); }",
    );
    let scrutinee = source.find("match (x)").unwrap() + "match (".len();
    let pattern = source.find("E::V").unwrap();
    assert_eq!(
        check_generic_function_declarations(&parse(source), None),
        [
            Diagnostic::new(
                "`match` scrutinee must be an enum, a struct, a tuple, an array, an integer, `char`, `bool`, `str`, `f32`, or `f64`, found `E`",
                Span::new(scrutinee, scrutinee + 1),
            ),
            Diagnostic::new(
                "opaque type parameter `E` cannot name a match pattern",
                Span::new(pattern, pattern + 1),
            ),
        ]
    );
}

#[test]
fn opaque_literal_patterns_are_diagnosed_at_declaration_only() {
    let source = concat!(
        "enum Box<T> { Some(T), None } ",
        "fn f<T>(b: Box<T>) -> i32 { match (b) { Box::Some(0) => {}, Box::None() => {} } return 0; } ",
        "fn main() -> i32 { return f::<i32>(Box::<i32>::Some(1)); }",
    );
    let literal = source.find("0").unwrap();
    assert_eq!(
        check_generic_function_declarations(&parse(source), None),
        [Diagnostic::new(
            "an integer literal pattern cannot match `T`",
            Span::new(literal, literal + 1),
        )]
    );
}

#[test]
fn observed_generic_payload_bindings_are_diagnosed_at_declaration_only() {
    let declaration = concat!(
        "enum Box<T> { Some(T), None } #[move] struct Owned {} ",
        "fn f<T>(b: Box<T>, fallback: T) -> T { ",
        "return match (&b) { Box::Some(captured) => captured, Box::None() => fallback }; } ",
    );
    let binding = declaration.find("captured").unwrap();
    let expected = Diagnostic::new(
        "cannot bind a move payload in an observed `match`; use `_` to ignore it",
        Span::new(binding, binding + "captured".len()),
    );
    for call in [
        "",
        "fn main() -> i32 { return f::<i32>(Box::<i32>::Some(1), 0); }",
        "fn use_owned() -> Owned { return f::<Owned>(Box::<Owned>::Some(Owned {}), Owned {}); }",
    ] {
        let program = parse(&format!("{declaration}{call}"));
        let result = analyze(&program);
        assert_eq!(
            result
                .diagnostics
                .iter()
                .map(|d| &d.diagnostic)
                .collect::<Vec<_>>(),
            [&expected],
            "{call}"
        );
        assert_eq!(
            result.instance_declarations.len(),
            usize::from(!call.is_empty())
        );
        assert!(
            result
                .bodies
                .values()
                .flatten()
                .all(|model| model.match_sites().is_empty()),
            "{call}"
        );
    }
}

#[test]
fn nonexhaustive_match_still_checks_ownership_in_a_generic_instance() {
    let program = parse(concat!(
        "enum Flag { On, Off } #[move] struct Handle {} ",
        "fn f<T>(value: T) { match (Flag::On()) { Flag::On() => {} } let a = value; let b = value; } ",
        "fn main() { f::<Handle>(Handle {}); }",
    ));
    let (bodies, _, signature_errors) = check_function_bodies(&program, None);
    // 宣言時と同じ診断を除く処理を通さず、具体化した本体で検出した診断を確かめる。
    let result = check_instances(&program, None, &bodies, &[], &signature_errors, None);
    let messages: Vec<_> = result
        .diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "use of moved value (in f::<Handle>)",
            "non-exhaustive `match` on enum `Flag`: missing variant(s): Off; `Flag::Off()` is not covered (in f::<Handle>)",
        ]
    );
}

#[test]
fn invalid_array_signatures_report_once_per_instance() {
    for (source, type_arguments) in [
        (
            concat!(
                "#[move] struct Owned {} fn t<U>(x: [U; 1]) {} ",
                "fn main() { t::<Owned>([Owned {}]); t::<Owned>([Owned {}]); }",
            ),
            "<Owned>",
        ),
        (
            concat!(
                "#[move] struct Owned {} fn t<U>(x: [U; 1]) {} ",
                "fn f<U>(x: U, y: U) { t::<U>([x]); t::<U>([y]); } ",
                "fn main() { f::<Owned>(Owned {}, Owned {}); }",
            ),
            "<U>",
        ),
    ] {
        let call_prefix = format!("t::{type_arguments}");
        assert_eq!(source.matches(&call_prefix).count(), 2);
        let cause = source.find("[U; 1]").unwrap();
        let expected = [Diagnostic::new(
            "array element types cannot contain move types (in t::<Owned>)",
            Span::new(cause, cause + "[U; 1]".len()),
        )];
        assert_eq!(
            check_generic_function_declarations(&parse(source), None),
            expected,
            "{source}"
        );
    }
}

#[test]
fn invalid_array_signature_preserves_independent_element_diagnostics() {
    let source = concat!(
        "#[move] struct Owned {} fn t<U>(x: [U; 1]) {} ",
        "fn main() { t::<Owned>([missing]); }",
    );
    let cause = source.find("[U; 1]").unwrap();
    let missing = source.find("missing").unwrap();
    assert_eq!(
        check_generic_function_declarations(&parse(source), None),
        [
            Diagnostic::new(
                "array element types cannot contain move types (in t::<Owned>)",
                Span::new(cause, cause + "[U; 1]".len()),
            ),
            Diagnostic::new(
                "undefined variable `missing`",
                Span::new(missing, missing + "missing".len()),
            ),
        ]
    );
}

fn target(model: &SemanticModel, site: Span) -> FunctionId {
    model.call_function_at(site).unwrap()
}

fn calls(function: &crate::ast::FunctionDef) -> Vec<Span> {
    let mut spans: Vec<_> = body_expressions(&function.body)
        .iter()
        .filter(|expr| matches!(expr, Expression::Call { .. }))
        .map(|expr| expr.span())
        .collect();
    spans.sort_by_key(|span| (span.start, span.end));
    spans
}

#[test]
fn keys_share_across_roots_and_include_declaration_order_and_phantom_arguments() {
    let program = parse(concat!(
        "struct Ph<T> {} extern \"C\" fn external(); ",
        "fn a<T,U>() {} fn b<T,U>() {} ",
        "fn roots() { if false { a::<i32,bool>(); } a::<bool,i32>(); b::<i32,bool>(); ",
        "a::<[i32;2],bool>(); a::<[i32;3],bool>(); a::<Ph<i32>,bool>(); a::<Ph<bool>,bool>(); } ",
        "fn unused() { defer a::<i32,bool>(); }",
    ));
    let result = analyze(&program);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let roots = result.bodies[&FunctionId(2)].as_ref().unwrap();
    let targets: HashSet<_> = calls(&program.functions[2])
        .into_iter()
        .map(|span| target(roots, span))
        .collect();
    let first = target(roots, calls(&program.functions[2])[0]);
    assert!(
        targets
            .iter()
            .all(|id| id.0 >= 5 && result.bodies[id].is_some())
    );
    assert_eq!(targets.len(), 7);
    assert_eq!(result.bodies.len(), 9);
    assert_eq!(
        first,
        target(
            result.bodies[&FunctionId(3)].as_ref().unwrap(),
            calls(&program.functions[3])[0]
        )
    );
}

#[test]
fn same_key_self_and_mutual_recursion_use_reserved_function_ids() {
    let program = parse(concat!(
        "fn f<T>(x:T) -> T { if false { return f::<T>(x); } return g::<T>(x); } ",
        "fn g<T>(x:T) -> T { return f::<T>(x); } fn main() -> i32 { return f::<i32>(1); }",
    ));
    let result = analyze(&program);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let f = FunctionId(3);
    let g = FunctionId(4);
    assert_eq!(result.bodies.len(), 3);
    let model = result.bodies[&f].as_ref().unwrap();
    assert_eq!(target(model, calls(&program.functions[0])[0]), f);
    assert_eq!(target(model, calls(&program.functions[0])[1]), g);
    assert_eq!(
        target(
            result.bodies[&g].as_ref().unwrap(),
            calls(&program.functions[1])[0]
        ),
        f
    );
}

#[test]
fn first_parent_stops_unbounded_growth_and_reports_the_source_edge() {
    let source = "struct Wrap<T> {} fn f<T>() { f::<Wrap<T>>(); } fn main() { f::<i32>(); }";
    let program = parse(source);
    let result = analyze(&program);
    assert_eq!(result.bodies.len(), 2);
    assert_eq!(result.diagnostics.len(), 1, "{:?}", result.diagnostics);
    let diagnostic = &result.diagnostics[0];
    assert_eq!(
        &source[diagnostic.span.start..diagnostic.span.end],
        "f::<Wrap<T>>()"
    );
    assert!(
        diagnostic.message.ends_with("f::<i32> -> f::<Wrap<i32>>"),
        "{diagnostic:?}"
    );
}

#[test]
fn joins_preserve_independent_facts_and_reject_a_cached_target_through_an_ordinary_function() {
    let generic = "fn f<T>() { bridge(); } fn join<T>() { f::<bool>(); }";
    let roots = "fn bridge() { join::<bool>(); } fn seed() { f::<i32>(); }";
    let reverse = "fn seed() { f::<i32>(); } fn bridge() { join::<bool>(); }";
    for order in [roots, reverse] {
        let program = parse(&format!("{generic} {order}"));
        let first = analyze(&program).diagnostics;
        assert_eq!(analyze(&program).diagnostics, first);
        assert_eq!(first.len(), 1, "{first:?}");
        assert!(
            first[0]
                .message
                .ends_with("f::<i32> -> bridge -> join::<bool> -> f::<bool>"),
            "{first:?}"
        );
    }

    for branches in [
        "join::<i32>(); join::<bool>();",
        "join::<bool>(); join::<i32>();",
    ] {
        let program = parse(&format!(
            "fn join<T>() {{ end::<i32>(); }} fn end<T>() {{}} fn main() {{ {branches} }}"
        ));
        let result = analyze(&program);
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        assert_eq!(result.bodies.len(), 4);
    }
}

#[test]
fn thirty_joining_stages_prepare_each_key_once_with_bounded_fact_scans() {
    let n = 30;
    let mut source = String::from("fn main() { g1::<i32>(); }");
    for i in 1..n {
        let next = i + 1;
        write!(
            source,
            "fn g{i}<T>() {{ g{next}::<i32>(); g{next}::<bool>(); }}"
        )
        .unwrap();
    }
    write!(source, "fn g{n}<T>() {{}}").unwrap();
    let program = parse(&source);
    let start = Instant::now();
    let result = analyze(&program);
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let instances = 2 * n - 1;
    assert_eq!(result.bodies.len(), 1 + instances);
    assert!(result.bodies.values().all(Option::is_some));
    assert_eq!(result.facts, 1 + 2 * (n - 1) * (n - 1) + 2 * (n - 1));
    assert!(result.scans <= result.bodies.len() * result.edges);
    eprintln!(
        "instances={instances} facts={} edges={} scans={} elapsed={elapsed:?}",
        result.facts, result.edges, result.scans
    );
}

#[test]
fn named_types_from_instance_bodies_are_shared_but_plans_are_per_function() {
    let program = parse(concat!(
        "#[move] struct Owned {} enum Option<T> { None, Some(T, i32) } ",
        "fn wrap<T>(value:T, tag:i32) -> Option<T> { let local: Option<T> = Option::<T>::Some(pass::<T>(value), stamp()); return local; } ",
        "fn pass<T>(value:T) -> T { return value; } fn stamp() -> i32 { return 1; } ",
        "fn copy() { let value = wrap::<i32>(pass::<i32>(42), stamp()); let a = value; let b = value; } ",
        "fn take() { let value = wrap::<Owned>(Owned {}, 0); let a = value; }",
    ));
    let result = analyze(&program);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let result = result.into_codegen(&program);
    let copy = &result.bodies[&FunctionId(3)];
    let take = &result.bodies[&FunctionId(4)];
    let copy_id = target(copy, calls(&program.functions[3])[0]);
    let take_id = target(take, calls(&program.functions[4])[0]);
    let a = &result.bodies[&copy_id];
    let b = &result.bodies[&take_id];
    assert_ne!(
        a.signatures[copy_id.0].return_type,
        b.signatures[take_id.0].return_type
    );
    assert!(
        copy.used_types_of_id(FunctionId(3))
            .contains(&a.signatures[copy_id.0].return_type)
    );
    assert!(
        take.used_types_of_id(FunctionId(4))
            .contains(&b.signatures[take_id.0].return_type)
    );
    let constructor_site = body_expressions(&program.functions[0].body)
        .into_iter()
        .find(|expression| matches!(expression, Expression::Constructor { .. }))
        .unwrap()
        .span();
    let concrete_a = a.constructors.constructor_at(constructor_site).unwrap();
    let concrete_b = b.constructors.constructor_at(constructor_site).unwrap();
    assert_ne!(concrete_a.enum_id, concrete_b.enum_id);
    assert!(
        !copy
            .evaluation
            .plans_at(calls(&program.functions[3])[0])
            .is_empty()
    );
    assert_ne!(
        a.evaluation.plans_at(constructor_site),
        b.evaluation.plans_at(constructor_site)
    );
    assert_ne!(a.evaluation.temp_requests(), b.evaluation.temp_requests());

    let source = concat!(
        "#[move] struct Owned {} enum Option<T> { None, Some(T) } ",
        "fn wrap<T>(x:T) -> Option<T> { return Option::<T>::Some(x); } ",
        "fn bad() { let value = wrap::<Owned>(Owned {}); let a = value; let b = value; }",
    );
    let diagnostics = check_generic_function_declarations(&parse(source), None);
    assert!(
        diagnostics
            .iter()
            .any(|error| error.message.contains("move")),
        "{diagnostics:?}"
    );
}

#[test]
fn type_use_failures_preserve_other_instances_and_symbolic_types_do_not_leak() {
    let program = parse(concat!(
        "#[move] struct Owned {} struct Box<T> {} struct Phantom<T> {} ",
        "fn unused<T>() { let p = Phantom::<T> {}; let a: [Owned;1] = []; } ",
        "fn invalid_size() { size::<i64>(); } fn size<T>() { let x: [T; 9223372036854775807] = []; } ",
        "fn invalid_array() { sink::<[Owned;1]>(); } fn sink<T>() {} ",
        "fn bad() { missing(); } fn valid() { sink::<Box<i32>>(); }",
    ));
    let result = analyze(&program);
    for message in [
        "array element types",
        "object size exceeds",
        "undefined function `missing`",
    ] {
        assert!(
            result
                .diagnostics
                .iter()
                .any(|d| d.message.contains(message)),
            "{message}: {:?}",
            result.diagnostics
        );
    }
    let good = result.bodies[&FunctionId(6)].as_ref().unwrap();
    assert!(good.structs.iter().all(|schema| schema.name != "Phantom"));
    assert!(good.structs.iter().any(|schema| schema.name == "Box"));
}

#[test]
fn substitutions_can_create_a_type_used_only_in_the_body() {
    let program = parse(concat!(
        "struct Box<T> { value: T } ",
        "fn store<T>(value:T) { let boxed = Box::<T> { value: value }; } ",
        "fn first() { store::<[i32;2]>([1,2]); } ",
        "fn second() { store::<[i32;2]>([3,4]); }",
    ));
    let result = analyze(&program);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let instance = FunctionId(3);
    let model = result.bodies[&instance].as_ref().unwrap();
    assert_eq!(model.structs.len(), 1);
    let ResolvedType::Array { length, .. } = model.structs[0].fields[0].ty else {
        panic!("expected substituted array field");
    };
    assert_eq!(length, 2);
    assert!(
        model
            .used_types_of_id(instance)
            .contains(&ResolvedType::Struct(StructId(0)))
    );
    for index in [1, 2] {
        assert_eq!(
            target(
                result.bodies[&FunctionId(index)].as_ref().unwrap(),
                calls(&program.functions[index])[0]
            ),
            instance
        );
    }
}

#[test]
fn public_compilation_returns_concrete_diagnostics() {
    for (source, expected) in [
        (
            "fn grow<T>() { grow::<[T;1]>(); } fn main() { grow::<i32>(); }",
            "--[main.cyt:1:16] -> grow::<[i32; 1]>",
        ),
        (
            "fn wrap<T>() { let a: [T; 9223372036854775807] = [0]; } fn dead() { wrap::<i64>(); }",
            "object size exceeds",
        ),
    ] {
        let failure = crate::compile(crate::CompileInput {
            source_name: "main.cyt",
            source,
        })
        .unwrap_err();
        assert!(
            failure
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains(expected)),
            "{expected}: {:?}",
            failure.diagnostics
        );
    }
}

#[test]
fn a_failed_instance_keeps_a_successful_sibling_at_the_same_source_span() {
    let program = parse(concat!(
        "struct Big<T> { items: [T; 4611686018427387904] } ",
        "fn f<T>(value:T) { let empty = Marker::<Big<T>> {}; } ",
        "struct Marker<T> {} ",
        "fn dead() { f::<i64>(0); f::<bool>(false); }",
    ));
    let result = analyze(&program);
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.message.contains("object size exceeds")),
        "{:?}",
        result.diagnostics
    );
    assert!(result.bodies[&FunctionId(2)].is_none());
    assert!(result.bodies[&FunctionId(3)].is_some());
}

#[test]
fn concrete_slice_bodies_plan_and_generate_borrows_reads_and_defer() {
    use crate::types::{EvaluationPlan, OperandCapture, ReferenceArgumentKind, TempRole};
    let source = "fn tick() -> i32 { return 0; } fn take(xs: &[i32], n: i32) {} fn use_slice<T>(xs: &[[i32; 2]], v: T) { take(&xs[0], tick()); let a = xs[0][tick()]; defer take(&xs[0], tick()); } fn main() { let a: [[i32; 2]; 1] = [[1, 2]]; use_slice::<bool>(&a, true); }";
    let program = parse(source);
    let mut instances = analyze(&program);
    assert!(
        instances.diagnostics.is_empty(),
        "{:?}",
        instances.diagnostics
    );
    instances.plan_evaluations(&program);
    let body = instances
        .bodies
        .values()
        .filter_map(Option::as_ref)
        .find(|body| {
            body.evaluation_temp_requests()
                .iter()
                .any(|request| request.key.role == TempRole::SliceDescriptor)
        })
        .unwrap();
    let calls: Vec<_> = body
        .evaluation_plan_sites()
        .filter(|(_, kind)| *kind == crate::types::EvaluationPlanKind::OrderedValues)
        .collect();
    assert_eq!(calls.len(), 2);
    for (site, _) in calls {
        assert!(
            matches!(body.evaluation_plans_at(site), [EvaluationPlan::OrderedValues { captures }] if matches!(captures.as_slice(), [OperandCapture::SliceDescriptor { kind: ReferenceArgumentKind::ArraySlice { length: 2 }, .. }]))
        );
    }
    assert!(
        body.evaluation_temp_requests()
            .iter()
            .any(|request| request.key.role == TempRole::AccessIndex)
    );
    instances.into_codegen(&program);
    crate::compile(crate::CompileInput {
        source_name: "slices.cyt",
        source,
    })
    .unwrap();
}

fn analyze_with_builtin_bounds(source: &str) -> (Vec<SemanticDiagnostic>, InstanceAnalysis) {
    let mut program = parse(source);
    crate::trait_paths::rewrite(&mut program);
    let prepared = const_eval::prepare(&program);
    assert_eq!(prepared.diagnostics, []);
    let (bodies, declared, signature_errors) =
        check_function_bodies_with_constants(&program, None, &prepared.facts);
    let locate = |span| crate::diagnostic::source_position(source, "main.cyt", span);
    let instances = check_instances_with_constants(
        &program,
        None,
        &bodies,
        &declared,
        &signature_errors,
        Some(&locate),
        &prepared.facts,
    );
    (declared, instances)
}

fn site(source: &str, text: &str) -> Span {
    let start = source.rfind(text).unwrap();
    Span::new(start, start + text.len())
}

fn check_unit_position(source: &str, already_reported: &[SemanticDiagnostic]) -> InstanceAnalysis {
    let mut program = parse(source);
    crate::trait_paths::rewrite(&mut program);
    let (mut bodies, declared, signatures) = check_function_bodies(&program, None);
    assert_eq!(declared, []);
    // Unit の推論を解禁する前に、解決済みの see の型引数だけを差し替える。
    for target in bodies.call_functions.generic_targets.values_mut() {
        if program.functions[target.function.0].name.value == "see" {
            let inferred = target.inferred.as_mut().unwrap();
            inferred.0[0] = SymbolicType::Primitive(ResolvedType::Unit);
        }
    }
    check_instances(&program, None, &bodies, already_reported, &signatures, None)
}

#[test]
fn invalid_unit_position_stops_before_reserving_a_shared_instance() {
    let source = "fn see<T>(v: &T) {} fn main() { let v = 1i32; see(&v); see(&v); }";
    let result = check_unit_position(source, &[]);
    let calls = &result.inputs.as_ref().unwrap().globals.source_types.calls;
    assert_eq!(calls.len(), 2);
    for call in calls.values() {
        assert_eq!(call.type_arguments, [ResolvedType::Unit]);
        assert!(call.invalid_position);
        assert_eq!(call.instance, None);
    }
    assert_eq!(result.instance_declarations, []);
    assert_eq!(result.edges, 0);
    assert_eq!(
        result.bodies.keys().copied().collect::<Vec<_>>(),
        [FunctionId(1)]
    );
    let expected: Vec<_> = source
        .match_indices("see(&v)")
        .map(|(start, _)| {
            SemanticDiagnostic::new(
                "`Unit` is not allowed in this type position",
                Span::new(start, start + 3),
            )
        })
        .collect();
    assert_eq!(result.diagnostics, expected);

    let valid = analyze(&parse(source));
    assert_eq!(valid.diagnostics, []);
    assert_eq!(valid.instance_declarations, [FunctionId(0)]);
    assert_eq!(valid.edges, 2);
    assert_eq!(valid.bodies.len(), 2);
    let calls = &valid.inputs.as_ref().unwrap().globals.source_types.calls;
    assert_eq!(calls.len(), 2);
    for call in calls.values() {
        assert_eq!(call.instance, Some(FunctionId(2)));
    }
}

fn load_reference_program(source: &str) -> Program {
    use crate::modules::{InMemoryModuleSource, load_for_compilation};

    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    let (mut loaded, std) = load_for_compilation("main.cyt", &sources).unwrap();
    if let Some(std) = std {
        std.omit_unused_functions(&mut loaded.program);
    }
    loaded.program
}

fn reference_position_errors(
    source: &str,
    body: &str,
    fragments: &[&str],
    context: &str,
) -> Vec<SemanticDiagnostic> {
    let mut offset = source.find(body).unwrap();
    fragments
        .iter()
        .map(|fragment| {
            let start = offset + source[offset..].find(fragment).unwrap();
            offset = start + fragment.len();
            SemanticDiagnostic::new(
                format!("`Unit` is not allowed in this type position{context}"),
                Span::new(start, offset),
            )
        })
        .collect()
}

#[test]
fn invalid_reference_calls_and_their_consumers_have_no_concrete_targets() {
    let source = "import std; fn see<T>(a: &T) -> i32 { return 1; } fn id<T>(x: T) {}
                  fn main() { let u = (); let mut a = (); let mut b = ();
                  id(see(&u)); id(see::<Unit>(&u)); std.swap(&mut a, &mut b); }";
    let program = load_reference_program(source);
    let facts = const_eval::prepare(&program).facts;
    let (bodies, inputs, declared, signatures) =
        type_declaration_bodies(&program, None, &facts, Default::default());
    assert_eq!(
        declared,
        reference_position_errors(source, "fn main", &["see", "<Unit>", "std.swap"], "")
    );
    let calls = &inputs.globals.source_types.calls;
    assert_eq!(calls.len(), 3);
    for text in ["see(&u)", "see::<Unit>(&u)", "std.swap(&mut a, &mut b)"] {
        let call = &calls[&site(source, text)];
        assert!(call.invalid_position);
        assert_eq!(call.type_arguments, [ResolvedType::Unit]);
        assert_eq!(call.instance, None);
    }
    assert!(bodies.generic_call_targets().is_empty());
    let result = check_instances_with_constants(
        &program,
        None,
        &bodies,
        &declared,
        &signatures,
        None,
        &facts,
    );
    assert_eq!(result.diagnostics, []);
    assert_eq!(result.instance_declarations, []);
    assert_eq!(result.edges, 0);
    assert_eq!(result.bodies.len(), 1);
}

#[test]
fn repeated_reference_calls_share_only_valid_instances() {
    for (declaration, calls, fragments) in [
        (
            "fn see<T>(a: &T) {}",
            "see::<T>(&u); see(&u); see::<T>(&u); see(&u);",
            &["<T>", "see", "<T>", "see"][..],
        ),
        (
            "import std;",
            "let mut a = u; let mut b = u; std.swap(&mut a, &mut b); std.swap(&mut a, &mut b);",
            &["std.swap", "std.swap"][..],
        ),
    ] {
        let count = fragments.len();
        for (value, invalid) in [("()", true), ("1i32", false)] {
            let source = format!(
                "{declaration} fn relay<T: Copy>(u: T) {{ {calls} }}
                 fn main() {{ relay({value}); }}"
            );
            let program = load_reference_program(&source);
            let result = analyze(&program);
            let sources = &result.inputs.as_ref().unwrap().globals.source_types;
            let root = &sources.calls[&site(&source, &format!("relay({value})"))];
            let relay = root.instance.unwrap();
            let prepared = &sources.instance_calls[&relay];
            assert_eq!(prepared.len(), count, "{source}");
            assert_eq!(result.signature_counts[&relay], (1, count - 1));
            let first = prepared.values().next().unwrap();
            for call in prepared.values() {
                assert_eq!(call.target, first.target);
                assert_eq!(call.type_arguments, root.type_arguments);
                assert_eq!(call.invalid_position, invalid);
                assert_eq!(call.instance, first.instance);
            }
            if invalid {
                assert_eq!(first.type_arguments, [ResolvedType::Unit]);
                assert_eq!(first.instance, None);
                assert_eq!(result.instance_declarations, [root.target]);
                assert_eq!(result.edges, 1);
                assert_eq!(result.bodies.len(), 2);
                assert_eq!(
                    result.diagnostics,
                    reference_position_errors(&source, calls, fragments, " (in relay::<Unit>)")
                );
            } else {
                assert_eq!(result.diagnostics, []);
                assert_eq!(result.instance_declarations, [root.target, first.target]);
                assert_eq!(result.edges, count + 1);
                assert!(result.bodies[&first.instance.unwrap()].is_some());
            }
        }
    }
}

#[test]
fn relay_reports_both_unit_references_only_during_instantiation() {
    let source = "fn see<T>(a: &T) {} fn relay<T>(v: T) { see(&v); see(&v); }\n\
                  fn main() { relay(()); }";
    let (declared, result) = analyze_with_builtin_bounds(source);
    assert_eq!(declared, []);
    let sources = &result.inputs.as_ref().unwrap().globals.source_types;
    let relay = sources.calls[&site(source, "relay(())")].instance.unwrap();
    let calls = &sources.instance_calls[&relay];
    assert_eq!(calls.len(), 2);
    for call in calls.values() {
        assert_eq!(call.target, FunctionId(0));
        assert_eq!(call.type_arguments, [ResolvedType::Unit]);
        assert!(call.invalid_position);
        assert_eq!(call.instance, None);
    }
    assert_eq!(result.signature_counts[&relay], (1, 1));
    assert_eq!(result.instance_declarations, [FunctionId(1)]);
    assert_eq!(result.edges, 1);
    assert_eq!(
        result.bodies.keys().copied().collect::<Vec<_>>(),
        [FunctionId(2), relay]
    );
    assert_eq!(
        result.diagnostics,
        reference_position_errors(
            source,
            "fn relay",
            &["see", "see"],
            " (in relay::<Unit>, requested at main.cyt:2:13)",
        )
    );
}

#[test]
fn unit_position_errors_are_scoped_to_the_caller_and_skip_declared_errors() {
    let source = "fn see<T>(v: &T) {} fn relay<T>(v: T) { see(&v); }
                  fn main() { relay(1i32); relay(true); relay(2i32); }";
    let span = site(source, "see");
    let message = "`Unit` is not allowed in this type position";
    let result = check_unit_position(source, &[]);
    assert_eq!(result.instance_declarations, [FunctionId(1), FunctionId(1)]);
    assert_eq!(result.edges, 3);
    assert_eq!(
        result.diagnostics,
        ["i32", "bool"]
            .map(|ty| SemanticDiagnostic::new(format!("{message} (in relay::<{ty}>)"), span))
    );
    // 診断キーは報告箇所のコード位置を含むため、同じ規則で発生した診断を渡す。
    let declared = &result.diagnostics[..1];
    assert_eq!(check_unit_position(source, declared).diagnostics, []);
}

#[test]
fn failed_bound_skips_the_signature_and_unit_position_diagnostic() {
    let source = "fn see<T: Ord>(v: &T) {} fn main() { let v = 1i32; see(&v); }";
    let result = check_unit_position(source, &[]);
    let span = site(source, "see(&v)");
    let call = &result.inputs.as_ref().unwrap().globals.source_types.calls[&span];
    assert_eq!(call.type_arguments, [ResolvedType::Unit]);
    assert!(call.bound_failed);
    assert!(!call.invalid_position);
    assert!(call.signature.params.is_empty());
    assert_eq!(call.signature.return_type, ResolvedType::Unknown);
    assert_eq!(
        result.diagnostics,
        [SemanticDiagnostic::new(
            "`Unit` does not satisfy built-in bound `Ord`",
            span,
        )]
    );
}

#[test]
fn concrete_argument_snapshot_includes_new_types_in_the_body_and_literals() {
    use TypeArgumentState::{Invalid, Valid};

    let source = "#[move] struct Owned {}
struct Stored<T> { items: [T; 1] }
struct Tag<T> {}
fn keep<A: Copy, B: Eq>() {}
fn outer<T>() {
    keep::<Stored<T>, bool>();
    keep::<[T; 1], bool>();
    keep::<[T; 1152921504606846976], bool>();
    let later = fn() -> Unit { keep::<Tag<T>, bool>(); };
}
fn main() { outer::<i64>(); outer::<Owned>(); }";
    let (declared, result) = analyze_with_builtin_bounds(source);
    assert_eq!(declared, []);
    let sources = &result.inputs.as_ref().unwrap().globals.source_types;
    let outer_i64 = sources.calls[&site(source, "outer::<i64>()")]
        .instance
        .unwrap();
    let outer_owned = sources.calls[&site(source, "outer::<Owned>()")]
        .instance
        .unwrap();
    for (text, states) in [
        ("keep::<Stored<T>, bool>()", [Valid, Invalid]),
        ("keep::<[T; 1], bool>()", [Valid, Invalid]),
        (
            "keep::<[T; 1152921504606846976], bool>()",
            [Invalid, Invalid],
        ),
        ("keep::<Tag<T>, bool>()", [Valid, Valid]),
    ] {
        for (id, state) in [outer_i64, outer_owned].into_iter().zip(states) {
            let call = &sources.instance_calls[&id][&site(source, text)];
            assert_eq!(
                call.argument_states.as_deref(),
                Some([state, Valid].as_slice()),
                "{text}"
            );
        }
    }
    for (message, expected) in [
        ("object size exceeds", 1),
        ("array element types cannot contain move types", 3),
    ] {
        assert_eq!(
            result
                .diagnostics
                .iter()
                .filter(|error| error.message.starts_with(message))
                .count(),
            expected,
            "{:?}",
            result.diagnostics,
        );
    }
}

#[test]
fn concrete_bound_and_formation_failures_prevent_instance_registration() {
    let source = "#[move] struct Owned {}
struct Box<T> { item: T }
fn leaf<T: Copy>() {}
fn outer<T>() { leaf::<Box<T>>(); leaf::<[T; 1]>(); }
fn main() { outer::<i64>(); outer::<Owned>(); }";
    let (declared, result) = analyze_with_builtin_bounds(source);
    assert_eq!(declared, []);
    let sources = &result.inputs.as_ref().unwrap().globals.source_types;
    let i64_id = sources.calls[&site(source, "outer::<i64>()")]
        .instance
        .unwrap();
    let owned_id = sources.calls[&site(source, "outer::<Owned>()")]
        .instance
        .unwrap();

    for expression in ["leaf::<Box<T>>()", "leaf::<[T; 1]>()"] {
        let span = site(source, expression);
        assert!(sources.instance_calls[&i64_id][&span].instance.is_some());
        assert!(sources.instance_calls[&owned_id][&span].instance.is_none());
    }
    let calls = &sources.instance_calls[&owned_id];
    let boxed = &calls[&site(source, "leaf::<Box<T>>()")];
    assert!(boxed.bound_failed);
    assert!(boxed.arguments_ready());
    let array = &calls[&site(source, "leaf::<[T; 1]>()")];
    assert!(!array.bound_failed);
    assert!(!array.arguments_ready());
    assert_eq!(result.edges, 4);
}

#[test]
fn concrete_check_skips_invalid_first_argument_and_records_the_second_failure() {
    let source = "fn leaf<U: Eq, V: Ord>() {}
fn outer<T: Copy>() { leaf::<[T; 1152921504606846976], [T; 1]>(); }
fn main() { outer::<i64>(); }";
    let (declared, result) = analyze_with_builtin_bounds(source);
    assert_eq!(declared, []);
    let sources = &result.inputs.as_ref().unwrap().globals.source_types;
    let outer = sources.calls[&site(source, "outer::<i64>()")]
        .instance
        .unwrap();
    let call = &sources.instance_calls[&outer]
        [&site(source, "leaf::<[T; 1152921504606846976], [T; 1]>()")];
    assert_eq!(
        call.argument_states.as_deref(),
        Some([TypeArgumentState::Invalid, TypeArgumentState::Valid].as_slice())
    );
    assert!(call.bound_failed);
    assert!(call.instance.is_none());
    assert_eq!(result.edges, 1);
}

#[test]
fn concrete_call_uses_formation_checks_when_only_the_caller_has_builtin_bounds() {
    let source = "#[move] struct Owned {}
trait Score {}
fn leaf<U: Score>() {}
fn outer<T, V: Copy>() { leaf::<[T; 1]>(); }
fn main() { outer::<Owned, i32>(); }";
    let (declared, result) = analyze_with_builtin_bounds(source);
    assert_eq!(declared, []);
    let sources = &result.inputs.as_ref().unwrap().globals.source_types;
    let outer = sources.calls[&site(source, "outer::<Owned, i32>()")]
        .instance
        .unwrap();
    let call = &sources.instance_calls[&outer][&site(source, "leaf::<[T; 1]>()")];
    assert_eq!(
        call.argument_states.as_deref(),
        Some([TypeArgumentState::Invalid].as_slice())
    );
    assert!(!call.bound_failed);
    assert!(call.instance.is_none());
    assert_eq!(result.edges, 1);
}

#[test]
fn enabled_mode_preserves_the_user_trait_only_compatibility_cases() {
    let source =
        include_str!("../../../../../tests/builtin_bounds/compat/closed_and_forwarded.cyt");
    let (declared, result) = analyze_with_builtin_bounds(source);
    assert_eq!(
        declared,
        [SemanticDiagnostic::new(
            "`bool` does not implement `Score`",
            site(source, "leaf::<T, bool>()")
        )]
    );
    assert_eq!(result.diagnostics, []);

    let source =
        include_str!("../../../../../tests/builtin_bounds/compat/move_array_and_trait.cyt");
    let (declared, result) = analyze_with_builtin_bounds(source);
    assert_eq!(declared, []);
    assert_eq!(
        result.diagnostics,
        [
            SemanticDiagnostic::new(
                "`[Owned; 1]` does not implement `Score` (in outer::<Owned>, requested at main.cyt:6:13)",
                site(source, "leaf::<[T; 1]>()"),
            ),
            SemanticDiagnostic::new(
                "array element types cannot contain move types (in outer::<Owned>, requested at main.cyt:6:13)",
                site(source, "[T; 1]"),
            ),
        ]
    );
}

#[test]
fn concrete_size_and_bound_diagnostics_keep_their_origins_and_request_context() {
    let huge = "[T; 1152921504606846976]";
    for (parameters, tail) in [("U: Eq", ""), ("U: Eq, V: Ord", ", [T; 1]")] {
        let call = format!("leaf::<{huge}{tail}>()");
        let source = format!(
            "fn leaf<{parameters}>() {{}}\nfn outer<T: Copy>() {{ {call}; }}\nfn main() {{ outer::<i64>(); }}"
        );
        let (declared, result) = analyze_with_builtin_bounds(&source);
        assert_eq!(declared, []);
        let mut errors = result.diagnostics;
        errors.sort_by_key(|error| error.span.start);
        let context = " (in outer::<i64>, requested at main.cyt:3:13)";
        let mut expected = Vec::new();
        if !tail.is_empty() {
            expected.push(SemanticDiagnostic::new(
                format!("`[i64; 1]` does not satisfy built-in bound `Ord`{context}"),
                site(&source, &call),
            ));
        }
        expected.push(SemanticDiagnostic::new(
            format!("object size exceeds the Cytlus limit of 9223372036854775807 bytes{context}"),
            site(&source, huge),
        ));
        assert_eq!(errors, expected);
    }
}

#[test]
fn closed_diagnostics_are_reported_only_at_declaration() {
    for (argument, text, message) in [
        (
            "Unit",
            "leaf::<Unit>()",
            "`Unit` does not satisfy built-in bound `Ord`",
        ),
        (
            "bool",
            "leaf::<bool>()",
            "`bool` does not satisfy built-in bound `Ord`",
        ),
        (
            "[i64; 1152921504606846976]",
            "[i64; 1152921504606846976]",
            "object size exceeds the Cytlus limit of 9223372036854775807 bytes",
        ),
    ] {
        let source = format!(
            "fn leaf<U: Ord>() {{}} fn outer<T: Copy>() {{ leaf::<{argument}>(); }}
             fn main() {{ outer::<i32>(); }}"
        );
        let (declared, result) = analyze_with_builtin_bounds(&source);
        assert_eq!(
            declared,
            [SemanticDiagnostic::new(message, site(&source, text))]
        );
        assert_eq!(result.diagnostics, []);
    }
}

#[test]
fn builtin_and_trait_bounds_keep_same_key_recursion_through_both_call_forms() {
    for call in ["Score::<T>::score(value)", "value.score()"] {
        let source = format!(
            "trait Score {{ fn score(x: Self) -> i32; }}
             impl Score for i32 {{ fn score(x: Self) -> i32 {{ return total::<i32>(&x); }} }}
             fn total<T: Copy + Score>(value: &T) -> i32 {{ return {call}; }}
             fn main() -> i32 {{ let seed: i32 = 42; return total::<i32>(&seed); }}"
        );
        let (declared, result) = analyze_with_builtin_bounds(&source);
        assert_eq!(declared, [], "{source}");
        assert_eq!(result.diagnostics, [], "{source}");
        assert_eq!(result.instance_declarations.len(), 1);
        assert_eq!(result.edges, 3);
        assert!(result.bodies.values().all(Option::is_some));
    }
}

#[test]
fn builtin_and_trait_bounds_report_different_key_reentry_through_both_call_forms() {
    for call in ["Score::<T>::score(value)", "value.score()"] {
        let source = format!(
            "trait Score {{ fn score(x: Self) -> i32; }}
             struct W {{}}
             impl Score for i32 {{ fn score(x: Self) -> i32 {{ return x; }} }}
             impl Score for W {{ fn score(x: Self) -> i32 {{
                 let seed: i32 = 42; return total::<i32>(&seed);
             }} }}
             fn total<T: Copy + Score>(value: &T) -> i32 {{ return {call}; }}
             fn main() -> i32 {{ let value = W {{}}; return total::<W>(&value); }}"
        );
        let (declared, result) = analyze_with_builtin_bounds(&source);
        assert_eq!(declared, [], "{source}");
        let position =
            |text| crate::diagnostic::source_position(&source, "main.cyt", site(&source, text));
        let request = position("total::<W>(&value)");
        let step = position(call);
        let step = if call == "value.score()" {
            format!(".score(...) at {step}")
        } else {
            step
        };
        let reentry = position("total::<i32>(&seed)");
        assert_eq!(
            result.diagnostics,
            [SemanticDiagnostic::new(
                format!(
                    "generic function re-entry with different type arguments: total::<W> \
                     (requested at {request}) --[{step}] -> Score::<W>::score --[{reentry}] -> total::<i32>"
                ),
                site(&source, "total::<i32>(&seed)"),
            )],
            "{source}",
        );
    }
}

#[test]
fn failed_bound_does_not_extend_a_trait_reentry_path() {
    let source = "trait Bounce { fn bounce(x: Self); }
struct W {}
impl Bounce for W { fn bounce(x: Self) { helper::<W>(x); } }
fn helper<T: Copy>(x: T) { outer::<[T; 1]>([x]); }
fn outer<T: Copy + Bounce>(x: T) { x.bounce(); }
fn main() { outer::<W>(W {}); }";
    let (declared, result) = analyze_with_builtin_bounds(source);
    assert_eq!(declared, []);
    assert_eq!(result.edges, 3);
    assert_eq!(
        result.diagnostics,
        [SemanticDiagnostic::new(
            "`[W; 1]` does not implement `Bounce` (in helper::<W>, requested at main.cyt:3:42)",
            site(source, "outer::<[T; 1]>([x])"),
        )],
    );
}

#[test]
fn inferred_generic_bodies_share_explicit_instances_including_deferred_inner_calls() {
    for (parameter, result_type, body, explicit_body, argument, concrete) in [
        ("T", "T", "id(x)", "id::<T>(x)", "1", "i32"),
        (
            "Box<T>",
            "Box<T>",
            "id(x)",
            "id::<Box<T>>(x)",
            "Box::<i32> { v: 1 }",
            "Box<i32>",
        ),
        (
            "[T; 2]",
            "[T; 2]",
            "id(x)",
            "id::<[T; 2]>(x)",
            "[1, 2]",
            "[i32; 2]",
        ),
        ("T", "bool", "id(true)", "id::<bool>(true)", "1", "bool"),
        (
            "T",
            "T",
            "first(id(x), x)",
            "first::<T>(id::<T>(x), x)",
            "1",
            "i32",
        ),
    ] {
        for expression in [body, explicit_body] {
            let nested = body.starts_with("first(");
            let root_value = if concrete == "bool" { "true" } else { argument };
            let source = format!(
                "struct Box<V> {{ v: V }}\nfn id<U: Copy>(x: U) -> U {{ return x; }}\n\
                 fn first<U>(x: U, y: U) -> U {{ return x; }}\n\
                 fn g<T: Copy>(x: {parameter}) -> {result_type} {{ return {expression}; }}\n\
                 fn main() {{ g::<i32>({argument}); id::<{concrete}>({root_value}); }}"
            );
            let (declared, result) = analyze_with_builtin_bounds(&source);
            assert_eq!(declared, [], "{source}");
            assert_eq!(result.diagnostics, [], "{source}");
            let sources = &result.inputs.as_ref().unwrap().globals.source_types;
            let g = sources.calls[&site(&source, &format!("g::<i32>({argument})"))]
                .instance
                .unwrap();
            let root = &sources.calls[&site(&source, &format!("id::<{concrete}>({root_value})"))];
            let inner_call = match (expression == explicit_body, nested) {
                (true, true) => "id::<T>(x)",
                (false, true) => "id(x)",
                _ => expression,
            };
            let body_source = &source[..source.find("\nfn main()").unwrap()];
            let inner_site = site(body_source, inner_call);
            let mut declaration_program = parse(&source);
            crate::trait_paths::rewrite(&mut declaration_program);
            let facts = const_eval::prepare(&declaration_program).facts;
            let (_, inputs, errors, _) =
                type_declaration_bodies(&declaration_program, None, &facts, Default::default());
            assert_eq!(errors, []);
            let abstract_call = &inputs.globals.source_types.calls[&inner_site];
            assert_eq!(
                inputs
                    .globals
                    .depends_on_type_parameter(&abstract_call.type_arguments[0]),
                concrete != "bool"
            );
            assert_eq!(abstract_call.inferred.is_some(), expression == body);
            let call = &sources.instance_calls[&g][&inner_site];
            assert_eq!(call.type_arguments, root.type_arguments, "{source}");
            assert_eq!(call.instance, root.instance, "{source}");
            assert_eq!(
                call.argument_states.as_deref(),
                Some([TypeArgumentState::Valid].as_slice())
            );
            assert_eq!(
                target(result.bodies[&g].as_ref().unwrap(), inner_site),
                root.instance.unwrap()
            );
            assert_eq!(
                result.instance_declarations,
                if nested {
                    vec![FunctionId(2), FunctionId(0), FunctionId(1)]
                } else {
                    vec![FunctionId(2), FunctionId(0)]
                }
            );
            if nested {
                let outer_call = &sources.instance_calls[&g][&site(&source, expression)];
                assert_eq!(outer_call.type_arguments, root.type_arguments);
                assert!(outer_call.instance.is_some());
            }
        }
    }
}

#[test]
fn inferred_same_key_recursion_keeps_the_reserved_instance() {
    for call in ["again(x)", "again::<T>(x)"] {
        let source =
            format!("fn again<T>(x: T) -> T {{ return {call}; }} fn main() {{ again::<i32>(1); }}");
        let result = analyze(&parse(&source));
        assert_eq!(result.diagnostics, []);
        assert_eq!(result.instance_declarations, [FunctionId(0)]);
        let sources = &result.inputs.as_ref().unwrap().globals.source_types;
        let root = &sources.calls[&site(&source, "again::<i32>(1)")];
        let instance = root.instance.unwrap();
        let recursive = &sources.instance_calls[&instance][&site(&source, call)];
        assert_eq!(recursive.type_arguments, root.type_arguments);
        assert_eq!(recursive.instance, Some(instance));
        assert_eq!(
            target(
                result.bodies[&instance].as_ref().unwrap(),
                site(&source, call)
            ),
            instance
        );
    }
}

#[test]
fn inferred_conflict_is_not_reinferred_in_concrete_bodies() {
    let source = "fn first<T>(a: T, b: T) -> T { return a; }\n\
                  fn g<T>(x: T) { first(x, true); }\n\
                  fn main() { g::<bool>(false); g::<i32>(1); }";
    let (declared, result) = analyze_with_builtin_bounds(source);
    assert_eq!(
        declared,
        [SemanticDiagnostic::new(
            "conflicting types for type parameter `T` of `first`: `T` from argument 1, `bool` from argument 2",
            site(source, "true"),
        )]
    );
    assert_eq!(result.diagnostics, []);
    assert_eq!(result.instance_declarations, [FunctionId(1), FunctionId(1)]);
    let sources = &result.inputs.as_ref().unwrap().globals.source_types;
    for root in ["g::<bool>(false)", "g::<i32>(1)"] {
        let instance = sources.calls[&site(source, root)].instance.unwrap();
        assert!(
            !sources
                .instance_calls
                .get(&instance)
                .is_some_and(|calls| calls.contains_key(&site(source, "first(x, true)")))
        );
        assert_eq!(
            result.bodies[&instance]
                .as_ref()
                .unwrap()
                .call_function_at(site(source, "first(x, true)")),
            None
        );
    }
}

#[test]
fn inferred_named_arguments_from_main_are_resolved_in_the_concrete_builder() {
    let source = "struct Box<T> { v: T }\nstruct Other<T> { v: T }\n\
                  fn unused<T>(x: Other<T>) {}\nfn take<T>(x: Box<T>) {}\n\
                  fn main() { take(Box::<i32> { v: 1 }); take::<i32>(Box::<i32> { v: 2 }); }";
    let result = analyze(&parse(source));
    assert_eq!(result.diagnostics, []);
    assert_eq!(result.instance_declarations, [FunctionId(1)]);
    let sources = &result.inputs.as_ref().unwrap().globals.source_types;
    let inferred = &sources.calls[&site(source, "take(Box::<i32> { v: 1 })")];
    let written = &sources.calls[&site(source, "take::<i32>(Box::<i32> { v: 2 })")];
    assert_eq!(inferred.type_arguments, written.type_arguments);
    assert_eq!(inferred.signature, written.signature);
    assert_eq!(inferred.instance, written.instance);
    let model = result.bodies[&inferred.instance.unwrap()].as_ref().unwrap();
    let ResolvedType::Struct(id) = inferred.signature.params[0].ty else {
        panic!("expected Box<i32>")
    };
    assert_eq!(model.structs[id.0].name, "Box");
    assert_eq!(model.structs[id.0].fields[0].ty, inferred.type_arguments[0]);
}

#[test]
fn inferred_forwarded_bound_failures_keep_declaration_and_concrete_diagnostics() {
    for call in ["leaf(x, y)", "leaf::<T, [T; 1]>(x, y)"] {
        let source = format!(
            "fn leaf<A: Add, B: Add>(x: A, y: B) {{}}\nfn outer<T>(x: T, y: [T; 1]) {{ {call}; }}\nfn main() {{ outer::<i32>(1, [2]); }}"
        );
        let (declared, result) = analyze_with_builtin_bounds(&source);
        let missing = if call == "leaf(x, y)" {
            site(&source, "leaf(x, y)").start
        } else {
            site(&source, "<T, [T; 1]>").start + 1
        };
        let missing_span = Span::new(missing, missing + if call == "leaf(x, y)" { 4 } else { 1 });
        assert_eq!(
            declared,
            [SemanticDiagnostic::new(
                "type parameter `T` is missing built-in bound `Add`",
                missing_span
            )]
        );
        assert_eq!(
            result.diagnostics,
            [SemanticDiagnostic::new(
                "`[i32; 1]` does not satisfy built-in bound `Add` (in outer::<i32>, requested at main.cyt:3:13)",
                site(&source, call),
            )]
        );
        let sources = &result.inputs.as_ref().unwrap().globals.source_types;
        let outer = sources.calls[&site(&source, "outer::<i32>(1, [2])")]
            .instance
            .unwrap();
        let leaf = &sources.instance_calls[&outer][&site(&source, call)];
        assert!(leaf.bound_failed);
        assert!(leaf.arguments_ready());
        assert_eq!(leaf.instance, None);
        assert_eq!(result.instance_declarations, [FunctionId(1)]);
    }
}

#[test]
fn inferred_move_arrays_in_generic_bodies_keep_explicit_formation_errors() {
    let mut observed = Vec::new();
    for (call, rejected) in [("take(xs)", "take"), ("take::<[T; 1]>(xs)", "[T; 1]")] {
        let source = format!(
            "#[move] struct Owned {{}}\nfn take<U>(x: U) {{}}\nfn outer<T>(xs: [T; 1]) {{ {call}; }}\nfn main() {{ outer::<Owned>([Owned {{}}]); }}"
        );
        let (declared, result) = analyze_with_builtin_bounds(&source);
        assert_eq!(declared, []);
        let signature_start = source.find("[T; 1]").unwrap();
        assert_eq!(
            result.diagnostics,
            [
                SemanticDiagnostic::new(
                    "array element types cannot contain move types (in outer::<Owned>, requested at main.cyt:4:13)",
                    Span::new(signature_start, signature_start + 6)
                ),
                SemanticDiagnostic::new(
                    "array element types cannot contain move types (in outer::<Owned>, requested at main.cyt:4:13)",
                    site(&source, rejected)
                ),
            ]
        );
        let sources = &result.inputs.as_ref().unwrap().globals.source_types;
        let outer = sources.calls[&site(&source, "outer::<Owned>([Owned {}])")]
            .instance
            .unwrap();
        let take = &sources.instance_calls[&outer][&site(&source, call)];
        observed.push((
            take.type_arguments.clone(),
            take.argument_states.clone(),
            take.instance.is_some(),
            take.bound_failed,
            result.instance_declarations,
        ));
    }
    assert_eq!(observed[0], observed[1]);
}

#[test]
fn inferred_different_key_reentry_matches_explicit_abstract_and_concrete_types() {
    for (setup, value, argument, resolved) in [
        ("", "Box::<T> { v: x }", "Box<T>", "Box<i32>"),
        ("let row: [T; 1] = [x]; ", "row", "[T; 1]", "[i32; 1]"),
        ("", "true", "bool", "bool"),
    ] {
        for call in [format!("g({value})"), format!("g::<{argument}>({value})")] {
            let source = format!(
                "struct Box<V> {{ v: V }}\nfn g<T>(x: T) {{ {setup}{call}; }}\nfn main() {{ g::<i32>(1); }}"
            );
            let (declared, result) = analyze_with_builtin_bounds(&source);
            assert_eq!(declared, []);
            let request = crate::diagnostic::source_position(
                &source,
                "main.cyt",
                site(&source, "g::<i32>(1)"),
            );
            let edge =
                crate::diagnostic::source_position(&source, "main.cyt", site(&source, &call));
            assert_eq!(
                result.diagnostics,
                [SemanticDiagnostic::new(
                    format!(
                        "generic function re-entry with different type arguments: g::<i32> (requested at {request}) --[{edge}] -> g::<{resolved}>"
                    ),
                    site(&source, &call),
                )],
                "{source}"
            );
            assert_eq!(result.instance_declarations, [FunctionId(0)]);
            assert_eq!(result.edges, 2);
        }
    }
}

#[test]
fn borrow_completion_final_instances_detect_absent_and_incomplete_models() {
    let source = "fn f(s: str) { if let t = s[0..1] {} else {} } fn g(s: str) { if let u = s[0..1] {} else {} }";
    let program = parse(source);
    let mut result = analyze(&program);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert!(result.check_borrow_completion(&program).is_empty());
    result.bodies.insert(FunctionId(0), None);
    result
        .bodies
        .get_mut(&FunctionId(1))
        .unwrap()
        .as_mut()
        .unwrap()
        .moves
        .completed_bodies
        .clear();
    let expected: Vec<_> = source
        .match_indices("if let")
        .map(|(start, _)| {
            SemanticDiagnostic::new(
                "internal error: borrow text move analysis did not complete",
                Span::new(start, start + 2),
            )
        })
        .collect();
    assert_eq!(result.check_borrow_completion(&program), expected);
    result
        .diagnostics
        .push(SemanticDiagnostic::new("existing error", Span::new(0, 2)));
    assert!(result.check_borrow_completion(&program).is_empty());
}

#[test]
fn borrow_completion_final_instances_keep_generic_and_closure_identity() {
    for closure in [false, true] {
        let statement = "if let t = s[0..1] {} else {}";
        let body = if closure {
            format!("let cb = fn(s: str) -> Unit {{ {statement} }}; cb(s);")
        } else {
            statement.to_owned()
        };
        let source = format!(
            "fn f<T>(s: str, x: T) {{ {body} }} fn main() {{ f(\"a\", 1); f(\"b\", true); }}"
        );
        let program = parse(&source);
        let mut result = analyze(&program);
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        assert!(result.check_borrow_completion(&program).is_empty());
        let ids: Vec<_> = result
            .bodies
            .keys()
            .copied()
            .filter(|id| id.0 >= 2)
            .collect();
        assert_eq!(ids.len(), 2);
        if closure {
            let id = *result
                .body_analyses
                .typed_literals
                .keys()
                .find(|id| id.owner() == crate::types::BodyOwner::Concrete(ids[1]))
                .unwrap();
            result
                .body_analyses
                .typed_literals
                .get_mut(&id)
                .unwrap()
                .moves
                .completed_bodies
                .clear();
        } else {
            result
                .bodies
                .get_mut(&ids[1])
                .unwrap()
                .as_mut()
                .unwrap()
                .moves
                .completed_bodies
                .clear();
        }
        let start = source.find("if let").unwrap();
        assert_eq!(
            result.check_borrow_completion(&program),
            vec![SemanticDiagnostic::new(
                "internal error: borrow text move analysis did not complete",
                Span::new(start, start + 2)
            )]
        );
    }
}
