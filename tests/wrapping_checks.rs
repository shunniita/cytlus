use cytlus::diagnostic::Span;
use cytlus::{CompileInput, compile};

fn emit(source: &str) -> String {
    compile(CompileInput {
        source_name: "wrapping.cyt",
        source,
    })
    .unwrap_or_else(|e| panic!("{source}: {:?}", e.diagnostics))
}

#[test]
fn diagnostic_contracts_prevent_c_generation() {
    for (expr, message, fragment) in [
        (
            "wrapping_add(true, 1)",
            "`wrapping_add` does not accept `bool`",
            "true",
        ),
        (
            "wrapping_add(1i32, 2u8)",
            "expected `i32`, found `u8`",
            "2u8",
        ),
        (
            "wrapping_add(1)",
            "`wrapping_add` takes 2 argument(s) but 1 were supplied",
            "wrapping_add",
        ),
        (
            "wrapping_neg(1u8)",
            "`wrapping_neg` does not accept `u8`",
            "1u8",
        ),
        ("wrapping_div(1, 0)", "division by zero", "0"),
        ("wrapping_rem(1, 0)", "remainder by zero", "0"),
        (
            "wrapping_shl(1, 2)",
            "undefined function `wrapping_shl`",
            "wrapping_shl",
        ),
        (
            "checked_pow(1, 2)",
            "undefined function `checked_pow`",
            "checked_pow",
        ),
        (
            "saturating_mul(1, 2)",
            "undefined function `saturating_mul`",
            "saturating_mul",
        ),
        (
            "wrapping_add",
            "undefined variable `wrapping_add`",
            "wrapping_add",
        ),
    ] {
        let source = format!("fn f() -> i32 {{ return {expr}; }}");
        let failure = compile(CompileInput {
            source_name: "wrapping.cyt",
            source: &source,
        })
        .expect_err("diagnostics must prevent output");
        assert_eq!(
            failure.diagnostics.len(),
            1,
            "{source}: {:?}",
            failure.diagnostics
        );
        assert_eq!(failure.diagnostics[0].message, message, "{source}");
        let start = source.find(fragment).unwrap();
        assert_eq!(
            failure.diagnostics[0].span,
            Span::new(start, start + fragment.len()),
            "{source}"
        );
    }
}

#[test]
fn only_used_helpers_are_emitted_once_and_trap_is_conditional() {
    for ty in ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64"] {
        for op in ["add", "sub", "mul", "neg", "div", "rem"] {
            if op == "neg" && ty.starts_with('u') {
                continue;
            }
            let args = if op == "neg" { "a" } else { "a, b" };
            let source = format!(
                "#[export] fn f(a: {ty}, b: {ty}) -> {ty} {{ let x = wrapping_{op}({args}); return wrapping_{op}({args}); }}"
            );
            let c = emit(&source);
            let signature = format!("static inline {ty} cytlus_wrapping_{op}_{ty}(");
            assert_eq!(c.matches(&signature).count(), 1, "{c}");
            assert_eq!(
                c.lines()
                    .filter(|l| l.starts_with("static inline") && l.contains("cytlus_wrapping_"))
                    .count(),
                1,
                "{c}"
            );
            assert_eq!(
                c.contains("cytlus_trap"),
                matches!(op, "div" | "rem"),
                "{c}"
            );
        }
    }
}

#[test]
fn helper_names_do_not_collide_with_user_declarations() {
    let c = emit(
        "fn cytlus_wrapping_add_i32() -> i32 { return 4; } #[export] fn f(a: i32) -> i32 { return wrapping_add(a, cytlus_wrapping_add_i32()); }",
    );
    assert!(c.contains("i32 cytlus_wrapping_add_i32(void)"), "{c}");
    assert!(
        !c.contains("static inline i32 cytlus_wrapping_add_i32("),
        "{c}"
    );
    assert!(c.contains("cytlus_wrapping_add_i32_"), "{c}");
    let signature = c
        .lines()
        .find(|line| line.starts_with("static inline i32 cytlus_wrapping_add_i32_"))
        .unwrap();
    let helper_name = signature
        .strip_prefix("static inline i32 ")
        .unwrap()
        .split('(')
        .next()
        .unwrap();
    let body = c.split("i32 f(i32 a)").last().unwrap();
    assert!(body.contains(&format!("{helper_name}(")), "{body}");
    assert!(body.contains("cytlus_wrapping_add_i32()"), "{body}");
}

#[test]
fn wrapping_calls_are_not_folded_and_keep_existing_checks() {
    for (ty, expr, helper) in [
        ("i32", "1 / wrapping_sub(1, 1)", "cytlus_checked_div_i32("),
        ("i32", "1 % wrapping_sub(1, 1)", "cytlus_checked_rem_i32("),
        (
            "i8",
            "1i8 << wrapping_add(4i8, 4i8)",
            "cytlus_checked_shl_i8(",
        ),
        (
            "i8",
            "(wrapping_add(127i16, 1i16)) as i8",
            "cytlus_cast_i16_to_i8(",
        ),
    ] {
        let c = emit(&format!("#[export] fn f() -> {ty} {{ return {expr}; }}"));
        let body = c.split(&format!("{ty} f(void)")).last().unwrap();
        assert!(body.contains(helper), "{body}");
        assert!(body.contains("cytlus_wrapping_"), "{body}");
        assert!(c.contains("cytlus_trap"), "{c}");
    }
}

#[test]
fn side_effect_arguments_are_sequenced_once_in_nested_calls() {
    let c = emit(
        "fn l() -> i32 { return 1; } fn m() -> i32 { return 2; } fn r() -> i32 { return 3; } #[export] fn f() -> i32 { return wrapping_div(wrapping_add(l(), m()), r()); }",
    );
    let body = c.split("i32 f(void)").last().unwrap();
    assert!(body.contains("return cytlus_temp0 = (cytlus_temp1 = l(), cytlus_wrapping_add_i32(cytlus_temp1, m())), cytlus_wrapping_div_i32(cytlus_temp0, r());"), "{body}");
    for call in ["l()", "m()", "r()"] {
        assert_eq!(body.matches(call).count(), 1, "{body}");
    }
    assert!(
        body.find("l()").unwrap() < body.find("m()").unwrap(),
        "{body}"
    );
    assert!(
        body.find("m()").unwrap() < body.find("r()").unwrap(),
        "{body}"
    );
    assert!(body.contains(" = l(),"), "{body}");
    assert!(body.contains("cytlus_wrapping_add_i32("), "{body}");
    assert!(body.contains("cytlus_wrapping_div_i32("), "{body}");
    assert!(!body.contains("cytlus_trap"), "{body}");
    let helper = c
        .split("static inline i32 cytlus_wrapping_div_i32(")
        .nth(1)
        .unwrap()
        .split("i32 l(void)")
        .next()
        .unwrap();
    assert!(
        helper.contains("== 0") && helper.contains("cytlus_trap"),
        "{helper}"
    );
}
