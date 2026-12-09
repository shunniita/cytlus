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
