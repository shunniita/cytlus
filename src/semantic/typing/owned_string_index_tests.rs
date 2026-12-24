use super::*;
use crate::TargetProfile;
use crate::modules::{InMemoryModuleSource, resolve_with_test_string};
use crate::validated::analyze_loaded;
use std::panic::{AssertUnwindSafe, catch_unwind};

#[test]
fn owned_string_index_helper_plans_reject_damage_before_generation() {
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        for damage in 0..4 {
            let mut sources = InMemoryModuleSource::new();
            sources.add_file("main.cyt", "import string; fn f(s: &string.String, i: i64) -> u8 { return s[i]; } fn main() {}");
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
            let mut program = analyze_loaded(&mut loaded, std).unwrap();
            program.check_string_plans();
            let indices = &mut program.body_mut(Some(owner)).strings.indices;
            assert_eq!(indices.len(), 1);
            let row = indices[0];
            match damage {
                0 => indices.clear(),
                1 => indices.push(row),
                2 => indices[0].1.signed = !row.1.signed,
                3 => indices[0].0 = Span::new(0, 1),
                _ => unreachable!(),
            }
            assert!(
                catch_unwind(AssertUnwindSafe(|| program.check_string_plans())).is_err(),
                "{profile:?} damage {damage}"
            );
        }
    }
}
