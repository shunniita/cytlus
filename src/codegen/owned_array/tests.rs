use super::super::allocator::tests::{check_c, undefined_symbols};
use super::*;
use crate::TargetProfile::{self, Freestanding, Hosted};

const PROFILES: [TargetProfile; 2] = [Hosted, Freestanding];

fn with_generator<T>(
    source: &str,
    profile: TargetProfile,
    run: impl FnOnce(&mut CodeGenerator<'_>) -> T,
) -> T {
    let mut files = crate::modules::InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    let array = [
        include_str!("../../stdlib/array.cyt"),
        include_str!("../../stdlib/array_heap.cyt"),
    ];
    let (loaded, std) = crate::modules::resolve_with_test_array("main.cyt", &files, profile, array)
        .unwrap_or_else(|failure| panic!("{source}: {:?}", failure.diagnostics));
    crate::compile_loaded_with(loaded, std, profile, true, run)
        .unwrap_or_else(|failure| panic!("{source}: {:?}", failure.diagnostics))
}

fn generate(source: &str, profile: TargetProfile) -> String {
    with_generator(source, profile, |generator| generator.generate())
}

/// 要素型 `i32` の生成名を、試験用の C が使うマクロと型名へ結び付けます。
fn bindings(generator: &CodeGenerator<'_>) -> String {
    let element = ResolvedType::Int {
        width: crate::types::IntWidth::W32,
        signed: true,
    };
    let (members, buffer) = (generator.array_member_names(), generator.buffer_members());
    let mut lines: Vec<_> = [
        ("DATA", &buffer.data),
        ("LEN", &buffer.len),
        ("CONTROL", &members.control),
        ("BASE", &members.base),
        ("CAPACITY", &members.capacity),
        ("ACTIVE", &members.active),
        ("LIVE", &members.live),
    ]
    .iter()
    .map(|(name, value)| format!("#define {name} {value}"))
    .collect();
    let array = |ty: &ResolvedType| {
        matches!(ty, ResolvedType::Struct(id)
            if generator.validated.array_type(*id) == Some((ArrayType::Array, &element)))
    };
    for (id, function) in generator.validated.defined_functions() {
        let mut parameters = generator.validated.function_signature(id).params.iter();
        if generator.validated.is_instance(id)
            && generator.keep_set.keeps_function(id)
            && ["reserve", "push", "clear"].contains(&function.name.value.as_str())
            && parameters.any(|parameter| array(&parameter.ty))
        {
            let name = generator.names.function_c_name(id);
            lines.push(format!("#define ARRAY_{} {name}", function.name.value));
            if function.name.value == "push" {
                let signature = generator.format_signature(id, &function.params);
                let (before, _) = signature.split_once(&format!(" {name}(")).unwrap();
                let result = before.strip_prefix("static ").unwrap();
                lines.push(format!("typedef {result} StepResult;"));
            }
        }
        let Some((leaf, of)) = generator.validated.array_leaf(id) else {
            continue;
        };
        if *of != element || !generator.keep_set.keeps_function(id) {
            continue;
        }
        let name = generator.names.function_c_name(id);
        lines.push(format!("#define ARRAY_{leaf:?} {name}"));
        if leaf == ArrayLeaf::Create {
            let signature = generator.format_signature(id, &function.params);
            let (before, _) = signature.split_once(&format!(" {name}(")).unwrap();
            let result = before.strip_prefix("static ").unwrap();
            lines.push(format!("typedef {result} CreateResult;"));
        }
    }
    for (name, kind) in [("Source", ArrayType::Source), ("Array", ArrayType::Array)] {
        lines.push(format!(
            "typedef {} {name}Value;",
            generator.array_c_name(kind, &element)
        ));
    }
    let control = generator.array_control(&element);
    let sites = generator.names.owned_array.sites.iter();
    let regions: Vec<_> = sites.map(|site| format!("&{}", site.control)).collect();
    lines.push(format!("typedef {control} Control;"));
    lines.push(format!("#define FIXED {}", i32::from(!regions.is_empty())));
    if !regions.is_empty() {
        lines.push(format!(
            "static Control *const regions[] = {{ {} }};",
            regions.join(", ")
        ));
    }
    if let Some(empty) = &generator.array_element_names(&element).empty {
        lines.push(format!("#define EMPTY {empty}"));
    }
    lines.join("\n")
}

/// 生成 C と試験用の C を1つの翻訳単位にします。`overrides` は標準ヘッダーの後に置きます。
fn harnessed(source: &str, profile: TargetProfile, overrides: &str, harness: &str) -> String {
    let c = with_generator(source, profile, |generator| {
        let c = generator.generate();
        format!("{c}\n{}\n{SUPPORT}\n{harness}", bindings(generator))
    });
    with_headers(profile, overrides, &c)
}

fn with_headers(profile: TargetProfile, overrides: &str, c: &str) -> String {
    format!(
        "#include <setjmp.h>\n#include <stdbool.h>\n#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n{overrides}\n#define HOSTED {}\n#define abort harness_abort\nvoid harness_abort(void);\n{c}\n",
        i32::from(profile == Hosted)
    )
}

const SUPPORT: &str = include_str!("support.c");
const SESSION: &str = "import array; import alloc; import std;
    fn cycle(a: &mut array.Source<i32>, n: i64) -> std.Result<Unit, alloc.Error> {
        let xs = array.create(&mut a, n)?;
        array.free(&mut a, xs);
        return std.Result::<Unit, alloc.Error>::Ok(());
    }";

#[test]
fn fixed_regions_follow_the_life_cycle_and_failures_change_nothing() {
    let source = format!(
        "{SESSION} #[export] fn f(n: i64) {{
            let mut a = array.fixed::<i32>(4); cycle(&mut a, n); array.finish(a);
            let mut b = array.fixed::<i32>(4); cycle(&mut b, n); array.finish(b);
        }}"
    );
    for profile in PROFILES {
        let c = harnessed(&source, profile, "", include_str!("fixed.c"));
        check_c("array-fixed", &c, profile, true);
    }
}

