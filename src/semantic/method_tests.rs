use super::*;
use crate::modules::{InMemoryModuleSource, LoadedProgram, load_for_compilation};

fn load(root: &str, support: &[(&str, &str)]) -> LoadedProgram {
    load_checked(root, support).0
}

fn load_checked(
    root: &str,
    support: &[(&str, &str)],
) -> (LoadedProgram, Option<CheckedOperations>) {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", root);
    for &(path, source) in support {
        sources.add_file(path, source);
    }
    let (mut loaded, standard) = load_for_compilation("main.cyt", &sources).unwrap();
    crate::trait_paths::rewrite(&mut loaded.program);
    let checked = standard.map(|standard| crate::checked_operations::attach(&mut loaded, standard));
    (loaded, checked)
}

fn type_methods(program: &Program) -> (AnalyzedBodies, Vec<Diagnostic>) {
    let preparation = const_eval::prepare(program);
    assert!(
        preparation.diagnostics.is_empty(),
        "{:?}",
        preparation.diagnostics
    );
    let (bodies, diagnostics, _) =
        generic_types::check_function_bodies_with_constants(program, None, &preparation.facts);
    (bodies, diagnostics)
}

fn site(source: &str, text: &str) -> Span {
    let start = source.rfind(text).unwrap();
    Span::new(start, start + text.len())
}

#[test]
fn unused_generic_bodies_record_method_selections_and_check_chained_moves() {
    use typing::{MethodResolution, MethodSelection};

    let source = "
        struct Point {}
        impl Point { fn read(p: Self) -> i32 { return 42; } }
        trait Step { fn next(x: Self) -> Self; fn read(x: Self) -> i32; }
        fn unused<U, T: Step>(value: T, other: T) -> i32 {
            let result = value.next().read();
            other.read(false);
            other.absent();
            let literal = fn() -> i32 { Point {}.absent(); return Point {}.read(); };
            return result;
        }
        fn moved<T: Step>(input: T) {
            input.next().read();
            input.read();
        }";
    let loaded = load(source, &[]);
    let (bodies, diagnostics) = type_methods(&loaded.program);
    let methods = bodies.method_call_resolutions();
    let MethodResolution {
        selection:
            MethodSelection::BoundTrait {
                trait_id,
                declaration,
                index,
                signature,
            },
        arguments_valid: true,
    } = methods[&site(source, "value.next()")]
    else {
        panic!("{methods:?}");
    };
    assert_eq!(
        (*trait_id, *declaration, *index),
        (traits::TraitId(0), FunctionId(1), 1)
    );
    assert_eq!(
        signature.return_type,
        ResolvedType::OpaqueParameter {
            declaration: FunctionId(1),
            index: 1
        }
    );
    assert!(methods[&site(source, "value.next().read()")].arguments_valid);
    assert!(matches!(
        methods[&site(source, "other.read(false)")],
        MethodResolution {
            selection: MethodSelection::BoundTrait { .. },
            arguments_valid: false
        }
    ));
    assert_eq!(
        methods[&site(source, "Point {}.read()")],
        &MethodResolution {
            selection: MethodSelection::Direct(FunctionId(0)),
            arguments_valid: true
        }
    );
    for call in ["other.absent()", "Point {}.absent()"] {
        assert_eq!(
            methods[&site(source, call)],
            &MethodResolution {
                selection: MethodSelection::Failed,
                arguments_valid: false
            }
        );
    }
    let wrong_count = site(source, "read(false)").start;
    let unknown_method = site(source, "other.absent()").start + "other.".len();
    assert_eq!(
        messages(&diagnostics),
        [
            (
                "`read` takes 0 argument(s) but 1 were supplied",
                Span::new(wrong_count, wrong_count + "read".len())
            ),
            (
                "`T` has no method `absent`",
                Span::new(unknown_method, unknown_method + "absent".len())
            ),
            ("`Point` has no method `absent`", site(source, "absent")),
            ("use of moved value", site(source, "input")),
        ],
    );
}

#[test]
fn literal_method_operands_collect_explicit_generic_calls() {
    use crate::types::{BodyId, BodyOwner, CallTarget};

    let source = "
        struct Point {}
        impl Point { fn show(p: Self, n: i32) -> i32 { return n; } }
        fn identity<T>(x: T) -> T { return x; }
        fn main() -> i32 {
            let literal = fn() -> i32 {
                return identity::<Point>(Point {}).show(identity::<i32>(42));
            };
            return literal();
        }";
    let loaded = load(source, &[]);
    let analysis = analyze_function_instances(&loaded.program, None, None).unwrap();
    let literal = source.find("fn()").unwrap();
    let body = BodyId::Literal {
        owner: BodyOwner::Concrete(FunctionId(2)),
        site: Span::new(literal, source.find("};").unwrap() + 1),
    };
    let calls = &analysis.semantic.body_analyses.get(body).unwrap().calls;
    for call in ["identity::<Point>(Point {})", "identity::<i32>(42)"] {
        let (_, CallTarget::Direct(id)) = calls
            .iter()
            .find(|(span, _)| *span == site(source, call))
            .unwrap()
        else {
            panic!("{calls:?}");
        };
        assert_eq!(
            analysis.declarations[id.0 - loaded.program.functions.len()],
            FunctionId(1)
        );
    }
}

#[test]
fn instances_keep_the_declared_trait_target_in_the_function_and_literal() {
    use crate::types::{BodyId, BodyOwner, CallTarget};

    let source = "
        trait Read { fn make() -> Self; fn get(x: &Self) -> i32; }
        struct Point {}
        impl Read for Point {
            fn make() -> Self { return Point {}; }
            fn get(x: &Self) -> i32 { return 21; }
        }
        impl Point { fn get(x: Self, flag: bool) -> bool { return flag; } }
        fn total<U, T: Read>(value: T) -> i32 {
            let direct = value.get();
            Point {}.get(true);
            let literal = fn() -> i32 {
                let local = Read::<T>::make();
                return local.get();
            };
            return direct + literal();
        }
        fn main() -> i32 { return total::<bool, Point>(Point {}); }";
    let loaded = load(source, &[]);
    let analysis = analyze_function_instances(&loaded.program, None, None).unwrap();
    assert_eq!(analysis.declarations, [FunctionId(3)]);
    let instance = FunctionId(loaded.program.functions.len());
    let target = FunctionId(1);
    let direct_site = site(source, "value.get()");
    assert_eq!(
        analysis.bodies[&instance].call_function_at(direct_site),
        Some(target)
    );
    assert_eq!(
        analysis.bodies[&instance].call_function_at(site(source, "Point {}.get(true)")),
        Some(FunctionId(2))
    );
    let literal = BodyId::Literal {
        owner: BodyOwner::Concrete(instance),
        site: Span::new(
            source.find("fn()").unwrap(),
            source.rfind("};").unwrap() + 1,
        ),
    };
    let calls = &analysis.semantic.body_analyses.get(literal).unwrap().calls;
    assert!(calls.contains(&(site(source, "local.get()"), CallTarget::Direct(target))));
}

