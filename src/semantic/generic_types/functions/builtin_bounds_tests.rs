use super::*;
use crate::modules::{InMemoryModuleSource, load_for_compilation};
use traits::{Bound, BuiltinBound};

fn program(root: &str, support: &[(&str, &str)]) -> Program {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", root);
    for &(path, source) in support {
        sources.add_file(path, source);
    }
    let (mut loaded, _) = load_for_compilation("main.cyt", &sources).unwrap();
    crate::trait_paths::rewrite(&mut loaded.program);
    loaded.program
}

fn check(program: &Program) -> (AnalyzedBodies, Vec<Diagnostic>) {
    check_with_operations(program, None)
}

fn check_with_operations(
    program: &Program,
    checked: Option<CheckedOperations>,
) -> (AnalyzedBodies, Vec<Diagnostic>) {
    let preparation = const_eval::prepare(program);
    assert!(
        preparation.diagnostics.is_empty(),
        "{:?}",
        preparation.diagnostics
    );
    let (bodies, diagnostics, _) =
        check_function_bodies_with_constants(program, checked, &preparation.facts);
    (bodies, diagnostics)
}

fn site(source: &str, text: &str) -> Span {
    let start = source.rfind(text).unwrap();
    Span::new(start, start + text.len())
}

fn first_declaration_body(bodies: &AnalyzedBodies) -> &crate::types::BodyAnalysis {
    bodies
        .body_analyses
        .get(crate::types::BodyId::Function(
            crate::types::BodyOwner::Declaration(FunctionId(0)),
        ))
        .unwrap()
}

fn rejects(source: &str, support: &[(&str, &str)], text: &str, message: &str) {
    let (_, diagnostics) = check(&program(source, support));
    assert_eq!(
        diagnostics,
        [Diagnostic::new(message, site(source, text))],
        "{source}"
    );
}

fn declaration_inputs(program: &Program) -> GlobalInputs {
    let preparation = const_eval::prepare(program);
    let mut diagnostics = preparation.diagnostics;
    let declarations = collect_prepared(program, &preparation.facts, &mut diagnostics);
    let raw = collect_function_declarations_with_constants(
        program,
        &declarations,
        &preparation.facts.index,
        &mut diagnostics,
    );
    let mut builder = Builder::new(program, &declarations, &mut diagnostics);
    builder.output.provenance.active = Some(instances::TypeOwner::Declaration);
    super::super::uses::collect(program, &mut builder, &mut diagnostics);
    builder
        .output
        .source_uses
        .set_function_scopes(program, &raw);
    let mut inputs = function_check_inputs(program, &declarations, raw, builder, &mut diagnostics);
    function_size_limits(&mut inputs, &mut diagnostics);
    std::mem::take(&mut inputs.provenance).report(|_, error| diagnostics.push(error));
    assert_eq!(diagnostics, []);
    inputs
}

#[test]
fn probe_rejects_prepared_calls_that_violate_builtin_bounds() {
    let source = "fn bad<T: Add>(x: T) -> T { return x; }
        fn caller() { let a = bad::<bool>(true); let b = bad::<i32>(1); }";
    let program = program(source, &[]);
    let mut diagnostics = Vec::new();
    let declarations = super::super::collect(&program, &mut diagnostics);
    let raw = collect_function_declarations(&program, &declarations, &mut diagnostics);
    let mut builder = Builder::new(&program, &declarations, &mut diagnostics);
    super::super::uses::collect(&program, &mut builder, &mut diagnostics);
    builder
        .output
        .source_uses
        .set_function_scopes(&program, &raw);
    let checking = BodyCheckContext {
        checked_operations: None,
        instance_typing: None,
        iterator_check: Default::default(),
    };
    let probe = |builder: &Builder<'_, '_>, discarded: &mut Vec<Diagnostic>| {
        probe_call_targets(&program, &declarations, &raw, builder, &checking, discarded)
    };
    let invalid = site(source, "bad::<bool>(true)");
    let valid = site(source, "bad::<i32>(1)");
    let targets = probe(&builder, &mut Vec::new());
    super::super::uses::collect_calls(&program, &raw, &targets, &mut builder, &mut diagnostics);
    assert_eq!(diagnostics, []);
    assert!(builder.output.source_uses.calls.contains_key(&invalid));
    assert!(builder.output.source_uses.calls.contains_key(&valid));

    let mut discarded = Vec::new();
    let targets = probe(&builder, &mut discarded);
    assert_eq!(
        discarded,
        [Diagnostic::new(
            "`bool` does not satisfy built-in bound `Add`",
            invalid,
        )]
    );
    assert!(!targets.contains_key(&invalid));
    assert!(targets.contains_key(&valid));
}

