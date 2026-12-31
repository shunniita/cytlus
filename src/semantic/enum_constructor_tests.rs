use super::array_repeat_tests::POSITIONS;
use crate::modules::InMemoryModuleSource;
use crate::{TargetProfile, compile_program};

/// 生成 C か、診断の「文言」と「`main.cyt` での位置のソース」の組です。
type Compiled = Result<String, Vec<(String, String)>>;

fn compile(source: &str) -> Compiled {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    sources.add_file(
        "lib.cyt",
        "enum Hidden<T> { A(T) }\npub enum Open<T> { A(T), B }\n",
    );
    compile_program("main.cyt", &sources, TargetProfile::Hosted).map_err(|failure| {
        failure
            .diagnostics
            .iter()
            .map(|diagnostic| {
                let span = diagnostic.span;
                (
                    diagnostic.message.clone(),
                    source[span.start..span.end].to_owned(),
                )
            })
            .collect()
    })
}

fn diagnostics(source: &str) -> Vec<(String, String)> {
    compile(source).err().unwrap_or_default()
}

fn expect(source: &str, expected: &[(&str, &str)]) {
    let found = diagnostics(source);
    let found: Vec<_> = found
        .iter()
        .map(|(message, at)| (message.as_str(), at.as_str()))
        .collect();
    assert_eq!(found, expected, "{source}");
}

const MISSING: (&str, &str) = ("undefined type name `Missing`", "Missing");

#[test]
fn an_unresolved_annotation_keeps_the_independent_errors_of_the_value() {
    let mismatch = |at| ("expected `i32`, found `bool`", at);
    for (value, at) in [
        (
            "if true { if true { 1 } else { 2 } } else { false }",
            "false",
        ),
        (
            "if true { match (1) { 1 => 1, _ => 2 } } else { false }",
            "false",
        ),
        (
            "match (1) { 1 => match (2) { 2 => 1, _ => 2 }, _ => false }",
            "false",
        ),
        (
            "if true { let k = 1 in if true { k } else { 2 } } else { false }",
            "false",
        ),
    ] {
        let source = format!("fn main() {{ let x: Missing = {value}; }}");
        expect(&source, &[MISSING, mismatch(at)]);
    }
    // 要素の枝が決めた型も、配列リテラルとタプルの検査へ届く。
    for literal in ["[@]", "(@, 1)"] {
        let element = "if true { 1 as c_int } else { 2 as c_int }";
        let source = format!(
            "fn main() {{ let x: Missing = {}; }}",
            literal.replace('@', element)
        );
        let found = diagnostics(&source);
        assert_eq!(found.len(), 2, "{source}: {found:?}");
        assert!(found[1].0.contains("`c_int`"), "{source}: {found:?}");
    }
    expect(
        "fn f(g: fn(i32) -> i32) { let x: Missing = [g(true)]; } fn main() {}",
        &[MISSING, mismatch("true")],
    );
}

/// `@` に省略した構築子、`$` に同じ構築子の型引数を置いて、明示した場合と結果を比べます。
fn same_as_explicit(template: &str, type_arguments: &str) -> Compiled {
    let explicit = compile(&template.replace('$', type_arguments));
    let omitted = compile(&template.replace('$', ""));
    let without = |found: &(String, String)| (found.0.clone(), found.1.replace(type_arguments, ""));
    let explicit = explicit.map_err(|found| found.iter().map(without).collect::<Vec<_>>());
    assert_eq!(explicit, omitted, "{template}");
    omitted
}

const OPTION: &str = "cannot determine the type argument of `std.Option`; add a type annotation or write `std.Option::<...>::Some`";

/// 配列リテラルの位置の一覧を、`std.Option<i32>` の位置に置き換えます。
fn positions() -> Vec<(String, bool)> {
    let some = "std.Option::<i32>::Some(1)";
    POSITIONS
        .iter()
        .map(|(template, accepted)| {
            let template = template
                .replace(
                    "[x, y]: [i32; 2] = @",
                    "std.Option::Some(x): std.Option<i32> = @ else { return; }",
                )
                .replace("[x, 1]", "std.Option::Some(x)")
                .replace("[i32; 2]", "std.Option<i32>")
                .replace("[T; 2]", "std.Option<T>")
                .replace("[1, 2]", some);
            (template, *accepted)
        })
        // 参照の対象は、別の試験で確かめる。
        .filter(|(template, _)| !template.contains("&@"))
        .collect()
}

