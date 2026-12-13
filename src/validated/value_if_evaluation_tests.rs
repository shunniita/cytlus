use super::*;
use crate::types::{BodyId, BodyOwner, EvaluationTempKind, PropagationAction, TempRole};

fn analyze(source: &str, check: impl FnOnce(&ValidatedProgram<'_>)) {
    let mut modules = crate::modules::InMemoryModuleSource::new();
    modules.add_file("main.cyt", source);
    let (mut loaded, standard) =
        crate::modules::load_for_compilation("main.cyt", &modules).unwrap();
    let checked = standard.map(|standard| crate::checked_operations::attach(&mut loaded, standard));
    let validated = analyze_program(&loaded.program, checked, None).unwrap();
    check(&validated);
}

fn body(validated: &ValidatedProgram<'_>, name: &str) -> BodyId {
    BodyId::Function(BodyOwner::Concrete(
        validated
            .defined_functions()
            .find(|(_, definition)| definition.name.value == name)
            .unwrap()
            .0,
    ))
}

fn site(source: &str, text: &str) -> Span {
    let start = source.find(text).unwrap();
    Span::new(start, start + text.len())
}

#[test]
fn value_if_binding_keeps_initializer_outside_shadow_and_capture_inside() {
    let source = "fn main()->i32 { let n=4; return if true { let n=n in let f=fn()->i32{return n;} in f() } else { 0 }; }";
    analyze(source, |validated| {
        let parent = body(validated, "main");
        let binding_site = site(source, "let n=n in let f=fn()->i32{return n;} in f()");
        let plan = validated
            .propagation_evaluation_at(parent, binding_site)
            .unwrap();
        let PropagationAction::LetIn {
            binding,
            initializer,
            storage,
            body: binding_body,
        } = &plan.action
        else {
            panic!("binding plan")
        };
        let declaration = site(source, "n=n").start;
        assert_eq!(binding.declaration, Span::new(declaration, declaration + 1));
        assert_eq!(binding.body, parent);
        assert_eq!(*initializer, Span::new(declaration + 2, declaration + 3));
        assert_eq!(storage.key.role, TempRole::BindingInitializer);
        assert_eq!(storage.kind, EvaluationTempKind::Value);
        let facts = validated.body_analysis(parent).unwrap();
        let creation_site = site(source, "fn()->i32{return n;}");
        let creation = validated
            .closure_creation_at(parent, creation_site)
            .unwrap();
        assert_eq!(creation.captures.len(), 1);
        assert_eq!(creation.captures[0].from, *binding);
        assert!(binding_body.start < creation_site.start && creation_site.end < binding_body.end);
        assert_eq!(facts.children[0], (creation_site, creation.child));
        let names = crate::cnames::CNames::build(validated);
        let BodyOwner::Concrete(owner) = parent.owner() else {
            unreachable!()
        };
        let initializer_name = names.try_temp_in(owner, storage.key).unwrap();
        let result_name = names
            .try_temp_in(owner, plan.result.as_ref().unwrap().key)
            .unwrap();
        assert_ne!(initializer_name, result_name);
        assert_ne!(
            initializer_name,
            names.c_name("n", crate::creserved::NamePosition::BlockScope)
        );
        assert_eq!(
            names.c_name("n", crate::creserved::NamePosition::BlockScope),
            "n"
        );
        let closure_binding = validated
            .propagation_evaluation_at(parent, *binding_body)
            .unwrap();
        let PropagationAction::LetIn { storage, .. } = &closure_binding.action else {
            panic!("callable binding")
        };
        assert!(matches!(storage.ty, ResolvedType::Function { .. }));
    });
}

#[test]
fn discarded_unit_value_if_and_binding_do_not_allocate_results() {
    let source = "fn log(n:i32){} fn main(){ (if true { let n=1 in log(n) } else { log(0) }); }";
    analyze(source, |validated| {
        let parent = body(validated, "main");
        let requests = validated.body_evaluation_temp_requests(parent).unwrap();
        for owner in [
            site(source, "if true { let n=1 in log(n) } else { log(0) }"),
            site(source, "let n=1 in log(n)"),
        ] {
            assert!(
                validated
                    .propagation_evaluation_at(parent, owner)
                    .unwrap()
                    .result
                    .is_none()
            );
            assert!(
                !requests
                    .iter()
                    .any(|r| { r.key.owner == owner && r.key.role == TempRole::PropagationResult })
            );
        }
        assert_eq!(
            requests
                .iter()
                .filter(|request| request.key.role == TempRole::BindingInitializer)
                .count(),
            1
        );
        crate::cnames::CNames::build(validated);
    });
}

#[test]
fn discarded_unit_matches_keep_propagation_inputs_without_results() {
    let source = r#"import std;
fn log(n:i32) {}
fn g() -> std.Result<i32,i32> {
    let mut x = 0;
    (match (true) { true => x = std.Result::<i32,i32>::Ok(1)?, false => x = 2 });
    match (x) {
        _ => {
            (match (false) { _ => if true { let n=x in log(n) } else { log(0) } });
            for ((if true { log(1) } else { log(2) }); false; (if true { log(3) } else { log(4) })) {}
        }
    }
    return std.Result::<i32,i32>::Ok(x);
}"#;
    analyze(source, |validated| {
        let owner = body(validated, "g");
        for text in [
            "match (true) { true => x = std.Result::<i32,i32>::Ok(1)?, false => x = 2 }",
            "match (false) { _ => if true { let n=x in log(n) } else { log(0) } }",
            "if true { let n=x in log(n) } else { log(0) }",
            "let n=x in log(n)",
            "if true { log(1) } else { log(2) }",
            "if true { log(3) } else { log(4) }",
        ] {
            let plan = validated
                .propagation_evaluation_at(owner, site(source, text))
                .unwrap();
            assert!(plan.result.is_none(), "{text}");
        }
        let requests = validated.body_evaluation_temp_requests(owner).unwrap();
        assert_eq!(
            requests
                .iter()
                .filter(|r| r.key.role == TempRole::PropagationInput)
                .count(),
            1
        );
        assert!(
            !requests
                .iter()
                .any(|r| r.key.role == TempRole::PropagationResult)
        );
    });
}

#[test]
fn discarded_non_unit_match_and_short_circuit_keep_their_own_results() {
    let source = "fn f() { (match (true) { _ => if true { 1 } else { 2 } }); false && (if true { true } else { false }); }";
    analyze(source, |validated| {
        let owner = body(validated, "f");
        for text in [
            "match (true) { _ => if true { 1 } else { 2 } }",
            "if true { 1 } else { 2 }",
            "false && (if true { true } else { false }",
            "if true { true } else { false }",
        ] {
            let span = site(source, text);
            let plan = validated.propagation_evaluation_at(owner, span).unwrap();
            assert_eq!(plan.result.as_ref().unwrap().key.owner, span, "{text}");
        }
    });
}

#[test]
fn value_if_discarded_values_need_no_result_and_tail_values_share_the_destination() {
    let source = "fn value(n:i32)->i32{return n;} fn main()->i32{(if true {let x=value(1) in value(x)}else{3});for(;(if true {false}else{true});(if true {value(4)}else{5})){break;}return if true {let y=value(6) in if false {y}else{7}}else{8};}";
    analyze(source, |validated| {
        let owner = body(validated, "main");
        for text in [
            "if true {let x=value(1) in value(x)}else{3}",
            "let x=value(1) in value(x)",
            "if true {value(4)}else{5}",
        ] {
            assert!(
                validated
                    .propagation_evaluation_at(owner, site(source, text))
                    .unwrap()
                    .result
                    .is_none(),
                "discarded {text}"
            );
        }
        assert!(
            validated
                .propagation_evaluation_at(owner, site(source, "if true {false}else{true}"))
                .unwrap()
                .result
                .is_some()
        );
        let result = validated
            .propagation_evaluation_at(
                owner,
                site(
                    source,
                    "if true {let y=value(6) in if false {y}else{7}}else{8}",
                ),
            )
            .unwrap()
            .result
            .as_ref()
            .unwrap();
        for text in [
            "let y=value(6) in if false {y}else{7}",
            "if false {y}else{7}",
        ] {
            assert_eq!(
                validated
                    .propagation_evaluation_at(owner, site(source, text))
                    .unwrap()
                    .result
                    .as_ref(),
                Some(result)
            );
        }
        assert_eq!(
            validated
                .body_evaluation_temp_requests(owner)
                .unwrap()
                .iter()
                .filter(|request| request.key.role == TempRole::PropagationResult)
                .count(),
            2
        );
        crate::cnames::CNames::build(validated);
    });
}

#[test]
fn value_if_preserves_preceding_arguments_assignment_places_and_loop_sites() {
    let source = "fn probe()->i32{return 0;} fn sum(a:i32,b:i32)->i32{return a+b;} fn main(){let mut xs:[i32;2]=[1,2];xs[probe()]+=if true {3}else{4};for(;if true {false}else{true};xs[0]=if true {5}else{6}){break;}let b=false&&(if true {true}else{false});sum(probe(),if true {7}else{8});}";
    analyze(source, |validated| {
        let parent = body(validated, "main");
        let assignment = validated
            .propagation_evaluation_at(parent, site(source, "xs[probe()]+=if true {3}else{4}"))
            .unwrap();
        let PropagationAction::Assignment {
            place,
            address,
            old_value,
            value,
        } = &assignment.action
        else {
            panic!("assignment")
        };
        assert_eq!(*place, site(source, "xs[probe()]"));
        assert_eq!(*value, site(source, "if true {3}else{4}"));
        assert_eq!(address.kind, EvaluationTempKind::PlacePointer);
        assert!(old_value.is_some());
        let call = validated
            .propagation_evaluation_at(parent, site(source, "sum(probe(),if true {7}else{8})"))
            .unwrap();
        let PropagationAction::Ordered { operands } = &call.action else {
            panic!("ordered arguments")
        };
        assert!(operands[0].storage.is_some());
        assert_eq!(operands[1].expression, site(source, "if true {7}else{8}"));
        let short = validated
            .propagation_evaluation_at(parent, site(source, "false&&(if true {true}else{false}"))
            .unwrap();
        assert!(matches!(
            short.action,
            PropagationAction::ShortCircuit {
                evaluate_right_when: true,
                ..
            }
        ));
        for text in ["if true {false}else{true}", "xs[0]=if true {5}else{6}"] {
            assert!(
                validated
                    .propagation_evaluation_at(parent, site(source, text))
                    .is_some()
            );
        }
        crate::cnames::CNames::build(validated);
    });
}

#[test]
fn value_if_generic_array_results_and_identical_spans_belong_to_distinct_bodies() {
    let source = "fn choose<T>(x:T)->T{return if true {let y=x in y}else{x};} fn main(){let a=choose::<[i32;2]>([1,2]);let b=choose::<u8>(3u8);}";
    analyze(source, |validated| {
        let names = crate::cnames::CNames::build(validated);
        let mut results = Vec::new();
        for (id, definition) in validated
            .defined_functions()
            .filter(|(_, definition)| definition.name.value == "choose")
        {
            let owner = BodyId::Function(BodyOwner::Concrete(id));
            let plan = validated
                .propagation_evaluation_at(owner, site(source, "if true {let y=x in y}else{x}"))
                .unwrap();
            assert_eq!(plan.body, owner);
            let storage = plan.result.as_ref().unwrap();
            results.push((
                id,
                storage.ty.clone(),
                names.try_temp_in(id, storage.key).unwrap().to_owned(),
            ));
            assert!(!definition.type_parameters.is_empty());
        }
        assert_eq!(results.len(), 2);
        assert_ne!(results[0].0, results[1].0);
        assert_ne!(results[0].1, results[1].1);
        assert_ne!(results[0].2, results[1].2);
        assert!(
            results
                .iter()
                .any(|(_, ty, _)| matches!(ty, ResolvedType::Array { length: 2, .. }))
        );
    });
}

#[test]
fn value_if_sibling_results_keep_distinct_names_until_the_parent_consumes_them() {
    let source = "fn sum(a:i32,b:i32)->i32{return a+b;} fn main()->i32{return sum(if true {let x=1 in x}else{2},if false {let x=3 in x}else{4});}";
    analyze(source, |validated| {
        let owner = body(validated, "main");
        let BodyOwner::Concrete(function) = owner.owner() else {
            unreachable!()
        };
        let names = crate::cnames::CNames::build(validated);
        let results: Vec<_> = [
            "if true {let x=1 in x}else{2}",
            "if false {let x=3 in x}else{4}",
        ]
        .into_iter()
        .map(|text| {
            let plan = validated
                .propagation_evaluation_at(owner, site(source, text))
                .unwrap();
            names
                .try_temp_in(function, plan.result.as_ref().unwrap().key)
                .unwrap()
        })
        .collect();
        assert_ne!(results[0], results[1]);
        let requests = validated.body_evaluation_temp_requests(owner).unwrap();
        for initializer in requests
            .iter()
            .filter(|request| request.key.role == TempRole::BindingInitializer)
        {
            let name = names.try_temp_in(function, initializer.key).unwrap();
            assert!(!results.contains(&name));
        }
    });
}

#[test]
fn value_if_in_literal_owns_its_plan_and_propagation_proof() {
    let source = "import std; fn main()->std.Option<i32>{let f=fn(r:std.Option<i32>)->std.Option<i32>{return std.Option::<i32>::Some(if true {let n=r? in n}else{0});};return f(std.Option::<i32>::None());}";
    analyze(source, |validated| {
        let parent = body(validated, "main");
        let literal = validated.body_analysis(parent).unwrap().children[0].1;
        let value_if_site = site(source, "if true {let n=r? in n}else{0}");
        assert!(
            validated
                .propagation_evaluation_at(parent, value_if_site)
                .is_none()
        );
        let plan = validated
            .propagation_evaluation_at(literal, value_if_site)
            .unwrap();
        assert_eq!(plan.body, literal);
        assert_eq!(
            validated.body_analysis(literal).unwrap().propagations.len(),
            1
        );
        assert!(
            validated
                .propagation_at(literal, site(source, "r?"))
                .is_some()
        );
        assert!(
            validated
                .propagation_at(parent, site(source, "r?"))
                .is_none()
        );
        crate::cnames::CNames::build(validated);
    });
}

#[test]
fn only_consumed_unit_tails_share_the_outer_match_result() {
    let condition = "if true { true } else { false }";
    let initializer = "if true { std.Result::<i32,i32>::Ok(1)? } else { 0 }";
    let binding = format!("let a = {initializer} in u()");
    let branch = format!("if ({condition}) {{ {binding} }} else {{ u() }}");
    let outer = format!("match (true) {{ true => {branch}, false => u() }}");
    for prefix in ["let x = ", ""] {
        let source = format!(
            "import std; fn u() {{}} fn g() -> std.Result<i32,i32> {{
                {prefix}({outer}); return std.Result::<i32,i32>::Ok(1);
            }}"
        );
        analyze(&source, |validated| {
            let owner = body(validated, "g");
            let result = |text| {
                validated
                    .propagation_evaluation_at(owner, site(&source, text))
                    .unwrap()
                    .result
                    .as_ref()
                    .map(|storage| storage.key)
            };
            let shared = result(&outer);
            assert_eq!(
                shared.map(|key| key.owner),
                (!prefix.is_empty()).then(|| site(&source, &outer))
            );
            assert_eq!(result(&branch), shared);
            assert_eq!(result(&binding), shared);
            for text in [condition, initializer] {
                assert_eq!(result(text).unwrap().owner, site(&source, text));
            }
            let requests = validated.body_evaluation_temp_requests(owner).unwrap();
            assert_eq!(
                requests
                    .iter()
                    .filter(|r| r.key.role == TempRole::PropagationResult)
                    .count(),
                2 + usize::from(shared.is_some())
            );
        });
    }
}
