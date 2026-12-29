use super::budget::{Budget, Limits};
use super::evaluate::{ConstEvaluator, ConstantValue, EvalFailure};
use super::index::ConstId;
use super::ir::{ConstOp, TypedScalar};
use super::*;
use crate::{ast::ModuleId, diagnostic::Span, lexer::Lexer, parser::Parser};
use std::collections::{HashMap, HashSet};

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

fn ready_integer(value: ConstantValue) -> i128 {
    let ConstantValue::Ready(TypedScalar::Integer { value, .. }) = value else {
        panic!("{value:?}")
    };
    value
}

fn checked(source: &str) -> (Program, ConstIndex, Vec<TypedConstBody>) {
    let program = parse(source);
    let mut errors = Vec::new();
    let index = ConstIndex::collect(
        &program,
        program.const_syntax.as_ref().unwrap(),
        &mut errors,
    );
    let bodies = check::check_declarations(
        &program,
        program.const_syntax.as_ref().unwrap(),
        &index,
        Default::default(),
        &mut Budget::default(),
        &mut errors,
    )
    .bodies;
    assert!(errors.is_empty(), "{source}: {errors:?}");
    (program, index, bodies)
}

fn small_limits() -> Limits {
    Limits {
        nodes: 1_000,
        root_steps: 1_000,
        compile_steps: 10_000,
        frames: 100,
    }
}

#[test]
fn saturating_operations_charge_both_children_and_the_binary_step() {
    for expression in ["saturating_add(1, 2)", "saturating_sub(1, 2)"] {
        let source = format!("const VALUE: i32 = {expression};");
        let (_, _, bodies) = checked(&source);
        for allowed in [5, 6] {
            let mut evaluator = ConstEvaluator::new(&bodies, HashMap::new(), 1);
            let mut budget = Budget {
                limits: Limits {
                    root_steps: allowed,
                    ..small_limits()
                },
                ..Budget::default()
            };
            let result = evaluator.evaluate(ConstRoot::Constant(ConstId(0)), &mut budget);
            if allowed == 5 {
                assert!(
                    matches!(result, Err(EvalFailure::Limit { kind: "step", .. })),
                    "{result:?}"
                );
            } else {
                assert!(result.is_ok(), "{result:?}");
                assert_eq!(budget.steps, 6);
            }
        }
        for allowed in [2, 3] {
            let program = parse(&source);
            let mut errors = Vec::new();
            let index = ConstIndex::collect(
                &program,
                program.const_syntax.as_ref().unwrap(),
                &mut errors,
            );
            let mut budget = Budget {
                limits: Limits {
                    nodes: allowed,
                    ..small_limits()
                },
                ..Budget::default()
            };
            check::check_declarations(
                &program,
                program.const_syntax.as_ref().unwrap(),
                &index,
                Default::default(),
                &mut budget,
                &mut errors,
            );
            if allowed == 2 {
                assert!(
                    errors.iter().any(|error| error.message
                        == "constant evaluation type-check node limit exceeded"),
                    "{errors:?}"
                );
            } else {
                assert!(errors.is_empty(), "{errors:?}");
                assert_eq!(budget.nodes, 3);
            }
        }
    }
}

#[test]
fn static_failure_origins_survive_forwarding_and_invalid_function_bodies() {
    for source in [
        "const USE: i32 = BAD; const BAD: i32 = missing; const GOOD: i32 = 42;",
        "const USE: i32 = FORWARD; const FORWARD: i32 = bad(); const fn bad() -> i32 { return missing; } const GOOD: i32 = 42;",
        "const USE: i32 = forward(); const fn forward() -> i32 { return bad(); } const fn bad() -> i32 { return missing; } const GOOD: i32 = 42;",
        "const USE: i32 = BAD; const BAD: i32 = false; const GOOD: i32 = 42;",
        "const USE: i32 = BAD; const BAD: f64 = 1.0; const GOOD: i32 = 42;",
        "const USE: i32 = bad(); const fn bad() -> f64 { return 1.0; } const GOOD: i32 = 42;",
        "const USE: i32 = forward(); const fn forward() -> i32 { return bad(); } const fn bad() -> f64 { return 1.0; } const GOOD: i32 = 42;",
    ] {
        let prepared = prepare(&parse(source));
        assert_eq!(
            prepared.diagnostics.len(),
            1,
            "{source}: {:?}",
            prepared.diagnostics
        );
        let cause = prepared.diagnostics[0].span;
        for value in &prepared.facts.values[..prepared.facts.values.len() - 1] {
            assert_eq!(*value, ConstantValue::Invalid(cause), "{source}");
        }
        assert_eq!(ready_integer(*prepared.facts.values.last().unwrap()), 42);
    }
}

