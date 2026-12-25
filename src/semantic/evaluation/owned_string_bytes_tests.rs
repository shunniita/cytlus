use super::*;
use crate::modules::{InMemoryModuleSource, resolve_with_test_string};
use crate::types::{BodyId, BodyOwner, FunctionId};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[test]
fn owned_string_bytes_evaluation_rejects_missing_duplicate_and_inconsistent_ranges() {
    let source = "import string; fn show(v: &[u8]) {} fn f(s: &string.String, start: i8, end: u64) { show(&s.bytes[start..end]); } fn main() {}";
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
        let mut program = crate::validated::analyze_loaded(&mut loaded, std).unwrap();
        let id = BodyId::Function(BodyOwner::Concrete(owner));
        let facts = program.body_mut(None).body_analyses.clone();
        let model = program.body_semantics(id).unwrap();
        let crate::validated::FunctionDeclaration::Defined(function) = program.function(owner)
        else {
            unreachable!()
        };
        let validate =
            |table: &EvaluationTable| table.validate_blocks(&[(id, &function.body)], model, &facts);
        validate(&model.evaluation);
        for damage in 0..7 {
            let mut table = model.evaluation.clone();
            let plans = &mut table
                .entries
                .iter_mut()
                .find(|(_, plans)| {
                    plans
                        .iter()
                        .any(|p| matches!(p, EvaluationPlan::Subslice(_)))
                })
                .unwrap()
                .1;
            let index = plans
                .iter()
                .position(|p| matches!(p, EvaluationPlan::Subslice(_)))
                .unwrap();
            if damage == 0 {
                plans.remove(index);
            } else if damage == 1 {
                plans.push(plans[index].clone());
            } else if damage == 6 {
                table
                    .requests
                    .retain(|request| request.key.role != TempRole::SubsliceEnd);
            } else {
                let EvaluationPlan::Subslice(plan) = &mut plans[index] else {
                    unreachable!()
                };
                match damage {
                    2 => plan.base.ty = ResolvedType::Bool,
                    3 => plan.base.kind = EvaluationTempKind::ReadOnlyPlacePointer,
                    4 => plan.start.ty = ResolvedType::Bool,
                    5 => plan.end.operand = Span::new(0, 1),
                    _ => unreachable!(),
                }
            }
            assert!(
                catch_unwind(AssertUnwindSafe(|| validate(&table))).is_err(),
                "{profile:?} damage {damage}"
            );
        }
    }
}