#[test]
fn constructors_omit_their_arguments_where_array_literals_are_typed() {
    let positions = positions();
    assert_eq!(positions.len(), 27);
    for (template, accepted) in positions {
        for constructor in ["std.Option$::Some(7)", "std.Option$::None()"] {
            let template = template.replace('@', constructor);
            if accepted {
                same_as_explicit(&template, "::<i32>")
                    .unwrap_or_else(|e| panic!("{template}: {e:?}"));
            } else {
                let found = diagnostics(&template.replace('$', ""));
                assert_eq!(found.len(), 1, "{template}: {found:?}");
                let inferred = template.contains("<T>");
                assert_eq!(found[0].1, if inferred { "id" } else { "std.Option" });
            }
        }
    }
}

#[test]
fn a_failed_declaration_does_not_ask_for_type_arguments() {
    for (template, accepted) in positions() {
        if !accepted || !template.contains("std.Option<i32>") {
            continue;
        }
        for constructor in [
            "std.Option$::Some(7)",
            "std.Option$::Some(1, 2)",
            "std.Option$::Unknown()",
        ] {
            for missing in ["Missing", "std.Option<Missing>"] {
                let template = template
                    .replace("std.Option<i32>", missing)
                    .replace('@', constructor);
                let found = same_as_explicit(&template, "::<i32>").unwrap_err();
                assert!(
                    found.iter().any(|(message, _)| *message == MISSING.0),
                    "{template}"
                );
            }
        }
    }
    // 型の宣言は正しく、受け先だけが誤っている場合も、受け先の誤りだけを示す。
    for template in [
        "fn main() { zz(@); }",
        "fn f() {} fn main() { f(@); }",
        "fn f(x: i32) {} fn main() { f(1, @); }",
        "fn f<T>(x: T) {} fn main() { f::<i32, i32>(@); }",
        "struct S { a: i32 } fn main() { let s = S { a: 1, b: @ }; }",
        "struct S { a: i32 } fn main() { let s = S { a: 1 }; s.zz(@); }",
        "struct S { a: i32 } fn main() { let mut s = S { a: 1 }; s.b = @; }",
        "fn main() { zz = @; }",
        "fn f() {} fn main() { f() = @; }",
        "import lib; fn main() { lib.zz = @; }",
        "const N: i32 = 1; fn main() { N = @; }",
        "const N: i32 = 1; fn main() { N += @; }",
        "fn main() { zz += @; }",
        "fn f() {} fn main() { f() += @; }",
        "fn f(xs: &mut [i32]) { xs = @; } fn main() {}",
        "fn f(xs: &mut [i32]) { xs += @; } fn main() {}",
        "fn main() { let mut a = 1; (a, zz) = (2, @); }",
        "enum E { A(i32) } fn main() { let e = E::B(@); }",
        "enum E { A(i32) } fn main() { let e = E::A(1, @); }",
        "fn main() { let x = std.Result::<i32, i32>::Unknown(@); }",
    ] {
        for value in ["@", "[@]", "(@, 1)", "if true { @ } else { @ }"] {
            let template = template.replace('@', value);
            let template = template.replace('@', "std.Option$::Some(7)");
            same_as_explicit(&template, "::<i32>").unwrap_err();
        }
    }
    // 関数型の値を含む要素は、ほかの要素と別の経路で検査される。
    let called = "fn f(g: fn(i32) -> i32) { zz([std.Option$::Some(g(1))]); } fn main() {}";
    same_as_explicit(called, "::<i32>").unwrap_err();
}

