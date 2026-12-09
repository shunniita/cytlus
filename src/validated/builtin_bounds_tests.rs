use super::*;
use crate::TargetProfile;
use crate::cnames::CNames;
use crate::codegen::CodeGenerator;
use crate::modules::{InMemoryModuleSource, load_for_compilation};
use crate::reachability::KeepSet;
use crate::types::{BodyAnalysis, BodyId, BodyOwner, CallTarget, OperandCapture};

fn validate(source: &str, inspect: impl FnOnce(&ValidatedProgram<'_>)) {
    let mut modules = InMemoryModuleSource::new();
    modules.add_file("main.cyt", source);
    let (mut loaded, standard) = load_for_compilation("main.cyt", &modules).unwrap();
    crate::trait_paths::rewrite(&mut loaded.program);
    let checked = standard.map(|standard| crate::checked_operations::attach(&mut loaded, standard));
    let validated = analyze_program(&loaded.program, checked, None).unwrap();
    inspect(&validated);
}

fn site(source: &str, text: &str) -> Span {
    let start = source.find(text).unwrap();
    Span::new(start, start + text.len())
}

fn generate(validated: &ValidatedProgram<'_>, keep: KeepSet) -> (CNames, String) {
    let names =
        CNames::build_with_entry_plan(validated, &crate::entry_point::EntryPointPlan::None, &keep);
    let c = CodeGenerator::with_profile(validated, TargetProfile::Hosted)
        .with_keep_set(keep)
        .generate();
    (names, c)
}

fn instance<'a>(validated: &'a ValidatedProgram<'_>, name: &str) -> (FunctionId, &'a BodyAnalysis) {
    let id = validated
        .defined_functions()
        .find(|(id, definition)| validated.is_instance(*id) && definition.name.value == name)
        .unwrap()
        .0;
    let facts = validated
        .body_analysis(BodyId::Function(BodyOwner::Concrete(id)))
        .unwrap();
    (id, facts)
}

fn direct_call(body: &BodyAnalysis, span: Span) -> FunctionId {
    let (_, CallTarget::Direct(id)) = body.calls.iter().find(|(call, _)| *call == span).unwrap()
    else {
        panic!("expected a direct call at {span:?}");
    };
    *id
}

#[test]
fn concrete_comparisons_use_typed_ordered_values_and_existing_c_operations() {
    for (ty, value, bound, operator) in [
        ("i32", "1", "Ord", "<"),
        ("f32", "1.0", "Ord", ">="),
        ("bool", "true", "Eq", "=="),
        ("str", "\"word\"", "Eq", "!="),
    ] {
        let operands = format!("pass::<T>(left) {operator} pass::<T>(right)");
        let source = format!(
            "fn pass<T>(x: T) -> T {{ return x; }}\n\
             fn compare<T: {bound}>(left: T, right: T) -> bool {{ return {operands}; }}\n\
             fn main() {{ let result = compare::<{ty}>({value}, {value}); }}"
        );
        validate(&source, |validated| {
            let (id, facts) = instance(validated, "compare");
            let model = validated
                .body_semantics(BodyId::Function(BodyOwner::Concrete(id)))
                .unwrap();
            let [EvaluationPlan::OrderedValues { captures }] =
                model.evaluation_plans_at(site(&source, &operands))
            else {
                panic!("missing ordered comparison for {ty}");
            };
            let [OperandCapture::Value { value, .. }] = captures.as_slice() else {
                panic!("expected one capture for the left operand: {captures:?}");
            };
            let left = site(&source, "pass::<T>(left)");
            assert_eq!(value.operand, left);
            assert_eq!(value.ty, validated.function_signature(id).params[0].ty);
            let called = direct_call(facts, left);
            assert_eq!(
                direct_call(facts, site(&source, "pass::<T>(right)")),
                called
            );

            let (names, c) = generate(validated, KeepSet::compute(validated));
            let name = names.function_c_name(called);
            let left_call = format!("{name}(left)");
            let right_call = format!("{name}(right)");
            let left_position = c.find(&left_call).unwrap_or_else(|| panic!("{c}"));
            let right_position = c.find(&right_call).unwrap_or_else(|| panic!("{c}"));
            assert!(left_position < right_position, "{c}");
            assert_eq!(c.matches(&left_call).count(), 1, "{c}");
            assert_eq!(c.matches(&right_call).count(), 1, "{c}");
            if ty == "str" {
                assert!(c.contains("!cytlus_str_eq("), "{c}");
            } else {
                assert!(c.contains(&format!(" {operator} ")), "{c}");
            }
        });
    }
}

