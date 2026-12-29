//! `array.fixed` の容量と、位置と要素型ごとの記録を確かめます。
use super::*;
use crate::types::{BodyId, BodyOwner};
use std::panic::{AssertUnwindSafe, catch_unwind};

const PREFIX: &str =
    "import array; const N: u8 = 3; const fn twice(n: u64) -> u64 { return n * 2; } ";

fn rejects(body: &str, marked: &str, message: &str) {
    let main = format!("{PREFIX}{body} fn main() {{}}");
    let at = main.find('@').unwrap();
    let main = main.replacen('@', "", 1);
    assert!(main[at..].starts_with(marked), "{main}");
    for profile in PROFILES {
        assert_eq!(
            errors(&main, profile),
            [Reported::new(message, Span::new(at, at + marked.len()))],
            "{profile:?}: {main}"
        );
    }
}

/// 具体化した本体が使う領域を、呼び出し位置・要素型・容量の組で返します。
fn regions(program: &ValidatedProgram<'_>) -> Vec<(Span, ResolvedType, u64)> {
    let mut found: Vec<_> = program
        .defined_functions()
        .map(|(id, _)| BodyId::Function(BodyOwner::Concrete(id)))
        .filter_map(|body| program.body_analysis(body))
        .flat_map(|facts| facts.fixed_sites.values())
        .map(|site| {
            let (kind, element) = program.array_type(site.owner.unwrap()).unwrap();
            assert_eq!(kind, ArrayType::Source);
            (site.source, element.clone(), site.capacity)
        })
        .collect();
    found.sort_by_key(|(at, element, _)| (at.start, format!("{element:?}")));
    found
}

#[test]
fn constant_capacities_are_recorded_with_their_element() {
    for (argument, capacity) in [
        ("1", 1),
        ("0x10", 16),
        ("8 * 4", 32),
        ("N", 3),
        ("twice(2147483648) + 1", (1 << 32) + 1),
        ("9223372036854775807", i64::MAX as u64),
        ("9223372036854775806u64 + 1", i64::MAX as u64),
    ] {
        let call = format!("array.fixed::<bool>({argument})");
        let main = format!("{PREFIX}fn unused() {{ array.finish({call}); }} fn main() {{}}");
        let at = main.find(&call).unwrap();
        for profile in PROFILES {
            with_program(&main, profile, |program| {
                assert_eq!(
                    regions(program),
                    [(Span::new(at, at + call.len()), ResolvedType::Bool, capacity)],
                    "{argument}"
                );
            });
        }
    }
}

#[test]
fn a_capacity_must_be_a_positive_constant() {
    for (argument, message) in [
        ("0", "a fixed allocator cannot have zero capacity"),
        ("N - 3", "a fixed allocator cannot have zero capacity"),
        ("0 - 1", "fixed allocator capacity must be positive"),
        (
            "9223372036854775808u64",
            "fixed allocator capacity cannot exceed i64::MAX",
        ),
        ("true", "fixed allocator capacity must be an integer"),
    ] {
        for ty in ["i32", "Unit"] {
            rejects(
                &format!("fn f() {{ array.finish(array.fixed::<{ty}>(@{argument})); }}"),
                argument,
                message,
            );
        }
        rejects(
            &format!(
                "fn f<T: Copy>(x: T) {{ array.finish(array.fixed::<T>(@{argument})); }}
                fn g() {{ f(1); f(true); }}"
            ),
            argument,
            message,
        );
    }
    for body in [
        "fn f(n: i64) { array.finish(array.fixed::<i32>(n)); }",
        "fn f() { let n = 4; array.finish(array.fixed::<i32>(n)); }",
        "fn f(N: i64) { array.finish(array.fixed::<i32>(N)); }",
        "fn f(q: &[i32]) { array.finish(array.fixed::<i32>(q.len)); }",
        "fn n() -> i64 { return 4; } fn f() { array.finish(array.fixed::<i32>(n())); }",
        "fn f() { array.finish(array.fixed::<i32>(1.5)); }",
        "fn f() { array.finish(array.fixed::<i32>(\"4\")); }",
        "fn f() { array.finish(array.fixed::<i32>()); }",
        "fn f() { array.finish(array.fixed::<i32>(4, 4)); }",
        "fn f() { array.finish(array.fixed(4)); }",
        "fn f() { let g = array.fixed; }",
        "fn call(g: fn(i64) -> i64) {} fn f() { call(array.fixed); }",
    ] {
        let main = format!("{PREFIX}{body} fn main() {{}}");
        for profile in PROFILES {
            let found = errors(&main, profile);
            assert_eq!(found.len(), 1, "{main}: {found:?}");
        }
    }
    // 型引数を付けた関数値は、型検査より前の構文の段階で拒否される。
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "main.cyt",
        "import array; fn f() { let g = array.fixed::<i32>; } fn main() {}",
    );
    for profile in PROFILES {
        let failure =
            resolve_with_test_array("main.cyt", &sources, profile, [ARRAY, HEAP]).unwrap_err();
        assert_eq!(failure.diagnostics.len(), 1);
        assert_eq!(
            failure.diagnostics[0].message,
            "explicit type arguments must be followed by a call or a constructor"
        );
    }
}