#[test]
fn the_heap_is_called_only_for_positive_capacities_that_fit() {
    let heap = "let mut h = array.heap::<i32>(); cycle(&mut h, n); array.finish(h);";
    let fixed = "let mut a = array.fixed::<i32>(4); cycle(&mut a, n); array.finish(a);";
    for (label, body) in [
        ("heap", heap.to_owned()),
        ("both", format!("{heap} {fixed}")),
    ] {
        let source = format!("{SESSION} #[export] fn f(n: i64) {{ {body} }}");
        for (width, narrow) in [
            ("wide", ""),
            ("narrow", "#undef SIZE_MAX\n#define SIZE_MAX UINT32_MAX\n"),
        ] {
            let overrides = format!("{narrow}{}", include_str!("recorder.c"));
            let c = harnessed(&source, Hosted, &overrides, include_str!("heap.c"));
            check_c(&format!("array-{label}-{width}"), &c, Hosted, true);
        }
    }
}

#[test]
fn growth_doubles_then_fits_and_failures_keep_every_element() {
    let source = "import array; import alloc; import std;
        fn cycle(a: &mut array.Source<i32>) -> std.Result<Unit, alloc.Error> {
            let mut xs = array.create(&mut a, 0)?;
            defer array.free(&mut a, xs);
            array.reserve(&mut a, &mut xs, 1)?;
            array.push(&mut a, &mut xs, 1)?;
            array.clear(&mut xs);
            return std.Result::<Unit, alloc.Error>::Ok(());
        }";
    let fixed = "#[export] fn f() {
        let mut a = array.fixed::<i32>(10); cycle(&mut a); array.finish(a);
        let mut b = array.fixed::<i32>(1023); cycle(&mut b); array.finish(b);
        let mut c = array.fixed::<i32>(1024); cycle(&mut c); array.finish(c);
    }";
    let heap =
        "#[export] fn g() { let mut h = array.heap::<i32>(); cycle(&mut h); array.finish(h); }";
    for profile in PROFILES {
        let source = format!("{source} {fixed}");
        let c = harnessed(&source, profile, "", include_str!("growth.c"));
        check_c("array-growth-fixed", &c, profile, true);
    }
    for (label, body) in [
        ("heap", heap.to_owned()),
        ("both", format!("{fixed} {heap}")),
    ] {
        let recorder = format!("#define HEAP 1\n{}", include_str!("recorder.c"));
        let source = format!("{source} {body}");
        let c = harnessed(&source, Hosted, &recorder, include_str!("growth.c"));
        check_c(&format!("array-growth-{label}"), &c, Hosted, true);
    }
}

