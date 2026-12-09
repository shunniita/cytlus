use super::*;
use crate::modules::{InMemoryModuleSource, load_for_compilation};

#[test]
fn propagation_sites_generate_complete_c_through_validated_bodies() {
    let source = include_str!("../../tests/postfix_propagation/task5_1/main.cyt");
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    let (mut loaded, standard) = load_for_compilation("main.cyt", &sources).unwrap();
    let checked = standard.map(|standard| crate::checked_operations::attach(&mut loaded, standard));
    let validated = crate::validated::analyze_program(&loaded.program, checked, None).unwrap();
    let output = std::path::Path::new("target/task5-1/generated");
    std::fs::create_dir_all(output).unwrap();
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let c = CodeGenerator::with_profile(&validated, profile).generate();
        let selected = CodeGenerator::with_profile(&validated, profile)
            .with_keep_set(KeepSet::compute(&validated))
            .generate();
        assert_eq!(c, selected);
        std::fs::write(output.join(format!("{profile:?}.c")), c).unwrap();
    }
}

#[test]
fn propagation_sequential_parents_generate_complete_c_through_validated_bodies() {
    let source = include_str!("../../tests/postfix_propagation/task5_2/main.cyt");
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    let (mut loaded, standard) = load_for_compilation("main.cyt", &sources).unwrap();
    let checked = standard.map(|standard| crate::checked_operations::attach(&mut loaded, standard));
    let validated = crate::validated::analyze_program(&loaded.program, checked, None).unwrap();
    let output = std::path::Path::new("target/task5-2/generated");
    std::fs::create_dir_all(output).unwrap();
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let c = CodeGenerator::with_profile(&validated, profile).generate();
        let selected = CodeGenerator::with_profile(&validated, profile)
            .with_keep_set(KeepSet::compute(&validated))
            .generate();
        assert_eq!(c, selected);
        std::fs::write(output.join(format!("{profile:?}.c")), c).unwrap();
    }
}

#[test]
fn propagation_conditional_parents_generate_complete_c_through_validated_bodies() {
    let source = include_str!("../../tests/postfix_propagation/task5_3/main.cyt");
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    let (mut loaded, standard) = load_for_compilation("main.cyt", &sources).unwrap();
    let checked = standard.map(|standard| crate::checked_operations::attach(&mut loaded, standard));
    let validated = crate::validated::analyze_program(&loaded.program, checked, None).unwrap();
    let output = std::path::Path::new("target/task5-3/generated");
    std::fs::create_dir_all(output).unwrap();
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let c = CodeGenerator::with_profile(&validated, profile).generate();
        let selected = CodeGenerator::with_profile(&validated, profile)
            .with_keep_set(KeepSet::compute(&validated))
            .generate();
        assert_eq!(c, selected);
        std::fs::write(output.join(format!("{profile:?}.c")), c).unwrap();
    }
}

#[test]
fn deep_numeric_propagation_preserves_early_return_and_cleanup() {
    for (ty, zero, expected, operator) in [
        ("f32", "0.0", "42.0", "+"),
        ("i32", "0", "42", "+"),
        ("i32", "0", "42", "|"),
    ] {
        let opens = format!("{zero} {operator} (").repeat(4096);
        let closes = ")".repeat(4096);
        let source = format!(
            "extern \"C\" fn c_mark(value: i32);
             extern \"C\" fn c_observed() -> i32;
             fn relay(x: std.Option<{ty}>) -> std.Option<{ty}> {{
                 defer {{ c_mark(1); }}
                 let sum: {ty} = {opens}x?{closes};
                 c_mark(2);
                 return std.Option::<{ty}>::Some(sum);
             }}
             fn main() -> i32 {{
                 let okay = match (relay(std.Option::<{ty}>::Some({expected}))) {{
                     std.Option::Some(value) => value == {expected},
                     std.Option::None() => false
                 }};
                 let failed = match (relay(std.Option::<{ty}>::None())) {{
                     std.Option::Some(_) => false,
                     std.Option::None() => true
                 }};
                 if okay && failed && c_observed() == 211 {{ return 42; }}
                 return 1;
             }}"
        );
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let mut c = crate::compile_with_profile(
                crate::CompileInput {
                    source_name: "main.cyt",
                    source: &source,
                },
                profile,
            )
            .unwrap();
            c.push_str(
                "
static int32_t observed;
void c_mark(int32_t number) { observed = 10 * observed + number; }
int32_t c_observed(void) { return observed; }
",
            );
            crate::test_c_runner::run_c(&c, 42);
        }
    }
}

#[test]
fn deep_short_circuit_propagation_preserves_both_guards_and_cleanup() {
    let opens = "true && (false || (".repeat(2047);
    let closes = ")".repeat(4096);
    let source = format!(
        "extern \"C\" fn c_mark(value: i32);
         extern \"C\" fn c_observed() -> i32;
         fn relay(x: std.Option<bool>, and_gate: bool, or_gate: bool) -> std.Option<bool> {{
             defer {{ c_mark(1); }}
             let y: bool = and_gate && (or_gate || ({opens}x?{closes};
             c_mark(2);
             return std.Option::<bool>::Some(y);
         }}
         fn main() -> i32 {{
             let continued = match (relay(std.Option::<bool>::Some(true), true, false)) {{
                 std.Option::Some(value) => value,
                 std.Option::None() => false
             }};
             let propagated = match (relay(std.Option::<bool>::None(), true, false)) {{
                 std.Option::Some(_) => false,
                 std.Option::None() => true
             }};
             let skipped_and = match (relay(std.Option::<bool>::None(), false, false)) {{
                 std.Option::Some(value) => !value,
                 std.Option::None() => false
             }};
             let skipped_or = match (relay(std.Option::<bool>::None(), true, true)) {{
                 std.Option::Some(value) => value,
                 std.Option::None() => false
             }};
             if continued && propagated && skipped_and && skipped_or && c_observed() == 2112121 {{
                 return 42;
             }}
             return 1;
         }}"
    );
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let mut c = crate::compile_with_profile(
            crate::CompileInput {
                source_name: "main.cyt",
                source: &source,
            },
            profile,
        )
        .unwrap();
        c.push_str(
            "
static int32_t observed;
void c_mark(int32_t number) { observed = 10 * observed + number; }
int32_t c_observed(void) { return observed; }
",
        );
        crate::test_c_runner::run_c(&c, 42);
    }
}