#[test]
fn generic_reentry_follows_trait_and_type_method_edges() {
    for (argument, input) in [("Point", "p"), ("i32", "42")] {
        let source = format!(
            "trait Read {{ fn read(x: Self) -> i32; }}
struct Point {{}}
impl Read for i32 {{ fn read(x: Self) -> i32 {{ return x; }} }}
impl Read for Point {{ fn read(x: Self) -> i32 {{ return x.bridge(); }} }}
impl Point {{ fn bridge(p: Self) -> i32 {{ return total::<{argument}>({input}); }} }}
fn total<T: Read>(x: T) -> i32 {{ return x.read(); }}
fn main() -> i32 {{ return total::<Point>(Point {{}}); }}"
        );
        let loaded = load(&source, &[]);
        let locate = |span| crate::diagnostic::source_position(&source, "main.cyt", span);
        let outcome = analyze_function_instances(&loaded.program, None, Some(&locate));
        if argument == "Point" {
            assert!(outcome.is_ok(), "{:?}", outcome.err());
        } else {
            let diagnostics = outcome.err().unwrap();
            let [error] = diagnostics.as_slice() else {
                panic!("{diagnostics:?}");
            };
            assert_eq!(
                error.message,
                "generic function re-entry with different type arguments: \
                 total::<Point> (requested at main.cyt:7:27) --[.read(...) at main.cyt:6:41] -> \
                 Read::<Point>::read --[.bridge(...) at main.cyt:4:56] -> \
                 Point.bridge --[main.cyt:5:49] -> total::<i32>"
            );
            assert_eq!(error.span, site(&source, "total::<i32>(42)"));
        }
    }
}

#[test]
fn declaration_failures_never_gain_method_edges_or_targets_in_instances() {
    let source = "
        trait Route { fn run(x: Self, n: i32) -> i32; }
        struct Point {}
        impl Route for i32 { fn run(x: Self, n: i32) -> i32 { return n; } }
        impl Route for Point { fn run(x: Self, n: i32) -> i32 { return bad::<i32>(n); } }
        fn bad<T: Route>(value: T) -> i32 { return value.run(true); }
        fn no_bound<T>(other: T) -> i32 { return other.run(0); }
        fn main() -> i32 { return bad::<Point>(Point {}) + no_bound::<Point>(Point {}); }";
    let loaded = load(source, &[]);
    let preparation = const_eval::prepare(&loaded.program);
    let (bodies, diagnostics, signatures) = generic_types::check_function_bodies_with_constants(
        &loaded.program,
        None,
        &preparation.facts,
    );
    let instances = generic_types::check_instances_with_constants(
        &loaded.program,
        None,
        &bodies,
        &diagnostics,
        &signatures,
        None,
        &preparation.facts,
    );
    let missing = site(source, "other.run(0)").start + "other.".len();
    assert_eq!(
        messages(&diagnostics),
        [
            ("expected `i32`, found `bool`", site(source, "true")),
            (
                "`T` has no method `run`",
                Span::new(missing, missing + "run".len())
            ),
        ]
    );
    assert!(
        instances.diagnostics.is_empty(),
        "{:?}",
        instances.diagnostics
    );
    for index in 0..3 {
        let instance = FunctionId(loaded.program.functions.len() + index);
        let id = crate::types::BodyId::Function(crate::types::BodyOwner::Concrete(instance));
        assert!(instances.body_analyses.get(id).unwrap().calls.is_empty());
    }
}

fn messages(diagnostics: &[Diagnostic]) -> Vec<(&str, Span)> {
    diagnostics
        .iter()
        .map(|d| (d.message.as_str(), d.span))
        .collect()
}

#[test]
fn associated_declarations_accept_receiverless_members_and_all_receiver_forms() {
    let source = "
        struct Point {}
        impl Point {
            fn make() -> bool { return false; }
            fn later(n: i32, point: Self) {}
            fn by_value(p: Self) {}
            fn by_shared(p: &Self) {}
            fn by_mutable(p: &mut Self) {}
            fn named_value(p: Point) {}
            fn named_shared(p: &Point) {}
            fn named_mutable(p: &mut Point) {}
        }
        fn make() -> i32 { return 42; }
        fn main() -> i32 {
            let mut p = Point {};
            p.by_value();
            p.by_shared();
            p.by_mutable();
            p.named_value();
            p.named_shared();
            p.named_mutable();
            return make();
        }";
    for suffix in ["", "struct Template<T> {}"] {
        let loaded = load(&format!("{source} {suffix}"), &[]);
        let program = &loaded.program;
        let result = analyze_for_compilation(program, None);
        assert!(result.is_ok(), "{:?}", result.err());
    }
}

#[test]
fn associated_members_leave_trait_and_field_lookup_available_before_visibility_checks() {
    let root = "
        import support;
        trait Read { fn read(x: &Self) -> i32; fn hidden(x: &Self); }
        impl Read for support.Point {
            fn read(x: &Self) -> i32 { return 42; }
            fn hidden(x: &Self) {}
        }
        fn read(p: &support.Point) -> i32 { return p.read(); }
        fn check(p: &support.Point) { p.field(); p.hidden(missing); }";
    let support = "
        pub struct Point { field: i32 }
        impl Point {
            fn read() -> bool { return false; }
            fn field(n: i32, p: Self) {}
            fn hidden(p: &Self) {}
        }";
    let loaded = load(root, &[("support.cyt", support)]);
    let errors = analyze_for_compilation(&loaded.program, None)
        .err()
        .unwrap();
    assert_eq!(
        errors,
        [
            crate::diagnostic::Diagnostic::new("`i32` is not callable", site(root, "p.field")),
            crate::diagnostic::Diagnostic::new(
                "function `hidden` is not public in module `support`",
                site(root, "hidden")
            ),
            crate::diagnostic::Diagnostic::new(
                "undefined variable `missing`",
                site(root, "missing")
            ),
        ]
    );
}