#[test]
fn a_rejected_destination_is_the_only_error() {
    let place = "invalid left-hand side of assignment";
    let slice = "the body and length of a slice cannot be assigned";
    let text = "the bytes and length of a `strview` cannot be assigned";
    let nested = "`return` is not allowed inside `defer`";
    let option = "fn o() -> std.Option<u8> { return std.Option::None(); }";
    for (start, end, at, message) in [
        (
            "fn f() -> i32 { return 0; } fn main() { f() = ",
            "; }",
            "f()",
            place,
        ),
        (
            "fn f() -> i32 { return 0; } fn main() { f() += ",
            "; }",
            "f()",
            place,
        ),
        ("fn main() { o() = ", "; }", "o()", place),
        (
            "fn g(xs: &mut [i32]) { xs.len = ",
            "; } fn main() {}",
            "xs.len",
            slice,
        ),
        (
            "fn g(xs: &mut [i32]) { xs.len += ",
            "; } fn main() {}",
            "xs.len",
            slice,
        ),
        (
            "fn g(s: strview) { s.len = ",
            "; } fn main() {}",
            "s.len",
            text,
        ),
        (
            "fn g(s: strview) { s[0] += ",
            "; } fn main() {}",
            "s[0]",
            text,
        ),
        (
            "fn g() { defer { return ",
            "; } } fn main() {}",
            "return",
            nested,
        ),
        (
            "fn g() -> i32 { defer { return ",
            "; } return 1; } fn main() {}",
            "return",
            nested,
        ),
    ] {
        for value in [
            "std.Option::None()",
            "std.Result::Ok(1)",
            "std.Option::<u8>::None()",
        ] {
            expect(&format!("{option} {start}{value}{end}"), &[(message, at)]);
        }
        let source = format!("{option} {start}std.Option::Some(zz){end}");
        expect(&source, &[(message, at), ("undefined variable `zz`", "zz")]);
    }
    // 列挙型が同じなら、明示した場合と同じく値域を調べる。
    expect(
        &format!("{option} fn main() {{ o() = std.Option::Some(300); }}"),
        &[(place, "o()"), ("`300` does not fit in `u8`", "300")],
    );
}

#[test]
fn an_undetermined_constructor_reports_one_cause() {
    let some = (OPTION, "std.Option");
    for value in [
        "std.Option::Some(1)",
        "std.Option::Some(std.Result::Ok(1))",
        "std.Option::Some([1, 2])",
        "std.Option::Some(3000000000)",
        "std.Option::Some(if true { [1] } else { [2] })",
        "std.Option::Some((std.Option::None(), 4000000000))",
        "std.Option::Some(if true { 4000000000 } else { 2 })",
        "std.Option::Some(match (1) { 1 => 4000000000, _ => 2 })",
        "std.Option::Some([std.Option::None()])",
        "1 + std.Option::Some(1)",
        "std.Option::Some(1) as i32",
        "std.Option::Some(1).len",
        "std.Option::Some(1).get()",
        "[std.Option::Some(1)]",
    ] {
        expect(
            &format!("fn main() {{ let x = {value}; let y = x; }}"),
            &[some],
        );
    }
    for source in [
        "fn main() { let std.Option::Some(v) = std.Option::Some(1) else { return; }; }",
        "fn f() -> std.Option<i32> { let v = std.Option::Some(1)?; return std.Option::Some(v); } fn main() {}",
        "fn main() { match (std.Option::Some(1)) { std.Option::Some(v) => {}, std.Option::None() => {} } }",
    ] {
        expect(source, &[some]);
    }
    expect(
        "fn main() { let x = std.Result::Ok(1); }",
        &[(
            "cannot determine the type arguments of `std.Result`; add a type annotation or write `std.Result::<...>::Ok`",
            "std.Result",
        )],
    );
    expect(
        "enum M<T> { S(T), N } fn main() { let x = M::N(); }",
        &[(
            "cannot determine the type argument of `M`; add a type annotation or write `M::<...>::N`",
            "M",
        )],
    );
    for (value, independent) in [
        ("std.Option::Some(zz)", ("undefined variable `zz`", "zz")),
        (
            "std.Option::Some(std.Option::Some(zz))",
            ("undefined variable `zz`", "zz"),
        ),
        (
            "std.Option::Some(std.Result::Unknown())",
            ("enum `Result` has no variant `Unknown`", "Unknown"),
        ),
        (
            "std.Option::Some([std.Result::Unknown()])",
            ("enum `Result` has no variant `Unknown`", "Unknown"),
        ),
        (
            "std.Option::Some([std.Result::Ok(1, 2)])",
            ("`Result::Ok` takes 1 argument(s) but 2 were supplied", "Ok"),
        ),
        ("std.Option::Some([zz])", ("undefined variable `zz`", "zz")),
        (
            "std.Option::Some(if true { [1] } else { [zz] })",
            ("undefined variable `zz`", "zz"),
        ),
        (
            "std.Option::Some(if true { 1i64 } else { false })",
            ("expected `i64`, found `bool`", "false"),
        ),
    ] {
        expect(
            &format!("fn main() {{ let x = {value}; }}"),
            &[some, independent],
        );
    }
}