#[test]
fn bounds_resolve_in_parameter_and_written_order() {
    let program = program(
        "import Ord; import support; struct Eq {} trait Score {}
         fn one<T: Copy, U: Eq, V: Ord>() {}
         fn mixed<T: Ord + Score + Eq + Copy + support.Copy, U: Eq + Ord>() {}",
        &[
            ("Ord.cyt", "pub trait Ord {}"),
            ("support.cyt", "pub trait Copy {}"),
        ],
    );
    let globals = declaration_inputs(&program).globals;
    let trait_bound = |module, name| Bound::Trait(globals.traits.named(module, name).unwrap());
    let copy = Bound::Builtin(BuiltinBound::Copy);
    let eq = Bound::Builtin(BuiltinBound::Eq);
    let ord = Bound::Builtin(BuiltinBound::Ord);
    let root = ModuleId(0);
    let score = trait_bound(root, "Score");
    let qualified_copy = trait_bound(globals.resolve_import(root, "support").unwrap(), "Copy");
    assert_eq!(globals.bounds_of(FunctionId(0), 0), Some([copy].as_slice()));
    assert_eq!(globals.bounds_of(FunctionId(0), 1), Some([eq].as_slice()));
    assert_eq!(globals.bounds_of(FunctionId(0), 2), Some([ord].as_slice()));
    assert_eq!(
        globals.bounds_of(FunctionId(1), 0),
        Some([ord, score, eq, copy, qualified_copy].as_slice())
    );
    assert_eq!(
        globals.bounds_of(FunctionId(1), 1),
        Some([eq, ord].as_slice())
    );
}

#[test]
fn concrete_builtin_bound_classification_uses_validated_storage() {
    let declarations = "struct Arg<T> {}
        struct Plain { value: i32 }
        enum Choice { Make(i32) }
        #[move] struct Owned {}
        #[move] enum OwnedChoice { Empty }
        struct StoresOwned { value: Owned }
        enum OwnsPayload { Make(Owned) }
        struct Tag<T> { id: i32 }
        struct Box<T> { value: T }";
    for (types, expected) in [
        (
            &[
                "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "f32", "f64",
            ][..],
            [true, true, true],
        ),
        (&["bool", "str"][..], [true, true, false]),
        (
            &["Plain", "Choice", "[str; 2]", "Tag<Owned>"][..],
            [true, false, false],
        ),
        (
            &[
                "Owned",
                "OwnedChoice",
                "StoresOwned",
                "OwnsPayload",
                "Box<Owned>",
            ][..],
            [false, false, false],
        ),
    ] {
        for spelling in types {
            let source = format!("{declarations} fn unused(arg: Arg<{spelling}>) {{}}");
            let inputs = declaration_inputs(&program(&source, &[]));
            let ResolvedType::Struct(id) = inputs.globals.signatures[0].params[0].ty else {
                panic!("invalid type argument: {spelling}");
            };
            let [ty] = inputs.globals.struct_origins[id.0].arguments.as_slice() else {
                panic!("missing type argument: {spelling}");
            };
            assert!(inputs.moves.type_is_valid(ty));
            assert!(!inputs.globals.depends_on_type_parameter(ty));
            assert_eq!(
                [BuiltinBound::Copy, BuiltinBound::Eq, BuiltinBound::Ord]
                    .map(|bound| bound.accepts_concrete(ty, &inputs.moves)),
                expected,
                "{spelling}"
            );
        }
    }

    let inputs = declaration_inputs(&program("fn unused(pair: (i32, bool)) {}", &[]));
    let ty = &inputs.globals.signatures[0].params[0].ty;
    assert!(inputs.moves.type_is_valid(ty));
    assert_eq!(
        [BuiltinBound::Copy, BuiltinBound::Eq, BuiltinBound::Ord]
            .map(|bound| bound.accepts_concrete(ty, &inputs.moves)),
        [true, false, false]
    );
    rejects(
        "struct Arg<T> {} fn unused(arg: Arg<(i32, bool)>) {}",
        &[],
        "(i32, bool)",
        "tuple types are only supported in ordinary value declarations",
    );
}