#[test]
fn associated_method_lookup_stops_after_selecting_a_receiver_or_unknown_signature() {
    let source = "
        struct Point { chosen: i32, broken: i32 }
        trait Read { fn chosen(p: &Self); fn broken(p: &Self, n: bool); }
        impl Read for Point { fn chosen(p: &Self) {} fn broken(p: &Self, n: bool) {} }
        impl Point { fn chosen(p: &Self, n: i32) {} fn broken(p: Missing) {} }
        fn check(p: &Point) { p.chosen(); p.chosen(false); p.broken(); }";
    let loaded = load(source, &[]);
    let errors = analyze_for_compilation(&loaded.program, None)
        .err()
        .unwrap();
    let first_call = source.find("p.chosen()").unwrap() + "p.".len();
    assert_eq!(
        errors,
        [
            crate::diagnostic::Diagnostic::new(
                "undefined type name `Missing`",
                site(source, "Missing")
            ),
            crate::diagnostic::Diagnostic::new(
                "`chosen` takes 1 argument(s) but 0 were supplied",
                Span::new(first_call, first_call + "chosen".len()),
            ),
            crate::diagnostic::Diagnostic::new(
                "expected `i32`, found `bool`",
                site(source, "false")
            ),
        ],
    );
}

#[test]
fn associated_declarations_keep_public_signature_body_and_bare_name_checks() {
    let source = "
        pub struct Point {}
        struct Secret {}
        impl Point {
            pub fn expose() -> Secret { return Secret {}; }
            fn unused() -> i32 { return missing; }
            fn only() {}
        }
        fn check() { only(); }";
    let loaded = load(source, &[]);
    let program = &loaded.program;
    let errors = analyze_for_compilation(program, None).err().unwrap();
    assert_eq!(
        errors,
        [
            crate::diagnostic::Diagnostic::new(
                "struct `Secret` is not public and cannot be used in a public declaration",
                program.functions[0].return_type.as_ref().unwrap().span(),
            ),
            crate::diagnostic::Diagnostic::new(
                "undefined variable `missing`",
                site(source, "missing")
            ),
            crate::diagnostic::Diagnostic::new("undefined function `only`", site(source, "only")),
        ]
    );
}

#[test]
fn associated_declarations_keep_the_existing_forbidden_forms() {
    for (declaration, message, marked) in [
        (
            "fn make<T>() {}",
            "impl functions cannot declare type parameters",
            "<",
        ),
        (
            "const fn make() -> i32 { return 0; }",
            "`const` is not allowed on impl functions",
            "const",
        ),
        (
            "extern fn make();",
            "`extern` is not allowed on impl functions",
            "extern",
        ),
        (
            "#[export] fn make() {}",
            "attributes are not allowed on impl functions",
            "#",
        ),
    ] {
        let source = format!("struct Point {{}} impl Point {{ {declaration} }}");
        let mut parser = crate::parser::Parser::new(crate::lexer::Lexer::new(source.clone()));
        let program = parser.parse_program();
        assert!(program.functions.is_empty());
        assert_eq!(
            parser.diagnostics,
            [crate::diagnostic::Diagnostic::new(
                message,
                site(&source, marked)
            )]
        );
    }
}

#[test]
fn method_lookup_prefers_a_type_function_even_with_a_field_and_visible_trait() {
    let root = "struct Point { pick: i32 }
                trait Read { fn pick(x: Self) -> bool; }
                impl Read for Point { fn pick(x: Self) -> bool { return true; } }
                impl Point { fn pick(x: Self) -> i32 { return 7; } }
                fn test(x: &Point) -> i32 { return x.pick(); }";
    let loaded = load(root, &[]);
    let (bodies, diagnostics) = type_methods(&loaded.program);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(
        bodies.call_functions.function_at(site(root, "x.pick()")),
        Some(FunctionId(1))
    );
}

#[test]
fn private_type_function_does_not_fall_back_to_a_visible_trait() {
    let root = "import support;
                trait Read { fn pick(x: Self) -> bool; }
                impl Read for support.Point { fn pick(x: Self) -> bool { return true; } }
                fn test(x: support.Point) { x.pick(missing); }";
    let loaded = load(
        root,
        &[(
            "support.cyt",
            "pub struct Point {} impl Point { fn pick(x: Self) {} }",
        )],
    );
    let (_, diagnostics) = type_methods(&loaded.program);
    assert_eq!(
        messages(&diagnostics),
        [
            (
                "function `pick` is not public in module `support`",
                site(root, "pick")
            ),
            ("undefined variable `missing`", site(root, "missing")),
        ]
    );
}

#[test]
fn directly_imported_traits_allow_implementations_from_indirect_modules() {
    let root = "import bridge; import api;
                fn test() -> i32 { return bridge.make().read(); }";
    let loaded = load(
        root,
        &[
            (
                "bridge.cyt",
                "import origin; import indirect;
                        pub fn make() -> origin.Point { return origin.Point {}; }",
            ),
            ("api.cyt", "pub trait Read { fn read(x: Self) -> i32; }"),
            (
                "origin.cyt",
                "import api; import indirect; pub struct Point {}
                        impl api.Read for Point { fn read(x: Self) -> i32 { return 7; } }
                        impl indirect.Read for Point { fn read(x: Self) -> bool { return true; } }",
            ),
            (
                "indirect.cyt",
                "pub trait Read { fn read(x: Self) -> bool; }",
            ),
        ],
    );
    let (_, diagnostics) = type_methods(&loaded.program);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
}

#[test]
fn cross_module_lookup_selects_public_functions_and_filters_out_private_traits() {
    let root = "import support;
                fn test(x: support.Point) -> i32 { x.public(); return x.read(); }";
    let loaded = load(
        root,
        &[(
            "support.cyt",
            "pub struct Point {}
         impl Point { pub fn public(x: Self) {} }
         trait Hidden { fn read(x: Self) -> bool; }
         impl Hidden for Point { fn read(x: Self) -> bool { return true; } }
         pub trait Open { fn read(x: Self) -> i32; }
         impl Open for Point { fn read(x: Self) -> i32 { return 7; } }",
        )],
    );
    let (bodies, diagnostics) = type_methods(&loaded.program);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(
        bodies.call_functions.function_at(site(root, "x.public()")),
        Some(FunctionId(1))
    );
    assert_eq!(
        bodies.call_functions.function_at(site(root, "x.read()")),
        Some(FunctionId(3))
    );
}

