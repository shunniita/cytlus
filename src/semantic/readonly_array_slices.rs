use super::*;

fn parse(source: &str) -> Program {
    let mut parser = crate::parser::Parser::new(crate::lexer::Lexer::new(source.into()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    program
}

#[test]
fn slice_signatures_preserve_concrete_elements_and_shared_passing() {
    let program = parse(
        "struct Record { value: i32 } enum Flag { Yes } fn f(a: &[i32], b: &[[i32; 2]], c: &[(i32, str)], d: &[Record], e: &[Flag]) {}",
    );
    let mut diagnostics = Vec::new();
    let raw = collect_globals(&program, &mut diagnostics);
    let (globals, _) = resolve_globals(
        &program,
        &raw,
        &mut DeclarationTypes::default(),
        &mut diagnostics,
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let i32_type = ResolvedType::Int {
        width: IntWidth::W32,
        signed: true,
    };
    let elements = [
        i32_type.clone(),
        ResolvedType::Array {
            element: Box::new(i32_type.clone()),
            length: 2,
        },
        ResolvedType::Tuple(vec![i32_type, ResolvedType::Str]),
        ResolvedType::Struct(StructId(0)),
        ResolvedType::Enum(EnumId(0)),
    ];
    for (parameter, element) in globals.signatures[0].params.iter().zip(elements) {
        assert_eq!(
            *parameter,
            ParameterType {
                ty: ResolvedType::Slice {
                    element: Box::new(element),
                    access: crate::types::ReferenceAccess::Shared
                },
                passing: ParameterPassing::Reference(ReferenceAccess::Shared)
            }
        );
    }
}

#[test]
fn public_compilation_accepts_slices_through_both_semantic_paths() {
    for source in [
        "fn f(xs: &[i32]) {} fn main() {}",
        "fn f<U>(xs: &[i32], u: U) {} fn main() {}",
        "struct Box<T> { value: T } fn f(xs: &[Box<i32>]) {} fn main() {}",
        "fn f<U>(xs: &[i32], u: U) {} fn main() { let a: [i32; 1] = [1]; f::<i32>(&a, 1); }",
    ] {
        crate::compile(crate::CompileInput {
            source_name: "slices.cyt",
            source,
        })
        .unwrap_or_else(|diagnostics| panic!("{source}: {diagnostics:?}"));
    }
}

fn checked_model_parts(
    source: &str,
) -> (
    Program,
    generic_types::GlobalInputs,
    AnalyzedBodies,
    moves::MoveCheck,
) {
    let program = parse(source);
    let mut diagnostics = Vec::new();
    let mut declarations = DeclarationTypes::default();
    let raw = collect_globals(&program, &mut diagnostics);
    let (globals, kinds) = resolve_globals(&program, &raw, &mut declarations, &mut diagnostics);
    let mut references = references::ReferenceTable::default();
    for (raw, signature) in raw.raw_signatures.iter().zip(&globals.signatures) {
        for ((name, _), parameter) in raw.params.iter().zip(&signature.params) {
            references.parameters.push((name.span(), parameter.passing));
        }
    }
    let bodies = analyze_bodies(
        &program,
        &globals,
        &kinds,
        &mut declarations,
        &mut references,
        &mut diagnostics,
    );
    references.check_full_expressions(&program, &mut diagnostics);
    let moves = moves::check(
        &program,
        &moves::FlowInputs {
            body_analyses: &bodies.body_analyses,
            body_facts: None,
            standard_results: &bodies.standard_results,
            kinds: &kinds,
            globals: &globals,
            declarations: &declarations,
            references: &references,
            calls: &bodies.call_functions,
            literals: &bodies.struct_literals,
            constructors: &bodies.constructors,
            matches: &bodies.matches,
            iterator_headers: &bodies.iterator_headers,
            arithmetic: &bodies.arithmetic,
            used_types: &bodies.used_types,
        },
        &mut diagnostics,
    );
    assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
    let order = crate::struct_graph::build(&globals.structs, &globals.enums).unwrap();
    (
        program,
        generic_types::GlobalInputs {
            provenance: Default::default(),
            globals,
            moves: kinds,
            declarations,
            references,
            order,
            definitions: Vec::new(),
            merged: Default::default(),
        },
        bodies,
        moves,
    )
}

pub(super) fn check_body(source: &str) -> (AnalyzedBodies, references::ReferenceTable) {
    let (_, inputs, bodies, _) = checked_model_parts(source);
    (bodies, inputs.references)
}

pub(super) fn evaluation_model(source: &str) -> (Program, SemanticModel) {
    let (program, inputs, bodies, moves) = checked_model_parts(source);
    let mut model = build_body_model(inputs, bodies, moves);
    model.evaluation = evaluation::plan_evaluation(&program.functions, &model);
    (program, model)
}

#[test]
fn slice_reads_and_forwarding_typecheck_and_generate_c() {
    for source in [
        "fn take(xs: &[i32]) -> i64 { return xs.len; } fn relay(xs: &[i32]) -> i32 { take(&xs); return xs[0]; } fn main() { let a: [i32; 2] = [1, 2]; take(&a); let b: [i32; 3] = [1, 2, 3]; take(&b); }",
        "struct Row { cells: [i32; 2] } fn take(xs: &[i32]) {} fn f(rows: &[Row], i: u64) { take(&rows[i].cells); }",
        "fn read(x: &i32) {} fn f(xs: &[[i32; 2]], i: i64, j: u64) { read(&xs[i][j]); let n: i64 = xs.len; }",
        "fn f(xs: &[i32]) { if true { let xs: i32 = 2; let copy: i32 = xs; } xs[0]; }",
        "fn take(xs: &[i32]) {} fn f(a: [i32; 2], b: &[i32; 3], c: &mut [i32; 4]) { take(&a); take(&b); take(&c); }",
        "fn take(xs: &[i32]) {} fn read(x: &i32) {} fn f(xs: &[i32]) { defer take(&xs); defer read(&xs[0]); let copy = xs[0]; }",
    ] {
        check_body(source);
        crate::compile(crate::CompileInput {
            source_name: "slices.cyt",
            source,
        })
        .unwrap_or_else(|diagnostics| panic!("{source}: {diagnostics:?}"));
    }
}

#[test]
fn slice_use_errors_do_not_cascade_in_unused_or_generic_bodies() {
    for (body, expected, needle) in [
        (
            "let copy = xs;",
            "a slice parameter cannot be used as a value",
            "xs;",
        ),
        ("xs;", "a slice parameter cannot be used as a value", "xs;"),
        (
            "let pair = (xs, 1);",
            "a slice parameter cannot be used as a value",
            "xs,",
        ),
        (
            "let holder = Holder { value: xs };",
            "a slice parameter cannot be used as a value",
            "xs }",
        ),
        (
            "let copy = xs; copy;",
            "a slice parameter cannot be used as a value",
            "xs;",
        ),
        (
            "return xs;",
            "a slice parameter cannot be used as a value",
            "xs;",
        ),
        (
            "value(xs);",
            "a slice parameter cannot be used as a value",
            "xs)",
        ),
        (
            "take(xs);",
            "a slice parameter cannot be used as a value",
            "xs)",
        ),
        (
            "take(&mut xs);",
            "reference argument access does not match the parameter",
            "&mut xs",
        ),
        (
            "take(&[1, 2]);",
            "reference argument requires a place",
            "&[",
        ),
        ("take(&1);", "reference argument requires a place", "&1"),
        (
            "take(&temporary());",
            "reference argument requires a place",
            "&temporary",
        ),
        (
            "take(&\"abc\");",
            "reference argument requires a place",
            "&\"",
        ),
        (
            "let text: str = \"abc\"; take(&text);",
            "slice argument requires an array place or slice parameter",
            "&text",
        ),
        (
            "let a: [u8; 2] = [1, 2]; take(&a);",
            "expected `&[i32]`, found `&[u8]`",
            "&a",
        ),
        ("xs[-1];", "slice index `-1` cannot be negative", "-1"),
        ("xs[true];", "an array index does not accept `bool`", "true"),
        (
            "xs[0] = 1;",
            "cannot assign to a field or element of parameter `xs`; parameters are immutable",
            "xs[0]",
        ),
        (
            "xs.len = 1;",
            "cannot assign to a field or element of parameter `xs`; parameters are immutable",
            "xs.len",
        ),
        (
            "mutate(&mut xs[0]);",
            "cannot create mutable reference to immutable place `xs`",
            "xs[0]",
        ),
        (
            "mutate(&mut xs);",
            "cannot create mutable reference to immutable place `xs`",
            "xs)",
        ),
        (
            "xs = 1;",
            "cannot assign to parameter `xs`; parameters are immutable",
            "xs =",
        ),
        (
            "readlen(&xs.len);",
            "reference argument requires a place; slice length is not a place",
            "&xs.len",
        ),
        (
            "match (&xs) { _ => {} }",
            "a slice parameter cannot be used as a value",
            "xs)",
        ),
    ] {
        for generic in [false, true] {
            let params = if generic { "<U>" } else { "" };
            let source = format!(
                "struct Holder {{ value: i32 }} fn value(x: i32) {{}} fn take(x: &[i32]) {{}} fn mutate(x: &mut i32) {{}} fn readlen(x: &i64) {{}} fn temporary() -> [i32; 2] {{ return [1, 2]; }} fn unused{params}(xs: &[i32]) {{ {body} }} fn main() {{}}"
            );
            let diagnostics = analyze_semantics(&parse(&source)).unwrap_err();
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert_eq!(diagnostics[0].message, expected, "{source}");
            let start = source.rfind(needle).unwrap();
            assert!(
                diagnostics[0].span.start >= start
                    && diagnostics[0].span.start < start + needle.len(),
                "{source}: {diagnostics:?}"
            );
        }
    }
}

#[test]
fn invalid_slice_declarations_do_not_create_argument_cascades() {
    let source = "fn bad(xs: &[Missing]) {} fn f(xs: &[i32]) { bad(&xs); }";
    let diagnostics = analyze_semantics(&parse(source)).unwrap_err();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].message, "undefined type name `Missing`");
}

#[test]
fn slice_borrow_records_keep_projection_paths_and_anchors() {
    use crate::types::{PlaceProjection, ReferenceArgumentKind};
    let source = "struct Row { cells: [i32; 2] } fn take(xs: &[i32]) {} fn read(x: &i32) {} fn f(rows: &[Row], i: u64) { take(&rows[i].cells); read(&rows[i].cells[1]); } fn relay(xs: &[i32]) { take(&xs); }";
    let (_, references) = check_body(source);
    let array = references
        .reference_argument_at(span(source, "&rows[i].cells"))
        .unwrap();
    assert_eq!(array.kind, ReferenceArgumentKind::ArraySlice { length: 2 });
    assert!(
        matches!(&array.ty, ResolvedType::Slice { element, .. } if **element == scopes::tests::i32_ty())
    );
    assert_eq!(array.path.root_declaration, span(source, "rows"));
    assert_eq!(
        array.path.projections,
        [
            PlaceProjection::Index(None),
            PlaceProjection::Field("cells".into())
        ]
    );
    assert_eq!(array.anchors.len(), 1);
    assert_eq!(array.anchors[0].access, span(source, "rows[i]"));
    assert_eq!(array.anchors[0].ty, ResolvedType::Struct(StructId(0)));
    let ordinary = references
        .reference_argument_at(span(source, "&rows[i].cells[1]"))
        .unwrap();
    assert_eq!(ordinary.kind, ReferenceArgumentKind::Address);
    assert_eq!(
        ordinary.path.projections,
        [
            PlaceProjection::Index(None),
            PlaceProjection::Field("cells".into()),
            PlaceProjection::Index(Some(1))
        ]
    );
    assert_eq!(ordinary.anchors.len(), 2);
    let forwarded = references
        .reference_argument_at(span(source, "&xs"))
        .unwrap();
    assert_eq!(forwarded.kind, ReferenceArgumentKind::ForwardedSlice);
    assert_eq!(
        forwarded.path.root_declaration.start,
        source.rfind("xs: &[i32]").unwrap()
    );
    assert!(forwarded.path.projections.is_empty());
    assert!(forwarded.anchors.is_empty());
    let use_span = Span::new(span(source, "&xs").start + 1, span(source, "&xs").end);
    assert_eq!(
        references
            .reference_parameter_use_at(use_span)
            .unwrap()
            .access,
        ReferenceAccess::Shared
    );
}

fn span(source: &str, needle: &str) -> Span {
    let start = source.find(needle).unwrap();
    Span::new(start, start + needle.len())
}

#[test]
fn slice_bounds_always_use_runtime_length_without_losing_index_signedness() {
    use crate::types::{BoundsLength, BoundsSite};
    let source = "fn f(xs: &[[i32; 2]], i: i8, u: u64) { xs[0]; xs[18446744073709551615u64]; xs[i][u]; xs[1][0]; }";
    let (bodies, _) = check_body(source);
    for (access, index, signed) in [
        ("xs[0]", "0", true),
        (
            "xs[18446744073709551615u64]",
            "18446744073709551615u64",
            false,
        ),
        ("xs[i]", "i", true),
        ("xs[1]", "1", true),
    ] {
        let site = span(source, access);
        assert_eq!(
            bodies
                .bounds_sites
                .iter()
                .find(|(at, _)| *at == site)
                .map(|(_, bound)| *bound),
            Some(BoundsSite::Runtime {
                signed,
                length: BoundsLength::Slice(Span::new(site.start, site.start + 2))
            }),
            "{index}"
        );
    }
    assert!(bodies.bounds_sites.contains(&(
        span(source, "xs[i][u]"),
        BoundsSite::Runtime {
            signed: false,
            length: BoundsLength::Fixed(2)
        }
    )));
    assert!(
        bodies
            .bounds_sites
            .contains(&(span(source, "xs[1][0]"), BoundsSite::Constant))
    );
}

#[test]
fn slice_generic_forwarding_and_move_analysis_reach_the_same_rules() {
    let source = "fn take<T>(xs: &[i32], tag: T) -> i64 { return xs.len; } fn relay<U>(xs: &[i32], tag: U) -> i32 { take::<U>(&xs, tag); return xs[0]; } fn main() { let a: [i32; 2] = [1, 2]; relay::<i32>(&a, 1); }";
    let program = parse(source);
    let (_, diagnostics, _) = generic_types::check_function_bodies(&program, None);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    crate::compile(crate::CompileInput {
        source_name: "slices.cyt",
        source,
    })
    .unwrap();

    let source = "#[move] struct Resource { value: i32 } fn consume(r: Resource) {} fn f(xs: &[i32], r: Resource) { xs[0]; consume(r); consume(r); }";
    let diagnostics = analyze_semantics(&parse(source)).unwrap_err();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].message, "use of moved value");

    let source = "#[move] struct Holder { row: [i32; 2] } fn consume(xs: &[i32], h: Holder) {} fn f(h: Holder) { consume(&h.row, h); }";
    let diagnostics = analyze_semantics(&parse(source)).unwrap_err();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(
        diagnostics[0].message,
        "reference argument overlaps a move in another argument of the same call"
    );
}

