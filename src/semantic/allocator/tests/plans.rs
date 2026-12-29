use super::*;
use crate::cnames::CNames;
use crate::codegen::CodeGenerator;
use crate::reachability::{AllocNeeds, KeepSet};
use crate::types::{BodyId, BoundsLength, BoundsSite, BufferAccess};
use std::panic::{AssertUnwindSafe, catch_unwind};

fn needs(loaded: &LoadedProgram) -> AllocNeeds {
    KeepSet::compute(&validated(loaded)).alloc_needs().clone()
}

fn names_of(loaded: &LoadedProgram) -> Vec<String> {
    let names = CNames::build(&validated(loaded));
    let text = format!("{:?}", names.alloc);
    text.split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// 固定領域とヒープの全操作に到達する本体です。
const ALL: &str = "import std; import alloc;
    fn cycle<A: alloc.Allocator>(a: &mut A) -> std.Result<Unit, alloc.Error> {
        let mut b = a.alloc(1)?;
        defer a.free(b);
        a.resize(&mut b, 2)?;
        return std.Result::<Unit, alloc.Error>::Ok(());
    }
    #[export] fn fixed_cycle() {
        let mut a = alloc.fixed(8); cycle(&mut a); alloc.finish(a);
    }";
const HEAP: &str = "#[export] fn heap_cycle() { let mut h = alloc.heap(); cycle(&mut h); }";

fn all(profile: TargetProfile) -> String {
    match profile {
        TargetProfile::Hosted => format!("{ALL} {HEAP}"),
        TargetProfile::Freestanding => ALL.to_owned(),
    }
}

#[test]
fn leaves_follow_the_bundled_ids_and_not_the_spelling() {
    use AllocOperation::*;
    let source = "import std; import alloc;
        struct Fixed {} struct Heap {} struct Block {}
        trait Allocator { fn alloc(self: &mut Self); fn resize(self: &mut Self); fn free(self: &mut Self); }
        impl Allocator for Fixed {
            fn alloc(self: &mut Self) {} fn resize(self: &mut Self) {} fn free(self: &mut Self) {}
        }
        impl alloc.Allocator for Heap {
            fn alloc(self: &mut Self, n: i64) -> std.Result<alloc.Block, alloc.Error> {
                return std.Result::<alloc.Block, alloc.Error>::Err(alloc.Error::OutOfMemory());
            }
            fn resize(self: &mut Self, b: &mut alloc.Block, n: i64) -> std.Result<Unit, alloc.Error> {
                return std.Result::<Unit, alloc.Error>::Ok(());
            }
            fn free(self: &mut Self, b: alloc.Block) {}
        }
        fn fixed(n: i64) -> Fixed { return Fixed {}; }
        fn finish(a: Fixed) {}
        fn heap() -> Heap { return Heap {}; }";
    for profile in PROFILES {
        let loaded = load_with(source, profile);
        let program = validated(&loaded);
        let mut found = Vec::new();
        for (index, function) in loaded.program.functions.iter().enumerate() {
            let Some(leaf) = program.alloc_leaf(FunctionId(index)) else {
                assert_ne!(Some(function.module), loaded.bundled_alloc_module);
                continue;
            };
            assert_eq!(Some(function.module), loaded.bundled_alloc_module);
            found.push((function.name.value.as_str(), leaf));
        }
        let mut expected = vec![
            ("alloc", AllocLeaf::Fixed(Alloc)),
            ("resize", AllocLeaf::Fixed(Resize)),
            ("free", AllocLeaf::Fixed(Free)),
            ("fixed", AllocLeaf::FixedInit),
            ("finish", AllocLeaf::FixedFinish),
        ];
        if profile == TargetProfile::Hosted {
            expected.extend([
                ("alloc", AllocLeaf::Heap(Alloc)),
                ("resize", AllocLeaf::Heap(Resize)),
                ("free", AllocLeaf::Heap(Free)),
                ("heap", AllocLeaf::HeapCreate),
            ]);
        }
        assert_eq!(found, expected, "{profile:?}");
        assert_eq!(needs(&loaded), AllocNeeds::default());
    }
}

