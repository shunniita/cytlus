use super::*;
use crate::modules::{InMemoryModuleSource, load_program};
use crate::types::VariantId;

mod declarations;

const ARITHMETIC: [BuiltinBound; 6] = [
    BuiltinBound::Add,
    BuiltinBound::Sub,
    BuiltinBound::Mul,
    BuiltinBound::Div,
    BuiltinBound::Rem,
    BuiltinBound::Neg,
];

fn parse(source: &str, support: &str) -> Program {
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    files.add_file("Div.cyt", support);
    load_program("main.cyt", &files).unwrap().program
}

fn resolve_declarations(program: &Program) -> (ResolvedGlobals, Vec<Diagnostic>) {
    let mut diagnostics = Vec::new();
    let raw = collect_globals(program, &mut diagnostics);
    let (globals, _) = resolve_globals(program, &raw, &mut Default::default(), &mut diagnostics);
    (globals, diagnostics)
}

fn span_of(source: &str, text: &str) -> Span {
    let start = source.find(text).unwrap();
    Span::new(start, start + text.len())
}

#[test]
fn arithmetic_bound_resolution_preserves_order_and_only_traits_shadow() {
    let program = parse(
        "import Div;
         struct Add {}
         fn Sub() {}
         const Mul: i32 = 1;
         trait Rem {}
         impl Rem for Add {}
         fn single<T: Add>() {}
         fn mixed<T: Neg + Copy + Add + Sub + Mul + Div + Rem + Div.Div>() {}",
        "pub trait Div {}",
    );
    let (globals, diagnostics) = resolve_declarations(&program);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let function = |name| {
        FunctionId(
            program
                .functions
                .iter()
                .position(|f| f.name.value == name)
                .unwrap(),
        )
    };
    let rem = globals.traits.named(ModuleId(0), "Rem").unwrap();
    let imported = globals.resolve_import(ModuleId(0), "Div").unwrap();
    let div = globals.traits.named(imported, "Div").unwrap();
    assert_eq!(
        globals.bounds_of(function("single"), 0).unwrap(),
        [Bound::Builtin(BuiltinBound::Add)]
    );
    assert_eq!(
        globals.bounds_of(function("mixed"), 0).unwrap(),
        [
            Bound::Builtin(BuiltinBound::Neg),
            Bound::Builtin(BuiltinBound::Copy),
            Bound::Builtin(BuiltinBound::Add),
            Bound::Builtin(BuiltinBound::Sub),
            Bound::Builtin(BuiltinBound::Mul),
            Bound::Builtin(BuiltinBound::Div),
            Bound::Trait(rem),
            Bound::Trait(div),
        ]
    );
    assert!(
        globals
            .traits
            .lookup(rem, &ResolvedType::Struct(StructId(0)))
            .is_some()
    );
}

#[test]
fn qualified_arithmetic_names_use_trait_visibility_and_never_fall_back() {
    let program = parse(
        "import Div; fn hidden<T: Div.Neg>() {} fn missing<T: Div.Add>() {}",
        "trait Neg {}",
    );
    let (_, diagnostics) = resolve_declarations(&program);
    for ((diagnostic, function), message) in diagnostics.iter().zip(&program.functions).zip([
        "trait `Neg` is not public in module `Div`",
        "undefined trait `Add`",
    ]) {
        assert_eq!(diagnostic.message, message);
        assert_eq!(diagnostic.span, function.bounds[0][0].span);
    }
    assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
}

#[test]
fn arithmetic_bound_duplicates_and_explicit_impls_point_to_the_name() {
    for bound in ARITHMETIC {
        let name = bound.name();
        let source = format!(
            "struct Value {{}} impl {name} for Value {{}} fn duplicate<T: {name} + {name}>() {{}}"
        );
        let program = parse(&source, "");
        let (globals, diagnostics) = resolve_declarations(&program);
        let bounds = &program.functions[0].bounds[0];
        let header = program.impls[0].trait_ref.as_ref().unwrap();
        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            format!("cannot explicitly implement built-in bound `{name}`")
        );
        assert_eq!(diagnostics[0].span, header.name.token.span);
        assert_eq!(
            diagnostics[1].message,
            format!("duplicate built-in bound `{name}`")
        );
        assert_eq!(diagnostics[1].span, bounds[1].name.token.span);
        assert_eq!(
            globals.bounds_of(FunctionId(0), 0).unwrap(),
            [Bound::Builtin(bound)]
        );
    }
}