#[test]
fn method_ambiguity_lists_qualified_traits_even_with_a_matching_field() {
    let root = "import support; struct Point { read: bool }
                trait Local { fn read(x: Self); } impl Local for Point { fn read(x: Self) {} }
                impl support.Other for Point { fn read(x: Self) {} }
                fn test(x: Point) { x.read(); }";
    let loaded = load(
        root,
        &[("support.cyt", "pub trait Other { fn read(x: Self); }")],
    );
    let (_, diagnostics) = type_methods(&loaded.program);
    assert_eq!(
        messages(&diagnostics),
        [(
            "method `read` is ambiguous for `Point`: `<root>.Local`, `support.Other`",
            site(root, "read")
        )]
    );
}

#[test]
fn bounds_limit_method_lookup_and_a_bad_bound_does_not_repeat_at_the_call() {
    let root = "trait Read { fn read(x: &Self) -> i32; }
                trait Other { fn read(x: &Self) -> bool; }
                trait Static { fn read(x: i32); }
                fn test<T: Read + Static>(x: &T) -> i32 { return x.read(); }
                fn bad<T: Missing>(x: T) { x.read(arg); }
                fn no_receiver() { unknown.read(other); }";
    let loaded = load(root, &[]);
    let (_, diagnostics) = type_methods(&loaded.program);
    assert_eq!(
        messages(&diagnostics),
        [
            ("undefined trait `Missing`", site(root, "Missing")),
            ("undefined variable `arg`", site(root, "arg")),
            ("undefined variable `unknown`", site(root, "unknown")),
            ("undefined variable `other`", site(root, "other")),
        ]
    );
}

#[test]
fn zero_candidate_fields_on_generic_types_keep_the_non_callable_diagnostics() {
    let root = "struct Box<T> { field: T }
                fn test<T>(x: Box<T>) { x.field(); x.field(first, second); }";
    let loaded = load(root, &[]);
    let (_, diagnostics) = type_methods(&loaded.program);
    let first = root.find("x.field").unwrap();
    assert_eq!(
        messages(&diagnostics),
        [
            (
                "`T` is not callable",
                Span::new(first, first + "x.field".len())
            ),
            ("`T` is not callable", site(root, "x.field")),
            ("undefined variable `first`", site(root, "first")),
            ("undefined variable `second`", site(root, "second")),
        ]
    );
}

#[test]
fn zero_candidate_diagnostics_distinguish_opaque_parameters_from_composite_types() {
    let root = "struct Box<T> { item: T }
                fn composite<T>(x: Box<T>) { x.missing_on_box(other); }
                fn opaque<T>(x: T) { x.missing_on_t(); }";
    let loaded = load(root, &[]);
    let (_, diagnostics) = type_methods(&loaded.program);
    assert_eq!(
        messages(&diagnostics),
        [
            (
                "`Box<T>` has no method `missing_on_box`: receiver type depends on a type parameter",
                site(root, "missing_on_box")
            ),
            ("undefined variable `other`", site(root, "other")),
            (
                "`T` has no method `missing_on_t`",
                site(root, "missing_on_t")
            ),
        ],
    );
}

#[test]
fn missing_methods_keep_parenthesized_members_and_slice_length_on_the_old_path() {
    let root = "struct Point {} enum State { Item }
                fn check(p: Point, e: State, n: i32, s: &[i32], text: str) -> i64 {
                    p.absent(); (p.field)(x); e.mark(); n.run();
                    s.len(); text.render(); return s.len;
                }";
    let loaded = load(root, &[]);
    let (_, diagnostics) = type_methods(&loaded.program);
    let argument = root.find("(x)").unwrap() + 1;
    let len = root.find("s.len()").unwrap() + 2;
    assert_eq!(
        messages(&diagnostics),
        [
            ("`Point` has no method `absent`", site(root, "absent")),
            ("`Point` has no field `field`", site(root, "field")),
            ("undefined variable `x`", Span::new(argument, argument + 1)),
            ("`State` has no method `mark`", site(root, "mark")),
            ("`i32` has no method `run`", site(root, "run")),
            ("`&[i32]` has no method `len`", Span::new(len, len + 3)),
            ("`str` has no method `render`", site(root, "render")),
        ],
    );
}

#[test]
fn constant_method_syntax_checks_only_explicit_arguments() {
    let root = "const VALUE: i32 = missing.read(1.25, [2]);
                struct Table { values: [i32; receiver.read(3.25, [4])] }
                const fn measure() -> i32 { return unknown.read(5.25, [6]); }";
    let loaded = load(root, &[]);
    let preparation = const_eval::prepare(&loaded.program);
    assert!(preparation.facts.bodies.is_empty());
    let mut diagnostics = messages(&preparation.diagnostics);
    diagnostics.sort_by_key(|(_, span)| span.start);
    let mut expected = Vec::new();
    for (callee, arguments) in [
        ("missing.read", ["1.25", "[2]"]),
        ("receiver.read", ["3.25", "[4]"]),
        ("unknown.read", ["5.25", "[6]"]),
    ] {
        expected.push((
            "constant expressions require a direct const function call",
            site(root, callee),
        ));
        expected.extend(arguments.map(|argument| {
            (
                "expression is not allowed in a constant context",
                site(root, argument),
            )
        }));
    }
    assert_eq!(diagnostics, expected);
}

#[test]
fn constant_type_uses_include_method_receivers_and_arguments() {
    let root = "const N: i32 = 2;
                fn test(x: i32) { (x as [i32; N]).f(x as [i32; N + 1]); }";
    let loaded = load(root, &[]);
    let preparation = const_eval::prepare(&loaded.program);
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
        [Some(2), Some(3)]
    );
}

