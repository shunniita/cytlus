use super::analyze_with_builtin_bounds as analyze;
use super::*;

mod evaluation;

const AGGREGATED: &str = "fn leaf<A: Add + Neg, B: Sub, C: Mul + Div, D: Add>() {}
fn outer<T, U>() { leaf::<T, U, bool, [T; 1]>(); }
fn main() {}";
const AGGREGATED_CALL: &str = "leaf::<T, U, bool, [T; 1]>()";

fn declaration_failures(source: &str) -> [SemanticDiagnostic; 3] {
    let call = site(source, AGGREGATED_CALL);
    let type_args = call.start + "leaf::<".len();
    [
        SemanticDiagnostic::new("`bool` does not satisfy built-in bound `Mul`", call),
        SemanticDiagnostic::new(
            "type parameter `T` is missing built-in bound `Add`",
            Span::new(type_args, type_args + 1),
        ),
        SemanticDiagnostic::new(
            "type parameter `U` is missing built-in bound `Sub`",
            Span::new(type_args + 3, type_args + 4),
        ),
    ]
}

#[test]
fn declaration_checks_forwarded_and_closed_arguments_in_unused_bodies() {
    let (declared, instances) = analyze(AGGREGATED);
    assert_eq!(declared, declaration_failures(AGGREGATED));
    assert_eq!(instances.diagnostics, []);
    assert!(instances.instance_declarations.is_empty());
}

#[test]
fn declaration_reports_the_first_valid_closed_argument_in_bound_order() {
    for first in ["bool", "[i64; 1152921504606846976]"] {
        let call = format!("leaf::<{first}, bool>()");
        let source =
            format!("fn leaf<A: Neg + Add, B: Mul + Div>() {{}}\nfn unused<T>() {{ {call}; }}");
        let (declared, _) = analyze(&source);
        let bound = if first == "bool" { "Neg" } else { "Mul" };
        let mut expected = vec![SemanticDiagnostic::new(
            format!("`bool` does not satisfy built-in bound `{bound}`"),
            site(&source, &call),
        )];
        if first != "bool" {
            expected.push(object_size_diagnostic(site(&source, first)));
        }
        assert_eq!(declared, expected, "{source}");
    }
}

#[test]
fn declaration_reports_only_formation_for_an_ineligible_tuple() {
    let source = "fn leaf<T: Add>() {}\nfn unused<T>() { leaf::<(i32, bool)>(); }";
    let (declared, _) = analyze(source);
    assert_eq!(
        declared,
        [SemanticDiagnostic::new(
            "tuple types are only supported in ordinary value declarations",
            site(source, "(i32, bool)"),
        )]
    );
}

#[test]
fn declaration_preserves_user_trait_only_diagnostic_selection() {
    let source = "trait Score {}\nfn leaf<A: Score, B: Score>() {}
fn unused<T>() { leaf::<T, bool>(); }";
    let (declared, _) = analyze(source);
    assert_eq!(
        declared,
        [SemanticDiagnostic::new(
            "`bool` does not implement `Score`",
            site(source, "leaf::<T, bool>()"),
        )]
    );
}

const NESTED: &str = "fn take<V: Add>(x: i32) -> i32 { return x; }
fn make<U: Mul>() -> i32 { return 0; }
fn g<T>() -> i32 {
    return take::<T>(make::<bool>());
}
fn main() -> i32 { return 0; }";

fn nested_failures(source: &str) -> [SemanticDiagnostic; 2] {
    [
        SemanticDiagnostic::new(
            "type parameter `T` is missing built-in bound `Add`",
            Span::new(
                source.find("take::<T>").unwrap() + 7,
                source.find("take::<T>").unwrap() + 8,
            ),
        ),
        SemanticDiagnostic::new(
            "`bool` does not satisfy built-in bound `Mul`",
            site(source, "make::<bool>()"),
        ),
    ]
}

#[test]
fn rejected_call_checks_nested_arguments_without_registering_a_call_plan() {
    let source = NESTED;
    let (declared, instances) = analyze(source);
    assert_eq!(declared, nested_failures(source));
    assert_eq!(instances.diagnostics, []);
    assert!(instances.instance_declarations.is_empty());

    let program = parse(source);
    let (bodies, _, _) = check_function_bodies(&program, None);
    let outer = site(source, "take::<T>(make::<bool>())");
    assert!(!bodies.direct_call_targets().contains_key(&outer));
    assert!(
        !bodies
            .evaluation_candidates
            .values
            .iter()
            .any(|(span, _)| *span == outer)
    );
}

#[test]
fn rejected_call_recovers_through_wrappers_and_literal_scopes() {
    let source = "fn take<V: Add>(a: [i32; 1], b: &i32, c: fn() -> i32) {}
fn make<U: Mul>() -> i32 { return 0; }
fn g<T>(x: i32) {
    take::<T>([1 + make::<bool>()], &x, fn() -> i32 { return make::<str>(); });
}
fn main() {}";
    let (declared, instances) = analyze(source);
    let mut expected = nested_failures(source).to_vec();
    expected.push(SemanticDiagnostic::new(
        "`str` does not satisfy built-in bound `Mul`",
        site(source, "make::<str>()"),
    ));
    assert_eq!(declared, expected);
    assert_eq!(instances.diagnostics, []);
    assert!(instances.instance_declarations.is_empty());
}

