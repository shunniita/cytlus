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
    fn item(n: &i32) {}
    fn item_mut(n: &mut i32) {}
    fn view(x: &[i32]) {}
    fn view_mut(x: &mut [i32]) {}
    fn next() -> u8 { return 0; }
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

const WRITABLE: &[(&str, &str)] = &[
    ("fn f(b: &mut array.Array<i32>) { $ }", "b"),
    ("fn f(s: &mut Holder) { $ }", "s.xs"),
    ("fn f(w: &mut W<Holder>) { $ }", "w.value.xs"),
    (
        "fn f(a: &mut array.Source<i32>, p: array.Array<i32>) { let mut b = p; $ array.free(&mut a, b); }",
        "b",
    ),
];
const READ_ONLY: &[(&str, &str, bool)] = &[
    ("fn f(b: &array.Array<i32>) { $ }", "b", true),
    ("fn f(s: &Holder) { $ }", "s.xs", true),
    ("fn f(b: array.Array<i32>) { $ }", "b", true),
    ("fn f(p: array.Array<i32>) { let b = p; $ }", "b", false),
];

#[test]
fn elements_follow_the_rules_of_a_slice() {
    let reads = [
        "let x: i32 = B[0]; let y = B[B.len - 1] + B[next()];",
        "item(&B[0]); item(&B[next()]);",
        "match (B[0]) { 0 => {}, _ => {} }",
    ];
    let writes = [
        "B[0] = 1;",
        "B[next()] = B[1];",
        "B[0] += 1;",
        "B[next()] <<= 1;",
    ];
    let borrows = ["item_mut(&mut B[0]);", "item_mut(&mut B[next()]);"];
    for base in WRITABLE {
        for statement in reads.iter().chain(&writes).chain(&borrows) {
            accepts(&with(base, statement));
        }
        rejects(
            &with(base, "B[0] = [|true|];"),
            "expected `i32`, found `bool`",
        );
    }
    for (function, name, parameter) in READ_ONLY {
        let base = (*function, *name);
        let root = name.split('.').next().unwrap();
        for statement in reads {
            accepts(&with(&base, statement));
        }
        let assigned = if *parameter {
            format!(
                "cannot assign to a field or element of parameter `{root}`; parameters are immutable"
            )
        } else {
            format!("cannot assign to a field or element of immutable variable `{root}`")
        };
        for statement in writes {
            let (left, right) = statement.split_once(' ').unwrap();
            rejects(&with(&base, &format!("[|{left}|] {right}")), &assigned);
        }
        for statement in borrows {
            let place = statement
                .strip_prefix("item_mut(&mut ")
                .unwrap()
                .strip_suffix(");")
                .unwrap();
            rejects(
                &with(&base, &format!("item_mut(&mut [|{place}|]);")),
                &format!("cannot create mutable reference to immutable place `{root}`"),
            );
        }
    }
}

#[test]
fn indices_are_integers_and_only_constant_negatives_are_rejected_early() {
    let function = |ty: &str, body: &str| {
        format!("{PREFIX} fn f(b: &mut array.Array<i32>, i: {ty}) {{ {body} }}")
    };
    for ty in ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64"] {
        accepts(&function(
            ty,
            "let x = b[i]; b[i] = 1; b[i] += 1; item(&b[i]); item_mut(&mut b[i]);",
        ));
    }
    for ty in ["bool", "f64", "char"] {
        rejects(
            &function(ty, "let x = b[[|i|]];"),
            &format!("an array index does not accept `{ty}`"),
        );
    }
    for body in ["let x = b[[|-1|]];", "b[[|-1|]] = 1;", "item(&b[[|-1|]]);"] {
        rejects(
            &function("i32", body),
            "array index `-1` cannot be negative",
        );
    }
    for index in ["9223372036854775807i64", "18446744073709551615u64"] {
        accepts(&function("i32", &format!("b[{index}] = 1;")));
    }
}