#[test]
fn a_wrong_variant_is_reported_before_the_missing_arguments() {
    let unknown = ("enum `Option` has no variant `Unknown`", "Unknown");
    let count = (
        "`Option::Some` takes 1 argument(s) but 2 were supplied",
        "Some",
    );
    for (value, error) in [
        ("std.Option::Unknown()", unknown),
        ("std.Option::Some(1, 2)", count),
    ] {
        for annotation in ["", ": std.Option<u8>"] {
            expect(
                &format!("fn main() {{ let x{annotation} = {value}; }}"),
                &[error],
            );
        }
    }
    expect(
        "fn main() { let x: std.Option<u8> = std.Option::Some(300); }",
        &[("`300` does not fit in `u8`", "300")],
    );
}

#[test]
fn another_expected_type_is_the_only_error() {
    let found = |expected: &str| format!("expected `{expected}`, found enum `std.Option`");
    for constructor in [
        "std.Option::Some(1)",
        "std.Option::None()",
        "std.Option::Unknown(1, 2)",
    ] {
        for (template, message) in [
            (
                "fn main() { let x: std.Result<u8, i32> = @; }",
                "expected enum `std.Result<u8, i32>`, found `std.Option`".to_owned(),
            ),
            ("fn main() { let x: i32 = @; }", found("i32")),
            ("fn f<T>(x: T) { let y: T = @; } fn main() {}", found("T")),
            ("fn main() { if @ {} }", found("bool")),
            ("fn t(s: strview) {} fn main() { t(@); }", found("strview")),
            (
                "fn t(s: strview, n: i32) {} fn main() { t(@, 1); }",
                found("strview"),
            ),
            (
                "fn t(s: fn(i32) -> i32) {} fn main() { t(@); }",
                found("fn(i32) -> i32"),
            ),
            (
                "fn t(s: fn(i32) -> i32, n: i32) {} fn main() { t(@, 1); }",
                found("fn(i32) -> i32"),
            ),
        ] {
            expect(
                &template.replace('@', constructor),
                &[(&message, "std.Option")],
            );
        }
    }
}

#[test]
fn strview_parameters_report_only_the_constructor() {
    let reference = ("references are only allowed as call arguments", "&");
    for (argument, expected) in [
        ("&std.Option::None()", reference),
        ("&mut std.Option::None()", reference),
        ("&std.Option::Some(1)", reference),
        (
            "&if true { std.Option::None() } else { std.Option::None() }",
            reference,
        ),
        ("&std.Option::Some(zz)", ("undefined variable `zz`", "zz")),
        (
            "&std.Option::Unknown()",
            ("enum `Option` has no variant `Unknown`", "Unknown"),
        ),
    ] {
        let source = format!("import string; fn t(s: strview) {{}} fn main() {{ t({argument}); }}");
        let found = diagnostics(&source);
        assert_eq!(found.len(), 1, "{source}: {found:?}");
        assert_eq!(found[0].0, expected.0, "{source}");
        assert!(found[0].1.starts_with(expected.1), "{source}");
    }
    let found = ("expected `strview`, found enum `std.Option`", "std.Option");
    for argument in [
        "if true { \"hi\" } else { std.Option::None() }",
        "if true { std.Option::None() } else { \"hi\" }",
        "match (0) { 0 => \"a\", 1 => \"b\", _ => std.Option::None() }",
        "if true { \"hi\" } else { if true { \"x\" } else { std.Option::None() } }",
    ] {
        for declaration in [
            "fn t(s: strview) {} fn main() { t(@); }",
            "fn t<T>(x: T, s: strview) {} fn main() { t(1, @); }",
            "struct A { x: i32 } impl A { fn t(self: &A, s: strview) {} } fn main() { let a = A { x: 1 }; a.t(@); }",
        ] {
            expect(&declaration.replace('@', argument), &[found]);
        }
    }
}