#[test]
fn bounds_keep_user_trait_visibility_and_qualified_lookup() {
    for name in ["Copy", "Eq", "Ord"] {
        let source = format!("trait {name} {{}} pub fn f<T: {name}>() {{}}");
        rejects(
            &source,
            &[],
            name,
            &format!("trait `{name}` is not public and cannot be used in a public declaration"),
        );
    }
    rejects(
        "import support; fn f<T: support.Copy>() {}",
        &[("support.cyt", "trait Copy {}")],
        "support.Copy",
        "trait `Copy` is not public in module `support`",
    );
    rejects(
        "import support; fn f<T: support.Ord>() {}",
        &[("support.cyt", "pub struct Ord {}")],
        "support.Ord",
        "`Ord` is not a trait",
    );
}

#[test]
fn duplicate_and_unresolved_bounds_are_reported_once() {
    for name in ["Copy", "Eq", "Ord"] {
        let source = format!("fn f<T: {name} + {name}>() {{}}");
        rejects(
            &source,
            &[],
            name,
            &format!("duplicate built-in bound `{name}`"),
        );
    }
    rejects(
        "trait Copy {} fn f<T: Copy + Copy>() {}",
        &[],
        "Copy",
        "duplicate trait bound `Copy`",
    );
    rejects(
        "trait Score { fn read(x: Self); }
         fn f<T: Copy + Missing>(x: T) { Score::<T>::read(x); x.read(); }",
        &[],
        "Missing",
        "undefined trait `Missing`",
    );
}

#[test]
fn only_user_traits_supply_method_and_path_candidates() {
    let source = "trait Score { fn read(x: Self) -> i32; }
                  fn f<T: Copy + Score>(x: T, y: T) -> i32 {
                      return x.read() + Score::<T>::read(y);
                  }";
    let (bodies, diagnostics) = check(&program(source, &[]));
    assert_eq!(diagnostics, []);
    assert!(bodies.method_call_resolutions()[&site(source, "x.read()")].arguments_valid);
    assert_eq!(
        bodies.deferred_trait_call_targets()[&site(source, "Score::<T>::read(y)")],
        traits::TraitId(0)
    );
    rejects(
        "fn f<T: Copy>(x: T) { x.copy(); }",
        &[],
        "copy",
        "`T` has no method `copy`",
    );
}

#[test]
fn forwarding_checks_each_parameter_in_written_bound_order() {
    let (_, diagnostics) = check(&program(
        "fn leaf<U: Eq>() {} fn unused<T: Ord>() { leaf::<T>(); }",
        &[],
    ));
    assert_eq!(diagnostics, []);

    let source = "trait Score {}
        fn leaf<A: Ord + Copy, B: Score + Copy>() {}
        fn unused<T: Eq, U: Ord>() { leaf::<T, U>(); }";
    let (_, diagnostics) = check(&program(source, &[]));
    let start = site(source, "T, U").start;
    assert_eq!(
        diagnostics,
        [
            Diagnostic::new(
                "type parameter `T` is missing built-in bound `Ord`",
                Span::new(start, start + 1),
            ),
            Diagnostic::new(
                "type parameter `U` is missing trait bound `Score`",
                Span::new(start + 3, start + 4),
            ),
        ],
    );
}

#[test]
fn forwarding_distinguishes_builtin_and_user_eq_in_both_directions() {
    rejects(
        "import support; fn unused<T: Eq>() { support.leaf::<T>(); }",
        &[("support.cyt", "pub trait Eq {} pub fn leaf<U: Eq>() {}")],
        "T",
        "type parameter `T` is missing trait bound `Eq`",
    );
    rejects(
        "import support; trait Eq {} fn unused<T: Eq>() { support.leaf::<T>(); }",
        &[("support.cyt", "pub fn leaf<U: Eq>() {}")],
        "T",
        "type parameter `T` is missing built-in bound `Eq`",
    );
}

#[test]
fn declaration_reports_closed_bounds_independently_of_forwarding() {
    let source = "fn leaf<A: Eq, B: Ord>() {}
        fn unused<T: Copy>() { leaf::<T, bool>(); }";
    let (_, diagnostics) = check(&program(source, &[]));
    let forwarded = site(source, "T, bool").start;
    assert_eq!(
        diagnostics,
        [
            Diagnostic::new(
                "`bool` does not satisfy built-in bound `Ord`",
                site(source, "leaf::<T, bool>()"),
            ),
            Diagnostic::new(
                "type parameter `T` is missing built-in bound `Eq`",
                Span::new(forwarded, forwarded + 1),
            ),
        ],
    );
}

