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
                "cannot change or move the borrowed place in the same full expression",
                90,
                96,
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