#[test]
fn other_names_keep_their_diagnostics() {
    let hidden = "enum `Hidden` is not public in module `lib`";
    for (source, expected) in [
        (
            "import lib; fn main() { let x = lib.Hidden::A(1); }",
            vec![(hidden, "lib.Hidden")],
        ),
        (
            "import lib; fn main() { let x = lib.Hidden::Unknown(); }",
            vec![(hidden, "lib.Hidden")],
        ),
        (
            "import lib; fn main() { let x: std.Option<u8> = lib.Hidden::A(1); }",
            vec![(hidden, "lib.Hidden")],
        ),
        (
            "fn main() { let x: std.Result<u8, u8> = std.Result::<u8>::Ok(1); }",
            vec![(
                "expected 2 type arguments for `Result`, found 1",
                "std.Result::<u8>",
            )],
        ),
        (
            "struct S<T> { x: T } fn main() { let x = S::A(1); }",
            vec![("expected 1 type argument for `S`, found 0", "S")],
        ),
        (
            "enum E { A } fn main() { let x: i32 = E::A(); }",
            vec![("expected `i32`, found `E`", "E::A()")],
        ),
        (
            "fn main() { let x: std.Option<u8> = Zz::A(); }",
            vec![("undefined type name `Zz`", "Zz")],
        ),
        (
            "fn main() { let x: std.Option<u8> = zz.Option::None(); }",
            vec![("unknown module `zz`", "zz")],
        ),
        (
            "enum Option<T> { None, Some(T) } fn f<Option>(x: Option) { let y: Option = Option::Some(1); } fn main() {}",
            vec![("cannot construct opaque type parameter `Option`", "Option")],
        ),
        (
            "fn f() { let x = strview::from_utf8(1); } fn main() {}",
            vec![(
                "the result of `strview::from_utf8` must be handled by `if let`",
                "strview::from_utf8(1)",
            )],
        ),
    ] {
        expect(source, &expected);
    }
    // 名前が同じでも、別の宣言の列挙型とは取り違えない。
    let own = "enum Option<T> { None, Some(T) } fn main() { let x: @ = $::Some(1); }";
    let with = |annotation: &str, name: &str| own.replace('@', annotation).replace('$', name);
    expect(&with("Option<u8>", "Option"), &[]);
    expect(&with("std.Option<u8>", "std.Option"), &[]);
    expect(
        &with("std.Option<u8>", "Option"),
        &[("expected enum `std.Option<u8>`, found `Option`", "Option")],
    );
    expect(
        &with("Option<u8>", "std.Option"),
        &[(
            "expected enum `Option<u8>`, found `std.Option`",
            "std.Option",
        )],
    );
}

#[test]
fn generic_bodies_use_the_expected_arguments_as_written() {
    for (template, type_arguments, rejected) in [
        (
            "fn f<T, E>(x: T, e: E, c: bool) -> std.Result<T, E> { if c { return std.Result$::Ok(x); } return std.Result$::Err(e); } fn main() { let r = f(1, 2u8, true); let s = f(1u8, 2, true); }",
            "::<T, E>",
            None,
        ),
        (
            "fn f<T: Copy>(x: T) -> std.Option<[T; 2]> { return std.Option$::Some([x, x]); } fn main() { let r = f(1); }",
            "::<[T; 2]>",
            None,
        ),
        (
            "fn f<T>(x: T) -> std.Option<[T; 2]> { return std.Option$::Some([x, x]); } fn main() { let r = f(1); }",
            "::<[T; 2]>",
            Some("use of moved value"),
        ),
        (
            "fn need<T: Copy>(x: T) {} fn f<T>(x: T) -> std.Option<T> { need(x); return std.Option$::None(); } fn main() { let r = f(1); }",
            "::<T>",
            Some("type parameter `T` is missing built-in bound `Copy`"),
        ),
        (
            "enum E<T> { S(T) } fn g<T: Add>(a: T, b: T) -> E<T> { return E$::S(a + b); } fn main() { let r = g(true, false); }",
            "::<T>",
            Some("`bool` does not satisfy built-in bound `Add`"),
        ),
        (
            "fn main() { let x: std.Option<std.Result<u8, i32>> = std.Option::<std.Result<u8, i32>>::Some(std.Result$::Ok(9)); }",
            "::<u8, i32>",
            None,
        ),
        (
            "fn main() { let x: [std.Option<u8>; 4] = [std.Option$::None(); 4]; }",
            "::<u8>",
            None,
        ),
        (
            "import lib; fn main() { let x: lib.Open<u8> = lib.Open$::A(1); }",
            "::<u8>",
            None,
        ),
    ] {
        let found = same_as_explicit(template, type_arguments)
            .err()
            .map(|found| found[0].0.clone());
        assert_eq!(found.as_deref(), rejected, "{template}");
    }
}