#[test]
fn needs_contain_only_what_retained_bodies_and_types_use() {
    use AllocOperation::*;
    let unused = "fn unused(b: &alloc.Block) { let mut a = alloc.fixed(9); alloc.finish(a); }";
    let session = [AllocLeaf::FixedInit, AllocLeaf::FixedFinish];
    let operations = [Alloc, Resize, Free];
    for profile in PROFILES {
        // 本体、型、操作、停止経路、ヒープの補助関数、空の1バイトの順。
        let mut cases = vec![
            ("#[export] fn f() {}", vec![], vec![], false, false, false),
            (
                "#[move] struct Holder { block: alloc.Block } #[export] fn f() {}",
                vec![AllocType::Block],
                vec![],
                false,
                false,
                false,
            ),
            (
                "#[export] fn f() { alloc.finish(alloc.fixed(8)); }",
                vec![AllocType::Fixed],
                session.to_vec(),
                true,
                false,
                false,
            ),
        ];
        if profile == TargetProfile::Hosted {
            cases.push((
                "#[export] fn f() { let h = alloc.heap(); }",
                vec![AllocType::Heap],
                vec![AllocLeaf::HeapCreate],
                false,
                false,
                false,
            ));
        }
        for (body, types, leaves, trap, heap, empty) in cases {
            let source = format!("import alloc; {unused} {body}");
            let actual = needs(&load_with(&source, profile));
            assert_eq!(actual.types, types, "{profile:?} {body}");
            assert_eq!(actual.leaves, leaves, "{profile:?} {body}");
            assert_eq!(actual.sites.len(), usize::from(trap), "{body}");
            assert!(actual.sites.iter().all(|site| site.capacity == 8));
            assert_eq!(actual.trap(), trap, "{body}");
            assert_eq!(actual.heap_runtime(), heap, "{body}");
            assert_eq!(actual.empty_byte(), empty, "{body}");
        }

        let actual = needs(&load_with(&all(profile), profile));
        let hosted = profile == TargetProfile::Hosted;
        let mut leaves = operations.map(AllocLeaf::Fixed).to_vec();
        leaves.extend(session);
        if hosted {
            leaves.extend(operations.map(AllocLeaf::Heap));
            leaves.push(AllocLeaf::HeapCreate);
        }
        assert_eq!(actual.leaves, leaves);
        assert_eq!(actual.types.len(), if hosted { 3 } else { 2 });
        assert!(actual.trap() && actual.empty_byte());
        assert_eq!(actual.heap_runtime(), hosted);
    }
}

#[test]
fn generic_calls_resolve_to_the_passed_allocators_operations() {
    use AllocOperation::*;
    let source = "import std; import alloc;
        fn grow<A: alloc.Allocator>(a: &mut A) {
            match (a.alloc(8)) { std.Result::Ok(b) => { a.free(b); }, std.Result::Err(_) => {} }
        }
        #[export] fn f() {
            let mut a = alloc.fixed(8);
            grow(&mut a);
            let mut h = alloc.heap();
            grow(&mut h);
        }";
    let loaded = load_with(source, TargetProfile::Hosted);
    let program = validated(&loaded);
    let called: Vec<Vec<_>> = program
        .defined_functions()
        .filter(|(id, function)| program.is_instance(*id) && function.name.value == "grow")
        .map(|(id, _)| {
            let body = BodyId::Function(crate::types::BodyOwner::Concrete(id));
            let calls = &program.body_analysis(body).unwrap().calls;
            calls
                .iter()
                .filter_map(|(_, target)| match target {
                    crate::types::CallTarget::Direct(id) => program.alloc_leaf(*id),
                    _ => None,
                })
                .collect()
        })
        .collect();
    assert_eq!(
        called,
        [
            [AllocLeaf::Fixed(Alloc), AllocLeaf::Fixed(Free)],
            [AllocLeaf::Heap(Alloc), AllocLeaf::Heap(Free)],
        ]
    );
}

#[test]
fn sites_are_shared_by_instances_and_ordered_by_module_and_position() {
    let main = "import later; import earlier;
        import alloc;
        fn second() { alloc.finish(alloc.fixed(2)); }
        fn generic<T>(x: T) {
            alloc.finish(alloc.fixed(3));
            let g = fn() -> Unit { alloc.finish(alloc.fixed(4)); };
            g();
        }
        fn unused() { alloc.finish(alloc.fixed(5)); }
        #[export] fn f() {
            earlier.run(); later.run(); generic(1); generic(true); second();
        }
        #[export] fn first() { second(); }";
    let library = |capacity: u32| {
        format!(
            "import alloc; pub fn run() {{ alloc.finish(alloc.fixed({capacity})); }}
             pub fn unused() {{ alloc.finish(alloc.fixed(99)); }}"
        )
    };
    for profile in PROFILES {
        let loaded = load_files(
            &[
                ("main.cyt", main),
                ("earlier.cyt", &library(7)),
                ("later.cyt", &library(6)),
            ],
            profile,
        );
        let sites = needs(&loaded).sites;
        let capacities: Vec<_> = sites.iter().map(|site| site.capacity).collect();
        assert_eq!(capacities, [2, 3, 4, 6, 7], "{profile:?}");
        assert!(sites.is_sorted_by_key(|site| (site.module.0, site.source.start)));
        let named = CNames::build(&validated(&loaded)).alloc.sites;
        assert_eq!(named.iter().map(|n| n.site).collect::<Vec<_>>(), sites);
        let distinct: HashSet<_> = named
            .iter()
            .flat_map(|names| [&names.storage, &names.control])
            .collect();
        assert_eq!(distinct.len(), 2 * sites.len());
    }
}

