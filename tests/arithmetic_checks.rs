//! 生成 C の形（コンマ形、評価回数、非対象の演算の素通し）と、
//! 検査の追加が既存の受理・診断を変えないことを固定する。
//!
//! Requirements: 1.3, 1.4, 2.3, 2.4, 5.1-5.5, 6.1, 6.2, 6.4, 6.5, 7.2, 7.4

use cytlus::{CompileFailure, CompileInput, compile};

fn compile_str(source: &str) -> Result<String, CompileFailure<'_>> {
    compile(CompileInput {
        source_name: "test.cyt",
        source,
    })
}

#[test]
fn every_planned_binary_operator_lowers_to_the_comma_form_with_a_single_use_temp() {
    // Requirement 5.1, 5.2, 5.4: 左を一時変数へ代入してからヘルパを呼ぶ形が、
    // 計画の付く7つの二項演算子すべてで同じであること。
    for (operator, op_name) in [
        ("+", "add"),
        ("-", "sub"),
        ("*", "mul"),
        ("/", "div"),
        ("%", "rem"),
        ("<<", "shl"),
        (">>", "shr"),
    ] {
        let source = format!(
            "#[export] fn f(left: i32, right: i32) -> i32 {{ return left {operator} right; }}"
        );
        let c_code = compile_str(&source).expect("a planned binary operator must still compile");

        let expected = format!(
            "return cytlus_temp0 = left, cytlus_checked_{op_name}_i32(cytlus_temp0, right);"
        );
        assert!(
            c_code.contains(&expected),
            "operator `{operator}` must lower to the comma form: {c_code}"
        );
        if matches!(operator, "<<" | ">>") {
            let return_statement = c_code
                .lines()
                .map(str::trim)
                .find(|line| line.starts_with("return cytlus_temp"))
                .expect("an accepted shift must use the checked call site");
            assert_ne!(
                return_statement,
                format!("return left {operator} right;"),
                "an accepted shift must not fall back to a raw C return statement"
            );
        }
    }
}

#[test]
fn shift_call_operands_are_lowered_left_to_right_exactly_once() {
    for (operator, op_name) in [("<<", "shl"), (">>", "shr")] {
        let source = format!(
            "fn left() -> i32 {{ return 1; }}\n\
             fn right() -> i32 {{ return 2; }}\n\
             #[export] fn f() -> i32 {{ return left() {operator} right(); }}"
        );
        let c_code = compile_str(&source).expect("shift call operands must compile");
        let return_statement = c_code
            .lines()
            .map(str::trim)
            .find(|line| line.starts_with("return cytlus_temp"))
            .expect("the shift call site must use a checked temporary");
        let expected = format!(
            "return cytlus_temp0 = left(), cytlus_checked_{op_name}_i32(cytlus_temp0, right());"
        );

        assert_eq!(return_statement, expected, "{c_code}");
        assert_eq!(
            return_statement.matches("left()").count(),
            1,
            "the left operand must appear exactly once: {return_statement}"
        );
        assert_eq!(
            return_statement.matches("right()").count(),
            1,
            "the right operand must appear exactly once: {return_statement}"
        );
        assert!(
            !return_statement.contains(&format!("left() {operator} right()")),
            "an accepted shift must not fall back to a raw C operator: {return_statement}"
        );
    }
}

#[test]
fn nested_shifts_lower_inside_out_with_a_distinct_temp_per_stage() {
    let c_code =
        compile_str("#[export] fn f(a: i32, b: i32, c: i32) -> i32 { return (a << b) >> c; }")
            .expect("nested shifts must compile");
    let return_statement = c_code
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("return cytlus_temp"))
        .expect("the nested shift call site must use checked temporaries");

    assert_eq!(
        return_statement,
        concat!(
            "return cytlus_temp0 = (cytlus_temp1 = a, ",
            "cytlus_checked_shl_i32(cytlus_temp1, b)), ",
            "cytlus_checked_shr_i32(cytlus_temp0, c);"
        ),
        "{c_code}"
    );
    assert!(
        !return_statement.contains(" << ") && !return_statement.contains(" >> "),
        "accepted nested shifts must not reach raw C lowering: {return_statement}"
    );
}

#[test]
fn a_u8_only_shift_emits_required_types_and_helper_before_the_caller() {
    let c_code = compile_str("#[export] fn f(left: u8, right: u8) -> u8 { return left << right; }")
        .expect("a u8-only shift must compile");
    let u64_typedef = c_code
        .find("typedef uint64_t u64;")
        .expect("the shift helper requires the unconditional u64 typedef");
    let shift_helper = c_code
        .find("static inline u8 cytlus_checked_shl_u8")
        .expect("the u8 shift helper must be emitted");
    let caller = c_code
        .find("u8 f(u8 left, u8 right)")
        .expect("the caller must be emitted");

    assert!(u64_typedef < shift_helper, "{c_code}");
    assert!(shift_helper < caller, "{c_code}");
    assert!(
        c_code.contains("return cytlus_temp0 = left, cytlus_checked_shl_u8(cytlus_temp0, right);"),
        "the u8 call site must use the checked comma form: {c_code}"
    );
}

#[test]
fn shift_free_input_does_not_emit_shift_helpers_or_names() {
    let c_code =
        compile_str("#[export] fn f(left: i32, right: i32) -> i32 { return left + right; }")
            .expect("existing checked arithmetic must still compile");

    assert!(
        c_code.contains("return cytlus_temp0 = left, cytlus_checked_add_i32(cytlus_temp0, right);"),
        "existing checked arithmetic lowering must remain unchanged: {c_code}"
    );
    assert!(!c_code.contains("shl"), "{c_code}");
    assert!(!c_code.contains("shr"), "{c_code}");
}

