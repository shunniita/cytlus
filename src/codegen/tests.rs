use super::*;
use crate::cnames::{BitwiseHelperNames, WrappingHelperNames};
use crate::diagnostic::Span;
use crate::lexer::Lexer;
use crate::parser::Parser;
use crate::types::{
    ArithmeticPlan, BitwiseOp, BitwisePlan, CastPlan, CheckedOp, IntWidth, WrappingOp, WrappingPlan,
};
use crate::validated::validate_program;

#[path = "../../tests/test_support/c_float_audit.rs"]
mod c_float_audit;

fn generate_ok(source: &str) -> String {
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    assert!(
        parser.diagnostics.is_empty(),
        "fixture must parse without diagnostics: {:?}",
        parser.diagnostics
    );
    let validated = validate_program(&program).expect("fixture must validate");
    CodeGenerator::new(&validated).generate()
}

#[test]
fn float_use_matches_widths_in_generated_programs() {
    for (source, expected) in [
        ("fn main() -> i32 { return 0; }", (false, false)),
        (
            "extern \"C\" fn f(x: f32) -> f32; fn main() -> i32 { let r: f32 = f(1.0); return 0; }",
            (true, false),
        ),
        (
            "extern \"C\" fn f(x: f64) -> f64; fn main() -> i32 { let r: f64 = f(1.0); return 0; }",
            (false, true),
        ),
        (
            "extern \"C\" fn f(x: f32) -> f64; fn main() -> i32 { let r: f64 = f(1.0); return 0; }",
            (true, true),
        ),
        (
            "fn main() -> i32 { if 1.0f32 == 1.0f32 {} return 0; }",
            (true, false),
        ),
        (
            "fn main() -> i32 { if 1.0f64 == 1.0f64 {} return 0; }",
            (false, true),
        ),
        (
            "fn main() -> i32 { if 1.0f32 + 2.0f32 == 3.0f32 {} if 1.0f64 * 2.0f64 == 2.0f64 {} return 0; }",
            (true, true),
        ),
    ] {
        let program = parse_ok(source);
        let validated = validate_program(&program).expect("fixture must validate");
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let mut generator = CodeGenerator::with_profile(&validated, profile);
            generator.generate();
            let used = generator.float_use.get();
            assert_eq!((used.f32, used.f64), expected, "{source}, {profile:?}");
        }
    }
}

#[test]
fn float_use_records_only_the_primitive_type_spelled() {
    let program = parse_ok("struct Boxed { value: f32 } fn f() {}");
    let validated = validate_program(&program).expect("fixture must validate");
    let generator = CodeGenerator::new(&validated);
    let boxed = &validated.type_definitions()[0];
    let TypeDefinition::Struct(id) = boxed else {
        panic!("fixture defines a struct");
    };
    assert_eq!(generator.c_type(&ResolvedType::Struct(*id)), "Boxed");
    let used = generator.float_use.get();
    assert_eq!((used.f32, used.f64), (false, false));
    for (width, expected) in [
        (FloatWidth::F32, (true, false)),
        (FloatWidth::F64, (false, true)),
    ] {
        let ty = ResolvedType::Float(width);
        generator.float_use.set(FloatUse::default());
        assert_eq!(
            generator.c_type(&ty),
            c_base_type(&ty, &validated, &generator.names)
        );
        let used = generator.float_use.get();
        assert_eq!((used.f32, used.f64), expected);
        generator.float_use.set(FloatUse::default());
        assert_eq!(
            generator.c_decl(&ty, "value"),
            c_declarator(&ty, "value", &validated, &generator.names)
        );
        let used = generator.float_use.get();
        assert_eq!((used.f32, used.f64), expected);
        for temp in [
            CTempType::Value(ty.clone()),
            CTempType::ReadOnlyPlacePointer(ty.clone()),
            CTempType::PlacePointer(ty.clone()),
        ] {
            generator.float_use.set(FloatUse::default());
            assert_eq!(
                generator.c_temp_decl(&temp, "value"),
                c_temp_declarator(&temp, "value", &validated, &generator.names)
            );
            let used = generator.float_use.get();
            assert_eq!((used.f32, used.f64), expected);
        }
    }
}

#[test]
fn float_use_records_literals_and_helper_plan_widths() {
    let program = parse_ok("fn f() {}");
    let validated = validate_program(&program).expect("fixture must validate");
    let generator = CodeGenerator::new(&validated);
    for (value, width, expected) in [
        (
            crate::types::FloatEmission::F32(0),
            FloatWidth::F32,
            (true, false),
        ),
        (
            crate::types::FloatEmission::F64(0),
            FloatWidth::F64,
            (false, true),
        ),
    ] {
        generator.float_use.set(FloatUse::default());
        assert_eq!(generator.emit_float(value), emit_float(value));
        let used = generator.float_use.get();
        assert_eq!((used.f32, used.f64), expected);
        for op in [FloatOp::Add, FloatOp::Sub, FloatOp::Mul, FloatOp::Div] {
            generator.float_use.set(FloatUse::default());
            let plan = crate::types::FloatPlan { op, width };
            assert_eq!(
                generator.float_helper(&plan, "helper", Some("trap")),
                floats::float_helper(&plan, "helper", Some("trap"))
            );
            let used = generator.float_use.get();
            assert_eq!((used.f32, used.f64), expected);
        }
    }
}

#[test]
fn float_use_records_only_allocated_expression_spill_declarations() {
    let program = parse_ok("fn f() {}");
    let validated = validate_program(&program).expect("fixture must validate");
    for (kinds, expected) in [
        (vec![ExpressionSpill::Bool], (false, false)),
        (vec![ExpressionSpill::F32], (true, false)),
        (vec![ExpressionSpill::F64], (false, true)),
        (
            vec![ExpressionSpill::F32, ExpressionSpill::F64],
            (true, true),
        ),
    ] {
        let mut generator = CodeGenerator::new(&validated);
        for kind in &kinds {
            generator.next_expression_spill(*kind);
        }
        generator.emit_function_body(&program.functions[0].body);
        let used = generator.float_use.get();
        assert_eq!((used.f32, used.f64), expected);
        let output = format!(
            "{}{}",
            generator.float_format_checks(),
            generator.output.join("\n")
        );
        c_float_audit::assert_width_checks(&output, "isolated spill declarations");
        for kind in kinds {
            let name = generator.names.expression_spill_name(kind);
            assert!(
                generator
                    .output
                    .iter()
                    .any(|line| line == &format!("    {} {name}[1];", kind.c_type()))
            );
        }
    }
}

#[test]
fn empty_structs_have_storage_and_a_c99_initializer() {
    let c = generate_ok(concat!(
        "struct Empty {} ",
        "fn make() -> Empty { return Empty {}; } ",
        "fn main() -> i32 { let value = make(); return 0; }",
    ));
    assert!(
        c.contains("typedef struct Empty {\n    unsigned char cytlus_empty;\n} Empty;"),
        "{c}"
    );
    assert!(c.contains("return (Empty){ 0 };"), "{c}");
}

#[test]
fn empty_struct_storage_avoids_source_names_and_is_not_a_source_field() {
    let c = generate_ok(concat!(
        "struct Empty {} struct Named { cytlus_empty: i32 } ",
        "fn main() -> i32 { let value = Empty {}; return 0; }",
    ));
    assert!(c.contains("unsigned char cytlus_empty_0;"), "{c}");
    assert!(c.contains("i32 cytlus_empty;"), "{c}");
    let failure = crate::compile(crate::CompileInput {
        source_name: "empty.cyt",
        source: "struct Empty {} fn main() -> i32 { let e = Empty {}; return e.cytlus_empty; }",
    })
    .expect_err("the C storage member must not change the Cytlus field set");
    assert!(
        failure
            .diagnostics
            .iter()
            .any(|d| d.message.contains("has no field")),
        "{:?}",
        failure.diagnostics
    );
}

#[test]
fn temp_declarations_distinguish_values_from_place_pointers() {
    let source = concat!(
        "struct Point { x: i32 } ",
        "struct Rows { row: [i32; 2] } ",
        "fn main() -> i32 { return 0; }",
    );
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    let validated = validate_program(&program).expect("fixture must validate");
    let names = CNames::build(&validated);

    assert_eq!(
        c_temp_declarator(
            &CTempType::Value(ResolvedType::Int {
                width: IntWidth::W32,
                signed: true,
            }),
            "cytlus_temp0",
            &validated,
            &names,
        ),
        "i32 cytlus_temp0"
    );
    assert_eq!(
        c_temp_declarator(
            &CTempType::PlacePointer(ResolvedType::Struct(StructId(0))),
            "cytlus_temp1",
            &validated,
            &names,
        ),
        "Point *cytlus_temp1"
    );
    assert_eq!(
        c_temp_declarator(
            &CTempType::PlacePointer(ResolvedType::Array {
                element: Box::new(ResolvedType::Int {
                    width: IntWidth::W32,
                    signed: true,
                }),
                length: 2,
            }),
            "cytlus_temp2",
            &validated,
            &names,
        ),
        "cytlus_array_i32_2 *cytlus_temp2"
    );
}

#[test]
fn parentheses_top_comparison_condition_has_one_syntax_pair() {
    let output = generate_ok("fn main() -> i32 { if 1 < 2 { return 0; } return 1; }");
    assert!(output.contains("if (1 < 2) {"), "{output}");
}

#[test]
fn parentheses_lowered_comma_uses_the_destination_grammar() {
    let output = generate_ok(concat!(
        "struct Box { value: i32 }",
        "fn id(x: i32) -> i32 { return x; }",
        "#[export] fn f(a: i32, b: i32) -> i32 {",
        "let xs: [i32; 1] = [a / b];",
        "let box: Box = Box { value: a / b };",
        "let mut x: i32 = id(a / b); x = a / b;",
        "return xs[a - a] / box.value; }",
    ));
    for expected in [
        "{ (cytlus_temp0 = a, cytlus_checked_div_i32(cytlus_temp0, b)) }",
        ".value = (cytlus_temp1 = a, cytlus_checked_div_i32(cytlus_temp1, b))",
        "id((cytlus_temp2 = a, cytlus_checked_div_i32(cytlus_temp2, b)))",
        "x = (cytlus_temp3 = a, cytlus_checked_div_i32(cytlus_temp3, b));",
        "xs.cytlus_items[cytlus_index_i64((cytlus_temp5 = a, cytlus_checked_sub_i32(cytlus_temp5, a)), 1u)]",
        "return cytlus_temp4 = xs.cytlus_items[",
    ] {
        assert!(output.contains(expected), "missing {expected}: {output}");
    }
}

#[test]
fn parentheses_prefix_and_warning_rules_follow_actual_c_forms() {
    let output = generate_ok(concat!(
        "fn f(a: f32, b: f32, flag: bool) -> bool {",
        "if a == b { return true; } else if a != b { return false; }",
        "while a < b { return false; }",
        "return - -a < b || (flag && !(a >= b)) || ((a <= b) == flag); }",
        "fn main() -> i32 { if f(1.0, 2.0, true) { return 1; } return 0; }",
    ));
    for expected in [
        "if (a == b)",
        "else if (a != b)",
        "while (1) {\n        if (!(a < b)) {",
        "- -a < b || (flag && !(a >= b)) || (a <= b) == flag",
    ] {
        assert!(output.contains(expected), "{output}");
    }
    assert!(!output.contains("--a"), "{output}");
    assert!(!output.contains("if ((a == b))"), "{output}");
}

#[test]
fn parentheses_contexts_group_assignment_and_postfix_bases() {
    let expression = |form| CExpr {
        text: "child".into(),
        form,
    };
    assert_eq!(
        in_context(expression(CExprForm::Assign), CExprContext::Condition),
        "(child)"
    );
    assert_eq!(
        in_context(expression(CExprForm::Comma), CExprContext::Value),
        "child"
    );
    assert_eq!(
        in_context(expression(CExprForm::Comma), CExprContext::AssignmentValue),
        "(child)"
    );
    for form in [
        CExprForm::Prefix,
        CExprForm::Binary(CBinaryOp::Add),
        CExprForm::Assign,
        CExprForm::Comma,
    ] {
        assert_eq!(
            in_context(
                expression(form),
                CExprContext::Operand {
                    parent: CExprForm::Postfix,
                    side: OperandSide::Left
                }
            ),
            "(child)"
        );
    }
    assert_eq!(
        in_context(
            expression(CExprForm::Postfix),
            CExprContext::Operand {
                parent: CExprForm::Postfix,
                side: OperandSide::Left
            }
        ),
        "child"
    );
}

#[test]
fn parentheses_preserve_existing_array_initializer_acceptance() {
    let output = generate_ok(concat!(
        "struct Arrays { values: [[i32; 1]; 1] }",
        "#[export] fn f() { let arrays: Arrays = Arrays { values: [[3]] }; }",
    ));
    assert!(output.contains(".values = { { { { 3 } } } }"), "{output}");
}

#[test]
fn float_literals_preserve_resolved_bits_in_every_expression_position() {
    let source = concat!(
        "struct Boxed { value: f32 }\n",
        "fn identity(x: f32) -> f32 { return x; }\n",
        "fn literal() -> f32 { return 2.6; }\n",
        "fn use_it() -> bool { let mut a: f32 = 2.6; a = 2.6;",
        "let b: Boxed = Boxed { value: 2.6 };",
        "let mut arr: [f32; 1] = [2.6]; arr[0] = 2.6;",
        "return identity(2.6) == arr[0] && -a > -2.6; }\n",
        "fn main() -> i32 { let l: f32 = literal(); if use_it() { return 1; } return 0; }",
    );
    let output = generate_ok(source);
    assert_eq!(output, generate_ok(source));
    assert_eq!(output.matches("0xa66666p-22f").count(), 8, "{output}");
    assert!(output.contains("-0xa66666p-22f"), "{output}");
    assert!(!output.contains("2.6"), "{output}");
}

#[test]
fn float_literals_use_direct_rounding_and_typed_zero() {
    let output = generate_ok(concat!(
        "fn witness() -> f32 { return 1.000000059604644775390625000001f32; }",
        "fn negzero() -> f32 { return -0.0f32; }",
        "fn zero() -> f64 { return 0.0f64; }",
        "fn main() -> i32 { let a: f32 = witness(); let b: f32 = negzero(); let c: f64 = zero(); return 0; }",
    ));
    assert!(output.contains("return 0x800001p-23f;"), "{output}");
    assert!(output.contains("return -0x0p+0f;"), "{output}");
    assert!(output.contains("return 0x0p+0;"), "{output}");
}

#[test]
fn float_hex_emission_covers_normal_subnormal_and_zero_at_both_widths() {
    use crate::types::FloatEmission::{F32, F64};
    for (bits, expected) in [
        (F32(0), "0x0p+0f"),
        (F32(1), "0x1p-149f"),
        (F32(0x007fffff), "0x7fffffp-149f"),
        (F32(0x00800000), "0x800000p-149f"),
        (F32(0x3f800000), "0x800000p-23f"),
        (F32(0x7f7fffff), "0xffffffp+104f"),
        (F64(0), "0x0p+0"),
        (F64(1), "0x1p-1074"),
        (F64(0x000fffffffffffff), "0xfffffffffffffp-1074"),
        (F64(0x0010000000000000), "0x10000000000000p-1074"),
        (F64(0x3ff0000000000000), "0x10000000000000p-52"),
        (F64(0x7fefffffffffffff), "0x1fffffffffffffp+971"),
    ] {
        assert_eq!(emit_float(bits), expected);
    }
}

#[test]
fn direct_and_parenthesized_wide_u64_literals_emit_portable_constants() {
    let literal = "18446744073709551615";
    for source in [
        format!("fn main() -> u64 {{ let value: u64 = {literal}; return value; }}"),
        format!("fn main() -> u64 {{ let value: u64 = (({literal})); return value; }}"),
    ] {
        assert!(
            generate_ok(&source).contains(&format!("u64 value = UINT64_C({literal});")),
            "source: {source}"
        );
    }
}

#[test]
fn legacy_literals_emit_the_same_decimal_value_as_before() {
    let source = "fn main() -> i64 { let value: i64 = 9223372036854775807; return value; }";

    assert!(
        generate_ok(source).contains("i64 value = 9223372036854775807;"),
        "legacy integer must remain an unsuffixed decimal constant"
    );
}

#[test]
fn signed_i64_minimum_emits_a_portable_c_constant() {
    let source = "fn main() -> i64 { let value: i64 = -9223372036854775808; return value; }";
    let generated = generate_ok(source);

    assert!(generated.contains("i64 value = INT64_MIN;"), "{generated}");
    assert!(!generated.contains("9223372036854775808"), "{generated}");
}

#[test]
fn nested_signed_i64_minimum_emits_one_portable_c_constant() {
    let source = "fn main() -> i64 { let value: i64 = -(-(-9223372036854775808)); return value; }";
    let generated = generate_ok(source);

    assert!(generated.contains("i64 value = INT64_MIN;"), "{generated}");
    assert!(!generated.contains("-INT64_MIN"), "{generated}");
}

#[test]
fn omitted_return_type_generates_void_in_prototype_and_definition() {
    let output = generate_ok("#[export] fn no_return_type() {}");
    let signature = "void no_return_type(void)";

    assert_eq!(
        output.matches(signature).count(),
        2,
        "the omitted return type must map to void in both the prototype and definition:\n{output}"
    );
}

