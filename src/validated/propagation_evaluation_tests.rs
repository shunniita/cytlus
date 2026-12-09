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

#[test]
fn chained_propagation_requests_one_typed_input_per_site() {
    analyze(
        "import std; fn f(r:std.Result<std.Result<i32,u8>,u8>)->std.Result<i32,u8> { return std.Result::<i32,u8>::Ok(r??); }",
        |validated| {
            let requests: Vec<_> = validated
                .body_semantics(body(validated, "f"))
                .unwrap()
                .evaluation_temp_requests()
                .iter()
                .filter(|request| request.key.role == TempRole::PropagationInput)
                .collect();
            assert_eq!(
                requests.len(),
                2,
                "each question mark needs its own typed input storage"
            );
            assert!(
                requests
                    .iter()
                    .all(|request| matches!(request.ty, ResolvedType::Enum(_)))
            );
            assert_ne!(requests[0].ty, requests[1].ty);
        },
    );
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
fn preceding_identifier_and_indirect_callee_are_captured_before_propagation() {
    let source = "import std; fn bump(n:&mut i32)->std.Result<i32,u8>{n=9;return std.Result::<i32,u8>::Ok(n);} fn f()->std.Result<i32,u8>{let mut x=3;let (old,newer)=(x,bump(&mut x)?);let run=fn(a:i32,b:i32)->i32{return a+b;};let v=run(old,std.Result::<i32,u8>::Ok(newer)?); return std.Result::<i32,u8>::Ok(v);}";
    analyze(source, |validated| {
        let body = body(validated, "f");
        let tuple = validated
            .propagation_evaluation_at(body, site(source, "(x,bump(&mut x)?)"))
            .unwrap();
        let PropagationAction::Ordered { operands } = &tuple.action else {
            panic!("ordered tuple")
        };
        let x = source.find("x,bump").unwrap();
        assert_eq!(operands[0].expression, Span::new(x, x + 1));
        assert_eq!(
            operands[0].storage.as_ref().unwrap().kind,
            EvaluationTempKind::Value
        );
        assert_eq!(operands[1].expression, site(source, "bump(&mut x)?"));
        assert!(operands[1].storage.is_none());
        let call = validated
            .propagation_evaluation_at(
                body,
                site(source, "run(old,std.Result::<i32,u8>::Ok(newer)?)"),
            )
            .unwrap();
        let PropagationAction::Ordered { operands } = &call.action else {
            panic!("ordered call")
        };
        assert_eq!(operands.len(), 3);
        assert!(matches!(
            operands[0].storage.as_ref().unwrap().ty,
            ResolvedType::Function { .. }
        ));
        assert_eq!(
            operands[1].storage.as_ref().unwrap().kind,
            EvaluationTempKind::Value
        );
        assert!(operands[2].storage.is_none());
        let requests = validated.body_evaluation_temp_requests(body).unwrap();
        for storage in operands
            .iter()
            .filter_map(|operand| operand.storage.as_ref())
        {
            assert_eq!(
                requests
                    .iter()
                    .filter(|request| ***request == *storage)
                    .count(),
                1
            );
        }
        assert!(
            validated
                .evaluation_plan_uses()
                .any(|((owner, span), kind)| owner == body
                    && span == call.site
                    && kind == EvaluationPlanKind::Propagation)
        );
    });
}

#[test]
fn ordered_parents_preserve_values_addresses_descriptors_and_legacy_storage() {
    let source = "import std; struct S {a:i32,b:i32} enum E{Pair(i32,i32)} fn take(a:&i32,b:i32){} fn slice(a:&[i32],b:i32){} fn f(n:i32,r:std.Result<i32,u8>,rows:[[i32;2];2])->std.Result<i32,u8>{let a=n+r?;let b=n<r?;let s=S{b:n,a:r?};let e=E::Pair(n,r?);let arr:[i32;2]=[n,r?];take(&rows[0][0],r?);slice(&rows[0],r?);return std.Result::<i32,u8>::Ok(a);}";
    analyze(source, |validated| {
        let body = body(validated, "f");
        for text in ["n+r?", "n<r?", "S{b:n,a:r?}", "E::Pair(n,r?)", "[n,r?]"] {
            let plan = validated
                .propagation_evaluation_at(body, site(source, text))
                .unwrap();
            let PropagationAction::Ordered { operands } = &plan.action else {
                panic!("ordered {text}")
            };
            assert_eq!(operands.len(), 2);
            assert_eq!(
                operands[0].storage.as_ref().unwrap().kind,
                EvaluationTempKind::Value
            );
        }
        for (text, kind, slice) in [
            (
                "take(&rows[0][0],r?)",
                EvaluationTempKind::ReadOnlyPlacePointer,
                false,
            ),
            ("slice(&rows[0],r?)", EvaluationTempKind::Value, true),
        ] {
            let plan = validated
                .propagation_evaluation_at(body, site(source, text))
                .unwrap();
            let PropagationAction::Ordered { operands } = &plan.action else {
                panic!("call")
            };
            let storage = operands[0].storage.as_ref().unwrap();
            assert_eq!(storage.kind, kind);
            assert_eq!(matches!(storage.ty, ResolvedType::Slice { .. }), slice);
            assert_eq!(
                validated
                    .body_evaluation_temp_requests(body)
                    .unwrap()
                    .iter()
                    .filter(|request| request.key == storage.key)
                    .count(),
                1
            );
        }
        let array = validated
            .propagation_evaluation_at(body, site(source, "[n,r?]"))
            .unwrap();
        assert!(
            array
                .reuses
                .iter()
                .all(|kind| *kind != EvaluationPlanKind::Propagation)
        );
    });
}

#[test]
fn assignment_place_and_old_value_precede_rhs_and_indices_keep_base_kind() {
    let source = "import std; fn f(r:std.Result<i32,u8>,xs:&[i32])->std.Result<i32,u8>{let mut a:[[i32;2];2]=[[1,2],[3,4]];a[0][r?]=r?;a[r?][0]+=r?;a[r?]=[1,r?];let n=xs[r?];return std.Result::<i32,u8>::Ok(n);}";
    analyze(source, |validated| {
        let body = body(validated, "f");
        for (text, compound) in [
            ("a[0][r?]=r?", false),
            ("a[r?][0]+=r?", true),
            ("a[r?]=[1,r?]", false),
        ] {
            let plan = validated
                .propagation_evaluation_at(body, site(source, text))
                .unwrap();
            let PropagationAction::Assignment {
                place,
                address,
                old_value,
                value,
            } = &plan.action
            else {
                panic!("assignment")
            };
            assert!(place.end < value.start);
            assert_eq!(address.kind, EvaluationTempKind::PlacePointer);
            assert_eq!(old_value.is_some(), compound);
            if let Some(old) = old_value {
                assert_eq!(old.kind, EvaluationTempKind::Value);
                assert_eq!(old.ty, address.ty);
                assert_ne!(old.key, address.key);
            }
        }
        let read = validated
            .propagation_evaluation_at(body, site(source, "xs[r?]"))
            .unwrap();
        let PropagationAction::Index { base, .. } = &read.action else {
            panic!("slice index")
        };
        let storage = base.storage.as_ref().unwrap();
        assert_eq!(storage.kind, EvaluationTempKind::Value);
        assert!(matches!(storage.ty, ResolvedType::Slice { .. }));
        let array = validated
            .propagation_evaluation_at(body, site(source, "a[0][r?]"))
            .unwrap();
        let PropagationAction::Index { base, .. } = &array.action else {
            panic!("array index")
        };
        assert_eq!(
            base.storage.as_ref().unwrap().kind,
            EvaluationTempKind::PlacePointer
        );
    });
}

#[test]
fn branches_guards_and_loop_phases_do_not_flatten_conditional_evaluations() {
    let source = "import std; enum E{A,B} fn f(r:std.Result<bool,u8>,n:std.Result<i32,u8>,e:E)->std.Result<i32,u8>{let a=false&&r?;let b=true||r?;if r? {n?;} else {n?;}let v=match(e){E::A() if r?=>n?,_=>0};match(e){E::A() if r?=>{n?;},_=>{}}while r? {continue;}for(let mut i=0;r?;i+=n?){continue;}for i in n?..n? step n? {n?;}return std.Result::<i32,u8>::Ok(v);}";
    analyze(source, |validated| {
        let body = body(validated, "f");
        for (text, when) in [("false&&r?", true), ("true||r?", false)] {
            let plan = validated
                .propagation_evaluation_at(body, site(source, text))
                .unwrap();
            let PropagationAction::ShortCircuit {
                evaluate_right_when,
                right,
                ..
            } = &plan.action
            else {
                panic!("short circuit")
            };
            assert_eq!(*evaluate_right_when, when);
            assert!(validated.propagation_evaluation_at(body, *right).is_some());
            let result = plan.result.as_ref().unwrap();
            assert_eq!(result.ty, ResolvedType::Bool);
            assert!(
                validated
                    .body_evaluation_temp_requests(body)
                    .unwrap()
                    .contains(&result)
            );
        }
        let branch = validated
            .propagation_evaluation_at(body, site(source, "if r? {n?;} else {n?;}"))
            .unwrap();
        assert!(matches!(
            branch.action,
            PropagationAction::Branch {
                alternative: Some(_),
                ..
            }
        ));
        let matched = validated
            .propagation_evaluation_at(body, site(source, "match(e){E::A() if r?=>n?,_=>0}"))
            .unwrap();
        let PropagationAction::Match { arms, .. } = &matched.action else {
            panic!("match")
        };
        assert_eq!(arms.len(), 2);
        assert!(arms[0].guard.is_some());
        assert!(matched.reuses.contains(&EvaluationPlanKind::Match));
        assert!(matched.result.is_some());
        let facts = validated.body_analysis(body).unwrap();
        for (span, _) in &facts.propagations {
            assert!(validated.propagation_evaluation_at(body, *span).is_some());
        }
        assert!(
            validated
                .body_evaluation_temp_requests(body)
                .unwrap()
                .iter()
                .any(|request| request.key.role == TempRole::ForEachStride)
        );
    });
}

#[test]
fn instantiations_and_literal_creation_have_independent_plans_and_storage() {
    let source = "import std; fn convert<T,E>(r:std.Result<T,E>)->std.Result<u8,E>{let n=r?;let child=fn(x:std.Result<i32,u8>)->std.Result<bool,u8>{return std.Result::<bool,u8>::Ok(x?>0);};return std.Result::<u8,E>::Ok(1u8);}fn normal()->std.Result<i32,u8>{let child=fn(x:std.Result<i32,u8>)->std.Result<i32,u8>{return std.Result::<i32,u8>::Ok(x?);};return std.Result::<i32,u8>::Ok(1);}fn main(){convert::<i32,i32>(std.Result::<i32,i32>::Ok(1));convert::<bool,i64>(std.Result::<bool,i64>::Ok(false));}";
    analyze(source, |validated| {
        let mut plans = Vec::new();
        for (id, _) in validated
            .defined_functions()
            .filter(|(_, definition)| definition.name.value == "convert")
        {
            let body = BodyId::Function(BodyOwner::Concrete(id));
            let facts = validated.body_analysis(body).unwrap();
            let (site, _) = facts.propagations[0];
            let plan = validated.propagation_evaluation_at(body, site).unwrap();
            let PropagationAction::Input { storage, proof, .. } = &plan.action else {
                panic!("input")
            };
            assert_eq!(storage.ty, ResolvedType::Enum(proof.input.enum_id));
            plans.push(plan.clone());
            let (creation, child) = facts.children[0];
            assert!(
                validated
                    .propagation_evaluation_at(body, creation)
                    .is_none()
            );
            let child_facts = validated.body_analysis(child).unwrap();
            let child_site = child_facts.propagations[0].0;
            assert!(
                validated
                    .propagation_evaluation_at(body, child_site)
                    .is_none()
            );
            assert!(validated.propagation_evaluation_at(child, site).is_none());
            assert!(
                validated
                    .propagation_evaluation_at(child, child_site)
                    .is_some()
            );
            let child_requests = validated.body_evaluation_temp_requests(child).unwrap();
            assert_eq!(
                child_requests
                    .iter()
                    .filter(|request| request.key.role == TempRole::PropagationInput)
                    .count(),
                1
            );
            assert!(
                child_requests
                    .iter()
                    .all(|request| request.key.owner != site)
            );
        }
        assert_eq!(plans.len(), 2);
        assert_eq!(plans[0].site, plans[1].site);
        assert_ne!(plans[0].body, plans[1].body);
        assert_ne!(plans[0].action, plans[1].action);
        let normal = body(validated, "normal");
        assert!(
            validated
                .body_evaluation_temp_requests(normal)
                .unwrap()
                .is_empty()
        );
    });
}

#[test]
fn mutable_place_path_does_not_make_an_index_operand_mutable() {
    let source = "import std; fn run(buf:&[i32;2],r:std.Result<i32,u8>)->std.Result<i32,u8>{let mut out:[i32;2]=[1,2];out[buf[r?]]=7;return std.Result::<i32,u8>::Ok(out[0]);}";
    analyze(source, |validated| {
        let body = body(validated, "run");
        for (text, kind) in [
            ("buf[r?]", EvaluationTempKind::ReadOnlyPlacePointer),
            ("out[buf[r?]]", EvaluationTempKind::PlacePointer),
        ] {
            let plan = validated
                .propagation_evaluation_at(body, site(source, text))
                .unwrap();
            let PropagationAction::Index { base, .. } = &plan.action else {
                panic!("index")
            };
            assert_eq!(base.storage.as_ref().unwrap().kind, kind);
        }
    });
}

#[test]
fn forwarded_slice_before_propagation_has_typed_descriptor_storage() {
    let source = "import std; fn take(xs:&[i32],n:i32){} fn change(xs:&mut [i32],n:i32){} fn f(xs:&[i32],ys:&mut [i32],r:std.Result<i32,u8>)->std.Result<i32,u8>{take(&xs,r?);take(&ys,r?);change(&mut ys,r?);return std.Result::<i32,u8>::Ok(0);}";
    analyze(source, |validated| {
        let body = body(validated, "f");
        for (call, access) in [
            ("take(&xs,r?)", crate::types::ReferenceAccess::Shared),
            ("take(&ys,r?)", crate::types::ReferenceAccess::Shared),
            ("change(&mut ys,r?)", crate::types::ReferenceAccess::Mutable),
        ] {
            let plan = validated
                .propagation_evaluation_at(body, site(source, call))
                .unwrap();
            let PropagationAction::Ordered { operands } = &plan.action else {
                panic!("call")
            };
            let storage = operands[0].storage.as_ref().unwrap();
            assert_eq!(storage.kind, EvaluationTempKind::Value);
            assert!(
                matches!(storage.ty, ResolvedType::Slice { access: actual, .. } if actual == access)
            );
            assert!(
                validated
                    .body_evaluation_temp_requests(body)
                    .unwrap()
                    .contains(&storage)
            );
        }
    });
}

#[test]
fn pending_numeric_children_and_literal_arguments_keep_concrete_types() {
    let source = "import std; fn apply(f:fn()->i32,n:i32)->i32{return f()+n;} fn f(r:std.Result<i32,u8>,real:std.Result<f32,u8>)->std.Result<i32,u8>{let n=(1&2)+r?;let x=((1.0/2.0)*3.0)+real?;let y=wrapping_add(1,r?);let z=apply(fn()->i32{return 1;},r?);return std.Result::<i32,u8>::Ok(n+y+z);}";
    analyze(source, |validated| {
        let body = body(validated, "f");
        for text in [
            "1&2)+r?",
            "1.0/2.0)*3.0)+real?",
            "wrapping_add(1,r?)",
            "apply(fn()->i32{return 1;},r?)",
        ] {
            let plan = validated
                .propagation_evaluation_at(body, site(source, text))
                .unwrap();
            let PropagationAction::Ordered { operands } = &plan.action else {
                panic!("ordered")
            };
            assert!(operands[0].storage.is_some());
        }
    });
}