#[test]
fn arithmetic_bounds_preserve_expression_candidates() {
    let source = "
        trait Add { fn sum(value: Self) -> i32; }
        struct Point {}
        impl Point { fn Div() -> i32 { return 42; } }
        enum Rem<T> { Neg(T) }

        fn calls<T: Add + Copy, U: Mul>(value: T) -> i32 {
            let item = Rem::<i32>::Neg(1);
            let from_trait = Add::<T>::sum(value);
            let from_method = value.sum();
            let from_type = Point::Div();
            return match (item) { Rem::Neg(n) => n + from_trait + from_method + from_type };
        }";
    let program = parse(source, "");
    let legacy_program = parse(&source.replace("U: Mul", "U: Ord"), "");
    let (legacy, diagnostics, _) = generic_types::check_function_bodies(&legacy_program, None);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let (enabled, diagnostics, _) = generic_types::check_function_bodies(&program, None);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");

    let trait_site = span_of(source, "Add::<T>::sum(value)");
    let method_site = span_of(source, "value.sum()");
    let type_site = span_of(source, "Point::Div()");
    let constructor_site = span_of(source, "Rem::<i32>::Neg(1)");
    let expected_type_function = FunctionId(
        program
            .functions
            .iter()
            .position(|f| f.name.value == "Div")
            .unwrap(),
    );
    let selected = enabled.deferred_trait_call_targets();
    assert_eq!(selected, legacy.deferred_trait_call_targets());
    assert_eq!(selected[&trait_site], TraitId(0));
    let methods = enabled.method_call_resolutions();
    assert_eq!(methods, legacy.method_call_resolutions());
    assert!(methods[&method_site].arguments_valid);
    assert!(matches!(
        methods[&method_site].selection,
        typing::MethodSelection::BoundTrait {
            trait_id: TraitId(0),
            ..
        }
    ));
    assert_eq!(enabled.direct_call_targets(), legacy.direct_call_targets());
    assert_eq!(
        enabled.direct_call_targets()[&type_site],
        expected_type_function
    );
    let constructor = enabled
        .constructors
        .constructor_at(constructor_site)
        .unwrap();
    assert_eq!(
        Some(constructor),
        legacy.constructors.constructor_at(constructor_site)
    );
    assert_eq!(constructor.variant_id, VariantId(0));
}

#[test]
fn arithmetic_bounds_supply_no_candidate_and_do_not_bypass_visibility() {
    let source = "import Div;
        fn missing<T: Mul>(value: T) {
            value.mul();
            Mul::<i32>::mul(1);
            Div.Point::Neg();
        }";
    let program = parse(source, "pub struct Point {} impl Point { fn Neg() {} }");
    let (enabled, diagnostics, _) = generic_types::check_function_bodies(&program, None);
    assert_eq!(diagnostics.len(), 3, "{diagnostics:?}");
    for (diagnostic, (message, text)) in diagnostics.iter().zip([
        ("`T` has no method `mul`", "mul"),
        ("undefined type name `Mul`", "Mul::<i32>"),
        ("function `Neg` is not public in module `Div`", "Neg"),
    ]) {
        assert_eq!(diagnostic.message, message);
        assert_eq!(diagnostic.span, span_of(source, text));
    }
    assert!(enabled.direct_call_targets().is_empty());
    assert!(enabled.deferred_trait_call_targets().is_empty());
    assert!(
        enabled
            .constructors
            .constructor_at(span_of(source, "Mul::<i32>::mul(1)"))
            .is_none()
    );
}

