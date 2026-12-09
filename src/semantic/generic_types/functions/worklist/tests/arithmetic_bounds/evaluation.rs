use super::*;
use crate::cnames::CNames;
use crate::codegen::CodeGenerator;
use crate::types::{
    BodyId, BodyOwner, EvaluationPlan, EvaluationTempKind, FloatWidth, IntWidth, OperandCapture,
    TempKey, TempRole,
};
use crate::validated::{ValidatedProgram, validate_program};

mod propagation;

fn validate(program: &Program) -> ValidatedProgram<'_> {
    validate_program(program).unwrap()
}

fn called_body(validated: &ValidatedProgram<'_>, source: &str, call: &str) -> BodyId {
    BodyId::Function(BodyOwner::Concrete(
        validated.call_function_at(site(source, call)).unwrap(),
    ))
}

fn c_body<'a>(output: &'a str, function: &str) -> &'a str {
    let name = format!(" {function}(");
    let definition = output
        .lines()
        .find(|line| line.contains(&name) && line.ends_with(") {"))
        .expect("generated function definition");
    output
        .split_once(definition)
        .unwrap()
        .1
        .split_once("\n}")
        .unwrap()
        .0
}

#[test]
fn instantiated_float_binary_operations_save_left_before_the_right_call() {
    for (operator, bound, helper) in [
        ("+", "Add", "add"),
        ("-", "Sub", "sub"),
        ("*", "Mul", "mul"),
    ] {
        let source = format!(
            "fn rhs<T>(value: T) -> T {{ return value; }}
fn bounded<T: {bound}>(x: T, y: T) -> T {{ return x {operator} rhs::<T>(y); }}
fn concrete(x: f64, y: f64) -> f64 {{ return x {operator} rhs::<f64>(y); }}
fn main() {{ bounded::<f64>(4.0, 2.0); concrete(4.0, 2.0); }}"
        );
        let program = parse(&source);
        let validated = validate(&program);
        let body = called_body(&validated, &source, "bounded::<f64>(4.0, 2.0)");
        let operation = site(&source, &format!("x {operator} rhs::<T>(y)"));
        let model = validated.body_semantics(body).unwrap();
        let [EvaluationPlan::OrderedValues { captures }] = model.evaluation_plans_at(operation)
        else {
            panic!("missing left capture for `{operator}`");
        };
        let [
            OperandCapture::Value {
                value: capture,
                call_operand: None,
            },
        ] = captures.as_slice()
        else {
            panic!("expected one left capture: {captures:?}");
        };
        assert_eq!(
            capture.operand,
            Span::new(operation.start, operation.start + 1)
        );
        assert_eq!(capture.key.role, TempRole::OperandValue);
        assert_eq!(capture.ty, ResolvedType::Float(FloatWidth::F64));

        let output = CodeGenerator::new(&validated).generate();
        let rhs = model
            .call_function_at(site(&source, "rhs::<T>(y)"))
            .unwrap();
        let names = CNames::build(&validated);
        let rhs = format!("{}(y)", names.function_c_name(rhs));
        let helper = format!("cytlus_float_{helper}_f64");
        let returns: Vec<_> = output
            .lines()
            .filter(|line| line.starts_with("    return ") && line.contains(&helper))
            .collect();
        let [ordinary, sequenced] = returns.as_slice() else {
            panic!("expected two arithmetic returns: {output}");
        };
        assert!(
            ordinary.contains(&format!("{helper}(x, {rhs})")),
            "{ordinary}"
        );
        let (save, apply) = sequenced
            .trim()
            .strip_prefix("return ")
            .unwrap()
            .split_once(" = x, ")
            .unwrap();
        let temp = save.trim_start_matches('(');
        assert!(output.contains(&format!("    f64 {temp};")), "{output}");
        assert!(
            apply.starts_with(&format!("{helper}({temp}, {rhs})")),
            "{sequenced}"
        );
        assert_eq!(sequenced.matches(&helper).count(), 1);
        assert_eq!(sequenced.matches(&rhs).count(), 1);
    }
}

