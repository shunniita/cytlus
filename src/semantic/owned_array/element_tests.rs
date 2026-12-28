//! 要素型の可否と、違反を報告する位置を確かめます。
use super::*;

const PREFIX: &str = "import array; import alloc; import std; import string;
    #[move] struct Moved { n: i32 }
    struct Box<U> { value: U }
    struct Bag<U> { xs: array.Array<U> }
    enum Maybe<U> { No, Yes(array.Source<U>) }
    ";

fn accepts(body: &str) {
    let main = format!("{PREFIX}{body} fn main() {{}}");
    for profile in PROFILES {
        assert_eq!(errors(&main, profile), [], "{profile:?}: {main}");
    }
}

fn missing(parameter: &str) -> String {
    format!("type parameter `{parameter}` is missing built-in bound `Copy`")
}

fn not_copy(ty: &str) -> String {
    format!("`{ty}` does not satisfy built-in bound `Copy`")
}

/// `[|` と `|]` で囲んだ範囲を取り出し、印を除いたソースと一緒に返します。
fn marked(body: &str) -> (String, Vec<Span>) {
    let source = format!("{PREFIX}{body}");
    let mut parts = source.split("[|");
    let mut main = parts.next().unwrap().to_owned();
    let mut spans = Vec::new();
    for part in parts {
        let (inside, rest) = part.split_once("|]").unwrap();
        spans.push(Span::new(main.len(), main.len() + inside.len()));
        main += inside;
        main += rest;
    }
    (main, spans)
}

fn rejects(body: &str, messages: &[String]) {
    let (main, spans) = marked(&format!("{body} fn main() {{}}"));
    assert_eq!(spans.len(), messages.len());
    let expected: Vec<_> = messages
        .iter()
        .zip(spans)
        .map(|(message, span)| Reported::new(message.clone(), span))
        .collect();
    for profile in PROFILES {
        assert_eq!(errors(&main, profile), expected, "{profile:?}: {main}");
    }
}

/// 具体化した関数の違反です。`request` は、要求元として示す呼び出しの書き出しです。
/// `instance` が空なら、具体化の説明が付かない違反です。
struct Violation {
    element: &'static str,
    instance: &'static str,
    request: &'static str,
}

fn rejects_instances(body: &str, violations: &[Violation]) {
    let (main, spans) = marked(body);
    assert_eq!(spans.len(), violations.len());
    let expected: Vec<_> = violations
        .iter()
        .zip(spans)
        .map(|(violation, span)| {
            let at = main.find(violation.request).unwrap();
            let line = main[..at].matches('\n').count() + 1;
            let column = at - main[..at].rfind('\n').unwrap();
            let mut message = not_copy(violation.element);
            if !violation.instance.is_empty() {
                message += &format!(
                    " (in {}, requested at main.cyt:{line}:{column})",
                    violation.instance
                );
            }
            Reported::new(message, span)
        })
        .collect();
    for profile in PROFILES {
        let (loaded, std) = load_from(&main, [ARRAY, HEAP], profile);
        let failure = crate::compile_loaded(loaded, std, profile, true).unwrap_err();
        assert_eq!(failure.diagnostics, expected, "{profile:?}: {main}");
    }
}

#[test]
fn every_copyable_type_argument_can_be_an_element() {
    let elements = [
        "i8",
        "i16",
        "i32",
        "i64",
        "u8",
        "u16",
        "u32",
        "u64",
        "f32",
        "f64",
        "bool",
        "char",
        "str",
        "Unit",
        "Empty",
        "Row",
        "Choice",
        "[i32; 3]",
        "[Row; 2]",
        "Box<Row>",
        "std.Option<i32>",
    ];
    let declarations =
        "struct Empty {} struct Row { k: i32, v: f64, s: str } enum Choice { A(Row), B }
        fn run<T: Copy>(a: &mut array.Source<T>) -> std.Result<Unit, alloc.Error> {
            let xs = array.create(&mut a, 1)?;
            array.free(&mut a, xs);
            return std.Result::<Unit, alloc.Error>::Ok(());
        }";
    for ty in elements {
        for profile in PROFILES {
            let heap = match profile {
                TargetProfile::Hosted => format!("array.finish(array.heap::<{ty}>());"),
                TargetProfile::Freestanding => String::new(),
            };
            let main = format!(
                "{PREFIX}{declarations} fn f(xs: &array.Array<{ty}>) {{}}
                fn main() {{ let mut a = array.fixed::<{ty}>(4); run(&mut a); array.finish(a); {heap} }}"
            );
            assert_eq!(errors(&main, profile), [], "{profile:?}: {ty}");
        }
    }
}