#[test]
fn dependencies_outside_cycles_keep_a_diagnosed_origin() {
    let prepared = prepare(&parse(
        "const USE: i32 = A; const A: i32 = B; const B: i32 = A; const GOOD: i32 = 42;",
    ));
    assert_eq!(prepared.diagnostics.len(), 2);
    let ConstantValue::Invalid(cause) = prepared.facts.values[0] else {
        panic!("{:?}", prepared.facts.values)
    };
    assert!(
        prepared.diagnostics.iter().any(|d| d.span == cause),
        "{cause:?}: {:?}",
        prepared.diagnostics
    );
    assert_eq!(ready_integer(prepared.facts.values[3]), 42);
}

#[test]
fn array_length_api_keeps_known_invalid_origins_without_secondary_diagnostics() {
    for (declarations, expression) in [
        ("const BAD: i32 = missing;", "BAD"),
        ("const fn bad() -> i32 { return missing; }", "bad()"),
        (
            "const USE: i32 = A; const A: i32 = B; const B: i32 = A;",
            "USE",
        ),
    ] {
        let source = format!(
            "{declarations} const GOOD: i32 = 42; fn f() {{ let a: [i32; {expression}] = [1]; }}"
        );
        let program = parse(&source);
        let mut errors = Vec::new();
        let index = ConstIndex::collect(
            &program,
            program.const_syntax.as_ref().unwrap(),
            &mut errors,
        );
        let mut budget = Budget::default();
        let checked = check::check_declarations(
            &program,
            program.const_syntax.as_ref().unwrap(),
            &index,
            Default::default(),
            &mut budget,
            &mut errors,
        );
        let invalid = dependencies::validate(
            &program,
            &index,
            &checked.bodies,
            checked.failures,
            &mut errors,
        );
        let mut evaluator = ConstEvaluator::new(&checked.bodies, invalid, index.constants.len());
        let length_expression = program
            .const_syntax
            .as_ref()
            .unwrap()
            .array_length_expressions
            .values()
            .next()
            .unwrap();
        let length = check::ConstChecker::new(&program, &index)
            .check_array_length(
                ModuleId(0),
                &HashSet::new(),
                length_expression,
                &mut budget,
                &mut errors,
            )
            .unwrap();
        let original_count = errors.len();
        assert!(original_count > 0);
        let failure = evaluator
            .evaluate_array_length(&length, &mut budget)
            .unwrap_err();
        let EvalFailure::InvalidDependency(cause) = failure else {
            panic!("{failure:?}")
        };
        assert!(
            errors.iter().any(|d| d.span == cause),
            "{source}: {cause:?}: {errors:?}"
        );
        if !declarations.contains("const A:") {
            assert_eq!(&source[cause.start..cause.end], "missing");
        }
        failure.report(length_expression.span(), &mut errors);
        assert_eq!(errors.len(), original_count);
        let good = ConstId(index.constants.len() - 1);
        assert!(matches!(
            evaluator.evaluate(ConstRoot::Constant(good), &mut budget),
            Ok(TypedScalar::Integer { value: 42, .. })
        ));
    }
}

