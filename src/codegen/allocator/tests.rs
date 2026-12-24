use crate::TargetProfile::{self, Freestanding, Hosted};
use crate::codegen::{CodeGenerator, trap_entry};
use crate::creserved;
use crate::semantic::SemanticModel;
use crate::types::{AllocLeaf, AllocOperation};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::process::Command;

const PROFILES: [TargetProfile; 2] = [Hosted, Freestanding];

pub(super) fn with_generator<T>(
    source: &str,
    profile: TargetProfile,
    run: impl FnOnce(&mut CodeGenerator<'_>) -> T,
) -> T {
    let mut files = crate::modules::InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    let (loaded, std) =
        crate::modules::resolve_with_test_alloc("main.cyt", &files, profile).unwrap();
    crate::compile_loaded_with(loaded, std, profile, true, run).unwrap()
}

pub(super) fn generation_failure(source: &str, profile: TargetProfile) -> String {
    let payload = catch_unwind(AssertUnwindSafe(|| {
        with_generator(source, profile, |generator| generator.generate())
    }))
    .expect_err("generation must abort");
    match payload.downcast::<String>() {
        Ok(message) => *message,
        Err(payload) => (*payload.downcast::<&str>().unwrap()).to_owned(),
    }
}

/// 警告をエラーにした C99 で翻訳します。`run` なら実行ファイルにして終了値0を確かめます。
pub(super) fn check_c(label: &str, c: &str, profile: TargetProfile, run: bool) {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/allocator-codegen");
    std::fs::create_dir_all(&directory).unwrap();
    let mut tested = false;
    for compiler in ["gcc", "clang"] {
        let available = Command::new(compiler).arg("--version").output();
        if !available.is_ok_and(|output| output.status.success()) {
            continue;
        }
        for optimization in ["-O0", "-O2"] {
            let source = directory.join(format!("{label}-{profile:?}-{compiler}{optimization}.c"));
            std::fs::write(&source, c).unwrap();
            let mut command = Command::new(compiler);
            command.args([
                "-std=c99",
                "-pedantic-errors",
                "-Wall",
                "-Wextra",
                "-Werror",
            ]);
            command.args([optimization, "-Wshadow", "-Wmissing-field-initializers"]);
            if profile == Freestanding {
                command.arg("-ffreestanding");
            }
            if !run {
                command.arg("-c");
            }
            let target = source.with_extension(if run { "exe" } else { "o" });
            let built = command.arg(&source).arg("-o").arg(&target).output();
            let built = built.unwrap();
            let errors = String::from_utf8_lossy(&built.stderr);
            assert!(built.status.success(), "{}: {errors}", source.display());
            if run {
                let output = Command::new(&target).output().unwrap();
                let errors = String::from_utf8_lossy(&output.stderr);
                assert!(output.status.success(), "{}: {errors}", target.display());
            }
            tested = true;
        }
    }
    assert!(tested, "GCC or Clang is required");
}

/// 含む側を先に書いた、同梱型を持つ宣言です。
const TYPES: &str = "import std; import alloc;
    #[move] struct Outer { stored: Stored, arena: Arena, wide: Generic<alloc.Fixed>, n: i32 }
    #[move] struct Stored { result: std.Result<alloc.Block, alloc.Error>, slot: Slot }
    enum Slot { Empty, Full(alloc.Block), Both(alloc.Fixed, Holder) }
    #[move] struct Arena { fixed: alloc.Fixed, holder: Holder }
    #[move] struct Holder { block: alloc.Block, id: i32 }
    struct Generic<T> { value: T }
    fn use_outer(x: Outer) -> Outer { return x; }
    fn idle(x: &Outer) -> i32 { return x.n; }
    extern \"C\" fn number() -> i32;
    #[export] fn entry() -> i32 { return number(); }";
const HEAP_TYPES: &str = "
    #[move] struct Machine { heap: alloc.Heap, result: std.Result<alloc.Heap, alloc.Error> }";

#[test]
fn declarations_containing_bundled_types_compile_without_operations() {
    for profile in PROFILES {
        let source = match profile {
            Hosted => format!("{TYPES} {HEAP_TYPES}"),
            Freestanding => TYPES.to_owned(),
        };
        let c = with_generator(&source, profile, |generator| generator.generate());
        let definition = |name: &str| {
            let (_, rest) = c
                .split_once(&format!("typedef struct {name} {{\n"))
                .unwrap();
            rest.split_once('}').unwrap().0.to_owned()
        };
        for member in [
            "uint8_t *cytlus_alloc_block_data;",
            "int64_t cytlus_alloc_block_len;",
            "cytlus_alloc_control *cytlus_alloc_block_owner;",
            "uint64_t cytlus_alloc_block_start;",
        ] {
            assert!(definition("Block").contains(member), "{c}");
        }
        assert_eq!(
            definition("Fixed").trim(),
            "cytlus_alloc_control *cytlus_alloc_fixed_control;"
        );
        if profile == Hosted {
            assert_eq!(
                definition("Heap").trim(),
                "unsigned char cytlus_alloc_heap_dummy;"
            );
        }
        // 型だけの出力には、使われない停止経路も補助関数も残さない。
        assert!(!c.contains("static"), "{c}");
        check_c("types", &c, profile, false);
    }
}

/// 補助関数の本体だけを `body` で差し替えた翻訳単位です。閉包と算術の補助関数は含みません。
fn unit(
    generator: &mut CodeGenerator<'_>,
    profile: TargetProfile,
    body: impl Fn(AllocLeaf) -> Vec<String>,
) -> String {
    for typedef in creserved::TYPEDEFS {
        generator.emit(&format!("typedef {} {};", typedef.source, typedef.alias));
    }
    let trap = trap_entry(generator.names.trap(), profile);
    generator.emit(&trap);
    generator.generate_type_definitions();
    let mut support = generator.alloc_shared_support();
    support.extend(generator.alloc_helpers(body));
    generator.emit_helper_section("// Allocator Support", &support);
    let functions: Vec<_> = generator
        .validated
        .defined_functions()
        .filter(|(id, _)| {
            generator.keep_set.keeps_function(*id)
                && generator.validated.alloc_leaf(*id) != Some(AllocLeaf::FixedInit)
        })
        .collect();
    for (id, function) in &functions {
        let signature = generator.format_signature(*id, &function.params);
        generator.emit(&format!("{signature};"));
    }
    for (id, function) in functions {
        generator.generate_function(id, function);
    }
    generator
        .plan_ledger
        .assert_kept_rendered(generator.validated, &generator.keep_set);
    generator.output.join("\n")
}

const INCLUDES: &str = "#include <stdint.h>\n#include <stdbool.h>\n#include <stdlib.h>\n";

#[test]
fn each_fixed_call_initializes_its_own_region_without_evaluating_the_capacity() {
    let source = "import alloc;
        const SMALL: u8 = 8; const FLAG: bool = true;
        const fn twice(n: u32) -> u32 { return n * 2; }
        #[move] struct Holder { a: alloc.Fixed, n: i32 }
        fn next() -> i32 { return 1; }
        fn take(x: i32, a: alloc.Fixed, y: i32) { if (x == y) {} alloc.finish(a); }
        fn generic<T>(x: T) -> T { alloc.finish(alloc.fixed(twice(16) + 1)); return x; }
        #[export] fn f(n: i32) {
            defer alloc.finish(alloc.fixed(SMALL * 2));
            if (n == 0) { alloc.finish(alloc.fixed(if (FLAG) { 4 } else { 8 })); }
            let h = Holder { a: alloc.fixed(twice(2)), n: next() };
            let Holder { a: held, n: _ } = h;
            alloc.finish(held);
            take(next(), alloc.fixed(if (FLAG) { twice(3) } else { 8u32 }), next());
            let a = alloc.fixed(7);
            alloc.finish(a);
            generic(1);
            generic(true);
        }";
    for profile in PROFILES {
        let render = || {
            with_generator(source, profile, |generator| {
                let arithmetic = generator.validated.checked_operations();
                assert!(!arithmetic.is_empty());
                assert!(!arithmetic.iter().any(|plan| {
                    generator.keeps_plan(SemanticModel::checked_operation_sites, plan)
                }));
                unit(generator, profile, |_| {
                    vec![
                        "if (cytlus_alloc_owner->cytlus_alloc_active) { cytlus_trap(); }"
                            .to_owned(),
                    ]
                })
            })
        };
        let c = render();
        assert_eq!(c, render(), "the output is deterministic");
        let capacities: Vec<_> = c
            .lines()
            .filter_map(|line| line.strip_prefix("static uint8_t cytlus_alloc_storage_"))
            .collect();
        // 汎用関数の2つの具体化は1つの領域を共有する。
        assert_eq!(
            capacities,
            ["0[33];", "1[16];", "2[4];", "3[4];", "4[6];", "5[7];"]
        );
        for index in 0..6 {
            let state = format!("cytlus_alloc_state_{index}");
            assert!(
                c.contains(&format!(
                    "static cytlus_alloc_control {state} = {{ .cytlus_alloc_base = cytlus_alloc_storage_{index}, .cytlus_alloc_capacity = UINT64_C("
                )),
                "{c}"
            );
            let calls = c
                .matches(&format!("cytlus_alloc_fixed_init(&{state})"))
                .count();
            assert_eq!(calls, if index == 0 { 2 } else { 1 }, "{c}");
        }
        for absent in ["twice", "SMALL", "FLAG", "Fixed fixed(", "cytlus_empty"] {
            assert!(!c.contains(absent), "{absent}: {c}");
        }
        check_c("regions", &format!("{INCLUDES}{c}"), profile, false);
    }
}

