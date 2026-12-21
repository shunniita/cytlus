use cytlus::{CompileFailure, CompileInput, compile};

fn compile_str(source: &str) -> Result<String, CompileFailure<'_>> {
    compile(CompileInput {
        source_name: "test.cyt",
        source,
    })
}

#[test]
fn compiles_a_function_to_c() {
    let c_code = compile_str("fn main() -> i32 { return 2 + 3; }").expect("should compile");

    assert!(c_code.contains("int main(void) {"));
    assert!(c_code.contains("return cytlus_temp0 = 2, cytlus_checked_add_i32(cytlus_temp0, 3);"));
}

#[test]
fn reports_diagnostics_instead_of_generating_code() {
    let failure = compile_str("fn main() -> i32 { let = 5; }").expect_err("should fail");

    assert!(!failure.diagnostics.is_empty());
}

#[test]
fn array_signature_reports_only_the_return_value_type_mismatch() {
    let failure = compile_str("fn transform(values: [i32; 3]) -> [i32; 2] { return values; }")
        .expect_err("the return value type mismatch must not reach codegen");

    assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
    assert_eq!(
        failure.diagnostics[0].message,
        "expected `[i32; 2]`, found `[i32; 3]`"
    );
}

#[test]
fn mutable_parameter_is_rejected_before_codegen() {
    let failure = compile_str("fn f(mut a: i32) -> i32 { return a; }")
        .expect_err("mutable parameters are unsupported");

    assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
    assert_eq!(
        failure.diagnostics[0].message,
        "mutable parameter is unsupported"
    );
}

#[test]
fn a_global_and_a_body_diagnostic_are_both_reported_in_source_order() {
    let literal = "18446744073709551615";
    let source =
        format!("fn transform(mut values: i32) -> i32 {{ let wide = {literal}; return 0; }}");

    let failure = compile_str(&source).expect_err("both independent mistakes must be reported");

    assert_eq!(failure.diagnostics.len(), 2, "{failure:?}");
    assert!(failure.diagnostics[0].message.contains("mutable parameter"));
    assert!(
        failure.diagnostics[1]
            .message
            .contains("does not fit in `i32`")
    );
    assert!(
        failure.diagnostics[0].span.start < failure.diagnostics[1].span.start,
        "diagnostics must be in source order: {:?}",
        failure.diagnostics
    );
}

#[test]
fn nested_array_fields_and_locals_generate_recursive_wrappers() {
    let source = "struct Matrix { cells: [[i32; 3]; 2] }
        fn main() -> i32 {
            let nested: [[i32; 3]; 2] = [[1, 2, 3], [4, 5, 6]];
            return 0;
        }";

    let c_code = compile_str(source).expect("representable nested arrays should compile");

    assert!(
        c_code.contains(
            "typedef struct cytlus_array_i32_3 {\n    i32 cytlus_items[3];\n} cytlus_array_i32_3;"
        ),
        "{c_code}"
    );
    assert!(
        c_code.contains(
            "typedef struct cytlus_array_i32_2x3 {\n    cytlus_array_i32_3 cytlus_items[2];\n} cytlus_array_i32_2x3;"
        ),
        "{c_code}"
    );
    assert!(c_code.contains("cytlus_array_i32_2x3 cells;"), "{c_code}");
    assert!(
        c_code.contains(
            "const cytlus_array_i32_2x3 nested = { { { { 1, 2, 3 } }, { { 4, 5, 6 } } } };"
        ),
        "{c_code}"
    );
}

#[test]
fn failure_source_name_matches_the_input_source_name_and_is_the_only_name_used_for_rendering() {
    // Requirement 1.4 / 2.5: source_name は CompileInput から CompileFailure へそのまま
    // 引き継がれ、呼び出し側が別名を挿入する余地がないこと。render() の出力は
    // failure.source_name だけから決まる。
    let failure = compile_str("fn main() -> i32 { let = 5; }").expect_err("should fail");

    assert_eq!(failure.source_name, "test.cyt");

    let rendered = cytlus::diagnostic::render(
        &failure.diagnostics[0],
        "fn main() -> i32 { let = 5; }",
        failure.source_name,
    );
    assert!(rendered.contains("test.cyt:"));
}

#[test]
fn a_source_without_declarations_is_valid() {
    // 宣言0個は誤りではない。型定義のみのCを出力する
    let c_code = compile_str("").expect("empty source should compile");

    assert!(c_code.contains("typedef int32_t i32;"));
    assert!(!c_code.contains("// Function Prototypes"));
}

#[test]
fn a_comment_only_source_is_valid() {
    let c_code = compile_str("// nothing here\n").expect("comment-only source should compile");

    assert!(c_code.contains("typedef int32_t i32;"));
}

#[test]
fn representative_radix_literals_generate_their_decimal_values() {
    let source = "fn main() -> i32 {
        let binary: i32 = 0b101010;
        let octal: i32 = 0o755;
        let hexadecimal: i32 = 0xABCD;
        return binary;
    }";
    let c_code = compile_str(source).expect("valid radix literals should compile");

    assert!(c_code.contains("i32 binary = 42;"), "{c_code}");
    assert!(c_code.contains("i32 octal = 493;"), "{c_code}");
    assert!(c_code.contains("i32 hexadecimal = 43981;"), "{c_code}");
}

#[test]
fn existing_decimal_integer_and_finite_float_values_are_preserved() {
    let source = "fn main() -> i32 {
        let integer: i32 = 42;
        let fraction: f64 = 1.25;
        return integer;
    }";
    let c_code = compile_str(source).expect("existing finite decimal literals should compile");

    assert!(c_code.contains("i32 integer = 42;"), "{c_code}");
    assert!(
        c_code.contains("f64 fraction = 0x14000000000000p-52;"),
        "{c_code}"
    );
}