#[test]
fn elements_that_move_are_rejected_even_when_no_value_exists() {
    for (ty, shown) in [
        ("string.String", "String"),
        ("alloc.Block", "Block"),
        ("Moved", "Moved"),
        ("array.Array<i32>", "array.Array<i32>"),
        ("array.Source<i32>", "array.Source<i32>"),
        ("Box<Moved>", "Box<Moved>"),
        ("std.Option<string.String>", "std.Option<string.String>"),
    ] {
        for body in [
            format!("fn f(xs: &[|array.Array<{ty}>|]) {{}}"),
            format!("fn f(a: &mut [|array.Source<{ty}>|]) {{}}"),
            format!("fn f() -> [|array.Array<{ty}>|] {{ return f(); }}"),
            format!("fn f(xs: [|std.Option<array.Array<{ty}>>|]) {{}}"),
            format!("struct Bad {{ n: i32, xs: [|array.Array<{ty}>|] }}"),
            format!("struct Bad {{ xs: [|array.Array<{ty}>|] }} fn f(b: &Bad) {{}}"),
            format!("struct Bad {{ b: [|Bag<{ty}>|] }}"),
            format!("enum Bad {{ None, Some(i32, [|array.Array<{ty}>|]) }}"),
        ] {
            rejects(&body, &[not_copy(shown)]);
        }
    }
}

#[test]
fn types_that_cannot_be_arguments_keep_their_own_diagnostics() {
    for ty in [
        "&i32",
        "&[i32]",
        "strview",
        "fn(i32) -> i32",
        "(i32, i32)",
        "c_char",
        "size_t",
        "[(i32, i32); 2]",
        "[c_char; 2]",
    ] {
        let main = format!("{PREFIX}fn f(xs: &array.Array<{ty}>) {{}} fn main() {{}}");
        for profile in PROFILES {
            let found = errors(&main, profile);
            assert_eq!(found.len(), 1, "{ty}: {found:?}");
            assert!(!found[0].message.contains("Copy"), "{ty}: {found:?}");
        }
    }
}

#[test]
fn a_generic_function_must_bound_the_element_even_when_unused() {
    for body in [
        "fn f<T>(xs: &[|array.Array<T>|]) {}",
        "fn f<T>(a: &mut [|array.Source<T>|], xs: &mut array.Array<T>) {}",
        "fn f<T>(x: T) -> [|array.Array<T>|] { return f(x); }",
        "fn f<T>(b: &[|Bag<T>|]) {}",
        "fn f<T>(m: [|Maybe<T>|]) {}",
        "fn f<T>(m: [|std.Option<Box<Bag<T>>>|]) {}",
        "fn f<T: Eq>(xs: &[|array.Array<T>|]) {}",
        "fn f<U: Copy, T>(xs: &array.Array<U>, ys: &[|array.Array<T>|]) {}",
        "fn f<T>(b: &[|Bag<T>|]) {} fn g(b: &Bag<i32>) { f(&b); }",
    ] {
        rejects(body, &[missing("T")]);
    }
    rejects(
        "fn f<T>(x: T) { let m: [|std.Option<array.Array<T>>|] = std.Option::<array.Array<T>>::None(); }",
        &[missing("T")],
    );
    rejects(
        "fn f<T, U>(xs: &[|array.Array<T>|], ys: &[|array.Array<U>|]) {}
        fn g<T>(b: &[|Bag<T>|]) {}",
        &[missing("T"), missing("U"), missing("T")],
    );
}

#[test]
fn only_the_built_in_copy_bound_counts() {
    rejects(
        "trait Copy {} fn f<T: Copy>(xs: &[|array.Array<T>|]) {}",
        &[missing("T")],
    );
    accepts("trait Marker {} fn f<T: Copy + Marker>(xs: &array.Array<T>) {}");
}