const GENERICS: &str = "fn id<T>(x: T) -> T { return x; } fn same<T: Copy>(x: std.Option<T>, y: T) -> T { return std.unwrap_or(x, y); } fn keep<T: Copy>(x: T) -> T { return x; } fn pair<T: Copy>(x: std.Option<std.Result<T, T>>, y: T) -> T { return y; } ";

#[test]
fn inference_uses_the_other_arguments_only() {
    type Diagnostics<'a> = &'a [(&'a str, &'a str)];
    let cases: [(&str, &str, Diagnostics); 21] = [
        ("same(std.Option$::None(), 1u8)", "::<u8>", &[]),
        ("same(std.Option$::Some(3), 1u8)", "::<u8>", &[]),
        ("same::<u8>(std.Option$::Some(3), 1)", "::<u8>", &[]),
        ("id::<std.Option<u8>>(std.Option$::Some(3))", "::<u8>", &[]),
        // 一方の枝だけが省略していても、実引数の全体を推論に使わない。
        (
            "same(if true { std.Option$::None() } else { std.Option::<u8>::Some(1) }, 1u8)",
            "::<u8>",
            &[],
        ),
        (
            "same(if true { std.Option::<u8>::Some(1) } else { std.Option$::Some(2) }, 1u8)",
            "::<u8>",
            &[],
        ),
        (
            "same(if true { let k = 3u8 in std.Option$::Some(k) } else { std.Option::<u8>::None() }, 1u8)",
            "::<u8>",
            &[],
        ),
        (
            "same(match (1) { 1 => std.Option$::None(), _ => std.Option$::Some(2) }, 1u8)",
            "::<u8>",
            &[],
        ),
        (
            "same(if true { let k = 3u8 in std.Option$::Some(k) } else { std.Option$::None() }, 1u8)",
            "::<u8>",
            &[],
        ),
        // 期待型になる `std.Result<u8, u8>` は、この呼び出しで初めて具体化される。
        (
            "pair(std.Option$::None(), 1u8)",
            "::<std.Result<u8, u8>>",
            &[],
        ),
        (
            "same(std.Option$::Some(keep(keep(3u8))), keep(1u8))",
            "::<u8>",
            &[],
        ),
        (
            "same(std.Option$::Some(same(std.Option$::None(), 3u8)), 1u8)",
            "::<u8>",
            &[],
        ),
        (
            "id::<std.Option<u8>>(std.Option$::Some(300))",
            "::<u8>",
            &[("`300` does not fit in `u8`", "300")],
        ),
        (
            "same(std.Option$::Some(true), 1u8)",
            "::<u8>",
            &[("expected `u8`, found `bool`", "true")],
        ),
        (
            "same(std.Option$::Unknown(), 1u8)",
            "::<u8>",
            &[("enum `Option` has no variant `Unknown`", "Unknown")],
        ),
        (
            "same(std.Option$::Some(zz), 1u8)",
            "::<u8>",
            &[("undefined variable `zz`", "zz")],
        ),
        (
            "id(std.Option$::Unknown())",
            "::<u8>",
            &[("enum `Option` has no variant `Unknown`", "Unknown")],
        ),
        // 型引数が決まらなくても、実引数の独立した誤りは示す。
        (
            "id(std.Option$::Some(zz))",
            "::<u8>",
            &[("undefined variable `zz`", "zz")],
        ),
        (
            "id(if true { std.Option$::Some(zz) } else { std.Option$::None() })",
            "::<u8>",
            &[("undefined variable `zz`", "zz")],
        ),
        ("id::<Missing>(std.Option$::None())", "::<u8>", &[MISSING]),
        (
            "id::<Missing>(std.Option$::Some(1, 2))",
            "::<u8>",
            &[
                MISSING,
                (
                    "`Option::Some` takes 1 argument(s) but 2 were supplied",
                    "Some",
                ),
            ],
        ),
    ];
    for (body, type_arguments, rejected) in cases {
        let template = format!("{GENERICS}fn main() {{ let r = {body}; }}");
        let found = same_as_explicit(&template, type_arguments)
            .err()
            .unwrap_or_default();
        let found: Vec<_> = found
            .iter()
            .map(|(m, at)| (m.as_str(), at.as_str()))
            .collect();
        assert_eq!(found, rejected, "{body}");
    }
    let inner = "fn g<T: Copy>(y: T) -> T { return same(std.Option$::Some(y), y); } fn main() { let r = g(1u8); let s = g(2i64); }";
    same_as_explicit(&format!("{GENERICS}{inner}"), "::<T>").unwrap();

    // 配列の中や、個数を誤った呼び出しの実引数は、明示した場合も調べない。
    for body in [
        "id([std.Option$::Unknown()])",
        "id([std.Option$::Some(1, 2)])",
        "id(if true { [std.Option$::Some(zz)] } else { [std.Option$::None()] })",
        "id(std.Option$::Unknown(), 1)",
        "id::<u8, u8>(std.Option$::Unknown())",
    ] {
        let template = format!("{GENERICS}fn main() {{ let r = {body}; }}");
        same_as_explicit(&template, "::<u8>").unwrap_err();
    }

    let id = (
        "cannot infer type argument `T` of `id`; write them explicitly as `id::<...>`",
        "id",
    );
    for (body, expected) in [
        ("id(std.Option::None())", id),
        (
            "id(if true { std.Option::None() } else { std.Option::<u8>::Some(1) })",
            id,
        ),
        ("id(id(std.Option::None()))", id),
        ("id(std.Option::Some(id([1])))", id),
        ("same(id(std.Option::None()), 1u8)", id),
        (
            "same(std.Result::Ok(1u8), 1u8)",
            (
                "expected enum `std.Option<u8>`, found `std.Result`",
                "std.Result",
            ),
        ),
        (
            "id(match (std.Option::Some(1)) { _ => 1 })",
            (OPTION, "std.Option"),
        ),
    ] {
        expect(
            &format!("{GENERICS}fn main() {{ let r = {body}; }}"),
            &[expected],
        );
    }
    // 条件にだけ現れる構築子は、結果の型からの推論を妨げない。
    expect(
        &format!(
            "{GENERICS}fn main() {{ let r: i32 = id(if same(std.Option::None(), 4) == 4 {{ 1 }} else {{ 2 }}); }}"
        ),
        &[],
    );
}

