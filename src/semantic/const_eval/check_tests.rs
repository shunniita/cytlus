use std::collections::HashSet;

use super::index::ConstId;
use super::ir::*;
use super::*;
use crate::ast::ModuleId;
use crate::lexer::Lexer;
use crate::modules::{InMemoryModuleSource, load_for_compilation};
use crate::parser::Parser;
use crate::types::{FunctionId, IntWidth};

fn parse(source: &str) -> Program {
    let mut parser = Parser::new(Lexer::new(source.to_owned()));
    let program = parser.parse_program();
    assert!(
        parser.diagnostics.is_empty(),
        "{source}: {:?}",
        parser.diagnostics
    );
    program
}

fn checked(source: &str) -> std::sync::Arc<ConstFacts> {
    let prepared = prepare(&parse(source));
    assert!(
        prepared.diagnostics.is_empty(),
        "{source}: {:?}",
        prepared.diagnostics
    );
    prepared.facts
}

fn integer(width: IntWidth, signed: bool) -> ConstType {
    ConstType::Integer(ConstIntegerType { width, signed })
}

#[test]
fn saturating_calls_keep_both_dependencies_and_the_finalized_integer_type() {
    use crate::types::SaturatingOp;
    let facts = checked(
        "const LEFT: u8 = 250; const fn right() -> u8 { return 10; } const VALUE: u8 = saturating_add(LEFT, right()); const INFERRED: u64 = saturating_sub(2, 1) + 3u64;",
    );
    let body = facts
        .bodies
        .iter()
        .find(|body| body.owner == ConstRoot::Constant(ConstId(1)))
        .unwrap();
    let ConstOp::Binary { op, left, right } = body.nodes[body.root.0].op else {
        panic!("a saturating call must lower to a binary operation");
    };
    assert_eq!(op, BinaryOp::Saturating(SaturatingOp::Add));
    assert_eq!(body.nodes[body.root.0].ty, integer(IntWidth::W8, false));
    assert_eq!(body.nodes[left.0].op, ConstOp::Constant(ConstId(0)));
    assert_eq!(
        body.nodes[right.0].op,
        ConstOp::Call {
            function: FunctionId(0),
            arguments: Vec::new()
        }
    );
    let inferred = facts
        .bodies
        .iter()
        .find(|body| body.owner == ConstRoot::Constant(ConstId(2)))
        .unwrap();
    let node = inferred
        .nodes
        .iter()
        .find(|node| {
            matches!(
                node.op,
                ConstOp::Binary {
                    op: BinaryOp::Saturating(SaturatingOp::Sub),
                    ..
                }
            )
        })
        .unwrap();
    assert_eq!(node.ty, integer(IntWidth::W64, false));
}

#[test]
fn a_runtime_shadow_of_a_saturating_name_has_one_array_length_diagnostic() {
    for name in ["saturating_add", "saturating_sub"] {
        let program = parse(&format!(
            "fn f() {{ let values: [i32; {name}(1, 2)] = [1, 2, 3]; }}"
        ));
        let prepared = prepare(&program);
        let expression = program
            .const_syntax
            .as_ref()
            .unwrap()
            .array_length_expressions
            .values()
            .next()
            .unwrap();
        let checker = check::ConstChecker::new(&program, &prepared.facts.index);
        let mut errors = Vec::new();
        let result = checker.check_array_length(
            ModuleId(0),
            &HashSet::from([name.to_owned()]),
            expression,
            &mut budget::Budget::default(),
            &mut errors,
        );
        assert!(result.is_none());
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].message,
            format!("constant expression cannot depend on runtime name `{name}`")
        );
    }
}