#[test]
fn slice_element_fields_are_shared_and_length_is_i64() {
    for (body, message) in [
        (
            "xs[0].value = 1;",
            "cannot assign to a field or element of parameter `xs`; parameters are immutable",
        ),
        (
            "mutate(&mut xs[0].value);",
            "cannot create mutable reference to immutable place `xs`",
        ),
        ("let length: i32 = xs.len;", "expected `i32`, found `i64`"),
    ] {
        let source = format!(
            "struct Record {{ value: i32 }} fn mutate(x: &mut i32) {{}} fn f(xs: &[Record]) {{ {body} }}"
        );
        let diagnostics = analyze_semantics(&parse(&source)).unwrap_err();
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        assert_eq!(diagnostics[0].message, message);
    }
}

#[test]
fn slice_borrows_obey_original_path_overlap_rules() {
    let prefix = "fn shared(xs: &[i32], x: &i32) {} fn mixed(xs: &[i32], x: &mut i32) {} ";
    for body in [
        "shared(&a, &a[0]); a[0] = 2;",
        "mixed(&rows[0], &mut rows[1][0]);",
    ] {
        let source = format!(
            "{prefix} fn f() {{ let mut a: [i32; 2] = [1, 2]; let mut rows: [[i32; 2]; 2] = [[1, 2], [3, 4]]; {body} }}"
        );
        check_body(&source);
    }
    for body in ["mixed(&a, &mut a[0]);", "mixed(&rows[0], &mut rows[0][1]);"] {
        let source = format!(
            "{prefix} fn f() {{ let mut a: [i32; 2] = [1, 2]; let mut rows: [[i32; 2]; 2] = [[1, 2], [3, 4]]; {body} }}"
        );
        let diagnostics = analyze_semantics(&parse(&source)).unwrap_err();
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "overlapping reference arguments are not allowed when either is mutable"
        );
    }
}

