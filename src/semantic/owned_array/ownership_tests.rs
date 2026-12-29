//! 内部表現の保護と、既存の所有規則の適用を確かめます。
use super::*;

const PREFIX: &str = "import array; import alloc; import std;
    struct Holder { xs: array.Array<i32>, n: i64 }
    struct Pair { a: array.Source<i32>, xs: array.Array<i32> }
    fn keep(xs: array.Array<i32>) {}
    fn look(xs: &array.Array<i32>) {}
    fn touch(a: &mut array.Source<i32>, xs: &mut array.Array<i32>) {}
    ";

fn accepts(body: &str) {
    let main = format!("{PREFIX}{body} fn main() {{}}");
    for profile in PROFILES {
        assert_eq!(errors(&main, profile), [], "{profile:?}: {main}");
    }
}

/// `@` を付けた位置から `marked` までに、この1件だけが出ることを確かめます。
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

#[test]
fn the_types_cannot_be_built_taken_apart_or_looked_into() {
    for ty in ["Array", "Source"] {
        let message =
            |operation: &str| format!("`array.{ty}` {operation}; use the operations of `array`");
        for body in [
            "fn f() { array.@TY::<i32> { element: 1 }; }",
            "fn f() -> array.TY<i32> { return array.@TY::<i32> { element: 1 }; }",
            "fn f<T: Copy>(v: T) { array.@TY::<T> { element: v }; }",
            "fn f<T: Copy>(v: T) { array.@TY::<T> { element: v }; } fn g() { f(1); f(()); }",
            "fn f() { let g = fn() -> Unit { array.@TY::<i32> { element: 1 }; }; g(); }",
            "fn f() { std.Option::<array.TY<i32>>::Some(array.@TY::<i32> { element: 1 }); }",
        ] {
            rejects(
                &body.replace("TY", ty),
                ty,
                &message("cannot be constructed directly"),
            );
        }
        let pattern = format!("array.{ty}");
        for body in [
            "fn f(x: array.TY<i32>) { let @array.TY { .. } = x; }",
            "fn f(x: array.TY<i32>) { let @array.TY { element: e } = x; e; }",
            "fn f<T: Copy>(x: array.TY<T>) { let @array.TY { .. } = x; }",
            "struct In { x: array.TY<i32> } fn f(o: In) { let In { x: @array.TY { .. } } = o; }",
        ] {
            rejects(
                &body.replace("TY", ty),
                &pattern,
                &message("cannot be destructured"),
            );
        }
        for body in [
            "fn f(x: &array.TY<i32>) { x.@element; }",
            "fn f(x: &mut array.TY<i32>) { x.@element = 1; }",
            "fn f(x: &mut array.TY<i32>) { x.@element += 1; }",
            "fn g(v: &i32) {} fn f(x: &array.TY<i32>) { g(&x.@element); }",
            "struct In { x: array.TY<i32> } fn f(o: &In) { o.x.@element; }",
            "fn f<T: Copy>(x: &array.TY<T>) { x.@element; } fn g(x: &array.TY<i32>) { f(&x); }",
        ] {
            rejects(
                &body.replace("TY", ty),
                "element",
                &message("does not expose field `element`"),
            );
        }
        rejects(
            &format!("fn f(x: &array.{ty}<i32>) {{ x.@data; }}"),
            "data",
            &message("does not expose field `data`"),
        );
    }
}

#[test]
fn a_struct_that_holds_the_types_can_be_taken_apart() {
    accepts(
        "fn f(a: &mut array.Source<i32>, h: Holder) {
            let Holder { xs: inner, n: _ } = h;
            array.free(&mut a, inner);
        }
        fn g(p: Pair) {
            let Pair { a: source, xs: xs } = p;
            let mut a = source;
            array.free(&mut a, xs);
            array.finish(a);
        }
        struct Bag<T> { xs: array.Array<T> }
        fn h<T: Copy>(a: &mut array.Source<T>, b: Bag<T>) {
            let Bag { xs: inner } = b;
            array.free(&mut a, inner);
        }",
    );
}

