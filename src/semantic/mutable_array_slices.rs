use super::*;

fn parse(source: &str) -> Program {
    let mut parser = crate::parser::Parser::new(crate::lexer::Lexer::new(source.into()));
    let program = parser.parse_program();
    assert!(
        parser.diagnostics.is_empty(),
        "{source}: {:?}",
        parser.diagnostics
    );
    program
}

#[test]
fn mutable_slice_bodies_check_raw_source_before_evaluation_planning() {
    for source in [
        "fn change(x: &mut i32) {} fn read(x: &i32) {} fn view(xs: &[i32]) {} fn take(xs: &mut [i32]) {} fn relay(xs: &mut [i32]) { xs[0] = 1; xs[0] += 2; change(&mut xs[0]); read(&xs[0]); take(&mut xs); view(&xs); xs[0] = 3; let n: i64 = xs.len; }",
        "struct Row { len: i32, cells: [i32; 2] } fn change(x: &mut i32) {} fn take(xs: &mut [i32]) {} fn f(xs: &mut [Row], i: u64) { xs[i].len = 1; xs[i].len += 1; change(&mut xs[i].len); xs[i].cells[0] = 2; xs[i].cells[1] += 3; take(&mut xs[i].cells); }",
        "fn take(xs: &mut [i32]) {} fn f(a: &mut [i32; 2]) { take(&mut a); } fn main() { let mut a: [i32; 4] = [1, 2, 3, 4]; let mut b: [i32; 8] = [1, 2, 3, 4, 5, 6, 7, 8]; take(&mut a); take(&mut b); }",
        "fn view(xs: &[i32]) {} fn take(xs: &mut [i32]) {} fn f<T>(xs: &mut [i32], tag: T) { xs[0] += 1; take(&mut xs); view(&xs); } fn main() {}",
        "struct Box<T> { value: T } fn f(xs: &mut [Box<i32>]) { xs[0].value += 1; }",
    ] {
        let program = parse(source);
        let (_, diagnostics, _) = generic_types::check_function_bodies(&program, None);
        assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
    }
}

#[test]
fn mutable_slice_body_errors_are_reported_at_the_invalid_use() {
    for (body, expected) in [
        (
            "xs.len = 1;",
            "the body and length of a slice cannot be assigned",
        ),
        (
            "xs.len += 1;",
            "the body and length of a slice cannot be assigned",
        ),
        (
            "xs = 1;",
            "the body and length of a slice cannot be assigned",
        ),
        (
            "xs += 1;",
            "the body and length of a slice cannot be assigned",
        ),
        (
            "readlen(&xs.len);",
            "reference argument requires a place; slice length is not a place",
        ),
        (
            "changelen(&mut xs.len);",
            "reference argument requires a place; slice length is not a place",
        ),
        (
            "change(&mut xs);",
            "a slice parameter can only be borrowed as a slice argument",
        ),
        (
            "let copy = xs;",
            "a slice parameter cannot be used as a value",
        ),
        ("return xs;", "a slice parameter cannot be used as a value"),
        ("value(xs);", "a slice parameter cannot be used as a value"),
        ("xs[-1];", "slice index `-1` cannot be negative"),
        ("xs[true] = 1;", "an array index does not accept `bool`"),
        ("xs[0] = true;", "expected `i32`, found `bool`"),
    ] {
        for generic in [false, true] {
            let params = if generic { "<T>" } else { "" };
            let source = format!(
                "fn change(x: &mut i32) {{}} fn readlen(x: &i64) {{}} fn changelen(x: &mut i64) {{}} fn value(x: i32) {{}} fn f{params}(xs: &mut [i32]) {{ {body} }} fn main() {{}}"
            );
            let diagnostics = crate::compile(crate::CompileInput {
                source_name: "mutable.cyt",
                source: &source,
            })
            .unwrap_err()
            .diagnostics;
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert_eq!(diagnostics[0].message, expected, "{source}");
            assert!(
                diagnostics[0].span.start >= source.find(body).unwrap(),
                "{diagnostics:?}"
            );
        }
    }
}

