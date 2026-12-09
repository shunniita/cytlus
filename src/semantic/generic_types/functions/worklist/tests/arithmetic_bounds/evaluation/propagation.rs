use super::*;
use crate::types::PropagationAction;

fn assert_in_order(mut c: &str, parts: &[&str]) {
    for part in parts {
        c = c
            .split_once(part)
            .unwrap_or_else(|| panic!("missing {part} in {c}"))
            .1;
    }
}

#[test]
fn expanded_arithmetic_shares_captures_and_preserves_early_return_cleanup() {
    let source = "import std;
fn first_cleanup() {}
fn last_cleanup() {}
fn right<T>(value: T) -> T { return value; }
fn binary<T: Add>(left: std.Result<T, u8>, y: T) -> std.Result<T, u8> {
    defer first_cleanup();
    errdefer last_cleanup();
    return std.Result::<T, u8>::Ok(left? + right::<T>(y));
}
fn place<T: Add + Copy>(x: T, y: T, index: std.Result<i32, u8>) -> std.Result<T, u8> {
    let mut values: [T; 1] = [x];
    defer first_cleanup();
    errdefer last_cleanup();
    values[index?] += right::<T>(y);
    return std.Result::<T, u8>::Ok(values[0]);
}
fn value<T: Add + Copy>(x: T, i: i32, rhs: std.Result<T, u8>) -> std.Result<T, u8> {
    let mut values: [T; 1] = [x];
    defer first_cleanup();
    errdefer last_cleanup();
    values[i] += rhs?;
    return std.Result::<T, u8>::Ok(values[0]);
}
fn branch<T: Add + Copy>(flag: bool, x: T, y: T) -> T {
    let mut acc = x;
    acc += if flag { y } else { x };
    return acc;
}
fn main() -> i32 {
    binary::<i32>(std.Result::<i32, u8>::Err(1), 2);
    binary::<f64>(std.Result::<f64, u8>::Err(1), 2.0);
    place::<f64>(2.0, 3.0, std.Result::<i32, u8>::Err(1));
    value::<f64>(2.0, 0, std.Result::<f64, u8>::Err(1));
    value::<i32>(2, 0, std.Result::<i32, u8>::Err(1));
    branch::<f64>(true, 2.0, 3.0);
    return 0;
}";
    let mut modules = crate::modules::InMemoryModuleSource::new();
    modules.add_file("main.cyt", source);
    let (mut loaded, standard) =
        crate::modules::load_for_compilation("main.cyt", &modules).unwrap();
    let checked = standard.map(|standard| crate::checked_operations::attach(&mut loaded, standard));
    let validated = crate::validated::analyze_program(&loaded.program, checked, None).unwrap();
    let names = CNames::build(&validated);
    let output = CodeGenerator::new(&validated).generate();
    let cleanup = |c: &str| {
        let (_, test) = c.split_once("    if (").unwrap();
        let (error, _) = test.split_once("\n    }").unwrap();
        assert_in_order(error, &["last_cleanup();", "first_cleanup();", "return "]);
        assert!(!error.contains("cytlus_index_"), "{error}");
        assert!(!error.contains("cytlus_float_add_"), "{error}");
        assert!(!error.contains("cytlus_checked_add_"), "{error}");
        assert!(!error.contains("(*"), "{error}");
    };
    let binary_site = site(source, "left? + right::<T>(y)");
    for (call, role, helper) in [
        (
            "binary::<i32>(std.Result::<i32, u8>::Err(1), 2)",
            TempRole::Legacy,
            "cytlus_checked_add_i32",
        ),
        (
            "binary::<f64>(std.Result::<f64, u8>::Err(1), 2.0)",
            TempRole::OperandValue,
            "cytlus_float_add_f64",
        ),
    ] {
        let id = validated.call_function_at(site(source, call)).unwrap();
        let body = BodyId::Function(BodyOwner::Concrete(id));
        let plan = validated
            .propagation_evaluation_at(body, binary_site)
            .unwrap();
        let PropagationAction::Ordered { operands } = &plan.action else {
            panic!("expected ordered binary operands");
        };
        let [left, right] = operands.as_slice() else {
            panic!("expected two binary operands")
        };
        let save = left.storage.as_ref().unwrap();
        assert_eq!(save.key.role, role);
        assert!(right.storage.is_none());
        let temp = names.try_temp_in(id, save.key).unwrap();
        let right = validated
            .body_semantics(body)
            .unwrap()
            .call_function_at(right.expression)
            .unwrap();
        let c = c_body(&output, names.function_c_name(id));
        cleanup(c);
        let save = format!("{temp} = ");
        let operation = format!("{helper}({temp}, {}(y))", names.function_c_name(right));
        assert_in_order(c, &["    if (", "        return ", &save, &operation]);
        assert_eq!(c.matches(&save).count(), 1, "{c}");
        assert_eq!(c.matches(&operation).count(), 1, "{c}");
    }
    for (call, expression, propagates_in_place, old_role, helper) in [
        (
            "place::<f64>(2.0, 3.0, std.Result::<i32, u8>::Err(1))",
            "values[index?] += right::<T>(y)",
            true,
            TempRole::CompoundOldValue,
            "cytlus_float_add_f64",
        ),
        (
            "value::<f64>(2.0, 0, std.Result::<f64, u8>::Err(1))",
            "values[i] += rhs?",
            false,
            TempRole::CompoundOldValue,
            "cytlus_float_add_f64",
        ),
        (
            "value::<i32>(2, 0, std.Result::<i32, u8>::Err(1))",
            "values[i] += rhs?",
            false,
            TempRole::Legacy,
            "cytlus_checked_add_i32",
        ),
    ] {
        let id = validated.call_function_at(site(source, call)).unwrap();
        let body = BodyId::Function(BodyOwner::Concrete(id));
        let operation = site(source, expression);
        let plan = validated
            .propagation_evaluation_at(body, operation)
            .unwrap();
        let PropagationAction::Assignment {
            address,
            old_value: Some(old),
            ..
        } = &plan.action
        else {
            panic!("expected expanded compound assignment");
        };
        assert_eq!(address.key.role, TempRole::CompoundAddress);
        assert_eq!(old.key.role, old_role);
        let requests = validated.body_evaluation_temp_requests(body).unwrap();
        for request in [address, old] {
            assert_eq!(
                requests.iter().filter(|other| **other == request).count(),
                usize::from(request.key.role != TempRole::Legacy)
            );
        }
        let ptr = names.try_temp_in(id, address.key).unwrap();
        let old = names.try_temp_in(id, old.key).unwrap();
        let c = c_body(&output, names.function_c_name(id));
        cleanup(c);
        let check = names.index_signed().unwrap();
        let address = format!("{ptr} = &");
        let capture = format!("{old} = (*{ptr});");
        let store = format!("(*{ptr}) = {helper}({old}, ");
        if propagates_in_place {
            let model = validated.body_semantics(body).unwrap();
            let rhs = model
                .call_function_at(Span::new(
                    operation.end - "right::<T>(y)".len(),
                    operation.end,
                ))
                .unwrap();
            let rhs = format!("{}(y)", names.function_c_name(rhs));
            assert_in_order(
                c,
                &[
                    "    if (",
                    "        return ",
                    &address,
                    check,
                    &capture,
                    &store,
                    &rhs,
                ],
            );
            assert_eq!(c.matches(&rhs).count(), 1, "{c}");
        } else {
            assert_in_order(
                c,
                &[
                    &address,
                    check,
                    &capture,
                    "    if (",
                    "        return ",
                    &store,
                ],
            );
        }
        for once in [&address, &capture, &store, check] {
            assert_eq!(c.matches(once).count(), 1, "{once}: {c}");
        }
    }
    let id = validated
        .call_function_at(site(source, "branch::<f64>(true, 2.0, 3.0)"))
        .unwrap();
    let body = BodyId::Function(BodyOwner::Concrete(id));
    let operation = site(source, "acc += if flag { y } else { x }");
    let plan = validated
        .propagation_evaluation_at(body, operation)
        .unwrap();
    let PropagationAction::Assignment {
        address,
        old_value: Some(old),
        ..
    } = &plan.action
    else {
        panic!("expected expanded compound assignment");
    };
    let ptr = names.try_temp_in(id, address.key).unwrap();
    let old = names.try_temp_in(id, old.key).unwrap();
    let c = c_body(&output, names.function_c_name(id));
    let read = format!("{old} = (*{ptr});");
    assert_in_order(
        c,
        &[
            &format!("{ptr} = &acc;"),
            &read,
            "if (flag)",
            "} else {",
            &format!("(*{ptr}) = cytlus_float_add_f64({old}, "),
        ],
    );
    assert_eq!(c.matches(&read).count(), 1, "{c}");
}