const OPERATIONS: &str = "import std; import alloc;
    fn cycle<A: alloc.Allocator>(a: &mut A, n: i64) -> std.Result<Unit, alloc.Error> {
        let mut b = a.alloc(n)?;
        defer a.free(b);
        a.resize(&mut b, n)?;
        return std.Result::<Unit, alloc.Error>::Ok(());
    }
    #[export] fn fixed_cycle(n: i64) {
        let mut a = alloc.fixed(8);
        cycle(&mut a, n);
        alloc.finish(a);
    }";
const HEAP_OPERATIONS: &str =
    "#[export] fn heap_cycle(n: i64) { let mut h = alloc.heap(); cycle(&mut h, n); }";

const HARNESS: &str = include_str!("harness.c");

#[test]
fn the_shared_prologue_stops_once_before_any_state_changes() {
    use AllocOperation::{Alloc, Free, Resize};
    for profile in PROFILES {
        let hosted = profile == Hosted;
        let source = match profile {
            Hosted => format!("{OPERATIONS} {HEAP_OPERATIONS}"),
            Freestanding => OPERATIONS.to_owned(),
        };
        let c = with_generator(&source, profile, |generator| {
            let unit = unit(generator, profile, |leaf| {
                let mut lines = vec!["calls++;".to_owned()];
                if matches!(
                    leaf,
                    AllocLeaf::FixedInit | AllocLeaf::FixedFinish | AllocLeaf::Fixed(_)
                ) {
                    lines.push("seen_owner = cytlus_alloc_owner;".to_owned());
                }
                lines.extend(match leaf {
                    AllocLeaf::Fixed(Alloc) | AllocLeaf::Heap(Alloc) => vec![
                        "if (cytlus_alloc_size == 7) { return false; }".to_owned(),
                        "cytlus_alloc_make_empty(cytlus_alloc_block, seen_owner);".to_owned(),
                        "return true;".to_owned(),
                    ],
                    AllocLeaf::Fixed(Resize) | AllocLeaf::Heap(Resize) => {
                        vec![
                            "(void)cytlus_alloc_block;".to_owned(),
                            "return cytlus_alloc_size != 7;".to_owned(),
                        ]
                    }
                    AllocLeaf::Fixed(Free) | AllocLeaf::Heap(Free) => {
                        vec!["(void)cytlus_alloc_block;".to_owned()]
                    }
                    leaf => {
                        let active = leaf == AllocLeaf::FixedInit;
                        vec![format!("seen_owner->cytlus_alloc_active = {active};")]
                    }
                });
                lines
            });
            let mut harness = HARNESS.to_owned();
            for (id, _) in generator.validated.defined_functions() {
                let Some(leaf) = generator.validated.alloc_leaf(id) else {
                    continue;
                };
                harness =
                    harness.replace(&format!("@{leaf:?}@"), generator.names.function_c_name(id));
            }
            // `seen_owner` の型は生成した前方宣言の後でしか使えない。
            let (before, after) = unit.split_once("// Struct Definitions").unwrap();
            format!("{before}static cytlus_alloc_control *seen_owner;\n{after}\n{harness}")
        });
        let c = format!(
            "{INCLUDES}#include <setjmp.h>\n#include <stdio.h>\n#include <string.h>\n#define HOSTED {}\n#define abort harness_abort\nvoid harness_abort(void);\nstatic int calls;\n{c}",
            i32::from(hosted)
        );
        check_c("prologue", &c, profile, true);
    }
}

#[test]
fn the_public_header_does_not_reveal_the_allocator() {
    let source = format!(
        "{OPERATIONS} #[repr(C)] struct Public {{ n: i32 }}
        #[move] struct Hidden {{ block: alloc.Block }}
        #[export] fn read(p: Public) -> i32 {{ return p.n; }}"
    );
    for profile in PROFILES {
        let header = with_generator(&source, profile, |g| g.generate_export_header());
        assert!(header.contains("typedef struct Public {"), "{header}");
        assert!(header.contains("void fixed_cycle("), "{header}");
        for internal in ["alloc", "Block", "Fixed", "Hidden", "static", "Result"] {
            assert!(!header.contains(internal), "{internal}: {header}");
        }
    }
}