#[test]
fn a_loop_copies_only_the_array_value() {
    let source = "import array; import std;
        fn sum(xs: &array.Array<i32>) -> i32 { let mut n = 0; for x in xs { n = x; } return n; }
        #[export] fn f() {
            let mut a = array.fixed::<i32>(4);
            match (array.create(&mut a, 1)) {
                std.Result::Ok(xs) => { sum(&xs); array.free(&mut a, xs); },
                std.Result::Err(_) => {}
            }
            array.finish(a);
        }";
    for profile in PROFILES {
        let c = generate(source, profile);
        assert!(c.contains(" = (*xs);") || c.contains(" = *xs;"), "{c}");
        assert!(c.contains(" < (uint64_t)"), "{c}");
        for absent in ["malloc", "memcpy", "cytlus_items"] {
            assert!(!c.contains(absent), "{absent}: {c}");
        }
    }
}

#[test]
fn cytlus_reads_the_length_and_capacity_that_c_sees() {
    let source = "import array; import alloc; import std;
        struct Bag { xs: array.Array<i32>, capacity: i64 }
        fn direct(xs: &array.Array<i32>) -> i64 { return xs.capacity * 100 + xs.len; }
        fn generic<T: Copy>(xs: &array.Array<T>) -> i64 { return xs.capacity * 100 + xs.len; }
        fn measure(a: &mut array.Source<i32>, n: i64) -> std.Result<i64, alloc.Error> {
            let xs = array.create(&mut a, n)?;
            let own = xs.capacity * 100 + xs.len;
            let same = direct(&xs) == own && generic(&xs) == own;
            let bag = Bag { xs: xs, capacity: 5 };
            let inner = bag.xs.capacity * 100 + bag.xs.len + bag.capacity;
            let Bag { xs: back, capacity: _ } = bag;
            array.free(&mut a, back);
            return std.Result::<i64, alloc.Error>::Ok(if (same && inner == own + 5) { own } else { -1 });
        }
        fn attempt(a: &mut array.Source<i32>, n: i64) -> i64 {
            return match (measure(&mut a, n)) { std.Result::Ok(x) => x, std.Result::Err(_) => -2 };
        }
        #[export] fn read_fixed(n: i64) -> i64 {
            let mut a = array.fixed::<i32>(4); let x = attempt(&mut a, n); array.finish(a); return x;
        }";
    let heap = "#[export] fn read_heap(n: i64) -> i64 {
        let mut a = array.heap::<i32>(); let x = attempt(&mut a, n); array.finish(a); return x;
    }";
    for profile in PROFILES {
        let hosted = profile == Hosted;
        let source = format!("{source} {}", if hosted { heap } else { "" });
        let c = with_generator(&source, profile, |generator| {
            let c = generator.generate();
            let mut functions = generator.validated.defined_functions();
            let (direct, _) = functions.find(|(_, f)| f.name.value == "direct").unwrap();
            let direct = generator.names.function_c_name(direct);
            let mut reads = "CHECK(read_fixed(n) == (n <= 4 ? n * 100 : -2));".to_owned();
            if hosted {
                reads += " CHECK(read_heap(n) == n * 100);";
            }
            format!(
                "{c}\n{}\n{SUPPORT}
                int main(void) {{
                    ArrayValue xs = {{ .DATA = 0, .LEN = 3, .CAPACITY = 7, .CONTROL = 0 }};
                    CHECK({direct}(&xs) == 703);
                    for (int64_t n = 0; n <= 5; n++) {{ {reads} }}
                    static SourceValue a;
                    static ArrayValue ys;
                    CHECK(open(0, &a) == SUCCEEDED && create(&a, &ys, 2) == SUCCEEDED);
                    CHECK({direct}(&ys) == 200 && release(&a, &ys) == SUCCEEDED);
                    return finish(&a) == SUCCEEDED ? 0 : 1;
                }}",
                bindings(generator)
            )
        });
        check_c(
            "array-quantities",
            &with_headers(profile, "", &c),
            profile,
            true,
        );
    }
}

