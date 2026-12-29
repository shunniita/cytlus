use super::*;
use crate::TargetProfile;
use crate::ast::{FunctionDef, StructDef};
use crate::iterator_syntax::resolve_modules;
use crate::modules::{InMemoryModuleSource, LoadedProgram};
use crate::validated::{ValidatedProgram, analyze_program_with_sources};
use generic_types::NamedTypeDeclId;

mod access;
mod plans;

const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];
const MAIN: &str = "import std; import alloc;
    #[move] struct Holder { block: alloc.Block, id: i64 }
    #[move] struct Arena { a: alloc.Fixed }
    enum Slot { Empty, Full(Holder) }
    struct Block {}
    fn make<T>(x: T) -> T { return x; }
    fn f(s: Slot, a: Arena) {
        let mut own = alloc.fixed(8);
        match (own.alloc(1)) {
            std.Result::Ok(b) => { own.free(make::<alloc.Block>(b)); },
            std.Result::Err(_) => {}
        }
        alloc.finish(own);
    }";

fn load(profile: TargetProfile) -> LoadedProgram {
    load_with(MAIN, profile)
}

fn load_with(main: &str, profile: TargetProfile) -> LoadedProgram {
    load_files(
        &[("main.cyt", main), ("mem.cyt", "pub fn placeholder() {}")],
        profile,
    )
}

fn load_files(files: &[(&str, &str)], profile: TargetProfile) -> LoadedProgram {
    let mut sources = InMemoryModuleSource::new();
    for (path, content) in files {
        sources.add_file(path, *content);
    }
    resolve_modules("main.cyt", &sources, profile).unwrap().0
}

fn checked(loaded: &LoadedProgram) -> Option<CheckedOperations> {
    Import::resolve(&loaded.program.imports, ModuleId(0), "std").map(|standard_module| {
        CheckedOperations {
            standard_module,
            helper_module: None,
        }
    })
}

fn errors(loaded: &LoadedProgram) -> Vec<(String, Span)> {
    analyze_program_with_sources(
        &loaded.program,
        checked(loaded),
        None,
        Some(&loaded.sources),
        None,
    )
    .err()
    .unwrap_or_default()
    .into_iter()
    .map(|d| (d.message, d.span))
    .collect()
}

fn semantic(loaded: &LoadedProgram) -> SemanticModel {
    analyze_function_instances_with_sources(
        &loaded.program,
        checked(loaded),
        None,
        Some(&loaded.sources),
        None,
        false,
    )
    .unwrap()
    .semantic
}

fn validated(loaded: &LoadedProgram) -> ValidatedProgram<'_> {
    analyze_program_with_sources(
        &loaded.program,
        checked(loaded),
        None,
        Some(&loaded.sources),
        None,
    )
    .unwrap()
}

#[test]
fn bindings_name_the_bundled_declarations_after_instantiation() {
    for profile in PROFILES {
        let loaded = load(profile);
        let module = loaded.bundled_alloc_module.unwrap();
        let model = semantic(&loaded);
        let alloc = model.alloc.as_ref().expect("resolved bindings");
        assert_eq!(alloc.module, module);
        let declared = |id: FunctionId| {
            let function = &loaded.program.functions[id.0];
            assert_eq!(function.module, module);
            function.name.value.as_str()
        };
        let structure = |id: StructId| {
            let NamedTypeDeclId::Struct(index) = model.struct_origins[id.0].declaration else {
                panic!("struct origin");
            };
            let definition = &loaded.program.structs[index];
            assert_eq!(definition.module, module);
            definition.name.value.as_str()
        };
        assert_eq!(structure(alloc.block), "Block");
        assert_eq!(model.enums[alloc.error.0].name, "Error");
        assert_eq!(loaded.program.traits[alloc.allocator.0].module, module);
        assert_eq!(declared(alloc.finish), "finish");
        let mut sources = vec![(&alloc.fixed, "Fixed", "fixed")];
        assert_eq!(alloc.heap.is_some(), profile == TargetProfile::Hosted);
        sources.extend(alloc.heap.iter().map(|heap| (heap, "Heap", "heap")));
        for (source, ty, create) in sources {
            assert_eq!(structure(source.ty), ty);
            assert_eq!(declared(source.create), create);
            assert_eq!(source.operations.map(declared), ["alloc", "resize", "free"]);
            for id in source.operations {
                assert_eq!(
                    model.signatures[id.0].params[0].ty,
                    ResolvedType::Struct(source.ty)
                );
            }
        }
    }
}

