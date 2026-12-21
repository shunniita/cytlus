use super::*;
use crate::modules::{InMemoryModuleSource, LoadedProgram, load_program};
use crate::validated::validate_program;

fn load(root: &str, model: &str) -> LoadedProgram {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", root);
    sources.add_file("model.cyt", model);
    load_program("root.cyt", &sources).unwrap()
}

#[test]
fn slice_type_definitions_follow_complete_elements_and_share_value_signatures() {
    let loaded = load(
        "import model; fn inspect(a: &[[model.Record; 2]], b: &[(model.Flag<str>, i32)], c: &[model.Box<str>], d: &[str], e: &[[model.Record; 2]]) {} fn main() -> i32 { let a: [[model.Record; 2]; 1] = [[model.Record { value: 1 }, model.Record { value: 2 }]]; let b: [(model.Flag<str>, i32); 1] = [(model.Flag::<str>::Set(\"a\"), 1)]; let c: [model.Box<str>; 1] = [model.Box::<str> { value: \"a\" }]; let d: [str; 1] = [\"a\"]; inspect(&a, &b, &c, &d, &a); return 0; }",
        "pub struct Record { value: i32 } pub struct Box<T> { value: T } pub enum Flag<T> { Set(T) }",
    );
    let validated = validate_program(&loaded.program).unwrap();
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let mut generator = CodeGenerator::with_profile(&validated, profile)
            .with_keep_set(KeepSet::compute(&validated));
        let signature =
            generator.format_signature(FunctionId(0), &loaded.program.functions[0].params);
        let output = generator.generate();
        assert!(output.contains(&format!("{signature};")), "{output}");
        assert!(output.contains(&format!("{signature} {{")), "{output}");
        assert_eq!(output.matches("typedef struct cytlus_slice_").count(), 4);
        let prototype = output.find("// Function Prototypes").unwrap();
        for param in &validated.function_signature(FunctionId(0)).params {
            let ResolvedType::Slice { element, .. } = &param.ty else {
                panic!()
            };
            let descriptor = generator.names.slice_type(&param.ty);
            let element_name = c_base_type(element, &validated, &generator.names);
            let descriptor_start = output
                .find(&format!("typedef struct {descriptor} {{"))
                .unwrap();
            let (data, len) = generator.names.slice_members();
            assert!(
                output.contains(&format!("const {element_name} *{data};")),
                "{output}"
            );
            assert!(output.contains(&format!("int64_t {len};")), "{output}");
            let element_end = output.find(&format!("}} {element_name};")).unwrap();
            assert!(
                element_end < descriptor_start && descriptor_start < prototype,
                "{output}"
            );
            assert!(
                !signature.contains(&format!("{descriptor} *")),
                "{signature}"
            );
        }
        assert!(!output.contains("cytlus_index_"));
        assert!(!output.contains("cytlus_trap"));
        assert_eq!(
            output,
            CodeGenerator::with_profile(&validated, profile)
                .with_keep_set(KeepSet::compute(&validated))
                .generate()
        );
        for compiler in ["gcc", "clang"] {
            use std::io::Write;
            use std::process::{Command, Stdio};
            let mut child = Command::new(compiler)
                .args([
                    "-std=c11",
                    "-pedantic-errors",
                    "-fsyntax-only",
                    "-x",
                    "c",
                    "-",
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            child
                .stdin
                .take()
                .unwrap()
                .write_all(output.as_bytes())
                .unwrap();
            let result = child.wait_with_output().unwrap();
            assert!(
                result.status.success(),
                "{compiler}: {}\n{output}",
                String::from_utf8_lossy(&result.stderr)
            );
        }
    }
}

#[test]
fn slice_reachability_keeps_signature_only_elements_and_no_unused_helpers_or_names() {
    let loaded = load(
        "import model; fn inspect(xs: &[model.A]) -> i64 { return xs.len; } fn main() -> i32 { let a: [model.A; 1] = [model.A { value: 1 }]; inspect(&a); return 0; }",
        "pub struct A { value: i32 } pub struct B { value: i32 } fn unused(xs: &[B], i: u64) { xs[i]; }",
    );
    let validated = validate_program(&loaded.program).unwrap();
    let keep = KeepSet::compute(&validated);
    let b = ResolvedType::Struct(StructId(1));
    assert!(!keep.keeps_type(&b));
    assert!(!keep.keeps_type(&ResolvedType::Slice {
        element: Box::new(b.clone()),
        access: crate::types::ReferenceAccess::Shared
    }));
    let unused = FunctionId(2);
    assert!(!keep.keeps_function(unused));
    let mut generator = CodeGenerator::new(&validated).with_keep_set(keep);
    assert!(generator.bounds_helper_plans().is_empty());
    let b_name = generator.names.struct_c_name(StructId(1)).to_string();
    let unused_name = generator.names.function_c_name(unused).to_string();
    let output = generator.generate();
    assert_eq!(output.matches("i64 inspect(").count(), 2);
    let a_name = generator.names.struct_c_name(StructId(0));
    let slice = &validated.function_signature(FunctionId(0)).params[0].ty;
    let descriptor = generator.names.slice_type(slice);
    let a_end = output.find(&format!("}} {a_name};")).unwrap();
    let descriptor_start = output
        .find(&format!("typedef struct {descriptor} {{"))
        .unwrap();
    assert!(
        a_end < descriptor_start
            && descriptor_start < output.find("// Function Prototypes").unwrap()
    );
    assert!(!output.contains(&format!("}} {b_name};")));
    assert!(!output.contains(&unused_name));
    assert_eq!(output.matches("typedef struct cytlus_slice_").count(), 1);
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| generator.names.slice_type(
            &ResolvedType::Slice {
                element: Box::new(b),
                access: crate::types::ReferenceAccess::Shared
            }
        )))
        .is_err()
    );
}