#[test]
fn a_file_scope_function_and_its_calls_share_one_remapped_name() {
    let source = concat!(
        "fn abs(value: i32) -> i32 { return value; }\n",
        "fn call_abs() -> i32 { return abs(1) + abs(2); }\n",
        "fn local_abs() -> i32 { let abs: i32 = 7; return abs; }\n",
        "fn main() -> i32 { return call_abs() + local_abs(); }\n",
    );

    let output = generate_ok(source);

    assert_eq!(output.matches("cytlus_abs").count(), 4, "{output}");
    assert!(output.contains("i32 abs = 7;"), "{output}");
    assert!(output.contains("cytlus_abs(1)"), "{output}");
}

#[test]
fn c99_incompatible_source_names_are_encoded_without_colliding() {
    let source = concat!(
        "struct 𠀀 { ͅ: i32 }\n",
        "fn Ϳ(𝒜: 𠀀) -> i32 { return 𝒜.ͅ; }\n",
        "fn main() -> i32 {\n",
        "    let cytlus__u1D49C_ = 40;\n",
        "    let 𝒜 = 2;\n",
        "    let 値 = 𠀀 { ͅ: cytlus__u1D49C_ + 𝒜 };\n",
        "    return Ϳ(値);\n",
        "}\n",
    );

    let output = generate_ok(source);
    assert!(!output.contains(['𠀀', 'ͅ', 'Ϳ', '𝒜']), "{output}");
    assert!(output.contains("i32 cytlus__u1D49C_ = 40;"), "{output}");
    assert!(output.contains("i32 cytlus__u1D49C__0 = 2;"), "{output}");
    assert!(output.is_ascii(), "{output}");
}

#[test]
fn generated_names_preserve_distinct_unicode_spellings_in_ascii() {
    let output = generate_ok(concat!(
        "fn main() -> i32 {\n",
        "    let \u{0995}\u{09cb} = 39;\n",
        "    let \u{0995}\u{09c7}\u{09be} = 2;\n",
        "    let \u{0e33} = 1;\n",
        "    return \u{0995}\u{09cb} + \u{0995}\u{09c7}\u{09be} + \u{0e33};\n",
        "}\n",
    ));
    assert!(output.is_ascii(), "{output}");
    assert!(output.contains("cytlus__u995__u9CB_ = 39;"), "{output}");
    assert!(
        output.contains("cytlus__u995__u9C7__u9BE_ = 2;"),
        "{output}"
    );
    assert!(output.contains("cytlus__uE33_ = 1;"), "{output}");
}

#[test]
fn every_struct_related_identifier_uses_its_position_mapping() {
    let source = concat!(
        "struct __Point { __x: i32 }\n",
        "fn __read(__point: __Point) -> i32 {\n",
        "    let __local: __Point = __Point { __x: 1 };\n",
        "    return __point.__x + __local.__x;\n",
        "}\n",
        "fn main() -> i32 { return __read(__Point { __x: 2 }); }\n",
    );

    let output = generate_ok(source);

    assert!(output.contains("typedef struct cytlus___Point"), "{output}");
    assert!(output.contains("i32 cytlus___x;"), "{output}");
    assert!(
        output.contains("i32 cytlus___read(cytlus___Point cytlus___point)"),
        "{output}"
    );
    assert!(
        output.contains("cytlus___Point cytlus___local = (cytlus___Point){ .cytlus___x = 1 }"),
        "{output}"
    );
    // `+` に検査計画が付くため、コンマ形のヘルパ呼び出しへ落ちる。この assert が見ているのは
    // その形の中で両方のメンバアクセスが位置ごとの改名を受けていることであり、
    // 検査自体の形は他のテストが見る。
    assert!(
            output.contains(
            "cytlus_temp0 = cytlus___point.cytlus___x, cytlus_checked_add_i32(cytlus_temp0, cytlus___local.cytlus___x)"
            ),
            "{output}"
        );
    assert!(
        output.contains("cytlus___read((cytlus___Point){ .cytlus___x = 2 })"),
        "{output}"
    );
}

// --- 5.2 C宣言子 ---

fn parse_ok(source: &str) -> crate::ast::Program {
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    program
}

fn span_of(source: &str, needle: &str) -> Span {
    let start = source.find(needle).expect("needle must occur");
    Span::new(start, start + needle.len())
}

#[test]
fn nested_array_dimensions_run_from_the_outside_in() {
    let source = "fn main() -> i32 { let m: [[i32; 3]; 2] = [[1, 2, 3], [4, 5, 6]]; return 0; }";
    let program = parse_ok(source);
    let validated = validate_program(&program).expect("fixture must validate");
    let names = CNames::build(&validated);
    let name_start = source.find("m:").expect("the local name must occur");
    let ty = validated.resolved_type_at(Span::new(name_start, name_start + 1));

    assert_eq!(
        c_declarator(ty, "m", &validated, &names),
        "cytlus_array_i32_2x3 m"
    );
}

#[test]
fn arrays_use_value_wrappers_for_definitions_declarations_initializers_and_indexes() {
    let output = generate_ok(concat!(
        "struct Point { value: i32 }\n",
        "struct Holder { points: [Point; 2], grid: [[i32; 3]; 2] }\n",
        "fn main() -> i32 {\n",
        "    let points: [Point; 2] = [Point { value: 1 }, Point { value: 2 }];\n",
        "    let copied: [Point; 2] = points;\n",
        "    let holder: Holder = Holder { points: copied, grid: [[1, 2, 3], [4, 5, 6]] };\n",
        "    let row: [i32; 3] = holder.grid[1];\n",
        "    return row[2] + points[0].value;\n",
        "}\n",
    ));

    for expected in [
        "typedef struct cytlus_array_Point_2 {\n    Point cytlus_items[2];\n} cytlus_array_Point_2;",
        "typedef struct cytlus_array_i32_3 {\n    i32 cytlus_items[3];\n} cytlus_array_i32_3;",
        "typedef struct cytlus_array_i32_2x3 {\n    cytlus_array_i32_3 cytlus_items[2];\n} cytlus_array_i32_2x3;",
        "cytlus_array_Point_2 points;",
        "cytlus_array_i32_2x3 grid;",
        "const cytlus_array_Point_2 points = { { (Point){ .value = 1 }, (Point){ .value = 2 } } };",
        "const cytlus_array_Point_2 copied = points;",
        ".points = copied",
        ".grid = { { { { 1, 2, 3 } }, { { 4, 5, 6 } } } }",
        "const cytlus_array_i32_3 row = holder.grid.cytlus_items[1];",
        "row.cytlus_items[2]",
        "points.cytlus_items[0].value",
    ] {
        assert!(output.contains(expected), "missing {expected}:\n{output}");
    }
}

#[test]
fn call_result_accesses_use_local_value_slots_in_every_expression_context() {
    let output = generate_ok(concat!(
        "struct Result { values: [i32; 2], index: i32 }\n",
        "struct Holder { value: i32 }\n",
        "struct Pair { left: i32, right: i32 }\n",
        "fn make(value: i32) -> Result {\n",
        "    return Result { values: [value, value], index: value };\n",
        "}\n",
        "fn take(value: i32) -> i32 { return value; }\n",
        "#[export] fn use(flag: bool) -> i32 {\n",
        "    let values: [i32; 2] = make(1).values;\n",
        "    let nested: i32 = make(make(2).index).index;\n",
        "    let indexed: i32 = make(3).values[make(0).index];\n",
        "    let argument: i32 = take(make(7).index);\n",
        "    let holder: Holder = Holder { value: make(8).index };\n",
        "    let pair: Pair = Pair { left: make(9).index, right: make(10).index };\n",
        "    if flag && make(4).index > 0 { return nested; }\n",
        "    while flag && make(5).index > 0 { return indexed; }\n",
        "    return make(6).index;\n",
        "}\n",
    ));

    for expected in [
        "Result cytlus_temp0;",
        "Result cytlus_temp1;",
        "const cytlus_array_i32_2 values = (cytlus_temp0 = make(1), cytlus_temp0.values);",
        "const i32 nested = (cytlus_temp0 = make((cytlus_temp1 = make(2), cytlus_temp1.index)), cytlus_temp0.index);",
        "const i32 indexed = (cytlus_temp0 = make(3), cytlus_temp0.values.cytlus_items[cytlus_index_i64((cytlus_temp1 = make(0), cytlus_temp1.index), 2u)]);",
        "take((cytlus_temp0 = make(7), cytlus_temp0.index))",
        ".value = (cytlus_temp0 = make(8), cytlus_temp0.index)",
        "cytlus_temp2.left = (cytlus_temp0 = make(9), cytlus_temp0.index), cytlus_temp2.right = (cytlus_temp1 = make(10), cytlus_temp1.index), cytlus_temp2",
        "if (flag && (cytlus_temp0 = make(4), cytlus_temp0.index) > 0)",
        "while (1) {\n        if (!(flag && (cytlus_temp0 = make(5), cytlus_temp0.index) > 0)) {",
        "return cytlus_temp0 = make(6), cytlus_temp0.index;",
    ] {
        assert!(output.contains(expected), "missing {expected}:\n{output}");
    }

    assert_eq!(output.matches("Result cytlus_temp").count(), 2, "{output}");
    for value in 0..=10 {
        let call = format!("make({value})");
        assert_eq!(
            output.matches(&call).count(),
            1,
            "call-result source must be evaluated exactly once: {call}\n{output}"
        );
        let direct = format!("make({value}).");
        assert!(
            !output.contains(&direct),
            "direct call-result access remained: {direct}\n{output}"
        );
    }
    assert!(!output.contains("cytlus_temp0 = cytlus_temp0"), "{output}");
    assert!(!output.contains("cytlus_temp1 = cytlus_temp1"), "{output}");
}

#[test]
fn call_result_slot_is_local_to_each_recursive_function_activation() {
    let output = generate_ok(concat!(
        "struct Result { value: i32 }\n",
        "fn recurse(value: i32) -> Result {\n",
        "    if value == 0 { return Result { value: 0 }; }\n",
        "    return Result { value: recurse(value - 1).value };\n",
        "}\n",
        "fn main() -> i32 { return recurse(2).value; }\n",
    ));

    assert!(
        output.contains("Result cytlus_temp1;\n\n    if (value == 0)"),
        "the recursive function must own its call-result slot:\n{output}"
    );
    assert!(
        output.contains(
            ".value = (cytlus_temp1 = recurse((cytlus_temp0 = value, cytlus_checked_sub_i32(cytlus_temp0, 1))), cytlus_temp1.value)"
        ),
        "{output}"
    );
    assert!(
        output.contains(
            "Result cytlus_temp2;\n\n    return cytlus_temp2 = recurse(2), cytlus_temp2.value;"
        ),
        "the caller must use a different function-local slot:\n{output}"
    );
}

#[test]
fn array_assignment_builds_literals_before_the_final_write() {
    let output = generate_ok(concat!(
        "struct Point { value: i32 }\n",
        "#[export] fn assign() -> i32 {\n",
        "    let mut xs: [i32; 2] = [1, 2];\n",
        "    let ys: [i32; 2] = [3, 4];\n",
        "    xs = ys;\n",
        "    xs = [xs[1], xs[0]];\n",
        "    let mut grid: [[i32; 2]; 2] = [[1, 2], [3, 4]];\n",
        "    grid[0] = grid[0];\n",
        "    grid = [[5, 6], [7, 8]];\n",
        "    let mut points: [Point; 2] = [Point { value: 0 }, Point { value: 0 }];\n",
        "    points = [Point { value: 9 }, Point { value: 10 }];\n",
        "    return xs[0] + grid[1][1] + points[0].value;\n",
        "}\n",
    ));

    assert!(output.contains("xs = ys;"), "{output}");
    assert!(
        output.contains("grid.cytlus_items[0] = grid.cytlus_items[0];"),
        "{output}"
    );

    let swap_first = output
        .find(".cytlus_items[0] = xs.cytlus_items[1]")
        .expect("the first swap element must be saved");
    let swap_second = output
        .find(".cytlus_items[1] = xs.cytlus_items[0]")
        .expect("the second swap element must be saved");
    let swap_write = output[swap_second..]
        .find("xs = cytlus_temp")
        .map(|offset| swap_second + offset)
        .expect("the saved array must be written after both reads");
    assert!(
        swap_first < swap_second && swap_second < swap_write,
        "{output}"
    );

    for expected in [
        ".cytlus_items[0].cytlus_items[0] = 5",
        ".cytlus_items[0].cytlus_items[1] = 6",
        ".cytlus_items[1].cytlus_items[0] = 7",
        ".cytlus_items[1].cytlus_items[1] = 8",
        ".cytlus_items[0] = (Point){ .value = 9 }",
        ".cytlus_items[1] = (Point){ .value = 10 }",
    ] {
        assert!(output.contains(expected), "missing {expected}:\n{output}");
    }
    assert!(
        !output.contains("xs = (cytlus_array_i32_2)"),
        "array-literal assignment must not use a compound literal:\n{output}"
    );
}

#[test]
fn array_assignment_composes_dynamic_anchors_and_call_results_once() {
    let source = concat!(
        "struct Index { i: i32 }\n",
        "struct Matrix { grid: [[i32; 2]; 2] }\n",
        "fn pick() -> Index { return Index { i: 0 }; }\n",
        "fn other() -> Index { return Index { i: 1 }; }\n",
        "fn make() -> Matrix { return Matrix { grid: [[1, 2], [3, 4]] }; }\n",
        "#[export] fn assign() -> i32 {\n",
        "    let mut m: [[i32; 2]; 2] = [[0, 0], [0, 0]];\n",
        "    m[pick().i] = make().grid[other().i];\n",
        "    return m[0][0];\n",
        "}\n",
    );
    let output = generate_ok(source);

    for call in ["pick()", "make()", "other()"] {
        assert_eq!(
            output.matches(call).count(),
            1,
            "each call expression must be evaluated exactly once for {call}:\n{output}"
        );
        assert!(
            !output.contains(&format!("{call}.")),
            "call-result member access must go through a value slot: {call}\n{output}"
        );
    }

    let statement = output
        .lines()
        .find(|line| line.contains(" = &m.cytlus_items["))
        .expect("the dynamic destination must be anchored");
    let anchor = statement
        .find(" = &m.cytlus_items[")
        .expect("anchor assignment must be present");
    let rhs = statement
        .find(" = make()")
        .expect("the right-hand call result must be evaluated");
    let write = statement
        .rfind(", (*cytlus_temp")
        .expect("the final write must use the anchored place");
    assert!(anchor < write && write < rhs, "{statement}");
    assert_eq!(statement.matches("pick()").count(), 1, "{statement}");
    assert_eq!(statement.matches("make()").count(), 1, "{statement}");
    assert_eq!(statement.matches("other()").count(), 1, "{statement}");
}

#[test]
fn array_assignment_confirms_nested_anchors_from_the_root_outward() {
    let output = generate_ok(concat!(
        "fn first() -> i32 { return 0; }\n",
        "fn second() -> i32 { return 1; }\n",
        "#[export] fn assign() -> i32 {\n",
        "    let mut cube: [[[i32; 2]; 2]; 2] = [[[1, 2], [3, 4]], [[5, 6], [7, 8]]];\n",
        "    let row: [i32; 2] = [9, 10];\n",
        "    cube[first()][second()] = row;\n",
        "    return cube[0][1][0];\n",
        "}\n",
    ));

    let statement = output
        .lines()
        .find(|line| line.contains(" = &cube.cytlus_items[cytlus_index_i64(first(), 2u)]"))
        .expect("the nested destination must emit both anchors");
    let first = statement
        .find(" = &cube.cytlus_items[cytlus_index_i64(first(), 2u)]")
        .expect("the root-side anchor must be first");
    let first_temp = statement.trim().split(" =").next().unwrap();
    let after_first = statement
        .split_once("], ")
        .map(|(_, rest)| rest)
        .expect("the second anchor must follow the first");
    let second_temp = after_first.split(" =").next().unwrap();
    let second = statement
        .find(&format!(
            "{second_temp} = &(*{first_temp}).cytlus_items[cytlus_index_i64(second(), 2u)]"
        ))
        .unwrap_or_else(|| {
            panic!("the next anchor must use the already confirmed place: {statement}")
        });
    let write = statement
        .rfind(&format!(", (*{second_temp}) = row"))
        .expect("the final write must use the last confirmed place");
    assert!(first < second && second < write, "{statement}");
    assert_eq!(statement.matches("first()").count(), 1, "{statement}");
    assert_eq!(statement.matches("second()").count(), 1, "{statement}");
}