#[test]
fn typed_literals_keep_all_integer_types_and_signed_minima_without_positive_children() {
    for (name, width, signed, literal, value) in [
        ("i8", IntWidth::W8, true, "-128i8", -128),
        ("u8", IntWidth::W8, false, "255u8", 255),
        ("i16", IntWidth::W16, true, "-32768i16", -32768),
        ("u16", IntWidth::W16, false, "65535u16", 65535),
        ("i32", IntWidth::W32, true, "-2147483648i32", -2147483648),
        ("u32", IntWidth::W32, false, "4294967295u32", 4294967295),
        (
            "i64",
            IntWidth::W64,
            true,
            "-9223372036854775808i64",
            i128::from(i64::MIN),
        ),
        (
            "u64",
            IntWidth::W64,
            false,
            "18446744073709551615u64",
            i128::from(u64::MAX),
        ),
    ] {
        let source = format!("const N: {name} = {literal};");
        let facts = checked(&source);
        let body = &facts.bodies[0];
        assert_eq!(body.owner, ConstRoot::Constant(ConstId(0)));
        assert_eq!(body.nodes.len(), 1);
        assert_eq!(body.root, NodeId(0));
        let ConstType::Integer(ty) = integer(width, signed) else {
            unreachable!()
        };
        assert_eq!(body.nodes[0].ty, ConstType::Integer(ty));
        assert_eq!(
            body.nodes[0].op,
            ConstOp::Literal(TypedScalar::Integer { ty, value })
        );
        assert_eq!(
            &source[body.nodes[0].span.start..body.nodes[0].span.end],
            literal
        );
        let outside = if signed { value - 1 } else { value + 1 };
        assert!(TypedScalar::integer(ty, outside).is_none());
    }
}

#[test]
fn pending_arithmetic_is_settled_from_the_existing_operation_table() {
    let facts = checked(
        "const N: u64 = (1 + 2) * 3; const fn wide() -> i64 { return 2147483647 + 1; } const fn negate(n: i8) -> i8 { return -n; }",
    );
    let first = &facts.bodies[0];
    assert_eq!(first.nodes.len(), 5);
    assert!(
        first
            .nodes
            .iter()
            .all(|node| node.ty == integer(IntWidth::W64, false))
    );
    assert!(matches!(
        first.nodes[first.root.0].op,
        ConstOp::Binary {
            op: BinaryOp::Multiply,
            ..
        }
    ));
    let wide = &facts.bodies[1];
    assert!(
        wide.nodes
            .iter()
            .all(|node| node.ty == integer(IntWidth::W64, true))
    );
    let negate = &facts.bodies[2];
    assert_eq!(negate.slots, 1);
    assert!(matches!(
        negate.nodes[negate.root.0].op,
        ConstOp::Unary {
            op: UnaryOp::Negate,
            ..
        }
    ));
}

#[test]
fn parser_accepted_height_and_depth_fit_the_normal_test_stack() {
    let terms = ["1"; 128].join(" + ");
    let facts = checked(&format!("const N: i64 = {terms};"));
    assert_eq!(facts.bodies[0].nodes.len(), 255);
    let facts = checked(&format!("const B: bool = {}true;", "!".repeat(31)));
    assert_eq!(facts.bodies[0].nodes.len(), 32);
}

#[test]
fn calls_forward_constants_and_nested_shadowing_are_resolved_to_ids_and_slots() {
    let facts = checked(
        "fn ordinary() {} const ROOT: i32 = forward(LATER); const LATER: i32 = 4; const fn forward(n: i32) -> i32 { return if true { let n = n + 1 in if true { let n = n + 1 in n } else { n } } else { n }; }",
    );
    let root = &facts.bodies[0];
    assert_eq!(root.nodes[0].op, ConstOp::Constant(ConstId(1)));
    assert_eq!(
        root.nodes[root.root.0].op,
        ConstOp::Call {
            function: FunctionId(1),
            arguments: vec![NodeId(0)]
        }
    );
    let function = &facts.bodies[2];
    assert_eq!(function.owner, ConstRoot::Function(FunctionId(1)));
    assert_eq!(function.slots, 3);
    let locals: Vec<_> = function
        .nodes
        .iter()
        .filter_map(|node| match node.op {
            ConstOp::Local(slot) => Some(slot),
            _ => None,
        })
        .collect();
    assert_eq!(
        locals,
        [SlotId(0), SlotId(1), SlotId(2), SlotId(1), SlotId(0)]
    );
    for (position, node) in function.nodes.iter().enumerate() {
        match &node.op {
            ConstOp::Let { slot, value, body } => {
                assert!(value.0 < position && body.0 < position);
                assert!(slot.0 < function.slots);
            }
            ConstOp::If {
                condition,
                consequence,
                alternative,
            } => assert!(
                [condition, consequence, alternative]
                    .iter()
                    .all(|child| child.0 < position)
            ),
            _ => {}
        }
    }
}

