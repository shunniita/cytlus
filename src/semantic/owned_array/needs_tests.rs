//! 到達した要素型ごとの生成対象と、その名前を確かめます。
use super::*;
use crate::cnames::CNames;
use crate::reachability::{ArrayElementNeeds, ArrayNeeds, KeepSet};
use crate::types::IntWidth;

const I32: ResolvedType = ResolvedType::Int {
    width: IntWidth::W32,
    signed: true,
};
/// 到達しない関数だけが使う型と操作です。
const UNUSED: &str = "fn unused(xs: &array.Array<char>) { array.finish(array.fixed::<u8>(9)); }";

fn collect(main: &str, profile: TargetProfile) -> ArrayNeeds {
    let mut found = None;
    with_program(main, profile, |program| {
        found = Some(KeepSet::compute(program).array_needs().clone());
    });
    found.unwrap()
}

/// 要素型1つの、配列の型・操作・停止経路・領域の数を確かめます。
fn expect(main: &str, profile: TargetProfile, array: bool, leaves: &[ArrayLeaf], trap: bool) {
    let main = format!("import array; {UNUSED} {main}");
    let needs = collect(&main, profile);
    let element = ArrayElementNeeds {
        element: I32,
        array,
        leaves: leaves.to_vec(),
    };
    assert_eq!(needs.elements, [element], "{main}");
    assert_eq!(needs.trap(), trap, "{main}");
    let regions = usize::from(leaves.contains(&ArrayLeaf::Fixed));
    assert_eq!(needs.sites.len(), regions, "{main}");
}

#[test]
fn needs_contain_only_what_retained_bodies_and_types_use() {
    use ArrayLeaf::*;
    let session = "fn main() { let mut a = array.fixed::<i32>(4);";
    for profile in PROFILES {
        for main in [
            "fn main() {}".to_owned(),
            "struct Bag<T> { xs: array.Array<T> } fn main() {}".to_owned(),
        ] {
            let main = format!("import array; {UNUSED} {main}");
            assert_eq!(collect(&main, profile), ArrayNeeds::default(), "{main}");
        }
        let types = [("Array", true), ("Source", false)];
        for (name, array) in types {
            let main = format!("struct Bag {{ x: array.{name}<i32> }} fn main() {{}}");
            expect(&main, profile, array, &[], false);
        }
        // 確保元を作らない要素型は、固定領域の側として停止経路を持つ。
        expect(
            "fn made() -> array.Source<i32> { return made(); } fn main() { array.finish(made()); }",
            profile,
            false,
            &[Finish],
            true,
        );
        expect(
            &format!("{session} array.finish(a); }}"),
            profile,
            false,
            &[Fixed, Finish],
            true,
        );
        // 作成の戻り値を捨てても、署名にある配列の型は残る。
        expect(
            &format!("{session} array.create(&mut a, 1); }}"),
            profile,
            true,
            &[Fixed, Create],
            true,
        );
    }
    let hosted = TargetProfile::Hosted;
    let heap = "fn main() { let mut a = array.heap::<i32>();";
    expect(
        &format!("{heap} array.finish(a); }}"),
        hosted,
        false,
        &[Heap, Finish],
        false,
    );
    expect(
        &format!("{heap} array.create(&mut a, 1); }}"),
        hosted,
        true,
        &[Heap, Create],
        true,
    );
}

#[test]
fn placeholder_bodies_are_not_followed() {
    for profile in PROFILES {
        let main = format!("{} fn main() {{ cycle(1); }}", cycle(profile));
        with_program(&main, profile, |program| {
            let keep = KeepSet::compute(program);
            let mut kept = 0;
            for (id, function) in program.defined_functions() {
                if program.is_instance(id) && function.name.value == "absent" {
                    assert!(!keep.keeps_function(id));
                }
                if program.array_leaf(id).is_some() {
                    let body =
                        crate::types::BodyId::Function(crate::types::BodyOwner::Concrete(id));
                    assert!(!keep.keeps_body(body));
                    kept += usize::from(keep.keeps_function(id));
                }
            }
            let operations = if profile == TargetProfile::Hosted {
                9
            } else {
                8
            };
            assert_eq!(kept, operations);
        });
    }
}