#[test]
fn scalar_values_are_bound_with_exact_width_and_signed_arithmetic() {
    for (name, minimum, maximum) in [
        ("i8", -128, 127),
        ("u8", 0, 255),
        ("i16", -32768, 32767),
        ("u16", 0, 65535),
        ("i32", -2147483648, 2147483647),
        ("u32", 0, 4294967295),
        ("i64", i128::from(i64::MIN), i128::from(i64::MAX)),
        ("u64", 0, i128::from(u64::MAX)),
    ] {
        let source = format!(
            "const MIN: {name} = {minimum}; const MAX: {name} = {maximum}; const SUM: {name} = (MAX - 1) + 1; const PRODUCT: {name} = MAX * 1; const QUOTIENT: {name} = MAX / 1; const REMAINDER: {name} = MAX % 2;"
        );
        let prepared = prepare(&parse(&source));
        assert!(
            prepared.diagnostics.is_empty(),
            "{source}: {:?}",
            prepared.diagnostics
        );
        let values: Vec<_> = prepared
            .facts
            .values
            .iter()
            .copied()
            .map(ready_integer)
            .collect();
        assert_eq!(values, [minimum, maximum, maximum, maximum, maximum, 1]);
    }
    let prepared = prepare(&parse(
        "const Q: i32 = -7 / 3; const R: i32 = -7 % 3; const Q2: i32 = 7 / -3; const R2: i32 = 7 % -3; const B: bool = !(Q == -2) || R == -1 && Q2 == -2 && R2 == 1;",
    ));
    assert!(
        prepared.diagnostics.is_empty(),
        "{:?}",
        prepared.diagnostics
    );
    assert_eq!(ready_integer(prepared.facts.values[0]), -2);
    assert_eq!(ready_integer(prepared.facts.values[1]), -1);
    assert_eq!(ready_integer(prepared.facts.values[2]), -2);
    assert_eq!(ready_integer(prepared.facts.values[3]), 1);
    assert_eq!(
        prepared.facts.values[4],
        ConstantValue::Ready(TypedScalar::Bool(true))
    );
}

#[test]
fn lazy_branches_short_circuit_and_fresh_let_frames_observe_only_selected_work() {
    let source = "const fn div(n: i32) -> i32 { return 1 / n; } const fn safe(ok: bool, n: i32) -> i32 { return if ok { let n = n + 6 in n } else { div(n) }; } const N: i32 = safe(true, 0) + safe(true, 1); const B: bool = (false && div(0) == 0) || (true || div(0) == 0);";
    let prepared = prepare(&parse(source));
    assert!(
        prepared.diagnostics.is_empty(),
        "{:?}",
        prepared.diagnostics
    );
    assert_eq!(ready_integer(prepared.facts.values[0]), 13);
    assert_eq!(
        prepared.facts.values[1],
        ConstantValue::Ready(TypedScalar::Bool(true))
    );
}

#[test]
fn overflow_zero_and_first_failure_use_the_original_operation_span() {
    for name in ["i8", "i16", "i32", "i64"] {
        let minimum = match name {
            "i8" => -128,
            "i16" => -32768,
            "i32" => -2147483648,
            _ => i128::from(i64::MIN),
        };
        for operation in [
            format!("MIN / -1{name}"),
            format!("MIN % -1{name}"),
            "-MIN".to_owned(),
            "MIN - 1".to_owned(),
        ] {
            let source = format!(
                "const MIN: {name} = {minimum}; const BAD: {name} = {operation}; const GOOD: i32 = 42;"
            );
            let prepared = prepare(&parse(&source));
            assert_eq!(
                prepared.diagnostics.len(),
                1,
                "{source}: {:?}",
                prepared.diagnostics
            );
            let error = &prepared.diagnostics[0];
            assert_eq!(error.message, "constant evaluation overflow");
            assert_eq!(&source[error.span.start..error.span.end], operation);
            assert_eq!(ready_integer(prepared.facts.values[2]), 42);
        }
    }
    for (ty, expression) in [
        ("u8", "0u8 - 1u8"),
        ("u8", "255u8 + 1u8"),
        ("u64", "18446744073709551615u64 * 18446744073709551615u64"),
    ] {
        let source = format!("const N: {ty} = {expression};");
        let prepared = prepare(&parse(&source));
        assert_eq!(
            prepared.diagnostics.len(),
            1,
            "{source}: {:?}",
            prepared.diagnostics
        );
        assert_eq!(
            prepared.diagnostics[0].message,
            "constant evaluation overflow"
        );
    }
    for expression in ["div(0) + overflow(127)", "pair(div(0), overflow(127))"] {
        let source = format!(
            "const fn div(n: i32) -> i32 {{ return 1 / n; }} const fn overflow(n: i8) -> i32 {{ return if n + 1 == 0 {{ 0 }} else {{ 1 }}; }} const fn pair(a: i32, b: i32) -> i32 {{ return a + b; }} const N: i32 = {expression};"
        );
        let prepared = prepare(&parse(&source));
        assert_eq!(
            prepared.diagnostics.len(),
            1,
            "{source}: {:?}",
            prepared.diagnostics
        );
        let error = &prepared.diagnostics[0];
        assert_eq!(error.message, "constant evaluation division by zero");
        assert_eq!(&source[error.span.start..error.span.end], "1 / n");
    }
}

