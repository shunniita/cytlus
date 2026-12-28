//! 長さと容量を読み取り専用の値として扱い、所有検査を止めないことを確かめます。
use super::*;
use crate::types::{BodyId, BodyOwner, BufferAccess};
use std::panic::{AssertUnwindSafe, catch_unwind};

const PREFIX: &str = "import array; import alloc; import std;
    struct Holder { xs: array.Array<i32>, id: i64 }
    struct W<T> { value: T }
    fn number(n: i64) {}
    fn number_ref(n: &i64) {}
    fn number_mut(n: &mut i64) {}
    fn same(xs: array.Array<i32>) -> array.Array<i32> { return xs; }
    fn same_holder(h: Holder) -> Holder { return h; }
    fn drop(a: &mut array.Source<i32>, xs: array.Array<i32>) { array.free(&mut a, xs); }
    ";

/// 要素型と束縛の異なる、読み取れる基底です。`$` に文、`B` に基底が入ります。
const BASES: &[(&str, &str)] = &[
    ("fn f(b: &mut array.Array<i32>) { $ }", "b"),
    ("fn f(b: &array.Array<str>) { $ }", "b"),
    ("fn f(b: &array.Array<Unit>) { $ }", "b"),
    (
        "fn f(a: &mut array.Source<i32>, b: array.Array<i32>) { $ array.free(&mut a, b); }",
        "b",
    ),
    ("fn f(s: &mut Holder) { $ }", "s.xs"),
    ("fn f(s: &Holder) { $ }", "s.xs"),
    ("fn f(w: &mut W<Holder>) { $ }", "w.value.xs"),
    ("fn f<T: Copy>(b: &mut array.Array<T>) { $ }", "b"),
    (
        "fn f<T: Copy>(w: &W<array.Array<T>>) { $ }
         fn call(p: &W<array.Array<i32>>, q: &W<array.Array<bool>>) { f(&p); f(&q); }",
        "w.value",
    ),
    (
        "fn f() { let g = fn() -> Unit {
            let mut a = array.heapless(); let mut b = array.empty(); $ array.free(&mut a, b);
        }; }",
        "b",
    ),
];

fn with(base: &(&str, &str), statement: &str) -> String {
    // 閉包の中では仮引数の配列を使えないので、その場で作ったものに置き換える。
    let function = base
        .0
        .replace("array.heapless()", "array.fixed::<i32>(1)")
        .replace(
            "let mut b = array.empty(); $ array.free(&mut a, b);",
            "match (array.create(&mut a, 1)) {
                std.Result::Ok(b) => { $ array.free(&mut a, b); }, std.Result::Err(_) => {}
            } array.finish(a);",
        );
    format!(
        "{PREFIX}{}",
        function.replace('$', &statement.replace('B', base.1))
    )
}

fn accepts(source: &str) {
    let main = format!("{source} fn main() {{}}");
    for profile in PROFILES {
        assert_eq!(errors(&main, profile), [], "{main}");
    }
}

/// `[|` と `|]` で囲んだ範囲に、この1件だけが出ることを確かめます。
fn rejects(marked: &str, message: &str) {
    let (before, rest) = marked.split_once("[|").unwrap();
    let (text, after) = rest.split_once("|]").unwrap();
    let main = format!("{before}{text}{after} fn main() {{}}");
    let span = Span::new(before.len(), before.len() + text.len());
    for profile in PROFILES {
        assert_eq!(
            errors(&main, profile),
            [Reported::new(message, span)],
            "{main}"
        );
    }
}

#[test]
fn every_base_reads_the_length_and_the_capacity_as_numbers() {
    for base in BASES {
        for statement in [
            "let n: i64 = B.len; let m: i64 = B.capacity;",
            "number(B.len + B.capacity); number(B.capacity - 1);",
            "for i in 0i64..B.capacity { number(i); }",
            "if (B.len < B.capacity) { number(B.capacity); }",
        ] {
            accepts(&with(base, statement));
        }
    }
}

#[test]
fn neither_value_is_assignable_or_borrowable() {
    for base in BASES {
        for member in ["len", "capacity"] {
            let name = if member == "len" { "length" } else { member };
            let assigned = format!(
                "the {name} of an `array.Array` cannot be assigned; change it with the operations of `array`"
            );
            let borrowed = format!(
                "reference argument requires a place; the {name} of an `array.Array` is not a place"
            );
            for (statement, message) in [
                ("[|B.M|] = 1;", &assigned),
                ("[|B.M|] += 1;", &assigned),
                ("number_ref([|&|]B.M);", &borrowed),
                ("number_mut([|&|]mut B.M);", &borrowed),
            ] {
                rejects(&with(base, &statement.replace('M', member)), message);
            }
        }
    }
}