#[test]
fn method_calls_check_substituted_arguments_and_record_the_receiver_first() {
    use crate::types::{BodyId, BodyOwner, CallTarget};
    use evaluation::{CallOperand, ValueCandidate};

    let root = "struct Counter { value: i32 }
                trait Combine { fn combine(x: Self, next: Self, bias: i64) -> Self; }
                impl Combine for Counter {
                    fn combine(x: Self, next: Self, bias: i64) -> Self { return next; }
                }
                fn test(receiver: Counter, next: Counter) -> Counter {
                    return receiver.combine(next, 7);
                }";
    let loaded = load(root, &[]);
    let (bodies, diagnostics) = type_methods(&loaded.program);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let call = site(root, "receiver.combine(next, 7)");
    let target = FunctionId(0);
    assert_eq!(bodies.call_functions.function_at(call), Some(target));
    assert_eq!(
        bodies.call_functions.direct_targets.get(&call),
        Some(&target)
    );
    let caller = BodyId::Function(BodyOwner::Concrete(FunctionId(1)));
    assert_eq!(
        bodies.body_analyses.get(caller).unwrap().calls,
        [(call, CallTarget::Direct(target))]
    );
    let [(span, ValueCandidate::Call { arguments })] =
        bodies.evaluation_candidates.values.as_slice()
    else {
        panic!(
            "expected one call candidate: {:?}",
            bodies.evaluation_candidates.values
        );
    };
    assert_eq!(*span, call);
    let operands: Vec<_> = arguments
        .iter()
        .map(|operand| match operand {
            CallOperand::Value(value) => (value.span, value.ty.clone()),
            CallOperand::Reference { .. } => panic!("expected value operands"),
        })
        .collect();
    let counter = ResolvedType::Struct(StructId(0));
    assert_eq!(
        operands,
        [
            (site(root, "receiver"), counter.clone()),
            (site(root, "next"), counter),
            (
                site(root, "7"),
                ResolvedType::Int {
                    width: IntWidth::W64,
                    signed: true
                }
            ),
        ]
    );
}

#[test]
fn method_argument_failures_keep_checking_arguments_without_publishing_calls() {
    let root = "struct Point {}
                trait Other { fn mix(x: Self, a: bool, b: bool); }
                impl Other for Point { fn mix(x: Self, a: bool, b: bool) {} }
                impl Point { fn mix(x: Self, a: i32, b: i32) {} }
                fn test(p: Point) { p.mix(true, missing); p.mix(other); p.absent(last); }";
    let loaded = load(root, &[]);
    let (bodies, diagnostics) = type_methods(&loaded.program);
    assert_eq!(
        messages(&diagnostics),
        [
            ("expected `i32`, found `bool`", site(root, "true")),
            ("undefined variable `missing`", site(root, "missing")),
            (
                "`mix` takes 2 argument(s) but 1 were supplied",
                site(root, "mix")
            ),
            ("undefined variable `other`", site(root, "other")),
            ("`Point` has no method `absent`", site(root, "absent")),
            ("undefined variable `last`", site(root, "last")),
        ],
    );
    for text in ["p.mix(true, missing)", "p.mix(other)", "p.absent(last)"] {
        let call = site(root, text);
        assert_eq!(bodies.call_functions.function_at(call), None);
        assert!(!bodies.call_functions.direct_targets.contains_key(&call));
    }
    assert!(bodies.evaluation_candidates.values.is_empty());
}

fn method_diagnostics(source: &str) -> Vec<Diagnostic> {
    let loaded = load(source, &[]);
    let (_, mut diagnostics) = type_methods(&loaded.program);
    diagnostics.sort_by_key(|diagnostic| diagnostic.span.start);
    diagnostics
}

#[test]
fn value_receivers_accept_temporaries_chains_and_copy_from_references() {
    let source = "
        struct Point { n: i32 }
        impl Point { fn next(p: Self) -> Self { return p; } }
        fn make() -> Point { return Point { n: 1 }; }
        fn copy(p: &Point) -> i32 { return p.next().n; }
        fn chain() -> i32 { return make().next().next().n; }";
    assert_eq!(method_diagnostics(source), []);
}

#[test]
fn borrow_receivers_accept_projections_and_reborrows() {
    let source = "
        struct Point {}
        struct Outer { p: Point }
        impl Point { fn read(p: &Self) {} fn change(p: &mut Self) {} }
        fn test(a: &mut [Outer], i: i32, p: &Point, q: &mut Point) {
            a[i].p.read(); a[i].p.change(); p.read(); q.read(); q.change();
        }";
    assert_eq!(method_diagnostics(source), []);
}

#[test]
fn invalid_receiver_passing_uses_existing_diagnostics_at_the_receiver() {
    let source = "
        #[move] struct Handle {}
        struct Point {}
        trait Take { fn take(x: Self); }
        impl Handle {
            fn take(x: Self) {}
            fn read(x: &Self) {}
            fn write(x: &mut Self) {}
        }
        impl Point { fn write(x: &mut Self) {} }
        fn make() -> Handle { return Handle {}; }
        fn through_ref(borrowed: &Handle) { borrowed.take(); }
        fn generic_ref<T: Take>(shared: &T) { shared.take(); }
        fn generic_mut<T: Take>(exclusive: &mut T) { exclusive.take(); }
        fn bad(readonly: &Handle, xs: &[Point], i: i32) {
            readonly.write(); xs[i].write(); make().read();
            let fixed = Handle {}; fixed.write();
        }";
    assert_eq!(
        messages(&method_diagnostics(source)),
        [
            (
                "cannot move a value through a reference parameter",
                site(source, "borrowed")
            ),
            (
                "cannot move a value through a reference parameter",
                site(source, "shared")
            ),
            (
                "cannot move a value through a reference parameter",
                site(source, "exclusive")
            ),
            (
                "cannot create mutable reference to immutable place `readonly`",
                site(source, "readonly")
            ),
            (
                "cannot create mutable reference to immutable place `xs`",
                site(source, "xs[i]")
            ),
            (
                "reference argument requires a place",
                site(source, "make()")
            ),
            (
                "cannot create mutable reference to immutable place `fixed`",
                site(source, "fixed")
            ),
        ]
    );
}

#[test]
fn implicit_borrows_conflict_with_explicit_arguments_and_full_expression_reads() {
    let source = "
        struct Counter { n: i32 }
        impl Counter {
            fn add2(c: &mut Self, other: &mut Self) {}
            fn inc(c: &mut Self) -> i32 { return c.n; }
        }
        fn conflict() {
            let mut c = Counter { n: 0 };
            c.add2(&mut c);
            c.inc() + c.n;
        }";
    assert_eq!(
        messages(&method_diagnostics(source)),
        [
            (
                "overlapping reference arguments are not allowed when either is mutable",
                site(source, "&mut c")
            ),
            (
                "place overlaps a mutable reference call in the same full expression",
                site(source, "c.n")
            ),
        ]
    );
}