#[test]
fn explicit_u64_lower_boundary_is_preserved_in_generated_c() {
    let source = "#[export] fn wide() -> u64 { let minimum: u64 = 0; return minimum; }";
    let c_code = compile_str(source).expect("zero is inside the explicit u64 range");

    assert!(c_code.contains("u64 minimum = 0;"), "{c_code}");
}

#[test]
fn unary_minus_on_an_unsigned_integer_literal_is_rejected_before_codegen() {
    for source in [
        "fn value() -> u64 { return --1; }",
        "fn value() -> u64 { return -0u64; }",
    ] {
        let failure = compile_str(source).expect_err("unsigned unary minus must not reach codegen");

        assert_eq!(failure.diagnostics.len(), 1, "{source}: {failure:?}");
        assert_eq!(
            failure.diagnostics[0].message, "unary `-` does not accept `u64`",
            "{source}"
        );
    }
}

#[test]
fn legacy_i64_max_value_is_preserved_in_generated_c() {
    let source =
        "#[export] fn wide() -> i64 { let maximum: i64 = 9223372036854775807; return maximum; }";
    let c_code = compile_str(source).expect("i64::MAX is an existing valid integer literal");

    assert!(
        c_code.contains("i64 maximum = 9223372036854775807;"),
        "{c_code}"
    );
}

#[test]
fn hex_e_digits_compile_to_decimal_485_without_diagnostics() {
    let source = "fn main() -> i32 {
        let lower: i32 = 0x1e5;
        let upper: i32 = 0x1E5;
        return lower;
    }";
    let c_code = compile_str(source).expect("valid hexadecimal e/E digits should compile");

    assert!(c_code.contains("i32 lower = 485;"), "{c_code}");
    assert!(c_code.contains("i32 upper = 485;"), "{c_code}");
}

#[test]
fn explicit_u64_max_generates_portable_full_width_c() {
    let source =
        "#[export] fn wide() -> u64 { let maximum: u64 = 18446744073709551615; return maximum; }";
    let c_code = compile_str(source).expect("an explicit u64 initializer should accept u64::MAX");

    assert!(
        c_code.contains("u64 maximum = UINT64_C(18446744073709551615);"),
        "{c_code}"
    );
}

#[test]
fn parenthesized_explicit_u64_max_generates_portable_full_width_c() {
    let source = "#[export] fn wide() -> u64 { let maximum: u64 = ((18446744073709551615)); return maximum; }";
    let c_code = compile_str(source)
        .expect("transparent parentheses must preserve the direct u64 initializer context");

    assert!(
        c_code.contains("u64 maximum = UINT64_C(18446744073709551615);"),
        "{c_code}"
    );
}

#[test]
fn legacy_i64_max_remains_valid_in_wide_integer_context_shapes() {
    let cases = [
        (
            "signed initializer",
            "#[export] fn wide() -> i64 { let value: i64 = 9223372036854775807; return value; }",
        ),
        (
            "return expression",
            "#[export] fn wide() -> i64 { return 9223372036854775807; }",
        ),
        (
            "infix operand",
            "#[export] fn wide() -> i64 { return 9223372036854775807 + 0; }",
        ),
        (
            "call argument",
            "fn identity(value: i64) -> i64 { return value; } #[export] fn wide() -> i64 { return identity(9223372036854775807); }",
        ),
        (
            "array element",
            "#[export] fn wide() -> i64 { let values: [i64; 1] = [9223372036854775807]; return values[0]; }",
        ),
        (
            "struct field",
            "struct Holder { value: i64 } #[export] fn wide() -> i64 { let holder: Holder = Holder { value: 9223372036854775807 }; return holder.value; }",
        ),
    ];

    for (context, source) in cases {
        let c_code = compile_str(source)
            .unwrap_or_else(|failure| panic!("{context}: unexpected diagnostics: {:?}", failure));
        assert!(
            c_code.contains("9223372036854775807"),
            "{context}: {c_code}"
        );
    }
}

#[test]
fn an_unannotated_declaration_of_a_wide_value_asks_for_a_type_annotation() {
    // 型注釈の無い宣言は初期値の型になる。整数リテラルの既定型は i32 なので、
    // i64::MAX は収まらない。値が入る最小型を勝手に選ぶことはしない
    let source = "fn main() -> i32 { let value = 9223372036854775807; return 0; }";

    let failure = compile_str(source).expect_err("the default type cannot hold the value");

    assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
    assert_eq!(
        failure.diagnostics[0].message,
        "`9223372036854775807` does not fit in `i32` and needs a type annotation"
    );
}

#[test]
fn an_identifier_condition_with_an_empty_body_is_not_a_struct_literal() {
    let c = compile_str(
        "fn main() -> i32 { let flag = true; let mut n = 0; if flag {} while flag {} while flag { n = 1; return n; } if flag {} else { n = 2; } return n; }",
    )
    .expect("an empty body after an identifier condition must parse");
    assert!(c.contains("if (flag)"), "{c}");
}

#[test]
fn empty_struct_literals_still_parse_inside_parentheses_and_arguments_of_a_condition() {
    let c = compile_str(
        "struct E {} fn take(e: E) -> bool { return true; } fn main() -> i32 { let mut n = 0; if take(E {}) { n = 1; } if (take(E {})) { n = n + 1; } let e = E {}; return n; }",
    )
    .expect("enclosed empty struct literals must still parse");
    assert!(c.contains("take("), "{c}");
}
