use super::*;
use crate::modules::{InMemoryModuleSource, resolve_with_test_string};
use crate::types::{BodyId, BodyOwner, FunctionId};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[test]
fn owned_string_foreach_plans_reject_missing_duplicate_and_inconsistent_facts() {
    let source =
        "import string; fn f(s: &string.String) { for c in s { for nested in s {} } } fn main() {}";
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
        let validate = |table: &EvaluationTable, model: &super::super::SemanticModel| {
            table.validate_blocks(&[(id, &function.body)], model, &facts)
        };
        validate(&model.evaluation, model);
        assert_eq!(model.evaluation.foreach.len(), 2);
        for damage in 0..10 {
            let mut table = model.evaluation.clone();
            match damage {
                0 => table.foreach.clear(),
                1 => table.foreach.push(table.foreach[0].clone()),
                2 => table.foreach[0].1.binding.ty = ResolvedType::Bool,
                3 => table.foreach[0].0 = Span::new(0, 1),
                4 => table.requests.clear(),
                5 => table.requests.push(table.requests[0].clone()),
                6 => table.requests[0].ty = ResolvedType::Bool,
                7 => table.requests[0].kind = EvaluationTempKind::PlacePointer,
                8 => {
                    let ForEachSourcePlan::Text { snapshot, index } =
                        &mut table.foreach[0].1.source
                    else {
                        unreachable!()
                    };
                    *index = *snapshot;
                }
                9 => table.foreach[0].1.binding.operand = Span::new(0, 1),
                _ => unreachable!(),
            }
            assert!(
                catch_unwind(AssertUnwindSafe(|| validate(&table, model))).is_err(),
                "{profile:?} damage {damage}"
            );
        }
        for damage in 0..3 {
            let mut wrong = model.clone();
            match damage {
                0 => wrong.foreach_sources.clear(),
                1 => wrong.foreach_sources.push(wrong.foreach_sources[0].clone()),
                2 => wrong.foreach_sources[0].1 = ResolvedType::Bool,
                _ => unreachable!(),
            }
            assert!(
                catch_unwind(AssertUnwindSafe(|| validate(&model.evaluation, &wrong))).is_err(),
                "{profile:?} source damage {damage}"
            );
        }
        let original = program.body_mut(None).body_analyses.clone();
        let at = source.find("in s").unwrap() + 3;
        let base = Span::new(at, at + 1);
        for damage in 0..4 {
            program.body_mut(None).body_analyses = original.clone();
            let facts = program.body_mut(None).body_analyses.get_mut(id);
            match damage {
                0 => facts.expression_types.retain(|(site, _)| *site != base),
                1 => facts
                    .expression_types
                    .iter_mut()
                    .filter(|(site, _)| *site == base)
                    .for_each(|(_, ty)| *ty = ResolvedType::Bool),
                2 => facts.expression_types.push((base, ResolvedType::Bool)),
                3 => {
                    let wrong = std::mem::take(&mut facts.expression_types);
                    let other = BodyId::Function(BodyOwner::Concrete(FunctionId(owner.0 + 1)));
                    program
                        .body_mut(None)
                        .body_analyses
                        .get_mut(other)
                        .expression_types
                        .extend(wrong);
                }
                _ => unreachable!(),
            }
            assert!(
                catch_unwind(AssertUnwindSafe(|| program.check_string_plans())).is_err(),
                "{profile:?} body damage {damage}"
            );
        }
    }
}

#[test]
fn owned_string_foreach_keeps_concrete_generic_and_literal_body_identity() {
    let source = r#"import string; import alloc; import std;
        fn generic<T>(s: &string.String,tag: T) {
            for c in s {}
            let closure=fn() -> Unit {
                let mut a=alloc.fixed(1);
                match (string.create(&mut a,0)) { std.Result::Ok(s) => { for c in s {} string.free(&mut a,s); }, std.Result::Err(_) => {}, };
                alloc.finish(a);
            };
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
        program.check_string_plans();
        let bodies: Vec<_> = program
            .body_mut(None)
            .concrete_bodies()
            .map(|(body, _)| body)
            .collect();
        let mut counts = [0, 0];
        for body in bodies {
            let model = program.body_semantics(body).unwrap();
            if model.foreach_sources().is_empty() {
                continue;
            }
            counts[usize::from(matches!(body, BodyId::Literal { .. }))] += 1;
            assert_eq!(model.evaluation.foreach.len(), 1);
            assert!(matches!(
                model.evaluation.foreach[0].1.source,
                ForEachSourcePlan::Text { .. }
            ));
        }
        assert_eq!(counts, [2, 2]);
    }
}