#[test]
fn instantiated_division_and_negation_keep_the_concrete_numeric_paths() {
    let source = "fn divide<T: Div>(x: T, y: T) -> T { return x / y; }
fn negate<T: Neg>(value: T) -> T { return -value; }
fn main() { divide::<i32>(4, 2); divide::<f64>(4.0, 2.0); negate::<i32>(1); negate::<f64>(1.0); }";
    let program = parse(source);
    let validated = validate(&program);
    for (call, operation) in [
        ("divide::<i32>(4, 2)", "x / y"),
        ("divide::<f64>(4.0, 2.0)", "x / y"),
        ("negate::<i32>(1)", "-value"),
        ("negate::<f64>(1.0)", "-value"),
    ] {
        let model = validated
            .body_semantics(called_body(&validated, source, call))
            .unwrap();
        assert!(
            model
                .evaluation_plans_at(site(source, operation))
                .is_empty()
        );
    }
    let output = CodeGenerator::new(&validated).generate();
    for helper in ["cytlus_checked_div_i32", "cytlus_float_div_f64"] {
        let line = output
            .lines()
            .find(|line| line.starts_with("    return ") && line.contains(helper))
            .unwrap();
        assert!(line.contains(" = x, "), "{line}");
    }
    assert!(
        output.contains("return cytlus_checked_neg_i32(value);"),
        "{output}"
    );
    assert!(output.contains("return -value;"), "{output}");
}

#[test]
fn instantiated_compound_assignment_keeps_one_typed_address_and_old_value() {
    let source = "fn row() -> i32 { return 0; }
fn column() -> i32 { return 0; }
fn update<T: Add + Copy>(x: T, y: T) {
    let mut values: [[T; 1]; 1] = [[x]];
    values[row()][column()] += y;
    let mut local = x;
    local += y;
}
fn main() { update::<i32>(2, 3); update::<f64>(2.0, 3.0); }";
    let program = parse(source);
    let validated = validate(&program);
    let projected = site(source, "values[row()][column()] += y");
    let local = site(source, "local += y");
    let outer = site(source, "values[row()]");
    let inner = site(source, "values[row()][column()]");

    for (call, ty, old_role) in [
        (
            "update::<i32>(2, 3)",
            ResolvedType::Int {
                width: IntWidth::W32,
                signed: true,
            },
            TempRole::Legacy,
        ),
        (
            "update::<f64>(2.0, 3.0)",
            ResolvedType::Float(FloatWidth::F64),
            TempRole::CompoundOldValue,
        ),
    ] {
        let body = called_body(&validated, source, call);
        let model = validated.body_semantics(body).unwrap();
        let requests = validated.body_evaluation_temp_requests(body).unwrap();
        let [
            EvaluationPlan::AssignmentPlace { anchors },
            EvaluationPlan::CompoundAssignment {
                address: Some(address),
                old_value,
            },
        ] = model.evaluation_plans_at(projected)
        else {
            panic!("expected the intermediate anchor, final address and old value");
        };
        assert_eq!(anchors.len(), 1);
        assert_eq!(anchors[0].anchor.access, outer);
        assert_eq!(
            model
                .bounds_sites()
                .iter()
                .filter(|(span, _)| *span == outer || *span == inner)
                .count(),
            2
        );
        let [
            EvaluationPlan::CompoundAssignment {
                address: None,
                old_value: local_old,
            },
        ] = model.evaluation_plans_at(local)
        else {
            panic!("a local needs only an old-value capture");
        };
        for (request, owner, role, kind) in [
            (
                address,
                projected,
                TempRole::CompoundAddress,
                EvaluationTempKind::PlacePointer,
            ),
            (old_value, projected, old_role, EvaluationTempKind::Value),
            (local_old, local, old_role, EvaluationTempKind::Value),
        ] {
            assert_eq!(
                request.key,
                TempKey {
                    owner,
                    role,
                    ordinal: 0
                }
            );
            assert_eq!(request.ty, ty);
            assert_eq!(request.kind, kind);
            assert_eq!(
                requests.iter().filter(|other| **other == request).count(),
                usize::from(role != TempRole::Legacy)
            );
        }
        assert_eq!(
            requests
                .iter()
                .filter(|request| request.key.owner == projected)
                .count(),
            1 + usize::from(old_role != TempRole::Legacy)
        );
    }
}