/// 差し替えた操作の本体を、要素型の C の名前と組にして返します。
fn bodies(source: &str, profile: TargetProfile) -> Vec<(ArrayLeaf, String, String)> {
    with_generator(source, profile, |generator| {
        let found: Vec<_> = generator
            .validated
            .defined_functions()
            .filter(|(id, _)| generator.keep_set.keeps_function(*id))
            .filter_map(|(id, function)| {
                let (leaf, element) = generator.validated.array_leaf(id)?;
                let body = generator.array_body(id, &function.params, leaf, element);
                Some((leaf, generator.c_type(element), body.unwrap().join("\n")))
            })
            .collect();
        found
    })
}

#[test]
fn only_element_types_with_both_sources_tell_them_apart() {
    let source = "import array; import std;
        fn cycle<T: Copy>(a: &mut array.Source<T>) {
            match (array.create(&mut a, 1)) {
                std.Result::Ok(xs) => { array.free(&mut a, xs); },
                std.Result::Err(_) => {}
            }
        }
        #[export] fn f() {
            let mut a = array.fixed::<i32>(4); cycle(&mut a); array.finish(a);
            let mut b = array.heap::<f64>(); cycle(&mut b); array.finish(b);
            let mut c = array.heap::<bool>(); cycle(&mut c); array.finish(c);
            let mut d = array.fixed::<bool>(4); cycle(&mut d); array.finish(d);
        }";
    let found = bodies(source, Hosted);
    assert_eq!(found.len(), 13);
    for (leaf, element, body) in found {
        let heap = element != "i32" && matches!(leaf, ArrayLeaf::Create | ArrayLeaf::Free);
        let calls = body.contains("malloc(") || body.contains("free(");
        assert_eq!(calls, heap, "{leaf:?} {element}: {body}");
        let tells = element == "bool"
            && matches!(
                leaf,
                ArrayLeaf::Create | ArrayLeaf::Free | ArrayLeaf::Finish
            );
        assert_eq!(
            body.contains("control == 0"),
            tells,
            "{leaf:?} {element}: {body}"
        );
        let regions = body.contains("_live") || body.contains("_active");
        let fixed = element != "f64" && leaf != ArrayLeaf::Heap;
        assert_eq!(regions, fixed, "{leaf:?} {element}: {body}");
    }
    check_c("array-sources", &generate(source, Hosted), Hosted, false);
}

#[test]
fn the_declared_field_is_replaced_and_definitions_follow_the_element() {
    let source = "import array;
        struct Bag { xs: array.Array<[Pair; 3]>, a: array.Source<Unit>, tail: i32 }
        struct Pair { x: i32, y: f64 }
        #[export] fn f() -> i32 { return 1; }";
    for profile in PROFILES {
        let c = generate(source, profile);
        for absent in [" element;", "static ", "Support"] {
            assert!(!c.contains(absent), "{absent}: {c}");
        }
        for member in [
            "cytlus_array_",
            " *cytlus_alloc_block_data;",
            "int64_t cytlus_alloc_block_len;",
            "int64_t cytlus_owned_capacity;",
            "cytlus_owned_control_0 *cytlus_owned_control;",
        ] {
            assert!(c.contains(member), "{member}: {c}");
        }
        check_c("array-types", &c, profile, false);
    }
}