#[test]
fn mutable_slice_public_compilation_accepts_concrete_and_generic_bodies() {
    for source in [
        "fn f(xs: &mut [i32]) {} fn main() {}",
        "fn f<T>(xs: &mut [i32], tag: T) {} fn main() {}",
        "struct Box<T> { value: T } fn f(xs: &mut [Box<i32>]) {} fn main() {}",
        "fn f<T>(xs: &mut [i32], tag: T) { xs[0] += 1; } fn main() { let mut a: [i32; 2] = [1, 2]; f::<bool>(&mut a, true); }",
    ] {
        crate::compile(crate::CompileInput {
            source_name: "mutable.cyt",
            source,
        })
        .unwrap_or_else(|errors| panic!("{source}: {errors:?}"));
    }
}

fn site(source: &str, needle: &str) -> Span {
    let start = source.find(needle).unwrap();
    Span::new(start, start + needle.len())
}

#[test]
fn mutable_slice_borrows_record_destination_access_and_original_places() {
    use crate::types::{PlaceProjection, ReferenceArgumentKind};
    let source = "struct Row { cells: [i32; 2] } fn take(xs: &mut [i32]) {} fn view(xs: &[i32]) {} fn change(x: &mut i32) {} fn relay(xs: &mut [i32]) { take(&mut xs); view(&xs); change(&mut xs[0]); } fn f(rows: &mut [Row], i: u64) { take(&mut rows[i].cells); view(&rows[i].cells); }";
    let (_, references) = readonly_array_slices::check_body(source);
    for (argument, access, kind, projections) in [
        (
            "&mut xs",
            ReferenceAccess::Mutable,
            ReferenceArgumentKind::ForwardedSlice,
            vec![],
        ),
        (
            "&xs",
            ReferenceAccess::Shared,
            ReferenceArgumentKind::SharedSliceReborrow,
            vec![],
        ),
        (
            "&mut xs[0]",
            ReferenceAccess::Mutable,
            ReferenceArgumentKind::Address,
            vec![PlaceProjection::Index(Some(0))],
        ),
        (
            "&mut rows[i].cells",
            ReferenceAccess::Mutable,
            ReferenceArgumentKind::ArraySlice { length: 2 },
            vec![
                PlaceProjection::Index(None),
                PlaceProjection::Field("cells".into()),
            ],
        ),
        (
            "&rows[i].cells",
            ReferenceAccess::Shared,
            ReferenceArgumentKind::ArraySlice { length: 2 },
            vec![
                PlaceProjection::Index(None),
                PlaceProjection::Field("cells".into()),
            ],
        ),
    ] {
        let reference = references
            .reference_argument_at(site(source, argument))
            .unwrap();
        assert_eq!(reference.access, access, "{argument}");
        assert_eq!(reference.kind, kind, "{argument}");
        assert_eq!(reference.path.projections, projections, "{argument}");
        if kind != ReferenceArgumentKind::Address {
            assert_eq!(
                reference.ty,
                ResolvedType::Slice {
                    element: Box::new(scopes::tests::i32_ty()),
                    access
                }
            );
        }
    }
    let whole = references
        .reference_argument_at(site(source, "&mut xs"))
        .unwrap();
    let element = references
        .reference_argument_at(site(source, "&mut xs[0]"))
        .unwrap();
    assert_eq!(whole.path.root_declaration, element.path.root_declaration);
}