#[test]
fn names_are_allocated_only_for_needs() {
    for profile in PROFILES {
        for source in [
            "#[export] fn f() {}",
            "import alloc; #[export] fn f() {}",
            "import alloc; fn unused() { alloc.finish(alloc.fixed(8)); } #[export] fn f() {}",
        ] {
            assert_eq!(names_of(&load_with(source, profile)), [""; 0], "{source}");
        }
        let loaded = load_with(
            "import alloc; #[export] fn f() { alloc.finish(alloc.fixed(8)); }",
            profile,
        );
        let names = CNames::build(&validated(&loaded)).alloc;
        assert!(names.fixed_init.is_some() && names.fixed_finish.is_some());
        assert!(names.control.is_some() && names.locals.is_some());
        assert_eq!(names.block, None);
        assert_eq!(names.buffer, None);
        assert_eq!(names.empty_byte, None);
        assert_eq!(names.fixed_alloc, None);

        let loaded = load_with(&all(profile), profile);
        let names = CNames::build(&validated(&loaded)).alloc;
        let hosted = profile == TargetProfile::Hosted;
        for name in [&names.heap_alloc, &names.heap_resize, &names.heap_free] {
            assert_eq!(name.is_some(), hosted);
        }
        assert!(names.fixed_alloc.is_some() && names.block.is_some());
        assert!(names.buffer.is_some());
    }
}

#[test]
fn names_avoid_every_user_identifier() {
    for profile in PROFILES {
        let source = all(profile);
        let preferred = names_of(&load_with(&source, profile));
        assert_eq!(
            preferred.iter().collect::<HashSet<_>>().len(),
            preferred.len()
        );
        let taken: String = preferred
            .iter()
            .enumerate()
            .map(|(index, name)| match index % 4 {
                0 => format!("fn {name}() {{}}\n"),
                1 => format!("extern \"C\" fn {name}();\n"),
                2 => format!("struct S{index} {{ {name}: i32 }}\n"),
                _ => format!("fn f{index}({name}: i32) {{}}\n"),
            })
            .collect();
        let renamed = names_of(&load_with(&format!("{source}\n{taken}"), profile));
        assert_eq!(renamed.len(), preferred.len());
        let both: HashSet<_> = preferred.iter().chain(&renamed).collect();
        assert_eq!(both.len(), 2 * preferred.len(), "{profile:?}");
        assert!(renamed.iter().all(|name| name.len() <= 31), "{renamed:?}");
    }
}

fn panic_message(run: impl FnOnce()) -> String {
    let payload = catch_unwind(AssertUnwindSafe(run)).expect_err("must abort");
    match payload.downcast::<String>() {
        Ok(message) => *message,
        Err(payload) => (*payload.downcast::<&str>().unwrap()).to_owned(),
    }
}

#[test]
fn freestanding_output_stops_when_a_heap_plan_remains() {
    for body in [
        "#[move] struct Holder { heap: alloc.Heap } #[export] fn f() {}",
        "#[export] fn f() { let h = alloc.heap(); }",
    ] {
        let loaded = load_with(&format!("import alloc; {body}"), TargetProfile::Hosted);
        let program = validated(&loaded);
        CodeGenerator::with_profile(&program, TargetProfile::Hosted).generate();
        let message = panic_message(|| {
            CodeGenerator::with_profile(&program, TargetProfile::Freestanding).generate();
        });
        assert!(message.contains("heap allocator"), "{message}");
    }
}