#[test]
fn every_element_type_and_every_operation_alone_compile_without_library_calls() {
    let elements = [
        "i8",
        "u64",
        "f32",
        "f64",
        "bool",
        "char",
        "str",
        "Unit",
        "Pair",
        "Slot",
        "[i32; 3]",
        "[[Pair; 2]; 2]",
    ];
    let calls: String = elements
        .iter()
        .map(|element| {
            format!(
                "let mut a = array.fixed::<{element}>(3);
                match (array.create(&mut a, 2)) {{
                    std.Result::Ok(xs) => {{ array.free(&mut a, xs); }},
                    std.Result::Err(_) => {{}}
                }}
                array.finish(a);"
            )
        })
        .map(|block| format!("if true {{ {block} }}"))
        .collect();
    let absent_array = |operation: &str| {
        format!(
            "fn run(a: &mut array.Source<i32>, held: std.Option<array.Array<i32>>) {{
                match (held) {{ std.Option::Some(xs) => {{ {operation} }}, std.Option::None() => {{}} }}
            }}
            #[export] fn f() {{
                let mut a = array.fixed::<i32>(4);
                run(&mut a, std.Option::<array.Array<i32>>::None());
            }}"
        )
    };
    let programs = [
        ("elements", format!("#[export] fn f() {{ {calls} }}")),
        (
            "fixed",
            "#[export] fn f() { array.fixed::<i32>(4); }".to_owned(),
        ),
        (
            "finish",
            "#[export] fn f() { array.finish(array.fixed::<i32>(4)); }".to_owned(),
        ),
        (
            "create",
            "#[export] fn f(n: i64) { let mut a = array.fixed::<i32>(4); array.create(&mut a, n); }"
                .to_owned(),
        ),
        ("free", absent_array("array.free(&mut a, xs);")),
        ("reserve", absent_array("let mut ys = xs; array.reserve(&mut a, &mut ys, 2);")),
        ("push", absent_array("let mut ys = xs; array.push(&mut a, &mut ys, 2);")),
        ("clear", absent_array("let mut ys = xs; array.clear(&mut ys); array.free(&mut a, ys);")),
    ];
    for profile in PROFILES {
        for (name, body) in &programs {
            let source = format!(
                "import std; import array;
                struct Pair {{ x: i32, y: f64 }} enum Slot {{ Empty, Full(Pair) }} {body}"
            );
            let c = generate(&source, profile);
            let mut absent = vec!["malloc", " free(", "realloc", "memcpy", "absent"];
            if profile == Freestanding {
                absent.extend(["stdlib.h", "abort"]);
            }
            for absent in absent {
                assert!(!c.contains(absent), "{name} {absent}: {c}");
            }
            check_c(&format!("array-only-{name}"), &c, profile, false);
        }
    }
}