#[test]
fn dependency_cycles_poison_dependents_but_keep_unrelated_values() {
    for source in [
        "const A: i32 = B; const B: i32 = A; const USE: i32 = A; const GOOD: i32 = 42;",
        "const A: i32 = f(); const fn f() -> i32 { return A; } const GOOD: i32 = 42;",
        "const fn a() -> i32 { return if true { 1 } else { b() }; } const fn b() -> i32 { return a(); } const GOOD: i32 = 42;",
        "const fn a() -> bool { return false && a(); } const GOOD: i32 = 42;",
    ] {
        let prepared = prepare(&parse(source));
        let cycles: Vec<_> = prepared
            .diagnostics
            .iter()
            .filter(|d| d.message.starts_with("cyclic constant dependency:"))
            .collect();
        let expected = if source.contains("false &&") { 1 } else { 2 };
        assert_eq!(
            cycles.len(),
            expected,
            "{source}: {:?}",
            prepared.diagnostics
        );
        assert!(cycles.windows(2).all(|w| w[0].message == w[1].message));
        assert_eq!(ready_integer(*prepared.facts.values.last().unwrap()), 42);
    }
    let source = "const USE: i32 = BAD + BAD; const BAD: i32 = 127i32 + 2147483647i32; const GOOD: i32 = 42;";
    let prepared = prepare(&parse(source));
    assert_eq!(prepared.diagnostics.len(), 1, "{:?}", prepared.diagnostics);
    assert!(matches!(
        prepared.facts.values[0],
        ConstantValue::Invalid(_)
    ));
    assert!(matches!(
        prepared.facts.values[1],
        ConstantValue::Invalid(_)
    ));
    assert_eq!(ready_integer(prepared.facts.values[2]), 42);
}

