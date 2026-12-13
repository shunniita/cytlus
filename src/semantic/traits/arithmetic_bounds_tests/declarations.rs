use super::*;
use crate::semantic::AnalyzedBodies;
use crate::types::{BodyAnalysis, BodyId, BodyOwner, BoundArithmetic, CheckedOp};

fn check(source: &str) -> (AnalyzedBodies, Vec<Diagnostic>) {
    let program = parse(source, "");
    let (bodies, diagnostics, _) = generic_types::check_function_bodies(&program, None);
    (bodies, diagnostics)
}

fn check_std(source: &str) -> (AnalyzedBodies, Vec<Diagnostic>) {
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    let (mut loaded, std) = crate::modules::load_for_compilation("main.cyt", &files).unwrap();
    let checked = std.map(|std| crate::checked_operations::attach(&mut loaded, std));
    let (bodies, diagnostics, _) = generic_types::check_function_bodies(&loaded.program, checked);
    (bodies, diagnostics)
}

fn declaration_body(bodies: &AnalyzedBodies, id: usize) -> &BodyAnalysis {
    bodies
        .body_analyses
        .get(BodyId::Function(BodyOwner::Declaration(FunctionId(id))))
        .unwrap()
}

const BINARY: [(&str, &str, CheckedOp); 5] = [
    ("Add", "+", CheckedOp::Add),
    ("Sub", "-", CheckedOp::Sub),
    ("Mul", "*", CheckedOp::Mul),
    ("Div", "/", CheckedOp::Div),
    ("Rem", "%", CheckedOp::Rem),
];

#[test]
fn unused_declarations_type_and_record_arithmetic_by_body() {
    for (bound, expression, operation) in BINARY
        .map(|(bound, operator, op)| {
            (
                bound,
                format!("x {operator} y"),
                BoundArithmetic::Binary(op),
            )
        })
        .into_iter()
        .chain([("Neg", "-x".into(), BoundArithmetic::Neg)])
    {
        let source = format!(
            "struct Box<T> {{ value: T, count: i32 }}
             fn concrete<T: {bound}>(item: Box<T>) -> i32 {{ return item.count + 1; }}
             fn unused<T: {bound}>(x: T, y: T) -> T {{ return {expression}; }}"
        );
        let (bodies, diagnostics) = check(&source);
        assert_eq!(diagnostics, [], "{source}");
        assert!(declaration_body(&bodies, 0).bound_arithmetic.is_empty());
        let facts = declaration_body(&bodies, 1);
        let site = span_of(&source, &expression);
        assert_eq!(facts.bound_arithmetic, [(site, operation)].into());
        assert!(facts.expression_types.contains(&(
            site,
            ResolvedType::OpaqueParameter {
                declaration: FunctionId(1),
                index: 0,
            },
        )));
    }
}

#[test]
fn bounded_binary_type_mismatches_point_to_the_operator() {
    for (left_bound, right, found) in [("Add", "1", "i32"), ("Add", "y", "U"), ("Copy", "y", "U")] {
        let source =
            format!("fn unused<T: {left_bound}, U: Add>(x: T, y: U) {{ let n = x + {right}; }}");
        let (bodies, diagnostics) = check(&source);
        assert_eq!(
            diagnostics,
            [Diagnostic::new(
                format!("expected `T`, found `{found}`"),
                span_of(&source, "+"),
            )]
        );
        assert!(declaration_body(&bodies, 0).bound_arithmetic.is_empty());
    }
}

#[test]
fn arithmetically_unbounded_operands_keep_frozen_diagnostics() {
    for source in [
        include_str!("../../../../tests/arithmetic_bounds/compat/cases/reject_unbounded.cyt"),
        include_str!("../../../../tests/arithmetic_bounds/compat/cases/reject_copy_only.cyt"),
        include_str!("../../../../tests/arithmetic_bounds/compat/cases/reject_user_add.cyt"),
    ] {
        let program = parse(source, "");
        let (_, legacy, _) = generic_types::check_function_bodies(&program, None);
        let (_, bounded) = check(source);
        let site = span_of(source, "x + x");
        assert_eq!(
            bounded,
            [site.start, site.end - 1].map(|start| Diagnostic::new(
                "`+` does not accept `T`",
                Span::new(start, start + 1),
            ))
        );
        assert_eq!(bounded, legacy);
    }
}