#[test]
fn array_assignment_orders_anchor_literal_assembly_and_write_as_three_stages() {
    let output = generate_ok(concat!(
        "fn choose() -> i32 { return 1; }\n",
        "#[export] fn assign() -> i32 {\n",
        "    let mut grid: [[i32; 2]; 2] = [[1, 2], [3, 4]];\n",
        "    grid[choose()] = [grid[0][1], grid[0][0]];\n",
        "    return grid[1][0];\n",
        "}\n",
    ));

    let statement = output
        .lines()
        .find(|line| line.contains(" = &grid.cytlus_items[cytlus_index_i64(choose(), 2u)]"))
        .expect("the three-stage assignment must be emitted");
    let anchor_temp = statement.trim().split(" =").next().unwrap();
    let literal_start = statement
        .find(".cytlus_items[0] = grid.cytlus_items[0].cytlus_items[1]")
        .expect("the first literal leaf must be assembled");
    let literal_temp = statement[..literal_start]
        .rsplit([',', ' '])
        .find(|part| part.starts_with("cytlus_temp"))
        .expect("the literal assembly must use a value slot");
    let literal_end = statement
        .find(".cytlus_items[1] = grid.cytlus_items[0].cytlus_items[0]")
        .expect("the second literal leaf must be assembled");
    let write = statement
        .rfind(&format!(", (*{anchor_temp}) = {literal_temp}"))
        .expect("the final write must copy the fully assembled value");
    let anchor = statement
        .find(" = &grid.cytlus_items[cytlus_index_i64(choose(), 2u)]")
        .expect("the anchor stage must be present");

    assert!(
        anchor < literal_start && literal_start < literal_end && literal_end < write,
        "{statement}"
    );
    assert_eq!(statement.matches("choose()").count(), 1, "{statement}");
}

#[test]
fn every_scalar_keeps_the_spelling_the_prelude_typedefs() {
    let program = parse_ok("fn main() -> i32 { return 0; }");
    let validated = validate_program(&program).expect("fixture must validate");
    let names = CNames::build(&validated);

    for (ty, expected) in [
        (ResolvedType::Bool, "bool flag"),
        (ResolvedType::Float(FloatWidth::F32), "f32 flag"),
        (ResolvedType::Float(FloatWidth::F64), "f64 flag"),
        (
            ResolvedType::Int {
                width: IntWidth::W8,
                signed: true,
            },
            "i8 flag",
        ),
        (
            ResolvedType::Int {
                width: IntWidth::W64,
                signed: false,
            },
            "u64 flag",
        ),
    ] {
        assert_eq!(c_declarator(&ty, "flag", &validated, &names), expected);
    }
}

/// 生成 C の prelude が正本と 1 行ずつ一致することを、変換を含まないプログラムで見ます。
///
/// 拒否する名前の集合はプログラムの内容によらず同一でなければならないため、
/// include はここでも 4 件そろっている必要があります。
#[test]
fn the_prelude_matches_the_single_source_of_truth() {
    let output = generate_ok("fn main() -> i32 { return 0; }\n");

    let includes: Vec<&str> = output
        .lines()
        .filter(|line| line.starts_with("#include"))
        .collect();
    let expected_includes: Vec<&str> = creserved::HEADERS
        .iter()
        .map(|header| header.spelling)
        .collect();
    assert_eq!(includes, expected_includes, "{output}");

    let typedefs: Vec<&str> = output
        .lines()
        .filter(|line| line.starts_with("typedef "))
        .collect();
    let expected_typedefs: Vec<String> = creserved::TYPEDEFS
        .iter()
        .map(|typedef| format!("typedef {} {};", typedef.source, typedef.alias))
        .collect();
    assert_eq!(typedefs, expected_typedefs, "{output}");
}

#[test]
fn unit_call_sequence_discards_the_seed_and_finishes_only_the_outer_call() {
    let program = parse_ok("fn run() { seed(); } fn seed() {}");
    let validated = validate_program(&program).unwrap();
    let mut generator = CodeGenerator::new(&validated);
    let (id, _) = validated.defined_functions().next().unwrap();
    generator.current_body = Some(crate::types::BodyId::Function(
        crate::types::BodyOwner::Concrete(id),
    ));
    let Statement::Expression { expression, .. } = &program.functions[0].body.statements[0] else {
        unreachable!()
    };
    let mut stages = Vec::new();
    for _ in 0..65 {
        stages.push(
            generator
                .call_stage("step", &ResolvedType::Unit, stages.last())
                .unwrap(),
        );
    }
    assert!(
        generator
            .render_call_sequence(expression, &stages[..64], &[])
            .is_none()
    );
    let raw = generator
        .render_call_sequence(expression, &stages, &[])
        .unwrap();
    let call = "step(((unsigned char)0))";
    let group = format!("({})", vec![call; 32].join(", "));
    let expected = format!(
        "((void)((seed(), ((unsigned char)0))){}), {group}, ({call}, {call})",
        format!(", {call}").repeat(31)
    );
    assert_eq!(raw.form, CExprForm::Comma);
    assert_eq!(
        generator
            .finish_call(expression, Demand::Discard, raw.clone())
            .text,
        expected
    );
    assert_eq!(
        generator.finish_call(expression, Demand::Value, raw).text,
        format!("{expected}, ((unsigned char)0)")
    );
    assert_eq!(
        generator.expression_spills.get(),
        [0; ExpressionSpill::ALL.len()]
    );
}

#[test]
fn mixed_call_sequence_spills_only_scalars_and_resets_the_kind_at_unit() {
    let program = parse_ok("fn run() { seed(); } fn seed() -> i32 { return 1; }");
    let validated = validate_program(&program).unwrap();
    let generator = CodeGenerator::new(&validated);
    let Statement::Expression { expression, .. } = &program.functions[0].body.statements[0] else {
        unreachable!()
    };
    let signed = i(IntWidth::W32, true);
    let byte = i(IntWidth::W8, false);
    let mut stages = vec![generator.call_stage("end", &signed, None).unwrap()];
    assert!(generator.call_stage("bad", &byte, stages.last()).is_none());
    for _ in 0..16 {
        for (name, ty) in [
            ("produce_i", &ResolvedType::Unit),
            ("consume_u", &byte),
            ("produce_u", &ResolvedType::Unit),
            ("consume_i", &signed),
        ] {
            stages.push(generator.call_stage(name, ty, stages.last()).unwrap());
        }
    }
    let replacement = CExpr {
        text: "saved".into(),
        form: CExprForm::Atom,
    };
    let raw = generator
        .render_call_sequence(expression, &stages, &[(expression.span(), replacement)])
        .unwrap();
    let si = "cytlus_prefix_spills_i64[0]";
    let ui = "cytlus_call_spills_u64[0]";
    let mut expected = vec![format!("{si} = saved")];
    for _ in 0..16 {
        expected.extend([
            format!("consume_i((i32){si})"),
            format!("{ui} = produce_u(((unsigned char)0))"),
            format!("consume_u((u8){ui})"),
            format!("{si} = produce_i(((unsigned char)0))"),
        ]);
    }
    expected.push(format!("end((i32){si})"));
    assert_eq!(
        raw.text,
        format!(
            "({}), ({}), ({})",
            expected[..32].join(", "),
            expected[32..64].join(", "),
            expected[64..].join(", ")
        )
    );
    assert_eq!(generator.expression_spills.get().iter().sum::<usize>(), 2);
}

#[test]
fn unit_storage_uses_unsigned_char_for_fields_parameters_and_temporaries() {
    let program = parse_ok("fn done() {}");
    let validated = validate_program(&program).expect("fixture must validate");
    let generator = CodeGenerator::new(&validated);
    let (id, _) = validated.defined_functions().next().unwrap();
    let parameter = crate::types::ParameterType {
        ty: ResolvedType::Unit,
        passing: ParameterPassing::Value,
    };
    assert_eq!(
        generator.format_parameter(id, &parameter, "arg"),
        "unsigned char arg"
    );
    assert_eq!(
        c_declarator(&ResolvedType::Unit, "field", &validated, &generator.names),
        "unsigned char field"
    );
    assert_eq!(
        c_temp_declarator(
            &CTempType::Value(ResolvedType::Unit),
            "tmp",
            &validated,
            &generator.names,
        ),
        "unsigned char tmp"
    );
}

#[test]
fn a_value_less_return_type_is_void_whether_written_or_omitted() {
    // 明示 `Unit` と省略はどちらも同じ型へ解決されるので、C表記も一致する。
    let written = "fn done() -> Unit {}";
    let omitted = "fn done() {}";

    let mut rendered = Vec::new();
    for source in [written, omitted] {
        let program = parse_ok(source);
        let validated = validate_program(&program).expect("fixture must validate");
        let generator = CodeGenerator::new(&validated);
        let (id, _) = validated.defined_functions().next().unwrap();
        rendered.push(generator.format_abi_declarator_with_type(id, "done", |_| {
            panic!("a Unit return must not resolve the storage type")
        }));
    }

    assert_eq!(rendered, vec!["void done", "void done"]);
}

#[test]
fn callback_return_does_not_use_the_storage_type() {
    let callback = ResolvedType::CCallback {
        parameters: vec![],
        return_type: Box::new(ResolvedType::Unit),
    };
    let declaration = format_declaration(&callback, "cb", |_| {
        panic!("a Unit return must not resolve the storage type")
    });
    assert_eq!(declaration, "void (*cb)(void)");
}

#[test]
fn an_array_length_written_in_hex_becomes_a_decimal_wrapper_dimension() {
    // 配列長の元の字面ではなく解決済みの数値をwrapper名に使う。
    let source = "fn main() -> i32 { let cells: [i32; 0x2] = [1, 2]; return 0; }";
    let program = parse_ok(source);
    let validated = validate_program(&program).expect("fixture must validate");
    let names = CNames::build(&validated);

    let ty = validated.resolved_type_at(span_of(source, "cells"));
    assert_eq!(
        c_declarator(ty, "cells", &validated, &names),
        "cytlus_array_i32_2 cells"
    );
}

#[test]
fn a_struct_type_is_written_with_its_declared_name() {
    let source =
        "struct Point { x: i32 }\nfn main() -> i32 { let p: Point = Point { x: 1 }; return 0; }";
    let program = parse_ok(source);
    let validated = validate_program(&program).expect("fixture must validate");
    let names = CNames::build(&validated);

    let ty = validated.resolved_type_at(span_of(source, "p"));
    assert_eq!(c_declarator(ty, "p", &validated, &names), "Point p");
}

// --- 5.3 4つの宣言位置を宣言子経路へ統合する ---

#[test]
fn an_explicit_unit_return_type_generates_void_like_an_omitted_one() {
    let written = generate_ok("#[export] fn done() -> Unit {}");
    let omitted = generate_ok("#[export] fn done() {}");

    assert!(written.contains("void done(void);"), "{written}");
    assert_eq!(
        written.lines().find(|line| line.contains("done")),
        omitted.lines().find(|line| line.contains("done"))
    );
}

#[test]
fn unit_calls_and_fields_need_no_unit_typedef() {
    let output = generate_ok(concat!(
        "struct Record { Unit: i32 }\n",
        "fn explicit() -> Unit {}\n",
        "fn omitted() { explicit(); }\n",
        "fn main() -> i32 { omitted(); let r: Record = Record { Unit: 7 }; return r.Unit; }\n",
    ));
    assert!(!output.contains("typedef void Unit;"), "{output}");
    assert!(output.contains("void explicit(void);"), "{output}");
    assert!(output.contains("void omitted(void);"), "{output}");
    assert!(output.contains("explicit();"), "{output}");
    assert!(output.contains("omitted();"), "{output}");
    assert!(output.contains("i32 Unit;"), "{output}");
    let prelude = output.split("// Struct Definitions").next().unwrap();
    assert_eq!(
        prelude.trim(),
        concat!(
            "#include <stdint.h>\n#include <stdio.h>\n#include <stdbool.h>\n#include <stdlib.h>\n\n// Basic Type Definitions\n",
            "typedef int8_t i8;\ntypedef int16_t i16;\ntypedef int32_t i32;\ntypedef int64_t i64;\n",
            "typedef uint8_t u8;\ntypedef uint16_t u16;\ntypedef uint32_t u32;\ntypedef uint64_t u64;\n",
            "typedef float f32;\ntypedef double f64;",
        )
    );
}

#[test]
fn all_four_declaration_positions_come_from_resolved_types() {
    let source = concat!(
        "struct Point { x: i32 }\n",
        "fn shift(p: Point, step: i32) -> Point {\n",
        "    let cells: [[u8; 3]; 2] = [[1, 2, 3], [4, 5, 6]];\n",
        "    let moved: Point = p;\n",
        "    return moved;\n",
        "}\n",
        "fn main() -> i32 { let q: Point = shift(Point { x: 1 }, 2); return 0; }\n"
    );

    let output = generate_ok(source);

    assert!(output.contains("i32 x;"), "{output}");
    assert!(
        output.contains("Point shift(Point p, i32 step)"),
        "{output}"
    );
    assert!(
        output.contains("cytlus_array_u8_2x3 cells = { { { { 1, 2, 3 } }, { { 4, 5, 6 } } } };"),
        "{output}"
    );
    assert!(output.contains("Point moved = p;"), "{output}");
}

#[test]
fn an_unannotated_let_takes_its_type_from_semantic_analysis() {
    let source = concat!(
        "struct Point { x: i32 }\n",
        "fn main() -> i32 {\n",
        "    let count = 1;\n",
        "    let origin = Point { x: 0 };\n",
        "    return count;\n",
        "}\n"
    );

    let output = generate_ok(source);

    assert!(output.contains("i32 count = 1;"), "{output}");
    assert!(output.contains("Point origin = "), "{output}");
}

// --- 不変local宣言のconst ---

#[test]
fn immutable_local_declarations_of_every_shape_carry_const() {
    let source = concat!(
        "struct Point { x: i32, y: i32 }\n",
        "#[export] fn f() {\n",
        "    let x: i32 = 0;\n",
        "    let p: Point = Point { x: 1, y: 2 };\n",
        "    let arr: [i32; 3] = [1, 2, 3];\n",
        "    let grid: [[i32; 2]; 1] = [[1, 2]];\n",
        "}\n"
    );

    let output = generate_ok(source);

    assert!(output.contains("const i32 x = 0;"), "{output}");
    assert!(
        output.contains("const Point p = (Point){ .x = 1, .y = 2 };"),
        "{output}"
    );
    assert!(
        output.contains("const cytlus_array_i32_3 arr = { { 1, 2, 3 } };"),
        "{output}"
    );
    assert!(
        output.contains("const cytlus_array_i32_1x2 grid = { { { { 1, 2 } } } };"),
        "{output}"
    );
}

#[test]
fn mutable_local_declarations_of_every_shape_carry_no_const() {
    let source = concat!(
        "struct Point { x: i32, y: i32 }\n",
        "#[export] fn f() {\n",
        "    let mut x: i32 = 0;\n",
        "    let mut p: Point = Point { x: 1, y: 2 };\n",
        "    let mut arr: [i32; 3] = [1, 2, 3];\n",
        "    let mut grid: [[i32; 2]; 1] = [[1, 2]];\n",
        "}\n"
    );

    let output = generate_ok(source);

    assert!(!output.contains("const"), "{output}");
    assert!(output.contains("i32 x = 0;"), "{output}");
    assert!(
        output.contains("Point p = (Point){ .x = 1, .y = 2 };"),
        "{output}"
    );
    assert!(
        output.contains("cytlus_array_i32_3 arr = { { 1, 2, 3 } };"),
        "{output}"
    );
    assert!(
        output.contains("cytlus_array_i32_1x2 grid = { { { { 1, 2 } } } };"),
        "{output}"
    );
}

#[test]
fn let_and_let_mut_generate_the_same_code_except_for_const() {
    let make_source = |mutability: &str| {
        format!(
            concat!(
                "struct Point {{ x: i32 }}\n",
                "#[export] fn f() {{\n",
                "    let {mutability}x: i32 = 1;\n",
                "    let {mutability}p: Point = Point {{ x: 1 }};\n",
                "    let {mutability}arr: [i32; 2] = [1, 2];\n",
                "}}\n"
            ),
            mutability = mutability
        )
    };

    let immutable = generate_ok(&make_source(""));
    let mutable = generate_ok(&make_source("mut "));

    let immutable_lines: Vec<&str> = immutable.lines().collect();
    let mutable_lines: Vec<&str> = mutable.lines().collect();
    assert_eq!(immutable_lines.len(), mutable_lines.len());

    let mut differing = 0;
    for (immutable_line, mutable_line) in immutable_lines.iter().zip(mutable_lines.iter()) {
        if immutable_line == mutable_line {
            continue;
        }
        differing += 1;
        assert_eq!(
            *immutable_line,
            format!("    const {}", mutable_line.trim_start()),
            "declaration lines must differ only by `const `:\nimmutable: {immutable}\nmutable: {mutable}"
        );
    }
    // 3つの宣言行だけが違うはずで、それ以外が一致していることも確かめる
    assert_eq!(differing, 3, "immutable: {immutable}\nmutable: {mutable}");
}

#[test]
fn a_checked_arithmetic_temporary_declaration_carries_no_const() {
    let output = generate_ok("#[export] fn f(a: i32, b: i32) -> i32 { return a + b; }");

    assert!(output.contains("i32 cytlus_temp0;"), "{output}");
    assert!(!output.contains("const i32 cytlus_temp0"), "{output}");
}

// --- 5.4 構造体の出力順と完全なリテラル ---

fn struct_order(output: &str) -> Vec<&str> {
    output
        .lines()
        .filter_map(|line| line.strip_prefix("} ")?.strip_suffix(";"))
        .collect()
}

#[test]
fn a_contained_struct_is_emitted_before_the_one_that_holds_it() {
    // Cは不完全型を値として持てないので、含まれる側が先に出ていないと生成物が壊れる。
    let source = concat!(
        "struct Outer { inner: Inner }\n",
        "struct Inner { value: i32 }\n",
        "fn main() -> i32 { return 0; }\n"
    );

    let output = generate_ok(source);

    assert_eq!(struct_order(&output), vec!["Inner", "Outer"]);
}