#[test]
fn value_receivers_move_and_borrow_receivers_check_moves_and_guards() {
    let source = "
        #[move] struct Handle { n: i32 }
        struct Outer { h: Handle }
        enum Counter { Zero }
        impl Handle {
            fn read(h: &Self) {}
            fn take(h: &Self, next: Self) {}
            fn eat(h: Self) {}
            fn next(h: Self) -> Self { return h; }
        }
        impl Counter {
            fn change(c: &mut Self) -> bool { return true; }
            fn read(c: &Self, h: &Handle) {}
        }
        fn index(h: Handle) -> i32 { return 0; }
        fn conflict(handle: Handle) { handle.take(handle); }
        fn indexed(xs: &[Counter], h: Handle) { xs[index(h)].read(&h); }
        fn after_move(owned: Handle) { owned.next().eat(); owned.read(); }
        fn partial(outer: Outer) { outer.h.eat(); }
        fn guarded(c: &mut Counter) {
            match (&c) { _ if c.change() => {}, _ => {} }
        }";
    assert_eq!(
        messages(&method_diagnostics(source)),
        [
            (
                "reference argument overlaps a move in another argument of the same call",
                Span::new(
                    source.find("handle.take").unwrap(),
                    source.find("handle.take").unwrap() + "handle".len()
                )
            ),
            (
                "reference argument overlaps a move in another argument of the same call",
                site(source, "&h")
            ),
            ("use of moved value", site(source, "owned")),
            (
                "cannot move a field out of a struct",
                site(source, "outer.h")
            ),
            (
                "`match` guard cannot change or consume the observed place",
                Span::new(
                    source.find("c.change()").unwrap(),
                    source.find("c.change()").unwrap() + 1
                )
            ),
        ]
    );
}

#[test]
fn defer_protects_bindings_used_by_receiver_index_and_explicit_arguments() {
    let source = "
        #[move] struct Handle {}
        struct Counter {}
        impl Handle { fn read(h: &Self) {} }
        impl Counter { fn read(c: &Self, h: &Handle) {} }
        fn eat(h: Handle) {}
        fn index(h: Handle) -> i32 { return 0; }
        fn receiver(first: Handle) { defer first.read(); eat(first); }
        fn projected(xs: &[Counter], second: Handle, third: Handle) {
            defer xs[index(second)].read(&third);
            eat(second); eat(third);
        }";
    assert_eq!(
        messages(&method_diagnostics(source)),
        [
            (
                "cannot move a value protected by defer",
                site(source, "first")
            ),
            (
                "cannot move a value protected by defer",
                site(source, "second")
            ),
            (
                "cannot move a value protected by defer",
                site(source, "third")
            ),
        ]
    );
}

