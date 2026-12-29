use super::*;
use crate::TargetProfile;
use crate::diagnostic::Diagnostic as Reported;
use crate::modules::{BundledStd, InMemoryModuleSource, LoadedProgram, resolve_with_test_array};
use crate::validated::{ValidatedProgram, analyze_loaded};

#[path = "access_tests.rs"]
mod access;
#[path = "conflict_tests.rs"]
mod conflict;
#[path = "element_tests.rs"]
mod element;
#[path = "fixed_tests.rs"]
mod fixed;
#[path = "foreach_tests.rs"]
mod foreach;
#[path = "needs_tests.rs"]
mod needs;
#[path = "ownership_tests.rs"]
mod ownership;

const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];
const ARRAY: &str = include_str!("../../stdlib/array.cyt");
const HEAP: &str = include_str!("../../stdlib/array_heap.cyt");
/// 同梱モジュールの非公開関数を、試験の入力から到達できるようにします。
const TOUCH: &str = "
    pub fn touch<T: Copy>(a: &mut Source<T>, xs: &mut Array<T>, value: T) {
        check(&a, &xs, 0);
        resize(&mut xs, 1);
        append(&mut xs, value);
        truncate(&mut xs, 0);
    }";

fn load_from(
    main: &str,
    array: [&str; 2],
    profile: TargetProfile,
) -> (LoadedProgram, Option<BundledStd>) {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", main);
    resolve_with_test_array("main.cyt", &sources, profile, array).unwrap()
}

fn errors_from(main: &str, array: [&str; 2], profile: TargetProfile) -> Vec<Reported> {
    let (mut loaded, std) = load_from(main, array, profile);
    analyze_loaded(&mut loaded, std).err().unwrap_or_default()
}

fn errors(main: &str, profile: TargetProfile) -> Vec<Reported> {
    errors_from(main, [ARRAY, HEAP], profile)
}