#[test]
fn a_user_field_with_the_same_name_keeps_the_ordinary_rules() {
    accepts(&format!(
        "{PREFIX} struct Sized {{ len: i64, capacity: i64, xs: array.Array<i32> }}
        fn f(s: &mut Sized) {{
            s.len = s.xs.len; s.capacity += s.xs.capacity;
            number_ref(&s.len); number_mut(&mut s.capacity);
        }}"
    ));
    rejects(
        &format!("{PREFIX} fn f(b: &mut alloc.Block) {{ number(b.[|capacity|]); }}"),
        "`alloc.Block` does not expose field `capacity`; obtain it from an allocator's `alloc` and use it with `resize` and `free`",
    );
    rejects(
        &format!("{PREFIX} fn f(a: &array.Source<i32>) {{ number(a.[|capacity|]); }}"),
        "`array.Source` does not expose field `capacity`; use the operations of `array`",
    );
}

#[test]
fn temporaries_must_be_bound_first() {
    for (parameters, value) in [
        ("p: array.Array<i32>", "same(p)"),
        ("p: Holder", "same_holder(p).xs"),
        ("a: &mut array.Source<i32>", "array.create(&mut a, 1)?"),
    ] {
        for (member, name) in [("len", "length"), ("capacity", "capacity")] {
            rejects(
                &format!(
                    "{PREFIX} fn f({parameters}) -> std.Result<i64, alloc.Error> {{
                        return std.Result::<i64, alloc.Error>::Ok([|{value}|].{member});
                    }}"
                ),
                &format!("bind the `array.Array` to a variable before reading its {name}"),
            );
        }
    }
}

#[test]
fn reading_neither_moves_the_array_nor_hides_a_later_misuse() {
    let function = |body: &str| {
        format!(
            "{PREFIX} fn f(a: &mut array.Source<i32>, xs: array.Array<i32>, h: Holder) {{ {body} }}"
        )
    };
    for member in ["len", "capacity"] {
        accepts(&function(&format!(
            "number(xs.{member}); drop(&mut a, xs); number(h.xs.{member});"
        )));
        for body in [
            "number(xs.M); drop(&mut a, xs); drop(&mut a, [|xs|]);",
            "drop(&mut a, xs); number([|xs.M|]);",
            "let n = xs.M; array.free(&mut a, xs); array.free(&mut a, [|xs|]);",
            "number(h.xs.M); same_holder(h); same_holder([|h|]);",
            "if (xs.M == 0) { drop(&mut a, xs); } drop(&mut a, [|xs|]);",
        ] {
            rejects(&function(&body.replace('M', member)), "use of moved value");
        }
    }
}

#[test]
fn reads_are_recorded_in_every_body_and_checked_before_generation() {
    let main = "import array;
        fn f<T: Copy>(xs: &array.Array<T>) -> i64 { return xs.len + xs.capacity; }
        fn main() {} fn call(a: &array.Array<i32>, b: &array.Array<bool>) { f(&a); f(&b); }";
    let at = |text: &str| {
        let start = main.find(text).unwrap();
        Span::new(start, start + text.len())
    };
    type Damage = fn(&mut crate::types::BodyAnalysis, Span, Span);
    let damages: &[Damage] = &[
        |facts, length, _| {
            facts.buffer_accesses.remove(&length);
        },
        |facts, _, capacity| {
            facts.buffer_accesses.remove(&capacity);
        },
        |facts, length, _| {
            facts.buffer_accesses.insert(length, BufferAccess::Capacity);
        },
        |facts, _, capacity| {
            facts.buffer_accesses.insert(capacity, BufferAccess::Length);
        },
    ];
    let (length, capacity) = (at("xs.len"), at("xs.capacity"));
    for profile in PROFILES {
        for damage in damages {
            let (mut loaded, std) = load_from(main, [ARRAY, HEAP], profile);
            let mut program = analyze_loaded(&mut loaded, std).unwrap();
            program.check_alloc_plans();
            let bodies: Vec<_> = program
                .defined_functions()
                .filter(|(id, function)| program.is_instance(*id) && function.name.value == "f")
                .map(|(id, _)| BodyId::Function(BodyOwner::Concrete(id)))
                .collect();
            assert_eq!(bodies.len(), 2);
            for body in &bodies {
                let read = |site| program.buffer_access(*body, site);
                assert_eq!(read(length), Some(BufferAccess::Length));
                assert_eq!(read(capacity), Some(BufferAccess::Capacity));
            }
            damage(
                program.body_mut(None).body_analyses.get_mut(bodies[1]),
                length,
                capacity,
            );
            assert!(catch_unwind(AssertUnwindSafe(|| program.check_alloc_plans())).is_err());
        }
    }
}