const REFERENCES: &str = "struct Pt { x: i32 } fn take(x: &std.Option<u8>) {} fn takem(x: &mut std.Option<u8>) {} fn f<T>(x: &std.Option<T>, y: T) {} fn g<T>(x: &T) {} fn gm<T>(x: &mut T) {} fn num(x: &i32) {} fn sl(x: &[u8]) {} fn other(x: &std.Result<u8, u8>) {} fn gs<T: Copy>(x: &[T], y: T) {} fn gsl<T: Copy>(x: &[T]) {} fn two(x: &std.Option<u8>, y: i32) {} fn val(x: std.Option<u8>) {} ";

#[test]
fn borrowed_constructors_report_what_explicit_ones_do() {
    let place = ("reference argument requires a place", "&");
    let range = ("`300` does not fit in `u8`", "300");
    let missing = |at| {
        (
            "reference parameter requires an explicit reference argument with matching access",
            at,
        )
    };
    let none = "std.Option::None()";
    for (body, expected) in [
        ("take(&std.Option::None())", vec![place]),
        ("take(&std.Option::Some(300))", vec![place, range]),
        ("take(std.Option::Some(300))", vec![range]),
        ("take(std.Option::None())", vec![missing(none)]),
        ("num(std.Option::None())", vec![missing(none)]),
        ("other(std.Option::None())", vec![missing(none)]),
        ("num(&std.Option::None())", vec![place]),
        ("f(&std.Option::Some(300), 1u8)", vec![place, range]),
        ("g(&std.Option::None())", vec![place]),
        ("g(std.Option::None())", vec![missing(none)]),
    ] {
        expect(&format!("{REFERENCES}fn main() {{ {body}; }}"), &expected);
    }
    let found = diagnostics(&format!(
        "{REFERENCES}fn main() {{ take(&mut std.Option::None()); }}"
    ));
    let access = "reference argument access does not match the parameter";
    assert_eq!((found.len(), found[0].0.as_str()), (1, access));

    let mismatch = ("expected `i32`, found enum `std.Option`", "std.Option");
    let branches = "num(if true { std.Option::None() } else { std.Option::None() })";
    expect(
        &format!("{REFERENCES}fn main() {{ {branches}; }}"),
        &[mismatch, mismatch],
    );

    for (type_arguments, bodies) in [
        (
            "::<u8>",
            &[
                "take(&std.Option$::None());",
                "two(&std.Option$::None(), 1);",
                "take((std.Option$::None()));",
                "takem(&mut std.Option$::None());",
                "take(&std.Option$::Some(300));",
                "take(&std.Option$::Unknown());",
                "take(&std.Option$::Some(1, 2));",
                "take(&std.Option$::Some(zz));",
                "take(&mut std.Option$::None());",
                "takem(&std.Option$::None());",
                "take(std.Option$::None());",
                "take(std.Option$::Some(300));",
                "take(std.Option$::Unknown());",
                "take(&if true { std.Option$::None() } else { std.Option$::Some(300) });",
                "take(if true { std.Option$::None() } else { std.Option$::Some(3) });",
                "num(std.Option$::None());",
                "num(std.Option$::Some(zz));",
                "num(std.Option$::Unknown());",
                "num(&std.Option$::None());",
                "num(&std.Option$::Some(zz));",
                "num(&if true { std.Option$::None() } else { std.Option$::None() });",
                "sl(std.Option$::None());",
                "sl(&std.Option$::None());",
                "other(std.Option$::None());",
                "other(&std.Option$::None());",
                "f(&std.Option$::None(), 1u8);",
                "f(&std.Option$::Some(300), 1u8);",
                "f(&std.Option$::Unknown(), 1u8);",
                "f(std.Option$::None(), 1u8);",
                "f(std.Option$::Some(300), 1u8);",
                "f(&std.Option$::None(), zz);",
                "f(&if true { std.Option$::None() } else { std.Option$::Some(3) }, 1u8);",
                "g(&std.Option$::None());",
                "g(&std.Option$::Unknown());",
                "g(&std.Option$::Some(zz));",
                "g(std.Option$::Some(zz));",
                "g(std.Option$::None());",
                "g(std.Option$::Unknown());",
                "gm(&mut std.Option$::None());",
                "gm(&std.Option$::None());",
                "g::<std.Option<u8>>(&std.Option$::Some(300));",
                "g::<Missing>(&std.Option$::None());",
                "gs(&std.Option$::None(), 1u8);",
                "gs(std.Option$::None(), 1u8);",
                "gsl(&std.Option$::None());",
                "gsl(std.Option$::None());",
                "val(&std.Option$::None());",
                "zz(&std.Option$::None());",
                "let x = &std.Option$::None();",
            ][..],
        ),
        (
            "::<u8, u8>",
            &[
                "f(&std.Result$::Ok(1), 1u8);",
                "f(std.Result$::Ok(1), 1u8);",
            ][..],
        ),
    ] {
        for body in bodies {
            let template = format!("{REFERENCES}fn main() {{ {body} }}");
            same_as_explicit(&template, type_arguments).unwrap_err();
        }
    }
}