#[test]
fn a_nested_planned_operation_lowers_inside_out_with_its_own_temp() {
    // Requirement 5.5: 各段が同じ規則で落ちる。内側の結果は外側の一時変数への
    // 代入式そのものになるので、段ごとに別の一時変数が要る。
    let c_code =
        compile_str("#[export] fn f(a: i32, b: i32, c: i32) -> i32 { return (a + b) * c; }")
            .expect("a nested planned operation must compile");

    assert!(
        c_code.contains(concat!(
            "return cytlus_temp0 = (cytlus_temp1 = a, cytlus_checked_add_i32(cytlus_temp1, b)), ",
            "cytlus_checked_mul_i32(cytlus_temp0, c);"
        )),
        "{c_code}"
    );
}

#[test]
fn a_planned_unary_minus_is_a_bare_helper_call_with_no_temp() {
    // Requirement 5.4 の裏側: 単項はオペランドが1つなので、関数呼び出しの実引数評価が
    // 単一評価を保証する。一時変数を挟む必要がない。
    let c_code = compile_str("#[export] fn f(v: i32) -> i32 { return -v; }")
        .expect("a planned unary minus must compile");

    assert!(
        c_code.contains("return cytlus_checked_neg_i32(v);"),
        "{c_code}"
    );
    assert!(
        !c_code.contains("cytlus_temp"),
        "unary lowering must not consume a temp: {c_code}"
    );
}

#[test]
fn float_add_uses_a_helper_and_comparison_keeps_its_operator() {
    // 浮動小数加算は丸めhelper、比較はC演算子を使う。
    for (source, expected) in [
        (
            "fn f() -> f64 { let x: f64 = 1.0; let y: f64 = 2.0; return x + y; } fn main() -> i32 { let r: f64 = f(); return 0; }",
            "return cytlus_float_add_f64(x, y);",
        ),
        (
            "#[export] fn f(a: i32, b: i32) -> bool { return a > b; }",
            "return a > b;",
        ),
    ] {
        let c_code = compile_str(source).expect("unplanned operators must still compile");
        assert!(c_code.contains(expected), "{source}: {c_code}");
        assert!(
            !c_code.contains("cytlus_checked_"),
            "unplanned operators must not gain a checked helper: {c_code}"
        );
    }
}

#[test]
fn a_non_constant_right_operand_is_never_rejected_for_possibly_being_zero() {
    // Requirement 2.4: 非定数の右オペランドは、0 になり得ることを理由にコンパイル時に拒否しない。
    let c_code = compile_str("#[export] fn f(a: i32, b: i32) -> i32 { return a / b; }")
        .expect("a non-constant divisor must not be rejected at compile time");

    // ヘルパの定義自体は名前を含むため、呼び出し箇所の形まで固定する
    assert!(
        c_code.contains("return cytlus_temp0 = a, cytlus_checked_div_i32(cytlus_temp0, b);"),
        "the runtime check must still be planned at the call site: {c_code}"
    );
}

#[test]
fn a_constant_zero_divisor_produces_exactly_the_existing_diagnostic() {
    // Requirement 2.3: 定数式のゼロ除算・ゼロ剰余は、既存の型検査の診断1件だけを報告し、
    // 本仕様の診断を追加しない。
    for (source, what) in [
        ("fn f() -> i32 { return 1 / 0; }", "division"),
        ("fn f() -> i32 { return 1 % 0; }", "remainder"),
    ] {
        let failure = compile_str(source)
            .expect_err("a constant zero divisor must be rejected at compile time");

        assert_eq!(
            failure.diagnostics.len(),
            1,
            "{source}: {:?}",
            failure.diagnostics
        );
        assert_eq!(
            failure.diagnostics[0].message,
            format!("{what} by zero"),
            "{source}"
        );
    }
}

#[test]
fn an_overflowing_integer_constant_expression_is_not_rejected_at_compile_time() {
    // Requirement 6.2: `2147483647 + 1` は整数定数式として静的に判定できるが、
    // 桁あふれの検査はすべて実行時に置くため、これまで受理していた入力を拒否へ変えない。
    let c_code = compile_str("#[export] fn f() -> i32 { return 2147483647 + 1; }")
        .expect("an overflowing integer constant expression must not be rejected");

    // ヘルパの定義自体は名前を含むため、呼び出し箇所の形まで固定する
    assert!(
        c_code
            .contains("return cytlus_temp0 = 2147483647, cytlus_checked_add_i32(cytlus_temp0, 1);"),
        "the overflow check must be deferred to runtime at the call site: {c_code}"
    );
}

#[test]
fn abort_is_called_exactly_once_even_when_a_user_function_is_named_abort() {
    // 生の `abort(` を部分文字列として数えると、`fn abort() {}` が改名された
    // `cytlus_abort(void)` の宣言・定義を余分に数えてしまう。停止の入口は
    // `cytlus_trap` の本体1か所であることを、単語境界のある形で確かめる。
    let source = "fn abort() { }\n#[export] fn f() -> i32 { abort(); return 2147483647 + 1; }\n";
    let c_code =
        compile_str(source).expect("shadowing the runtime name must not change acceptance");

    assert_eq!(
        c_code.matches("{ abort(); }").count(),
        1,
        "abort() must be called from exactly one place, the trap entry: {c_code}"
    );
}