#[test]
fn structs_with_no_containment_between_them_keep_their_source_order() {
    let source = concat!(
        "struct Second { a: i32 }\n",
        "struct First { b: i32 }\n",
        "fn main() -> i32 { return 0; }\n"
    );

    let output = generate_ok(source);

    assert_eq!(struct_order(&output), vec!["Second", "First"]);
}

#[test]
fn the_syntax_tree_itself_is_not_reordered() {
    let source = concat!(
        "struct Outer { inner: Inner }\n",
        "struct Inner { value: i32 }\n",
        "fn main() -> i32 { return 0; }\n"
    );
    let program = parse_ok(source);

    let output = CodeGenerator::new(&validate_program(&program).expect("must validate")).generate();

    assert_eq!(struct_order(&output), vec!["Inner", "Outer"]);
    let declared: Vec<&str> = program
        .structs
        .iter()
        .map(|s| s.name.value.as_str())
        .collect();
    assert_eq!(declared, vec!["Outer", "Inner"]);
}

#[test]
fn a_fully_specified_struct_literal_stays_the_same_compound_literal() {
    let source = concat!(
        "struct Point { x: i32, y: i32 }\n",
        "fn main() -> i32 {\n",
        "    let p: Point = Point { x: 1, y: 2 };\n",
        "    return p.x;\n",
        "}\n"
    );

    let output = generate_ok(source);

    assert!(
        output.contains("Point p = (Point){ .x = 1, .y = 2 };"),
        "{output}"
    );
}

// --- cast ヘルパの名前（Task 4.3） ---

fn plan(source: ResolvedType, target: ResolvedType) -> CastPlan {
    CastPlan { source, target }
}

fn i(width: IntWidth, signed: bool) -> ResolvedType {
    ResolvedType::Int { width, signed }
}

fn names_for(source: &str, pairs: &[CastPlan]) -> Vec<String> {
    let mut complete = source.to_string();
    for (index, plan) in pairs.iter().enumerate() {
        complete.push_str(&format!(
            "fn force_cast_{index}(value: {}) -> {} {{ return value as {}; }}\n",
            integer_name(&plan.source),
            integer_name(&plan.target),
            integer_name(&plan.target),
        ));
    }
    let mut parser = Parser::new(Lexer::new(complete));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    let validated = validate_program(&program).expect("test source must validate");
    let names = CNames::build(&validated);
    pairs
        .iter()
        .map(|plan| names.cast_helper(plan).to_string())
        .collect()
}

#[test]
fn a_helper_takes_the_plain_name_when_nothing_collides() {
    let pairs = [plan(i(IntWidth::W32, true), i(IntWidth::W8, false))];

    let names = names_for("fn main() -> i32 { return 0; }\n", &pairs);

    assert_eq!(names, vec!["cytlus_cast_i32_to_u8"]);
}

#[test]
fn a_helper_is_renamed_when_a_source_identifier_takes_its_name() {
    // 同名のユーザー関数があると C で再定義になる。仮引数やローカルは
    // ヘルパ呼び出しを shadow して「整数を関数として呼ぶ」不正な C になる
    let pairs = [plan(i(IntWidth::W32, true), i(IntWidth::W8, false))];

    for source in [
        "fn cytlus_cast_i32_to_u8() -> i32 { return 0; }\nfn main() -> i32 { return 0; }\n",
        "fn main(cytlus_cast_i32_to_u8: i32) -> i32 { return 0; }\n",
        "fn main() -> i32 { let cytlus_cast_i32_to_u8: i32 = 0; return 0; }\n",
        "struct cytlus_cast_i32_to_u8 { x: i32 }\nfn main() -> i32 { return 0; }\n",
    ] {
        assert_eq!(
            names_for(source, &pairs),
            vec!["cytlus_cast_i32_to_u8_0"],
            "{source}"
        );
    }
}

#[test]
fn a_helper_avoids_the_prelude_names() {
    let pairs = [plan(i(IntWidth::W32, true), i(IntWidth::W8, false))];
    let names = names_for("fn main() -> i32 { return 0; }\n", &pairs);

    // prelude の固定名はどれもヘルパ名にならない
    assert!(!names.contains(&"i32".to_string()));
    assert!(names[0].starts_with("cytlus_cast_"));
}

#[test]
fn a_rename_keeps_going_until_the_name_is_free() {
    let pairs = [plan(i(IntWidth::W32, true), i(IntWidth::W8, false))];
    let source = concat!(
        "fn main() -> i32 {\n",
        "    let cytlus_cast_i32_to_u8: i32 = 0;\n",
        "    let cytlus_cast_i32_to_u8_: i32 = 0;\n",
        "    return 0;\n",
        "}\n"
    );

    assert_eq!(names_for(source, &pairs), vec!["cytlus_cast_i32_to_u8_0"]);
}

#[test]
fn two_helpers_never_take_the_same_name() {
    // 改名の結果どうしがぶつからないこと
    let pairs = [
        plan(i(IntWidth::W32, true), i(IntWidth::W8, false)),
        plan(i(IntWidth::W64, true), i(IntWidth::W8, false)),
    ];

    let names = names_for("fn main() -> i32 { return 0; }\n", &pairs);

    assert_eq!(names.len(), 2);
    assert_ne!(names[0], names[1]);
}

#[test]
fn the_same_input_always_yields_the_same_table() {
    let pairs = [
        plan(i(IntWidth::W32, true), i(IntWidth::W8, false)),
        plan(i(IntWidth::W64, true), i(IntWidth::W32, true)),
    ];
    let source =
        "fn cytlus_cast_i32_to_u8() -> i32 { return 0; }\nfn main() -> i32 { return 0; }\n";

    assert_eq!(names_for(source, &pairs), names_for(source, &pairs));
}

// --- cast ヘルパの本体（Task 4.4） ---

fn helper_body(source: ResolvedType, target: ResolvedType) -> String {
    cast_helper(&plan(source, target), "helper", "value", Some("abort"))
}

#[test]
fn a_widening_signed_conversion_checks_nothing() {
    // signed → signed で Wt >= Ws
    assert_eq!(
        helper_body(i(IntWidth::W32, true), i(IntWidth::W64, true)),
        concat!(
            "static inline i64 helper(i32 value) {\n",
            "    return (i64)value;\n",
            "}"
        )
    );
}

#[test]
fn a_narrowing_signed_conversion_checks_both_bounds() {
    assert_eq!(
        helper_body(i(IntWidth::W32, true), i(IntWidth::W8, true)),
        concat!(
            "static inline i8 helper(i32 value) {\n",
            "    if (value < (i32)(-127 - 1)) { abort(); }\n",
            "    if (value > (i32)127) { abort(); }\n",
            "    return (i8)value;\n",
            "}"
        )
    );
}

#[test]
fn the_i32_lower_bound_stays_negative_under_msvc_constant_typing() {
    // MSVC は `2147483648` を unsigned long とするので、`-2147483648` と書くと正の値になる
    let body = helper_body(i(IntWidth::W64, true), i(IntWidth::W32, true));
    assert!(body.contains("value < (i64)(-2147483647 - 1)"), "{body}");
}

#[test]
fn negated_literals_beyond_int_stay_negative_under_msvc_constant_typing() {
    let generated = generate_ok(concat!(
        "fn main() -> i32 {\n",
        "    let a: i32 = -2147483648;\n",
        "    let b: i64 = -3000000000;\n",
        "    return 0;\n",
        "}\n",
    ));
    assert!(generated.contains("i32 a = (INT32_MIN);"), "{generated}");
    assert!(
        generated.contains("i64 b = (-INT64_C(3000000000));"),
        "{generated}"
    );
}

#[test]
fn a_widening_unsigned_conversion_checks_nothing() {
    assert_eq!(
        helper_body(i(IntWidth::W8, false), i(IntWidth::W32, false)),
        concat!(
            "static inline u32 helper(u8 value) {\n",
            "    return (u32)value;\n",
            "}"
        )
    );
}

#[test]
fn widening_only_program_does_not_emit_an_unused_trap_entry() {
    let output = generate_ok("#[export] fn widen(v: i8) -> i32 { return v as i32; }");

    assert!(
        output.contains("static inline i32 cytlus_cast_i8_to_i32"),
        "{output}"
    );
    assert!(!output.contains("static void cytlus_trap"), "{output}");
    assert!(!output.contains("abort();"), "{output}");
}

#[test]
fn a_narrowing_unsigned_conversion_checks_only_the_upper_bound() {
    assert_eq!(
        helper_body(i(IntWidth::W32, false), i(IntWidth::W8, false)),
        concat!(
            "static inline u8 helper(u32 value) {\n",
            "    if (value > (u32)255) { abort(); }\n",
            "    return (u8)value;\n",
            "}"
        )
    );
}

#[test]
fn a_signed_to_wider_unsigned_conversion_checks_only_the_lower_bound() {
    assert_eq!(
        helper_body(i(IntWidth::W32, true), i(IntWidth::W64, false)),
        concat!(
            "static inline u64 helper(i32 value) {\n",
            "    if (value < (i32)0) { abort(); }\n",
            "    return (u64)value;\n",
            "}"
        )
    );
}

#[test]
fn a_signed_to_narrower_unsigned_conversion_checks_both_bounds() {
    assert_eq!(
        helper_body(i(IntWidth::W32, true), i(IntWidth::W8, false)),
        concat!(
            "static inline u8 helper(i32 value) {\n",
            "    if (value < (i32)0) { abort(); }\n",
            "    if (value > (i32)255) { abort(); }\n",
            "    return (u8)value;\n",
            "}"
        )
    );
}

#[test]
fn an_unsigned_to_strictly_wider_signed_conversion_checks_nothing() {
    assert_eq!(
        helper_body(i(IntWidth::W8, false), i(IntWidth::W32, true)),
        concat!(
            "static inline i32 helper(u8 value) {\n",
            "    return (i32)value;\n",
            "}"
        )
    );
}

#[test]
fn an_unsigned_to_signed_conversion_never_checks_a_lower_bound() {
    // 素朴に `value < (i64)INT64_MIN` を出すと、u64 の値 5 まで範囲外と判定される
    let body = helper_body(i(IntWidth::W64, false), i(IntWidth::W64, true));

    assert_eq!(
        body,
        concat!(
            "static inline i64 helper(u64 value) {\n",
            "    if (value > (u64)9223372036854775807) { abort(); }\n",
            "    return (i64)value;\n",
            "}"
        )
    );
    assert!(!body.contains('<'), "{body}");
}

#[test]
fn every_comparison_uses_the_source_type_for_its_boundary() {
    // 境界定数には必ず変換元の型の明示 cast が付く。C の usual arithmetic
    // conversions を経由させないため
    for (source, target) in [
        (i(IntWidth::W32, true), i(IntWidth::W8, true)),
        (i(IntWidth::W32, false), i(IntWidth::W8, false)),
        (i(IntWidth::W32, true), i(IntWidth::W8, false)),
        (i(IntWidth::W64, false), i(IntWidth::W64, true)),
    ] {
        let name = integer_name(&source);
        let body = helper_body(source.clone(), target.clone());

        for line in body.lines().filter(|line| line.contains("abort")) {
            assert!(line.contains(&format!("({name})")), "{line}");
        }
    }
}

// --- cast の生成（Task 4.5） ---

#[test]
fn a_conversion_becomes_a_helper_call() {
    let source = concat!(
        "fn main() -> i32 {\n",
        "    let n: i64 = 1;\n",
        "    let m: i32 = n as i32;\n",
        "    return m;\n",
        "}\n"
    );

    let output = generate_ok(source);

    assert!(
        output.contains("i32 m = cytlus_cast_i64_to_i32(n);"),
        "{output}"
    );
    assert!(
        output.contains("static inline i32 cytlus_cast_i64_to_i32(i64 cytlus_value) {"),
        "{output}"
    );
    assert!(output.contains("#include <stdlib.h>"), "{output}");
}

/// ヘルパの仮引数もコンパイラが導入する識別子なので、レジストリから取ります。
///
/// 固定名だと、同じ字面のソース名がある場合に「重複しない」という約束が破れます。
#[test]
fn the_helper_parameter_comes_from_the_registry() {
    let source = concat!(
        "fn main() -> i32 {\n",
        "    let cytlus_value: i32 = 1;\n",
        "    let n: i64 = 2;\n",
        "    let m: i32 = n as i32;\n",
        "    return m + cytlus_value;\n",
        "}\n"
    );

    let output = generate_ok(source);

    assert!(
        output.contains("static inline i32 cytlus_cast_i64_to_i32(i64 cytlus_value_0) {"),
        "{output}"
    );
    assert!(output.contains("return (i32)cytlus_value_0;"), "{output}");
}

#[test]
fn a_program_without_conversions_gains_no_helper() {
    let output = generate_ok("fn main() -> i32 { return 0; }\n");

    assert!(!output.contains("cytlus_cast_"), "{output}");
}

#[test]
fn a_helper_is_emitted_once_per_conversion_pair() {
    let source = concat!(
        "fn main() -> i32 {\n",
        "    let n: i64 = 1;\n",
        "    let a: i32 = n as i32;\n",
        "    let b: i32 = n as i32;\n",
        "    return a + b;\n",
        "}\n"
    );

    let output = generate_ok(source);

    assert_eq!(
        output
            .matches("static inline i32 cytlus_cast_i64_to_i32")
            .count(),
        1,
        "{output}"
    );
}

#[test]
fn the_operand_appears_exactly_once_in_the_generated_c() {
    // ヘルパは引数で値を 1 回受け取る。C の関数呼び出しが単一評価を保証する
    let source = concat!(
        "fn twice(v: i64) -> i64 { return v; }\n",
        "fn main() -> i32 {\n",
        "    let m: i32 = twice(1) as i32;\n",
        "    return m;\n",
        "}\n"
    );

    let output = generate_ok(source);
    let body = output
        .split("i32 main(void) {")
        .nth(1)
        .expect("main must be generated");

    assert_eq!(body.matches("twice(1)").count(), 1, "{body}");
}

#[test]
fn a_helper_name_that_collides_with_a_user_function_is_renamed_in_both_places() {
    let source = concat!(
        "fn cytlus_cast_i64_to_i32() -> i32 { return 0; }\n",
        "fn main() -> i32 {\n",
        "    let n: i64 = 1;\n",
        "    let m: i32 = n as i32;\n",
        "    return m;\n",
        "}\n"
    );

    let output = generate_ok(source);

    assert!(
        output.contains("static inline i32 cytlus_cast_i64_to_i32_0(i64 cytlus_value) {"),
        "{output}"
    );
    assert!(output.contains("cytlus_cast_i64_to_i32_0(n)"), "{output}");
}

// --- 停止の入口 ---

#[test]
fn the_trap_entry_is_absent_without_any_helper() {
    let output = generate_ok("fn main() -> i32 { return 0; }");

    assert!(!output.contains("cytlus_trap"), "{output}");
}

#[test]
fn the_trap_entry_appears_before_a_cast_helper_and_calls_abort() {
    let source = concat!(
        "fn main() -> i32 {\n",
        "    let n: i64 = 1;\n",
        "    let m: i32 = n as i32;\n",
        "    return m;\n",
        "}\n"
    );

    let output = generate_ok(source);

    assert!(
        output.contains("static void cytlus_trap(void) { abort(); }"),
        "{output}"
    );
    let trap_at = output
        .find("cytlus_trap(void)")
        .expect("trap must be emitted");
    let helper_at = output
        .find("cytlus_cast_i64_to_i32")
        .expect("cast helper must be emitted");
    assert!(trap_at < helper_at, "{output}");
}

#[test]
fn the_trap_entry_appears_for_an_arithmetic_only_program() {
    // cast ヘルパが無くても、検査付き算術の計画があれば停止の入口を出す。
    let output = generate_ok("fn main() -> i32 { return 1 + 2; }");

    assert!(
        output.contains("static void cytlus_trap(void) { abort(); }"),
        "{output}"
    );
}

#[test]
fn abort_appears_exactly_once_across_conversion_and_arithmetic_helpers() {
    // 変換ヘルパと算術ヘルパの両方を持つプログラムでも、`abort(` は
    // `cytlus_trap` の本体1か所にしか現れてはならない。
    let source = concat!(
        "fn main() -> i32 {\n",
        "    let n: i64 = 1;\n",
        "    let m: i32 = n as i32;\n",
        "    return m + 1;\n",
        "}\n"
    );

    let output = generate_ok(source);

    // 部分一致で数えると、`fn abort()` を書いたソースの改名結果 `cytlus_abort(` まで
    // 数えてしまう。停止の入口の本体そのものの形で数える。
    assert_eq!(output.matches("{ abort(); }").count(), 1, "{output}");
    assert!(
        output.contains("static void cytlus_trap(void) { abort(); }"),
        "{output}"
    );
}