#[test]
fn all_boolean_and_integer_operators_use_scalar_ir_and_validate_both_branches() {
    let facts = checked(
        "const fn select(ok: bool, n: i32) -> bool { return if !ok || (n < 1 && n <= 2) { (n > 3) == (n >= 4) } else { (n + 1 - 2 * 3 / n % 2) != 0 }; }",
    );
    let function = &facts.bodies[0];
    assert_eq!(function.nodes[function.root.0].ty, ConstType::Bool);
    let ops: Vec<_> = function
        .nodes
        .iter()
        .filter_map(|node| {
            if let ConstOp::Binary { op, .. } = node.op {
                Some(op)
            } else {
                None
            }
        })
        .collect();
    for op in [
        BinaryOp::Add,
        BinaryOp::Subtract,
        BinaryOp::Multiply,
        BinaryOp::Divide,
        BinaryOp::Remainder,
        BinaryOp::Equal,
        BinaryOp::NotEqual,
        BinaryOp::Less,
        BinaryOp::LessEqual,
        BinaryOp::Greater,
        BinaryOp::GreaterEqual,
        BinaryOp::And,
        BinaryOp::Or,
    ] {
        assert!(ops.contains(&op), "{op:?}");
    }
    checked(
        "const fn safe(ok: bool, n: i32) -> i32 { return if ok { 6 } else { 1 / n }; } const N: i32 = safe(true, 0);",
    );
}

#[test]
fn module_access_uses_the_definition_environment_and_rejects_external_private_names() {
    let mut source = InMemoryModuleSource::new();
    source.add_file(
        "main.cyt",
        "import helper; const N: i32 = helper.published();",
    );
    source.add_file("helper.cyt", "pub const fn published() -> i32 { return private(HIDDEN); } const fn private(n: i32) -> i32 { return n; } const HIDDEN: i32 = 7;");
    let (program, _) = load_for_compilation("main.cyt", &source).unwrap();
    let result = prepare(&program.program);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert_eq!(result.facts.bodies.len(), 4);
    for expression in ["helper.private(1)", "helper.HIDDEN"] {
        source.add_file(
            "main.cyt",
            format!("import helper; const N: i32 = {expression};"),
        );
        let (program, _) = load_for_compilation("main.cyt", &source).unwrap();
        let result = prepare(&program.program);
        assert_eq!(result.diagnostics.len(), 1, "{:?}", result.diagnostics);
        assert!(result.diagnostics[0].message.contains("not public"));
    }
}