#[test]
fn declaration_checks_valid_closed_types_in_parameter_and_bound_order() {
    for (bounds, reason) in [
        (
            "Copy + Score",
            "`Owned` does not satisfy built-in bound `Copy`",
        ),
        ("Score + Copy", "`Owned` does not implement `Score`"),
    ] {
        let source = format!(
            "trait Score {{}} #[move] struct Owned {{}}
             fn leaf<A: {bounds}, B: Ord>() {{}}
             fn unused() {{ leaf::<Owned, bool>(); }}"
        );
        rejects(&source, &[], "leaf::<Owned, bool>()", reason);
    }
    for source in [
        "fn leaf<U: Eq>() {} fn unused() { leaf::<bool>(); }",
        "fn leaf<U: Eq>() {} fn unused<T: Ord>() { leaf::<[T; 1]>(); }",
        "fn id<U>() {} fn unused<T: Copy>() { id::<[T; 1]>(); }",
    ] {
        let (_, diagnostics) = check(&program(source, &[]));
        assert_eq!(diagnostics, [], "{source}");
    }
}

#[test]
fn declaration_skips_oversized_arguments_and_checks_valid_siblings() {
    let huge = "[i64; 1152921504606846976]";
    let source = format!("fn leaf<U: Eq>() {{}} fn unused() {{ leaf::<{huge}>(); }}");
    rejects(
        &source,
        &[],
        huge,
        "object size exceeds the Cytlus limit of 9223372036854775807 bytes",
    );

    let call = format!("leaf::<{huge}, bool>()");
    let source = format!("fn leaf<U: Eq, V: Ord>() {{}} fn unused() {{ {call}; }}");
    let (_, diagnostics) = check(&program(&source, &[]));
    assert_eq!(
        diagnostics,
        [
            Diagnostic::new(
                "`bool` does not satisfy built-in bound `Ord`",
                site(&source, &call),
            ),
            object_size_diagnostic(site(&source, huge)),
        ],
    );

    let source = format!(
        "struct Huge {{ field: {huge} }} fn leaf<U: Eq>() {{}} fn unused() {{ leaf::<Huge>(); }}"
    );
    rejects(
        &source,
        &[],
        huge,
        "object size exceeds the Cytlus limit of 9223372036854775807 bytes",
    );
}

#[test]
fn unit_fails_ord_in_an_unused_body() {
    rejects(
        "fn leaf<T: Ord>() {} fn unused() { leaf::<Unit>(); }",
        &[],
        "leaf::<Unit>()",
        "`Unit` does not satisfy built-in bound `Ord`",
    );
}

#[test]
fn invalid_closed_type_arguments_keep_their_existing_diagnostics() {
    for (argument, error_site, reason) in [
        (
            "&i32",
            "&",
            "reference types are only allowed as function parameter types",
        ),
        (
            "&mut i32",
            "&",
            "reference types are only allowed as function parameter types",
        ),
        (
            "&[i32]",
            "&",
            "reference types are only allowed as function parameter types",
        ),
        (
            "fn(i32) -> i32",
            "fn(i32) -> i32",
            "function types are only allowed as ordinary named function parameter types",
        ),
        (
            "[Owned; 1]",
            "[Owned; 1]",
            "array element types cannot contain move types",
        ),
        (
            "(Owned, i32)",
            "(Owned, i32)",
            "tuple types are only supported in ordinary value declarations",
        ),
    ] {
        let source = format!(
            "#[move] struct Owned {{}} fn leaf<T: Ord>() {{}} fn unused() {{ leaf::<{argument}>(); }}"
        );
        rejects(&source, &[], error_site, reason);
    }
}

#[test]
fn bare_slice_type_argument_keeps_its_parser_diagnostic() {
    let source = "fn leaf<T: Ord>() {} fn unused() { leaf::<[i32]>(); }";
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    let Err(failure) = load_for_compilation("main.cyt", &sources) else {
        panic!("bare slice type argument was parsed");
    };
    assert_eq!(
        failure.diagnostics,
        [crate::diagnostic::Diagnostic::new(
            "expected `;` after the array element type, found `]`",
            site(source, "]"),
        )],
    );
}

#[test]
fn invalid_array_length_has_no_bound_diagnostic() {
    let source = "fn leaf<T: Ord>() {} fn unused() { leaf::<[i32; -1]>(); }";
    let program = program(source, &[]);
    let preparation = const_eval::prepare(&program);
    let (_, errors, _) = check_function_bodies_with_constants(&program, None, &preparation.facts);
    assert_eq!(errors, []);
    assert_eq!(
        preparation.diagnostics,
        [Diagnostic::new(
            "array length must be positive",
            site(source, "-1")
        )],
    );
}