#[test]
fn rejected_legacy_call_preserves_its_early_return() {
    let source = NESTED
        .replace("V: Add", "V: Copy")
        .replace("U: Mul", "U: Ord");
    let (declared, instances) = analyze(&source);
    let mut expected = nested_failures(&source)[0].clone();
    expected.diagnostic.message = "type parameter `T` is missing built-in bound `Copy`".into();
    assert_eq!(declared, [expected]);
    assert_eq!(instances.diagnostics, []);
}

#[test]
fn wrong_type_argument_count_still_checks_independent_calls() {
    let source = "fn take<V: Add>(a: [i32; 1]) {}
fn make<U: Mul>() -> i32 { return 0; }
fn main() { take::<i32, i32>([make::<bool>()]); }";
    let (declared, instances) = analyze(source);
    assert_eq!(
        declared,
        [
            SemanticDiagnostic::new(
                "expected 1 type argument(s), found 2",
                site(source, "<i32, i32>"),
            ),
            SemanticDiagnostic::new(
                "`bool` does not satisfy built-in bound `Mul`",
                site(source, "make::<bool>()"),
            ),
        ]
    );
    assert_eq!(instances.diagnostics, []);
    assert!(instances.instance_declarations.is_empty());
}

#[test]
fn substitution_checks_the_deferred_argument_of_a_rejected_call() {
    let source = AGGREGATED.replace("fn main() {}", "fn main() { outer::<i32, i32>(); }");
    let (declared, instances) = analyze(&source);
    assert_eq!(declared, declaration_failures(&source));
    let call = site(&source, AGGREGATED_CALL);
    assert_eq!(
        instances.diagnostics,
        [SemanticDiagnostic::new(
            "`[i32; 1]` does not satisfy built-in bound `Add` (in outer::<i32, i32>, requested at main.cyt:3:13)",
            call,
        )]
    );
    assert_eq!(instances.instance_declarations, [FunctionId(1)]);
    let uses = &instances.inputs.as_ref().unwrap().globals.source_types;
    let outer = uses.calls[&site(&source, "outer::<i32, i32>()")]
        .instance
        .unwrap();
    let rejected = &uses.instance_calls[&outer][&call];
    assert!(rejected.declaration_rejected && rejected.bound_failed);
    assert!(rejected.instance.is_none());
}

#[test]
fn substitution_preserves_the_two_declaration_diagnostics_without_repeating_them() {
    let source = NESTED.replace(
        "fn main() -> i32 { return 0; }",
        "fn main() -> i32 { return g::<i32>(); }",
    );
    let (declared, instances) = analyze(&source);
    assert_eq!(declared, nested_failures(&source));
    assert_eq!(instances.diagnostics, []);
    assert_eq!(instances.instance_declarations, [FunctionId(2)]);
}

#[test]
fn substitution_checks_a_deferred_nested_call_in_the_rejected_call_argument() {
    let source = "fn take<V: Add>(f: fn() -> i32) {}
fn make<U: Mul>() -> i32 { return 0; }
fn g<T>() { take::<T>(fn() -> i32 { return make::<[T; 1]>(); }); }
fn main() { g::<i32>(); }";
    let (declared, instances) = analyze(source);
    let call = site(source, "take::<T>");
    assert_eq!(
        declared,
        [SemanticDiagnostic::new(
            "type parameter `T` is missing built-in bound `Add`",
            Span::new(call.end - 2, call.end - 1),
        )]
    );
    let nested = site(source, "make::<[T; 1]>()");
    assert_eq!(
        instances.diagnostics,
        [SemanticDiagnostic::new(
            "`[i32; 1]` does not satisfy built-in bound `Mul` (in g::<i32>, requested at main.cyt:4:13)",
            nested,
        )]
    );
    assert_eq!(instances.instance_declarations, [FunctionId(2)]);
    let uses = &instances.inputs.as_ref().unwrap().globals.source_types;
    let g = uses.calls[&site(source, "g::<i32>()")].instance.unwrap();
    let rejected = &uses.instance_calls[&g][&nested];
    assert!(rejected.bound_failed && rejected.instance.is_none());
}

#[test]
fn substitution_uses_callers_copy_before_checking_a_user_trait_bound() {
    let source = "#[move] struct Owned {}
trait Score {}
fn leaf<U: Score>() {}
fn outer<T, V: Copy>() { leaf::<[T; 1]>(); }
fn main() { outer::<Owned, i32>(); }";
    let (declared, instances) = analyze(source);
    assert_eq!(declared, []);
    assert_eq!(
        instances.diagnostics,
        [SemanticDiagnostic::new(
            "array element types cannot contain move types (in outer::<Owned, i32>, requested at main.cyt:5:13)",
            site(source, "[T; 1]"),
        )]
    );
    assert_eq!(instances.instance_declarations, [FunctionId(1)]);
}