#[test]
fn damaged_plans_stop_before_generation() {
    type Damage = fn(&mut ValidatedProgram<'_>, BodyId, &dyn Fn(&str) -> Span);
    fn facts<'a>(
        program: &'a mut ValidatedProgram<'_>,
        body: BodyId,
    ) -> &'a mut crate::types::BodyAnalysis {
        program.body_mut(None).body_analyses.get_mut(body)
    }
    fn model<'a>(program: &'a mut ValidatedProgram<'_>, body: BodyId) -> &'a mut SemanticModel {
        let crate::types::BodyOwner::Concrete(id) = body.owner() else {
            panic!("concrete body");
        };
        program.body_mut(Some(id))
    }
    let source = "import alloc;
        fn read(x: &[u8]) {}
        fn f(b: &mut alloc.Block) {
            alloc.finish(alloc.fixed(8)); alloc.finish(alloc.fixed(9));
            b.len; b[0]; read(&b); read(&b[0..1]);
        }";
    let damages: &[(&str, Damage)] = &[
        ("missing site", |m, b, at| {
            facts(m, b).fixed_sites.remove(&at("alloc.fixed(8)"));
        }),
        ("site without a call", |m, b, at| {
            let site = facts(m, b).fixed_sites[&at("alloc.fixed(8)")];
            facts(m, b).fixed_sites.insert(at("b.len"), site);
        }),
        ("site of another call", |m, b, at| {
            let site = facts(m, b).fixed_sites[&at("alloc.fixed(8)")];
            facts(m, b).fixed_sites.insert(at("alloc.fixed(9)"), site);
        }),
        ("duplicate call", |m, b, _| {
            let calls = facts(m, b).calls.clone();
            facts(m, b).calls.extend(calls);
        }),
        ("missing length", |m, b, at| {
            facts(m, b).buffer_accesses.remove(&at("b.len"));
        }),
        ("missing element", |m, b, at| {
            facts(m, b).buffer_accesses.remove(&at("b[0]"));
        }),
        ("missing whole range", |m, b, at| {
            facts(m, b).buffer_accesses.remove(&at("&b"));
        }),
        ("missing partial range", |m, b, at| {
            facts(m, b).buffer_accesses.remove(&at("&b[0..1]"));
        }),
        ("length recorded as an element", |m, b, at| {
            facts(m, b)
                .buffer_accesses
                .insert(at("b.len"), BufferAccess::Element);
        }),
        ("element recorded as a length", |m, b, at| {
            facts(m, b)
                .buffer_accesses
                .insert(at("b[0]"), BufferAccess::Length);
        }),
        ("range recorded as an element", |m, b, at| {
            facts(m, b)
                .buffer_accesses
                .insert(at("&b[0..1]"), BufferAccess::Element);
        }),
        ("access without an expression", |m, b, at| {
            facts(m, b)
                .buffer_accesses
                .insert(at("read"), BufferAccess::Length);
        }),
        ("missing bounds check", |m, b, at| {
            let site = at("b[0]");
            model(m, b).bounds_sites.retain(|(span, _)| *span != site);
        }),
        ("bounds check of an array", |m, b, at| {
            let site = at("b[0]");
            let (_, bounds) = model(m, b)
                .bounds_sites
                .iter_mut()
                .find(|b| b.0 == site)
                .unwrap();
            *bounds = BoundsSite::Runtime {
                signed: true,
                length: BoundsLength::Fixed(1),
            };
        }),
        ("duplicate bounds check", |m, b, _| {
            let m = model(m, b);
            let sites = m.bounds_sites.clone();
            m.bounds_sites.extend(sites);
        }),
        ("missing reference", |m, b, _| {
            model(m, b).references.arguments.clear();
        }),
        ("duplicate reference", |m, b, _| {
            let m = model(m, b);
            let arguments = m.references.arguments.clone();
            m.references.arguments.extend(arguments);
        }),
    ];
    for profile in PROFILES {
        let loaded = load_with(source, profile);
        let index = loaded
            .program
            .functions
            .iter()
            .position(|f| f.name.value == "f")
            .unwrap();
        let body = BodyId::Function(crate::types::BodyOwner::Concrete(FunctionId(index)));
        let at = |text: &str| call_at(source, text, 0);
        let intact = validated(&loaded);
        intact.check_alloc_plans();
        let site = intact.fixed_site(body, at("alloc.fixed(9)")).unwrap();
        assert_eq!(site.capacity, 9);
        assert_eq!(intact.fixed_site(body, at("b.len")), None);
        for (label, damage) in damages {
            let mut program = validated(&loaded);
            damage(&mut program, body, &at);
            let message = panic_message(|| program.check_alloc_plans());
            assert!(message.contains("internal error"), "{label}: {message}");
        }
    }
}