#[test]
fn concrete_generic_function_bodies_use_their_own_slice_dependencies() {
    let loaded = load(
        "import model; fn generic<U>(xs: &[model.Box<str>], u: U) {} fn root(xs: &[model.Box<str>]) { generic::<i32>(&xs, 1); } fn main() -> i32 { let a: [model.Box<str>; 1] = [model.Box::<str> { value: \"a\" }]; root(&a); return 0; }",
        "pub struct Box<T> { value: T }",
    );
    let validated = validate_program(&loaded.program).unwrap();
    assert!(validated.has_instances());
    let mut generator = CodeGenerator::new(&validated).with_keep_set(KeepSet::compute(&validated));
    let output = generator.generate();
    assert_eq!(output.matches("typedef struct cytlus_slice_").count(), 1);
    let (instance, definition) = validated
        .defined_functions()
        .find(|(id, _)| validated.is_instance(*id))
        .unwrap();
    let signature = generator.format_signature(instance, &definition.params);
    assert!(output.contains(&format!("{signature};")));
    assert!(output.contains(&format!("{signature} {{")));
    let slice = &validated.function_signature(instance).params[0].ty;
    assert!(signature.contains(generator.names.slice_type(slice)));
    assert!(generator.bounds_helper_plans().is_empty());
}

#[test]
fn slice_names_avoid_user_collisions_and_portable_prefix_collisions() {
    let loaded = load(
        "import model; fn cytlus_slice_0(cytlus_data: &[model.cytlus_slice_0], cytlus_len: &[i32]) {} fn main() -> i32 { let a: [model.cytlus_slice_0; 1] = [model.cytlus_slice_0 { cytlus_data: 1, cytlus_len: 2 }]; let b: [i32; 1] = [3]; cytlus_slice_0(&a, &b); return 0; }",
        "pub struct cytlus_slice_0 { cytlus_data: i32, cytlus_len: i32 }",
    );
    let validated = validate_program(&loaded.program).unwrap();
    let mut generator = CodeGenerator::new(&validated).with_keep_set(KeepSet::compute(&validated));
    let output = generator.generate();
    let params = &validated.function_signature(FunctionId(0)).params;
    let first = generator.names.slice_type(&params[0].ty);
    let second = generator.names.slice_type(&params[1].ty);
    assert_ne!(first, "cytlus_slice_0");
    assert_ne!(
        &first[..first.len().min(31)],
        &second[..second.len().min(31)]
    );
    let (data, len) = generator.names.slice_members();
    assert_ne!(data, "cytlus_data");
    assert_ne!(len, "cytlus_len");
    assert!(first.len() <= 31 && second.len() <= 31);
    assert!(!output.contains("cytlus_index_"));
}

#[test]
fn entirely_unreachable_slices_emit_no_descriptors_or_bounds_helpers() {
    let loaded = load(
        "import model; fn main() {}",
        "pub struct B { value: i32 } fn unused(xs: &[B], i: u64) { xs[i]; }",
    );
    let validated = validate_program(&loaded.program).unwrap();
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let mut generator = CodeGenerator::with_profile(&validated, profile)
            .with_keep_set(KeepSet::compute(&validated));
        let output = generator.generate();
        assert!(!output.contains("cytlus_slice_"));
        assert!(!output.contains("cytlus_index_"));
        assert!(!output.contains("cytlus_trap"));
        assert!(!output.contains("unused"));
        assert!(!output.contains("} B;"));
        assert!(generator.bounds_helper_plans().is_empty());
    }
}