#[test]
fn method_evaluation_plans_cover_value_results_and_borrowed_places() {
    use crate::types::{
        CallOperandKey, EvaluationPlan, OperandCapture, PlaceProjection, ReferenceAccess, TempKey,
        TempRole,
    };

    let source = "
        struct Counter { n: i32 }
        struct Data { cells: [Counter; 2] }
        impl Counter {
            fn get(c: &Self) -> i32 { return c.n; }
            fn f(c: &mut Self, other: &mut Self, n: i32) { c.n = other.n + n; }
            fn next(c: Self) -> Self { return c; }
        }
        impl Data { fn next(d: Self) -> Self { return d; } }
        fn side_effect() -> i32 { return 1; }
        fn test(c: Counter, data: Data, xs: &mut [Counter], i: i32) -> i32 {
            let mut other = Counter { n: 0 };
            c.get();
            data.cells[i].get();
            xs[i].f(&mut other, side_effect());
            return c.next().next().n + data.next().cells[i].n;
        }";
    let loaded = load(source, &[]);
    let model = analyze_for_compilation(&loaded.program, None).unwrap();
    assert_eq!(
        evaluation::plan_evaluation(&loaded.program.functions, &model),
        model.evaluation
    );

    let counter = ResolvedType::Struct(StructId(0));
    for (call, access, projection) in [
        ("c.get()", ReferenceAccess::Shared, None),
        (
            "data.cells[i].get()",
            ReferenceAccess::Shared,
            Some("data.cells[i]"),
        ),
        (
            "xs[i].f(&mut other, side_effect())",
            ReferenceAccess::Mutable,
            Some("xs[i]"),
        ),
    ] {
        let call = site(source, call);
        let key = CallOperandKey { call, index: 0 };
        let reference = model.implicit_reference_at(key).unwrap();
        assert_eq!((&reference.ty, reference.access), (&counter, access));
        let EvaluationPlan::ReferencePlace {
            operand,
            access: planned,
            anchors,
        } = &model.evaluation_plans_at(call)[0]
        else {
            panic!("expected a reference place at {call:?}");
        };
        assert_eq!((*operand, *planned), (Some(key), access));
        if let Some(projection) = projection {
            let index = site(source, projection);
            assert!(matches!(
                reference.path.projections.last(),
                Some(PlaceProjection::Index(None))
            ));
            assert_eq!(reference.anchors.len(), 1);
            assert_eq!(anchors.len(), 1);
            assert_eq!(anchors[0].anchor.access, index);
            assert_eq!(anchors[0].anchor.ty, counter);
            assert_eq!(
                anchors[0].key,
                TempKey {
                    owner: call,
                    role: TempRole::ReceiverAnchor,
                    ordinal: 0
                }
            );
            assert!(matches!(
                model.bounds_site_at(index),
                Some(crate::types::BoundsSite::Runtime { .. })
            ));
            assert!(model.evaluation_plans_at(index).is_empty());
        } else {
            assert!(reference.path.projections.is_empty());
            assert!(anchors.is_empty());
        }
    }
    let call = site(source, "xs[i].f(&mut other, side_effect())");
    let [_, EvaluationPlan::OrderedValues { captures }] = model.evaluation_plans_at(call) else {
        panic!("expected ordered address captures");
    };
    assert_eq!(captures.len(), 2);
    for (index, capture) in captures.iter().enumerate() {
        assert_eq!(capture.call_operand(), Some(CallOperandKey { call, index }));
        assert_eq!(
            capture.key(),
            TempKey {
                owner: call,
                role: TempRole::ReferenceAddress,
                ordinal: index
            }
        );
        assert!(matches!(
            capture,
            OperandCapture::ReferenceAddress {
                access: ReferenceAccess::Mutable,
                ..
            }
        ));
    }
    for call in ["c.get()", "data.cells[i].get()"] {
        assert_eq!(model.evaluation_plans_at(site(source, call)).len(), 1);
    }
    for (chain, call) in [
        ("c.next().next().n", "c.next().next()"),
        ("data.next().cells[i].n", "data.next()"),
    ] {
        assert_eq!(
            model.call_result_at(site(source, chain)).unwrap().call,
            site(source, call)
        );
    }
}
#[test]
fn method_propagation_orders_receiver_places_and_explicit_arguments() {
    use crate::types::{
        BodyId, BodyOwner, CallOperandKey, EvaluationPlan, EvaluationTempKind, PropagationAction,
    };

    let source = "
        import std;
        struct Cell { n: i32 }
        impl Cell {
            fn get(c: &Self) -> i32 { return c.n; }
            fn sum(c: &Self, n: i32) -> i32 { return c.n + n; }
            fn put(c: &mut Self, n: i32) { c.n = n; }
        }
        fn effect() -> i32 { return 1; }
        fn test(ro: [Cell; 2], slice: &mut [Cell], pos: i32,
                idx: std.Result<i32, u8>, arg: std.Result<i32, u8>) -> std.Result<i32, u8> {
            let mut rw: [Cell; 2] = [Cell { n: 0 }, Cell { n: 0 }];
            ro[idx?].get();
            ro[pos].sum(arg?);
            rw[idx?].put(arg?);
            slice[idx?].put(effect());
            return std.Result::<i32, u8>::Ok(0);
        }";
    let (loaded, checked) = load_checked(source, &[]);
    let validated = crate::validated::analyze_program(&loaded.program, checked, None).unwrap();
    let (owner, function) = validated
        .defined_functions()
        .find(|(_, function)| function.name.value == "test")
        .unwrap();
    let model = validated.body(Some(owner));
    // 伝播の解析結果はプログラム全体のモデルで共有される。
    let mut facts = validated.body(None).body_analyses.clone();
    let mut replanned = model.clone();
    evaluation::plan_bodies(
        std::slice::from_ref(function),
        extern_buffers::external_ids(&loaded.program),
        Some(owner),
        &mut replanned,
        &mut facts,
    );
    let planned = replanned.evaluation;
    assert_eq!(planned, model.evaluation);
    let body = BodyId::Function(BodyOwner::Concrete(owner));
    use EvaluationTempKind::{PlacePointer, ReadOnlyPlacePointer, Value};
    for (text, receiver, explicit, base_kind, address_kind) in [
        (
            "ro[idx?].get()",
            "ro[idx?]",
            None,
            Some(ReadOnlyPlacePointer),
            None,
        ),
        (
            "ro[pos].sum(arg?)",
            "ro[pos]",
            Some("arg?"),
            None,
            Some(ReadOnlyPlacePointer),
        ),
        (
            "rw[idx?].put(arg?)",
            "rw[idx?]",
            Some("arg?"),
            Some(PlacePointer),
            Some(PlacePointer),
        ),
        (
            "slice[idx?].put(effect())",
            "slice[idx?]",
            Some("effect()"),
            Some(Value),
            Some(PlacePointer),
        ),
    ] {
        let call = site(source, text);
        let receiver = Span::new(call.start, call.start + receiver.len());
        let plan = planned.propagation_at(call).unwrap();
        assert_eq!(plan.body, body);
        let PropagationAction::Ordered { operands } = &plan.action else {
            panic!("expected ordered method evaluation");
        };
        assert_eq!(operands.len(), 1 + usize::from(explicit.is_some()));
        assert_eq!(operands[0].expression, receiver);
        assert_eq!(
            operands[0].call_operand,
            Some(CallOperandKey { call, index: 0 })
        );
        assert_eq!(
            operands[0].storage.as_ref().map(|storage| storage.kind),
            address_kind
        );
        if let Some(storage) = &operands[0].storage {
            assert_eq!(storage.ty, ResolvedType::Struct(StructId(0)));
            let [_, EvaluationPlan::OrderedValues { captures }] = planned.plans_at(call) else {
                panic!("expected one reusable ordered capture");
            };
            assert_eq!(captures.len(), 1);
            assert_eq!(storage.key, captures[0].key());
        }
        if let Some(explicit) = explicit {
            let start = call.start + text.rfind(explicit).unwrap();
            assert_eq!(
                operands[1].expression,
                Span::new(start, start + explicit.len())
            );
            assert_eq!(
                operands[1].call_operand,
                Some(CallOperandKey { call, index: 1 })
            );
            assert!(operands[1].storage.is_none());
            if explicit == "arg?" {
                assert!(matches!(
                    planned
                        .propagation_at(operands[1].expression)
                        .unwrap()
                        .action,
                    PropagationAction::Input { .. }
                ));
            }
        }
        if let Some(kind) = base_kind {
            let PropagationAction::Index { base, index } =
                &planned.propagation_at(receiver).unwrap().action
            else {
                panic!("expected index evaluation in the receiver");
            };
            let base = base.storage.as_ref().unwrap();
            assert_eq!(base.kind, kind);
            assert!(match (&base.ty, kind) {
                (
                    ResolvedType::Array { length: 2, element },
                    ReadOnlyPlacePointer | PlacePointer,
                )
                | (ResolvedType::Slice { element, .. }, Value) =>
                    element.as_ref() == &ResolvedType::Struct(StructId(0)),
                _ => false,
            });
            assert_eq!(&source[index.start..index.end], "idx?");
            assert!(matches!(
                planned.propagation_at(*index).unwrap().action,
                PropagationAction::Input { .. }
            ));
        }
    }
}