#[test]
fn arithmetic_helpers_are_emitted_between_conversion_helpers_and_struct_definitions() {
    let source = concat!(
        "struct Point { x: i32 }\n",
        "fn main() -> i32 {\n",
        "    let n: i64 = 1;\n",
        "    let m: i32 = n as i32;\n",
        "    let p: Point = Point { x: m + 1 };\n",
        "    return p.x;\n",
        "}\n"
    );

    let output = generate_ok(source);

    let trap_at = output
        .find("cytlus_trap(void)")
        .expect("trap must be emitted");
    let conversion_at = output
        .find("// Conversion Helpers")
        .expect("conversion banner must be emitted");
    let arithmetic_at = output
        .find("// Arithmetic Helpers")
        .expect("arithmetic banner must be emitted");
    let struct_at = output
        .find("// Struct Definitions")
        .expect("struct banner must be emitted");

    assert!(trap_at < conversion_at, "{output}");
    assert!(conversion_at < arithmetic_at, "{output}");
    assert!(arithmetic_at < struct_at, "{output}");
    assert!(
        output.contains("cytlus_checked_add_i32"),
        "arithmetic helper body must be emitted:\n{output}"
    );
}

#[test]
fn no_arithmetic_banner_is_emitted_without_any_checked_operation() {
    let output = generate_ok("fn main() -> i32 { return 0; }");

    assert!(!output.contains("// Arithmetic Helpers"), "{output}");
}

// --- 加減乗算ヘルパの本体 ---

fn arith(op: CheckedOp, ty: ResolvedType) -> ArithmeticPlan {
    ArithmeticPlan { op, ty }
}

fn arith_body(op: CheckedOp, ty: ResolvedType) -> String {
    checked_helper(&arith(op, ty), "helper", "trap")
}

/// 幅ごとの限界マクロの綴り。実装側の文字列組み立てとは独立に、期待値をここへ書き下す。
fn signed_bounds(width: IntWidth) -> (&'static str, &'static str) {
    match width {
        IntWidth::W8 => ("INT8_MIN", "INT8_MAX"),
        IntWidth::W16 => ("INT16_MIN", "INT16_MAX"),
        IntWidth::W32 => ("INT32_MIN", "INT32_MAX"),
        IntWidth::W64 => ("INT64_MIN", "INT64_MAX"),
    }
}

fn unsigned_max(width: IntWidth) -> &'static str {
    match width {
        IntWidth::W8 => "UINT8_MAX",
        IntWidth::W16 => "UINT16_MAX",
        IntWidth::W32 => "UINT32_MAX",
        IntWidth::W64 => "UINT64_MAX",
    }
}

#[test]
fn a_signed_addition_checks_both_directions_before_adding() {
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        let (min, max) = signed_bounds(width);
        let ty = integer_name(&i(width, true));
        assert_eq!(
            arith_body(CheckedOp::Add, i(width, true)),
            format!(
                concat!(
                    "static inline {ty} helper({ty} lhs, {ty} rhs) {{\n",
                    "    if (rhs > 0 && lhs > {max} - rhs) {{ trap(); }}\n",
                    "    if (rhs < 0 && lhs < {min} - rhs) {{ trap(); }}\n",
                    "    return ({ty})(lhs + rhs);\n",
                    "}}"
                ),
                ty = ty,
                min = min,
                max = max
            ),
            "width {width:?}"
        );
    }
}

#[test]
fn an_unsigned_addition_checks_only_the_upper_bound() {
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        let max = unsigned_max(width);
        let ty = integer_name(&i(width, false));
        assert_eq!(
            arith_body(CheckedOp::Add, i(width, false)),
            format!(
                concat!(
                    "static inline {ty} helper({ty} lhs, {ty} rhs) {{\n",
                    "    if (lhs > {max} - rhs) {{ trap(); }}\n",
                    "    return ({ty})(lhs + rhs);\n",
                    "}}"
                ),
                ty = ty,
                max = max
            ),
            "width {width:?}"
        );
    }
}

#[test]
fn a_signed_subtraction_checks_both_directions_before_subtracting() {
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        let (min, max) = signed_bounds(width);
        let ty = integer_name(&i(width, true));
        assert_eq!(
            arith_body(CheckedOp::Sub, i(width, true)),
            format!(
                concat!(
                    "static inline {ty} helper({ty} lhs, {ty} rhs) {{\n",
                    "    if (rhs > 0 && lhs < {min} + rhs) {{ trap(); }}\n",
                    "    if (rhs < 0 && lhs > {max} + rhs) {{ trap(); }}\n",
                    "    return ({ty})(lhs - rhs);\n",
                    "}}"
                ),
                ty = ty,
                min = min,
                max = max
            ),
            "width {width:?}"
        );
    }
}

#[test]
fn an_unsigned_subtraction_checks_the_borrow() {
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        let ty = integer_name(&i(width, false));
        assert_eq!(
            arith_body(CheckedOp::Sub, i(width, false)),
            format!(
                concat!(
                    "static inline {ty} helper({ty} lhs, {ty} rhs) {{\n",
                    "    if (lhs < rhs) {{ trap(); }}\n",
                    "    return ({ty})(lhs - rhs);\n",
                    "}}"
                ),
                ty = ty
            ),
            "width {width:?}"
        );
    }
}

#[test]
fn a_signed_multiplication_bounds_the_product_before_multiplying() {
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        let (min, max) = signed_bounds(width);
        let ty = integer_name(&i(width, true));
        assert_eq!(
            arith_body(CheckedOp::Mul, i(width, true)),
            format!(
                concat!(
                    "static inline {ty} helper({ty} lhs, {ty} rhs) {{\n",
                    "    if (lhs > 0) {{\n",
                    "        if (rhs > 0) {{ if (lhs > {max} / rhs) {{ trap(); }} }}\n",
                    "        else {{ if (rhs < {min} / lhs) {{ trap(); }} }}\n",
                    "    }} else {{\n",
                    "        if (rhs > 0) {{ if (lhs < {min} / rhs) {{ trap(); }} }}\n",
                    "        else {{ if (lhs != 0 && rhs < {max} / lhs) {{ trap(); }} }}\n",
                    "    }}\n",
                    "    return ({ty})(lhs * rhs);\n",
                    "}}"
                ),
                ty = ty,
                min = min,
                max = max
            ),
            "width {width:?}"
        );
    }
}

#[test]
fn an_unsigned_multiplication_checks_the_quotient_before_multiplying() {
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        let max = unsigned_max(width);
        let ty = integer_name(&i(width, false));
        assert_eq!(
            arith_body(CheckedOp::Mul, i(width, false)),
            format!(
                concat!(
                    "static inline {ty} helper({ty} lhs, {ty} rhs) {{\n",
                    "    if (rhs != 0 && lhs > {max} / rhs) {{ trap(); }}\n",
                    "    return ({ty})(lhs * rhs);\n",
                    "}}"
                ),
                ty = ty,
                max = max
            ),
            "width {width:?}"
        );
    }
}

/// `trap()` 行に10進の境界が裸で出ていないことを確かめます。
///
/// 64ビットの下限などを10進で書くと、`int` から順に当てはまる型を選ぶCの規則により
/// 定数の型が処理系依存になるため、境界はすべてマクロで表す必要がある。
fn assert_no_bare_decimal_boundary(body: &str) {
    let checks: Vec<&str> = body
        .lines()
        .filter(|line| line.contains("trap()"))
        .collect();
    assert!(!checks.is_empty(), "{body}");
    for line in checks {
        assert!(
            !line.contains("2147483647")
                && !line.contains("9223372036854775807")
                && !line.contains("-9223372036854775808"),
            "{line}"
        );
    }
}

#[test]
fn no_helper_body_contains_a_bare_decimal_boundary() {
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        for signed in [true, false] {
            for op in [
                CheckedOp::Add,
                CheckedOp::Sub,
                CheckedOp::Mul,
                CheckedOp::Div,
                CheckedOp::Rem,
                CheckedOp::Shl,
                CheckedOp::Shr,
            ] {
                assert_no_bare_decimal_boundary(&arith_body(op, i(width, signed)));
            }
        }
        assert_no_bare_decimal_boundary(&arith_body(CheckedOp::Neg, i(width, true)));
    }
}

// --- shift ヘルパの本体 ---

#[test]
fn signed_left_shift_uses_u64_bits_and_reinterprets_only_in_range() {
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        let (min, max) = signed_bounds(width);
        let ty = integer_name(&i(width, true));
        let unsigned_ty = integer_name(&i(width, false));
        let bits = integer_bits(&i(width, true));
        assert_eq!(
            arith_body(CheckedOp::Shl, i(width, true)),
            format!(
                concat!(
                    "static inline {ty} helper({ty} lhs, {ty} rhs) {{\n",
                    "    if (rhs < 0 || rhs >= {bits}) {{ trap(); }}\n",
                    "    {unsigned_ty} bits = ({unsigned_ty})((u64)lhs << rhs);\n",
                    "    if (bits <= ({unsigned_ty}){max}) {{ return ({ty})bits; }}\n",
                    "    return ({ty})(bits - ({unsigned_ty}){max} - 1) + {min};\n",
                    "}}"
                ),
                ty = ty,
                unsigned_ty = unsigned_ty,
                bits = bits,
                min = min,
                max = max
            ),
            "width {width:?}"
        );
    }
}

#[test]
fn unsigned_left_shift_uses_u64_bits_and_truncates_to_the_cytlus_width() {
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        let ty = integer_name(&i(width, false));
        let bits = integer_bits(&i(width, false));
        assert_eq!(
            arith_body(CheckedOp::Shl, i(width, false)),
            format!(
                concat!(
                    "static inline {ty} helper({ty} lhs, {ty} rhs) {{\n",
                    "    if (rhs >= {bits}) {{ trap(); }}\n",
                    "    return ({ty})((u64)lhs << rhs);\n",
                    "}}"
                ),
                ty = ty,
                bits = bits
            ),
            "width {width:?}"
        );
    }
}

#[test]
fn signed_right_shift_uses_only_nonnegative_shift_operands() {
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        let ty = integer_name(&i(width, true));
        let bits = integer_bits(&i(width, true));
        assert_eq!(
            arith_body(CheckedOp::Shr, i(width, true)),
            format!(
                concat!(
                    "static inline {ty} helper({ty} lhs, {ty} rhs) {{\n",
                    "    if (rhs < 0 || rhs >= {bits}) {{ trap(); }}\n",
                    "    if (lhs >= 0) {{ return ({ty})(lhs >> rhs); }}\n",
                    "    return ({ty})(-(-(lhs + 1) >> rhs) - 1);\n",
                    "}}"
                ),
                ty = ty,
                bits = bits
            ),
            "width {width:?}"
        );
    }
}

#[test]
fn unsigned_right_shift_checks_the_cytlus_width_before_shifting() {
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        let ty = integer_name(&i(width, false));
        let bits = integer_bits(&i(width, false));
        assert_eq!(
            arith_body(CheckedOp::Shr, i(width, false)),
            format!(
                concat!(
                    "static inline {ty} helper({ty} lhs, {ty} rhs) {{\n",
                    "    if (rhs >= {bits}) {{ trap(); }}\n",
                    "    return ({ty})(lhs >> rhs);\n",
                    "}}"
                ),
                ty = ty,
                bits = bits
            ),
            "width {width:?}"
        );
    }
}

#[test]
fn signed_shift_bodies_exclude_the_forbidden_operand_ranges() {
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        let ty = integer_name(&i(width, true));
        let unsigned_ty = integer_name(&i(width, false));
        let (_min, max) = signed_bounds(width);

        let shl = arith_body(CheckedOp::Shl, i(width, true));
        let shift_lines: Vec<&str> = shl.lines().filter(|line| line.contains("<< rhs")).collect();
        assert_eq!(
            shift_lines,
            [format!(
                "    {unsigned_ty} bits = ({unsigned_ty})((u64)lhs << rhs);"
            )],
            "signed lhs must never be the operand of <<: {shl}"
        );
        assert!(
            shl.contains(&format!(
                "if (bits <= ({unsigned_ty}){max}) {{ return ({ty})bits; }}"
            )),
            "the unsigned-to-signed cast must be range guarded: {shl}"
        );
        assert!(
            !shl.contains(&format!("return ({ty})bits;\n")),
            "the upper half must not use an out-of-range unsigned-to-signed cast: {shl}"
        );

        let shr = arith_body(CheckedOp::Shr, i(width, true));
        let shift_lines: Vec<&str> = shr.lines().filter(|line| line.contains(">> rhs")).collect();
        assert_eq!(
            shift_lines,
            [
                format!("    if (lhs >= 0) {{ return ({ty})(lhs >> rhs); }}"),
                format!("    return ({ty})(-(-(lhs + 1) >> rhs) - 1);")
            ],
            "negative lhs must be converted to a nonnegative operand before >>: {shr}"
        );
        assert!(!shr.contains("(-lhs >>"), "MIN must not be negated: {shr}");
    }
}

// --- 除算・剰余・単項マイナスヘルパの本体 ---

#[test]
fn a_signed_division_checks_zero_then_the_minimum_over_negative_one_case() {
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        let (min, _max) = signed_bounds(width);
        let ty = integer_name(&i(width, true));
        assert_eq!(
            arith_body(CheckedOp::Div, i(width, true)),
            format!(
                concat!(
                    "static inline {ty} helper({ty} lhs, {ty} rhs) {{\n",
                    "    if (rhs == 0) {{ trap(); }}\n",
                    "    if (lhs == {min} && rhs == -1) {{ trap(); }}\n",
                    "    return ({ty})(lhs / rhs);\n",
                    "}}"
                ),
                ty = ty,
                min = min
            ),
            "width {width:?}"
        );
    }
}

#[test]
fn an_unsigned_division_checks_only_the_zero_case() {
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        let ty = integer_name(&i(width, false));
        assert_eq!(
            arith_body(CheckedOp::Div, i(width, false)),
            format!(
                concat!(
                    "static inline {ty} helper({ty} lhs, {ty} rhs) {{\n",
                    "    if (rhs == 0) {{ trap(); }}\n",
                    "    return ({ty})(lhs / rhs);\n",
                    "}}"
                ),
                ty = ty
            ),
            "width {width:?}"
        );
    }
}

#[test]
fn a_signed_remainder_checks_the_same_two_cases_as_division() {
    // 数学的な剰余は0でも、Cでは商が表現できないことを理由に除算と同じ未定義動作を持つ。
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        let (min, _max) = signed_bounds(width);
        let ty = integer_name(&i(width, true));
        assert_eq!(
            arith_body(CheckedOp::Rem, i(width, true)),
            format!(
                concat!(
                    "static inline {ty} helper({ty} lhs, {ty} rhs) {{\n",
                    "    if (rhs == 0) {{ trap(); }}\n",
                    "    if (lhs == {min} && rhs == -1) {{ trap(); }}\n",
                    "    return ({ty})(lhs % rhs);\n",
                    "}}"
                ),
                ty = ty,
                min = min
            ),
            "width {width:?}"
        );
    }
}

#[test]
fn an_unsigned_remainder_checks_only_the_zero_case() {
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        let ty = integer_name(&i(width, false));
        assert_eq!(
            arith_body(CheckedOp::Rem, i(width, false)),
            format!(
                concat!(
                    "static inline {ty} helper({ty} lhs, {ty} rhs) {{\n",
                    "    if (rhs == 0) {{ trap(); }}\n",
                    "    return ({ty})(lhs % rhs);\n",
                    "}}"
                ),
                ty = ty
            ),
            "width {width:?}"
        );
    }
}

#[test]
fn a_signed_unary_minus_checks_the_minimum_value() {
    // 符号なしの単項マイナスは core-type-checking-and-inference criterion 1.14 が
    // 型検査で拒否するため、符号付きの4幅だけが有効な組である。
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        let (min, _max) = signed_bounds(width);
        let ty = integer_name(&i(width, true));
        assert_eq!(
            arith_body(CheckedOp::Neg, i(width, true)),
            format!(
                concat!(
                    "static inline {ty} helper({ty} value) {{\n",
                    "    if (value == {min}) {{ trap(); }}\n",
                    "    return ({ty})(-value);\n",
                    "}}"
                ),
                ty = ty,
                min = min
            ),
            "width {width:?}"
        );
    }
}

#[test]
fn there_are_exactly_60_valid_arithmetic_plans() {
    // 24通り（加減乗 3演算 × 8整数型）+ 32通り（除算・剰余・左右shift 4演算 × 8整数型）
    // + 4通り（単項マイナス × 符号付き4型）。
    let binary_ops = [
        CheckedOp::Add,
        CheckedOp::Sub,
        CheckedOp::Mul,
        CheckedOp::Div,
        CheckedOp::Rem,
        CheckedOp::Shl,
        CheckedOp::Shr,
    ];
    let mut count = 0;
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        for signed in [true, false] {
            for op in binary_ops {
                arith_body(op, i(width, signed));
                count += 1;
            }
        }
        arith_body(CheckedOp::Neg, i(width, true));
        count += 1;
    }
    assert_eq!(count, 60);
}

#[test]
#[should_panic(expected = "単項マイナスは符号なし整数へは型検査が拒否するため到達しない")]
fn an_unsigned_unary_minus_plan_is_not_a_valid_combination() {
    // core-type-checking-and-inference criterion 1.14 が型検査で拒否するため、
    // ここへ到達するのはヘルパ自身が不変条件を破って呼ばれた場合だけである。
    arith_body(CheckedOp::Neg, i(IntWidth::W32, false));
}

// --- CheckedCallEmitter ---