#[test]
fn programs_without_the_bundled_module_have_no_bindings() {
    let loaded = load_with(
        "import std; fn make<T>(x: T) -> T { return x; } fn f() { make::<i32>(1); }",
        TargetProfile::Hosted,
    );
    assert_eq!(loaded.bundled_alloc_module, None);
    assert_eq!(semantic(&loaded).alloc, None);
}

#[test]
fn damaged_declarations_stop_at_the_import_with_one_diagnostic() {
    type Damage = fn(&mut Program, ModuleId);
    fn function<'a>(program: &'a mut Program, module: ModuleId, name: &str) -> &'a mut FunctionDef {
        program
            .functions
            .iter_mut()
            .find(|f| f.module == module && f.name.value == name)
            .unwrap()
    }
    fn structure<'a>(program: &'a mut Program, module: ModuleId, name: &str) -> &'a mut StructDef {
        program
            .structs
            .iter_mut()
            .find(|s| s.module == module && s.name.value == name)
            .unwrap()
    }
    let damages: &[(&str, Damage)] = &[
        ("missing Block", |p, m| {
            p.structs
                .retain(|s| s.module != m || s.name.value != "Block")
        }),
        ("missing Fixed", |p, m| {
            p.structs
                .retain(|s| s.module != m || s.name.value != "Fixed")
        }),
        ("missing Error", |p, m| p.enums.retain(|e| e.module != m)),
        ("missing trait", |p, m| p.traits.retain(|t| t.module != m)),
        ("missing finish", |p, m| {
            function(p, m, "finish").name.value = "renamed".into()
        }),
        ("missing operation", |p, m| {
            function(p, m, "resize").name.value = "renamed".into()
        }),
        ("duplicate Block", |p, m| {
            let copy = structure(p, m, "Block").clone();
            p.structs.push(copy);
        }),
        ("duplicate fixed", |p, m| {
            let copy = function(p, m, "fixed").clone();
            p.functions.push(copy);
        }),
        ("duplicate Error", |p, m| {
            let copy = p.enums.iter().find(|e| e.module == m).unwrap().clone();
            p.enums.push(copy);
        }),
        ("private Block", |p, m| {
            structure(p, m, "Block").public = None
        }),
        ("copyable Fixed", |p, m| {
            structure(p, m, "Fixed").move_span = None
        }),
        ("private fixed", |p, m| {
            function(p, m, "fixed").public = None
        }),
        ("private trait", |p, m| {
            p.traits.iter_mut().find(|t| t.module == m).unwrap().public = None
        }),
        ("extra variant", |p, m| {
            let error = p.enums.iter_mut().find(|e| e.module == m).unwrap();
            let mut extra = error.variants[0].clone();
            extra.name.value = "Other".into();
            error.variants.push(extra);
        }),
        ("finish by reference", |p, m| {
            let borrowed = function(p, m, "resize").params[0].param_type.clone();
            let TypeSyntax::Reference { .. } = &borrowed else {
                panic!("receiver is a reference");
            };
            function(p, m, "finish").params[0].param_type = borrowed;
        }),
        ("fixed returns nothing", |p, m| {
            let fixed = function(p, m, "fixed");
            fixed.return_type = None;
            fixed.body.statements.clear();
        }),
        ("block by value in the trait and impl", |p, m| {
            let block = function(p, m, "free").params[1].param_type.clone();
            for f in p.functions.iter_mut() {
                if f.module == m && f.name.value == "resize" {
                    f.params[1].param_type = block.clone();
                }
            }
            let definition = p.traits.iter_mut().find(|t| t.module == m).unwrap();
            definition.signatures[1].params[1].param_type = block;
        }),
    ];
    let hosted: &[(&str, Damage)] = &[
        ("missing Heap", |p, m| {
            p.structs
                .retain(|s| s.module != m || s.name.value != "Heap")
        }),
        ("missing heap", |p, m| {
            function(p, m, "heap").name.value = "renamed".into()
        }),
    ];
    for profile in PROFILES {
        let intact = load(profile);
        assert_eq!(errors(&intact), [], "{profile:?}");
        let module = intact.bundled_alloc_module.unwrap();
        let at = MAIN.find("alloc;").unwrap();
        let hosted = hosted.iter().filter(|_| profile == TargetProfile::Hosted);
        for (name, damage) in damages.iter().chain(hosted) {
            let mut loaded = load(profile);
            damage(&mut loaded.program, module);
            assert_eq!(
                errors(&loaded),
                [(INCONSISTENT.to_owned(), Span::new(at, at + 5))],
                "{profile:?} {name}"
            );
        }
    }
}