fn with_program(main: &str, profile: TargetProfile, check: impl FnOnce(&ValidatedProgram<'_>)) {
    let array = format!("{ARRAY}{TOUCH}");
    let (mut loaded, std) = load_from(main, [&array, HEAP], profile);
    let validated = analyze_loaded(&mut loaded, std).unwrap_or_else(|e| panic!("{main}: {e:?}"));
    check(&validated);
}

fn with_declarations(
    main: &str,
    profile: TargetProfile,
    check: impl FnOnce(&Program, &ResolvedGlobals, &[NamedTypeId]),
) {
    let (mut loaded, std) = load_from(main, [ARRAY, HEAP], profile);
    let (checked, formats) = std
        .map(|std| crate::attach_helpers(&mut loaded, std))
        .unzip();
    let facts = const_eval::prepare_with_sources(&loaded.program, Some(&loaded.sources));
    let (_, inputs, diagnostics, _) = generic_types::type_declaration_bodies(
        &loaded.program,
        checked,
        &facts.facts,
        iterator_for::Checking::new(Some(&loaded.sources), None, formats.as_ref()),
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    check(&loaded.program, &inputs.globals, &inputs.order);
}

/// 9つの操作のすべてに `T` で到達する関数です。
fn cycle(profile: TargetProfile) -> String {
    let heap = match profile {
        TargetProfile::Hosted => "array.finish(array.heap::<T>());",
        TargetProfile::Freestanding => "",
    };
    format!(
        "import array; import alloc; import std;
        fn run<T: Copy>(a: &mut array.Source<T>, v: T) -> std.Result<Unit, alloc.Error> {{
            let mut xs = array.create(&mut a, 0)?;
            array.touch(&mut a, &mut xs, v);
            array.free(&mut a, xs);
            return std.Result::<Unit, alloc.Error>::Ok(());
        }}
        fn cycle<T: Copy>(v: T) {{
            let mut a = array.fixed::<T>(4);
            run(&mut a, v);
            array.finish(a);
            {heap}
        }}"
    )
}

#[test]
fn every_operation_is_tied_to_its_leaf_and_element_type() {
    for profile in PROFILES {
        let main = format!(
            "{} fn main() {{ let q: [u8; 3] = [1, 2, 3]; cycle(1); cycle(()); cycle(q); }}",
            cycle(profile)
        );
        with_program(&main, profile, |program| {
            use ArrayLeaf::*;
            let mut found: Vec<_> = program
                .defined_functions()
                .filter_map(|(id, function)| {
                    let (leaf, element) = program.array_leaf(id)?;
                    Some((leaf, element.clone(), function.name.value.clone()))
                })
                .collect();
            let named = [
                (Fixed, "fixed"),
                (Heap, "heap"),
                (Finish, "finish"),
                (Create, "create"),
                (Check, "check"),
                (Resize, "resize"),
                (Append, "append"),
                (Truncate, "truncate"),
                (Free, "free"),
            ];
            let elements = [
                primitive_type("i32").unwrap(),
                ResolvedType::Unit,
                ResolvedType::Array {
                    element: Box::new(primitive_type("u8").unwrap()),
                    length: 3,
                },
            ];
            for (leaf, name) in named {
                if leaf == Heap && profile == TargetProfile::Freestanding {
                    continue;
                }
                for element in &elements {
                    let at = found
                        .iter()
                        .position(|entry| (entry.0, &entry.1) == (leaf, element))
                        .unwrap_or_else(|| panic!("{profile:?}: {leaf:?} of {element:?}"));
                    assert_eq!(found.remove(at).2, name);
                }
            }
            assert_eq!(found, [], "no other function is a leaf");
        });
    }
}

#[test]
fn leaves_and_types_follow_the_bundled_ids_and_not_the_spelling() {
    let main = "import array;
        #[move] struct Array<T> { element: T } #[move] struct Source<T> { element: T }
        fn finish<T: Copy>(a: Source<T>) {} fn heap() {} fn check<T: Copy>(x: T) {}
        fn main() { finish(Source::<i32> { element: 1 }); heap(); check(1);
            let xs = Array::<i32> { element: 2 }; xs; }";
    for profile in PROFILES {
        with_program(main, profile, |program| {
            assert!(
                program
                    .defined_functions()
                    .all(|(id, _)| program.array_leaf(id).is_none())
            );
        });
        with_declarations(main, profile, |_, globals, _| {
            // 同梱モジュール自身の宣言は型仮引数だけを要素に持つ。
            let elements: Vec<_> = (0..globals.structs.len())
                .filter_map(|id| Some(globals.array_type(StructId(id))?.1))
                .collect();
            assert!(!elements.contains(&&primitive_type("i32").unwrap()));
        });
    }
}

#[test]
fn type_instances_give_their_kind_and_element_in_generic_declarations_too() {
    let main = "import array; struct Bag<T> { xs: array.Array<T> }
        fn f<U, T: Copy>(a: &array.Source<T>, b: &Bag<T>, u: U) {}
        fn g(xs: &array.Array<str>) {} fn main() {}";
    for profile in PROFILES {
        with_declarations(main, profile, |program, globals, _| {
            let f = FunctionId(
                program
                    .functions
                    .iter()
                    .position(|f| f.name.value == "f")
                    .unwrap(),
            );
            let parameter = ResolvedType::OpaqueParameter {
                declaration: f,
                index: 1,
            };
            let types: Vec<_> = (0..globals.structs.len())
                .filter_map(|id| globals.array_type(StructId(id)))
                .collect();
            for expected in [
                (ArrayType::Source, &parameter),
                (ArrayType::Array, &parameter),
                (ArrayType::Array, &ResolvedType::Str),
            ] {
                assert!(types.contains(&expected), "{expected:?}: {types:?}");
            }
        });
    }
}

#[test]
fn broken_declarations_stop_at_the_import_with_one_diagnostic() {
    let main = "import array; fn f(xs: &array.Array<i32>) { array.missing(&xs); } fn main() {}";
    let edits = [
        ("#[move] pub struct Array<T>", "pub struct Array<T>"),
        ("#[move] pub struct Array<T>", "#[move] struct Array<T>"),
        ("Array<T> { element: T }", "Array<T> { item: T }"),
        ("Array<T> { element: T }", "Array<T> { element: i64 }"),
        (
            "Array<T> { element: T }",
            "Array<T> { element: T, len: i64 }",
        ),
        ("Source<T> { element: T }", "Source<T, U> { element: T }"),
        ("pub fn create<T: Copy>", "pub fn create<T>"),
        ("pub fn create<T: Copy>", "pub fn create<T: Eq>"),
        ("pub fn create<T: Copy>", "pub fn create<T: Copy + Eq>"),
        ("pub fn create<T: Copy>", "fn create<T: Copy>"),
        ("fn check<T: Copy>", "pub fn check<T: Copy>"),
        ("fn check<T: Copy>", "fn checks<T: Copy>"),
        (
            "fn truncate<T: Copy>(xs: &mut",
            "fn truncate<T: Copy>(xs: &",
        ),
        (
            "pub fn fixed<T: Copy>(n: i64)",
            "pub fn fixed<T: Copy>(n: i32)",
        ),
        ("import std;", "import std; fn free() {}"),
        ("pub fn reserve<T: Copy>", "fn reserve<T: Copy>"),
        ("pub fn push<T: Copy>", "pub fn push_back<T: Copy>"),
        ("pub fn pop<T: Copy>", "fn pop<T: Copy>"),
        ("pub fn clear<T: Copy>", "pub fn clear<T: Copy + Eq>"),
        (
            "pub fn clear<T: Copy>(xs: &mut Array<T>)",
            "pub fn clear<T: Copy>(xs: &mut Array<T>, len: i64)",
        ),
        ("import std;", "import std; trait Copy {}"),
    ];
    let broken = edits.map(|(from, to)| {
        assert_eq!(ARRAY.matches(from).count(), 1, "{from}");
        ARRAY.replace(from, to)
    });
    let absent = [
        "",
        "pub fn value() -> i32 { return 1; }",
        "struct Array<T> { x: T }",
    ];
    for profile in PROFILES {
        for source in broken.iter().map(String::as_str).chain(absent) {
            assert_eq!(
                errors_from(main, [source, HEAP], profile),
                [Reported::new(
                    "internal error: inconsistent bundled array declarations",
                    Span::new(7, 12)
                )],
                "{profile:?}: {source}"
            );
        }
    }
    // `heap` を使わない入力でも、hosted では宣言の欠落を見逃さない。
    assert_eq!(
        errors_from(main, [ARRAY, ""], TargetProfile::Hosted),
        [Reported::new(
            "internal error: inconsistent bundled array declarations",
            Span::new(7, 12)
        )]
    );
    let wrong_heap = HEAP
        .replace("Source<T>", "i32")
        .replace("absent::<T>()", "1");
    assert_eq!(
        errors_from(main, [ARRAY, &wrong_heap], TargetProfile::Hosted).len(),
        1
    );
}

#[test]
fn sizes_come_from_the_representation_and_not_from_the_element() {
    let main = "import array;
        struct Holder { xs: array.Array<[u8; 1000]>, n: i64 }
        struct Outer { a: array.Source<[u8; 1000]>, holder: Holder }
        struct Wide { xs: array.Array<[u8; 9223372036854775807]> }
        fn main() {}";
    for profile in PROFILES {
        with_declarations(main, profile, |program, globals, order| {
            let moves = moves::MoveKinds::of(program, &globals.structs, &globals.enums);
            let (sizes, violations) = measure_named_sizes(globals, order);
            assert!(violations.is_empty());
            for index in 0..globals.structs.len() {
                let id = StructId(index);
                let ty = ResolvedType::Struct(id);
                let expected = match (globals.array_type(id), globals.structs[index].name.as_str())
                {
                    (Some((ArrayType::Array, _)), _) => 18,
                    (Some((ArrayType::Source, _)), _) => 1,
                    (None, "Holder") => 26,
                    (None, "Outer") => 27,
                    (None, "Wide") => 18,
                    _ => continue,
                };
                assert_eq!(object_size_lower_bound(&ty, &sizes), expected, "{ty:?}");
                assert!(moves.contains_move(&ty));
            }
        });
    }
}

#[test]
fn an_oversized_element_is_still_reported_by_itself() {
    let main = "import array; fn f(xs: &array.Array<[u16; 9223372036854775807]>) {} fn main() {}";
    for profile in PROFILES {
        let found = errors(main, profile);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].message.starts_with("object size exceeds"));
    }
}