#[test]
fn diamond_constants_are_cached_once_and_root_compile_limits_have_exact_boundaries() {
    let (_, index, bodies) =
        checked("const A: i32 = B + C; const B: i32 = D; const C: i32 = D; const D: i32 = 7;");
    let mut evaluator = ConstEvaluator::new(&bodies, HashMap::new(), index.constants.len());
    let mut budget = Budget::default();
    assert!(
        evaluator
            .evaluate(ConstRoot::Constant(ConstId(0)), &mut budget)
            .is_ok()
    );
    for value in &evaluator.values {
        assert!(matches!(value, ConstantValue::Ready(_)));
    }
    let mut zero_budget = Budget {
        limits: Limits {
            root_steps: 0,
            compile_steps: 0,
            ..small_limits()
        },
        ..Budget::default()
    };
    assert_eq!(
        evaluator
            .evaluate(ConstRoot::Constant(ConstId(3)), &mut zero_budget)
            .unwrap(),
        match bodies[3].nodes[0].op {
            ConstOp::Literal(v) => v,
            _ => unreachable!(),
        }
    );

    let (_, _, bodies) = checked("const A: i32 = 7; const B: i32 = 9;");
    for allowed in [1, 2] {
        let mut evaluator = ConstEvaluator::new(&bodies, HashMap::new(), 2);
        let mut budget = Budget {
            limits: Limits {
                root_steps: allowed,
                ..small_limits()
            },
            ..Budget::default()
        };
        let result = evaluator.evaluate(ConstRoot::Constant(ConstId(0)), &mut budget);
        assert_eq!(result.is_ok(), allowed == 2, "{result:?}");
    }
    let mut evaluator = ConstEvaluator::new(&bodies, HashMap::new(), 2);
    let mut budget = Budget {
        limits: Limits {
            compile_steps: 3,
            ..small_limits()
        },
        ..Budget::default()
    };
    assert!(
        evaluator
            .evaluate(ConstRoot::Constant(ConstId(0)), &mut budget)
            .is_ok()
    );
    assert!(matches!(
        evaluator.evaluate(ConstRoot::Constant(ConstId(1)), &mut budget),
        Err(EvalFailure::Limit { kind: "step", .. })
    ));
    let mut errors = Vec::new();
    EvalFailure::Limit {
        span: Span::new(2, 3),
        kind: "step",
    }
    .report(Span::new(0, 1), &mut errors);
    assert_eq!(
        errors.iter().map(|d| d.span).collect::<Vec<_>>(),
        [Span::new(2, 3), Span::new(0, 1)]
    );
}

#[test]
fn frames_and_exponential_work_stop_without_recursive_host_calls() {
    let (_, _, bodies) = checked("const A: i32 = B; const B: i32 = C; const C: i32 = 7;");
    for allowed in [2, 3] {
        let mut evaluator = ConstEvaluator::new(&bodies, HashMap::new(), 3);
        let mut budget = Budget {
            limits: Limits {
                frames: allowed,
                ..small_limits()
            },
            ..Budget::default()
        };
        assert_eq!(
            evaluator
                .evaluate(ConstRoot::Constant(ConstId(0)), &mut budget)
                .is_ok(),
            allowed == 3
        );
    }
    let mut source = "const fn f0() -> i32 { return 0; }".to_owned();
    for i in 1..15 {
        source.push_str(&format!(
            "const fn f{i}() -> i32 {{ return f{}() + f{}(); }}",
            i - 1,
            i - 1
        ));
    }
    source.push_str("const N: i32 = f14(); const GOOD: i32 = 42;");
    let (_, index, bodies) = checked(&source);
    let mut evaluator = ConstEvaluator::new(&bodies, HashMap::new(), index.constants.len());
    let mut budget = Budget {
        limits: small_limits(),
        ..Budget::default()
    };
    assert!(matches!(
        evaluator.evaluate(ConstRoot::Constant(ConstId(0)), &mut budget),
        Err(EvalFailure::Limit { kind: "step", .. })
    ));
    assert!(
        evaluator
            .evaluate(ConstRoot::Constant(ConstId(1)), &mut budget)
            .is_ok()
    );
}

