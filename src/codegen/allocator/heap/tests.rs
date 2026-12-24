use super::super::tests::{check_c, with_generator};
use crate::TargetProfile::Hosted;

const CYCLE: &str = "import alloc; import std;
    fn cycle(h: &mut alloc.Heap) -> std.Result<Unit, alloc.Error> {
        let mut b = h.alloc(1)?;
        defer h.free(b);
        return h.resize(&mut b, 2);
    }
    #[export] fn f() { let mut h = alloc.heap(); cycle(&mut h); }";
const SUPPORT: &str = include_str!("support.c");

/// 生成 C と、操作を生成後の関数名に置き換えた試験用の C をつなぎます。
/// `overrides` は標準ヘッダーの直後に置き、生成した関数だけに効かせます。
fn program(overrides: &str, harness: &str) -> String {
    with_generator(CYCLE, Hosted, |generator| {
        let c = generator.generate();
        let mut harness = format!("{SUPPORT}\n{harness}");
        for (id, _) in generator.validated.defined_functions() {
            if let Some(leaf) = generator.validated.alloc_leaf(id) {
                let name = generator.names.function_c_name(id);
                harness = harness.replace(&format!("@{leaf:?}@"), name);
            }
        }
        let headers = c.rfind("#include ").unwrap();
        let split = headers + c[headers..].find('\n').unwrap() + 1;
        let (headers, code) = c.split_at(split);
        format!("{headers}{overrides}\n{code}\n{harness}")
    })
}

#[test]
fn recorded_memory_functions_see_only_the_required_calls() {
    let recorder = include_str!("recorder.c");
    for (label, narrow) in [("heap-recorded", ""), ("heap-narrow", "#define NARROW\n")] {
        let c = program(&format!("{narrow}{recorder}"), include_str!("recorded.c"));
        check_c(label, &c, Hosted, true);
    }
}

#[test]
fn the_standard_library_and_the_real_trap_run_unmodified() {
    let c = program("", include_str!("real.c"));
    check_c("heap-real", &c, Hosted, true);
}

#[test]
fn a_program_using_one_operation_compiles_without_unused_helpers() {
    for (operation, helper, body) in [
        (
            "alloc",
            "static bool cytlus_alloc_heap_alloc(",
            "#[export] fn f() { let mut h = alloc.heap(); h.alloc(1); }",
        ),
        (
            "resize",
            "static bool cytlus_alloc_heap_resize(",
            "fn run(s: Slot) { let mut h = alloc.heap(); match (s) { Slot::Full(b) => { let mut c = b; h.resize(&mut c, 2); }, Slot::Empty() => {} } }
            #[export] fn f() { run(Slot::Empty()); }",
        ),
        (
            "free",
            "static void cytlus_alloc_heap_free(",
            "fn run(s: Slot) { let mut h = alloc.heap(); match (s) { Slot::Full(b) => { h.free(b); }, Slot::Empty() => {} } }
            #[export] fn f() { run(Slot::Empty()); }",
        ),
    ] {
        let source = format!(
            "import std; import alloc;
            #[move] enum Slot {{ Empty, Full(alloc.Block) }}
            {body}"
        );
        let c = with_generator(&source, Hosted, |generator| generator.generate());
        let helpers: Vec<_> = c
            .lines()
            .filter(|line| line.starts_with("static ") && line.contains(" cytlus_alloc_heap_"))
            .collect();
        assert!(
            matches!(helpers[..], [line] if line.starts_with(helper)),
            "{c}"
        );
        check_c(&format!("heap-only-{operation}"), &c, Hosted, false);
    }
}