#[test]
fn user_errors_do_not_look_like_damaged_declarations() {
    for source in [
        "import alloc; impl alloc.Allocator for alloc.Fixed {}",
        "import alloc; fn f() { missing(); }",
        "import alloc; struct S { x: Missing } fn f(s: S) {}",
    ] {
        let errors = errors(&load_with(source, TargetProfile::Hosted));
        assert!(!errors.is_empty(), "{source}");
        assert!(
            errors.iter().all(|(message, _)| message != INCONSISTENT),
            "{errors:?}"
        );
    }
}

#[test]
fn protection_follows_the_module_through_another_import_name() {
    for (body, rejected) in [
        ("let b = mem.Block {};", true),
        ("let mem.Fixed {} = mem.fixed(1);", true),
        ("let a = mem.fixed(1); a.top;", true),
        ("let a = mem.fixed(1); mem.finish(a);", false),
    ] {
        let mut loaded = load_with(
            &format!("import std; import alloc; import mem; fn f() {{ {body} }}"),
            TargetProfile::Hosted,
        );
        let alloc = loaded.bundled_alloc_module.unwrap();
        let import = loaded
            .program
            .imports
            .iter_mut()
            .find(|i| i.name.value == "mem")
            .unwrap();
        import.target_module = alloc;
        let errors = errors(&loaded);
        assert_eq!(errors.len(), usize::from(rejected), "{body}: {errors:?}");
        assert!(
            errors
                .iter()
                .all(|(message, _)| message.starts_with("`alloc.")),
            "{errors:?}"
        );
    }
}

#[test]
fn size_lower_bounds_match_the_generated_representation_and_propagate() {
    let limit = OBJECT_SIZE_LIMIT;
    for profile in PROFILES {
        let heap = (profile == TargetProfile::Hosted).then_some(("heap: alloc.Heap", 1));
        for (field, size) in [("block: alloc.Block", 18), ("fixed: alloc.Fixed", 1)]
            .into_iter()
            .chain(heap)
        {
            let overhead = 8;
            for (padding, accepted) in [
                (limit - overhead - size, true),
                (limit - overhead - size + 1, false),
            ] {
                let source = format!(
                    "import alloc; #[move] struct Inner {{ {field} }}
                     enum Outer {{ Empty, Full(Inner, [u8; {padding}]) }}
                     fn f(x: Outer) {{}}"
                );
                let errors = errors(&load_with(&source, profile));
                let expected = if accepted {
                    Vec::new()
                } else {
                    vec![object_size_diagnostic(Span::new(0, 0)).message.clone()]
                };
                let messages: Vec<_> = errors.into_iter().map(|(message, _)| message).collect();
                assert_eq!(messages, expected, "{profile:?} {field} {padding}");
            }
        }
        let arrays = [
            "import alloc; fn f(x: [alloc.Block; 2]) {}",
            "import alloc; #[move] struct S { b: alloc.Block } fn f(x: [S; 2]) {}",
        ];
        for source in arrays {
            let errors = errors(&load_with(source, profile));
            assert_eq!(errors.len(), 1, "{errors:?}");
            assert!(errors[0].0.contains("move"), "{errors:?}");
        }
    }
}