#[test]
fn projected_float_compounds_check_read_evaluate_and_store_once() {
    for (operator, bound, op) in [
        ("+=", "Add", "add"),
        ("-=", "Sub", "sub"),
        ("*=", "Mul", "mul"),
    ] {
        let source = format!(
            "fn index() -> i32 {{ return 0; }}
fn rhs<T>(value: T) -> T {{ return value; }}
fn update<T: {bound} + Copy>(x: T, y: T) -> T {{
    let mut values: [T; 1] = [x];
    values[index()] {operator} rhs::<T>(y);
    return values[0];
}}
fn main() {{ update::<f32>(4.0f32, 2.0f32); update::<f64>(4.0, 2.0); }}"
        );
        let program = parse(&source);
        let validated = validate(&program);
        let names = CNames::build(&validated);
        let output = CodeGenerator::new(&validated).generate();
        let operation = site(&source, &format!("values[index()] {operator} rhs::<T>(y)"));
        for (call, ty) in [
            ("update::<f32>(4.0f32, 2.0f32)", "f32"),
            ("update::<f64>(4.0, 2.0)", "f64"),
        ] {
            let id = validated.call_function_at(site(&source, call)).unwrap();
            let model = validated
                .body_semantics(BodyId::Function(BodyOwner::Concrete(id)))
                .unwrap();
            let [
                EvaluationPlan::CompoundAssignment {
                    address: Some(address),
                    old_value,
                },
            ] = model.evaluation_plans_at(operation)
            else {
                panic!("missing compound assignment plan");
            };
            let address = names.try_temp_in(id, address.key).unwrap();
            let old = names.try_temp_in(id, old_value.key).unwrap();
            let rhs = model
                .call_function_at(site(&source, "rhs::<T>(y)"))
                .unwrap();
            let rhs = names.function_c_name(rhs);
            let bounds = names.index_signed().unwrap();
            let body = c_body(&output, names.function_c_name(id));
            assert!(body.contains(&format!("{ty} *{address};")), "{body}");
            assert!(body.contains(&format!("{ty} {old};")), "{body}");
            let check = format!("{bounds}(index(), 1u)");
            let helper = format!("cytlus_float_{op}_{ty}");
            assert!(body.contains(&format!(
                "{address} = &values.cytlus_items[{check}], {old} = (*{address}), (*{address}) = {helper}({old}, {rhs}(y))"
            )), "{body}");
            for once in [
                "index()",
                bounds,
                &format!("{old} ="),
                &format!("{rhs}(y)"),
                &helper,
                &format!("(*{address}) ="),
            ] {
                assert_eq!(body.matches(once).count(), 1, "{once}: {body}");
            }
            assert!(c_body(&output, "main").contains(&format!("{}(", names.function_c_name(id))));
        }
        assert!(!output.contains(")("), "{output}");
        assert!(!output.contains("switch ("), "{output}");
        assert!(!output.contains("static const"), "{output}");
    }
}

#[test]
fn compound_assignment_temporaries_are_typed_per_function_and_literal_instance() {
    let source = "fn index() -> i32 { return 0; }
enum Input<T> { None, Value(T) }
fn update<T: Add + Copy>(x: T, y: T) -> T {
    let callback = fn() -> Unit {
        match (Input::<T>::None()) {
            Input::None() => {},
            Input::Value(a) => {
                let mut inner: [T; 1] = [a];
                inner[index()] += a;
                inner[0];
            }
        }
    };
    callback();
    let mut outer: [T; 1] = [x];
    outer[index()] += y;
    return outer[0];
}
fn main() { update::<i32>(2, 3); update::<f64>(2.0, 3.0); }";
    let program = parse(source);
    let validated = validate(&program);
    let names = CNames::build(&validated);
    let output = CodeGenerator::new(&validated).generate();
    for (call, ty, helper) in [
        ("update::<i32>(2, 3)", "i32", "cytlus_checked_add_i32"),
        ("update::<f64>(2.0, 3.0)", "f64", "cytlus_float_add_f64"),
    ] {
        let id = validated.call_function_at(site(source, call)).unwrap();
        let body = BodyId::Function(BodyOwner::Concrete(id));
        let [(_, literal)] = validated.body_analysis(body).unwrap().children.as_slice() else {
            panic!("expected one literal");
        };
        let literal_names = names.closures.body(*literal);
        for (body, operation, function) in [
            (body, "outer[index()] += y", names.function_c_name(id)),
            (
                *literal,
                "inner[index()] += a",
                literal_names.helper.as_str(),
            ),
        ] {
            let model = validated.body_semantics(body).unwrap();
            let [
                EvaluationPlan::CompoundAssignment {
                    address: Some(address),
                    old_value,
                },
            ] = model.evaluation_plans_at(site(source, operation))
            else {
                panic!("missing compound assignment plan at {operation}");
            };
            let find_name = |key| {
                if body == *literal {
                    literal_names
                        .temp_sites
                        .iter()
                        .find(|(candidate, _)| *candidate == key)
                        .unwrap()
                        .1
                        .as_str()
                } else {
                    names.try_temp_in(id, key).unwrap()
                }
            };
            let address = find_name(address.key);
            let old = find_name(old_value.key);
            let c = c_body(&output, function);
            assert!(c.contains(&format!("{ty} *{address};")), "{c}");
            assert!(c.contains(&format!("{ty} {old};")), "{c}");
            assert!(
                c.contains(&format!(
                    "{old} = (*{address}), (*{address}) = {helper}({old}, "
                )),
                "{c}"
            );
        }
    }
}