#[test]
fn declarations_and_array_roots_share_static_and_dynamic_compilation_budgets() {
    let program = parse("const A: i32 = 1; fn f() { let a: [i32; 1 + 2] = [1]; }");
    let mut errors = Vec::new();
    let index = ConstIndex::collect(
        &program,
        program.const_syntax.as_ref().unwrap(),
        &mut errors,
    );
    let mut budget = Budget {
        limits: Limits {
            nodes: 3,
            compile_steps: 3,
            ..small_limits()
        },
        ..Budget::default()
    };
    let bodies = check::check_declarations(
        &program,
        program.const_syntax.as_ref().unwrap(),
        &index,
        Default::default(),
        &mut budget,
        &mut errors,
    )
    .bodies;
    let expression = program
        .const_syntax
        .as_ref()
        .unwrap()
        .array_length_expressions
        .values()
        .next()
        .unwrap();
    let checker = check::ConstChecker::new(&program, &index);
    assert!(
        checker
            .check_array_length(
                ModuleId(0),
                &HashSet::new(),
                expression,
                &mut budget,
                &mut errors
            )
            .is_none()
    );
    assert!(
        errors
            .iter()
            .any(|d| d.message.contains("type-check node limit")),
        "{errors:?}"
    );
    errors.clear();
    let length = checker
        .check_array_length(
            ModuleId(0),
            &HashSet::new(),
            expression,
            &mut Budget::default(),
            &mut errors,
        )
        .unwrap();
    let mut evaluator = ConstEvaluator::new(&bodies, HashMap::new(), 1);
    assert!(
        evaluator
            .evaluate(ConstRoot::Constant(ConstId(0)), &mut budget)
            .is_ok()
    );
    assert!(matches!(
        evaluator.evaluate_array_length(&length, &mut budget),
        Err(EvalFailure::Limit { kind: "step", .. })
    ));
    let mut budget = Budget::default();
    assert!(matches!(
        evaluator.evaluate_array_length(&length, &mut budget),
        Ok(TypedScalar::Integer { value: 3, .. })
    ));
}

#[test]
fn long_constant_chains_use_bounded_frames_and_cycle_reports_keep_every_declaration() {
    use super::ir::{ConstIntegerType, ConstType, NodeId, TypedConstNode};
    use crate::types::IntWidth;
    let ty = ConstIntegerType {
        width: IntWidth::W32,
        signed: true,
    };
    let bodies: Vec<_> = (0..5_000)
        .map(|i| TypedConstBody {
            owner: ConstRoot::Constant(ConstId(i)),
            nodes: vec![TypedConstNode {
                span: Span::new(i, i + 1),
                ty: ConstType::Integer(ty),
                op: if i == 4_999 {
                    ConstOp::Literal(TypedScalar::integer(ty, 42).unwrap())
                } else {
                    ConstOp::Constant(ConstId(i + 1))
                },
            }],
            root: NodeId(0),
            slots: 0,
        })
        .collect();
    let mut evaluator = ConstEvaluator::new(&bodies, HashMap::new(), bodies.len());
    assert!(matches!(
        evaluator.evaluate(ConstRoot::Constant(ConstId(0)), &mut Budget::default()),
        Err(EvalFailure::Limit {
            kind: "frame",
            span: Span {
                start: 4095,
                end: 4096
            }
        })
    ));
    assert_eq!(
        evaluator
            .evaluate(ConstRoot::Constant(ConstId(4999)), &mut Budget::default())
            .unwrap(),
        TypedScalar::integer(ty, 42).unwrap()
    );

    let source: String = (0..70)
        .map(|i| format!("const N{i}: i32 = N{};", (i + 1) % 70))
        .collect();
    let prepared = prepare(&parse(&source));
    assert_eq!(prepared.diagnostics.len(), 70);
    assert!(
        prepared
            .diagnostics
            .iter()
            .all(|d| d.message == prepared.diagnostics[0].message && d.message.len() < 512)
    );
    assert!(
        prepared.diagnostics[0]
            .message
            .contains("more dependency edges")
    );
    assert!(
        prepared
            .facts
            .values
            .iter()
            .all(|v| matches!(v, ConstantValue::Invalid(_)))
    );
}

#[test]
fn static_node_budget_visits_roots_in_original_source_order() {
    let program = parse("const fn early() -> i32 { return 1; } const LATE: i32 = 2;");
    let mut errors = Vec::new();
    let index = ConstIndex::collect(
        &program,
        program.const_syntax.as_ref().unwrap(),
        &mut errors,
    );
    let mut budget = Budget {
        limits: Limits {
            nodes: 1,
            ..small_limits()
        },
        ..Budget::default()
    };
    let bodies = check::check_declarations(
        &program,
        program.const_syntax.as_ref().unwrap(),
        &index,
        Default::default(),
        &mut budget,
        &mut errors,
    )
    .bodies;
    assert_eq!(bodies.len(), 1);
    assert_eq!(
        bodies[0].owner,
        ConstRoot::Function(crate::types::FunctionId(0))
    );
    assert_eq!(errors.len(), 2);
    assert_eq!(
        &"const fn early() -> i32 { return 1; } const LATE: i32 = 2;"
            [errors[1].span.start..errors[1].span.end],
        "LATE"
    );
}

