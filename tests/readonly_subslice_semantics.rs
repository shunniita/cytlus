use cytlus::{CompileInput, compile};

const PENDING: &str = "subslice range arguments are not implemented yet";

fn diagnostics(source: &str) -> Vec<cytlus::diagnostic::Diagnostic> {
    compile(CompileInput {
        source_name: "subslice.cyt",
        source,
    })
    .unwrap_err()
    .diagnostics
}

fn accepted(source: &str) {
    compile(CompileInput {
        source_name: "subslice.cyt",
        source,
    })
    .unwrap();
}

#[test]
fn subslice_bounds_reject_provable_errors_at_the_endpoint_or_range() {
    for (range, expected, needle) in [
        (
            "-1i8..1u64",
            "subslice endpoint `-1` cannot be negative",
            "-1i8",
        ),
        (
            "0u8..-1i64",
            "subslice endpoint `-1` cannot be negative",
            "-1i64",
        ),
        (
            "-9223372036854775808i64..1",
            "subslice endpoint `-9223372036854775808` cannot be negative",
            "-9223372036854775808i64",
        ),
        ("2u64..1i8", "subslice start `2` exceeds end `1`", ".."),
        (
            "3u8..n",
            "subslice endpoint `3` is out of range for array of length 2",
            "3u8",
        ),
        (
            "n..3u64",
            "subslice endpoint `3` is out of range for array of length 2",
            "3u64",
        ),
        (
            "0..18446744073709551615u64",
            "subslice endpoint `18446744073709551615` is out of range for array of length 2",
            "18446744073709551615u64",
        ),
    ] {
        let source = format!(
            "fn take(xs: &[i32]) {{}} fn unused<T>(a: &[i32; 2], n: i32, t: T) {{ take(&a[{range}]); }} fn main() {{}}"
        );
        let diagnostics = diagnostics(&source);
        let diagnostic = diagnostics
            .iter()
            .find(|d| d.message == expected)
            .unwrap_or_else(|| panic!("{source}: {diagnostics:?}"));
        assert_eq!(&source[diagnostic.span.start..diagnostic.span.end], needle);
        assert!(diagnostics.iter().all(|d| d.message != PENDING));
    }
    for range in ["-1..n", "n..-1", "2u64..1i8"] {
        let source =
            format!("fn take(xs: &[i32]) {{}} fn f(a: &[i32], n: i32) {{ take(&a[{range}]); }}");
        let diagnostics = diagnostics(&source);
        assert!(
            diagnostics
                .iter()
                .any(|d| d.message.contains("cannot be negative")
                    || d.message.contains("exceeds end")),
            "{diagnostics:?}"
        );
        assert!(diagnostics.iter().all(|d| d.message != PENDING));
    }
}

#[test]
fn subslice_endpoints_obey_the_existing_integer_type_limits() {
    for (range, expected) in [
        ("true..1", "a subslice endpoint does not accept `bool`"),
        ("0..1.0", "a subslice endpoint does not accept `f64`"),
        ("0..\"end\"", "a subslice endpoint does not accept `str`"),
        ("0..256u8", "`256` does not fit in `u8`"),
        ("false..true", "a subslice endpoint does not accept `bool`"),
    ] {
        let source =
            format!("fn take(xs: &[i32]) {{}} fn f(a: &[i32; 300]) {{ take(&a[{range}]); }}");
        let diagnostics = diagnostics(&source);
        assert!(
            diagnostics.iter().any(|d| d.message == expected),
            "{source}: {diagnostics:?}"
        );
        assert!(diagnostics.iter().all(|d| d.message != PENDING));
        if range == "false..true" {
            assert_eq!(
                diagnostics.iter().filter(|d| d.message == expected).count(),
                2
            );
        }
    }
}

