use cytlus::modules::InMemoryModuleSource;
use cytlus::{CompileInput, TargetProfile, compile, compile_program};

const MAIN: &str = include_str!("generic_functions/modules/main.cyt");
const A: &str = include_str!("generic_functions/modules/a.cyt");
const B: &str = include_str!("generic_functions/modules/b.cyt");

#[test]
fn reachable_instances_share_definitions_and_keep_only_their_c_dependencies() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", MAIN);
    sources.add_file("a.cyt", A);
    sources.add_file("b.cyt", B);
    let c = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap();
    assert_eq!(
        c.lines()
            .filter(|line| {
                line.starts_with("static i32 cytlus_generic_fn_") && line.ends_with("(i32 value) {")
            })
            .count(),
        1,
        "a and the root share id::<i32>"
    );
    for retained in [
        "i32 root_value(void) {",
        "i32 from_export(i32 index) {",
        "library_value",
        "cytlus_array_i32_1",
        "cytlus_index_i64(index, 1u)",
        "kept_external(index)",
        "cytlus_temp",
        "\"retained\"",
    ] {
        assert!(c.contains(retained), "missing {retained}:\n{c}");
    }
    for discarded in [
        "dead_value",
        "phantom_value",
        "unreachable",
        "discarded",
        "cytlus_checked_div_i64",
    ] {
        assert!(!c.contains(discarded), "found {discarded}:\n{c}");
    }
    assert_eq!(
        c.lines()
            .filter(|line| line.starts_with("static ")
                && line.contains("cytlus_generic_fn_")
                && line.ends_with(" {"))
            .count(),
        7,
        "{c}"
    );
}

#[test]
fn both_compile_entries_keep_only_storage_used_by_single_source_instances() {
    let source = concat!(
        "struct Phantom<T> {} fn erase<T>() {} ",
        "struct Fixed {} extern \"C\" fn fixed(); ",
        "#[export] fn entry() { erase::<Phantom<i32>>(); } fn main() {}",
    );
    let input = CompileInput {
        source_name: "main.cyt",
        source,
    };
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(input.source_name, source);
    let c = compile(input).unwrap();
    assert_eq!(
        c,
        compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap()
    );
    assert!(!c.contains("cytlus_generic_struct_"), "{c}");
    for root in [
        "typedef struct Fixed",
        "extern void fixed(void);",
        "void entry(void) {",
    ] {
        assert!(c.contains(root), "{c}");
    }
}

#[test]
fn module_calls_respect_public_direct_import_and_shadowing_rules() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("a.cyt", A);
    sources.add_file("b.cyt", B);
    for (source, site, expected) in [
        (
            include_str!("generic_functions/modules/rejected_private.cyt"),
            "private",
            "function `private` is not public in module `b`",
        ),
        (
            "import a; fn main() { b.id::<i32>(9); }",
            "b",
            "unknown module `b`",
        ),
        (
            "fn hidden<T>() {} fn main() { let hidden = 0; hidden::<i32>(); }",
            "hidden",
            "`hidden` is a variable, not a function",
        ),
    ] {
        sources.add_file("main.cyt", source);
        let failure = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap_err();
        let diagnostic = failure
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.message.contains(expected))
            .unwrap_or_else(|| panic!("{:?}", failure.diagnostics));
        let (file, span) = failure.sources.locate(diagnostic.span);
        assert_eq!(file.display_path, "main.cyt");
        assert_eq!(&file.source[span.start..span.end], site);
    }
}

#[test]
fn instance_requested_only_by_unreachable_module_function_is_still_checked() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "main.cyt",
        include_str!("generic_functions/modules/rejected_unreachable.cyt"),
    );
    sources.add_file("b.cyt", B);
    sources.add_file("bad.cyt", "import b; fn unreachable() { b.id::<i32>(9); }");
    let c = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap();
    assert!(!c.contains("cytlus_generic_fn_"), "{c}");
    assert!(!c.contains("unreachable"), "{c}");

    sources.add_file("bad.cyt", include_str!("generic_functions/modules/bad.cyt"));
    let failure = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap_err();
    let diagnostic = failure
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.message.contains("object size exceeds"))
        .unwrap_or_else(|| panic!("{:?}", failure.diagnostics));
    let (file, span) = failure.sources.locate(diagnostic.span);
    assert_eq!(file.display_path, "b.cyt");
    assert_eq!(
        &file.source[span.start..span.end],
        "[T; 9223372036854775807]"
    );
}

#[test]
fn public_signature_cannot_expose_a_private_phantom_type() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", "import b; fn main() {}");
    sources.add_file(
        "b.cyt",
        "pub struct Phantom<T> {} struct Hidden {} pub fn leak<T>(value: Phantom<[Hidden; 1]>) {}",
    );
    let failure = compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap_err();
    let diagnostic = failure
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.message.contains("not public"))
        .unwrap_or_else(|| panic!("{:?}", failure.diagnostics));
    let (file, span) = failure.sources.locate(diagnostic.span);
    assert_eq!(file.display_path, "b.cyt");
    assert_eq!(&file.source[span.start..span.end], "Phantom<[Hidden; 1]>");
}