#[test]
fn values_move_and_forgotten_ones_are_not_errors() {
    accepts(
        "fn give(xs: array.Array<i32>) -> array.Array<i32> { return xs; }
        fn f(a: array.Source<i32>, xs: array.Array<i32>) { let b = a; let ys = give(xs); look(&ys); }
        fn g() { let a = array.fixed::<i32>(4); }",
    );
    for (body, name) in [
        ("array.free(&mut a, xs); array.free(&mut a, @xs);", "xs"),
        ("array.free(&mut a, xs); look(&@xs);", "xs"),
        ("keep(xs); array.free(&mut a, @xs);", "xs"),
        ("let ys = xs; keep(ys); keep(@xs);", "xs"),
        ("keep(xs); let h = Holder { xs: @xs, n: 1 }; h;", "xs"),
        ("array.finish(a); array.finish(@a); keep(xs);", "a"),
        ("array.finish(a); array.free(&mut @a, xs);", "a"),
        (
            "let mut b = a; array.free(&mut @a, xs); array.finish(b);",
            "a",
        ),
    ] {
        rejects(
            &format!(
                "fn f(p: array.Source<i32>, xs: array.Array<i32>) {{ let mut a = p; {body} }}"
            ),
            name,
            "use of moved value",
        );
    }
}

#[test]
fn changes_need_a_mutable_place() {
    for parameter in ["xs: array.Array<i32>", "xs: &array.Array<i32>"] {
        for call in [
            "array.reserve(&mut a, &mut @xs, 1);",
            "array.push(&mut a, &mut @xs, 1);",
            "array.pop(&mut @xs);",
            "array.clear(&mut @xs);",
        ] {
            rejects(
                &format!("fn f(a: &mut array.Source<i32>, {parameter}) {{ {call} }}"),
                "xs",
                "cannot create mutable reference to immutable place `xs`",
            );
        }
    }
    for parameter in ["xs: array.Array<i32>", "xs: &array.Array<i32>"] {
        rejects(
            &format!("fn f(a: &mut array.Source<i32>, {parameter}) {{ touch(&mut a, &mut @xs); }}"),
            "xs",
            "cannot create mutable reference to immutable place `xs`",
        );
    }
    rejects(
        "fn f(a: array.Source<i32>) { array.create(&mut @a, 0); }",
        "a",
        "cannot create mutable reference to immutable place `a`",
    );
}

#[test]
fn neither_type_crosses_the_c_boundary() {
    for ty in ["array.Array<i32>", "array.Source<i32>"] {
        for (body, kind) in [
            ("extern \"C\" fn take(x: @TY);", "external"),
            ("extern \"C\" fn make() -> @TY;", "external"),
            ("#[export] fn take(x: @TY) {}", "exported"),
            ("#[export] fn make() -> @TY { return make(); }", "exported"),
        ] {
            rejects(
                &body.replace("TY", ty),
                ty,
                &format!(
                    "generic types cannot be used in {kind} function types at the external C boundary"
                ),
            );
        }
    }
    for (body, kind) in [
        ("extern \"C\" fn take(h: @Holder);", "external"),
        ("#[export] fn take(h: @Holder) {}", "exported"),
    ] {
        rejects(
            body,
            "Holder",
            &format!(
                "generic types cannot be used in {kind} function types at the external C boundary"
            ),
        );
    }
}

#[test]
fn raw_storage_and_other_element_types_are_not_accepted() {
    let cases = [
        (
            "extern \"C\" fn raw() -> i64; fn f() { look(&raw()); }",
            "requires a place",
        ),
        (
            "fn f(q: [i32; 3]) { look(&q); }",
            "expected `array.Array<i32>`",
        ),
        ("fn f(q: &[i32]) { look(&q); }", ""),
        (
            "fn f(q: [i32; 3]) { keep(q); }",
            "expected `array.Array<i32>`",
        ),
        ("fn f(n: i64) { keep(n); }", "expected `array.Array<i32>`"),
        (
            "fn f(xs: array.Array<i64>) { keep(xs); }",
            "expected `array.Array<i32>`",
        ),
        (
            "fn f(b: alloc.Block) { keep(b); }",
            "expected `array.Array<i32>`",
        ),
        (
            "fn f(a: &mut alloc.Fixed, xs: array.Array<i32>) { array.free(&mut a, xs); }",
            "",
        ),
    ];
    for (body, message) in cases {
        let main = format!("{PREFIX}{body} fn main() {{}}");
        for profile in PROFILES {
            let found = errors(&main, profile);
            assert_eq!(found.len(), 1, "{main}: {found:?}");
            assert!(found[0].message.contains(message), "{main}: {found:?}");
        }
    }
}