#[test]
fn subslice_valid_types_and_boundary_equalities_generate_c() {
    for body in [
        "fn f(a: &[i32; 2]) { take(&a[2u64..2i8]); }",
        "fn f(a: &[i32], begin: i8, end: u64) { take(&a[begin..end]); }",
        "fn f(a: &mut [i32]) { take(&a[0u64..18446744073709551615u64]); }",
        "fn f(a: &mut [i32; 2]) { take(&a[0..2]); }",
        "struct Row { cells: [i32; 2] } fn f(rows: &[Row], i: u64) { take(&rows[i].cells[0..2]); }",
        "fn f(a: &[i32]) { defer take(&a[0..0]); }",
        "fn f<T>(a: &[i32], t: T) { take(&a[0..1]); } fn main() { let a: [i32; 2] = [1,2]; f::<i32>(&a, 0); }",
        "fn bound<T>(x: T) -> i32 { return 0; } fn f<T>(a: &[i32], t: T) { take(&a[bound::<i32>(0)..bound::<i32>(1)]); }",
        "struct Box<T> { value: T } fn bound<T>(x: T) -> i32 { return 0; } fn f(a: &[i32]) { take(&a[0..bound::<Box<i32>>(Box::<i32> { value: 1 })]); }",
    ] {
        accepted(&format!("fn take(xs: &[i32]) {{}} {body}"));
    }
    accepted(
        "struct Box<T> { value: T } fn take(xs: &[Box<i32>]) {} fn f(a: &[Box<i32>; 2]) { take(&a[0..1]); }",
    );
    accepted("fn take(xs: &[(i32, bool)]) {} fn f(a: &[(i32, bool)]) { take(&a[0..1]); }");
}

#[test]
fn subslice_context_and_base_restrictions_are_semantic_errors() {
    for (source, needle) in [
        (
            "fn take(xs: &mut [i32]) {} fn f(a: &[i32; 2]) { take(&mut a[0..1]); }",
            "cannot create mutable reference to immutable place",
        ),
        (
            "fn f(a: &[i32; 2]) { a[0..1]; }",
            "subslice ranges are only allowed in slice arguments",
        ),
        (
            "fn take(x: &i32) {} fn f(a: &[i32; 2]) { take(&a[0..1]); }",
            "subslice ranges are only allowed in slice arguments",
        ),
        (
            "fn take(xs: &[i32]) {} fn f() { take(&[1, 2][0..1]); }",
            "reference argument requires a place",
        ),
        (
            "fn array() -> [i32; 2] { return [1, 2]; } fn take(xs: &[i32]) {} fn f() { take(&array()[0..1]); }",
            "reference argument requires a place",
        ),
        (
            "fn take(xs: &[i32]) {} fn f(s: str) { take(&s[0..1]); }",
            "slice argument requires an array place or slice parameter",
        ),
        (
            "fn take(xs: &[bool]) {} fn f(a: &[i32; 2]) { take(&a[0..1]); }",
            "expected `&[bool]`, found `&[i32]`",
        ),
        (
            "fn f(a: &[i32; 2]) { let stored = &a[0..1]; }",
            "references are only allowed as call arguments",
        ),
        (
            "fn f(a: &[i32; 2]) -> i32 { return &a[0..1]; }",
            "references are only allowed as call arguments",
        ),
        (
            "const X: i32 = a[0..1]; fn main() {}",
            "expression is not allowed in a constant context",
        ),
        (
            "struct A { items: [i32; a[0..1]] } fn main() {}",
            "expression is not allowed in a constant context",
        ),
    ] {
        let diagnostics = diagnostics(source);
        assert!(
            diagnostics.iter().any(|d| d.message.contains(needle)),
            "{source}: {diagnostics:?}"
        );
        assert!(diagnostics.iter().all(|d| d.message != PENDING));
    }
}