#[test]
fn a_struct_cannot_be_its_own_element() {
    for (declaration, marked) in [
        ("struct Node { kids: array.Array<Node>, n: i32 }", "kids"),
        ("struct Node { from: array.Source<Node> }", "from"),
        (
            "enum Tree { Leaf, Kids(array.Array<Tree>) }",
            "array.Array<Tree>",
        ),
    ] {
        let main = format!("import array; {declaration} fn main() {{}}");
        let start = main.find(marked).unwrap();
        for profile in PROFILES {
            assert_eq!(
                errors(&main, profile),
                [Reported::new(
                    "recursive value containment gives this structure an infinite size",
                    Span::new(start, start + marked.len())
                )],
                "{main}"
            );
        }
    }
}

#[test]
fn operations_infer_the_element_from_the_source_and_reject_a_mismatch() {
    let functions = "import array; import alloc; import std;
        fn shared<T: Copy>(a: &mut array.Source<T>, n: i64) -> std.Result<array.Array<T>, alloc.Error> {
            return array.create(&mut a, n);
        }
        fn forward(a: &mut array.Source<f64>) -> std.Result<array.Array<f64>, alloc.Error> {
            return shared(&mut a, 2);
        }
        fn main() {}";
    let mismatch = format!(
        "{functions} fn f(a: &mut array.Source<f64>, xs: array.Array<i32>) {{ array.free(&mut a, xs); }}"
    );
    for profile in PROFILES {
        assert_eq!(errors(functions, profile), []);
        let found = errors(&mismatch, profile);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(
            found[0].message,
            "conflicting types for type parameter `T` of `free`: `f64` from argument 1, `i32` from argument 2"
        );
    }
}