#[test]
fn opaque_comparisons_with_builtin_guarantees_have_type_bool() {
    for (bound, operators) in [
        ("Eq", &["==", "!="][..]),
        ("Ord", &["==", "!=", "<", "<=", ">", ">="][..]),
    ] {
        for operator in operators {
            let expression = format!("left {operator} right");
            let source = format!(
                "fn unused<T: {bound}>(left: T, right: T) -> bool {{ return {expression}; }}"
            );
            let (bodies, diagnostics) = check(&program(&source, &[]));
            let span = site(&source, &expression);
            assert_eq!(diagnostics, [], "{source}");
            assert!(
                first_declaration_body(&bodies)
                    .expression_types
                    .contains(&(span, ResolvedType::Bool)),
                "{source}"
            );
        }
    }
}

#[test]
fn opaque_comparisons_require_the_same_parameter_and_a_builtin_guarantee() {
    for (prefix, parameters, right_type, operator) in [
        ("", "T: Eq", "T", "<"),
        ("", "T: Copy", "T", "=="),
        ("", "T", "T", "=="),
        ("trait Eq {}", "T: Eq", "T", "=="),
        ("trait Ord {}", "T: Ord", "T", ">="),
        ("", "T: Eq, U: Eq", "U", "=="),
        ("", "T: Ord", "T", "+"),
    ] {
        let source = format!(
            "{prefix} fn unused<{parameters}>(x: T, y: {right_type}) {{ let result = x {operator} y; }}"
        );
        let (_, diagnostics) = check(&program(&source, &[]));
        assert_eq!(
            diagnostics,
            [("x", "T"), ("y", right_type)].map(|(operand, ty)| Diagnostic::new(
                format!("`{operator}` does not accept `{ty}`"),
                site(&source, operand),
            )),
            "{source}"
        );
    }
}

#[test]
fn ordering_guarantees_do_not_change_checked_integer_calls() {
    let check_std = |source: &str| {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("main.cyt", source);
        let (mut loaded, std) = load_for_compilation("main.cyt", &sources).unwrap();
        let checked = crate::checked_operations::attach(&mut loaded, std.unwrap());
        let (bodies, diagnostics) = check_with_operations(&loaded.program, Some(checked));
        (
            loaded.program,
            checked.helper_module.unwrap(),
            bodies,
            diagnostics,
        )
    };

    let source = "import std; fn unused<T: Ord>(x: T) { let n = checked_add(x, x); }";
    let (_, _, _, diagnostics) = check_std(source);
    let args = site(source, "x, x");
    assert_eq!(
        diagnostics,
        [args.start, args.end - 1].map(|start| Diagnostic::new(
            "`checked_add` does not accept `T`",
            Span::new(start, start + 1),
        ))
    );

    for (call, argument, reason) in [
        (
            "checked_add(1i8, 2i16)",
            "2i16",
            "expected `i8`, found `i16`",
        ),
        (
            "checked_neg(1u8)",
            "1u8",
            "`checked_neg` requires a signed integer, found `u8`",
        ),
    ] {
        let source = format!("import std; fn unused<T: Ord>() {{ let n = {call}; }}");
        let (_, _, _, diagnostics) = check_std(&source);
        assert_eq!(
            diagnostics,
            [Diagnostic::new(reason, site(&source, argument))]
        );
    }

    let source = "import std; fn unused<T: Ord>() {
        let sum = checked_add(1i8, 2i8); let neg = checked_neg(1i16);
    }";
    let (program, helper_module, bodies, diagnostics) = check_std(source);
    assert_eq!(diagnostics, []);
    let calls = &first_declaration_body(&bodies).calls;
    for (call, helper) in [
        ("checked_add(1i8, 2i8)", "add_i8"),
        ("checked_neg(1i16)", "neg_i16"),
    ] {
        let span = site(source, call);
        let target = calls.iter().find_map(|(site, target)| match target {
            crate::types::CallTarget::Direct(id) if *site == span => Some(id),
            _ => None,
        });
        let target = &program.functions[target.unwrap().0];
        assert_eq!(target.module, helper_module);
        assert_eq!(target.name.value, helper);
    }
}

#[test]
fn opaque_comparisons_read_owned_operands_in_order_without_consuming_them() {
    let identity = "fn id<T>(x: T) -> T { return x; }";
    let source = format!(
        "{identity}
         fn keep<T: Eq>(value: T) -> T {{ let x = value; let same = x == x; return x; }}
         fn use_right<T: Eq>(x: T) -> bool {{ return x == id::<T>(x); }}"
    );
    let (_, diagnostics) = check(&program(&source, &[]));
    assert_eq!(diagnostics, []);

    for body in [
        "-> bool { return id::<T>(x) == x; }",
        "-> bool { return id::<T>(x) == id::<T>(x); }",
        "-> T { let same = x == id::<T>(x); return x; }",
    ] {
        let source = format!("{identity} fn unused<T: Eq>(x: T) {body}");
        rejects(&source, &[], "x", "use of moved value");
    }
}