#[test]
fn deferred_arithmetic_and_runtime_checks_use_existing_cleanup_and_trap_paths() {
    let source = "fn sink<T>(value: T) {}
fn calculate<T: Add + Copy>(x: T, y: T, i: i32) -> T {
    let mut values: [T; 1] = [x];
    defer { sink::<T>(x + y); }
    values[i] += y;
    return values[0];
}
fn main() -> i32 { return calculate::<i32>(2, 3, 0); }";
    let program = parse(source);
    let validated = validate(&program);
    let names = CNames::build(&validated);
    let id = validated
        .call_function_at(site(source, "calculate::<i32>(2, 3, 0)"))
        .unwrap();
    let model = validated
        .body_semantics(BodyId::Function(BodyOwner::Concrete(id)))
        .unwrap();
    let sink = model
        .call_function_at(site(source, "sink::<T>(x + y)"))
        .unwrap();
    let sink = format!("{}(", names.function_c_name(sink));
    let checked = "cytlus_checked_add_i32";
    let bounds = names.index_signed().unwrap();
    let trap = names.trap();
    for (profile, stop) in [
        (crate::TargetProfile::Hosted, "abort();"),
        (crate::TargetProfile::Freestanding, "cytlus_trap_handler();"),
    ] {
        let output = CodeGenerator::with_profile(&validated, profile).generate();
        let c = c_body(&output, names.function_c_name(id));
        assert_in_order(c, &[bounds, checked, &sink, checked, "return "]);
        assert_eq!(c.matches(&sink).count(), 1, "{c}");
        for helper in [checked, bounds] {
            let helper = c_body(&output, helper);
            assert!(helper.contains(&format!("{trap}();")), "{helper}");
            assert!(!helper.contains(&sink), "{helper}");
        }
        let entry = format!("static void {trap}(void) {{");
        let trap_body = output
            .lines()
            .find(|line| line.starts_with(&entry))
            .unwrap();
        assert!(trap_body.contains(stop), "{trap_body}");
    }
}