#[test]
fn each_call_passes_its_own_region_and_never_evaluates_the_capacity() {
    let source = "import array;
        const SMALL: u8 = 8; fn keep<T>(x: T) -> T { return x; }
        const fn twice(n: u32) -> u32 { return n * 2; }
        fn generic<T: Copy, U>(x: T, u: U) { keep(x); keep(u); array.finish(array.fixed::<T>(twice(16) + 1)); }
        #[export] fn f() {
            array.finish(array.fixed::<bool>(SMALL * 2));
            array.finish(array.fixed::<bool>(SMALL));
            generic(1, 1); generic(1, true); generic(true, 1);
        }";
    for profile in PROFILES {
        let c = generate(source, profile);
        assert_eq!(c, generate(source, profile), "the output is deterministic");
        let regions: Vec<_> = c
            .lines()
            .filter_map(|line| {
                let (ty, rest) = line.strip_prefix("static ")?.split_once(' ')?;
                Some((ty, rest.strip_prefix("cytlus_owned_storage_")?))
            })
            .collect();
        // 要素型が同じ2つの具体化は、1つの領域を共有する。
        assert_eq!(
            regions,
            [
                ("bool", "0[33];"),
                ("i32", "1[33];"),
                ("bool", "2[16];"),
                ("bool", "3[8];")
            ]
        );
        for (index, calls) in [1, 2, 1, 1].into_iter().enumerate() {
            let call = format!("(&cytlus_owned_state_{index})");
            assert_eq!(c.matches(&call).count(), calls, "{c}");
        }
        for absent in ["twice", "SMALL"] {
            assert!(!c.contains(absent), "{absent}: {c}");
        }
        check_c("array-regions", &c, profile, false);
    }
}

#[test]
fn changing_the_kept_set_renames_what_the_arrays_use() {
    let source = "import array; #[export] fn f() { array.finish(array.fixed::<i32>(4)); }";
    with_generator(source, Hosted, |generator| {
        let empty = crate::reachability::KeepSet::selected_for_test(
            vec![false; generator.validated.function_count()],
            Default::default(),
            vec![],
        );
        let kept = crate::reachability::KeepSet::compute(generator.validated);
        let without = CodeGenerator::new(generator.validated).with_keep_set(empty);
        assert!(without.names.owned_array.members.is_none());
        let with = without.with_keep_set(kept);
        assert!(with.names.owned_array.members.is_some());
    });
}

#[test]
fn the_public_header_does_not_reveal_the_arrays() {
    let source = format!(
        "{SESSION} #[repr(C)] struct Public {{ n: i32 }} struct Hidden {{ xs: array.Array<i32> }}
        #[export] fn read(p: Public) -> i32 {{
            let mut a = array.fixed::<i32>(4); cycle(&mut a, 1); array.finish(a); return p.n;
        }}"
    );
    for profile in PROFILES {
        let header = with_generator(&source, profile, |g| g.generate_export_header());
        assert!(header.contains("typedef struct Public {"), "{header}");
        for internal in ["owned", "alloc", "Hidden", "static", "Array", "Source"] {
            assert!(!header.contains(internal), "{internal}: {header}");
        }
    }
}

/// 全操作と読み書きを1つの要素型で使う関数です。
const EVERYTHING: &str = "import array; import alloc; import std;
    fn view(x: &[i32]) -> i64 { return x.len; }
    fn use_all(a: &mut array.Source<i32>) -> std.Result<i64, alloc.Error> {
        let mut xs = array.create(&mut a, 0)?;
        defer array.free(&mut a, xs);
        array.reserve(&mut a, &mut xs, 2)?;
        array.push(&mut a, &mut xs, 1)?;
        xs[0] += 1;
        let mut n = view(&xs[0..1]) + xs.capacity;
        for x in xs { n += x as i64; }
        match (array.pop(&mut xs)) { std.Option::Some(x) => { n += x as i64; }, std.Option::None() => {} }
        array.clear(&mut xs);
        return std.Result::<i64, alloc.Error>::Ok(n);
    }
    #[export] fn fixed_only() { let mut a = array.fixed::<i32>(4); use_all(&mut a); array.finish(a); }";

fn heap_functions(symbols: &[String]) -> Vec<&str> {
    let names = symbols
        .iter()
        .map(|name| name.trim_start_matches("__imp_").trim_start_matches('_'));
    names
        .filter(|name| ["malloc", "calloc", "realloc", "free"].contains(name))
        .collect()
}