/// 具体化した本体と汎用宣言の本体ごとに、`fixed` の呼び出しと固定領域の対応を返します。
fn fixed_sites(loaded: &LoadedProgram) -> Vec<(crate::types::BodyId, Span, FixedSite)> {
    let model = semantic(loaded);
    let fixed = model.alloc.as_ref().unwrap().fixed.create;
    let mut sites: Vec<_> = model
        .body_analyses
        .direct_calls()
        .filter(|&(_, _, target)| target == fixed)
        .map(|(body, call, _)| (body, call, model.fixed_site(body, call).unwrap()))
        .collect();
    sites.sort_by_key(|(_, call, _)| call.start);
    sites
}

fn call_at(source: &str, call: &str, index: usize) -> Span {
    let (start, _) = source.match_indices(call).nth(index).unwrap();
    Span::new(start, start + call.len())
}

#[test]
fn capacities_are_recorded_without_other_constants() {
    let constants = "const N: u8 = 3; const fn twice(n: u64) -> u64 { return n * 2; }";
    for profile in PROFILES {
        for (declarations, argument, capacity) in [
            ("", "1", 1),
            ("", "64", 64),
            ("", "0x10", 16),
            ("", "8 * 4", 32),
            ("", "9223372036854775807", i64::MAX as u64),
            ("", "9223372036854775806u64 + 1", i64::MAX as u64),
            (constants, "N", 3),
            (constants, "twice(2147483648) + 1", (1 << 32) + 1),
        ] {
            let call = format!("alloc.fixed({argument})");
            let source =
                format!("import alloc; {declarations} fn unused() {{ alloc.finish({call}); }}");
            let loaded = load_with(&source, profile);
            assert_eq!(
                loaded.program.const_syntax.is_some(),
                !declarations.is_empty()
            );
            let at = call_at(&source, &call, 0);
            let site = FixedSite {
                module: ModuleId(0),
                source: at,
                owner: None,
                capacity,
            };
            let sites: Vec<_> = fixed_sites(&loaded)
                .into_iter()
                .map(|(_, call, site)| (call, site))
                .collect();
            assert_eq!(sites, [(at, site)], "{profile:?} {argument}");
        }
    }
}

#[test]
fn instances_share_the_site_of_their_source_position() {
    use crate::types::{BodyId, BodyOwner};
    let source = "import alloc;
        fn make<T>(x: T) { alloc.finish(alloc.fixed(8)); alloc.finish(alloc.fixed(8)); }
        fn nested<T>(x: T) { let g = fn() -> Unit { alloc.finish(alloc.fixed(8)); }; g(); }
        fn f() { make(1); make(true); nested(1); nested(true); }";
    for profile in PROFILES {
        let sites = fixed_sites(&load_with(source, profile));
        for index in 0..3 {
            let at = call_at(source, "alloc.fixed(8)", index);
            let bodies: Vec<_> = sites
                .iter()
                .filter(|(_, call, _)| *call == at)
                .map(|(body, _, site)| {
                    let expected = FixedSite {
                        module: ModuleId(0),
                        source: at,
                        owner: None,
                        capacity: 8,
                    };
                    assert_eq!(*site, expected);
                    assert_eq!(matches!(body, BodyId::Literal { .. }), index == 2);
                    *body
                })
                .collect();
            let concrete: HashSet<_> = bodies
                .iter()
                .filter(|body| matches!(body.owner(), BodyOwner::Concrete(_)))
                .collect();
            assert_eq!(concrete.len(), 2, "{profile:?} {index}: {bodies:?}");
        }
    }
}

#[test]
fn capacities_follow_the_module_and_not_the_import_name() {
    let mut loaded = load_with(
        "import alloc; import mem; fn f() { alloc.finish(mem.fixed(0)); }",
        TargetProfile::Hosted,
    );
    let alloc = loaded.bundled_alloc_module.unwrap();
    let import = loaded
        .program
        .imports
        .iter_mut()
        .find(|i| i.name.value == "mem")
        .unwrap();
    import.target_module = alloc;
    let errors = errors(&loaded);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].0, "a fixed allocator cannot have zero capacity");
}