#[test]
fn arithmetic_bounds_leave_other_numeric_restrictions_in_place() {
    for (expression, message, operand_count) in [
        ("x & y", "`&` does not accept `T`", 2),
        ("x << y", "`<<` does not accept `T`", 2),
        (
            "x as i32",
            "a conversion from `T` to `i32` is unsupported",
            1,
        ),
        (
            "wrapping_add(x, y)",
            "`wrapping_add` does not accept `T`",
            2,
        ),
        ("checked_add(x, y)", "`checked_add` does not accept `T`", 2),
        (
            "saturating_add(x, y)",
            "`saturating_add` does not accept `T`",
            2,
        ),
    ] {
        let source =
            format!("import std; fn unused<T: Add>(x: T, y: T) {{ let n = {expression}; }}");
        let (_, diagnostics) = check_std(&source);
        if operand_count == 1 {
            assert_eq!(
                diagnostics,
                [Diagnostic::new(message, span_of(&source, expression))]
            );
            continue;
        }
        let site = span_of(&source, expression);
        let expected: Vec<_> = expression
            .match_indices(['x', 'y'])
            .map(|(offset, _)| {
                Diagnostic::new(
                    message,
                    Span::new(site.start + offset, site.start + offset + 1),
                )
            })
            .collect();
        assert_eq!(expected.len(), operand_count);
        assert_eq!(diagnostics, expected, "{source}");
    }
}

#[test]
fn unused_compound_assignments_record_unit_in_statements_and_for_clauses() {
    for (bound, op, operation) in BINARY {
        let source = format!(
            "fn unused<T: {bound} + Copy>(a: T, y: T) {{
                let mut x = a;
                let mut count = 0;
                count += 1;
                x {op}= y;
                for (x {op}= y; false; x {op}= y) {{}}
            }}"
        );
        let (bodies, diagnostics) = check(&source);
        assert_eq!(diagnostics, [], "{source}");
        let facts = declaration_body(&bodies, 0);
        let assignment = format!("x {op}= y");
        let expected: std::collections::HashMap<_, _> = source
            .match_indices(&assignment)
            .map(|(start, text)| {
                let site = Span::new(start, start + text.len());
                assert!(facts.expression_types.contains(&(site, ResolvedType::Unit)));
                (site, BoundArithmetic::CompoundAssign(operation))
            })
            .collect();
        assert_eq!(expected.len(), 3);
        assert_eq!(facts.bound_arithmetic, expected);
        let concrete = span_of(&source, "count += 1");
        assert!(
            facts
                .expression_types
                .contains(&(concrete, ResolvedType::Unit))
        );
    }
}

#[test]
fn arithmetic_inside_a_literal_is_recorded_on_the_literal_body() {
    let literal = "fn() -> i32 {
        let mut x = make::<T>();
        let y = make::<T>();
        let sum = x + y;
        x += sum;
        return 0;
    }";
    let source = format!(
        "fn make<T>() -> T {{ return make::<T>(); }}
         fn unused<T: Add + Copy>() {{ let callback = {literal}; }}"
    );
    let (bodies, diagnostics) = check(&source);
    assert_eq!(diagnostics, []);
    let owner = BodyOwner::Declaration(FunctionId(1));
    let parent = BodyId::Function(owner);
    let child = BodyId::Literal {
        owner,
        site: span_of(&source, literal),
    };
    assert!(declaration_body(&bodies, 1).bound_arithmetic.is_empty());
    let facts = bodies.body_analyses.get(child).unwrap();
    assert_eq!(facts.parent, Some(parent));
    assert_eq!(
        facts.bound_arithmetic,
        [
            (
                span_of(&source, "x + y"),
                BoundArithmetic::Binary(CheckedOp::Add)
            ),
            (
                span_of(&source, "x += sum"),
                BoundArithmetic::CompoundAssign(CheckedOp::Add)
            ),
        ]
        .into()
    );
}

fn rejects(source: &str, highlighted: &str, message: &str) {
    let (_, diagnostics) = check(source);
    let start = source.rfind(highlighted).unwrap();
    assert_eq!(
        diagnostics,
        [Diagnostic::new(
            message,
            Span::new(start, start + highlighted.len())
        )],
        "{source}",
    );
}

#[test]
fn bounded_compound_assignments_use_existing_place_and_value_rules() {
    for (body, highlighted, message) in [
        ("let mut x = a; x += 1;", "+=", "expected `T`, found `i32`"),
        ("let mut x = a; x += z;", "+=", "expected `T`, found `U`"),
        (
            "let x = a; x += y;",
            "x",
            "cannot assign to immutable variable `x`",
        ),
        (
            "id::<T>(a) += y;",
            "id::<T>(a)",
            "invalid left-hand side of assignment",
        ),
        (
            "let mut x = a; let n = (x += y);",
            "x += y",
            "assignment does not produce a value",
        ),
        (
            "let mut x = a; x += missing;",
            "missing",
            "undefined variable `missing`",
        ),
        ("missing += y;", "missing", "undefined variable `missing`"),
    ] {
        let source = format!(
            "fn id<T>(x: T) -> T {{ return x; }}
             fn unused<T: Add + Copy, U: Add>(a: T, y: T, z: U) {{ {body} }}"
        );
        rejects(&source, highlighted, message);
    }
}