#[test]
fn sources_and_regions_are_separated_by_element() {
    let main = "import array;
        fn f<T: Copy, U>(x: T, u: U) {
            array.finish(array.fixed::<T>(4)); array.finish(array.fixed::<T>(5));
        }
        fn main() { f(true, 1); f(1, 1); f(1, true); array.finish(array.heap::<f64>()); }";
    with_program(main, TargetProfile::Hosted, |program| {
        let needs = KeepSet::compute(program).array_needs().clone();
        assert_eq!(needs.elements.len(), 3);
        for element in &needs.elements {
            let heap = matches!(element.element, ResolvedType::Float(_));
            assert_eq!(element.uses(ArrayLeaf::Heap), heap);
            assert_eq!(element.uses(ArrayLeaf::Fixed), !heap);
            assert_eq!(element.fixed_side(), !heap);
        }
        // `f(1, 1)` と `f(1, true)` は同じ領域を使い、同じ位置では型の番号順に並ぶ。
        let capacities: Vec<_> = needs.sites.iter().map(|site| site.capacity).collect();
        assert_eq!(capacities, [4, 4, 5, 5]);
        assert!(
            needs
                .sites
                .is_sorted_by_key(|site| (site.source.start, site.owner.unwrap().0))
        );
        let names = CNames::build(program).owned_array;
        assert!(names.sites.iter().map(|names| names.site).eq(needs.sites));
    });
}

fn names_of(main: &str, profile: TargetProfile) -> Vec<String> {
    let mut found = Vec::new();
    with_program(main, profile, |program| {
        let names = CNames::build(program);
        let text = format!("{:?} {:?}", names.alloc.buffer, names.owned_array);
        found = text
            .split('"')
            .skip(1)
            .step_by(2)
            .map(str::to_owned)
            .collect();
    });
    found
}

#[test]
fn names_are_allocated_only_for_needs() {
    let types = |main: &str, profile, members: bool, buffer: bool| {
        let main = format!("import array; import alloc; {UNUSED} {main}");
        with_program(&main, profile, |program| {
            let names = CNames::build(program);
            assert_eq!(names.owned_array.members.is_some(), members, "{main}");
            assert_eq!(names.alloc.buffer.is_some(), buffer, "{main}");
            // メンバー名を共有しても、`alloc.Block` の型や補助関数は増えない。
            assert_eq!(names.alloc.block.is_some(), main.contains("alloc.Block"));
            assert_eq!(names.alloc.control.is_some(), main.contains("alloc.Block"));
            assert!(names.alloc.locals.is_none() && names.alloc.empty_byte.is_none());
        });
    };
    for profile in PROFILES {
        types("fn main() {}", profile, false, false);
        types(
            "struct S { x: array.Source<i32> } fn main() {}",
            profile,
            true,
            false,
        );
        types(
            "struct S { x: array.Array<i32> } fn main() {}",
            profile,
            true,
            true,
        );
        types(
            "#[move] struct S { x: alloc.Block } fn main() {}",
            profile,
            false,
            true,
        );
        types(
            "#[move] struct S { x: alloc.Block, y: array.Array<i32> } fn main() {}",
            profile,
            true,
            true,
        );
    }
    for (source, empty) in [("heap::<i32>()", true), ("fixed::<i32>(1)", false)] {
        let main = format!(
            "import array; fn main() {{ let mut a = array.{source}; array.create(&mut a, 0); }}"
        );
        with_program(&main, TargetProfile::Hosted, |program| {
            let names = CNames::build(program).owned_array;
            assert_eq!(names.elements[0].empty.is_some(), empty, "{main}");
        });
    }
}

#[test]
fn names_avoid_every_user_identifier() {
    for profile in PROFILES {
        let source = format!("{} fn main() {{ cycle(1); cycle(true); }}", cycle(profile));
        let preferred = names_of(&source, profile);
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
        let renamed = names_of(&format!("{source}\n{taken}"), profile);
        let distinct: HashSet<_> = preferred.iter().chain(&renamed).collect();
        assert_eq!(distinct.len(), preferred.len() + renamed.len());
        assert_eq!(renamed.len(), preferred.len());
        assert!(renamed.iter().all(|name| name.len() <= 31), "{renamed:?}");
    }
}

#[test]
fn freestanding_output_stops_when_a_heap_source_remains() {
    let main = "import array; fn main() { array.finish(array.heap::<i32>()); }";
    let needs = collect(main, TargetProfile::Hosted);
    needs.check_profile(TargetProfile::Hosted);
    let stopped = std::panic::catch_unwind(|| needs.check_profile(TargetProfile::Freestanding));
    let message = *stopped.unwrap_err().downcast::<&str>().unwrap();
    assert!(
        message.contains("remains in freestanding output"),
        "{message}"
    );
}
