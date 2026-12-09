use cytlus::modules::InMemoryModuleSource;
use cytlus::{TargetProfile, compile_program};

#[test]
fn concrete_values_reach_public_module_codegen() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("smoke.cyt", include_str!("generic_types/smoke.cyt"));
    sources.add_file(
        "smoke_support.cyt",
        include_str!("generic_types/smoke_support.cyt"),
    );
    compile_program("smoke.cyt", &sources, TargetProfile::Hosted).unwrap();
}