#[test]
fn a_checked_binary_operation_assigns_the_left_operand_to_a_temp_before_calling_the_helper() {
    let source = "#[export] fn add_it(a: i32, b: i32) -> i32 { return a + b; }";

    let output = generate_ok(source);

    assert!(output.contains("i32 cytlus_temp0;"), "{output}");
    assert!(
        output.contains("return cytlus_temp0 = a, cytlus_checked_add_i32(cytlus_temp0, b);"),
        "{output}"
    );
}

#[test]
fn a_checked_unary_operation_is_a_bare_helper_call_with_no_temp() {
    let source = "#[export] fn neg_it(v: i32) -> i32 { return -v; }";

    let output = generate_ok(source);

    assert!(
        !output.contains("cytlus_temp"),
        "unary lowering must not consume a temp: {output}"
    );
    assert!(
        output.contains("return cytlus_checked_neg_i32(v);"),
        "{output}"
    );
}

#[test]
fn nested_checked_operations_lower_inside_out_each_with_its_own_temp() {
    let source = "#[export] fn nest(a: i32, b: i32, c: i32) -> i32 { return (a + b) * c; }";

    let output = generate_ok(source);

    assert!(output.contains("i32 cytlus_temp0;"), "{output}");
    assert!(output.contains("i32 cytlus_temp1;"), "{output}");
    assert!(
        output.contains(concat!(
            "return cytlus_temp0 = (cytlus_temp1 = a, cytlus_checked_add_i32(cytlus_temp1, b)), ",
            "cytlus_checked_mul_i32(cytlus_temp0, c);"
        )),
        "{output}"
    );
}

#[test]
fn each_operand_of_a_checked_binary_operation_appears_exactly_once_including_a_call() {
    // 左オペランドが呼び出し式のケース。添字アクセスと同様、評価そのものが観測可能な
    // 形の代表として関数呼び出しを選んでいる。
    let source = concat!(
        "fn compute(n: i32) -> i32 { return n; }\n",
        "#[export] fn use_it(n: i32, m: i32) -> i32 { return compute(n) + m; }\n",
    );

    let output = generate_ok(source);

    assert_eq!(
        output.matches("compute(n)").count(),
        1,
        "left operand must appear exactly once: {output}"
    );
    assert!(
        output.contains("cytlus_checked_add_i32(cytlus_temp0, m)"),
        "right operand must appear exactly once as the helper's second argument: {output}"
    );
}

#[test]
fn float_add_uses_a_helper_and_comparison_logic_keep_raw_operators() {
    // 浮動小数加算は丸めhelper、比較・論理はC演算子を使う。
    for (source, expected) in [
        (
            "fn f() -> f64 { let x: f64 = 1.0; let y: f64 = 2.0; return x + y; } fn main() -> i32 { let r: f64 = f(); return 0; }",
            "return cytlus_float_add_f64(x, y);",
        ),
        (
            "#[export] fn f(a: i32, b: i32) -> bool { return a > b; }",
            "return a > b;",
        ),
        (
            "#[export] fn f(a: bool, b: bool) -> bool { return a && b; }",
            "return a && b;",
        ),
    ] {
        let output = generate_ok(source);
        assert!(output.contains(expected), "source: {source}\n{output}");
    }
}

// 算術ランナーと個別テストから指定できるよう、既存のテスト名を保つ。
mod arith_harness;

#[test]
fn bitwise_oracle_matches_requirement_3_value_table() {
    arith_harness::bitwise_oracle_matches_requirement_3_value_table();
}

#[test]
fn bitwise_oracle_matches_rust_native_operators_for_all_8bit_pairs() {
    arith_harness::bitwise_oracle_matches_rust_native_operators_for_all_8bit_pairs();
}

#[test]
fn wrapping_oracle_matches_the_requirement_examples() {
    arith_harness::wrapping_oracle_matches_the_requirement_examples();
}

#[test]
fn wrapping_oracle_wraps_at_the_width_of_every_type() {
    arith_harness::wrapping_oracle_wraps_at_the_width_of_every_type();
}

#[test]
fn wrapping_oracle_agrees_with_the_modular_definition_for_all_8bit_inputs() {
    arith_harness::wrapping_oracle_agrees_with_the_modular_definition_for_all_8bit_inputs();
}

#[test]
fn every_wrapping_helper_is_called_with_each_boundary_operand() {
    arith_harness::every_wrapping_helper_is_called_with_each_boundary_operand();
}

#[test]
fn shift_harness_contains_every_design_row_for_every_width_and_sign() {
    arith_harness::shift_harness_contains_every_design_row_for_every_width_and_sign();
}

#[test]
fn emit_arith_harness() {
    arith_harness::emit_arith_harness();
}

#[test]
fn float_helpers_preserve_each_used_operation_boundary() {
    let source = "fn f(a: f32, b: f32) -> f32 { return (a + b) * (a - b) + b; } fn g(a: f64, b: f64) -> f64 { return (a + b) * (a - b); } fn main() -> i32 { let x: f32 = f(1.0, 2.0); let y: f64 = g(1.0, 2.0); return 0; }";
    let output = generate_ok(source);
    assert_eq!(output, generate_ok(source));
    for (width, ty) in [("f32", "float"), ("f64", "double")] {
        for (op, symbol) in [("add", "+"), ("sub", "-"), ("mul", "*")] {
            let name = format!("cytlus_float_{op}_{width}");
            assert_eq!(
                output
                    .matches(&format!("static inline {ty} {name}({ty} lhs, {ty} rhs)"))
                    .count(),
                1,
                "{output}"
            );
            assert!(
                output.contains(&format!(
                    "volatile {ty} result = lhs {symbol} rhs;\n    return result;"
                )),
                "{output}"
            );
        }
    }
    assert!(output.contains("return cytlus_float_add_f32(cytlus_float_mul_f32(cytlus_float_add_f32(a, b), cytlus_float_sub_f32(a, b)), b);"), "{output}");
    assert!(!output.contains("cytlus_temp"), "{output}");
    assert!(!output.contains("cytlus_float_div"), "{output}");
    let calls = generate_ok(
        "fn left() -> f32 { return 1.0; } fn right() -> f32 { return 2.0; } fn sum() -> f32 { return left() + right(); } fn main() -> i32 { let s: f32 = sum(); return 0; }",
    );
    assert!(
        calls
            .contains("return cytlus_temp0 = left(), cytlus_float_add_f32(cytlus_temp0, right());"),
        "{calls}"
    );
    assert_eq!(calls.matches("left()").count(), 1, "{calls}");
    assert_eq!(calls.matches("right()").count(), 1, "{calls}");
}

#[test]
fn float_helper_names_avoid_source_collisions_and_unused_pairs() {
    let output = generate_ok(
        "fn cytlus_float_add_f32(a: f32, b: f32) -> f32 { return a + b; } fn d(a: f64, b: f64) -> f64 { return a / b; } fn main() -> i32 { let x: f32 = cytlus_float_add_f32(1.0, 2.0); let y: f64 = d(1.0, 2.0); return 0; }",
    );
    assert!(
        output.contains("static inline float cytlus_float_add_f32_0(float lhs, float rhs)"),
        "{output}"
    );
    assert!(
        output.contains("return cytlus_float_add_f32_0(a, b);"),
        "{output}"
    );
    assert_eq!(output.matches("volatile ").count(), 2, "{output}");
    assert!(
        output.contains("return cytlus_temp0 = a, cytlus_float_div_f64(cytlus_temp0, b);"),
        "{output}"
    );
}

#[test]
fn float_division_orders_operands_and_guards_both_widths() {
    let output = generate_ok(
        "fn left() -> f32 { return 1.0; } fn right() -> f32 { return 2.0; } fn f() -> f32 { return left() / right(); } fn g(a: f64, b: f64) -> f64 { return a / b; } fn main() -> i32 { let x: f32 = f(); let y: f64 = g(1.0, 2.0); return 0; }",
    );
    assert!(
        output
            .contains("return cytlus_temp0 = left(), cytlus_float_div_f32(cytlus_temp0, right());"),
        "{output}"
    );
    assert_eq!(output.matches("left()").count(), 1);
    assert_eq!(output.matches("right()").count(), 1);
    for (ty, zero) in [("float", "0.0f"), ("double", "0.0")] {
        assert!(output.contains(&format!("if (rhs == {zero}) {{ cytlus_trap(); }}\n    volatile {ty} result = lhs / rhs;\n    return result;")), "{output}");
    }
    assert_eq!(output.matches("{ abort(); }").count(), 1);
}

#[test]
fn float_division_merges_temps_and_avoids_collisions() {
    let source = "fn cytlus_float_div_f32(a: f32, b: f32) -> f32 { let cytlus_temp0: i32 = 1 + 2; return (a / b) / (b / a); } fn cytlus_trap(a: i32) -> i8 { return a as i8; } fn main() -> i32 { let x: f32 = cytlus_float_div_f32(1.0, 2.0); let y: i8 = cytlus_trap(1); return 0; }";
    let output = generate_ok(source);
    assert_eq!(output, generate_ok(source));
    assert!(output.contains("i32 cytlus_temp0_0;"), "{output}");
    for temp in 1..=3 {
        assert!(
            output.contains(&format!("f32 cytlus_temp{temp};")),
            "{output}"
        );
    }
    assert!(output.contains("return cytlus_temp1 = (cytlus_temp2 = a, cytlus_float_div_f32_0(cytlus_temp2, b)), cytlus_float_div_f32_0(cytlus_temp1, (cytlus_temp3 = b, cytlus_float_div_f32_0(cytlus_temp3, a)));"), "{output}");
    assert_eq!(output.matches("{ abort(); }").count(), 1);
    assert!(
        output.contains("if (rhs == 0.0f) { cytlus_trap_0(); }"),
        "{output}"
    );
}

#[test]
fn float_division_remains_in_short_circuit_loop_and_initializers() {
    let output = generate_ok(
        "struct Box { value: f32 } fn id(a: f32) -> f32 { return a; } fn f(a: f32, b: f32) -> f32 { let mut xs: [f32; 1] = [a / b]; let box: Box = Box { value: a / b }; while false && a / b > 0.0 { } if false || a / b > 0.0 { } xs[0] = id(a / b); return box.value / xs[0]; } fn main() -> i32 { let x: f32 = f(1.0, 2.0); return 0; }",
    );
    for expected in [
        "{ (cytlus_temp0 = a, cytlus_float_div_f32(cytlus_temp0, b)) }",
        ".value = (cytlus_temp1 = a, cytlus_float_div_f32(cytlus_temp1, b))",
        "while (1) {\n        if (!(false && (cytlus_temp2 = a, cytlus_float_div_f32(cytlus_temp2, b)) > 0x0p+0f)) {",
        "id((cytlus_temp4 = a, cytlus_float_div_f32(cytlus_temp4, b)))",
        "return cytlus_temp5 = box.value, cytlus_float_div_f32(cytlus_temp5, xs.cytlus_items[0]);",
    ] {
        assert!(output.contains(expected), "missing {expected}: {output}");
    }
}

#[test]
fn float_constant_signed_zero_divisors_remain_accepted() {
    for zero in ["0.0f32", "-0.0f32", "0.0f64", "-0.0f64"] {
        let output = generate_ok(&format!("#[export] fn f() {{ let x = 1.0 / {zero}; }}"));
        assert!(output.contains("cytlus_float_div_"), "{output}");
        assert_eq!(output.matches("{ abort(); }").count(), 1);
    }
}

#[test]
fn float_four_operations_emit_only_eight_used_helpers() {
    let output = generate_ok(
        "fn f(a: f32, b: f32) -> f32 { return ((a + b) - (a * b)) / (a / b); } fn g(a: f64, b: f64) -> f64 { return ((a + b) - (a * b)) / (a / b); } fn main() -> i32 { let x: f32 = f(1.0, 2.0); let y: f64 = g(1.0, 2.0); return 0; }",
    );
    assert_eq!(output.matches("static inline ").count(), 8, "{output}");
    for width in ["f32", "f64"] {
        for op in ["add", "sub", "mul", "div"] {
            let name = format!("cytlus_float_{op}_{width}(");
            assert_eq!(
                output.matches(&name).count(),
                if op == "div" { 3 } else { 2 },
                "{output}"
            );
        }
    }
    assert!(!output.contains("(a / b)"), "{output}");
    assert_eq!(output.matches("{ abort(); }").count(), 1);
}

// --- bitwise ヘルパの本体 ---
//
// expected側はdesign.mdのHelper節に書かれた固定形だけから独立に組み立て、`bitwise_helper` や
// 型名を組み立てる `integer_name` を一切呼ばない。

fn bp(op: BitwiseOp, width: IntWidth, signed: bool) -> BitwisePlan {
    BitwisePlan { op, width, signed }
}

fn bitwise_names(
    function: &str,
    value: &str,
    right: Option<&str>,
    bits: &str,
) -> BitwiseHelperNames {
    BitwiseHelperNames {
        function: function.to_string(),
        value: value.to_string(),
        right: right.map(str::to_string),
        bits: bits.to_string(),
    }
}

/// 単体テストで割り当てたとみなす固定名。Notだけ右引数を持たない。
fn fixed_names(op: BitwiseOp) -> BitwiseHelperNames {
    let right = if op == BitwiseOp::Not {
        None
    } else {
        Some("cytlus_rhs")
    };
    bitwise_names(
        "cytlus_bitwise_helper",
        "cytlus_value",
        right,
        "cytlus_bits",
    )
}

fn bitwise_body(op: BitwiseOp, width: IntWidth, signed: bool) -> String {
    bitwise::bitwise_helper(&bp(op, width, signed), &fixed_names(op))
}

/// 期待側を生成器から独立させるため、型名の綴りを `integer_name` に頼らずここで決めます。
fn expected_type_names(width: IntWidth, signed: bool) -> (&'static str, &'static str) {
    match (width, signed) {
        (IntWidth::W8, true) => ("i8", "u8"),
        (IntWidth::W8, false) => ("u8", "u8"),
        (IntWidth::W16, true) => ("i16", "u16"),
        (IntWidth::W16, false) => ("u16", "u16"),
        (IntWidth::W32, true) => ("i32", "u32"),
        (IntWidth::W32, false) => ("u32", "u32"),
        (IntWidth::W64, true) => ("i64", "u64"),
        (IntWidth::W64, false) => ("u64", "u64"),
    }
}

fn expected_bitwise_body_with_names(
    op: BitwiseOp,
    width: IntWidth,
    signed: bool,
    function: &str,
    value: &str,
    right: Option<&str>,
    bits: &str,
) -> String {
    let (ty, unsigned_ty) = expected_type_names(width, signed);

    let (params, expr) = match op {
        BitwiseOp::Not => (
            format!("{ty} {value}"),
            format!("UINT64_MAX ^ (u64){value}"),
        ),
        BitwiseOp::And | BitwiseOp::Or | BitwiseOp::Xor => {
            let rhs = right.expect("二項演算は右引数名を持つ");
            let symbol = match op {
                BitwiseOp::And => '&',
                BitwiseOp::Or => '|',
                BitwiseOp::Xor => '^',
                BitwiseOp::Not => unreachable!("Not は上の分岐で処理済み"),
            };
            (
                format!("{ty} {value}, {ty} {rhs}"),
                format!("(u64){value} {symbol} (u64){rhs}"),
            )
        }
    };

    let mut body = format!(
        "static inline {ty} {function}({params}) {{\n    {unsigned_ty} {bits} = ({unsigned_ty})({expr});\n"
    );
    if signed {
        let (min, max) = signed_bounds(width);
        body.push_str(&format!(
            "    if ({bits} <= ({unsigned_ty}){max}) {{ return ({ty}){bits}; }}\n"
        ));
        body.push_str(&format!(
            "    return ({ty})({bits} - ({unsigned_ty}){max} - 1) + {min};\n"
        ));
    } else {
        body.push_str(&format!("    return {bits};\n"));
    }
    body.push('}');
    body
}

fn expected_bitwise_body(op: BitwiseOp, width: IntWidth, signed: bool) -> String {
    let right = if op == BitwiseOp::Not {
        None
    } else {
        Some("cytlus_rhs")
    };
    expected_bitwise_body_with_names(
        op,
        width,
        signed,
        "cytlus_bitwise_helper",
        "cytlus_value",
        right,
        "cytlus_bits",
    )
}

/// design.md BitwiseValidation「Helper構造検査」の構造検査（3.9/3.10）。符号復元の行内容は
/// `all_32_bitwise_helper_bodies_match_the_designs_fixed_form` の完全一致テストが既に
/// pinしているため、ここでは3点だけを見る: Cの `~` が本文にないこと、二項は演算子の直前で
/// 両オペランドが `(u64)` へcastされていること、Notは `UINT64_MAX ^ (u64)value` の形である
/// こと。生成器をpanicさせず、失敗を `Err` として返す。
fn check_bitwise_structure(body: &str, op: BitwiseOp) -> Result<(), String> {
    if body.contains('~') {
        return Err(format!("本文に C の `~` が含まれる: {body}"));
    }

    let expected_expr = match op {
        BitwiseOp::Not => "UINT64_MAX ^ (u64)cytlus_value".to_string(),
        BitwiseOp::And => "(u64)cytlus_value & (u64)cytlus_rhs".to_string(),
        BitwiseOp::Or => "(u64)cytlus_value | (u64)cytlus_rhs".to_string(),
        BitwiseOp::Xor => "(u64)cytlus_value ^ (u64)cytlus_rhs".to_string(),
    };
    if !body.contains(&expected_expr) {
        return Err(format!(
            "演算子直前での `(u64)` castまたはNotの固定形が見当たらない（`{expected_expr}` を含まない）: {body}"
        ));
    }

    Ok(())
}