#[test]
fn array_input_requires_explicit_module_and_runtime_shadow_environment() {
    let program =
        parse("const N: u64 = 2; fn ordinary() { let values: [i32; (N + 1)] = [1, 2, 3]; }");
    let prepared = prepare(&program);
    assert!(prepared.diagnostics.is_empty());
    let expression = program
        .const_syntax
        .as_ref()
        .unwrap()
        .array_length_expressions
        .values()
        .next()
        .unwrap();
    let mut errors = Vec::new();
    let checker = check::ConstChecker::new(&program, &prepared.facts.index);
    let body = checker
        .check_array_length(
            ModuleId(0),
            &HashSet::new(),
            expression,
            &mut budget::Budget::default(),
            &mut errors,
        )
        .unwrap();
    assert!(errors.is_empty());
    assert_eq!(body.owner, ConstRoot::ArrayLength(expression.span()));
    assert_eq!(body.nodes[body.root.0].ty, integer(IntWidth::W64, false));
    assert!(
        checker
            .check_array_length(
                ModuleId(0),
                &HashSet::from(["N".to_owned()]),
                expression,
                &mut budget::Budget::default(),
                &mut errors
            )
            .is_none()
    );
    assert_eq!(errors.len(), 1);
    assert!(errors[0].message.contains("runtime name `N`"));

    for (expression, expected) in [
        ("(1 + 2) * 3", integer(IntWidth::W32, true)),
        ("(1 + 2) * 3u64", integer(IntWidth::W64, false)),
    ] {
        let program = parse(&format!(
            "fn ordinary() {{ let values: [i32; {expression}] = [1]; }}"
        ));
        let prepared = prepare(&program);
        let checker = check::ConstChecker::new(&program, &prepared.facts.index);
        let expression = program
            .const_syntax
            .as_ref()
            .unwrap()
            .array_length_expressions
            .values()
            .next()
            .unwrap();
        let mut errors = Vec::new();
        let body = checker
            .check_array_length(
                ModuleId(0),
                &HashSet::new(),
                expression,
                &mut budget::Budget::default(),
                &mut errors,
            )
            .unwrap();
        assert!(errors.is_empty());
        assert!(body.nodes.iter().all(|node| node.ty == expected));
    }
}

#[test]
fn bitwise_and_shift_expressions_lower_all_operators_and_settle_pending_types() {
    let facts = checked(
        "const fn combine(a: u8, b: u8) -> u8 { return ((~a) & b) | ((a ^ b) << 1) | (b >> 2); }
         const MIXED: u16 = ((~0) & 255) | (1 << 8);
         const SHIFTS: i32 = (16 >> 1) ^ (1 << 3);",
    );
    let combine = &facts.bodies[0];
    let unary_ops: Vec<_> = combine
        .nodes
        .iter()
        .filter_map(|node| match node.op {
            ConstOp::Unary { op, .. } => Some((op, node.ty)),
            _ => None,
        })
        .collect();
    assert!(unary_ops.contains(&(UnaryOp::BitwiseNot, integer(IntWidth::W8, false))));

    let binary_ops: Vec<_> = combine
        .nodes
        .iter()
        .filter_map(|node| match node.op {
            ConstOp::Binary { op, .. } => Some((op, node.ty)),
            _ => None,
        })
        .collect();
    for expected_op in [
        BinaryOp::BitwiseAnd,
        BinaryOp::BitwiseOr,
        BinaryOp::BitwiseXor,
        BinaryOp::ShiftLeft,
        BinaryOp::ShiftRight,
    ] {
        assert!(
            binary_ops.contains(&(expected_op, integer(IntWidth::W8, false))),
            "missing {expected_op:?} in {binary_ops:?}"
        );
    }

    let mixed = facts
        .bodies
        .iter()
        .find(|body| body.owner == ConstRoot::Constant(ConstId(0)))
        .unwrap();
    assert!(
        mixed
            .nodes
            .iter()
            .all(|node| node.ty == integer(IntWidth::W16, false)),
        "{:?}",
        mixed.nodes
    );

    for (expr, expected) in [
        ("~0 & 7", integer(IntWidth::W32, true)),
        ("(1 << 3) | 2u64", integer(IntWidth::W64, false)),
    ] {
        let program = parse(&format!(
            "fn ordinary() {{ let values: [i32; {expr}] = [1]; }}"
        ));
        let prepared = prepare(&program);
        assert!(
            prepared.diagnostics.is_empty(),
            "{expr}: {:?}",
            prepared.diagnostics
        );
        let body = prepared
            .facts
            .bodies
            .iter()
            .find(|body| matches!(body.owner, ConstRoot::ArrayLength(_)))
            .unwrap();
        assert!(
            body.nodes.iter().all(|node| node.ty == expected),
            "{expr}: {:?}",
            body.nodes
        );
    }
}