#[test]
fn parameters_that_never_become_elements_need_no_bound() {
    accepts(
        "struct Mixed<T, U> { xs: array.Array<T>, u: U }
        fn f<T: Copy, U>(m: &Mixed<T, U>, u: U) {}
        fn g<T>(m: &Mixed<i32, T>) {}
        fn h<T>(x: T, xs: &array.Array<i32>) {}
        struct Unused<T> { xs: array.Array<T> } enum Never<T> { A(array.Source<T>) }",
    );
}

#[test]
fn an_element_that_contains_a_parameter_is_checked_after_substitution() {
    let declarations = "fn f<T>(x: T, xs: std.Option<array.Array<[T; 2]>>) {}
        fn none<T>(x: &T) -> std.Option<T> { return std.Option::<T>::None(); }";
    accepts(&format!(
        "{declarations} fn g() {{ f(1, std.Option::<array.Array<[i32; 2]>>::None()); }}"
    ));
    let main = format!(
        "{PREFIX}{declarations} fn k<T>(xs: &array.Array<Box<T>>) {{}}
        fn g(b: &Bag<Box<Moved>>) {{}} fn main() {{}}"
    );
    for profile in PROFILES {
        let found = errors(&main, profile);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].message, not_copy("Box<Moved>"));
    }
}

const MAKE: &str = "fn make<T>() -> [|std.Option<array.Array<Box<T>>>|] {
        return std.Option::<array.Array<Box<T>>>::None();
    }
    ";

fn violation(instance: &'static str, request: &'static str) -> Violation {
    Violation {
        element: "Box<Moved>",
        instance,
        request,
    }
}

#[test]
fn a_violation_only_in_a_substituted_signature_names_the_function_and_the_request() {
    rejects_instances(
        &format!("{MAKE} fn main() {{ make::<Moved>(); }}"),
        &[violation("make::<Moved>", "make::<Moved>")],
    );
}

#[test]
fn each_function_that_uses_the_same_type_points_into_itself() {
    rejects_instances(
        &format!(
            "{MAKE} fn take<T>(n: i32, x: [|std.Option<array.Array<Box<T>>>|]) {{}}
            fn main() {{ take::<Moved>(1, make::<Moved>()); }}"
        ),
        &[
            violation("make::<Moved>", "make::<Moved>"),
            violation("take::<Moved>", "take::<Moved>"),
        ],
    );
}

#[test]
fn a_use_in_a_body_and_nested_requests_keep_their_own_positions() {
    rejects_instances(
        "fn body<T>(x: T) {
            let a: [|std.Option<array.Array<Box<T>>>|] = std.Option::<array.Array<Box<T>>>::None();
        }
        fn main() { body(Moved { n: 1 }); }",
        &[violation("body::<Moved>", "body(Moved")],
    );
    rejects_instances(
        &format!(
            "{MAKE} fn outer<T>(x: T) {{ make::<T>(); }}
            fn main() {{ outer(Moved {{ n: 1 }}); outer(Moved {{ n: 2 }}); }}"
        ),
        &[violation("make::<Moved>", "make::<T>")],
    );
}

#[test]
fn a_concrete_request_from_a_generic_body_is_reported_at_the_call_once() {
    let make = MAKE.replace("[|", "").replace("|]", "");
    for main in ["fn main() {}", "fn main() { hidden(1); hidden(true); }"] {
        let (source, spans) = marked(&format!(
            "{make} fn hidden<T>(x: T) {{ [|make::<Moved>|](); }} {main}"
        ));
        for profile in PROFILES {
            let found = errors(&source, profile);
            assert_eq!(found.len(), 1, "{found:?}");
            assert_eq!(found[0].message, not_copy("Box<Moved>"));
            assert!(spans[0].start <= found[0].span.start && found[0].span.end <= spans[0].end);
        }
    }
}

#[test]
fn separate_violations_are_all_reported_in_source_order() {
    rejects(
        "fn f(xs: &[|array.Array<Moved>|], ys: &array.Array<Moved>) {}
        struct Bad { a: [|array.Array<string.String>|], b: [|array.Source<Box<Moved>>|] }
        fn g<T>(b: &[|Bag<T>|], xs: &array.Array<T>) {}
        fn h(xs: &array.Array<Moved>) {}",
        &[
            not_copy("Moved"),
            not_copy("String"),
            not_copy("Box<Moved>"),
            missing("T"),
        ],
    );
}