#[test]
fn all_integer_types_evaluate_bitwise_and_shifts_with_exact_width_and_twos_complement() {
    for (name, bits, signed, min_lit, max_lit, min_val, max_val) in [
        ("i8", 8u32, true, "-128i8", "127i8", -128i128, 127i128),
        ("i16", 16, true, "-32768i16", "32767i16", -32768, 32767),
        (
            "i32",
            32,
            true,
            "-2147483648i32",
            "2147483647i32",
            -2147483648,
            2147483647,
        ),
        (
            "i64",
            64,
            true,
            "-9223372036854775808i64",
            "9223372036854775807i64",
            i128::from(i64::MIN),
            i128::from(i64::MAX),
        ),
        ("u8", 8, false, "0u8", "255u8", 0, 255),
        ("u16", 16, false, "0u16", "65535u16", 0, 65535),
        ("u32", 32, false, "0u32", "4294967295u32", 0, 4294967295),
        (
            "u64",
            64,
            false,
            "0u64",
            "18446744073709551615u64",
            0,
            i128::from(u64::MAX),
        ),
    ] {
        let last = bits - 1;
        let expected_not_zero = if signed { -1 } else { max_val };
        let expected_not_min = max_val;
        let expected_shl_top = if signed { min_val } else { 1i128 << last };
        let expected_shl_drop = 0;
        let expected_shr_max = if signed { -1 } else { 1 };
        let expected_neg_five_shr = if signed { -3 } else { 0 };
        let extra = if signed {
            format!("const NEG_FIVE_SHR: {name} = -5{name} >> 1;")
        } else {
            format!("const NEG_FIVE_SHR: {name} = 0{name} >> 1;")
        };
        let source = format!(
            "const MIN_V: {name} = {min_lit};
             const MAX_V: {name} = {max_lit};
             const NOT_ZERO: {name} = ~0{name};
             const NOT_MIN: {name} = ~MIN_V;
             const BIT_AND: {name} = MAX_V & 15{name};
             const BIT_OR: {name} = 1{name} | (1{name} << 2);
             const BIT_XOR: {name} = MAX_V ^ MAX_V;
             const SHL_TOP: {name} = 1{name} << {last};
             const SHL_DROP: {name} = MIN_V << 1;
             const SHR_MAX: {name} = ({last_lhs}) >> {last};
             {extra}",
            last_lhs = if signed {
                format!("-1{name}")
            } else {
                "MAX_V".to_owned()
            }
        );
        let prepared = prepare(&parse(&source));
        assert!(
            prepared.diagnostics.is_empty(),
            "{name}: {:?}",
            prepared.diagnostics
        );
        assert_eq!(
            ready_integer(prepared.facts.values[2]),
            expected_not_zero,
            "{name} ~0"
        );
        assert_eq!(
            ready_integer(prepared.facts.values[3]),
            expected_not_min,
            "{name} ~min"
        );
        assert_eq!(ready_integer(prepared.facts.values[4]), 15, "{name} &");
        assert_eq!(ready_integer(prepared.facts.values[5]), 5, "{name} |");
        assert_eq!(ready_integer(prepared.facts.values[6]), 0, "{name} ^");
        assert_eq!(
            ready_integer(prepared.facts.values[7]),
            expected_shl_top,
            "{name} << last"
        );
        assert_eq!(
            ready_integer(prepared.facts.values[8]),
            expected_shl_drop,
            "{name} min << 1"
        );
        assert_eq!(
            ready_integer(prepared.facts.values[9]),
            expected_shr_max,
            "{name} >> last"
        );
        assert_eq!(
            ready_integer(prepared.facts.values[10]),
            expected_neg_five_shr,
            "{name} neg5"
        );
    }
}