#[test]
fn opaque_comparisons_need_copy_to_read_referents_elements_and_fields() {
    for (ty, operand, reason) in [
        (
            "&T",
            "x",
            "cannot move a value through a reference parameter",
        ),
        (
            "&mut T",
            "x",
            "cannot move a value through a reference parameter",
        ),
        ("[T; 1]", "x[0]", "cannot move an element out of an array"),
        ("Box<T>", "x.value", "cannot move a field out of a struct"),
    ] {
        let source = format!(
            "struct Box<T> {{ value: T }}
             fn unused<T: Eq>(x: {ty}, y: T) -> bool {{ return {operand} == y; }}"
        );
        rejects(&source, &[], operand, reason);

        let source = source.replace("T: Eq", "T: Eq + Copy");
        let (_, diagnostics) = check(&program(&source, &[]));
        assert_eq!(diagnostics, [], "{source}");
    }
}

#[test]
fn opaque_comparison_reads_participate_in_borrow_and_defer_checks() {
    let source = "fn observe<T>(x: &T, same: bool) {}
        fn unused<T: Eq>(x: T) -> T { observe::<T>(&x, x == x); return x; }";
    let (_, diagnostics) = check(&program(source, &[]));
    assert_eq!(diagnostics, []);
    rejects(
        "fn id<T>(x: T) -> T { return x; }
         fn observe<T>(x: &T, same: bool) {}
         fn unused<T: Eq>(x: T, y: T) { observe::<T>(&x, id::<T>(x) == y); }",
        &[],
        "&x",
        "reference argument overlaps a move in another argument of the same call",
    );

    let source = "fn note(same: bool) {}
        fn unused<T: Eq>(x: T) { defer note(x == x); let same = x == x; }";
    let (_, diagnostics) = check(&program(source, &[]));
    assert_eq!(diagnostics, []);
    rejects(
        "fn note(same: bool) {}
         fn unused<T: Eq>(x: T) -> T { defer note(x == x); return x; }",
        &[],
        "x",
        "cannot move a value protected by defer",
    );
}

#[test]
fn copy_guarantees_apply_to_values_storage_and_places() {
    for source in [
        "fn unused<T: Copy>(x: T) -> T { let y = x; return x; }",
        "fn unused<T: Copy>(xs: [T; 2]) -> [T; 2] { let ys = xs; return xs; }",
        "struct Box<T> { value: T } enum Wrap<T> { Make(Box<T>) }
         fn unused<T: Copy>(x: Wrap<T>) -> Wrap<T> { let y = x; return x; }",
        "fn unused<T: Copy>(xs: &mut [T; 1], value: T) -> T {
             let old = xs[0]; xs[0] = value; return old;
         }",
        "struct Box<T> { value: T }
         fn unused<T: Copy>(x: &mut Box<T>, value: T) -> T {
             let old = x.value; x.value = value; return old;
         }",
        "fn unused<T: Copy>(slot: &T) -> T { return slot; }",
        "fn unused<T: Copy>(slot: &mut T, value: T) -> T {
             let old = slot; slot = value; return old;
         }",
    ] {
        let (_, diagnostics) = check(&program(source, &[]));
        assert_eq!(diagnostics, [], "{source}");
    }
}

#[test]
fn missing_copy_guarantees_preserve_move_diagnostics() {
    for (source, operation, message) in [
        (
            "fn unused<T>(x: T) -> T { let y = x; return x; }",
            "x",
            "use of moved value",
        ),
        (
            "fn unused<T>(xs: [T; 1]) -> [T; 1] { let ys = xs; return xs; }",
            "xs",
            "use of moved value",
        ),
        (
            "struct Box<T> { value: T } enum Wrap<T> { Make(Box<T>) }
             fn copy<T: Copy>(x: Wrap<T>) -> Wrap<T> { let y = x; return x; }
             fn unused<T>(x: Wrap<T>) -> Wrap<T> { let y = x; return x; }",
            "x",
            "use of moved value",
        ),
        (
            "fn unused<T, U: Copy>(xs: [T; 1]) -> T { return xs[0]; }",
            "xs[0]",
            "cannot move an element out of an array",
        ),
        (
            "fn unused<T>(xs: &mut [T; 1], value: T) { xs[0] = value; }",
            "xs[0]",
            "cannot replace a move array element",
        ),
        (
            "struct Box<T> { value: T } fn unused<T>(x: Box<T>) -> T { return x.value; }",
            "x.value",
            "cannot move a field out of a struct",
        ),
        (
            "struct Box<T> { value: T }
             fn unused<T>(x: &mut Box<T>, value: T) { x.value = value; }",
            "x.value",
            "cannot replace a move field",
        ),
        (
            "fn unused<T>(slot: &T) -> T { return slot; }",
            "slot",
            "cannot move a value through a reference parameter",
        ),
        (
            "fn unused<T>(slot: &mut T) -> T { return slot; }",
            "slot",
            "cannot move a value through a reference parameter",
        ),
        (
            "fn unused<T>(slot: &mut T, value: T) { slot = value; }",
            "slot",
            "cannot replace a move value through a reference parameter",
        ),
        (
            "trait Copy {} fn unused<T: Copy>(x: T) -> T { let y = x; return x; }",
            "x",
            "use of moved value",
        ),
    ] {
        rejects(source, &[], operation, message);
    }
}