#[test]
fn the_first_written_use_is_reported_once_per_instance() {
    // 引数、戻り値、本体のすべてに書いても、引数の1件だけになる。呼び出し側に書いた型は別の違反。
    rejects_instances(
        "fn all<T>(x: T, m: [|std.Option<Bag<Box<T>>>|]) -> std.Option<array.Source<Box<T>>> {
            let n: std.Option<array.Array<Box<T>>> = std.Option::<array.Array<Box<T>>>::None();
            return std.Option::<array.Source<Box<T>>>::None();
        }
        fn main() { all(Moved { n: 1 }, [|std.Option::<Bag<Box<Moved>>>|]::None()); }",
        &[
            violation("all::<Moved>", "all(Moved"),
            violation("", "main"),
        ],
    );
}

#[test]
fn a_missing_bound_is_reported_once_per_parameter_across_calls() {
    for body in [
        "fn f<T>() { array.fixed::[|<T>|](1); }",
        "fn f<T>() { array.fixed::[|<T>|](1); array.fixed::<T>(2); }",
        "fn copy<T: Copy>(x: T) {}
        fn f<T>(x: T, xs: &[|array.Array<T>|]) { copy(x); array.fixed::<T>(1); }",
        "fn f<T>(a: &mut [|array.Source<T>|], xs: array.Array<T>) { array.free(&mut a, xs); }",
    ] {
        rejects(body, &[missing("T")]);
    }
    rejects(
        "fn copy<T: Copy>(x: T) {}
        fn f<T, U>(y: U, xs: &[|array.Array<T>|]) { copy::<[|U|]>(y); }
        fn g<T>(x: T) { copy::<[|T|]>(x); }",
        &[missing("T"), missing("U"), missing("T")],
    );
    let (main, spans) = marked("fn f<T>() { array.heap::[|<T>|](); } fn main() {}");
    assert_eq!(
        errors(&main, TargetProfile::Hosted),
        [Reported::new(missing("T"), spans[0])]
    );
}

#[test]
fn a_concrete_argument_of_a_bounded_call_is_reported_once_at_the_call() {
    for main in ["fn main() {}", "fn main() { f(1); }"] {
        let (source, spans) = marked(&format!(
            "fn f<T>(x: T) {{ [|array.fixed::<Moved>(1)|]; }} {main}"
        ));
        for profile in PROFILES {
            let found = errors(&source, profile);
            assert_eq!(found.len(), 1, "{found:?}");
            assert_eq!(found[0].message, not_copy("Moved"));
            assert!(spans[0].start <= found[0].span.start && found[0].span.end <= spans[0].end);
        }
    }
}

#[test]
fn a_violation_caused_by_a_call_points_at_each_call() {
    let make = MAKE.replace("[|", "").replace("|]", "");
    rejects(
        &format!(
            "{make} fn f(xs: &[|array.Array<Box<Moved>>|]) {{}}
            fn g<T>(x: T) {{ make::[|<Moved>|](); make::[|<Moved>|](); }}"
        ),
        &[
            not_copy("Box<Moved>"),
            not_copy("Box<Moved>"),
            not_copy("Box<Moved>"),
        ],
    );
}

#[test]
fn a_violation_written_in_the_callee_is_not_repeated_at_the_call() {
    rejects(
        "struct Holder { xs: [|array.Array<Moved>|] }
        fn take<T>(h: &Holder, x: T) {} fn g<T>(h: &Holder, x: T) { take::<T>(&h, x); }",
        &[not_copy("Moved")],
    );
    rejects(
        "fn take<T>(xs: &[|array.Array<Moved>|], x: T) {}
        fn g<T>(xs: &array.Array<Moved>, x: T) { take::<T>(&xs, x); }",
        &[not_copy("Moved")],
    );
}

#[test]
fn a_concrete_type_in_a_generic_declaration_is_reported_where_it_is_written() {
    for body in [
        "struct Bad<T> { xs: [|array.Array<Moved>|], value: T }",
        "enum Bad<T> { None(T), Some([|array.Source<Moved>|]) }",
        "struct Bad<T> { xs: [|Bag<Moved>|], value: T }",
        "struct Pair<A, B> { a: A, b: B } struct Bad<T> { p: Pair<T, [|array.Array<Moved>|]> }",
    ] {
        rejects(body, &[not_copy("Moved")]);
    }
}