#[test]
fn a_region_has_the_size_limit_of_an_array_of_the_same_length() {
    let largest = i64::MAX as u64 / 8;
    let accepted = format!(
        "{PREFIX}fn f() {{ array.finish(array.fixed::<i64>({largest})); }}
        fn g<T: Copy>(x: T) {{ array.finish(array.fixed::<T>({})); }}
        fn main() {{ g(1u8); g(true); }}",
        largest + 1
    );
    for profile in PROFILES {
        with_program(&accepted, profile, |program| {
            assert_eq!(regions(program).len(), 3)
        });
    }
    let limit = "object size exceeds the Cytlus limit of 9223372036854775807 bytes";
    let large = (largest + 1).to_string();
    for ty in ["i64", "[i32; 2]", "str", "Pair"] {
        rejects(
            &format!(
                "struct Pair {{ a: i32, b: f32 }} fn f() {{ array.finish(array.fixed::<{ty}>(@{large})); }}"
            ),
            &large,
            limit,
        );
    }
    let main = format!(
        "{PREFIX}fn g<T: Copy>(x: T) {{ array.finish(array.fixed::<T>({large})); }}
        fn main() {{ g(1u8); g(1i64); }}"
    );
    let at = main.find(&large).unwrap();
    for profile in PROFILES {
        assert_eq!(
            errors(&main, profile),
            [Reported::new(
                format!("{limit} (in g::<i64>)"),
                Span::new(at, at + large.len())
            )]
        );
    }
}

#[test]
fn a_region_belongs_to_a_position_and_an_element() {
    let main = "import array;
        fn f<T: Copy, U>(x: T, u: U) {
            array.finish(array.fixed::<T>(4));
            array.finish(array.fixed::<T>(4));
            let g = fn() -> Unit { array.finish(array.fixed::<T>(5)); };
            g();
        }
        fn main() { let q: [u8; 2] = [1, 2]; f(1, 1); f(1, true); f(true, 1); f(q, 1); }";
    for profile in PROFILES {
        with_program(main, profile, |program| {
            let mut found = regions(program);
            // `f(1, 1)` と `f(1, true)` の本体は別でも、同じ2つの領域を指す。
            assert_eq!(found.len(), 8);
            found.dedup();
            assert_eq!(found.len(), 6, "{found:?}");
            assert!(found.iter().all(|(_, _, capacity)| *capacity == 4));
        });
    }
}

#[test]
fn local_modules_and_the_allocator_keep_their_own_meaning() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "main.cyt",
        "import array; fn f(n: i64) -> i64 { return array.fixed::<i32>(n, 1); } fn main() {}",
    );
    sources.add_file(
        "array.cyt",
        "pub fn fixed<T>(n: i64, x: T) -> i64 { return n; }",
    );
    for profile in PROFILES {
        let (mut loaded, std) =
            resolve_with_test_array("main.cyt", &sources, profile, [ARRAY, HEAP]).unwrap();
        assert!(analyze_loaded(&mut loaded, std).is_ok());
        let main = "import array; import alloc;
            fn f() { let a = alloc.fixed(8); alloc.finish(a); } fn main() {}";
        let (mut loaded, std) = load_from(main, [ARRAY, HEAP], profile);
        let program = analyze_loaded(&mut loaded, std).unwrap();
        let owners: Vec<_> = program
            .defined_functions()
            .filter_map(|(id, _)| program.body_analysis(BodyId::Function(BodyOwner::Concrete(id))))
            .flat_map(|facts| facts.fixed_sites.values().map(|site| site.owner))
            .collect();
        assert_eq!(owners, [None]);
    }
    rejects(
        "fn f() { array.finish(array.fixed::@<i32, i64>(4)); }",
        "<i32, i64>",
        "expected 1 type argument(s), found 2",
    );
}

#[test]
fn damaged_region_records_stop_before_generation() {
    let main = "import array; fn f<T: Copy, U>(x: T, u: U) { array.finish(array.fixed::<T>(4)); }
        fn main() { f(1, 1); f(1, true); }";
    type Damage = fn(&mut crate::types::BodyAnalysis);
    let damages: &[Damage] = &[
        |facts| facts.fixed_sites.clear(),
        |facts| {
            facts
                .fixed_sites
                .values_mut()
                .for_each(|site| site.capacity += 1)
        },
        |facts| {
            let (&at, &site) = facts.fixed_sites.iter().next().unwrap();
            facts
                .fixed_sites
                .insert(Span::new(at.start, at.start), site);
        },
        |facts| {
            let calls = facts.calls.clone();
            facts.calls.extend(calls);
        },
    ];
    for profile in PROFILES {
        for damage in damages {
            let (mut loaded, std) = load_from(main, [ARRAY, HEAP], profile);
            let mut program = analyze_loaded(&mut loaded, std).unwrap();
            program.check_alloc_plans();
            let body = program
                .defined_functions()
                .map(|(id, _)| BodyId::Function(BodyOwner::Concrete(id)))
                .find(|body| {
                    program
                        .body_analysis(*body)
                        .is_some_and(|facts| !facts.fixed_sites.is_empty())
                })
                .unwrap();
            damage(program.body_mut(None).body_analyses.get_mut(body));
            assert!(catch_unwind(AssertUnwindSafe(|| program.check_alloc_plans())).is_err());
        }
    }
}