#[test]
fn slice_type_display_includes_reference_access_once() {
    let program = parse("fn f(xs: &[i32]) {}");
    let mut diagnostics = Vec::new();
    let raw = collect_globals(&program, &mut diagnostics);
    let (globals, _) = resolve_globals(
        &program,
        &raw,
        &mut DeclarationTypes::default(),
        &mut diagnostics,
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(
        typing::display_type(&globals.signatures[0].params[0].ty, &globals),
        "&[i32]"
    );
}

#[test]
fn concrete_slice_resolution_preserves_access_for_complete_elements() {
    let program = parse(
        "struct Record { value:i32 } enum Flag { Yes } fn f(a:&[i32], b:&[[str;2]], c:&[(i32,bool)], d:&[Record], e:&[Flag]) {}",
    );
    let mut diagnostics = Vec::new();
    let raw = collect_globals(&program, &mut diagnostics);
    let (globals, _) = resolve_globals(
        &program,
        &raw,
        &mut DeclarationTypes::default(),
        &mut diagnostics,
    );
    for access in [ReferenceAccess::Shared, ReferenceAccess::Mutable] {
        for ((_, syntax), shared) in raw.raw_signatures[0]
            .params
            .iter()
            .zip(&globals.signatures[0].params)
        {
            let TypeSyntax::Reference { referent, .. } = syntax else {
                panic!()
            };
            let resolved = resolve_type(
                referent,
                TypePosition::SliceTarget(access),
                ModuleId(0),
                &raw,
                &mut diagnostics,
            );
            let ResolvedType::Slice {
                element,
                access: actual,
            } = &resolved
            else {
                panic!("{resolved:?}")
            };
            let ResolvedType::Slice {
                element: expected, ..
            } = &shared.ty
            else {
                panic!()
            };
            assert_eq!(element, expected);
            assert_eq!(*actual, access);
            let display = typing::display_type(&resolved, &globals);
            assert!(
                display.starts_with(if access == ReferenceAccess::Shared {
                    "&["
                } else {
                    "&mut ["
                }),
                "{display}"
            );
            assert_eq!(display.matches('&').count(), 1);
            ParameterType {
                ty: resolved,
                passing: ParameterPassing::Reference(access),
            }
            .assert_slice_passing();
        }
    }
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
}