#[test]
fn bounded_compound_assignments_respect_projection_and_reference_permissions() {
    let source = "struct Box<T> { value: T }
        fn read<T: Copy>(place: &T) -> T { return place; }
        fn unused<T: Add + Copy>(slot: &mut T, arr: &mut [T; 1], item: &mut Box<T>, y: T) {
            slot += read::<T>(&slot);
            arr[0] += y;
            item.value += y;
        }";
    let (bodies, diagnostics) = check(source);
    assert_eq!(diagnostics, []);
    assert_eq!(declaration_body(&bodies, 1).bound_arithmetic.len(), 3);

    for (parameters, place, message) in [
        (
            "slot: &T",
            "slot",
            "cannot assign to parameter `slot`; parameters are immutable",
        ),
        (
            "arr: [T; 1]",
            "arr[0]",
            "cannot assign to a field or element of parameter `arr`; parameters are immutable",
        ),
        (
            "item: &Box<T>",
            "item.value",
            "cannot assign to a field or element of parameter `item`; parameters are immutable",
        ),
    ] {
        let source = format!(
            "struct Box<T> {{ value: T }}
             fn unused<T: Add + Copy>({parameters}, y: T) {{ {place} += y; }}"
        );
        rejects(&source, place, message);
    }

    let overlap =
        "fn replace<T: Copy>(place: &mut T, value: T) -> T { place = value; return place; }
        fn unused<T: Add + Copy>(a: T, y: T) { let mut x = a; x += replace::<T>(&mut x, y); }";
    let (_, diagnostics) = check(overlap);
    let place = span_of(overlap, "x +=");
    assert_eq!(
        diagnostics,
        [Diagnostic::new(
            "place overlaps a mutable reference call in the same full expression",
            Span::new(place.start, place.start + 1),
        )]
    );
}

#[test]
fn bounded_arithmetic_reads_direct_owned_operands_and_moves_nested_arguments() {
    let (_, diagnostics) = check(
        "fn keep<T: Add>(x: T) -> T { let sum = x + x; return x; }
         fn keep_neg<T: Neg>(x: T) -> T { let neg = -x; return x; }
         fn observe<T>(place: &T, sum: T) {}
         fn share<T: Add>(x: T) -> T { observe::<T>(&x, x + x); return x; }",
    );
    assert_eq!(diagnostics, []);

    rejects(
        "fn id<T>(x: T) -> T { return x; }
         fn unused<T: Add>(x: T) -> T { return id::<T>(x) + x; }",
        "x",
        "use of moved value",
    );
    rejects(
        "#[move] struct Key {}
         fn index<K>(key: K) -> i32 { return 0; }
         fn unused<T: Add + Copy>(items: [T; 1], key: Key, y: T) -> T {
             let sum = items[index::<Key>(key)] + y;
             index::<Key>(key);
             return sum;
         }",
        "key",
        "use of moved value",
    );
    rejects(
        "fn id<T>(x: T) -> T { return x; }
         fn observe<T>(place: &T, sum: T) {}
         fn unused<T: Add>(x: T, y: T) { observe::<T>(&x, id::<T>(x) + y); }",
        "&x",
        "reference argument overlaps a move in another argument of the same call",
    );
}

#[test]
fn bounded_arithmetic_needs_copy_to_read_referents_elements_and_fields() {
    for (ty, operand, message) in [
        (
            "&T",
            "x",
            "cannot move a value through a reference parameter",
        ),
        (
            "&mut T",
            "x",
            "cannot move a value through a reference parameter",
        ),
        ("[T; 1]", "x[0]", "cannot move an element out of an array"),
        ("Box<T>", "x.value", "cannot move a field out of a struct"),
    ] {
        for (bound, expression) in [
            ("Add", format!("{operand} + y")),
            ("Neg", format!("-{operand}")),
        ] {
            let source = format!(
                "struct Box<T> {{ value: T }}
                 fn unused<T: {bound}>(x: {ty}, y: T) -> T {{ return {expression}; }}"
            );
            rejects(&source, operand, message);
            let copy = source.replace(&format!("T: {bound}"), &format!("T: {bound} + Copy"));
            let (_, diagnostics) = check(&copy);
            assert_eq!(diagnostics, [], "{copy}");
        }
    }
}

