//! `for` での走査と、走査中の保護を確かめます。
use super::*;
use crate::types::{BodyId, BodyOwner, ForEachSourcePlan};
use std::panic::{AssertUnwindSafe, catch_unwind};

const PREFIX: &str = "import array; import alloc; import std;
    struct Holder { xs: array.Array<i32>, ys: array.Array<i32>, id: i32 }
    fn make() -> array.Array<i32> { return make(); }
    fn make_holder() -> Holder { return make_holder(); }
    fn consume(xs: array.Array<i32>) {}
    fn change(h: &mut Holder) {}
    fn look(h: &Holder) {}
    fn item(x: &i32) {}
    fn item_mut(x: &mut i32) {}
    fn view(x: &[i32]) {}
    fn view_mut(x: &mut [i32]) {}
    fn whole(x: &array.Array<i32>) {}
    fn fail() -> std.Result<Unit, alloc.Error> {
        return std.Result::<Unit, alloc.Error>::Err(alloc.Error::OutOfMemory());
    }
    ";
const HELD: &str = "cannot change, mutably borrow or move this place while `x` borrows it";

fn accepts(body: &str) {
    let main = format!("{PREFIX}{body} fn main() {{}}");
    for profile in PROFILES {
        assert_eq!(errors(&main, profile), [], "{main}");
    }
}

fn rejects(marked: &str, message: &str) {
    let marked = format!("{PREFIX}{marked} fn main() {{}}");
    let (before, rest) = marked.split_once("[|").unwrap();
    let (text, after) = rest.split_once("|]").unwrap();
    let main = format!("{before}{text}{after}");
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
fn every_kind_of_place_and_element_can_be_walked() {
    accepts(
        "fn a(b: &array.Array<i32>) { for x in b { let y: i32 = x; } }
        fn c(b: &mut array.Array<str>) { for x in b { let y: str = x; } array.clear(&mut b); for x in b {} }
        fn d(h: &Holder) { for x in h.xs { item(&x); } }
        fn e(a: &mut array.Source<Unit>, b: array.Array<Unit>) { for x in b {} array.free(&mut a, b); }
        fn g<T: Copy>(b: &array.Array<T>, init: T) -> T { let mut last = init; for x in b { last = x; } return last; }
        fn call(b: &array.Array<[i32; 2]>, c: &array.Array<bool>) { let q: [i32; 2] = [1, 2]; g(&b, q); g(&c, true); }",
    );
    for base in ["make()", "make_holder().xs"] {
        rejects(
            &format!("fn f() {{ for x in [|{base}|] {{}} }}"),
            "bind the `array.Array` to a variable before iterating over it",
        );
    }
    rejects(
        "fn f(a: &array.Source<i32>) { for x in [|a|] {} }",
        "for-each requires a fixed-length array or an integer range",
    );
}

#[test]
fn changes_are_rejected_in_the_body_and_its_cleanup_on_every_exit() {
    for exit in ["", "continue;", "break;", "return;", "fail()?;"] {
        let (result, tail) = if exit.contains('?') {
            (
                "-> std.Result<Unit, alloc.Error>",
                "return std.Result::<Unit, alloc.Error>::Ok(());",
            )
        } else {
            ("", "")
        };
        for action in [
            "[|xs[0]|] = 1;",
            "[|xs[0]|] += 1;",
            "item_mut([|&mut xs[0]|]);",
            "view_mut([|&mut xs|]);",
            "view_mut([|&mut xs[0..0]|]);",
            "array.push(&mut a, [|&mut xs|], 1);",
            "array.reserve(&mut a, [|&mut xs|], 0);",
            "array.pop([|&mut xs|]);",
            "array.clear([|&mut xs|]);",
            "array.free(&mut a, [|xs|]);",
            "consume([|xs|]);",
            "[|xs|] = make();",
        ] {
            for action in [action.to_owned(), format!("defer {{ {action} }}")] {
                rejects(
                    &format!(
                        "fn f(a: &mut array.Source<i32>, p: array.Array<i32>) {result} {{
                            let mut xs = p; for x in xs {{ {action} {exit} }} {tail}
                        }}"
                    ),
                    HELD,
                );
            }
        }
    }
    rejects(
        "fn f(h: &mut Holder) { for x in h.xs { change([|&mut h|]); } }",
        HELD,
    );
    rejects(
        "fn f(xs: &mut array.Array<i32>) { for x in xs { for y in xs { break; } array.clear([|&mut xs|]); } }",
        HELD,
    );
}

#[test]
fn reads_and_other_places_stay_usable_and_the_loan_ends_with_the_loop() {
    accepts(
        "fn f(h: &mut Holder) {
            for x in h.xs {
                item(&h.xs[0]); view(&h.xs); view(&h.xs[0..1]); whole(&h.xs); look(&h);
                h.id = h.xs[0] + x; h.id += 1; h.ys[0] = x; item_mut(&mut h.ys[0]); array.clear(&mut h.ys);
                for y in h.xs { h.id += y; }
                if (h.xs.len == h.xs.capacity) { break; }
            }
            h.xs[0] = 1; array.clear(&mut h.xs); change(&mut h);
        }
        fn g(a: &mut array.Source<i32>, xs: array.Array<i32>, other: &mut array.Array<i32>) -> std.Result<Unit, alloc.Error> {
            defer array.free(&mut a, xs);
            for x in xs {
                defer item(&x);
                array.clear(&mut other);
                if x == 1 { continue; }
                if x == 2 { break; }
                if x == 3 { return std.Result::<Unit, alloc.Error>::Ok(()); }
                fail()?;
            }
            for x in xs {}
            return std.Result::<Unit, alloc.Error>::Ok(());
        }",
    );
    for body in [
        "for x in xs {} array.free(&mut a, xs); array.free(&mut a, [|xs|]);",
        "array.free(&mut a, xs); for x in [|xs|] {}",
    ] {
        rejects(
            &format!("fn f(a: &mut array.Source<i32>, xs: array.Array<i32>) {{ {body} }}"),
            "use of moved value",
        );
    }
}

#[test]
fn every_loop_has_one_plan_that_copies_only_the_array_value() {
    let main = "import array; fn f<T: Copy>(xs: &array.Array<T>) { for x in xs {} }
        fn call(a: &array.Array<i32>, b: &array.Array<bool>) { f(&a); f(&b); } fn main() {}";
    let at = main.find("for x").unwrap();
    let site = Span::new(at, at + 3);
    for profile in PROFILES {
        let (mut loaded, std) = load_from(main, [ARRAY, HEAP], profile);
        let mut program = analyze_loaded(&mut loaded, std).unwrap();
        program.check_string_plans();
        let ids: Vec<_> = program
            .defined_functions()
            .filter(|(id, function)| program.is_instance(*id) && function.name.value == "f")
            .map(|(id, _)| id)
            .collect();
        assert_eq!(ids.len(), 2);
        for &id in &ids {
            let model = program
                .body_semantics(BodyId::Function(BodyOwner::Concrete(id)))
                .unwrap();
            let plan = model.foreach_plan_at(site).unwrap();
            let ForEachSourcePlan::Buffer { ty, .. } = &plan.source else {
                panic!("{plan:?}");
            };
            let ResolvedType::Struct(array) = ty else {
                panic!("{ty:?}");
            };
            assert_eq!(
                program.array_type(*array),
                Some((ArrayType::Array, &plan.binding.ty))
            );
        }
        program.body_mut(Some(ids[1])).foreach_sources.clear();
        assert!(catch_unwind(AssertUnwindSafe(|| program.check_string_plans())).is_err());
    }
}