#[test]
fn mutable_slice_loans_keep_existing_exclusivity_rules() {
    let prefix = "fn mixed(xs: &mut [i32], x: &i32) {} fn reversed(x: &i32, xs: &mut [i32]) {} fn pair(xs: &mut [i32], ys: &mut [i32]) {} fn copy(xs: &mut [i32], x: i32) {} ";
    for body in [
        "mixed(&mut xs, &xs[0]);",
        "reversed(&xs[0], &mut xs);",
        "pair(&mut xs, &mut xs);",
    ] {
        for generic in [false, true] {
            let source = format!(
                "{prefix} fn f{}(xs: &mut [i32]) {{ {body} }}",
                if generic { "<T>" } else { "" }
            );
            let errors = crate::compile(crate::CompileInput {
                source_name: "mutable.cyt",
                source: &source,
            })
            .unwrap_err()
            .diagnostics;
            assert_eq!(errors.len(), 1, "{source}: {errors:?}");
            assert_eq!(
                errors[0].message,
                "overlapping reference arguments are not allowed when either is mutable"
            );
            let later = body.find(", ").unwrap() + 2;
            assert_eq!(errors[0].span.start, source.find(body).unwrap() + later);
        }
    }
    for body in [
        "pair(&mut a, &mut b); a[0] += 1; pair(&mut a, &mut b);",
        "copy(&mut a, a[0]);",
        "pair(&mut rows[0], &mut rows[1]);",
    ] {
        let source = format!(
            "{prefix} fn f() {{ let mut a: [i32; 2] = [1, 2]; let mut b: [i32; 2] = [3, 4]; let mut rows: [[i32; 2]; 2] = [[1, 2], [3, 4]]; {body} }}"
        );
        readonly_array_slices::check_body(&source);
    }
}

#[test]
fn mutable_slice_eligibility_and_readonly_restrictions_are_not_weakened() {
    for (source, message) in [
        (
            "fn take(xs: &mut [i32]) {} fn f(xs: &[i32]) { take(&mut xs); }",
            "cannot create mutable reference to immutable place `xs`",
        ),
        (
            "fn take(xs: &mut [i32]) {} fn f() { let a: [i32; 2] = [1, 2]; take(&mut a); }",
            "cannot create mutable reference to immutable place `a`",
        ),
        (
            "fn take(xs: &mut [i32]) {} fn f() { let mut a: [u8; 2] = [1, 2]; take(&mut a); }",
            "expected `&mut [i32]`, found `&mut [u8]`",
        ),
        (
            "fn take(xs: &mut [i32]) {} fn f() { let mut a: [i32; 2] = [1, 2]; take(&a); }",
            "reference argument access does not match the parameter",
        ),
        (
            "fn take(xs: &mut [i32]) {} fn f() { take(&mut [1, 2]); }",
            "reference argument requires a place",
        ),
        (
            "fn f(xs: &[i32]) { xs[0] += 1; }",
            "cannot assign to a field or element of parameter `xs`; parameters are immutable",
        ),
        (
            "fn f(xs: &mut [str]) { xs[0][0] = 1; }",
            "the bytes and length of a `str` cannot be assigned",
        ),
        (
            "fn f(xs: &mut [i32]) { let action = fn() -> Unit { xs[0]; }; }",
            "captured bindings must be initialized concrete copy values, not references or callable bindings",
        ),
        (
            "extern \"C\" fn f(xs: &mut [i32]);",
            "slice parameter `xs` of an external C function needs a length parameter marked `#[length_of(xs)]`",
        ),
        (
            "#[export] fn f(xs: &mut [i32]) {}",
            "slice parameters cannot be used at the external C boundary",
        ),
        (
            "fn f() { let action = fn(xs: &mut [i32]) -> Unit {}; }",
            "reference types are only allowed",
        ),
        (
            "const fn f(xs: &mut [i32]) -> i32 { return 1; }",
            "const function parameter type",
        ),
        (
            "fn f<T>(xs: &mut [T]) {}",
            "slice element types cannot depend on type parameters",
        ),
        (
            "struct Box<T> { value: T } fn f<T>(xs: &mut [Box<T>]) {}",
            "slice element types cannot depend on type parameters",
        ),
        (
            "fn f(xs: &mut [[i64; 9223372036854775807]]) {}",
            "object size exceeds the Cytlus limit of 9223372036854775807 bytes",
        ),
    ] {
        for prefix in ["", "struct ForceGeneric<T> { value: T } "] {
            let source = format!("{prefix}{source}");
            parse(&source);
            let errors = crate::compile(crate::CompileInput {
                source_name: "mutable.cyt",
                source: &source,
            })
            .unwrap_err()
            .diagnostics;
            assert!(
                errors.iter().any(|error| error.message.contains(message)),
                "{source}: {errors:?}"
            );
            assert!(
                !errors
                    .iter()
                    .any(|error| error.message == "mutable slice parameters are not supported"),
                "{source}: {errors:?}"
            );
        }
    }
}
