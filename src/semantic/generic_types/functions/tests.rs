use super::*;
use crate::lexer::Lexer;
use crate::modules::{InMemoryModuleSource, load_program};
use crate::parser::Parser;

fn check(source: &str) -> Vec<Diagnostic> {
    check_calls(source).1
}

fn check_calls(source: &str) -> (typing::CallFunctionTable, Vec<Diagnostic>) {
    let mut parser = Parser::new(Lexer::new(source.to_owned()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    let (bodies, diagnostics, _) = check_function_bodies(&program, None);
    (bodies.call_functions, diagnostics)
}

fn rejects(source: &str, rejected: &str, message: &str) {
    let diagnostics = check(source);
    assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
    let diagnostic = &diagnostics[0];
    let start = source.rfind(rejected).unwrap();
    assert_eq!(
        &source[diagnostic.span.start..diagnostic.span.end],
        rejected
    );
    assert_eq!(diagnostic.span.start, start, "{source}");
    assert!(
        diagnostic.message.contains(message),
        "{source}: {diagnostic:?}"
    );
}

#[test]
fn opaque_parameters_have_distinct_identity_and_a_separate_value_namespace() {
    for source in [
        "fn identity<T>(T: T) -> T { let x: T = T; return x; }",
        "struct T {} fn identity<T>(x: T) -> T { let y: T = x; return y; }",
        "fn pair<T, U>(x: T, y: U) -> U { return y; }",
        "pub fn f<T>(x: Hidden<T>) {} struct Hidden<T> {}",
    ] {
        assert_eq!(check(source), [], "{source}");
    }
    rejects(
        "fn bad<T, U>(x: T) -> U { return x; }",
        "x",
        "expected `U`, found `T`",
    );
    rejects(
        "fn work<T>(ok: bool, x: T) -> T { if (ok) { return x; } }",
        "work",
        "does not return",
    );
}

#[test]
fn declaration_names_and_opaque_constructors_are_checked() {
    for (source, site, message) in [
        ("fn f<f>() {}", "f", "conflicts with its function"),
        ("fn f<T, T>() {}", "T", "duplicate type parameter"),
        ("fn main<T>() {}", "T", "entry function"),
        (
            "#[export] fn exported<T>() {}",
            "exported",
            "cannot be exported",
        ),
        ("fn dup<T>() {} fn dup() {}", "dup", "duplicate function"),
        (
            "struct Name {} fn Name<T>() {}",
            "Name",
            "conflicts with struct",
        ),
        (
            "struct S {} fn f<S>() { let s = S {}; }",
            "S",
            "cannot construct",
        ),
        (
            "enum E { V } fn f<E>() { let e = E::V(); }",
            "E",
            "cannot construct",
        ),
        (
            "enum E { V } fn f<E>(e: E) { match (e) { _ => {} } }",
            "e",
            "`match` scrutinee must be an enum, a struct, a tuple, an array, an integer, `bool`, `str`, `f32`, or `f64`, found `E`",
        ),
    ] {
        rejects(source, site, message);
    }
}

#[test]
fn calls_substitute_before_checking_literals_and_arguments() {
    let source = concat!(
        "fn first<T, U>(a: T, b: U) -> T { return a; } ",
        "fn f<T>(x: T) -> T { return first::<T, u8>(x, 255); } ",
        "fn loopback<T>(x: T) -> T { return loopback::<T>(x); }",
    );
    assert_eq!(check(source), []);
    assert_eq!(check("fn f<T>(x: T) {} fn g<T>(x: T) { f(x); }"), []);
    for (source, site, message) in [
        (
            "fn f<T>() {} fn g<T>() { f::<T, i32>(); }",
            "<T, i32>",
            "expected 1 type argument",
        ),
        (
            "fn f() {} fn g<T>() { f::<T>(); }",
            "<T>",
            "only generic functions",
        ),
        (
            "extern \"C\" fn f(); fn g<T>() { f::<T>(); }",
            "<T>",
            "only generic functions",
        ),
        (
            "fn f<T>() {} fn g<T>() { let value = f; }",
            "f",
            "cannot be used as values",
        ),
        (
            "fn f<T>() {} fn g<T>() { f::<T>(1); }",
            "f",
            "takes 0 argument(s)",
        ),
        (
            "fn f<T>(v: T) {} fn g<T, U>(v: U) { f::<T>(v); }",
            "v",
            "expected `T`, found `U`",
        ),
        (
            "fn f<T>(v: T) {} fn g<T>() { f::<u8>(256); }",
            "256",
            "does not fit",
        ),
        (
            "fn f<T>() {} fn g<T>() { f::<&i32>(); }",
            "&",
            "only allowed as function parameter",
        ),
        (
            "fn f<T>() {} fn g<T>() { checked_add::<i32>(1, 2); }",
            "<i32>",
            "built-in operations",
        ),
        (
            "fn f<T>() { wrapping_add::<i32>(1, 2); }",
            "<i32>",
            "built-in operations",
        ),
        (
            "fn f<T>() {} fn g<T>() { let f = 0; f::<T>(); }",
            "f",
            "is a variable",
        ),
    ] {
        rejects(source, site, message);
    }
}

#[test]
fn closed_types_and_substituted_signatures_are_checked_in_unused_bodies() {
    for (source, site, message) in [
        (
            "fn f<T>() { let a: [i64; 2305843009213693952] = missing; }",
            "[i64; 2305843009213693952]",
            "object size exceeds",
        ),
        (
            "#[move] struct Owned {} fn g<T>(a: [Owned; 1]) {}",
            "[Owned; 1]",
            "array element types",
        ),
        (
            "#[move] struct Owned {} fn f<T>() {} fn g<T>() { f::<[Owned; 1]>(); }",
            "[Owned; 1]",
            "array element types",
        ),
        (
            "fn f<T>(x: [T; 1]) {} #[move] struct Owned {} fn g<T>() { f::<Owned>(missing); }",
            "<Owned>",
            "array element types",
        ),
        (
            "fn f<T>(x: [T; 2305843009213693952]) {} fn g<T>() { f::<i64>(missing); }",
            "<i64>",
            "object size exceeds",
        ),
    ] {
        let diagnostics = check(source);
        let start = source.rfind(site).unwrap();
        assert!(
            diagnostics
                .iter()
                .any(|d| d.span == Span::new(start, start + site.len())
                    && d.message.contains(message)),
            "{source}: {diagnostics:?}"
        );
        if source.contains("missing") {
            assert!(
                diagnostics.iter().any(|d| d.message.contains("missing")),
                "{source}: {diagnostics:?}"
            );
        }
    }
    assert_eq!(check("fn f<T>() -> Unit {}"), []);
    assert_eq!(check("fn f<T>(x: Unit) {}"), []);
    assert_eq!(check("fn f<T>() {} fn g<T>() { f::<Unit>(); }"), []);
}

#[test]
fn schema_failures_do_not_hide_independent_errors() {
    let source = concat!(
        "struct Grow<V> { child: Grow<[V; 1]> } ",
        "struct Cycle<V> { child: Cycle<V> } ",
        "struct Box<V> { value: V } ",
        "fn f<T>(a: Grow<T>, b: Cycle<T>, c: Box<T>) { c.missing; }",
    );
    let diagnostics = check(source);
    for message in [
        "unbounded generic type expansion",
        "infinite size",
        "missing",
    ] {
        assert!(
            diagnostics.iter().any(|d| d.message.contains(message)),
            "{diagnostics:?}"
        );
    }
}

#[test]
fn opaque_values_cannot_supply_concrete_categories() {
    for (body, site, message) in [
        ("x + x;", "x", "does not accept"),
        ("x == x;", "x", "does not accept"),
        ("x & x;", "x", "does not accept"),
        ("x << x;", "x", "does not accept"),
        ("~x;", "x", "does not accept"),
        ("!x;", "x", "does not accept"),
        ("x && x;", "x", "does not accept"),
        ("x || x;", "x", "does not accept"),
        ("if (x) {}", "x", "bool"),
        ("while (x) {}", "x", "bool"),
        ("x as i32;", "x as i32", "conversion"),
        ("1 as T;", "1 as T", "conversion"),
        ("x.field;", "x", "member access"),
        ("x[0];", "x", "indexing does not accept"),
        ("[1][x];", "x", "index does not accept"),
        ("wrapping_add(x, x);", "x", "does not accept"),
        (
            "match (x) { _ => {} }",
            "x",
            "`match` scrutinee must be an enum, a struct, a tuple, an array, an integer, `bool`, `str`, `f32`, or `f64`, found `T`",
        ),
    ] {
        let source = format!("fn f<T>(x: T) {{ {body} }}");
        let diagnostics = check(&source);
        let start = source.find(body).unwrap() + body.find(site).unwrap();
        let cause = Span::new(start, start + site.len());
        assert!(
            diagnostics.iter().any(|d| d.span.start <= cause.start
                && cause.end <= d.span.end
                && d.message.contains(message)),
            "{source}: {diagnostics:?}"
        );
    }
}

#[test]
fn ownership_distinguishes_stored_types_from_phantom_arguments() {
    for source in [
        "struct Phantom<T> { mark: i32 } fn f<T>(p: Phantom<T>) -> Phantom<T> { let q = p; return p; }",
        "fn f<T>(a: [T; 2]) -> [T; 2] { return a; }",
        "fn f<T>(x: T, y: T) -> [T; 2] { return [x, y]; }",
        "struct Box<T> { id: i32, value: T } fn f<T>(b: Box<T>, r: &mut Box<T>) -> Box<T> { r.id = b.id; return b; }",
        "struct Box<T> { id: i32, value: T } fn f<T>(x: T) -> Box<T> { let mut b = Box::<T> { id: 0, value: x }; b.id = 1; return b; }",
    ] {
        assert_eq!(check(source), [], "{source}");
    }
    for (source, site, message) in [
        ("fn f<T>(x: T) -> T { let y = x; return x; }", "x", "moved"),
        ("fn f<T>(x: T) -> [T; 2] { return [x, x]; }", "x", "moved"),
        (
            "fn f<T>(a: [T; 1]) -> T { return a[0]; }",
            "a[0]",
            "move an element",
        ),
        (
            "fn f<T>(a: &mut [T; 1], x: T) { a[0] = x; }",
            "a[0]",
            "replace a move array element",
        ),
        (
            "struct Box<T> { value: T } fn f<T>(b: Box<T>, x: T) { b.value = x; }",
            "b.value",
            "immutable",
        ),
        (
            "struct Box<T> { value: T } fn f<T>(b: &mut Box<T>, x: T) { b.value = x; }",
            "b.value",
            "replace a move field",
        ),
        (
            "struct Box<T> { value: T } fn f<T>(x: T, y: T) { let mut b = Box::<T> { value: x }; b.value = y; }",
            "b.value",
            "replace a move field",
        ),
    ] {
        rejects(source, site, message);
    }
}

#[test]
fn references_and_defer_share_place_and_move_rules() {
    for source in [
        "fn use_ref<T>(x: &T) {} fn f<T>(x: &T) { use_ref::<T>(&x); }",
        "fn use_ref<T>(x: &mut T) {} fn f<T>(a: &mut [T; 1]) { use_ref::<T>(&mut a[0]); }",
        "fn use_ref<T>(x: &T) {} fn f<T>(a: [T; 1]) { defer use_ref::<T>(&a[0]); }",
        "fn log<T>(x: &T) {} fn f<T>(x: T) { defer log::<T>(&x); }",
    ] {
        assert_eq!(check(source), [], "{source}");
    }
    for (source, site, message) in [
        (
            "fn f<T>(a: &T) -> T { return a; }",
            "a",
            "move a value through a reference",
        ),
        (
            "fn f<T>(a: &mut T, x: T) { a = x; }",
            "a",
            "replace a move value through a reference",
        ),
        (
            "fn f<T>(x: T) { let r = &x; }",
            "&",
            "references are only allowed",
        ),
        (
            "fn f<T>(x: T) -> &T { return x; }",
            "&",
            "reference types are only allowed",
        ),
        ("fn f<T>(x: &&T) {}", "&&", "references to references"),
        (
            "fn r<T>(x: &T) {} fn f<T>(a: [T; 1]) { r::<T>(&a[1]); }",
            "1",
            "out of range",
        ),
        (
            "fn r<T>(x: &T, y: &mut T) {} fn f<T>(a: &mut [T; 1]) { r::<T>(&a[0], &mut a[0]); }",
            "&mut a[0]",
            "overlapping",
        ),
        (
            "fn r<T>(x: T, y: &T) {} fn f<T>(x: T) { r::<T>(x, &x); }",
            "&x",
            "reference argument overlaps a move",
        ),
        (
            "fn r<T>(x: &T) {} fn f<T>(x: T) { let y = x; defer r::<T>(&x); }",
            "x",
            "moved",
        ),
        (
            "fn r<T>(x: &mut T) {} fn f<T>(a: [T; 1]) { r::<T>(&mut a[0]); }",
            "a[0]",
            "mutable reference to immutable place",
        ),
        (
            "struct Tagged<T> { id: i32, data: T } fn log(x: i32) {} fn f<T>(s: Tagged<T>) -> Tagged<T> { defer log(s.id); return s; }",
            "s",
            "protected by defer",
        ),
    ] {
        rejects(source, site, message);
    }
}

#[test]
fn imported_types_and_standard_enum_schema() {
    let root = concat!(
        "import library; import std; ",
        "fn unwrap_or<T>(o: std.Option<T>, d: T) -> T { return match (o) { ",
        "std.Option::Some(value) => value, std.Option::None() => d }; } ",
        "fn pack<T, E>(x: T) -> std.Result<T, E> { return std.Result::<T, E>::Ok(x); } ",
        "fn some<T>(x: T) -> std.Option<T> { return std.Option::<T>::Some(x); } ",
        "fn result_or<T, E>(r: std.Result<T, E>, d: T) -> T { return match (r) { ",
        "std.Result::Ok(value) => value, std.Result::Err(_) => d }; } ",
        "fn call<A>(x: library.A) -> library.A { return library.id::<library.A>(x); }",
    );
    let library = "pub struct A {} pub fn id<T>(t: T) -> T { return t; }";
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", root);
    sources.add_file("library.cyt", library);
    let loaded = load_program("main.cyt", &sources).unwrap();
    let (bodies, diagnostics, _) = check_function_bodies(&loaded.program, None);
    assert_eq!(diagnostics, []);
    let edge = bodies.call_functions.generic_calls.values().next().unwrap();
    assert_eq!(
        edge.type_arguments,
        std::slice::from_ref(&edge.signature.return_type)
    );
}

#[test]
fn enum_patterns_check_payload_ownership_and_opaque_shadowing() {
    let prefix = "enum Maybe<U> { Empty, Value(U) } ";
    assert_eq!(
        check(&format!(
            "{prefix} fn f<T>(o: Maybe<T>) {{ match (&o) {{ Maybe::Empty() => {{}}, Maybe::Value(_) => {{}} }} }}"
        )),
        []
    );
    for (body, site, message) in [
        (
            "fn f<T>(o: Maybe<T>) { match (&o) { Maybe::Empty() => {}, Maybe::Value(x) => {} } }",
            "x",
            "cannot bind a move payload",
        ),
        (
            "fn f<T>(o: Maybe<T>) { match (o) { Maybe::Empty() => {} } }",
            "match (o) { Maybe::Empty() => {} }",
            "missing variant(s): Value",
        ),
        (
            "fn f<Maybe>(o: i32) { match (o) { Maybe::Empty() => {} } }",
            "Maybe::Empty()",
            "a variant pattern cannot match `i32`",
        ),
        (
            "fn f<T>(o: Maybe<T>) { match (o) { Maybe::Empty() => {}, Maybe::Value(_) => {} } let x = o; }",
            "o",
            "moved",
        ),
    ] {
        let source = format!("{prefix}{body}");
        let diagnostics = check(&source);
        let start = source.rfind(site).unwrap();
        assert!(
            diagnostics
                .iter()
                .any(|d| d.span == Span::new(start, start + site.len())
                    && d.message.contains(message)),
            "{source}: {diagnostics:?}"
        );
    }
}

#[test]
fn array_patterns_check_known_lengths_in_generic_bodies() {
    rejects(
        "fn f<T>(v: [T; 2]) { match (v) { [_] => {}, _ => {} } }",
        "[_]",
        "expected an array pattern with 2 elements, found 1",
    );
}

#[test]
fn a_type_parameter_cannot_name_a_struct_pattern() {
    rejects(
        "struct Packet { data: bool } struct A { data: bool } fn f<Packet>(v: A) { match (v) { Packet { data: _ } => {} } }",
        "Packet",
        "opaque type parameter `Packet` cannot name a match pattern",
    );
    rejects(
        "struct Box<T> { data: T } enum Wrap<U> { Some(U) } fn f<T>(v: Wrap<T>) { match (v) { Wrap::Some(Box { data: _ }) => {} } }",
        "Box { data: _ }",
        "a struct pattern cannot match `T`",
    );
}

#[test]
fn patterns_reject_literal_and_variant_shapes_at_an_opaque_payload() {
    for (pattern, message) in [
        ("0", "an integer literal pattern cannot match `T`"),
        ("0.0", crate::semantic::patterns::FLOAT_PATTERN_REJECTED),
        (r#""text""#, "a string literal pattern cannot match `T`"),
        ("Missing::V()", "a variant pattern cannot match `T`"),
    ] {
        rejects(
            &format!(
                "enum Box<U> {{ Some(U) }} fn f<T>(x: Box<T>) {{ match (x) {{ Box::Some({pattern}) => {{}} }} }}"
            ),
            pattern,
            message,
        );
    }
}

#[test]
fn modules_check_public_signatures_and_checked_operations() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "library.cyt",
        concat!(
            "pub struct Phantom<V> {} struct Hidden {} ",
            "pub fn leak<T>(value: Phantom<[Hidden; 1]>) {} ",
        ),
    );
    sources.add_file("main.cyt", "import library; fn wrong<library>() {}");
    let loaded = load_program("main.cyt", &sources).unwrap();
    let diagnostics = check_function_bodies(&loaded.program, None).1;
    assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    assert!(diagnostics[0].message.contains("conflicts with"));
    assert_eq!(diagnostics[0].span, Span::new(25, 32));
    assert!(diagnostics[1].message.contains("not public"));

    sources.add_file(
        "main.cyt",
        "import std; fn f<T>(x: T) { checked_add(x, 1); }",
    );
    let failure =
        crate::compile_program("main.cyt", &sources, crate::TargetProfile::Hosted).unwrap_err();
    assert!(
        failure
            .diagnostics
            .iter()
            .any(|d| d.message.contains("does not accept `T`") && d.span == Span::new(40, 41)),
        "{:?}",
        failure.diagnostics
    );

    sources.add_file(
        "main.cyt",
        "import std; fn f<T>() { checked_add::<i32>(1, 2); }",
    );
    let (mut loaded, std) = crate::modules::load_for_compilation("main.cyt", &sources).unwrap();
    let checked = crate::checked_operations::attach(&mut loaded, std.unwrap());
    assert!(checked.helper_module.is_none());
    let diagnostics = check_function_bodies(&loaded.program, Some(checked)).1;
    assert_eq!(
        diagnostics,
        [Diagnostic::new(
            "built-in operations do not accept explicit type arguments",
            Span::new(37, 42)
        )]
    );
}

#[test]
fn closed_calls_do_not_expand_a_shadowed_declaration_or_check_a_callee_instance() {
    rejects(
        "fn require<T>(x: [T; 1]) {} #[move] struct Owned {} fn f<T>() { let require = 1; require::<Owned>(0); }",
        "require",
        "is a variable",
    );
    assert_eq!(
        check("fn f<T>(x: T) -> T { return f::<T>(x); } fn g<T>() { f::<i32>(1); }"),
        []
    );
    assert_eq!(
        check(
            "fn index<T>() -> i32 { return 0; } fn use_ref<T>(x: &T) {} fn f<T>(a: [T; 1]) { use_ref::<T>(&a[index::<T>()]); }"
        ),
        []
    );
}

#[test]
fn call_targets_are_discovered_after_their_context_types_are_known() {
    for body in [
        "fn pass<T>(v: [T; 1]) -> [T; 1] { return v; } fn f<T>(x: T) -> [T; 1] { return pass::<T>([id::<T>(x)]); }",
        "fn f<T>(x: T, y: T) -> T { let mut v = id::<T>(x); v = id::<T>(y); return v; }",
    ] {
        let source = format!("fn id<T>(x: T) -> T {{ return x; }} {body}");
        let (calls, diagnostics) = check_calls(&source);
        assert_eq!(diagnostics, [], "{source}");
        assert_eq!(calls.generic_calls.len(), 2, "{source}");
    }
    let source = "fn id<T>(x: T) -> T { return x; } fn pass<T>(x: T) {} fn f<T>() { pass::<[i32; 1]>([id::<Unit>(0)]); }";
    let start = source.find('0').unwrap();
    assert_eq!(
        check(source),
        [Diagnostic::new(
            "expected `Unit`, found `i32`",
            Span::new(start, start + 1),
        )]
    );
}

#[test]
fn inferred_generic_body_literals_keep_explicit_diagnostics() {
    for (literal, rejected, message) in [
        ("1", "1", "expected `T`, found `i32`"),
        (
            "2147483648",
            "2147483648",
            "`2147483648` does not fit in `i32` and needs a type annotation",
        ),
        (
            "1 << 32",
            "32",
            "shift count `32` is out of range for `i32`: expected 0 to 31",
        ),
    ] {
        for callee in ["first", "first::<T>"] {
            let source = format!(
                "fn first<T>(a: T, b: T) -> T {{ return a; }} fn g<T>(x: T) {{ {callee}(x, {literal}); }}"
            );
            let start = source.rfind(rejected).unwrap();
            assert_eq!(
                check(&source),
                [Diagnostic::new(
                    message,
                    Span::new(start, start + rejected.len())
                )],
                "{source}"
            );
        }
    }
}
#[test]
fn inferred_invalid_closed_type_arguments_point_to_the_callee() {
    for (setup, ty, message) in [
        (
            "let x: c_int = 1 as c_int;",
            "c_int",
            "C integer type `c_int` can only be used at the C boundary and in local variables; convert with `as`",
        ),
        (
            "let x: (i32, i32) = (1, 2);",
            "(i32, i32)",
            "tuple types are only supported in ordinary value declarations",
        ),
    ] {
        let prefix = format!("fn take<T>(x: T) {{}} fn g<U>() {{ {setup} ");
        let source = format!("{prefix}take(x); }}");
        let explicit = format!("{prefix}take::<{ty}>(x); }}");
        let start = source.rfind("take(").unwrap();
        assert_eq!(
            check(&source),
            [Diagnostic::new(message, Span::new(start, start + 4))]
        );
        let written_start = explicit.rfind(ty).unwrap();
        assert_eq!(
            check(&explicit),
            [Diagnostic::new(
                message,
                Span::new(written_start, written_start + ty.len())
            )]
        );
    }
}