#[test]
fn arithmetic_bound_calls_use_existing_generic_reentry_rules() {
    let source = "fn recur<T: Add>() { recur::<T>(); }\nfn main() { recur::<i32>(); }";
    let (declared, instances) = analyze(source);
    assert_eq!(declared, []);
    assert_eq!(instances.diagnostics, []);
    assert_eq!(instances.instance_declarations, [FunctionId(0)]);
    let uses = &instances.inputs.as_ref().unwrap().globals.source_types;
    let id = uses.calls[&site(source, "recur::<i32>()")]
        .instance
        .unwrap();
    assert_eq!(
        uses.instance_calls[&id][&site(source, "recur::<T>()")].instance,
        Some(id)
    );

    let source = source.replace("recur::<T>()", "recur::<f64>()");
    let (declared, instances) = analyze(&source);
    assert_eq!(declared, []);
    assert_eq!(
        instances.diagnostics,
        [SemanticDiagnostic::new(
            "generic function re-entry with different type arguments: recur::<i32> (requested at main.cyt:2:13) --[main.cyt:1:22] -> recur::<f64>",
            site(&source, "recur::<f64>()"),
        )]
    );
    assert_eq!(instances.instance_declarations, [FunctionId(0)]);
}

#[test]
fn validated_instances_retype_the_declaration_arithmetic_in_each_body() {
    use crate::types::{
        BodyId, BodyOwner, BoundArithmetic, CheckedOp, FloatOp, FloatWidth, IntWidth,
    };

    let source = "enum Input<T> { None, Value(T) }
fn sum<T: Add + Copy>(x: T, y: T) -> T {
    let callback = fn() -> Unit {
        match (Input::<T>::None()) {
            Input::None() => {},
            Input::Value(z) => { let doubled = z + z; }
        }
    };
    callback();
    return x + y;
}
fn existing<T>(ignored: T) -> i32 { let x = 1; return x + x; }
fn ordinary(x: i32) -> i32 { return x + x; }
fn main() -> i32 {
    sum::<i32>(1, 2);
    sum::<f64>(1.0, 2.0);
    return existing::<bool>(true) + ordinary(3);
}";
    let mut program = parse(source);
    crate::trait_paths::rewrite(&mut program);
    let validated = crate::validated::validate_program(&program).unwrap();
    let outer_operation = site(source, "x + y");
    let literal_operation = site(source, "z + z");
    let declared = BodyId::Function(BodyOwner::Declaration(FunctionId(0)));
    let declared_body = validated.body_analysis(declared).unwrap();
    let [(literal_site, literal)] = declared_body.children.as_slice() else {
        panic!("expected one literal in the declaration");
    };
    assert_eq!(
        declared_body.bound_arithmetic,
        HashMap::from([(outer_operation, BoundArithmetic::Binary(CheckedOp::Add))])
    );
    let declared_literal = validated.body_analysis(*literal).unwrap();
    assert_eq!(declared_literal.parent, Some(declared));
    assert_eq!(
        declared_literal.bound_arithmetic,
        HashMap::from([(literal_operation, BoundArithmetic::Binary(CheckedOp::Add))])
    );

    for (call, expected_type) in [
        (
            "sum::<i32>(1, 2)",
            ResolvedType::Int {
                width: IntWidth::W32,
                signed: true,
            },
        ),
        ("sum::<f64>(1.0, 2.0)", ResolvedType::Float(FloatWidth::F64)),
    ] {
        let instance = validated.call_function_at(site(source, call)).unwrap();
        let body = BodyId::Function(BodyOwner::Concrete(instance));
        let literal = validated.literal_body_at(body, *literal_site).unwrap();
        assert_eq!(validated.body_analysis(literal).unwrap().parent, Some(body));
        for (id, operation, declaration) in [
            (body, outer_operation, declared_body),
            (literal, literal_operation, declared_literal),
        ] {
            let facts = validated.body_analysis(id).unwrap();
            assert_eq!(facts.bound_arithmetic, declaration.bound_arithmetic);
            assert!(
                facts
                    .expression_types
                    .contains(&(operation, expected_type.clone()))
            );
            let model = validated.body_semantics(id).unwrap();
            if expected_type.is_integer() {
                let plan = model.arithmetic_plan_at(operation).unwrap();
                assert_eq!(plan.op, CheckedOp::Add);
                assert_eq!(plan.ty, expected_type);
                assert_eq!(model.float_plan_at(operation), None);
            } else {
                let plan = model.float_plan_at(operation).unwrap();
                assert_eq!(plan.op, FloatOp::Add);
                assert_eq!(plan.width, FloatWidth::F64);
                assert_eq!(model.arithmetic_plan_at(operation), None);
            }
        }
    }

    for call in ["ordinary(3)", "existing::<bool>(true)"] {
        let target = validated.call_function_at(site(source, call)).unwrap();
        let body = BodyId::Function(BodyOwner::Concrete(target));
        assert!(
            validated
                .body_analysis(body)
                .unwrap()
                .bound_arithmetic
                .is_empty()
        );
    }
}