#[test]
fn concrete_signatures_are_checked_against_the_declared_operation() {
    let main = "import array; import alloc; import std;
        fn f() -> std.Result<Unit, alloc.Error> {
            let mut a = array.fixed::<i32>(4);
            let mut xs = array.create(&mut a, 0)?;
            array.reserve(&mut a, &mut xs, 1)?;
            array.push(&mut a, &mut xs, 1)?;
            array.pop(&mut xs);
            array.clear(&mut xs);
            array.free(&mut a, xs);
            array.finish(a);
            return std.Result::<Unit, alloc.Error>::Ok(());
        }
        fn main() {}";
    for profile in PROFILES {
        with_declarations(main, profile, |_, globals, _| {
            let bindings = globals.array.as_ref().unwrap();
            let mut checked = 0;
            for call in globals.source_types.calls.values() {
                let key = InstanceKey {
                    declaration: call.target,
                    arguments: call.type_arguments.clone(),
                };
                if bindings.operations.iter().all(|(_, id)| *id != call.target) {
                    continue;
                }
                checked += 1;
                assert!(bindings.valid_instance(&key, &call.signature, globals));
                let mut wrong = call.signature.clone();
                wrong.return_type = primitive_type("i8").unwrap();
                assert!(!bindings.valid_instance(&key, &wrong, globals));
                let mut wrong = call.signature.clone();
                wrong.params.pop();
                assert!(!bindings.valid_instance(&key, &wrong, globals));
                for arguments in [vec![], vec![primitive_type("i64").unwrap()]] {
                    let wrong = InstanceKey {
                        arguments,
                        ..key.clone()
                    };
                    assert!(!bindings.valid_instance(&wrong, &call.signature, globals));
                }
                // 要素型の誤りで Unknown になった署名は、ここでは宣言の食い違いにしない。
                let mut poisoned = call.signature.clone();
                poisoned.return_type = ResolvedType::Unknown;
                assert!(bindings.valid_instance(&key, &poisoned, globals));
            }
            // この関数の8件と、`reserve`・`push`・`pop`・`clear` の本体にある7件。
            assert_eq!(checked, 15);
        });
    }
}

#[test]
fn placeholder_bodies_are_never_emitted() {
    let array = format!("{ARRAY}{TOUCH}");
    let compile = |main: &str, profile| {
        let (loaded, std) = load_from(main, [&array, HEAP], profile);
        crate::compile_loaded(loaded, std, profile, true).unwrap()
    };
    let unused = "fn dead(xs: array.Array<i32>, a: array.Source<i32>) {} fn main() {}";
    let touch = "fn main() { let mut a = array.fixed::<i32>(4);
        match (array.create(&mut a, 1)) {
            std.Result::Ok(xs) => { let mut ys = xs; array.touch(&mut a, &mut ys, 1); array.free(&mut a, ys); },
            std.Result::Err(_) => {}
        } array.finish(a); }";
    for profile in PROFILES {
        assert_eq!(
            compile(&format!("import array; {unused}"), profile),
            compile("import array; fn main() {}", profile)
        );
        let c = compile(&format!("import array; import std; {touch}"), profile);
        assert!(!c.contains("absent") && !c.contains("capacity == 0"), "{c}");
    }
}

#[test]
fn an_error_in_the_element_is_not_reported_as_an_inconsistent_declaration() {
    let elements = [
        ("struct Bad { x: Bad }", "Bad"),
        ("struct Bad { x: missing.Type }", "Bad"),
        ("struct Bad { x: [i64; 9223372036854775807] }", "Bad"),
        ("struct Bad<T> { x: [T; 0] }", "Bad<i32>"),
        ("struct Bad<T> { x: Bad<[T; 2]> }", "Bad<i32>"),
        ("#[move] struct Bad { x: i32 }", "Bad"),
        (
            "#[move] struct Inner { x: i32 } struct Bad { x: [Inner; 2] }",
            "Bad",
        ),
        ("", "missing"),
        ("", "array.Array<i32>"),
    ];
    for (declaration, element) in elements {
        let main = format!(
            "import array; import alloc; import std; {declaration}
            fn run<T: Copy>(a: &mut array.Source<T>) -> std.Result<Unit, alloc.Error> {{
                let xs = array.create(&mut a, 1)?;
                array.free(&mut a, xs);
                return std.Result::<Unit, alloc.Error>::Ok(());
            }}
            fn main() {{ let mut a = array.fixed::<{element}>(4); run(&mut a); array.finish(a); }}"
        );
        for profile in PROFILES {
            let found = errors(&main, profile);
            assert!(!found.is_empty(), "{main}");
            assert!(
                found
                    .iter()
                    .all(|error| !error.message.contains("internal")),
                "{main}: {found:?}"
            );
        }
    }
}
