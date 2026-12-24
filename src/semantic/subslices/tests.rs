use crate::types::{PlaceProjection, ReferenceAccess, ReferenceArgumentKind, SubsliceSource};

use crate::semantic::readonly_array_slices::check_body;

#[test]
fn subslices_record_original_base_places_and_source_permissions() {
    let source = "struct Row { items: [i32; 3] } fn take(xs: &[i32]) {} fn f(rows: &[Row], shared: &[i32], mutable: &mut [i32]) { take(&rows[1].items[0..2]); take(&shared[0..1]); take(&mutable[0..1]); }";
    let (_, references) = check_body(source);
    let arguments = references
        .arguments
        .iter()
        .map(|(_, _, argument)| argument)
        .collect::<Vec<_>>();
    assert_eq!(arguments.len(), 3);
    assert_eq!(
        arguments[0].path.projections,
        vec![
            PlaceProjection::Index(Some(1)),
            PlaceProjection::Field("items".into())
        ]
    );
    for argument in &arguments {
        assert_eq!(argument.access, ReferenceAccess::Shared);
        assert!(
            matches!(&argument.ty, crate::types::ResolvedType::Slice { element, access: ReferenceAccess::Shared } if **element == crate::types::ResolvedType::Int { width: crate::types::IntWidth::W32, signed: true })
        );
    }
    assert_eq!(
        arguments[0].kind,
        ReferenceArgumentKind::Subslice {
            source: SubsliceSource::Array { length: 3 }
        }
    );
    assert_eq!(
        arguments[1].kind,
        ReferenceArgumentKind::Subslice {
            source: SubsliceSource::Slice {
                access: ReferenceAccess::Shared
            }
        }
    );
    assert_eq!(
        arguments[2].kind,
        ReferenceArgumentKind::Subslice {
            source: SubsliceSource::Slice {
                access: ReferenceAccess::Mutable
            }
        }
    );
}

#[test]
fn subslices_type_both_endpoints_without_promoting_their_integer_types() {
    for (start, end) in [("0i8", "2u64"), ("0u64", "2i8"), ("2i64", "2u8")] {
        check_body(&format!(
            "fn take(xs: &[i32]) {{}} fn f(a: &[i32; 2]) {{ take(&a[{start}..{end}]); }}"
        ));
    }
    for ty in ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64"] {
        check_body(&format!(
            "fn take(xs: &[i32]) {{}} fn f(a: &[i32; 2], start: {ty}, end: {ty}) {{ take(&a[start..end]); }}"
        ));
    }
}

fn diagnostics(source: &str) -> Vec<(String, String)> {
    let program =
        crate::parser::Parser::new(crate::lexer::Lexer::new(source.to_owned())).parse_program();
    crate::semantic::analyze_semantics(&program)
        .err()
        .unwrap_or_default()
        .into_iter()
        .map(|d| (d.message, source[d.span.start..d.span.end].to_owned()))
        .collect()
}

#[test]
fn endpoints_cannot_move_the_owner_of_the_borrowed_range() {
    let declarations = "#[move] struct Owner { items: [u8; 4], id: i64 } impl Owner { fn eat(self: Self) -> i64 { return 0; } } fn take(o: Owner) -> i64 { return 0; } fn read(xs: &[u8]) {} fn write(xs: &mut [u8]) {} fn pick(o: &Owner) -> i64 { return 1; }";
    for (call, place) in [
        ("read(&o.items[take(o)..2]);", "o.items[take(o)..2]"),
        ("read(&o.items[0..take(o)]);", "o.items[0..take(o)]"),
        ("write(&mut o.items[0..o.eat()]);", "o.items[0..o.eat()]"),
        (
            "read(&o.items[if c { take(o) } else { 0i64 }..2]);",
            "o.items[if c { take(o) } else { 0i64 }..2]",
        ),
    ] {
        let source =
            format!("{declarations} fn f(first: Owner, c: bool) {{ let mut o = first; {call} }}");
        assert_eq!(
            diagnostics(&source),
            [("use of moved value".to_owned(), place.to_owned())],
            "{call}"
        );
    }
    for call in [
        "read(&o.items[take(other)..2]); take(o);",
        "read(&o.items[pick(&o)..2]); take(o); take(other);",
    ] {
        let source = format!("{declarations} fn f(o: Owner, other: Owner) {{ {call} }}");
        assert_eq!(diagnostics(&source), [], "{call}");
    }
    let moved = format!("{declarations} fn f(o: Owner) {{ take(o); read(&o.items[0..take(o)]); }}");
    assert_eq!(
        diagnostics(&moved),
        [
            ("use of moved value".to_owned(), "o.items".to_owned()),
            ("use of moved value".to_owned(), "o".to_owned()),
        ]
    );
}

#[test]
fn moving_the_owner_in_the_base_index_is_reported_only_on_the_base() {
    let source = "#[move] struct Owner { items: [[u8; 4]; 2] }
        fn take(o: Owner) -> i64 { return 0; }
        fn read(xs: &[u8]) {}
        fn f(o: Owner) { read(&o.items[take(o)][0..2]); }";
    assert_eq!(
        diagnostics(source),
        [(
            "use of moved value".to_owned(),
            "o.items[take(o)]".to_owned()
        )]
    );
}

#[test]
fn length_does_not_overlap_a_mutably_borrowed_element() {
    let declarations = "fn touch(x: &mut u8) -> i64 { x += 1u8; return 1; } fn all(xs: &mut [u8]) -> i64 { return 1; } fn add(a: i64, b: i64) -> i64 { return a + b; }";
    for (parameter, expression) in [
        ("xs: &mut [u8]", "touch(&mut xs[0]) + xs.len"),
        ("xs: &mut [u8]", "xs.len + touch(&mut xs[0])"),
        ("xs: &mut [u8], i: i64", "add(touch(&mut xs[i]), xs.len)"),
    ] {
        let source = format!("{declarations} fn f({parameter}) -> i64 {{ return {expression}; }}");
        assert_eq!(diagnostics(&source), [], "{expression}");
    }
    let source =
        format!("{declarations} fn f(xs: &mut [u8]) -> i64 {{ return all(&mut xs) + xs.len; }}");
    assert_eq!(
        diagnostics(&source),
        [(
            "place overlaps a mutable reference call in the same full expression".to_owned(),
            "xs.len".to_owned()
        )]
    );
}