#[test]
fn copy_guarantees_preserve_place_mutability_and_array_bounds() {
    for (parameters, body, operation, message) in [
        (
            "xs: [TYPE; 1], value: TYPE",
            "let saved = xs; saved[0] = value;",
            "saved[0]",
            "cannot assign to a field or element of immutable variable `saved`",
        ),
        (
            "slot: &TYPE, value: TYPE",
            "slot = value;",
            "slot",
            "cannot assign to parameter `slot`; parameters are immutable",
        ),
        (
            "xs: &mut [TYPE; 1], value: TYPE",
            "xs[2] = value;",
            "2",
            "array index `2` is out of range for array of length 1",
        ),
    ] {
        let generic = format!("fn unused<T: Copy>({parameters}) {{ {body} }}").replace("TYPE", "T");
        rejects(&generic, &[], operation, message);
        let concrete = format!("fn unused({parameters}) {{ {body} }}").replace("TYPE", "i32");
        rejects(&concrete, &[], operation, message);
    }
}

#[test]
fn copy_guarantees_apply_to_observed_payloads_and_deferred_reads() {
    let observe = "enum Box<T> { Make(T) }
        fn unused<T: Copy>(item: Box<T>) {
            match (&item) { Box::Make(payload) => {} }
        }";
    let (_, diagnostics) = check(&program(observe, &[]));
    assert_eq!(diagnostics, []);
    rejects(
        &observe.replace("T: Copy", "T"),
        &[],
        "payload",
        "cannot bind a move payload in an observed `match`; use `_` to ignore it",
    );

    let defer = "trait Consume { fn take(x: Self); }
        fn unused<T: Copy + Consume>(value: T) -> T {
            defer Consume::<T>::take(value);
            return value;
        }";
    let (_, diagnostics) = check(&program(defer, &[]));
    assert_eq!(diagnostics, []);
    rejects(
        &defer.replace("Copy + ", ""),
        &[],
        "value",
        "cannot move a value protected by defer",
    );
    rejects(
        "#[move] struct Pinned<T> { id: i32, value: T }
         fn record(id: i32) {}
         fn unused<T: Copy>(item: Pinned<T>) -> Pinned<T> {
             defer record(item.id);
             return item;
         }",
        &[],
        "item",
        "cannot move a value protected by defer",
    );
}

#[test]
fn copy_guarantees_preserve_type_formation_and_concreteness_restrictions() {
    for (source, operation, message) in [
        (
            "#[move] struct Pinned<T> { value: T }
             fn unused<T: Copy>(items: [Pinned<T>; 1]) {}",
            "[Pinned<T>; 1]",
            "array element types cannot contain move types",
        ),
        (
            "fn unused<T: Copy>(item: T) { match (item) { _ => {} } }",
            "item",
            "`match` scrutinee must be an enum, a struct, a tuple, an array, an integer, `bool`, `str`, `f32`, or `f64`, found `T`",
        ),
        (
            "fn unused<T: Copy>(items: &[T]) {}",
            "[T]",
            "slice element types cannot depend on type parameters",
        ),
        (
            "fn unused<T: Copy>(item: T) { let f = fn() -> i32 { let saved = item; return 0; }; }",
            "item",
            "captured bindings must be initialized concrete copy values, not references or callable bindings",
        ),
        (
            "fn unused<T: Copy>() { let f = fn(value: T) -> i32 { return 0; }; }",
            "T",
            "function signature types must be concrete copy values",
        ),
        (
            "fn unused<T: Copy>(callback: fn(T) -> i32) {}",
            "T",
            "function signature types cannot depend on type parameters",
        ),
    ] {
        rejects(source, &[], operation, message);
    }
}