#[test]
fn mutable_subslices_borrow_the_base_place_without_the_final_range() {
    let prefix = "struct P { a: [i32; 2], b: [i32; 2] } fn take(x: &mut [i32], y: &mut [i32]) {}";
    for (body, valid) in [
        ("take(&mut p.a[0..1], &mut p.b[0..1]);", true),
        ("take(&mut rows[0][0..1], &mut rows[1][0..1]);", true),
        ("take(&mut rows[i][0..1], &mut rows[j][1..2]);", false),
        ("take(&mut p.a[0..1], &mut p.a[1..2]);", false),
    ] {
        let source = format!(
            "{prefix} fn f(p: &mut P, rows: &mut [[i32; 2]; 2], i: i32, j: i32) {{ {body} }}"
        );
        if valid {
            accepted(&source);
        } else {
            let errors = diagnostics(&source);
            assert_eq!(errors.len(), 1, "{source}: {errors:?}");
            assert!(
                errors[0]
                    .message
                    .contains("overlapping reference arguments")
            );
        }
    }
    let source = "fn change(x: &mut [i32]) -> i32 { return 0; } fn f(a: &mut [i32]) -> i32 { return change(&mut a[1..2]) + a[0]; }";
    let errors = diagnostics(source);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].message.contains("same full expression"));
}

#[test]
fn subslice_borrows_keep_the_original_base_alias_rules() {
    for call in ["take(&a[0..1], &mut a[1]);", "take(&a[1..2], &mut a[0]);"] {
        let source = format!(
            "fn take(xs: &[i32], value: &mut i32) {{}} fn f(a: &mut [i32; 2]) {{ {call} }}"
        );
        let diagnostics = diagnostics(&source);
        assert!(
            diagnostics.iter().any(|d| d.message.contains("overlap")),
            "{source}: {diagnostics:?}"
        );
        assert!(diagnostics.iter().all(|d| d.message != PENDING));
    }
    for range in ["change(&mut a[0])..1", "0..change(&mut a[0])"] {
        let source = format!(
            "fn change(x: &mut i32) -> i32 {{ return x; }} fn take(xs: &[i32]) {{}} fn f(a: &mut [i32; 2]) {{ take(&a[{range}]); }}"
        );
        let diagnostics = diagnostics(&source);
        assert!(
            diagnostics.iter().any(|d| d.message
                == "place overlaps a mutable reference call in the same full expression"),
            "{source}: {diagnostics:?}"
        );
        assert!(diagnostics.iter().all(|d| d.message != PENDING));
    }
}

#[test]
fn subslice_analysis_reaches_both_endpoint_names_moves_and_nested_calls() {
    for range in ["missing_start..1", "0..missing_end"] {
        let source =
            format!("fn take(xs: &[i32]) {{}} fn f<T>(a: &[i32], t: T) {{ take(&a[{range}]); }}");
        let diagnostics = diagnostics(&source);
        assert!(
            diagnostics
                .iter()
                .any(|d| d.message.contains("undefined") && d.message.contains("missing_")),
            "{diagnostics:?}"
        );
        assert!(diagnostics.iter().all(|d| d.message != PENDING));
    }
    let source =
        "fn take(xs: &[i32]) {} fn f<T>(t: T) { take(&missing_base[missing_start..missing_end]); }";
    let errors = diagnostics(source);
    for name in ["missing_base", "missing_start", "missing_end"] {
        assert!(
            errors
                .iter()
                .any(|d| d.message.contains("undefined") && d.message.contains(name)),
            "{errors:?}"
        );
    }
    for range in ["consume(t)..consume(t)", "consume(t)..0", "0..consume(t)"] {
        let after = if range == "consume(t)..consume(t)" {
            ""
        } else {
            "consume(t);"
        };
        let source = format!(
            "#[move] struct Token {{ value: i32 }} fn consume(t: Token) -> i32 {{ return t.value; }} fn take(xs: &[i32]) {{}} fn f(a: &[i32]) {{ let t = Token {{ value: 0 }}; take(&a[{range}]); {after} }}"
        );
        let diagnostics = diagnostics(&source);
        assert!(
            diagnostics
                .iter()
                .any(|d| d.message.contains("moved") || d.message.contains("move")),
            "{source}: {diagnostics:?}"
        );
        assert!(diagnostics.iter().all(|d| d.message != PENDING));
    }
}