#[test]
fn nested_places_and_element_rules_follow_the_element_type() {
    accepts(&format!(
        "{PREFIX} struct P {{ x: i32, row: [i32; 2] }}
        fn f(b: &mut array.Array<P>, c: &mut array.Array<[i32; 2]>, i: u8) {{
            b[i].x += b[0].row[1]; b[0].row[i] = 2; item(&b[i].x); item_mut(&mut b[i].row[0]);
            c[i][1] = c[0][i]; item_mut(&mut c[i][i]); let p = b[0]; b[1] = p;
        }}
        fn g(b: &mut array.Array<Unit>, i: i64) {{ b[i]; b[i] = (); }}
        fn h<T: Copy>(b: &mut array.Array<T>) {{ let x = b[0]; b[1] = x; }}
        fn call(b: &mut array.Array<str>, c: &mut array.Array<Unit>) {{ h(&mut b); h(&mut c); }}"
    ));
    for (element, body) in [
        ("bool", "b[0] += true;"),
        ("str", "b[0] += \"x\";"),
        ("Unit", "let g = fn(x: &Unit) -> Unit {}; g(&b[0]);"),
    ] {
        let main =
            format!("{PREFIX} fn f(b: &mut array.Array<{element}>) {{ {body} }} fn main() {{}}");
        for profile in PROFILES {
            assert!(!errors(&main, profile).is_empty(), "{main}");
        }
    }
}

#[test]
fn element_reads_keep_the_move_checks_and_temporaries_must_be_bound() {
    let function = |body: &str| {
        format!(
            "{PREFIX} fn f(a: &mut array.Source<i32>, p: array.Array<i32>) {{ let mut xs = p; {body} }}"
        )
    };
    accepts(&function("item(&xs[0]); xs[1] = xs[0]; drop(&mut a, xs);"));
    for body in [
        "let x = xs[0]; drop(&mut a, xs); drop(&mut a, [|xs|]);",
        "xs[0] = 1; drop(&mut a, xs); drop(&mut a, [|xs|]);",
        "item_mut(&mut xs[0]); array.free(&mut a, xs); array.free(&mut a, [|xs|]);",
        "drop(&mut a, xs); let x = [|xs[0]|];",
    ] {
        rejects(&function(body), "use of moved value");
    }
    for (parameters, value) in [
        ("p: array.Array<i32>", "same(p)"),
        ("p: Holder", "same_holder(p).xs"),
    ] {
        rejects(
            &format!("{PREFIX} fn f({parameters}) {{ let x = [|{value}|][0]; }}"),
            "bind the `array.Array` to a variable before accessing its elements",
        );
    }
}

#[test]
fn whole_and_partial_ranges_are_lent_as_slices() {
    let shared = [
        "view(&B);",
        "view(&B[0..B.len]); view(&B[next()..2]);",
        "view(&B[1..1]); item(&B[0]);",
    ];
    let mutable = ["view_mut(&mut B);", "view_mut(&mut B[0..next()]);"];
    for base in WRITABLE {
        for statement in shared.iter().chain(&mutable) {
            accepts(&with(base, statement));
        }
    }
    for (function, name, _) in READ_ONLY {
        let base = (*function, *name);
        let root = name.split('.').next().unwrap();
        for statement in shared {
            accepts(&with(&base, statement));
        }
        let message = format!("cannot create mutable reference to immutable place `{root}`");
        rejects(&with(&base, "view_mut(&mut [|B|]);"), &message);
        rejects(&with(&base, "view_mut(&mut [|B|][0..1]);"), &message);
    }
}

