use super::*;
use crate::modules::{InMemoryModuleSource, resolve_with_test_string};
use crate::types::{BodyId, BodyOwner, FunctionId};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[test]
fn owned_string_comparison_sensitivity_is_local_to_typed_model_and_site() {
    let source = r#"import string;
        fn plain(s: str) -> bool { return s == s; }
        fn generic<T>(s: &string.String, tag: T) -> bool {
            let closure = fn(s: str) -> bool { return s == s; };
            return s == s;
        }
        fn call(s: &string.String) { generic::<i32>(&s,0); generic::<bool>(&s,true); }
        fn main() {}"#;
    for profile in [
        crate::TargetProfile::Hosted,
        crate::TargetProfile::Freestanding,
    ] {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("main.cyt", source);
        let (mut loaded, std) = resolve_with_test_string(
            "main.cyt",
            &sources,
            profile,
            include_str!("../../stdlib/string.cyt"),
        )
        .unwrap();
        let mut program = crate::validated::analyze_loaded(&mut loaded, std).unwrap();
        let mut counts = [0, 0];
        let bodies: Vec<_> = program
            .body_mut(None)
            .concrete_bodies()
            .map(|(body, _)| body)
            .collect();
        for body in bodies {
            let model = program.body_semantics(body).unwrap();
            for expression in crate::semantic::body_expressions(program.body_ast(body).1) {
                if !matches!(expression, Expression::Infix { operator, .. } if operator == "==") {
                    continue;
                }
                let owned = model.evaluation_candidates.values.iter().any(|(site,candidate)| {
                    *site == expression.span() && matches!(candidate, ValueCandidate::Comparison { left, right }
                        if model.owned_string_binding().is_some_and(|(_,ty)| [&left.ty,&right.ty].contains(&&ResolvedType::Struct(ty))))
                });
                assert_eq!(intrinsic_sensitive(expression, model), owned);
                if expression.span().end > source.len() {
                    continue;
                }
                counts[usize::from(owned)] += 1;
            }
        }
        assert_eq!(counts, [3, 2]);
    }
}

#[test]
fn owned_string_comparison_result_capture_rejects_corrupt_evaluation_plans() {
    let source = "import string; import alloc; fn sink(b: bool,u: Unit) {} fn f(a: &mut alloc.Fixed,s: string.String) { sink(s == \"x\", string.free(&mut a,s)); } fn main() {}";
    for profile in [
        crate::TargetProfile::Hosted,
        crate::TargetProfile::Freestanding,
    ] {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("main.cyt", source);
        let (mut loaded, std) = resolve_with_test_string(
            "main.cyt",
            &sources,
            profile,
            include_str!("../../stdlib/string.cyt"),
        )
        .unwrap();
        let owner = FunctionId(
            loaded
                .program
                .functions
                .iter()
                .position(|f| f.name.value == "f")
                .unwrap(),
        );
        let id = BodyId::Function(BodyOwner::Concrete(owner));
        let mut program = crate::validated::analyze_loaded(&mut loaded, std).unwrap();
        let facts = program.body_mut(None).body_analyses.clone();
        let model = program.body_semantics(id).unwrap();
        let crate::validated::FunctionDeclaration::Defined(function) = program.function(owner)
        else {
            unreachable!()
        };
        let validate =
            |table: &EvaluationTable| table.validate_blocks(&[(id, &function.body)], model, &facts);
        validate(&model.evaluation);
        let at = source.find("s == \"x\"").unwrap();
        let comparison = Span::new(at, at + 8);
        for damage in 0..5 {
            let mut table = model.evaluation.clone();
            let (site, plans) = table
                .entries
                .iter_mut()
                .find(|(_, plans)| {
                    plans
                        .iter()
                        .any(|p| matches!(p, EvaluationPlan::OrderedValues { .. }))
                })
                .unwrap();
            let index = plans
                .iter()
                .position(|p| matches!(p, EvaluationPlan::OrderedValues { .. }))
                .unwrap();
            let EvaluationPlan::OrderedValues { captures } = &plans[index] else {
                unreachable!()
            };
            assert_eq!(captures.len(), 1);
            let OperandCapture::Value {
                value: ValueCapture { operand, ty, .. },
                ..
            } = &captures[0]
            else {
                panic!("comparison must capture its completed value")
            };
            assert_eq!(*operand, comparison);
            assert_eq!(*ty, ResolvedType::Bool);
            match damage {
                0 => {
                    plans.remove(index);
                }
                1 => plans.push(plans[index].clone()),
                2 | 3 => {
                    let EvaluationPlan::OrderedValues { captures } = &mut plans[index] else {
                        unreachable!()
                    };
                    let OperandCapture::Value {
                        value: ValueCapture { operand, ty, .. },
                        ..
                    } = &mut captures[0]
                    else {
                        unreachable!()
                    };
                    if damage == 2 {
                        *ty = ResolvedType::Str;
                    } else {
                        *operand = Span::new(at, at + 1);
                    }
                }
                4 => *site = Span::new(0, 1),
                _ => unreachable!(),
            }
            assert!(
                catch_unwind(AssertUnwindSafe(|| validate(&table))).is_err(),
                "{profile:?} damage {damage}"
            );
        }
    }
}