#[test]
fn concrete_comparison_checks_left_propagation_before_evaluating_the_right_operand() {
    let source = "import std;
fn left<T>(value: T) -> std.Option<T> { return std.Option::<T>::Some(value); }
fn right<T>(value: T) -> T { return value; }
fn compare<T: Eq>(a: T, b: T) -> std.Option<bool> {
    return std.Option::<bool>::Some(left::<T>(a)? == right::<T>(b));
}
fn main() { let result = compare::<i32>(1, 2); }";
    validate(source, |validated| {
        use crate::types::PropagationAction;

        let (id, facts) = instance(validated, "compare");
        let body = BodyId::Function(BodyOwner::Concrete(id));
        let left = site(source, "left::<T>(a)?");
        let right = site(source, "right::<T>(b)");
        let comparison = site(source, "left::<T>(a)? == right::<T>(b)");
        let plan = validated
            .propagation_evaluation_at(body, comparison)
            .unwrap();
        let PropagationAction::Ordered { operands } = &plan.action else {
            panic!("{plan:?}");
        };
        assert_eq!(
            operands
                .iter()
                .map(|operand| operand.expression)
                .collect::<Vec<_>>(),
            [left, right]
        );
        let input = validated.propagation_evaluation_at(body, left).unwrap();
        assert!(matches!(input.action, PropagationAction::Input { .. }));

        let (names, c) = generate(validated, KeepSet::compute(validated));
        let left_call = format!(
            "{}(a)",
            names.function_c_name(direct_call(facts, site(source, "left::<T>(a)")))
        );
        let right_call = format!("{}(b)", names.function_c_name(direct_call(facts, right)));
        let (_, after_left) = c.split_once(&left_call).unwrap_or_else(|| panic!("{c}"));
        let (before_right, _) = after_left
            .split_once(&right_call)
            .unwrap_or_else(|| panic!("{c}"));
        assert!(
            before_right.contains("if (") && before_right.contains("return "),
            "{c}"
        );
        assert_eq!(c.matches(&left_call).count(), 1, "{c}");
        assert_eq!(c.matches(&right_call).count(), 1, "{c}");
    });
}

#[test]
fn mixed_bounds_keep_the_selected_trait_implementation_for_path_and_method_calls() {
    let source = include_str!("../../tests/builtin_bounds/mixed.cyt");
    validate(source, |validated| {
        let (_, facts) = instance(validated, "combined");
        let mut implementations = validated
            .defined_functions()
            .filter_map(|(id, definition)| {
                let FunctionOwner::Impl(implementation) = definition.owner else {
                    return None;
                };
                Some((
                    id,
                    validated.program().impls[implementation.0]
                        .trait_ref
                        .is_some(),
                ))
            });
        let (inherent, false) = implementations.next().unwrap() else {
            panic!("missing inherent method")
        };
        let (score, true) = implementations.next().unwrap() else {
            panic!("missing trait method")
        };
        for call in [
            "Score::<T>::score(shared)",
            "shared.score()",
            "Score::<T>::score(unique)",
            "unique.score()",
        ] {
            assert_eq!(direct_call(facts, site(source, call)), score);
        }
        let keep = KeepSet::compute(validated);
        assert!(keep.keeps_function(score));
        assert!(!keep.keeps_function(inherent));
        let (names, c) = generate(validated, keep);
        let name = format!("{}(", names.function_c_name(score));
        assert_eq!(
            c.lines()
                .filter(|line| line.starts_with(' '))
                .map(|line| line.matches(&name).count())
                .sum::<usize>(),
            4,
            "{c}"
        );
        let without_reference_reads = c.replace("(*shared)", "").replace("(*unique)", "");
        assert!(
            !without_reference_reads.contains("(*") && !c.contains("cytlus_impl_fn_1("),
            "{c}"
        );
    });
}