#[test]
fn lent_ranges_need_the_same_element_and_ordered_constant_ends() {
    let function = |element: &str, body: &str| {
        format!("{PREFIX} fn f(b: &mut array.Array<{element}>) {{ {body} }}")
    };
    for argument in ["&b", "&b[0..1]"] {
        rejects(
            &function("i64", &format!("view([|{argument}|]);")),
            "expected `&[i32]`, found `&[i64]`",
        );
    }
    rejects(
        &function("i64", "view_mut([|&mut b|]);"),
        "expected `&mut [i32]`, found `&mut [i64]`",
    );
    // 配列と `alloc.Block` で、端点の診断は同じ文面になる。
    for ends in ["-1..1", "0..-1", "2..1"] {
        let messages = |parameter: &str, callee: &str| {
            let main = format!(
                "{PREFIX} fn g(x: &[u8]) {{}} fn f(b: {parameter}) {{ {callee}(&b[{ends}]); }} fn main() {{}}"
            );
            errors(&main, TargetProfile::Hosted)
                .into_iter()
                .map(|error| error.message)
                .collect::<Vec<_>>()
        };
        let array = messages("&array.Array<u8>", "g");
        assert!(!array.is_empty(), "{ends}");
        assert_eq!(array, messages("&alloc.Block", "g"), "{ends}");
    }
    for (parameters, value) in [
        ("p: array.Array<i32>", "same(p)"),
        ("p: Holder", "same_holder(p).xs"),
    ] {
        for range in ["", "[0..1]"] {
            rejects(
                &format!("{PREFIX} fn f({parameters}) {{ view(&[|{value}|]{range}); }}"),
                "bind the `array.Array` to a variable before borrowing its elements",
            );
        }
    }
    let unit = format!(
        "{PREFIX} fn g(x: &[Unit]) {{}} fn f(b: &array.Array<Unit>) {{ g(&b); }} fn main() {{}}"
    );
    for profile in PROFILES {
        assert!(!errors(&unit, profile).is_empty());
    }
}

#[test]
fn an_ordinary_reference_parameter_still_takes_the_array_itself() {
    accepts(&format!(
        "{PREFIX} fn whole<T>(x: &T) {{}} fn own<T: Copy>(x: &array.Array<T>) -> i64 {{ return x.capacity; }}
        fn f(b: &array.Array<i32>) {{ whole(&b); own(&b); view(&b); }}"
    ));
    rejects(
        &format!("{PREFIX} fn f(x: &[i32]) {{ number(x.len); same([|x|]); }}"),
        "a slice parameter cannot be used as a value",
    );
}

#[test]
fn a_loan_ends_with_the_call_and_does_not_hide_a_move() {
    let function = |body: &str| {
        format!(
            "{PREFIX} fn f(a: &mut array.Source<i32>, p: array.Array<i32>) {{ let mut xs = p; {body} }}"
        )
    };
    accepts(&function(
        "view(&xs[0..0]); array.push(&mut a, &mut xs, 1); view_mut(&mut xs); array.clear(&mut xs); drop(&mut a, xs);",
    ));
    for body in [
        "view(&xs); drop(&mut a, xs); drop(&mut a, [|xs|]);",
        "view_mut(&mut xs[0..0]); drop(&mut a, xs); drop(&mut a, [|xs|]);",
        "drop(&mut a, xs); view(&[|xs|]);",
    ] {
        rejects(&function(body), "use of moved value");
    }
}

#[test]
fn the_concrete_element_decides_what_a_generic_body_may_do() {
    let main = |body: &str, call: &str| {
        format!(
            "{PREFIX} fn see<T>(x: &T) {{}}
            fn g<T: Copy>(b: &mut array.Array<T>) {{ {body} }}
            fn f(b: &mut array.Array<{call}>) {{ g(&mut b); }} fn main() {{}}"
        )
    };
    for profile in PROFILES {
        for body in ["b[0]; b[1] = b[0];", "for x in b { b.len; }", "see(&b[0]);"] {
            assert_eq!(errors(&main(body, "i32"), profile), [], "{body}");
        }
        for body in ["b[0]; b[1] = b[0];", "for x in b { b.len; }"] {
            assert_eq!(errors(&main(body, "Unit"), profile), [], "{body}");
        }
        let found = errors(&main("see(&b[0]);", "Unit"), profile);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].message.contains("(in g::<Unit>"), "{found:?}");
    }
}