#[test]
fn all_32_bitwise_helper_bodies_match_the_designs_fixed_form() {
    for op in [
        BitwiseOp::And,
        BitwiseOp::Or,
        BitwiseOp::Xor,
        BitwiseOp::Not,
    ] {
        for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
            for signed in [true, false] {
                assert_eq!(
                    bitwise_body(op, width, signed),
                    expected_bitwise_body(op, width, signed),
                    "{op:?} {width:?} signed={signed}"
                );
            }
        }
    }
}

#[test]
fn all_32_bitwise_helper_bodies_satisfy_the_structural_check() {
    for op in [
        BitwiseOp::And,
        BitwiseOp::Or,
        BitwiseOp::Xor,
        BitwiseOp::Not,
    ] {
        for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
            for signed in [true, false] {
                let body = bitwise_body(op, width, signed);
                assert!(
                    check_bitwise_structure(&body, op).is_ok(),
                    "{op:?} {width:?} signed={signed}: {body}"
                );
            }
        }
    }
}

#[test]
fn the_generator_uses_only_the_supplied_names() {
    // 固定名 `cytlus_*` を使わない割当てでも、生成器は渡された名前だけを使い、識別子を発明しない。
    let names = bitwise_names("f", "a", Some("b"), "t");
    let body = bitwise::bitwise_helper(&bp(BitwiseOp::And, IntWidth::W8, true), &names);
    assert_eq!(
        body,
        expected_bitwise_body_with_names(
            BitwiseOp::And,
            IntWidth::W8,
            true,
            "f",
            "a",
            Some("b"),
            "t"
        )
    );
    assert!(!body.contains("cytlus_"), "{body}");

    let not_names = bitwise_names("g", "x", None, "y");
    let not_body = bitwise::bitwise_helper(&bp(BitwiseOp::Not, IntWidth::W16, false), &not_names);
    assert_eq!(
        not_body,
        expected_bitwise_body_with_names(BitwiseOp::Not, IntWidth::W16, false, "g", "x", None, "y")
    );
    assert!(!not_body.contains("cytlus_"), "{not_body}");
}

#[test]
fn a_not_body_using_c_tilde_fails_the_structural_check() {
    // 負の対照(a): design.mdのNotをCの `~value` へ置換した本文
    let corrupted = concat!(
        "static inline u8 cytlus_bitwise_helper(u8 cytlus_value) {\n",
        "    u8 cytlus_bits = (u8)(~cytlus_value);\n",
        "    return cytlus_bits;\n",
        "}"
    );
    assert_ne!(
        corrupted,
        expected_bitwise_body(BitwiseOp::Not, IntWidth::W8, false)
    );
    assert!(check_bitwise_structure(corrupted, BitwiseOp::Not).is_err());
}

#[test]
fn an_and_body_missing_u64_casts_fails_the_structural_check() {
    // 負の対照(b): design.mdのAndから二項の `(u64)` castを外した本文
    let corrupted = concat!(
        "static inline i8 cytlus_bitwise_helper(i8 cytlus_value, i8 cytlus_rhs) {\n",
        "    u8 cytlus_bits = (u8)(cytlus_value & cytlus_rhs);\n",
        "    if (cytlus_bits <= (u8)INT8_MAX) { return (i8)cytlus_bits; }\n",
        "    return (i8)(cytlus_bits - (u8)INT8_MAX - 1) + INT8_MIN;\n",
        "}"
    );
    assert_ne!(
        corrupted,
        expected_bitwise_body(BitwiseOp::And, IntWidth::W8, true)
    );
    assert!(check_bitwise_structure(corrupted, BitwiseOp::And).is_err());
}

// --- wrapping ヘルパの本体 ---
//
// expected側はdesign.mdのWrappingHelper節に書かれた固定形だけから独立に組み立て、
// `wrapping_helper` や型名を組み立てる `integer_name` を一切呼ばない。

fn wp(op: WrappingOp, width: IntWidth, signed: bool) -> WrappingPlan {
    WrappingPlan { op, width, signed }
}

fn wrapping_names(
    function: &str,
    value: &str,
    right: Option<&str>,
    bits: &str,
) -> WrappingHelperNames {
    WrappingHelperNames {
        function: function.to_string(),
        value: value.to_string(),
        right: right.map(str::to_string),
        bits: bits.to_string(),
    }
}

/// 設計の44本。add・sub・mul・div・remの5演算×8整数型と、negの符号付き4型。
fn all_wrapping_plans() -> Vec<WrappingPlan> {
    let mut plans = Vec::new();
    for op in [
        WrappingOp::Add,
        WrappingOp::Sub,
        WrappingOp::Mul,
        WrappingOp::Neg,
        WrappingOp::Div,
        WrappingOp::Rem,
    ] {
        for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
            for signed in [true, false] {
                // 符号なしのnegは型付けが拒否するため、計画として作られない。
                if op == WrappingOp::Neg && !signed {
                    continue;
                }
                plans.push(wp(op, width, signed));
            }
        }
    }
    assert_eq!(plans.len(), 44);
    plans
}

/// 単体テストで割り当てたとみなす固定名。negだけ右引数を持たない。
fn fixed_wrapping_names(op: WrappingOp) -> WrappingHelperNames {
    let right = (op != WrappingOp::Neg).then_some("cytlus_wrapping_rhs");
    wrapping_names(
        "cytlus_wrapping_helper",
        "cytlus_wrapping_value",
        right,
        "cytlus_wrapping_bits",
    )
}

/// 停止入口を受け取るのはdivとremだけ。
fn fixed_wrapping_trap(op: WrappingOp) -> Option<&'static str> {
    matches!(op, WrappingOp::Div | WrappingOp::Rem).then_some("cytlus_trap")
}

fn wrapping_body(plan: &WrappingPlan) -> String {
    wrapping::wrapping_helper(
        plan,
        &fixed_wrapping_names(plan.op),
        fixed_wrapping_trap(plan.op),
    )
}

fn expected_wrapping_body_with_names(
    plan: &WrappingPlan,
    function: &str,
    value: &str,
    right: Option<&str>,
    bits: &str,
    trap: Option<&str>,
) -> String {
    let WrappingPlan { op, width, signed } = *plan;
    let (ty, unsigned_ty) = expected_type_names(width, signed);
    let (min, max) = signed_bounds(width);

    if matches!(op, WrappingOp::Div | WrappingOp::Rem) {
        let rhs = right.expect("二項演算は右引数名を持つ");
        let trap = trap.expect("divとremは停止入口名を持つ");
        let (symbol, on_min) = if op == WrappingOp::Div {
            ('/', value)
        } else {
            ('%', "0")
        };
        let mut body = format!(
            "static inline {ty} {function}({ty} {value}, {ty} {rhs}) {{\n    if ({rhs} == 0) {{ {trap}(); }}\n"
        );
        if signed {
            body.push_str(&format!(
                "    if ({value} == {min} && {rhs} == -1) {{ return {on_min}; }}\n"
            ));
        }
        body.push_str(&format!("    return ({ty})({value} {symbol} {rhs});\n}}"));
        return body;
    }

    let (params, expr) = if op == WrappingOp::Neg {
        (format!("{ty} {value}"), format!("0u - (u64){value}"))
    } else {
        let rhs = right.expect("neg以外は右引数名を持つ");
        let expr = match op {
            WrappingOp::Add => format!("0u + (u64){value} + (u64){rhs}"),
            WrappingOp::Sub => format!("0u + (u64){value} - (u64){rhs}"),
            WrappingOp::Mul => format!("1u * (u64){value} * (u64){rhs}"),
            WrappingOp::Neg | WrappingOp::Div | WrappingOp::Rem => {
                unreachable!("neg・div・remは別の分岐で処理済み")
            }
        };
        (format!("{ty} {value}, {ty} {rhs}"), expr)
    };

    let mut body = format!("static inline {ty} {function}({params}) {{\n");
    if signed {
        body.push_str(&format!(
            "    {unsigned_ty} {bits} = ({unsigned_ty})({expr});\n"
        ));
        body.push_str(&format!(
            "    if ({bits} <= ({unsigned_ty}){max}) {{ return ({ty}){bits}; }}\n"
        ));
        body.push_str(&format!(
            "    return ({ty})({bits} - ({unsigned_ty}){max} - 1) + {min};\n"
        ));
    } else {
        body.push_str(&format!("    return ({unsigned_ty})({expr});\n"));
    }
    body.push('}');
    body
}

fn expected_wrapping_body(plan: &WrappingPlan) -> String {
    let names = fixed_wrapping_names(plan.op);
    expected_wrapping_body_with_names(
        plan,
        &names.function,
        &names.value,
        names.right.as_deref(),
        &names.bits,
        fixed_wrapping_trap(plan.op),
    )
}

/// design.md WrappingValidation「構造検査と負の対照」の構造検査（5.1/5.2）。全体の完全一致は
/// `all_44_wrapping_helper_bodies_match_the_designs_fixed_form` が既にpinしているため、ここでは
/// 本文の一致とは別に、守るべき不変条件だけを見る。
///
/// add・sub・mul・negは、`[head]` 演算が符号なし定数と `(u64)` 変換から始まること、`[u64]` Tの
/// 引数が必ず `(u64)` を経由すること、`[signed-cast]` 符号付きへの変換が範囲内の復元式の中にしか
/// ないこと、`[restoration]` 符号付きは復元式を持つこと。div・remは、`[division]` 除算が
/// あること、`[zero-check]` 除算の前にゼロ除数の検査があること、`[min-branch]` 符号付きは
/// 除算の前に `MIN / -1` の分岐があること。違反は種別の印つきで返し、生成器をpanicさせない。
fn check_wrapping_structure(body: &str, plan: &WrappingPlan) -> Result<(), String> {
    let (ty, unsigned_ty) = expected_type_names(plan.width, plan.signed);
    let (min, max) = signed_bounds(plan.width);
    let (value, rhs, bits) = (
        "cytlus_wrapping_value",
        "cytlus_wrapping_rhs",
        "cytlus_wrapping_bits",
    );
    // 署名行と閉じ括弧を除いた文の列。
    let statements: Vec<&str> = body.lines().skip(1).filter(|line| *line != "}").collect();
    let mut problems = Vec::new();

    if matches!(plan.op, WrappingOp::Div | WrappingOp::Rem) {
        let symbol = if plan.op == WrappingOp::Div { '/' } else { '%' };
        let division = format!("return ({ty})({value} {symbol} {rhs});");
        let zero_check = format!("if ({rhs} == 0) {{ cytlus_trap(); }}");
        let min_branch = format!("if ({value} == {min} && {rhs} == -1)");
        let division_at = body.find(&division);
        let precedes_division = |needle: &str| {
            body.find(needle)
                .zip(division_at)
                .is_some_and(|(at, end)| at < end)
        };
        if division_at.is_none() {
            problems.push(format!("[division] 除算 `{division}` が無い"));
        }
        if !precedes_division(&zero_check) {
            problems.push(format!("[zero-check] 除算の前に `{zero_check}` が無い"));
        }
        if plan.signed && !precedes_division(&min_branch) {
            problems.push(format!(
                "[min-branch] 除算の前に `{min_branch}` が無く、MIN / -1 が値で返らない"
            ));
        }
    } else {
        let lead = match plan.op {
            WrappingOp::Add | WrappingOp::Sub => "0u +",
            WrappingOp::Mul => "1u *",
            WrappingOp::Neg => "0u -",
            WrappingOp::Div | WrappingOp::Rem => unreachable!("上の分岐で処理済み"),
        };
        let head = format!("({unsigned_ty})({lead} (u64){value}");
        if !body.contains(&head) {
            problems.push(format!(
                "[head] 演算が符号なし定数と `(u64)` 変換から始まらない（`{head}` を含まない）"
            ));
        }

        let text = statements.join("\n");
        for name in [value, rhs] {
            for (at, _) in text.match_indices(name) {
                if !text[..at].ends_with("(u64)") {
                    problems.push(format!(
                        "[u64] 引数 `{name}` が `(u64)` を経由せずに使われている"
                    ));
                }
            }
        }

        let restoration = [
            format!("    if ({bits} <= ({unsigned_ty}){max}) {{ return ({ty}){bits}; }}"),
            format!("    return ({ty})({bits} - ({unsigned_ty}){max} - 1) + {min};"),
        ];
        for &line in &statements {
            let signed_cast = ["(i8)", "(i16)", "(i32)", "(i64)"]
                .iter()
                .any(|cast| line.contains(cast));
            if signed_cast && !restoration.iter().any(|allowed| allowed == line) {
                problems.push(format!(
                    "[signed-cast] 符号付きへの変換が復元式の外にある: `{line}`"
                ));
            }
        }
        if plan.signed {
            for line in &restoration {
                if !statements.contains(&line.as_str()) {
                    problems.push(format!("[restoration] 範囲内の復元式が無い: `{line}`"));
                }
            }
        }
    }

    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}

#[test]
fn all_44_wrapping_helper_bodies_match_the_designs_fixed_form() {
    for plan in all_wrapping_plans() {
        assert_eq!(
            wrapping_body(&plan),
            expected_wrapping_body(&plan),
            "{plan:?}"
        );
    }
}

#[test]
fn wrapping_helper_bodies_match_the_literal_fixed_forms() {
    // 組み立て関数を介さず、design.mdの固定形を文字列のまま置いた代表。
    let cases = [
        (
            wp(WrappingOp::Add, IntWidth::W8, true),
            concat!(
                "static inline i8 cytlus_wrapping_helper(i8 cytlus_wrapping_value, i8 cytlus_wrapping_rhs) {\n",
                "    u8 cytlus_wrapping_bits = (u8)(0u + (u64)cytlus_wrapping_value + (u64)cytlus_wrapping_rhs);\n",
                "    if (cytlus_wrapping_bits <= (u8)INT8_MAX) { return (i8)cytlus_wrapping_bits; }\n",
                "    return (i8)(cytlus_wrapping_bits - (u8)INT8_MAX - 1) + INT8_MIN;\n",
                "}"
            ),
        ),
        (
            wp(WrappingOp::Sub, IntWidth::W8, false),
            concat!(
                "static inline u8 cytlus_wrapping_helper(u8 cytlus_wrapping_value, u8 cytlus_wrapping_rhs) {\n",
                "    return (u8)(0u + (u64)cytlus_wrapping_value - (u64)cytlus_wrapping_rhs);\n",
                "}"
            ),
        ),
        (
            wp(WrappingOp::Mul, IntWidth::W16, false),
            concat!(
                "static inline u16 cytlus_wrapping_helper(u16 cytlus_wrapping_value, u16 cytlus_wrapping_rhs) {\n",
                "    return (u16)(1u * (u64)cytlus_wrapping_value * (u64)cytlus_wrapping_rhs);\n",
                "}"
            ),
        ),
        (
            wp(WrappingOp::Neg, IntWidth::W64, true),
            concat!(
                "static inline i64 cytlus_wrapping_helper(i64 cytlus_wrapping_value) {\n",
                "    u64 cytlus_wrapping_bits = (u64)(0u - (u64)cytlus_wrapping_value);\n",
                "    if (cytlus_wrapping_bits <= (u64)INT64_MAX) { return (i64)cytlus_wrapping_bits; }\n",
                "    return (i64)(cytlus_wrapping_bits - (u64)INT64_MAX - 1) + INT64_MIN;\n",
                "}"
            ),
        ),
        (
            wp(WrappingOp::Div, IntWidth::W32, true),
            concat!(
                "static inline i32 cytlus_wrapping_helper(i32 cytlus_wrapping_value, i32 cytlus_wrapping_rhs) {\n",
                "    if (cytlus_wrapping_rhs == 0) { cytlus_trap(); }\n",
                "    if (cytlus_wrapping_value == INT32_MIN && cytlus_wrapping_rhs == -1) { return cytlus_wrapping_value; }\n",
                "    return (i32)(cytlus_wrapping_value / cytlus_wrapping_rhs);\n",
                "}"
            ),
        ),
        (
            wp(WrappingOp::Rem, IntWidth::W16, true),
            concat!(
                "static inline i16 cytlus_wrapping_helper(i16 cytlus_wrapping_value, i16 cytlus_wrapping_rhs) {\n",
                "    if (cytlus_wrapping_rhs == 0) { cytlus_trap(); }\n",
                "    if (cytlus_wrapping_value == INT16_MIN && cytlus_wrapping_rhs == -1) { return 0; }\n",
                "    return (i16)(cytlus_wrapping_value % cytlus_wrapping_rhs);\n",
                "}"
            ),
        ),
        (
            wp(WrappingOp::Div, IntWidth::W8, false),
            concat!(
                "static inline u8 cytlus_wrapping_helper(u8 cytlus_wrapping_value, u8 cytlus_wrapping_rhs) {\n",
                "    if (cytlus_wrapping_rhs == 0) { cytlus_trap(); }\n",
                "    return (u8)(cytlus_wrapping_value / cytlus_wrapping_rhs);\n",
                "}"
            ),
        ),
    ];
    for (plan, literal) in cases {
        assert_eq!(wrapping_body(&plan), literal, "{plan:?}");
    }
}