#[test]
fn non_short_circuit_evaluation_dynamic_shift_bounds_and_post_bitwise_arithmetic() {
    // & や | は短絡せず右辺を評価し、左辺失敗時のみ右辺を飛ばす。
    for expr in [
        "ok_zero() & shift_bad(8)",
        "(~0i8) | shift_bad(8)",
        "ok_zero() ^ shift_bad(-1)",
        "ok_zero() << shift_bad(8)",
        "ok_zero() >> shift_bad(8)",
    ] {
        let source = format!(
            "const fn ok_zero() -> i8 {{ return 0i8; }}
             const fn shift_bad(n: i8) -> i8 {{ return 1i8 << n; }}
             const OUT: i8 = {expr};"
        );
        let prepared = prepare(&parse(&source));
        assert_eq!(
            prepared.diagnostics.len(),
            1,
            "{expr}: {:?}",
            prepared.diagnostics
        );
        assert_eq!(
            prepared.diagnostics[0].message,
            "constant evaluation shift count out of range"
        );
        assert_eq!(
            &source[prepared.diagnostics[0].span.start..prepared.diagnostics[0].span.end],
            "1i8 << n"
        );
    }

    let left_first = "const fn div_zero(d: i8) -> i8 { return 1i8 / d; } const fn shift_bad(n: i8) -> i8 { return 1i8 << n; } const OUT: i8 = shift_bad(8) & div_zero(0i8);";
    let prepared = prepare(&parse(left_first));
    assert_eq!(prepared.diagnostics.len(), 1, "{:?}", prepared.diagnostics);
    assert_eq!(
        prepared.diagnostics[0].message,
        "constant evaluation shift count out of range"
    );

    // 未選択分岐・短絡論理右側にある動的範囲外シフトは失敗しない。
    let skipped = prepare(&parse(
        "const SHIFT: i8 = 8i8;
         const SAFE_IF: i8 = if true { 7i8 } else { 1i8 << (4 + 4) };
         const SAFE_AND: bool = false && ((1i8 << ~(-9i8)) == 0i8);
         const SAFE_OR: bool = true || ((1i8 >> SHIFT) == 0i8);",
    ));
    assert!(skipped.diagnostics.is_empty(), "{:?}", skipped.diagnostics);
    assert_eq!(ready_integer(skipped.facts.values[1]), 7);

    // 複合式・定数識別子経由で到達する範囲外シフトは診断される。
    for bad_expr in ["1i8 << (4 + 4)", "1i8 << ~(-9i8)", "1u8 >> 8u8"] {
        if bad_expr == "1u8 >> 8u8" {
            // 8u8 is literal out-of-range static diagnostic; test const identifier for u8 instead.
            continue;
        }
        let source = format!("const BAD: i8 = {bad_expr};");
        let prepared = prepare(&parse(&source));
        assert_eq!(prepared.diagnostics.len(), 1, "{bad_expr}");
        assert_eq!(
            prepared.diagnostics[0].message,
            "constant evaluation shift count out of range"
        );
    }
    let dyn_u8 = prepare(&parse("const C: u8 = 8u8; const BAD: u8 = 1u8 >> C;"));
    assert_eq!(dyn_u8.diagnostics.len(), 1);
    assert_eq!(
        dyn_u8.diagnostics[0].message,
        "constant evaluation shift count out of range"
    );

    // ビット演算後の算術オーバーフロー・ゼロ除算
    for (source, expected) in [
        (
            "const BAD: i32 = -(~2147483647i32);",
            "constant evaluation overflow",
        ),
        ("const BAD: i8 = -(~127i8);", "constant evaluation overflow"),
        (
            "const BAD: i32 = 1 / (~(-1i32));",
            "constant evaluation division by zero",
        ),
    ] {
        let prepared = prepare(&parse(source));
        assert_eq!(prepared.diagnostics.len(), 1, "{source}");
        assert_eq!(prepared.diagnostics[0].message, expected, "{source}");
    }
}
