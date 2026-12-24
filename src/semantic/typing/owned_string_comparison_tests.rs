use super::*;
use crate::TargetProfile;
use crate::modules::{InMemoryModuleSource, resolve_with_test_string};
use crate::types::{BodyId, BodyOwner};
use crate::validated::analyze_loaded;
use std::panic::{AssertUnwindSafe, catch_unwind};

#[test]
fn owned_string_comparison_plans_reject_corruption_before_generation() {
    let source = "import string; fn f(s: &string.String, t: &string.String) -> bool { return s < t; } fn main() {}";
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        for damage in 0..23 {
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
            let other = FunctionId(
                loaded
                    .program
                    .functions
                    .iter()
                    .position(|f| f.name.value == "main")
                    .unwrap(),
            );
            let body = BodyId::Function(BodyOwner::Concrete(owner));
            let mut program = analyze_loaded(&mut loaded, std).unwrap();
            program.check_string_plans();
            let facts = program.body_mut(None).body_analyses.get_mut(body);
            let entry = facts.string_comparisons[0];
            let left = Span::new(
                source.find("s < t").unwrap(),
                source.find("s < t").unwrap() + 1,
            );
            let right = Span::new(left.start + 4, left.start + 5);
            match damage {
                0 => facts.string_comparisons.clear(),
                1 => facts.string_comparisons.push(entry),
                2 => facts.string_comparisons[0].0 = Span::new(0, 1),
                3 => facts.string_comparisons[0].1 = StringComparison::Equality,
                4 => facts.expression_types.retain(|(site, _)| *site != left),
                5 => facts
                    .expression_types
                    .iter_mut()
                    .filter(|(site, _)| *site == left)
                    .for_each(|(_, ty)| *ty = ResolvedType::Bool),
                6 => facts.expression_types.push((left, ResolvedType::Bool)),
                7 => facts.expression_types.retain(|(site, _)| *site != right),
                8 => facts
                    .expression_types
                    .iter_mut()
                    .filter(|(site, _)| *site == right)
                    .for_each(|(_, ty)| *ty = ResolvedType::Bool),
                9 => facts.expression_types.push((right, ResolvedType::Bool)),
                10 => facts.expression_types.retain(|(site, _)| *site != entry.0),
                11 => facts
                    .expression_types
                    .iter_mut()
                    .filter(|(site, _)| *site == entry.0)
                    .for_each(|(_, ty)| *ty = ResolvedType::Str),
                12 => program.body_mut(None).string = None,
                13 => {
                    facts.string_comparisons.clear();
                    program
                        .body_mut(None)
                        .body_analyses
                        .get_mut(BodyId::Function(BodyOwner::Concrete(other)))
                        .string_comparisons
                        .push(entry);
                }
                14 => facts.string_comparisons.push((Span::new(0, 1), entry.1)),
                15 => program.body_mut(Some(owner)).strings.comparisons.clear(),
                16 => program
                    .body_mut(Some(owner))
                    .strings
                    .comparisons
                    .push(entry),
                17 => {
                    program.body_mut(Some(owner)).strings.comparisons[0].1 =
                        StringComparison::Equality
                }
                18 => program.body_mut(Some(owner)).strings.comparisons[0].0 = Span::new(0, 1),
                19 | 20 => facts
                    .expression_types
                    .iter_mut()
                    .filter(|(span, _)| *span == if damage == 19 { left } else { right })
                    .for_each(|(_, ty)| *ty = ResolvedType::Str),
                21 => facts
                    .expression_types
                    .iter_mut()
                    .filter(|(span, _)| *span == left || *span == right)
                    .for_each(|(_, ty)| *ty = ResolvedType::Str),
                22 => program
                    .body_mut(Some(owner))
                    .evaluation_candidates
                    .values
                    .retain(|(span, _)| *span != entry.0),
                _ => unreachable!(),
            }
            let panic = catch_unwind(AssertUnwindSafe(|| program.check_string_plans()))
                .expect_err("corrupt comparison must fail before C generation");
            let message = panic
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied())
                .unwrap();
            assert!(
                message.contains("internal error"),
                "{profile:?} damage {damage}: {message}"
            );
        }
    }
}

#[test]
fn owned_string_comparison_plans_keep_generic_and_literal_bodies() {
    let main = r#"import string; import alloc; import std;
    fn generic<T>(s: &string.String, tag: T) {
        s == s;
        let closure = fn() -> Unit {
            let mut a = alloc.fixed(1);
            match (string.create(&mut a,0)) { std.Result::Ok(s) => { s < s; string.free(&mut a,s); }, std.Result::Err(_) => {}, };
            alloc.finish(a);
        };
    }
    fn call(s: &string.String) { generic::<i32>(&s,0); generic::<bool>(&s,true); }
    fn main() {}"#;
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("main.cyt", main);
        let (mut loaded, std) = resolve_with_test_string(
            "main.cyt",
            &sources,
            profile,
            include_str!("../../stdlib/string.cyt"),
        )
        .unwrap();
        let mut program = analyze_loaded(&mut loaded, std).unwrap();
        program.check_string_plans();
        let counts = program
            .body_mut(None)
            .body_analyses
            .entries()
            .filter(|(id, _)| matches!(id.owner(), BodyOwner::Concrete(_)))
            .fold([0, 0], |mut counts, (id, facts)| {
                counts[usize::from(matches!(id, BodyId::Literal { .. }))] +=
                    facts.string_comparisons.len();
                counts
            });
        assert_eq!(counts, [2, 2]);
    }
}