#[test]
fn unused_short_circuited_and_unselected_bitwise_rejections_preserve_typing_and_syntax_rules() {
    for (source, needle, expected) in [
        (
            "const BAD: bool = ~true;",
            "true",
            "`~` does not accept `bool`",
        ),
        (
            "const fn dead() -> bool { return true & false; }",
            "true",
            "`&` does not accept `bool`",
        ),
        (
            "const fn dead(x: i32) -> i32 { return 1 << true; }",
            "true",
            "`<<` does not accept `bool`",
        ),
        (
            "const BAD: u8 = if true { 1u8 } else { 1u8 << -1 };",
            "1",
            "unary `-` does not accept `u8`",
        ),
        (
            "const BAD: i8 = if true { 1i8 } else { 1i8 << 8i32 };",
            "<<",
            "expected `i8`, found `i32`",
        ),
        (
            "const BAD: i8 = if true { 1i8 } else { 1i8 << 200 };",
            "200",
            "`200` does not fit in `i8`",
        ),
        (
            "const BAD: i8 = if true { 1i8 } else { 1i8 << -129 };",
            "-129",
            "`-129` does not fit in `i8`",
        ),
        (
            "const BAD: bool = false && ((1u8 << (8)) == 0u8);",
            "8",
            "shift count `8` is out of range for `u8`: expected 0 to 7",
        ),
        (
            "const BAD: i32 = if true { 1 } else { 1 >> -(1) };",
            "-(1",
            "shift count `-1` is out of range for `i32`: expected 0 to 31",
        ),
        (
            "const BAD: i32 = if true { 1 } else { 1 >> (-1) };",
            "-1",
            "shift count `-1` is out of range for `i32`: expected 0 to 31",
        ),
        (
            "const BAD: i32 = if true { 1 } else { wrapping_add(1, 2) };",
            "wrapping_add",
            "undefined const function `wrapping_add`",
        ),
        (
            "const fn bad(x: i32) -> i32 { return x <<= 1; }",
            "x <<= 1",
            "expression is not allowed in a constant context",
        ),
        (
            "const BAD: i32 = 1.0 & 2.0;",
            "1.0",
            "expression is not allowed in a constant context",
        ),
        (
            "const BAD: i32 = (1 << 2) as i32;",
            "1 << 2) as i32",
            "expression is not allowed in a constant context",
        ),
    ] {
        let prepared = prepare(&parse(source));
        assert!(
            !prepared.diagnostics.is_empty(),
            "{source} must fail: {:?}",
            prepared.diagnostics
        );
        let diagnostic = &prepared.diagnostics[0];
        assert!(
            diagnostic.message.contains(expected),
            "{source}: expected `{expected}`, got `{}`",
            diagnostic.message
        );
        assert_eq!(
            &source[diagnostic.span.start..diagnostic.span.end],
            needle,
            "{source}"
        );
    }

    for source in [
        "fn f() { let a: [u8; (1 << 2) as i32] = [1]; }",
        "fn f() { let mut x = 1; let a: [u8; (x <<= 1)] = [1]; }",
    ] {
        let program = parse(source);
        let expression = program
            .const_syntax
            .as_ref()
            .unwrap()
            .array_length_expressions
            .values()
            .next()
            .unwrap();
        let prepared = prepare(&program);
        let checker = check::ConstChecker::new(&program, &prepared.facts.index);
        let mut errors = Vec::new();
        assert!(
            checker
                .check_array_length(
                    ModuleId(0),
                    &HashSet::new(),
                    expression,
                    &mut budget::Budget::default(),
                    &mut errors
                )
                .is_none()
        );
        assert!(
            errors
                .iter()
                .all(|d| d.message == "expression is not allowed in a constant context"),
            "{source}: {errors:?}"
        );
    }
}
