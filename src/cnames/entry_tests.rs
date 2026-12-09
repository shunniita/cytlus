use super::*;
use crate::TargetProfile;
use crate::entry_point::plan_entry_point;
use crate::modules::{InMemoryModuleSource, load_program};
use crate::reachability::KeepSet;
use crate::validated::validate_program;

fn with_entry_names(
    root: &str,
    child: Option<&str>,
    profile: TargetProfile,
    check: impl FnOnce(&ValidatedProgram<'_>, &CNames, &CNames),
) {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", root);
    if let Some(child) = child {
        sources.add_file("child.cyt", child);
    }
    let loaded = load_program("root.cyt", &sources).unwrap();
    let validated = validate_program(&loaded.program).unwrap();
    let keep = KeepSet::compute(&validated);
    let plan = plan_entry_point(&validated, profile, &keep, &|span| format!("{span:?}")).unwrap();
    let legacy = CNames::build(&validated);
    let planned = CNames::build_with_entry_plan(&validated, &plan, &keep);
    check(&validated, &legacy, &planned);
}

#[test]
fn hosted_body_and_result_names_avoid_existing_source_names() {
    with_entry_names(
        "fn cytlus_entry_body() -> i32 { return 1; } fn main() -> i32 { let cytlus_entry_result = cytlus_entry_body(); return cytlus_entry_result; }",
        None,
        TargetProfile::Hosted,
        |_, legacy, planned| {
            assert_eq!(planned.function_c_name(FunctionId(0)), "cytlus_entry_body");
            assert_eq!(
                planned.function_c_name(FunctionId(1)),
                "cytlus_entry_body_0"
            );
            assert_eq!(planned.entry_result_name(), Some("cytlus_entry_result_0"));
            assert_eq!(legacy.function_c_name(FunctionId(1)), "main");
            assert_eq!(legacy.entry_result_name(), None);
            assert_eq!(
                planned.c_name("cytlus_entry_result", NamePosition::BlockScope),
                "cytlus_entry_result"
            );
        },
    );
}

#[test]
fn i32_entry_renames_internal_limits_names_in_both_module_paths() {
    let declarations = "pub struct CHAR_BIT { LONG_WIDTH: i32 } pub fn MB_LEN_MAX(CHAR_WIDTH: i32) -> i32 { let SHRT_WIDTH = CHAR_WIDTH; let p = CHAR_BIT { LONG_WIDTH: SHRT_WIDTH }; return p.LONG_WIDTH; }";
    for modules in [false, true] {
        let root = if modules {
            "import child; fn main() -> i32 { return child.MB_LEN_MAX(3); }".to_string()
        } else {
            format!("{declarations} fn main() -> i32 {{ return MB_LEN_MAX(3); }}")
        };
        with_entry_names(
            &root,
            modules.then_some(declarations),
            TargetProfile::Hosted,
            |validated, legacy, planned| {
                let function = validated
                    .defined_functions()
                    .find(|(_, f)| f.name.value == "MB_LEN_MAX")
                    .unwrap()
                    .0;
                assert_eq!(legacy.function_c_name(function), "cytlus_MB_LEN_MAX");
                assert_eq!(planned.function_c_name(function), "cytlus_MB_LEN_MAX");
                let (main_id, main) = validated
                    .defined_functions()
                    .find(|(_, f)| f.name.value == "main")
                    .unwrap();
                let Statement::Return {
                    return_value: Some(call),
                    ..
                } = &main.body.statements[0]
                else {
                    panic!("main returns the function call");
                };
                let called = validated
                    .body(Some(main_id))
                    .call_function_at(call.span())
                    .unwrap();
                assert_eq!(called, function);
                assert_eq!(planned.function_c_name(called), "cytlus_MB_LEN_MAX");
                assert_eq!(planned.struct_c_name(StructId(0)), "cytlus_CHAR_BIT");
                for name in ["CHAR_WIDTH", "SHRT_WIDTH"] {
                    assert_eq!(
                        planned.c_name(name, NamePosition::BlockScope),
                        format!("cytlus_{name}")
                    );
                    assert_eq!(
                        legacy.c_name(name, NamePosition::BlockScope),
                        format!("cytlus_{name}")
                    );
                }
                assert_eq!(
                    planned.c_name("LONG_WIDTH", NamePosition::Member),
                    "cytlus_LONG_WIDTH"
                );
                assert_eq!(
                    legacy.c_name("LONG_WIDTH", NamePosition::Member),
                    "cytlus_LONG_WIDTH"
                );
            },
        );
    }
}

#[test]
fn limits_names_are_renamed_without_an_i32_entry() {
    let declarations = "struct CHAR_BIT { LONG_WIDTH: i32 } fn MB_LEN_MAX(CHAR_WIDTH: i32) -> i32 { let SHRT_WIDTH = CHAR_WIDTH; return SHRT_WIDTH; }";
    for (tail, profile) in [
        ("fn main() {}", TargetProfile::Hosted),
        ("", TargetProfile::Hosted),
        (
            "fn main() -> i32 { return 0; }",
            TargetProfile::Freestanding,
        ),
    ] {
        with_entry_names(
            &format!("{declarations} {tail}"),
            None,
            profile,
            |_, legacy, planned| {
                assert_eq!(planned.function_c_name(FunctionId(0)), "cytlus_MB_LEN_MAX");
                assert_eq!(planned.struct_c_name(StructId(0)), "cytlus_CHAR_BIT");
                assert_eq!(
                    planned.c_name("CHAR_WIDTH", NamePosition::BlockScope),
                    "cytlus_CHAR_WIDTH"
                );
                assert_eq!(
                    planned.c_name("SHRT_WIDTH", NamePosition::BlockScope),
                    "cytlus_SHRT_WIDTH"
                );
                assert_eq!(
                    planned.c_name("LONG_WIDTH", NamePosition::Member),
                    "cytlus_LONG_WIDTH"
                );
                assert_eq!(planned.entry_result_name(), None);
                assert_eq!(legacy.function_c_name(FunctionId(0)), "cytlus_MB_LEN_MAX");
                if profile == TargetProfile::Freestanding {
                    assert_eq!(planned.function_c_name(FunctionId(1)), "main");
                } else if !tail.is_empty() {
                    assert_eq!(planned.function_c_name(FunctionId(1)), "cytlus_entry_body");
                }
            },
        );
    }
}

#[test]
fn i32_entry_preserves_fixed_abi_names_and_noncolliding_allocations() {
    let declarations = "#[repr(C)] pub struct Abi { value: i32 } extern \"C\" fn CHAR_WIDTH() -> i32; #[export] fn LONG_WIDTH() -> i32 { return 5; } pub fn ordinary(x: i32) -> i32 { defer {} return x + 1; }";
    for modules in [false, true] {
        let root = if modules {
            "import child; fn main() -> i32 { return child.ordinary(5); }".to_string()
        } else {
            format!("{declarations} fn main() -> i32 {{ return ordinary(5); }}")
        };
        with_entry_names(
            &root,
            modules.then_some(declarations),
            TargetProfile::Hosted,
            |validated, legacy, planned| {
                for (id, f) in validated
                    .defined_functions()
                    .filter(|(_, f)| f.name.value != "main")
                {
                    assert_eq!(planned.function_c_name(id), legacy.function_c_name(id));
                    if f.export.is_some() {
                        assert_eq!(planned.function_c_name(id), "LONG_WIDTH");
                    }
                }
                for (id, _) in validated.extern_functions() {
                    assert_eq!(planned.function_c_name(id), "CHAR_WIDTH");
                }
                assert_eq!(planned.struct_c_name(StructId(0)), "Abi");
                assert_eq!(planned.c_name("value", NamePosition::Member), "value");
                assert_eq!(planned.trap(), legacy.trap());
                assert_eq!(planned.temp_sites, legacy.temp_sites);
                assert_eq!(planned.return_names, legacy.return_names);
                assert_eq!(planned.arithmetic_helpers, legacy.arithmetic_helpers);
            },
        );
    }
}

#[test]
fn late_limits_names_avoid_source_names_and_preserve_long_module_names() {
    let first = "shared_portable_identifier_prefix_first";
    let second = "shared_portable_identifier_prefix_second";
    let root = format!(
        "import child; extern \"C\" fn fixed(); fn {first}() -> i32 {{ return 1; }} fn cytlus_CHAR_BIT() -> i32 {{ return 2; }} fn CHAR_BIT(CHAR_WIDTH: i32) -> i32 {{ let cytlus_CHAR_WIDTH = CHAR_WIDTH; return cytlus_CHAR_WIDTH; }} fn main() -> i32 {{ return child.{second}(); }}"
    );
    let child = format!("pub fn {second}() -> i32 {{ return 3; }}");
    with_entry_names(
        &root,
        Some(&child),
        TargetProfile::Hosted,
        |validated, legacy, planned| {
            for (id, function) in validated.defined_functions() {
                let name = function.name.value.as_str();
                match name {
                    "CHAR_BIT" => assert_eq!(planned.function_c_name(id), "cytlus_CHAR_BIT_0"),
                    "main" => assert_eq!(planned.function_c_name(id), "cytlus_entry_body"),
                    _ => assert_eq!(planned.function_c_name(id), legacy.function_c_name(id)),
                }
            }
            assert_eq!(
                planned.c_name("CHAR_WIDTH", NamePosition::BlockScope),
                "cytlus_CHAR_WIDTH_0"
            );
            let mut prefixes = std::collections::HashSet::new();
            for (id, _) in validated.defined_functions() {
                assert!(
                    prefixes.insert(
                        planned
                            .function_c_name(id)
                            .chars()
                            .take(31)
                            .collect::<String>()
                    )
                );
            }
        },
    );
}

#[test]
fn limits_members_and_parameters_are_safe_in_generic_instances() {
    with_entry_names(
        "struct Bag<T> { CHAR_BIT: T } fn echo<T>(LONG_WIDTH: T) -> T { return LONG_WIDTH; } fn main() -> i32 { let bag = Bag::<i32> { CHAR_BIT: 5 }; return echo::<i32>(bag.CHAR_BIT); }",
        None,
        TargetProfile::Hosted,
        |validated, legacy, planned| {
            assert_eq!(
                planned.c_name("CHAR_BIT", NamePosition::Member),
                "cytlus_CHAR_BIT"
            );
            assert_eq!(
                planned.c_name("LONG_WIDTH", NamePosition::BlockScope),
                "cytlus_LONG_WIDTH"
            );
            for (id, _) in validated
                .defined_functions()
                .filter(|(id, _)| validated.is_instance(*id))
            {
                assert_eq!(planned.function_c_name(id), legacy.function_c_name(id));
            }
            for (id, _) in &legacy.structs {
                assert_eq!(planned.struct_c_name(*id), legacy.struct_c_name(*id));
            }
        },
    );
}