#[test]
fn all_44_wrapping_helper_bodies_satisfy_the_structural_check() {
    for plan in all_wrapping_plans() {
        let body = wrapping_body(&plan);
        if let Err(problem) = check_wrapping_structure(&body, &plan) {
            panic!("{plan:?}: {problem}\n{body}");
        }
    }
}

#[test]
fn the_wrapping_generator_uses_only_the_supplied_names() {
    // 固定名 `cytlus_*` を使わない割当てでも、生成器は渡された名前だけを使い、識別子を発明しない。
    for plan in all_wrapping_plans() {
        let names = wrapping_names("f", "a", (plan.op != WrappingOp::Neg).then_some("b"), "t");
        let trap = matches!(plan.op, WrappingOp::Div | WrappingOp::Rem).then_some("tr");
        let body = wrapping::wrapping_helper(&plan, &names, trap);
        assert_eq!(
            body,
            expected_wrapping_body_with_names(&plan, "f", "a", names.right.as_deref(), "t", trap),
            "{plan:?}"
        );
        assert!(!body.contains("cytlus_"), "{plan:?}: {body}");

        if trap.is_none() {
            // 停止入口を渡されても、divとrem以外は使わない。
            assert_eq!(
                wrapping::wrapping_helper(&plan, &names, Some("tr")),
                body,
                "{plan:?}"
            );
        }
    }
}

#[test]
fn a_wrapping_body_missing_the_unsigned_forcing_constant_fails_exact_match_and_structure() {
    // 負の対照(a): 先頭の `0u +` / `1u *` / `0u -` を外した本文。`(u64)` 変換は残っている。
    let cases = [
        (
            wp(WrappingOp::Add, IntWidth::W8, true),
            concat!(
                "static inline i8 cytlus_wrapping_helper(i8 cytlus_wrapping_value, i8 cytlus_wrapping_rhs) {\n",
                "    u8 cytlus_wrapping_bits = (u8)((u64)cytlus_wrapping_value + (u64)cytlus_wrapping_rhs);\n",
                "    if (cytlus_wrapping_bits <= (u8)INT8_MAX) { return (i8)cytlus_wrapping_bits; }\n",
                "    return (i8)(cytlus_wrapping_bits - (u8)INT8_MAX - 1) + INT8_MIN;\n",
                "}"
            ),
        ),
        (
            wp(WrappingOp::Mul, IntWidth::W16, false),
            concat!(
                "static inline u16 cytlus_wrapping_helper(u16 cytlus_wrapping_value, u16 cytlus_wrapping_rhs) {\n",
                "    return (u16)((u64)cytlus_wrapping_value * (u64)cytlus_wrapping_rhs);\n",
                "}"
            ),
        ),
        (
            wp(WrappingOp::Neg, IntWidth::W32, true),
            concat!(
                "static inline i32 cytlus_wrapping_helper(i32 cytlus_wrapping_value) {\n",
                "    u32 cytlus_wrapping_bits = (u32)(-(u64)cytlus_wrapping_value);\n",
                "    if (cytlus_wrapping_bits <= (u32)INT32_MAX) { return (i32)cytlus_wrapping_bits; }\n",
                "    return (i32)(cytlus_wrapping_bits - (u32)INT32_MAX - 1) + INT32_MIN;\n",
                "}"
            ),
        ),
    ];
    for (plan, corrupted) in cases {
        assert_ne!(corrupted, expected_wrapping_body(&plan), "{plan:?}");
        let problem = check_wrapping_structure(corrupted, &plan)
            .expect_err("構造検査は失敗しなければならない");
        assert!(problem.contains("[head]"), "{plan:?}: {problem}");
        assert!(!problem.contains("[u64]"), "{plan:?}: {problem}");
    }
}

#[test]
fn a_wrapping_body_missing_u64_conversions_fails_exact_match_and_structure() {
    // 負の対照(b): `(u64)` 変換を外した本文。`0u +` が残るので、幅の狭い型の値テストは通りうる。
    let plan = wp(WrappingOp::Add, IntWidth::W8, true);
    let corrupted = concat!(
        "static inline i8 cytlus_wrapping_helper(i8 cytlus_wrapping_value, i8 cytlus_wrapping_rhs) {\n",
        "    u8 cytlus_wrapping_bits = (u8)(0u + cytlus_wrapping_value + cytlus_wrapping_rhs);\n",
        "    if (cytlus_wrapping_bits <= (u8)INT8_MAX) { return (i8)cytlus_wrapping_bits; }\n",
        "    return (i8)(cytlus_wrapping_bits - (u8)INT8_MAX - 1) + INT8_MIN;\n",
        "}"
    );
    assert_ne!(corrupted, expected_wrapping_body(&plan));
    let problem =
        check_wrapping_structure(corrupted, &plan).expect_err("構造検査は失敗しなければならない");
    assert!(problem.contains("[u64]"), "{problem}");
}

#[test]
fn a_signed_wrapping_division_body_without_the_min_branch_fails_exact_match_and_structure() {
    // 負の対照(c): `MIN / -1` の分岐を外した符号付きのdiv・rem本文。i8・i16では `int` で
    // 計算してTへ戻すため、処理系によっては値テストを通りうる。
    let cases = [
        (
            wp(WrappingOp::Div, IntWidth::W8, true),
            concat!(
                "static inline i8 cytlus_wrapping_helper(i8 cytlus_wrapping_value, i8 cytlus_wrapping_rhs) {\n",
                "    if (cytlus_wrapping_rhs == 0) { cytlus_trap(); }\n",
                "    return (i8)(cytlus_wrapping_value / cytlus_wrapping_rhs);\n",
                "}"
            ),
        ),
        (
            wp(WrappingOp::Rem, IntWidth::W64, true),
            concat!(
                "static inline i64 cytlus_wrapping_helper(i64 cytlus_wrapping_value, i64 cytlus_wrapping_rhs) {\n",
                "    if (cytlus_wrapping_rhs == 0) { cytlus_trap(); }\n",
                "    return (i64)(cytlus_wrapping_value % cytlus_wrapping_rhs);\n",
                "}"
            ),
        ),
    ];
    for (plan, corrupted) in cases {
        assert_ne!(corrupted, expected_wrapping_body(&plan), "{plan:?}");
        let problem = check_wrapping_structure(corrupted, &plan)
            .expect_err("構造検査は失敗しなければならない");
        assert!(problem.contains("[min-branch]"), "{plan:?}: {problem}");
    }
}

const ARRAY_BOUNDARY_SOURCE: &str = concat!(
    "struct Point { x: i32 }\n",
    "struct Box { values: [i32; 3] }\n",
    "fn sum(xs: [i32; 3]) -> i32 { return xs[0]; }\n",
    "fn take(xs: [i32; 2]) -> i32 { return xs[1]; }\n",
    "fn make() -> [i32; 2] { return [1, 2]; }\n",
    "fn forward(xs: [i32; 2]) -> [i32; 2] { return xs; }\n",
    "fn again() -> [i32; 2] { return make(); }\n",
    "fn rows(m: [[i32; 2]; 2]) -> [[i32; 2]; 2] { return m; }\n",
    "fn grid() -> [[i32; 2]; 2] { return [[1, 2], [3, 4]]; }\n",
    "fn points() -> [Point; 2] { return [Point { x: 1 }, Point { x: 2 }]; }\n",
    "fn from_place(xs: [i32; 3], m: [[i32; 2]; 2], b: Box) -> i32 {\n",
    "    return sum(xs) + sum(b.values) + sum([1, 2, 3]) + take(m[0]) + take(make());\n",
    "}\n",
    "fn nested(row: [i32; 2]) -> [[i32; 2]; 2] { return rows([[1, 2], row]); }\n",
    "fn binding() -> i32 { let v: [i32; 2] = make(); return v[0]; }\n",
    "fn reads() -> i32 { return make()[0] + grid()[1][0] + points()[0].x; }\n",
    "fn composed() -> i32 { return sum([make()[0], 1, 2]); }\n",
    "fn main() -> i32 {\n",
    "    let b: Box = Box { values: [1, 2, 3] };\n",
    "    let a: i32 = from_place([1, 2, 3], [[1, 2], [3, 4]], b);\n",
    "    let n: [[i32; 2]; 2] = nested([1, 2]);\n",
    "    let f: [i32; 2] = forward([1, 2]);\n",
    "    let g: [i32; 2] = again();\n",
    "    return a + binding() + reads() + composed();\n",
    "}\n",
);

fn line_with<'a>(output: &'a str, needle: &str) -> &'a str {
    output
        .lines()
        .find(|line| line.contains(needle))
        .unwrap_or_else(|| panic!("no line contains {needle:?}:\n{output}"))
}

fn slot_before<'a>(line: &'a str, element: &str) -> &'a str {
    let end = line
        .find(element)
        .unwrap_or_else(|| panic!("{element:?} missing in {line}"));
    let start = line[..end]
        .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .map_or(0, |i| i + 1);
    &line[start..end]
}

#[test]
fn array_signatures_use_wrapper_values_without_array_declarators() {
    let output = generate_ok(ARRAY_BOUNDARY_SOURCE);

    for expected in [
        "i32 sum(cytlus_array_i32_3 xs)",
        "cytlus_array_i32_2 make(void)",
        "cytlus_array_i32_2 forward(cytlus_array_i32_2 xs)",
        "cytlus_array_i32_2x2 rows(cytlus_array_i32_2x2 m)",
        "cytlus_array_i32_2x2 grid(void)",
    ] {
        assert!(output.contains(expected), "missing {expected}:\n{output}");
    }
    for line in output
        .lines()
        .filter(|l| !l.starts_with(' ') && l.contains('('))
    {
        assert!(!line.contains('['), "array declarator in signature: {line}");
    }
}

#[test]
fn array_places_and_call_results_are_passed_and_returned_as_plain_expressions() {
    let output = generate_ok(ARRAY_BOUNDARY_SOURCE);

    assert!(output.contains("sum(xs)"), "{output}");
    assert!(output.contains("sum(b.values)"), "{output}");
    assert!(output.contains("take(m.cytlus_items[0])"), "{output}");
    assert!(output.contains("take(make())"), "{output}");
    assert!(output.contains("return xs;"), "{output}");
    assert!(output.contains("return make();"), "{output}");
    assert!(
        output.contains("const cytlus_array_i32_2 v = make();"),
        "{output}"
    );
}

#[test]
fn a_value_position_array_literal_is_assembled_in_one_shared_slot() {
    let output = generate_ok(ARRAY_BOUNDARY_SOURCE);

    let line = line_with(&output, "sum((");
    let slot = slot_before(line, ".cytlus_items[0] = 1, ");
    assert!(
        line.contains(&format!(
            "sum(({slot}.cytlus_items[0] = 1, {slot}.cytlus_items[1] = 2, {slot}.cytlus_items[2] = 3, {slot}))"
        )),
        "argument comma must be parenthesized:\n{line}"
    );

    let line = output
        .lines()
        .map(str::trim)
        .find(|l| {
            l.starts_with("return ") && l.contains(".cytlus_items[0] = 1, ") && !l.contains("sum(")
        })
        .unwrap_or_else(|| panic!("no literal return:\n{output}"));
    let slot = slot_before(line, ".cytlus_items[0] = 1, ");
    assert_eq!(
        line,
        format!("return {slot}.cytlus_items[0] = 1, {slot}.cytlus_items[1] = 2, {slot};")
    );
}

#[test]
fn a_nested_array_literal_argument_assembles_each_row_in_place() {
    let output = generate_ok(ARRAY_BOUNDARY_SOURCE);

    let line = line_with(&output, "rows((");
    let slot = slot_before(line, ".cytlus_items[0].cytlus_items[0] = 1");
    assert!(
        line.contains(&format!(
            "rows(({slot}.cytlus_items[0].cytlus_items[0] = 1, {slot}.cytlus_items[0].cytlus_items[1] = 2, {slot}.cytlus_items[1] = row, {slot}))"
        )),
        "{line}"
    );
}

#[test]
fn array_returning_calls_are_read_through_a_value_slot_once() {
    let output = generate_ok(ARRAY_BOUNDARY_SOURCE);

    for (call, access) in [
        ("make()", ".cytlus_items[0]"),
        ("grid()", ".cytlus_items[1].cytlus_items[0]"),
        ("points()", ".cytlus_items[0].x"),
    ] {
        let line = line_with(&output, &format!("= {call}, "));
        assert_eq!(line.matches(call).count(), 1, "{line}");
        let slot = slot_before(line, &format!(" = {call}, "));
        assert!(
            line.contains(&format!("({slot} = {call}, {slot}{access})")),
            "{line}"
        );
        assert!(!output.contains(&format!("{call}.")), "{output}");
    }
}

#[test]
fn an_array_literal_element_keeps_its_call_result_chain_and_evaluates_once() {
    let output = generate_ok(ARRAY_BOUNDARY_SOURCE);

    let line = output
        .lines()
        .find(|l| l.contains("sum((") && l.contains(" = make(), "))
        .unwrap_or_else(|| panic!("no composed call:\n{output}"));
    assert_eq!(line.matches("make()").count(), 1, "{line}");
    let temp = slot_before(line, " = make(), ");
    let slot = slot_before(line, ".cytlus_items[0] = (");
    assert!(
        line.contains(&format!(
            "sum(({slot}.cytlus_items[0] = ({temp} = make(), {temp}.cytlus_items[0]), {slot}.cytlus_items[1] = 1, {slot}.cytlus_items[2] = 2, {slot}))"
        )),
        "{line}"
    );
}

fn ledger_fixture() -> crate::ast::Program {
    let source = "fn a() -> i32 { return 1; } fn b() -> i32 { return 2; } fn take(x: i32, y: i32) {} #[export] fn run() { take(a(), b()); }";
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    program
}

#[test]
#[should_panic(expected = "was never rendered")]
fn plan_ledger_rejects_a_plan_that_was_never_rendered() {
    let program = ledger_fixture();
    let validated = validate_program(&program).expect("fixture must validate");
    // 生成せずに検査すると、計画付きの引数が1つも描画されていない。
    CodeGenerator::new(&validated)
        .plan_ledger
        .assert_all_rendered(&validated);
}

#[test]
#[should_panic(expected = "was rendered twice")]
fn plan_ledger_rejects_a_plan_that_was_rendered_twice() {
    let program = ledger_fixture();
    let validated = validate_program(&program).expect("fixture must validate");
    let (site, kind) = validated
        .evaluation_plan_sites()
        .next()
        .expect("fixture must carry an ordering plan");
    let generator = CodeGenerator::new(&validated);
    generator.plan_ledger.record(
        crate::types::BodyId::Function(crate::types::BodyOwner::Concrete(
            validated.source_function_at(site).unwrap(),
        )),
        site,
        kind,
    );
    generator.plan_ledger.record(
        crate::types::BodyId::Function(crate::types::BodyOwner::Concrete(
            validated.source_function_at(site).unwrap(),
        )),
        site,
        kind,
    );
}

#[test]
fn plan_ledger_accepts_a_complete_generation() {
    let program = ledger_fixture();
    let validated = validate_program(&program).expect("fixture must validate");
    assert!(validated.evaluation_plan_sites().next().is_some());
    CodeGenerator::new(&validated).generate();
}

#[test]
fn a_saved_bounds_checked_index_keeps_the_check_result_type() {
    let source = concat!(
        "extern \"C\" fn first() -> i32;\n",
        "extern \"C\" fn second() -> i32;\n",
        "fn main() -> i32 {\n",
        "    let grid: [[i32; 2]; 2] = [[1, 2], [3, 42]];\n",
        "    return grid[first()][second()];\n",
        "}\n",
    );
    let output = generate_ok(source);
    let line = output
        .lines()
        .find(|line| line.contains("= cytlus_index_i64(first(), 2u)"))
        .unwrap_or_else(|| panic!("{output}"));
    let temp = line
        .split(" = cytlus_index_i64(first(), 2u)")
        .next()
        .and_then(|prefix| prefix.rsplit(['(', ' ']).next())
        .unwrap_or_else(|| panic!("{line}"));
    assert!(output.contains(&format!("u64 {temp};")), "{output}");
}

#[test]
fn deep_mixed_logical_expression_preserves_both_short_circuit_paths() {
    let opens = "true && (false || (".repeat(2047);
    let closes = ")".repeat(4096);
    let source = format!(
        "extern \"C\" fn c_flag(id: i32, flag: bool) -> bool;
         extern \"C\" fn c_observed() -> i32;
         fn route(left: bool, middle: bool) -> bool {{
             return c_flag(1, left) && (c_flag(2, middle) || ({opens}c_flag(3, true){closes};
         }}
         fn main() -> i32 {{
             if route(false, false) {{ return 1; }}
             if !route(true, true) {{ return 2; }}
             if !route(true, false) {{ return 3; }}
             if c_observed() == 112123 {{ return 42; }}
             return 4;
         }}"
    );
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let mut c = crate::compile_with_profile(
            crate::CompileInput {
                source_name: "main.cyt",
                source: &source,
            },
            profile,
        )
        .unwrap();
        c.push_str(
            "
static int32_t observed;
bool c_flag(int32_t id, bool flag) { observed = 10 * observed + id; return flag; }
int32_t c_observed(void) { return observed; }
",
        );
        crate::test_c_runner::run_c(&c, 42);
    }
}