#[test]
fn copy_referents_can_be_passed_by_value_to_the_selected_trait() {
    const SCORE: &str = "trait Score { fn score(x: Self) -> i32; }";
    let trait_id = traits::TraitId(0);
    for access in ["&", "&mut "] {
        let method = format!(
            "{SCORE} fn unused<T: Copy + Score>(slot: {access}T) -> i32 {{ return slot.score(); }}"
        );
        let (bodies, diagnostics) = check(&program(&method, &[]));
        assert_eq!(diagnostics, [], "{method}");
        let resolution = bodies.method_call_resolutions()[&site(&method, "slot.score()")];
        assert!(resolution.arguments_valid);
        assert!(matches!(
            resolution.selection,
            typing::MethodSelection::BoundTrait {
                trait_id: selected,
                declaration: FunctionId(0),
                index: 0,
                ..
            } if selected == trait_id
        ));

        let path = method.replace("slot.score()", "Score::<T>::score(slot)");
        let (bodies, diagnostics) = check(&program(&path, &[]));
        assert_eq!(diagnostics, [], "{path}");
        assert_eq!(
            bodies.deferred_trait_call_targets()[&site(&path, "Score::<T>::score(slot)")],
            trait_id
        );

        for source in [&method, &path] {
            rejects(
                &source.replace("Copy + ", ""),
                &[],
                "slot",
                "cannot move a value through a reference parameter",
            );
        }
        rejects(
            &method.replace(" + Score", ""),
            &[],
            "score",
            "`T` has no method `score`",
        );
        rejects(
            &path.replace(" + Score", ""),
            &[],
            "T",
            "type parameter `T` is missing trait bound `Score`",
        );
    }
}

#[test]
fn builtin_impls_are_rejected_at_the_names() {
    let source = include_str!("../../../../tests/builtin_bounds/compat/explicit_impls.cyt");
    let (_, diagnostics) = check(&program(source, &[]));
    assert_eq!(
        diagnostics,
        ["Copy", "Eq", "Ord"].map(|name| Diagnostic::new(
            format!("cannot explicitly implement built-in bound `{name}`"),
            site(source, name),
        ))
    );
}

#[test]
fn declared_traits_keep_their_impls_and_paths() {
    let source = include_str!("../../../../tests/builtin_bounds/compat/same_named_traits.cyt");
    let (bodies, diagnostics) = check(&program(source, &[]));
    assert_eq!(diagnostics, []);
    assert!(bodies.method_call_resolutions()[&site(source, "a.copy()")].arguments_valid);
    assert!(
        bodies
            .generic_call_targets()
            .contains_key(&site(source, "total::<i32>(12, 13, 17)"))
    );

    let source = include_str!("../../../../tests/builtin_bounds/compat/qualified/main.cyt");
    let support = include_str!("../../../../tests/builtin_bounds/compat/qualified/support.cyt");
    let (_, diagnostics) = check(&program(source, &[("support.cyt", support)]));
    assert_eq!(diagnostics, []);
}

#[test]
fn builtins_do_not_shadow_enum_constructors() {
    let source = "enum Copy<T> { Make(T) }
        fn main() -> i32 { return match (Copy::<i32>::Make(42)) { Copy::Make(value) => value }; }";
    let (bodies, diagnostics) = check(&program(source, &[]));
    assert_eq!(diagnostics, []);
    let constructor = bodies
        .constructors
        .constructor_at(site(source, "Copy::<i32>::Make(42)"))
        .unwrap();
    assert_eq!(constructor.enum_id, EnumId(0));
    assert_eq!(constructor.variant_id.0, 0);
}

#[test]
fn normal_single_source_entry_resolves_and_checks_builtin_bound_names() {
    let source = include_str!("../../../../tests/builtin_bounds/compat/explicit_impls.cyt");
    for profile in [
        crate::TargetProfile::Hosted,
        crate::TargetProfile::Freestanding,
    ] {
        let compile = |source| {
            crate::compile_with_profile(
                crate::CompileInput {
                    source_name: "main.cyt",
                    source,
                },
                profile,
            )
        };
        assert!(compile("fn f<T: Eq>() {}").is_ok());
        assert_eq!(
            compile(source).unwrap_err().diagnostics,
            ["Copy", "Eq", "Ord"].map(|name| crate::diagnostic::Diagnostic::new(
                format!("cannot explicitly implement built-in bound `{name}`"),
                site(source, name),
            )),
        );
    }
}