#[test]
fn output_without_an_array_heap_neither_links_nor_mentions_one() {
    for profile in PROFILES {
        let c = generate(EVERYTHING, profile);
        for absent in [
            "malloc",
            "realloc",
            " free(",
            "control == 0",
            "control != 0",
        ] {
            assert!(!c.contains(absent), "{absent}: {c}");
        }
        check_c("array-links-fixed", &c, profile, false);
        let symbols = undefined_symbols("array-links-fixed", profile);
        assert_eq!(heap_functions(&symbols), [""; 0], "{symbols:?}");
    }
    // 同じ調べ方で、ヒープを使う出力からは参照が見つかる。
    let heap = format!(
        "{EVERYTHING} #[export] fn on_heap() {{ let mut h = array.heap::<i32>(); use_all(&mut h); array.finish(h); }}"
    );
    let c = generate(&heap, Hosted);
    assert!(c.contains(" malloc(") && c.contains(" free("), "{c}");
    check_c("array-links-heap", &c, Hosted, false);
    let symbols = undefined_symbols("array-links-heap", Hosted);
    let found = heap_functions(&symbols);
    assert!(std::env::var("CYTLUS_ALLOCATOR_CC").is_ok() || found.contains(&"malloc"));
    // `alloc.heap()` が持ち込む参照は残り、配列の関数には広がらない。
    let beside = format!(
        "{EVERYTHING} #[export] fn block() {{
            let mut h = alloc.heap();
            match (h.alloc(1)) {{ std.Result::Ok(b) => {{ h.free(b); }}, std.Result::Err(_) => {{}} }}
        }}"
    );
    let c = generate(&beside, Hosted);
    assert!(c.contains("malloc("), "{c}");
    let found = bodies(&beside, Hosted);
    assert_eq!(found.len(), 8);
    for (leaf, _, body) in found {
        for absent in ["malloc", "free(", "control == 0"] {
            assert!(!body.contains(absent), "{leaf:?}: {body}");
        }
    }
    check_c("array-links-beside", &c, Hosted, false);
}

#[test]
fn types_without_a_source_and_discarded_results_compile_without_leftovers() {
    let programs = [
        (
            "type",
            "struct Bag { xs: std.Option<array.Array<str>>, a: std.Option<array.Source<Unit>> }
             #[export] fn f() -> i32 { return 1; }",
        ),
        (
            "clear",
            "fn wipe(held: std.Option<array.Array<i32>>) -> i64 {
                match (held) {
                    std.Option::Some(p) => { let mut xs = p; array.clear(&mut xs); return xs.capacity; },
                    std.Option::None() => { return 0; }
                }
             }
             #[export] fn f() -> i64 { return wipe(std.Option::<array.Array<i32>>::None()); }",
        ),
        (
            "index",
            "fn view(x: &[i32]) -> i64 { return x.len; }
             fn read(held: std.Option<array.Array<i32>>) -> i64 {
                match (held) {
                    std.Option::Some(xs) => { return view(&xs) + view(&xs[0..1]) + (xs[0] as i64); },
                    std.Option::None() => { return 0; }
                }
             }
             #[export] fn f() -> i64 { return read(std.Option::<array.Array<i32>>::None()); }",
        ),
        (
            "discard",
            "#[export] fn f() { let mut a = array.fixed::<f64>(2); array.create(&mut a, 1); }",
        ),
    ];
    for profile in PROFILES {
        for (name, body) in programs {
            let c = generate(&format!("import array; import std; {body}"), profile);
            let unused = match name {
                "discard" => &["absent", "cytlus_alloc_control", "malloc"][..],
                _ => &[
                    "absent",
                    "cytlus_alloc_control",
                    "malloc",
                    "_storage_",
                    "_active)",
                ],
            };
            for absent in unused {
                assert!(!c.contains(absent), "{name} {absent}: {c}");
            }
            // 使わない静的関数や変数は、警告をエラーにした翻訳で見つかる。
            check_c(&format!("array-leftover-{name}"), &c, profile, false);
        }
    }
}