#[test]
fn valid_concrete_type_arguments_match_the_arithmetic_acceptance_table() {
    let signed = [true; 6];
    let unsigned = [true, true, true, true, true, false];
    let float = [true, true, true, true, false, true];
    let non_numeric = [false; 6];
    for (written, expected) in [
        ("i8", signed),
        ("i16", signed),
        ("i32", signed),
        ("i64", signed),
        ("u8", unsigned),
        ("u16", unsigned),
        ("u32", unsigned),
        ("u64", unsigned),
        ("f32", float),
        ("f64", float),
        ("bool", non_numeric),
        ("str", non_numeric),
        ("Record", non_numeric),
        ("Choice", non_numeric),
        ("[i32; 2]", non_numeric),
    ] {
        let call = format!("admissible::<{written}>(value)");
        let source = format!(
            "struct Record {{}} enum Choice {{ Item }} fn admissible<T>(item: T) {{}}
             fn check(value: {written}) {{ {call}; }}"
        );
        let program = parse(&source, "");
        let validated = crate::validated::validate_program(&program)
            .unwrap_or_else(|diagnostics| panic!("{written}: {diagnostics:?}"));
        let target = validated.call_function_at(span_of(&source, &call)).unwrap();
        assert!(validated.is_instance(target), "{written}");
        let ty = &validated.function_signature(target).params[0].ty;
        let model = validated.body(None);
        let mut kinds = moves::MoveKinds::of(&program, &model.structs, &model.enums);
        kinds.refresh_validity(&program, &model.structs, &model.enums, &[]);
        assert!(kinds.type_is_valid(ty), "{written}: {ty:?}");
        assert_eq!(
            ARITHMETIC.map(|bound| bound.accepts_concrete(ty, &kinds)),
            expected,
            "{written}"
        );
    }
}

#[test]
fn arithmetic_bounds_reject_a_tuple_resolved_in_a_value_declaration() {
    let source = "fn values() { let pair: (i32, bool) = (1, true); }";
    let program = parse(source, "");
    let validated = crate::validated::validate_program(&program).unwrap();
    let ty = validated.resolved_type_at(span_of(source, "pair"));
    assert_eq!(
        ty,
        &ResolvedType::Tuple(vec![primitive_type("i32").unwrap(), ResolvedType::Bool])
    );
    let kinds = moves::MoveKinds::of(&program, &[], &[]);
    assert!(kinds.type_is_valid(ty));
    assert_eq!(
        ARITHMETIC.map(|bound| bound.accepts_concrete(ty, &kinds)),
        [false; 6]
    );
}

#[test]
fn arithmetic_forwarding_requires_the_same_resolved_bound() {
    let program = parse(
        "import Div;
         fn forwarding<T: Add + Sub + Mul + Div + Rem + Neg + Copy + Ord + Div.Add>() {}",
        "pub trait Add {}",
    );
    let (globals, diagnostics) = resolve_declarations(&program);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let bounds = globals.bounds_of(FunctionId(0), 0).unwrap();
    let [add, sub, mul, div, rem, neg, copy, ord, user_add] = bounds else {
        panic!("unexpected bounds: {bounds:?}");
    };
    assert!(matches!(user_add, Bound::Trait(_)));
    let arithmetic = [*add, *sub, *mul, *div, *rem, *neg];
    assert_eq!(arithmetic, ARITHMETIC.map(Bound::Builtin));
    for required in arithmetic {
        for offered in arithmetic {
            assert_eq!(
                required.is_guaranteed_by(&[offered]),
                required == offered,
                "{required:?} from {offered:?}"
            );
        }
        assert!(
            !required.is_guaranteed_by(&[*copy, *user_add]),
            "{required:?}"
        );
        assert!(!copy.is_guaranteed_by(&[required]), "{required:?}");
    }
    assert!(!user_add.is_guaranteed_by(&arithmetic));
    let eq = Bound::Builtin(BuiltinBound::Eq);
    assert!(eq.is_guaranteed_by(&[*ord]));
    assert!(!ord.is_guaranteed_by(&[eq]));
}
