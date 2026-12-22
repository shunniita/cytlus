fn diagnostics(source: &str) -> Vec<crate::diagnostic::Diagnostic> {
    let mut files = crate::modules::InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    let (loaded, _, _) = crate::modules::load_with_recovery("main.cyt", &files).unwrap();
    crate::validated::analyze_program(&loaded.program, None, None)
        .err()
        .unwrap_or_default()
}
#[test]
fn borrow_text_internal_inputs_and_returns() {
    for source in [
        "fn f(s: str) -> i32 { if let t = s[2..1] { return 1; } else e { return 2; } }",
        "fn f(s: str) { if let t = s[0..1] { if let u = t[0..1] {} else {} } else {} }",
        "fn f(b: &[u8]) { if let t = strview::from_utf8(&b) {} else {} }",
        "fn f() { let b: [u8; 2] = [0, 1]; if let t = strview::from_utf8(&b[0..2]) {} else {} }",
    ] {
        assert!(
            diagnostics(source).is_empty(),
            "{source}: {:?}",
            diagnostics(source)
        );
    }
}

#[test]
fn borrow_text_rejections_have_exact_diagnostics() {
    use crate::diagnostic::{Diagnostic, Span};
    type Expected = (&'static str, usize, usize);
    let cases: &[(&str, &[Expected])] = &[
        (
            "fn f() { if let t = \"a\"[0..1] {} else {} }",
            &[(
                "bind the `str` to a variable before borrowing a substring",
                20,
                23,
            )],
        ),
        (
            "fn make() -> str { return \"a\"; } fn f() { if let t = make()[0..1] {} else {} }",
            &[(
                "bind the `str` to a variable before borrowing a substring",
                53,
                59,
            )],
        ),
        (
            "fn f(s: str, a: u32, b: bool) { if let t = s[a..b] {} else {} }",
            &[
                ("expected `i64`, found `u32`", 45, 46),
                ("expected `i64`, found `bool`", 48, 49),
            ],
        ),
        (
            "fn f(s: i32) { if let t = s[0..1] {} else {} }",
            &[("expected `str` or `strview`, found `i32`", 26, 27)],
        ),
        (
            "fn f(b: &[i32]) { if let t = strview::from_utf8(&b) {} else {} }",
            &[("expected `&[u8]`, found `&[i32]`", 48, 50)],
        ),
        (
            "fn f(s: str) { if let t = s[0..1] { e; } else e { t; } t; e; }",
            &[
                ("undefined variable `e`", 36, 37),
                ("undefined variable `t`", 50, 51),
                ("undefined variable `t`", 55, 56),
                ("undefined variable `e`", 58, 59),
            ],
        ),
        (
            "#[move] struct S { text: str } fn take(s: S) -> i64 { return 0; } fn f(s: S) { if let t = s.text[0..take(s)] {} else {} }",
            &[(
                "cannot change, mutably borrow or move this place while `t` borrows it",
                105,
                106,
            )],
        ),
        (
            "#[move] struct S {} fn take(s: S) {} fn f(s: str, x: S) { if let t = s[0..1] { take(x); take(x); } else {} }",
            &[("use of moved value", 93, 94)],
        ),
        (
            "fn end(s: &mut str) -> i64 { return 0; } fn f() { let mut s = \"a\"; if let t = s[0..end(&mut s)] {} else {} }",
            &[(
                "place overlaps a mutable reference call in the same full expression",
                78,
                79,
            )],
        ),
        (
            "fn f() { let b: [u8; 2] = [0, 1]; if let t = strview::from_utf8(&b[2..1]) {} else {} }",
            &[("subslice start `2` exceeds end `1`", 68, 70)],
        ),
    ];
    for (source, expected) in cases {
        let expected: Vec<_> = expected
            .iter()
            .map(|(message, start, end)| Diagnostic::new(*message, Span::new(*start, *end)))
            .collect();
        assert_eq!(diagnostics(source), expected, "{source}");
    }
}

#[test]
fn borrow_text_scopes_failure_type_and_independent_places() {
    for source in [
        "fn f(s: str) -> i32 { if let t = s[0..1] { return 0; } else e { match (e) { std.SubstrError::OutOfRange() => { return 1; }, std.SubstrError::NotBoundary() => { return 2; } } } }",
        "fn f(s: str) { let t = 1; let e = 2; if let t = s[0..1] {} else e {} let a: i32 = t; let b: i32 = e; }",
        "fn end(s: &mut i64) -> i64 { return 0; } struct S { text: str, other: i64 } fn f(p: &mut S) { if let t = p.text[0..end(&mut p.other)] {} else {} }",
        "fn end(s: &mut str) -> i64 { return 0; } fn f() { let mut s: [str; 2] = [\"a\", \"b\"]; if let t = s[0][0..end(&mut s[1])] {} else {} }",
        "fn f(s: str) { defer { if let t = s[0..1] {} else {} } }",
        "fn f<T>(s: str, x: T) { if let t = s[0..1] {} else {} } fn main() { f(\"a\", 1); }",
        "fn f(s: str) { let f = fn(s: str) -> i32 { if let t = s[0..1] { return 0; } else { return 1; } }; f(s); }",
        "fn f(s: str) { if let t = strview::from_utf8(&s.bytes) {} else {} }",
    ] {
        assert!(
            diagnostics(source).is_empty(),
            "{source}: {:?}",
            diagnostics(source)
        );
    }
}

#[test]
fn borrow_text_header_aliases_and_existing_input_bounds() {
    use crate::diagnostic::{Diagnostic, Span};
    let conflict = "place overlaps a mutable reference call in the same full expression";
    for (source, message, marker) in [
        (
            "fn end(p: &mut i64) -> i64 { return 0; } fn f(i: &mut i64, rows: &[str]) { if let t = rows[i][0..end(&mut i)] {} else {} }",
            conflict,
            "i][",
        ),
        (
            "fn end(s: &mut str) -> i64 { return 0; } fn f(i: i64, s: &mut [str]) { if let t = s[i][end(&mut s[0])..0] {} else {} }",
            conflict,
            "s[i][",
        ),
        (
            "fn end(b: &mut [u8]) -> i64 { return 0; } fn f(b: &mut [u8]) { if let t = strview::from_utf8(&b[0..end(&mut b)]) {} else {} }",
            conflict,
            "&b[0..end(&mut b)]",
        ),
    ] {
        let start = source.find(marker).unwrap();
        let length = if marker == "i][" {
            1
        } else if marker == "s[i][" {
            4
        } else {
            marker.len()
        };
        assert_eq!(
            diagnostics(source),
            vec![Diagnostic::new(message, Span::new(start, start + length))],
            "{source}"
        );
    }
}

#[test]
fn borrow_text_utf8_views_keep_later_move_checks() {
    use crate::diagnostic::{Diagnostic, Span};
    for source in [
        "#[move] struct H {} fn f(xs: &[u8], h: H) { if let t = strview::from_utf8(&xs) {} else {} h; h; }",
        "#[move] struct H {} fn f(xs: &[u8], h: H) { if let t = strview::from_utf8(&xs[0..1]) {} else {} h; h; }",
        "#[move] struct H {} fn f(s: str, h: H) { if let t = strview::from_utf8(&s.bytes) {} else {} h; h; }",
        "#[move] struct H {} fn f(s: str, h: H) { if let t = strview::from_utf8(&s.bytes[0..1]) {} else {} h; h; }",
    ] {
        let start = source.rfind("h;").unwrap();
        assert_eq!(
            diagnostics(source),
            vec![Diagnostic::new(
                "use of moved value",
                Span::new(start, start + 1)
            )],
            "{source}"
        );
    }
}

#[test]
fn borrow_text_utf8_requires_a_branch() {
    use crate::diagnostic::{Diagnostic, Span};
    for source in [
        "fn f(b: &[u8]) { strview::from_utf8(&b); }",
        "fn f(b: &[u8]) { let t = strview::from_utf8(&b); }",
    ] {
        let start = source.find("strview::").unwrap();
        let end = start + "strview::from_utf8(&b)".len();
        assert_eq!(
            diagnostics(source),
            vec![Diagnostic::new(
                "the result of `strview::from_utf8` must be handled by `if let`",
                Span::new(start, end)
            )],
            "{source}"
        );
    }
}

#[test]
fn borrow_text_value_escape_matrix() {
    use crate::diagnostic::{Diagnostic, Span};
    let message = "a borrowed string cannot be stored or used as a value";
    for body in [
        "@t@;",
        "let x = @t@;",
        "let x: str = @t@;",
        "let mut x = \"\"; x = @t@;",
        "return @t@;",
        "let x = (@t@, 1);",
        "let x: [str; 1] = [@t@];",
        "let x = @t@ as str;",
        "id(@t@);",
        "id::<str>(@t@);",
        "take(@t@);",
        "match (@t@) { _ => {} }",
        "match (@t@) { \"a\" => {}, _ => {} }",
        "if @t@ {}",
        "while @t@ {}",
        "@t@ + 1;",
        "!@t@;",
        "@t@ = 1;",
        "@t@ += 1;",
        "let x = S { value: @t@ };",
        "E::V(@t@);",
        "std.Option::<str>::Some(@t@);",
        "std.Result::<str, i32>::Ok(@t@);",
    ] {
        for header in ["fn f(t: strview) {", "fn f(s: str) { if let t = s[0..1] {"] {
            let prefix = format!(
                "import std; struct S {{ value: str }} enum E {{ V(str) }} fn id<T>(x: T) {{}} fn take(x: str) {{}} {header} "
            );
            let start = prefix.len() + body.find('@').unwrap();
            let suffix = if header.contains("if let") {
                "} else {} }"
            } else {
                "}"
            };
            let source = format!("{prefix}{} {suffix}", body.replace('@', ""));
            assert_eq!(
                diagnostics(&source),
                vec![Diagnostic::new(message, Span::new(start, start + 1))],
                "{source}"
            );
        }
    }
}

#[test]
fn borrow_text_forwarding_internal() {
    for source in [
        "fn a(t: strview) {} fn b(t: strview) { a(t); defer a(t); } fn f(s: str) { if let t = s[0..1] { b(t); } else {} }",
        "fn a<T>(t: strview, x: T) {} fn f(t: strview) { a(t, 1); a::<i32>(t, 1); }",
        "struct S {} impl S { fn a(s: &Self, t: strview) {} } fn f(s: &S, t: strview) { s.a(t); }",
        "fn next() -> i32 { return 1; } fn a(t: strview, x: i32) {} fn f(t: strview) { a(t, next()); }",
    ] {
        assert!(
            diagnostics(source).is_empty(),
            "{source}: {:?}",
            diagnostics(source)
        );
    }
}

#[test]
fn borrow_text_reference_and_capture_rejections() {
    use crate::diagnostic::{Diagnostic, Span};
    for body in [
        "id(@&@t);",
        "id(@&@mut t);",
        "take(@&@t);",
        "take(@&@mut t);",
    ] {
        let prefix = "fn id<T>(x: T) {} fn take(x: strview) {} fn f(t: strview) { ";
        let start = prefix.len() + body.find('@').unwrap();
        let width = body[body.find('@').unwrap() + 1..].find('@').unwrap();
        let source = format!("{prefix}{} }}", body.replace('@', ""));
        assert_eq!(
            diagnostics(&source),
            vec![Diagnostic::new(
                "a borrowed string cannot be referenced",
                Span::new(start, start + width)
            )],
            "{source}"
        );
    }
    let source = "fn take(t: strview) {} fn f(t: strview) { let cb = fn() -> Unit { take(t); }; }";
    let start = source.rfind("t);").unwrap();
    assert_eq!(
        diagnostics(source),
        vec![Diagnostic::new(
            "captured bindings must be initialized concrete copy values, not references or callable bindings",
            Span::new(start, start + 1)
        )]
    );
}

#[test]
fn borrow_text_diagnostic_order_and_retransmission() {
    use crate::diagnostic::{Diagnostic, Span};
    let source = "fn f(t: strview) { t + t; let x = t; }";
    let expected: Vec<_> = [19, 23, 34]
        .into_iter()
        .map(|start| {
            Diagnostic::new(
                "a borrowed string cannot be stored or used as a value",
                Span::new(start, start + 1),
            )
        })
        .collect();
    assert_eq!(diagnostics(source), expected);
    let source = "fn take(t: strview) {} fn relay<T>(t: strview, x: T) { take(t); } fn f(t: strview) { relay(t, 1); relay::<bool>(t, true); take(t); }";
    assert!(diagnostics(source).is_empty(), "{:?}", diagnostics(source));
}

#[test]
fn borrow_text_loan_lifetime_rejections() {
    use crate::diagnostic::{Diagnostic, Span};
    for marked in [
        "fn f() { let mut s = \"abc\"; if let t = s[0..1] { @s@ = \"x\"; } else {} }",
        "fn f() { let mut s = \"abc\"; if let t = s[0..1] { defer { @s@ = \"x\"; } } else {} }",
        "fn f() { let mut s = \"abc\"; if let t = s[0..1] { defer { @s@ = \"x\"; } return; } else {} }",
        "fn f() { let mut s = \"abc\"; if let t = s[0..1] { if let u = t[0..1] { return; } else { @s@ = \"x\"; } @s@ = \"y\"; } else {} }",
        "fn f() { let mut b: [u8; 2] = [0, 1]; if let t = strview::from_utf8(&b[0..1]) { @b[1]@ = 0; } else {} }",
        "fn f() { let mut s = \"abc\"; if let t = s[0..1] { if let u = t[0..0] {} else {} @s@ = \"x\"; } else {} }",
    ] {
        let mut source = String::new();
        let mut spans = Vec::new();
        let mut start = None;
        for c in marked.chars() {
            if c == '@' {
                if let Some(begin) = start.take() {
                    spans.push(Span::new(begin, source.len()));
                } else {
                    start = Some(source.len());
                }
            } else {
                source.push(c);
            }
        }
        let expected: Vec<_> = spans
            .into_iter()
            .map(|span| {
                Diagnostic::new(
                    "cannot change, mutably borrow or move this place while `t` borrows it",
                    span,
                )
            })
            .collect();
        assert_eq!(diagnostics(&source), expected, "{source}");
    }
}

#[test]
fn borrow_text_loan_lifetime_acceptances() {
    for source in [
        "fn read(t: strview) {} fn f() { let mut s = \"abc\"; defer { s = \"outer\"; } if let t = s[0..1] { defer read(t); } else { s = \"failure\"; } s = \"after\"; }",
        "fn read(t: strview) {} fn f() { let mut s = \"abc\"; defer { s = \"outer\"; } if let t = s[0..1] { defer read(t); return; } else { s = \"failure\"; } s = \"after\"; }",
        "fn f() { let mut b: [u8; 2] = [0, 1]; if let t = strview::from_utf8(&b[0..0]) {} else { b[0] = 1; } b[1] = 2; if let u = strview::from_utf8(&b) {} else {} }",
        "fn f() { let mut s = \"abc\"; while true { if let t = s[0..1] { break; } else { s = \"failure\"; } s = \"next\"; } s = \"after\"; }",
        "fn f() { let mut s = \"abc\"; if let t = s[0..1] { if let u = t[0..1] { return; } else {} } else { s = \"failure\"; } s = \"after\"; }",
    ] {
        assert!(
            diagnostics(source).is_empty(),
            "{source}: {:?}",
            diagnostics(source)
        );
    }
}

#[test]
fn borrow_text_moved_base_is_rejected() {
    use crate::diagnostic::{Diagnostic, Span};
    let source = "#[move] struct H { s: str } fn f(h: H) { h; if let t = h.s[0..1] {} else {} }";
    let start = source.find("h.s").unwrap();
    assert_eq!(
        diagnostics(source),
        vec![Diagnostic::new(
            "use of moved value",
            Span::new(start, start + 3)
        )]
    );
}