#[test]
fn arithmetic_reads_in_defer_protect_owned_values() {
    for (bound, expression) in [("Add", "x + x"), ("Neg", "-x")] {
        let source = format!(
            "fn unused<T: {bound}>(x: T) -> T {{ defer {{ let sum = {expression}; }} return x; }}"
        );
        rejects(&source, "x", "cannot move a value protected by defer");
        let copy = source.replace(&format!("T: {bound}"), &format!("T: {bound} + Copy"));
        let (_, diagnostics) = check(&copy);
        assert_eq!(diagnostics, [], "{copy}");
    }
}

#[test]
fn compound_assignment_reads_the_old_value_and_restores_only_a_successful_local_store() {
    let (_, diagnostics) = check(
        "fn id<T>(x: T) -> T { return x; }
         fn keep_right<T: Add>(a: T, y: T) -> T { let mut x = a; x += y; return y; }
         fn restore<T: Add>(a: T) -> T { let mut x = a; x += id::<T>(x); return x; }",
    );
    assert_eq!(diagnostics, []);

    rejects(
        "fn unused<T: Add>(a: T, y: T) { let mut x = a; let moved = x; x += y; }",
        "x",
        "use of moved value",
    );
    rejects(
        "fn unused<T: Add>(a: T, y: T) -> T { let mut x = a; defer { x += y; } return y; }",
        "y",
        "cannot move a value protected by defer",
    );
}

#[test]
fn compound_assignment_needs_copy_for_reads_and_replacement_through_places() {
    for (ty, place, message) in [
        (
            "&mut T",
            "slot",
            "cannot move a value through a reference parameter",
        ),
        (
            "&mut [T; 1]",
            "slot[0]",
            "cannot move an element out of an array",
        ),
        (
            "&mut Box<T>",
            "slot.value",
            "cannot move a field out of a struct",
        ),
    ] {
        for assignment in [format!("{place} += x"), format!("x += {place}")] {
            let source = format!(
                "struct Box<T> {{ value: T }}
                 fn unused<T: Add>(a: T, slot: {ty}) {{ let mut x = a; {assignment}; }}"
            );
            rejects(&source, place, message);
            let (_, diagnostics) = check(&source.replace("T: Add", "T: Add + Copy"));
            assert_eq!(diagnostics, [], "{source}");
        }
    }
}

#[test]
fn compound_assignment_to_a_projection_does_not_restore_the_root() {
    let source = "#[move] struct Box<T> { value: T }
        fn take<T: Copy>(b: Box<T>) -> T { return b.value; }
        fn unused<T: Add + Copy>(a: Box<T>) {
            let mut x = a;
            x.value += take::<T>(x);
            let after = x;
        }";
    let (_, diagnostics) = check(source);
    let after = span_of(source, "x;");
    assert_eq!(
        diagnostics,
        [
            Diagnostic::new("use of moved value", span_of(source, "x.value")),
            Diagnostic::new(
                "use of moved value",
                Span::new(after.start, after.start + 1)
            ),
        ],
    );
}

#[test]
fn compound_assignment_propagates_a_rhs_error_before_the_local_store() {
    let source = "import std;
        fn wrap<T>(value: T) -> std.Result<T, u8> { return std.Result::<T, u8>::Ok(value); }
        fn discard<T>(value: T) {}
        fn unused<T: Add>(a: T, guard: T) -> std.Result<T, u8> {
            let mut x = a;
            errdefer discard::<T>(guard);
            x += wrap::<T>(x)?;
            return std.Result::<T, u8>::Ok(x);
        }";
    let (bodies, diagnostics) = check_std(source);
    assert_eq!(diagnostics, []);
    let facts = declaration_body(&bodies, 2);
    let propagation = span_of(source, "wrap::<T>(x)?");
    assert!(
        facts
            .propagations
            .iter()
            .any(|(site, _)| *site == propagation)
    );

    let cleanup = "errdefer discard::<T>(guard);";
    let two_cleanups = source.replace(cleanup, &format!("{cleanup} {cleanup}"));
    let (_, diagnostics) = check_std(&two_cleanups);
    let start = two_cleanups.rfind("guard").unwrap();
    assert_eq!(
        diagnostics,
        [Diagnostic::new(
            "cannot move a value protected by errdefer",
            Span::new(start, start + "guard".len()),
        )],
    );
}