#[test]
fn value_if_and_let_in_expand_method_calls_without_a_question_mark() {
    use crate::types::{CallOperandKey, EvaluationTempKind, PropagationAction};

    let source = "
        struct Cell { n: i32 }
        impl Cell { fn sum(c: Self, n: i32) -> i32 { return c.n + n; } }
        fn make() -> Cell { return Cell { n: 1 }; }
        fn test(choose: bool) {
            make().sum(if choose { 2 } else { 3 });
            (if choose { make().sum(let n = 4 in n) } else { 0 });
        }";
    let loaded = load(source, &[]);
    let model = analyze_for_compilation(&loaded.program, None).unwrap();
    let planned = evaluation::plan_evaluation(&loaded.program.functions, &model);
    for (call, arg) in [
        (
            "make().sum(if choose { 2 } else { 3 })",
            "if choose { 2 } else { 3 }",
        ),
        ("make().sum(let n = 4 in n)", "let n = 4 in n"),
    ] {
        let call = site(source, call);
        let PropagationAction::Ordered { operands } = &planned.propagation_at(call).unwrap().action
        else {
            panic!("expected ordered method evaluation");
        };
        assert_eq!(operands.len(), 2);
        assert_eq!(
            operands[0].expression,
            Span::new(call.start, call.start + "make()".len())
        );
        assert_eq!(operands[1].expression, site(source, arg));
        for (index, operand) in operands.iter().enumerate() {
            assert_eq!(operand.call_operand, Some(CallOperandKey { call, index }));
        }
        let storage = operands[0].storage.as_ref().unwrap();
        assert_eq!(
            (storage.kind, &storage.ty),
            (
                EvaluationTempKind::Value,
                &ResolvedType::Struct(StructId(0))
            )
        );
        assert!(operands[1].storage.is_none());
        let argument = &planned
            .propagation_at(operands[1].expression)
            .unwrap()
            .action;
        assert!(match argument {
            PropagationAction::ValueIf { .. } => arg.starts_with("if "),
            PropagationAction::LetIn { .. } => arg.starts_with("let "),
            _ => false,
        });
    }
}
#[test]
fn validated_bodies_expose_method_reference_plans_and_storage_for_both_paths() {
    use crate::types::{
        BodyId, BodyOwner, CallOperandKey, EvaluationPlan, EvaluationTempKind, OperandCapture,
        PropagationAction, ReferenceArgumentKind, TempRole,
    };

    let source = "
        import std;
        struct Cell { n: i32 }
        impl Cell {
            fn sum(c: &Self, numbers: &[i32], n: i32) -> i32 { return c.n + n; }
        }
        fn effect() -> i32 { return 1; }
        fn ordinary(cells: &[Cell], numbers: &[i32], i: i32) -> i32 {
            return cells[i].sum(&numbers, effect());
        }
        fn early(cells: &[Cell], numbers: &[i32], idx: std.Result<i32, u8>,
                 arg: std.Result<i32, u8>) -> std.Result<i32, u8> {
            return std.Result::<i32, u8>::Ok(cells[idx?].sum(&numbers, arg?));
        }";
    let (loaded, checked) = load_checked(source, &[]);
    let validated = crate::validated::analyze_program(&loaded.program, checked, None).unwrap();
    let owner = |name| {
        validated
            .defined_functions()
            .find(|(_, function)| function.name.value == name)
            .unwrap()
            .0
    };
    for (name, other_name, text, early) in [
        (
            "ordinary",
            "early",
            "cells[i].sum(&numbers, effect())",
            false,
        ),
        ("early", "ordinary", "cells[idx?].sum(&numbers, arg?)", true),
    ] {
        let owner_id = owner(name);
        let body = BodyId::Function(BodyOwner::Concrete(owner_id));
        let model = validated.body(Some(owner_id));
        let call = site(source, text);
        let key = CallOperandKey { call, index: 0 };
        let (reference, plan) = validated.body_implicit_reference_at(body, key).unwrap();
        assert_eq!(model.implicit_reference_at(key), Some(reference));
        assert_eq!(model.implicit_reference_plan_at(key), Some(plan));
        assert!(
            validated
                .body_implicit_reference_at(
                    BodyId::Function(BodyOwner::Concrete(owner(other_name))),
                    key,
                )
                .is_none()
        );
        assert_eq!(reference.kind, ReferenceArgumentKind::Address);
        let EvaluationPlan::ReferencePlace { anchors, .. } = plan else {
            panic!("expected receiver place plan");
        };
        let requests = validated.body_evaluation_temp_requests(body).unwrap();
        assert_eq!(anchors.len(), 1);
        assert_eq!(anchors[0].key.role, TempRole::ReceiverAnchor);

        let expressions = evaluation::body_expressions(&loaded.program.functions[owner_id.0].body);
        let expression = expressions
            .iter()
            .find(|expression| expression.span() == call)
            .unwrap();
        let operands: Vec<_> = expression
            .call_operands()
            .unwrap()
            .map(Expression::span)
            .collect();
        assert!(model.reference_argument_at(operands[0]).is_none());
        assert_eq!(
            model.reference_argument_at(operands[1]).unwrap().kind,
            ReferenceArgumentKind::ForwardedSlice
        );
        let [_, EvaluationPlan::OrderedValues { captures }] = model.evaluation_plans_at(call)
        else {
            panic!("expected method operand captures");
        };
        assert!(matches!(
            captures.as_slice(),
            [
                OperandCapture::ReferenceAddress { .. },
                OperandCapture::SliceDescriptor { .. }
            ]
        ));
        for (index, capture) in captures.iter().enumerate() {
            assert_eq!(capture.operand(), operands[index]);
            assert_eq!(capture.call_operand(), Some(CallOperandKey { call, index }));
            let kind = [
                EvaluationTempKind::ReadOnlyPlacePointer,
                EvaluationTempKind::Value,
            ][index];
            assert_eq!(
                requests
                    .iter()
                    .filter(|request| {
                        request.key == capture.key()
                            && &request.ty == capture.ty()
                            && request.kind == kind
                    })
                    .count(),
                1
            );
        }
        let propagation = validated.propagation_evaluation_at(body, call);
        if early {
            let PropagationAction::Ordered { operands } = &propagation.unwrap().action else {
                panic!("expected ordered propagation");
            };
            assert_eq!(operands.len(), 3);
            for (operand, capture) in operands.iter().zip(captures) {
                assert_eq!(operand.call_operand, capture.call_operand());
                assert_eq!(operand.storage.as_ref().unwrap().key, capture.key());
            }
        } else {
            assert!(propagation.is_none());
        }
    }
}
