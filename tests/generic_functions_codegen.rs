use cytlus::modules::InMemoryModuleSource;
use cytlus::{CompileInput, TargetProfile, compile, compile_program};

const VALUES: &str = include_str!("generic_functions/codegen_values.cyt");
const ORDER: &str = include_str!("generic_functions/codegen_order.cyt");

#[test]
fn shared_instance_and_array_wrappers_have_one_definition() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", VALUES);
    let generate = || compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap();
    let c = generate();

    assert_eq!(c, generate());
    assert_eq!(
        c.matches("static i32 cytlus_generic_fn_1(i32 a, i32 b) {")
            .count(),
        1
    );
    assert!(c.contains("return cytlus_generic_fn_1(7, 99);"));
    assert!(c.contains("return cytlus_generic_fn_1(11, 99);"));
    assert!(!c.contains("unused("));

    let inner = "typedef struct cytlus_array_i32_3 {";
    let outer = "typedef struct cytlus_array_i32_2x3 {";
    assert_eq!(c.matches(inner).count(), 1);
    assert_eq!(c.matches(outer).count(), 1);
    assert!(c.find(inner).unwrap() < c.find(outer).unwrap());
}

#[test]
fn instance_names_avoid_an_extern_and_local_name() {
    let source = r#"
        extern "C" fn cytlus_generic_fn_1(value: i32) -> i32;
        fn id<T>(value: T) -> T { return value; }
        fn main() -> i32 {
            let cytlus_generic_fn_1_0 = cytlus_generic_fn_1(7);
            return id::<i32>(cytlus_generic_fn_1_0);
        }
    "#;
    let c = compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .unwrap();
    assert!(c.contains("extern i32 cytlus_generic_fn_1(i32 value);"));
    assert!(c.contains("static i32 cytlus_generic_fn_1_1(i32 value) {"));
    assert!(c.contains("return cytlus_generic_fn_1_1(cytlus_generic_fn_1_0);"));
}

#[test]
fn existing_abi_entry_points_can_call_generic_instances() {
    let c = compile(CompileInput {
        source_name: "main.cyt",
        source: ORDER,
    })
    .unwrap();
    assert!(c.contains("extern i32 mark(i32 value);"));
    assert!(c.contains("\ni32 run_generic(void) {"));
}
