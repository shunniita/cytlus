use super::{all_wrapping_plans, arith, fixed_wrapping_names, i, signed_bounds, unsigned_max};
use crate::cnames::{BitwiseHelperNames, WrappingHelperNames, integer_name};
use crate::codegen::{bitwise, checked_helper, integer_bits, wrapping};
use crate::creserved;
use crate::types::{BitwiseOp, BitwisePlan, CheckedOp, IntWidth, WrappingOp, WrappingPlan};

struct HarnessRow {
    ty: String,
    call: String,
    expect_trap: bool,
    expected: Option<String>,
}

fn arith_row(ty: &str, call: String, expected: Option<&str>) -> HarnessRow {
    HarnessRow {
        ty: ty.to_string(),
        call,
        expect_trap: expected.is_none(),
        expected: expected.map(str::to_string),
    }
}

fn op_slug(op: CheckedOp) -> &'static str {
    match op {
        CheckedOp::Add => "add",
        CheckedOp::Sub => "sub",
        CheckedOp::Mul => "mul",
        CheckedOp::Div => "div",
        CheckedOp::Rem => "rem",
        CheckedOp::Shl => "shl",
        CheckedOp::Shr => "shr",
        CheckedOp::Neg => "neg",
    }
}

/// 60通りの検査付きヘルパ（7二項演算×8型と単項マイナス×4符号付き型）、32通りの
/// 非停止bitwiseヘルパ（And/Or/Xor/Not×8型）、44通りの折り返しヘルパ（add/sub/mul/div/rem×8型と
/// neg×4符号付き型）、各ヘルパの代表値・境界値を並べた行の表、および8bit全入力対の
/// 集約検査関数の本体を組み立てます。
///
/// 境界の被演算子は基本的に `<stdint.h>` の限界マクロとその場のC定数式（`MAX - 1` の類）
/// で表します。`MIN` を裸の10進リテラルへ書き下すと最上位ビットの解釈が処理系ごとに
/// 割れるためです。ただし乗算の「境界の外」2行だけはRust側の`i128`で値を計算します。
/// `MAX + 1` をCの定数式として書くと、その式自体がオペランドの型で桁あふれます
/// （符号付きは未定義動作、符号なしは0へ折り返って別の値になり、どちらも意図した
/// 境界値を作れません）。桁あふれるのは「Cの式としてのMAX+1」であって、埋め込む
/// 最終的な値そのものは型の範囲に収まる正当な被演算子です。
fn build_arith_harness() -> (Vec<String>, Vec<String>, Vec<HarnessRow>) {
    let mut helpers = Vec::new();
    let mut rows = Vec::new();

    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        for signed in [true, false] {
            let ty = integer_name(&i(width, signed));
            let max = if signed {
                signed_bounds(width).1
            } else {
                unsigned_max(width)
            };
            let min = if signed {
                Some(signed_bounds(width).0)
            } else {
                None
            };

            for op in [
                CheckedOp::Add,
                CheckedOp::Sub,
                CheckedOp::Mul,
                CheckedOp::Div,
                CheckedOp::Rem,
                CheckedOp::Shl,
                CheckedOp::Shr,
            ] {
                let name = format!("test_{}_{ty}", op_slug(op));
                helpers.push(checked_helper(
                    &arith(op, i(width, signed)),
                    &name,
                    "cytlus_test_trap",
                ));

                match op {
                    CheckedOp::Add => {
                        rows.push(arith_row(&ty, format!("{name}({max} - 1, 1)"), Some(max)));
                        rows.push(arith_row(&ty, format!("{name}({max}, 1)"), None));
                        if let Some(min) = min {
                            rows.push(arith_row(&ty, format!("{name}({min}, -1)"), None));
                        }
                    }
                    CheckedOp::Sub => {
                        if let Some(min) = min {
                            rows.push(arith_row(&ty, format!("{name}({min} + 1, 1)"), Some(min)));
                            rows.push(arith_row(&ty, format!("{name}({min}, 1)"), None));
                            rows.push(arith_row(&ty, format!("{name}({max}, -1)"), None));
                        } else {
                            rows.push(arith_row(&ty, format!("{name}(1, 1)"), Some("0")));
                            rows.push(arith_row(&ty, format!("{name}(0, 1)"), None));
                        }
                    }
                    CheckedOp::Mul => {
                        let bits = integer_bits(&i(width, signed));
                        let expected_inside = format!("{max} - 1");
                        rows.push(arith_row(
                            &ty,
                            format!("{name}(2, (({max} - 1) / 2))"),
                            Some(&expected_inside),
                        ));

                        let upper_half: i128 = if signed {
                            1i128 << (bits - 2)
                        } else {
                            1i128 << (bits - 1)
                        };
                        let upper_half_literal = if signed {
                            upper_half.to_string()
                        } else {
                            format!("{upper_half}u")
                        };
                        rows.push(arith_row(
                            &ty,
                            format!("{name}(2, {upper_half_literal})"),
                            None,
                        ));

                        if let Some(min) = min {
                            let below_min: i128 = -((1i128 << (bits - 1)) + 1);
                            let factor = below_min / 3;
                            rows.push(arith_row(&ty, format!("{name}({factor}, 3)"), None));

                            let negative_max = format!("-({max})");
                            rows.push(arith_row(&ty, format!("{name}({min}, -1)"), None));
                            rows.push(arith_row(
                                &ty,
                                format!("{name}({max}, -1)"),
                                Some(&negative_max),
                            ));
                            rows.push(arith_row(&ty, format!("{name}(2, {min})"), None));
                            rows.push(arith_row(
                                &ty,
                                format!("{name}(-1, {max})"),
                                Some(&negative_max),
                            ));
                            rows.push(arith_row(&ty, format!("{name}(-1, {min})"), None));
                            rows.push(arith_row(&ty, format!("{name}(-1, -({max}))"), Some(max)));
                            rows.push(arith_row(&ty, format!("{name}(0, {min})"), Some("0")));
                        }
                    }
                    CheckedOp::Div | CheckedOp::Rem => {
                        let expected_ok = if matches!(op, CheckedOp::Div) {
                            max
                        } else {
                            "0"
                        };
                        if let Some(min) = min {
                            rows.push(arith_row(
                                &ty,
                                format!("{name}({min} + 1, -1)"),
                                Some(expected_ok),
                            ));
                            rows.push(arith_row(&ty, format!("{name}({min}, -1)"), None));
                        } else {
                            rows.push(arith_row(
                                &ty,
                                format!("{name}({max}, 1)"),
                                Some(expected_ok),
                            ));
                        }
                        rows.push(arith_row(&ty, format!("{name}(1, 0)"), None));
                    }
                    CheckedOp::Shl => {
                        let bits = integer_bits(&i(width, signed));
                        if let Some(min) = min {
                            let positive_half = format!("{max} / 2 + 1");
                            rows.push(arith_row(
                                &ty,
                                format!("{name}(1, {})", bits - 1),
                                Some(min),
                            ));
                            rows.push(arith_row(
                                &ty,
                                format!("{name}(-3, {})", bits - 2),
                                Some(&positive_half),
                            ));
                            rows.push(arith_row(
                                &ty,
                                format!("{name}(-7, {})", bits - 1),
                                Some(min),
                            ));
                            rows.push(arith_row(&ty, format!("{name}(-1, 2)"), Some("-4")));
                            rows.push(arith_row(&ty, format!("{name}({min}, 0)"), Some(min)));
                            rows.push(arith_row(&ty, format!("{name}({max}, 1)"), Some("-2")));
                            rows.push(arith_row(&ty, format!("{name}(1, {bits})"), None));
                            rows.push(arith_row(&ty, format!("{name}(1, -1)"), None));
                        } else {
                            let top_bit = format!("{max} / 2 + 1");
                            let max_minus_one = format!("{max} - 1");
                            rows.push(arith_row(
                                &ty,
                                format!("{name}(1, {})", bits - 1),
                                Some(&top_bit),
                            ));
                            rows.push(arith_row(
                                &ty,
                                format!("{name}(3, {})", bits - 1),
                                Some(&top_bit),
                            ));
                            rows.push(arith_row(
                                &ty,
                                format!("{name}({max}, 1)"),
                                Some(&max_minus_one),
                            ));
                            rows.push(arith_row(&ty, format!("{name}(1, {bits})"), None));
                        }
                    }
                    CheckedOp::Shr => {
                        let bits = integer_bits(&i(width, signed));
                        if let Some(min) = min {
                            rows.push(arith_row(&ty, format!("{name}(-1, 1)"), Some("-1")));
                            rows.push(arith_row(&ty, format!("{name}(-8, 1)"), Some("-4")));
                            rows.push(arith_row(&ty, format!("{name}(-7, 1)"), Some("-4")));
                            rows.push(arith_row(
                                &ty,
                                format!("{name}({min}, {})", bits - 1),
                                Some("-1"),
                            ));
                            rows.push(arith_row(
                                &ty,
                                format!("{name}({max}, {})", bits - 1),
                                Some("0"),
                            ));
                            rows.push(arith_row(&ty, format!("{name}(1, {bits})"), None));
                            rows.push(arith_row(&ty, format!("{name}(1, -1)"), None));
                        } else {
                            rows.push(arith_row(
                                &ty,
                                format!("{name}({max}, {})", bits - 1),
                                Some("1"),
                            ));
                            rows.push(arith_row(&ty, format!("{name}(1, {bits})"), None));
                        }
                    }
                    CheckedOp::Neg => unreachable!("Neg は単項専用のループで扱う"),
                }
            }
        }
    }

    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        let ty = integer_name(&i(width, true));
        let (min, max) = signed_bounds(width);
        let name = format!("test_neg_{ty}");
        helpers.push(checked_helper(
            &arith(CheckedOp::Neg, i(width, true)),
            &name,
            "cytlus_test_trap",
        ));
        rows.push(arith_row(&ty, format!("{name}({min} + 1)"), Some(max)));
        rows.push(arith_row(&ty, format!("{name}({min})"), None));
    }

    let (bitwise_helpers, mut aggregates, bitwise_rows) = build_bitwise_harness_additions();
    helpers.extend(bitwise_helpers);
    rows.extend(bitwise_rows);

    let (wrapping_helpers, wrapping_aggregates, wrapping_rows) = build_wrapping_harness_additions();
    helpers.extend(wrapping_helpers);
    aggregates.extend(wrapping_aggregates);
    rows.extend(wrapping_rows);

    (helpers, aggregates, rows)
}

// --- bitwise harness の値検査（32 helper + 8bit集約） ---
//
// 期待値は `bitwise_helper` の符号復元式（cast＋範囲内オフセット分岐）を一切複製しない
// 独立したオラクルから作ります。Wビットのパターンへ正規化してから演算し、符号付きは
// 法2^Wの数学的な符号拡張だけで値へ戻します。

/// 符号付きは法2^Wの符号拡張で、符号なしはそのままパターンを値として返します。
fn bitwise_pattern_to_value(bits: u32, signed: bool, pattern: u128) -> i128 {
    if signed {
        let sign_bit = 1u128 << (bits - 1);
        if pattern & sign_bit != 0 {
            pattern as i128 - (1i128 << bits)
        } else {
            pattern as i128
        }
    } else {
        pattern as i128
    }
}

/// design.mdのHelper節が使うcast＋範囲内オフセットの分岐を経由しない、独立した値オラクル。
fn bitwise_oracle(
    op: BitwiseOp,
    width: IntWidth,
    signed: bool,
    lhs: i128,
    rhs: Option<i128>,
) -> i128 {
    let bits = integer_bits(&i(width, signed));
    let mask: u128 = (1u128 << bits) - 1;
    let lhs_pattern = (lhs as u128) & mask;
    let pattern = match op {
        BitwiseOp::Not => {
            assert!(rhs.is_none(), "Not は右オペランドを持たない");
            (!lhs_pattern) & mask
        }
        BitwiseOp::And => lhs_pattern & ((rhs.expect("Andは右オペランドを持つ") as u128) & mask),
        BitwiseOp::Or => lhs_pattern | ((rhs.expect("Orは右オペランドを持つ") as u128) & mask),
        BitwiseOp::Xor => lhs_pattern ^ ((rhs.expect("Xorは右オペランドを持つ") as u128) & mask),
    };
    bitwise_pattern_to_value(bits, signed, pattern)
}

pub(super) fn bitwise_oracle_matches_requirement_3_value_table() {
    // requirements.md Requirement 3 の値の表。
    assert_eq!(
        bitwise_oracle(BitwiseOp::Not, IntWidth::W8, false, 3, None),
        252
    );
    assert_eq!(
        bitwise_oracle(BitwiseOp::Not, IntWidth::W8, false, 0, None),
        255
    );
    assert_eq!(
        bitwise_oracle(BitwiseOp::Not, IntWidth::W32, true, 0, None),
        -1
    );
    assert_eq!(
        bitwise_oracle(BitwiseOp::Not, IntWidth::W8, true, -128, None),
        127
    );
    assert_eq!(
        bitwise_oracle(BitwiseOp::Not, IntWidth::W8, true, -1, None),
        0
    );
    assert_eq!(
        bitwise_oracle(BitwiseOp::And, IntWidth::W32, true, -1, Some(255)),
        255
    );
    assert_eq!(
        bitwise_oracle(BitwiseOp::And, IntWidth::W8, true, -1, Some(-2)),
        -2
    );
    assert_eq!(
        bitwise_oracle(BitwiseOp::Xor, IntWidth::W8, true, -128, Some(127)),
        -1
    );

    // Requirement 2 criterion 14: `~0i32 & 255` は255。
    let not_zero_i32 = bitwise_oracle(BitwiseOp::Not, IntWidth::W32, true, 0, None);
    assert_eq!(
        bitwise_oracle(BitwiseOp::And, IntWidth::W32, true, not_zero_i32, Some(255)),
        255
    );
}

type NativeBinaryOp<T> = (BitwiseOp, fn(T, T) -> T);

pub(super) fn bitwise_oracle_matches_rust_native_operators_for_all_8bit_pairs() {
    let binary_ops_u8: [NativeBinaryOp<u8>; 3] = [
        (BitwiseOp::And, |a, b| a & b),
        (BitwiseOp::Or, |a, b| a | b),
        (BitwiseOp::Xor, |a, b| a ^ b),
    ];
    for a in 0u8..=255 {
        assert_eq!(
            bitwise_oracle(BitwiseOp::Not, IntWidth::W8, false, a as i128, None),
            i128::from(!a),
            "u8 not {a}"
        );
        for b in 0u8..=255 {
            for (op, native) in binary_ops_u8 {
                assert_eq!(
                    bitwise_oracle(op, IntWidth::W8, false, a as i128, Some(b as i128)),
                    i128::from(native(a, b)),
                    "u8 {op:?} {a} {b}"
                );
            }
        }
    }

    let binary_ops_i8: [NativeBinaryOp<i8>; 3] = [
        (BitwiseOp::And, |a, b| a & b),
        (BitwiseOp::Or, |a, b| a | b),
        (BitwiseOp::Xor, |a, b| a ^ b),
    ];
    for a in i8::MIN..=i8::MAX {
        assert_eq!(
            bitwise_oracle(BitwiseOp::Not, IntWidth::W8, true, a as i128, None),
            i128::from(!a),
            "i8 not {a}"
        );
        for b in i8::MIN..=i8::MAX {
            for (op, native) in binary_ops_i8 {
                assert_eq!(
                    bitwise_oracle(op, IntWidth::W8, true, a as i128, Some(b as i128)),
                    i128::from(native(a, b)),
                    "i8 {op:?} {a} {b}"
                );
            }
        }
    }
}

/// 32組共通の代表・境界値。ゼロ・全1・最小値(符号なしは符号bit単独)・符号付き最大値・
/// 交互bit2種(0x55.. とその補数)。符号なしの最大値は全1と同じ値になるため別枠を持たない。
fn bitwise_boundary_values(width: IntWidth, signed: bool) -> Vec<i128> {
    let bits = integer_bits(&i(width, signed));
    let mask: u128 = (1u128 << bits) - 1;
    let mut alt_55_pattern: u128 = 0;
    for bit in (0..bits).step_by(2) {
        alt_55_pattern |= 1u128 << bit;
    }
    let alt_aa_pattern = alt_55_pattern ^ mask;
    let alt_55 = bitwise_pattern_to_value(bits, signed, alt_55_pattern);
    let alt_aa = bitwise_pattern_to_value(bits, signed, alt_aa_pattern);

    if signed {
        let min = -(1i128 << (bits - 1));
        let max = (1i128 << (bits - 1)) - 1;
        vec![0, -1, min, max, alt_55, alt_aa]
    } else {
        let sign_bit_pattern = 1u128 << (bits - 1);
        let sign_bit = bitwise_pattern_to_value(bits, false, sign_bit_pattern);
        let all_ones = bitwise_pattern_to_value(bits, false, mask);
        vec![0, all_ones, sign_bit, alt_55, alt_aa]
    }
}

/// 値を生成Cの被演算子・期待値として安全な綴りへ写します。符号付きの最小値・最大値、
/// 符号なしの全1・符号bit単独は既存の限界マクロの綴り(`signed_bounds`/`unsigned_max`)を
/// 再利用します。それ以外(ゼロ・-1・交互bit値)は裸の10進定数で表します(符号なしは`u`接尾辞
/// で型を固定し、処理系ごとの既定型選択に依存させません)。
fn bitwise_value_spelling(width: IntWidth, signed: bool, value: i128) -> String {
    let bits = integer_bits(&i(width, signed));
    if signed {
        let (min_macro, max_macro) = signed_bounds(width);
        let min = -(1i128 << (bits - 1));
        let max = (1i128 << (bits - 1)) - 1;
        if value == min {
            return min_macro.to_string();
        }
        if value == max {
            return max_macro.to_string();
        }
        value.to_string()
    } else {
        let max_macro = unsigned_max(width);
        let all_ones = (1i128 << bits) - 1;
        let sign_bit = 1i128 << (bits - 1);
        if value == all_ones {
            return max_macro.to_string();
        }
        if value == 0 {
            return "0".to_string();
        }
        if value == sign_bit {
            return format!("{max_macro} / 2 + 1");
        }
        format!("{value}u")
    }
}

fn bitwise_op_slug(op: BitwiseOp) -> &'static str {
    match op {
        BitwiseOp::And => "and",
        BitwiseOp::Or => "or",
        BitwiseOp::Xor => "xor",
        BitwiseOp::Not => "not",
    }
}

fn bitwise_arith_helper_name(op: BitwiseOp, ty: &str) -> String {
    format!("cytlus_bitwise_{}_{ty}", bitwise_op_slug(op))
}

/// 定数配列の初期化子を32要素ずつ改行して描画します。
fn bitwise_render_table(ty: &str, name: &str, len: usize, entries: &[String]) -> String {
    let mut body = String::new();
    for chunk in entries.chunks(32) {
        body.push_str("    ");
        body.push_str(&chunk.join(", "));
        body.push_str(",\n");
    }
    format!("static const {ty} {name}[{len}] = {{\n{body}}};\n")
}

/// arity 1(Not)/2(And・Or・Xor)共通のu8ビットパターン期待値表を、独立オラクル`bitwise_oracle`
/// (常に符号なしで評価)から直接埋め込みます。int8_tは正確な2の補数表現なので、この1個の表を
/// i8/u8両方の集約検査が`(u8)actual`によるパターン一致比較で共有できます
/// (design.md BitwiseValidation「Helper値検査」)。
fn bitwise_aggregate_expected_table(op: BitwiseOp) -> (String, String) {
    let table_name = format!("bitwise_expected_{}", bitwise_op_slug(op));
    let entries: Vec<String> = if op == BitwiseOp::Not {
        (0u128..256)
            .map(|byte_a| bitwise_oracle(op, IntWidth::W8, false, byte_a as i128, None).to_string())
            .collect()
    } else {
        (0u128..256)
            .flat_map(|byte_a| {
                (0u128..256).map(move |byte_b| {
                    bitwise_oracle(
                        op,
                        IntWidth::W8,
                        false,
                        byte_a as i128,
                        Some(byte_b as i128),
                    )
                    .to_string()
                })
            })
            .collect()
    };
    let len = entries.len();
    let source = bitwise_render_table("u8", &table_name, len, &entries);
    (table_name, source)
}

/// arity 1(Not)/2(And・Or・Xor)共通の8bit全入力(対)集約検査関数を作ります。符号付きは
/// `int`ループ(-128..=127)で実引数・添字を組み立てます(別途のバイトパターン→i8復元表を
/// 経由しません)。`static inline`を付けないためhelper数には数えられません。
fn bitwise_aggregate_check(op: BitwiseOp, signed: bool, table_name: &str) -> (String, String) {
    let ty = if signed { "i8" } else { "u8" };
    let helper_name = bitwise_arith_helper_name(op, ty);
    let check_name = format!("bitwise_aggregate_check_{}_{ty}", bitwise_op_slug(op));

    let (loop_ty, lo, hi) = if signed {
        ("int", "-128", "127")
    } else {
        ("unsigned", "0", "255")
    };
    let arg = |var: &str| format!("({ty})({var})");
    let idx = |var: &str| format!("(u8)({var})");

    let source = if op == BitwiseOp::Not {
        format!(
            concat!(
                "static int {check_name}(void) {{\n",
                "    for ({loop_ty} a = {lo}; a <= {hi}; a++) {{\n",
                "        u8 expected = {table_name}[{idx_a}];\n",
                "        {ty} actual = {helper_name}({arg_a});\n",
                "        if ((u8)actual != expected) {{ return 1; }}\n",
                "    }}\n",
                "    return 0;\n",
                "}}"
            ),
            check_name = check_name,
            loop_ty = loop_ty,
            lo = lo,
            hi = hi,
            table_name = table_name,
            idx_a = idx("a"),
            ty = ty,
            helper_name = helper_name,
            arg_a = arg("a"),
        )
    } else {
        format!(
            concat!(
                "static int {check_name}(void) {{\n",
                "    for ({loop_ty} a = {lo}; a <= {hi}; a++) {{\n",
                "        for ({loop_ty} b = {lo}; b <= {hi}; b++) {{\n",
                "            u8 expected = {table_name}[{idx_a} * 256u + {idx_b}];\n",
                "            {ty} actual = {helper_name}({arg_a}, {arg_b});\n",
                "            if ((u8)actual != expected) {{ return 1; }}\n",
                "        }}\n",
                "    }}\n",
                "    return 0;\n",
                "}}"
            ),
            check_name = check_name,
            loop_ty = loop_ty,
            lo = lo,
            hi = hi,
            table_name = table_name,
            idx_a = idx("a"),
            idx_b = idx("b"),
            ty = ty,
            helper_name = helper_name,
            arg_a = arg("a"),
            arg_b = arg("b"),
        )
    };
    (check_name, source)
}

/// 32通りのbitwiseヘルパ本体、代表値・境界値行、そして8bit(i8/u8)だけに追加する
/// 全入力対の集約検査関数を組み立てます。既存60組と異なりbitwiseは停止しないため、
/// 行はすべて非停止です。
fn build_bitwise_harness_additions() -> (Vec<String>, Vec<String>, Vec<HarnessRow>) {
    let mut helpers = Vec::new();
    let mut rows = Vec::new();
    let mut aggregates = Vec::new();

    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        for signed in [true, false] {
            let ty = integer_name(&i(width, signed));
            let operands = bitwise_boundary_values(width, signed);

            for op in [
                BitwiseOp::And,
                BitwiseOp::Or,
                BitwiseOp::Xor,
                BitwiseOp::Not,
            ] {
                let name = bitwise_arith_helper_name(op, &ty);
                let right = if op == BitwiseOp::Not {
                    None
                } else {
                    Some("cytlus_rhs".to_string())
                };
                let names = BitwiseHelperNames {
                    function: name.clone(),
                    value: "cytlus_value".to_string(),
                    right,
                    bits: "cytlus_bits".to_string(),
                };
                helpers.push(bitwise::bitwise_helper(
                    &BitwisePlan { op, width, signed },
                    &names,
                ));

                if op == BitwiseOp::Not {
                    for &value in &operands {
                        let lhs = bitwise_value_spelling(width, signed, value);
                        let expected = bitwise_oracle(op, width, signed, value, None);
                        let expected_spelling = bitwise_value_spelling(width, signed, expected);
                        rows.push(arith_row(
                            &ty,
                            format!("{name}({lhs})"),
                            Some(&expected_spelling),
                        ));
                    }
                } else {
                    // 8bitは集約検査が全入力対を覆う。runnerは1行1プロセスなので、直接行は
                    // 各境界値を左右に1回ずつ通すだけにして起動数を抑える。
                    let pairs: Vec<(i128, i128)> = if width == IntWidth::W8 {
                        operands
                            .iter()
                            .copied()
                            .zip(operands.iter().copied().cycle().skip(1))
                            .collect()
                    } else {
                        operands
                            .iter()
                            .flat_map(|&lhs| operands.iter().map(move |&rhs| (lhs, rhs)))
                            .collect()
                    };
                    for (lhs_value, rhs_value) in pairs {
                        let lhs = bitwise_value_spelling(width, signed, lhs_value);
                        let rhs = bitwise_value_spelling(width, signed, rhs_value);
                        let expected =
                            bitwise_oracle(op, width, signed, lhs_value, Some(rhs_value));
                        let expected_spelling = bitwise_value_spelling(width, signed, expected);
                        rows.push(arith_row(
                            &ty,
                            format!("{name}({lhs}, {rhs})"),
                            Some(&expected_spelling),
                        ));
                    }
                }
            }
        }
    }

    // 8bit(i8/u8)全入力(対)の集約検査。表はop毎に1個だけ作り、符号付き/符号なし
    // 両方の検査関数で共有する。
    for op in [
        BitwiseOp::And,
        BitwiseOp::Or,
        BitwiseOp::Xor,
        BitwiseOp::Not,
    ] {
        let (table_name, table_source) = bitwise_aggregate_expected_table(op);
        aggregates.push(table_source);
        for signed in [true, false] {
            let (check_name, source) = bitwise_aggregate_check(op, signed, &table_name);
            aggregates.push(source);
            rows.push(arith_row("int", format!("{check_name}()"), Some("0")));
        }
    }

    (helpers, aggregates, rows)
}

// --- wrapping harness の値検査（44 helper + 8bit集約） ---
//
// 期待値は `wrapping_helper` の本文（u64経由の符号なし演算と範囲内の符号復元）を複製せず、
// 各幅の原始型が持つRustの `wrapping_*` から作ります。

macro_rules! wrapping_primitive_oracle {
    ($ty:ty, $op:expr, $lhs:expr, $rhs:expr) => {{
        let left = <$ty>::try_from($lhs).expect("左オペランドは型の範囲内");
        let right = || {
            <$ty>::try_from($rhs.expect("二項演算は右オペランドを持つ"))
                .expect("右オペランドは型の範囲内")
        };
        i128::from(match $op {
            WrappingOp::Add => left.wrapping_add(right()),
            WrappingOp::Sub => left.wrapping_sub(right()),
            WrappingOp::Mul => left.wrapping_mul(right()),
            WrappingOp::Neg => left.wrapping_neg(),
            WrappingOp::Div => left.wrapping_div(right()),
            WrappingOp::Rem => left.wrapping_rem(right()),
        })
    }};
}

/// divとremの右オペランドは0であってはなりません。Rustの `wrapping_div` / `wrapping_rem` が
/// panicするためで、ゼロ除数の行は停止行として期待値を持ちません。
fn wrapping_oracle(
    op: WrappingOp,
    width: IntWidth,
    signed: bool,
    lhs: i128,
    rhs: Option<i128>,
) -> i128 {
    assert_eq!(
        op == WrappingOp::Neg,
        rhs.is_none(),
        "negだけが右オペランドを持たない"
    );
    assert!(
        op != WrappingOp::Neg || signed,
        "符号なしのnegは計画として作られない"
    );
    match (width, signed) {
        (IntWidth::W8, true) => wrapping_primitive_oracle!(i8, op, lhs, rhs),
        (IntWidth::W8, false) => wrapping_primitive_oracle!(u8, op, lhs, rhs),
        (IntWidth::W16, true) => wrapping_primitive_oracle!(i16, op, lhs, rhs),
        (IntWidth::W16, false) => wrapping_primitive_oracle!(u16, op, lhs, rhs),
        (IntWidth::W32, true) => wrapping_primitive_oracle!(i32, op, lhs, rhs),
        (IntWidth::W32, false) => wrapping_primitive_oracle!(u32, op, lhs, rhs),
        (IntWidth::W64, true) => wrapping_primitive_oracle!(i64, op, lhs, rhs),
        (IntWidth::W64, false) => wrapping_primitive_oracle!(u64, op, lhs, rhs),
    }
}

pub(super) fn wrapping_oracle_matches_the_requirement_examples() {
    use IntWidth::{W8, W16, W32};
    use WrappingOp::{Add, Div, Mul, Neg, Rem, Sub};

    // requirements.md 2.4, 2.5, 5.3
    assert_eq!(
        wrapping_oracle(Add, W32, true, 2147483647, Some(1)),
        -2147483648
    );
    assert_eq!(wrapping_oracle(Sub, W8, false, 0, Some(1)), 255);
    assert_eq!(wrapping_oracle(Add, W8, false, 255, Some(1)), 0);
    assert_eq!(wrapping_oracle(Mul, W8, false, 200, Some(2)), 144);
    // 2.3: wrapping_neg(x) は wrapping_sub(0, x) と同じ値。最小値は最小値のまま。
    assert_eq!(wrapping_oracle(Neg, W16, true, -32768, None), -32768);
    assert_eq!(wrapping_oracle(Neg, W16, true, 5, None), -5);
    // 3.1, 3.2: MIN / -1 は停止せず、商は最小値、剰余は0。
    assert_eq!(wrapping_oracle(Div, W16, true, -32768, Some(-1)), -32768);
    assert_eq!(wrapping_oracle(Rem, W16, true, -32768, Some(-1)), 0);
    // 3.3: 商は0方向へ丸め、剰余の符号は左引数に従う。
    for (op, lhs, rhs, expected) in [
        (Div, -7, 2, -3),
        (Rem, -7, 2, -1),
        (Div, 7, -2, -3),
        (Rem, 7, -2, 1),
    ] {
        assert_eq!(
            wrapping_oracle(op, W8, true, lhs, Some(rhs)),
            expected,
            "{op:?} {lhs} {rhs}"
        );
    }
}

pub(super) fn wrapping_oracle_wraps_at_the_width_of_every_type() {
    // 幅と符号の取り違え（例えばW8の符号なしをi8へ送る）は、型ごとの端の折り返しで必ず崩れる。
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        for signed in [true, false] {
            let bits = integer_bits(&i(width, signed));
            let (min, max) = if signed {
                (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1)
            } else {
                (0, (1i128 << bits) - 1)
            };
            let wrap = |op, lhs, rhs| wrapping_oracle(op, width, signed, lhs, Some(rhs));
            assert_eq!(wrap(WrappingOp::Add, max, 1), min, "{width:?} {signed}");
            assert_eq!(wrap(WrappingOp::Sub, min, 1), max, "{width:?} {signed}");
            assert_eq!(wrap(WrappingOp::Mul, max, max), 1, "{width:?} {signed}");
        }
    }
}

pub(super) fn wrapping_oracle_agrees_with_the_modular_definition_for_all_8bit_inputs() {
    // requirements.md 2.2（2^W を法として合同で、型で表せる唯一の値）と 3.1-3.3 を、Rustの
    // `wrapping_*` とは別に整数の定義から確かめる。
    for signed in [true, false] {
        let (lo, hi): (i128, i128) = if signed { (-128, 127) } else { (0, 255) };
        let oracle = |op, a, b| wrapping_oracle(op, IntWidth::W8, signed, a, b);
        for a in lo..=hi {
            if signed {
                let negated = oracle(WrappingOp::Neg, a, None);
                assert!((lo..=hi).contains(&negated) && (-a - negated).rem_euclid(256) == 0);
            }
            for b in lo..=hi {
                for (op, exact) in [
                    (WrappingOp::Add, a + b),
                    (WrappingOp::Sub, a - b),
                    (WrappingOp::Mul, a * b),
                ] {
                    let got = oracle(op, a, Some(b));
                    assert!(
                        (lo..=hi).contains(&got) && (exact - got).rem_euclid(256) == 0,
                        "{op:?} {a} {b} -> {got}"
                    );
                }
                if b == 0 {
                    continue;
                }
                let (quotient, remainder) = if signed && a == lo && b == -1 {
                    (lo, 0)
                } else {
                    (a / b, a % b)
                };
                assert_eq!(oracle(WrappingOp::Div, a, Some(b)), quotient, "div {a} {b}");
                assert_eq!(
                    oracle(WrappingOp::Rem, a, Some(b)),
                    remainder,
                    "rem {a} {b}"
                );
            }
        }
    }
}

fn wrapping_op_slug(op: WrappingOp) -> &'static str {
    match op {
        WrappingOp::Add => "add",
        WrappingOp::Sub => "sub",
        WrappingOp::Mul => "mul",
        WrappingOp::Neg => "neg",
        WrappingOp::Div => "div",
        WrappingOp::Rem => "rem",
    }
}

/// 0、1、全1（符号付きは-1、符号なしは最大値）、符号bit単独（符号付きは最小値）、符号bitを除く
/// 全1（符号付きは最大値）、交互bit2種。符号付きと符号なしで同じ7つのbit patternを通す。
fn wrapping_boundary_values(width: IntWidth, signed: bool) -> Vec<i128> {
    let bits = integer_bits(&i(width, signed));
    let mask: u128 = (1u128 << bits) - 1;
    let sign_bit = 1u128 << (bits - 1);
    let alt_55 = (0..bits)
        .step_by(2)
        .fold(0u128, |pattern, bit| pattern | (1u128 << bit));
    [0, 1, mask, sign_bit, sign_bit - 1, alt_55, alt_55 ^ mask]
        .into_iter()
        .map(|pattern| bitwise_pattern_to_value(bits, signed, pattern))
        .collect()
}

/// 8bit全入力（対）の期待値表。添字は引数のu8 bit patternで、符号付きも `(u8)` で引くので
/// 表もpattern順に並べる（-128から順に並べると添字がずれる）。divとremのrhs == 0の要素は
/// C側のループが飛ばして参照しないため、0を置く。
fn wrapping_aggregate_expected_table(op: WrappingOp, signed: bool) -> (String, String) {
    let ty = if signed { "i8" } else { "u8" };
    let table_name = format!("wrapping_expected_{}_{ty}", wrapping_op_slug(op));
    let operand = |pattern: u16| {
        if signed {
            i128::from(pattern as u8 as i8)
        } else {
            i128::from(pattern)
        }
    };
    let mut entries = Vec::new();
    for a in 0..=255u16 {
        if op == WrappingOp::Neg {
            entries.push(wrapping_oracle(op, IntWidth::W8, signed, operand(a), None));
            continue;
        }
        for b in 0..=255u16 {
            let is_zero_divisor =
                matches!(op, WrappingOp::Div | WrappingOp::Rem) && operand(b) == 0;
            entries.push(if is_zero_divisor {
                0
            } else {
                wrapping_oracle(op, IntWidth::W8, signed, operand(a), Some(operand(b)))
            });
        }
    }
    let entries: Vec<String> = entries.iter().map(i128::to_string).collect();
    let source = bitwise_render_table(ty, &table_name, entries.len(), &entries);
    (table_name, source)
}

/// 8bit全入力（対）の集約検査関数。符号付きは `int` のループで引数を作り、128以上の値を
/// i8へ変換する処理系定義の変換を通さない。`visited` は、ループが空振りして何も比べないまま
/// 成功する形を塞ぐ。`static inline` を付けないのでhelper数には数えられない。
fn wrapping_aggregate_check(op: WrappingOp, signed: bool, table_name: &str) -> (String, String) {
    let ty = if signed { "i8" } else { "u8" };
    let helper_name = format!("cytlus_wrapping_{}_{ty}", wrapping_op_slug(op));
    let check_name = format!("wrapping_aggregate_check_{}_{ty}", wrapping_op_slug(op));
    let (loop_ty, lo, hi) = if signed {
        ("int", "-128", "127")
    } else {
        ("unsigned", "0", "255")
    };
    let is_division = matches!(op, WrappingOp::Div | WrappingOp::Rem);

    let mut lines = vec![
        format!("static int {check_name}(void) {{"),
        "    unsigned visited = 0;".to_string(),
        format!("    for ({loop_ty} a = {lo}; a <= {hi}; a++) {{"),
    ];
    let visits = if op == WrappingOp::Neg {
        lines.extend([
            format!("        {ty} expected = {table_name}[(u8)(a)];"),
            format!("        {ty} actual = {helper_name}(({ty})(a));"),
            "        if (actual != expected) { return 1; }".to_string(),
            "        visited++;".to_string(),
        ]);
        256
    } else {
        lines.push(format!(
            "        for ({loop_ty} b = {lo}; b <= {hi}; b++) {{"
        ));
        if is_division {
            lines.push("            if (b == 0) { continue; }".to_string());
        }
        lines.extend([
            format!("            {ty} expected = {table_name}[(u8)(a) * 256u + (u8)(b)];"),
            format!("            {ty} actual = {helper_name}(({ty})(a), ({ty})(b));"),
            "            if (actual != expected) { return 1; }".to_string(),
            "            visited++;".to_string(),
            "        }".to_string(),
        ]);
        if is_division { 256 * 255 } else { 256 * 256 }
    };
    lines.extend([
        "    }".to_string(),
        format!("    return visited == {visits}u ? 0 : 2;"),
        "}".to_string(),
    ]);
    (check_name, lines.join("\n"))
}

/// 44通りの折り返しヘルパ本体と、それぞれの代表値・境界値行、8bit(i8/u8)だけに追加する
/// 全入力(対)の集約検査関数を組み立てます。折り返しは停止しないため、停止行はdivとremの
/// ゼロ除数だけです。
fn build_wrapping_harness_additions() -> (Vec<String>, Vec<String>, Vec<HarnessRow>) {
    let mut helpers = Vec::new();
    let mut rows = Vec::new();
    let mut aggregates = Vec::new();

    for plan in all_wrapping_plans() {
        let WrappingPlan { op, width, signed } = plan;
        let ty = integer_name(&i(width, signed));
        let name = format!("cytlus_wrapping_{}_{ty}", wrapping_op_slug(op));
        let is_division = matches!(op, WrappingOp::Div | WrappingOp::Rem);
        let names = WrappingHelperNames {
            function: name.clone(),
            ..fixed_wrapping_names(op)
        };
        helpers.push(wrapping::wrapping_helper(
            &plan,
            &names,
            is_division.then_some("cytlus_test_trap"),
        ));

        let bits = integer_bits(&i(width, signed));
        let min = if signed { -(1i128 << (bits - 1)) } else { 0 };
        let spell = |value: i128| bitwise_value_spelling(width, signed, value);
        let operands = wrapping_boundary_values(width, signed);

        if op == WrappingOp::Neg {
            // 最小値+1の符号反転は最大値で、復元式の `bits <= MAX` が真になる上端を通る。
            for value in operands.iter().copied().chain([min + 1]) {
                let expected = spell(wrapping_oracle(op, width, signed, value, None));
                rows.push(arith_row(
                    &ty,
                    format!("{name}({})", spell(value)),
                    Some(&expected),
                ));
            }
            continue;
        }

        // 8bitは集約検査が全入力対を覆う。runnerは1行1プロセスなので、直接行は各境界値を
        // 左右に1回ずつ通すだけにして起動数を抑える。
        let mut pairs: Vec<(i128, i128)> = if width == IntWidth::W8 {
            operands
                .iter()
                .copied()
                .zip(operands.iter().copied().cycle().skip(1))
                .collect()
        } else {
            operands
                .iter()
                .flat_map(|&lhs| operands.iter().map(move |&rhs| (lhs, rhs)))
                .collect()
        };
        if is_division {
            pairs.retain(|&(_, rhs)| rhs != 0);
            // 8bitの隣接対には現れないため、MIN / -1 を明示して必ず通す。
            if signed && !pairs.contains(&(min, -1)) {
                pairs.push((min, -1));
            }
        }
        for (lhs, rhs) in pairs {
            let expected = spell(wrapping_oracle(op, width, signed, lhs, Some(rhs)));
            rows.push(arith_row(
                &ty,
                format!("{name}({}, {})", spell(lhs), spell(rhs)),
                Some(&expected),
            ));
        }
        if is_division {
            let mut dividends = vec![1, min, 0];
            dividends.dedup();
            for lhs in dividends {
                rows.push(arith_row(&ty, format!("{name}({}, 0)", spell(lhs)), None));
            }
        }
    }

    for op in [
        WrappingOp::Add,
        WrappingOp::Sub,
        WrappingOp::Mul,
        WrappingOp::Div,
        WrappingOp::Rem,
        WrappingOp::Neg,
    ] {
        for signed in [true, false] {
            if op == WrappingOp::Neg && !signed {
                continue;
            }
            let (table_name, table_source) = wrapping_aggregate_expected_table(op, signed);
            aggregates.push(table_source);
            let (check_name, source) = wrapping_aggregate_check(op, signed, &table_name);
            aggregates.push(source);
            rows.push(arith_row("int", format!("{check_name}()"), Some("0")));
        }
    }

    (helpers, aggregates, rows)
}

pub(super) fn every_wrapping_helper_is_called_with_each_boundary_operand() {
    let (_helpers, _aggregates, rows) = build_arith_harness();

    for plan in all_wrapping_plans() {
        let WrappingPlan { op, width, signed } = plan;
        let ty = integer_name(&i(width, signed));
        let callee = format!("cytlus_wrapping_{}_{ty}", wrapping_op_slug(op));
        let arguments: Vec<&str> = rows
            .iter()
            .filter_map(|row| row.call.strip_prefix(&format!("{callee}(")))
            .flat_map(|rest| rest.trim_end_matches(')').split(", "))
            .collect();
        for value in wrapping_boundary_values(width, signed) {
            let spelled = bitwise_value_spelling(width, signed, value);
            assert!(
                arguments.contains(&spelled.as_str()),
                "{callee} never receives the boundary operand {spelled}"
            );
        }
    }
}

fn assert_harness_row(rows: &[HarnessRow], ty: &str, call: String, expected: Option<&str>) {
    assert!(
        rows.iter().any(|row| {
            row.ty == ty
                && row.call == call
                && row.expect_trap == expected.is_none()
                && row.expected.as_deref() == expected
        }),
        "missing harness row: type={ty}, call={call}, expected={expected:?}"
    );
}

pub(super) fn shift_harness_contains_every_design_row_for_every_width_and_sign() {
    let (_helpers, _aggregates, rows) = build_arith_harness();

    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        let bits = integer_bits(&i(width, false));
        let unsigned_ty = integer_name(&i(width, false));
        let unsigned_max = unsigned_max(width);
        let unsigned_shl = format!("test_shl_{unsigned_ty}");
        let unsigned_shr = format!("test_shr_{unsigned_ty}");
        let top_bit = format!("{unsigned_max} / 2 + 1");
        let max_minus_one = format!("{unsigned_max} - 1");

        for (call, expected) in [
            (
                format!("{unsigned_shl}(1, {})", bits - 1),
                Some(top_bit.as_str()),
            ),
            (
                format!("{unsigned_shl}(3, {})", bits - 1),
                Some(top_bit.as_str()),
            ),
            (
                format!("{unsigned_shl}({unsigned_max}, 1)"),
                Some(max_minus_one.as_str()),
            ),
            (format!("{unsigned_shl}(1, {bits})"), None),
        ] {
            assert_harness_row(&rows, &unsigned_ty, call, expected);
        }
        assert_harness_row(
            &rows,
            &unsigned_ty,
            format!("{unsigned_shr}({unsigned_max}, {})", bits - 1),
            Some("1"),
        );
        assert_harness_row(
            &rows,
            &unsigned_ty,
            format!("{unsigned_shr}(1, {bits})"),
            None,
        );

        let signed_ty = integer_name(&i(width, true));
        let (signed_min, signed_max) = signed_bounds(width);
        let signed_shl = format!("test_shl_{signed_ty}");
        let signed_shr = format!("test_shr_{signed_ty}");
        let positive_half = format!("{signed_max} / 2 + 1");

        for (call, expected) in [
            (format!("{signed_shl}(1, {})", bits - 1), Some(signed_min)),
            (
                format!("{signed_shl}(-3, {})", bits - 2),
                Some(positive_half.as_str()),
            ),
            (format!("{signed_shl}(-7, {})", bits - 1), Some(signed_min)),
            (format!("{signed_shl}(-1, 2)"), Some("-4")),
            (format!("{signed_shl}({signed_min}, 0)"), Some(signed_min)),
            (format!("{signed_shl}({signed_max}, 1)"), Some("-2")),
            (format!("{signed_shl}(1, {bits})"), None),
            (format!("{signed_shl}(1, -1)"), None),
            (format!("{signed_shr}(-1, 1)"), Some("-1")),
            (format!("{signed_shr}(-8, 1)"), Some("-4")),
            (format!("{signed_shr}(-7, 1)"), Some("-4")),
            (
                format!("{signed_shr}({signed_min}, {})", bits - 1),
                Some("-1"),
            ),
            (
                format!("{signed_shr}({signed_max}, {})", bits - 1),
                Some("0"),
            ),
            (format!("{signed_shr}(1, {bits})"), None),
            (format!("{signed_shr}(1, -1)"), None),
        ] {
            assert_harness_row(&rows, &signed_ty, call, expected);
        }
    }
}

/// 行の表をCソースへ描画します。
///
/// `cytlus_test_trap` は行番号ごとの「停止すべきか」を配列から引くだけで、
/// どの4種の未定義動作を塞いだかは区別しません（本仕様の停止の意味はひとつ）。
/// 行ランナーは非停止行なら結果の一致を、停止行なら「戻ってきてしまった」ことを
/// 返り値の差で表し、`main` がその返り値をプロセスの終了コードへ正規化します。
fn render_arith_harness_source(
    helpers: &[String],
    aggregates: &[String],
    rows: &[HarnessRow],
) -> String {
    let mut out = String::new();
    for header in creserved::HEADERS {
        out.push_str(header.spelling);
        out.push('\n');
    }
    out.push_str("#include <string.h>\n\n");
    for typedef in creserved::TYPEDEFS {
        out.push_str(&format!("typedef {} {};\n", typedef.source, typedef.alias));
    }
    out.push('\n');

    out.push_str("static int current_row = -1;\n\n");

    out.push_str(&format!(
        "static const int arith_expect_trap[{}] = {{\n",
        rows.len()
    ));
    for row in rows {
        out.push_str(&format!("    {},\n", i32::from(row.expect_trap)));
    }
    out.push_str("};\n\n");

    out.push_str(
            "static void cytlus_test_trap(void) {\n    exit(arith_expect_trap[current_row] ? 0 : 2);\n}\n\n",
        );

    for helper in helpers {
        out.push_str(helper);
        out.push_str("\n\n");
    }

    for aggregate in aggregates {
        out.push_str(aggregate);
        out.push_str("\n\n");
    }

    for (index, row) in rows.iter().enumerate() {
        out.push_str(&format!("static int arith_row_{index}(void) {{\n"));
        match &row.expected {
            Some(expected) => {
                out.push_str(&format!("    {} r = {};\n", row.ty, row.call));
                out.push_str(&format!("    return r == ({expected}) ? 0 : 1;\n"));
            }
            None => {
                out.push_str(&format!("    (void)({});\n", row.call));
                out.push_str("    return 3;\n");
            }
        }
        out.push_str("}\n\n");
    }

    out.push_str(&format!(
        "static int (*const arith_rows[{}])(void) = {{\n",
        rows.len()
    ));
    for index in 0..rows.len() {
        out.push_str(&format!("    arith_row_{index},\n"));
    }
    out.push_str("};\n\n");

    out.push_str(&format!(
        concat!(
            "int main(int argc, char **argv) {{\n",
            "    if (argc != 2) {{ return 4; }}\n",
            "    if (strcmp(argv[1], \"--count\") == 0) {{\n",
            "        printf(\"%d\\n\", {count});\n",
            "        return 0;\n",
            "    }}\n",
            "    int row = atoi(argv[1]);\n",
            "    if (row < 0 || row >= {count}) {{ return 4; }}\n",
            "    current_row = row;\n",
            "    return arith_rows[row]();\n",
            "}}\n"
        ),
        count = rows.len()
    ));

    out
}

/// 行の呼出し先(`(`より前)をfilterで絞り、重複を除いて昇順に並べます。
fn sorted_distinct_callees(rows: &[HarnessRow], filter: impl Fn(&str) -> bool) -> Vec<&str> {
    let mut callees: Vec<&str> = rows
        .iter()
        .map(|row| row.call.split('(').next().expect("a call has a callee"))
        .filter(|callee| filter(callee))
        .collect();
    callees.sort_unstable();
    callees.dedup();
    callees
}

pub(super) fn emit_arith_harness() {
    let (helpers, aggregates, rows) = build_arith_harness();

    assert_eq!(
        helpers.len(),
        136,
        "7 binary ops x 8 types + neg x 4 signed types (60) \
         + bitwise And/Or/Xor/Not x 8 types (32) \
         + wrapping add/sub/mul/div/rem x 8 types + neg x 4 signed types (44) \
         must total 136 helper bodies"
    );

    // 表全体で1行ずつ在ることを見ても、特定の組から境界行が落ちたことは捕まらない。
    // checked算術のcalleeだけを見る。既存60組は停止・非停止の両方の行を持つ。
    let checked_callees = sorted_distinct_callees(&rows, |callee| callee.starts_with("test_"));
    assert_eq!(checked_callees.len(), 60, "{checked_callees:?}");
    for callee in &checked_callees {
        let of_callee = || rows.iter().filter(move |row| row.call.starts_with(callee));
        assert!(of_callee().any(|row| !row.expect_trap), "{callee}");
        assert!(of_callee().any(|row| row.expect_trap), "{callee}");
    }

    // bitwiseの32 calleeは非停止行だけを持つ。既存60組の停止検査は上で維持している。
    let bitwise_callees =
        sorted_distinct_callees(&rows, |callee| callee.starts_with("cytlus_bitwise_"));
    assert_eq!(bitwise_callees.len(), 32, "{bitwise_callees:?}");
    for callee in &bitwise_callees {
        let of_callee = || rows.iter().filter(move |row| row.call.starts_with(callee));
        assert!(of_callee().any(|row| !row.expect_trap), "{callee}");
        assert!(
            of_callee().all(|row| !row.expect_trap),
            "bitwise helper must never trap: {callee}"
        );
    }

    // wrappingの44 calleeのうち、divとremの16組だけが停止行を持つ。add・sub・mul・negの28組は
    // 桁あふれでも停止しないため、非停止行しか持たない。
    let wrapping_callees =
        sorted_distinct_callees(&rows, |callee| callee.starts_with("cytlus_wrapping_"));
    assert_eq!(wrapping_callees.len(), 44, "{wrapping_callees:?}");
    let is_division = |callee: &str| {
        callee.starts_with("cytlus_wrapping_div_") || callee.starts_with("cytlus_wrapping_rem_")
    };
    assert_eq!(
        wrapping_callees.iter().filter(|c| is_division(c)).count(),
        16,
        "{wrapping_callees:?}"
    );
    for callee in &wrapping_callees {
        let of_callee = || rows.iter().filter(move |row| row.call.starts_with(callee));
        assert!(of_callee().any(|row| !row.expect_trap), "{callee}");
        if is_division(callee) {
            assert!(
                of_callee().any(|row| row.expect_trap && row.call.ends_with(", 0)")),
                "a division helper needs a zero-divisor trap row: {callee}"
            );
        } else {
            assert!(
                of_callee().all(|row| !row.expect_trap),
                "wrapping add/sub/mul/neg must never trap: {callee}"
            );
        }
    }
    // 非停止行の有無だけでは、MIN / -1 の行が幅ごとに落ちたことを捕まえられない。
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        let ty = integer_name(&i(width, true));
        let (min, _) = signed_bounds(width);
        assert_harness_row(
            &rows,
            &ty,
            format!("cytlus_wrapping_div_{ty}({min}, -1)"),
            Some(min),
        );
        assert_harness_row(
            &rows,
            &ty,
            format!("cytlus_wrapping_rem_{ty}({min}, -1)"),
            Some("0"),
        );
    }

    // 集約関数はhelperにも、calleeごとの網羅性検査にも数えない別枠。bitwiseの8本とwrappingの11本
    // （add・sub・mul・div・remのi8とu8、negのi8）を別々に数える。
    let aggregate_callees = sorted_distinct_callees(&rows, |callee| {
        callee.starts_with("bitwise_aggregate_check_")
    });
    assert_eq!(aggregate_callees.len(), 8, "{aggregate_callees:?}");
    let wrapping_aggregate_callees = sorted_distinct_callees(&rows, |callee| {
        callee.starts_with("wrapping_aggregate_check_")
    });
    assert_eq!(
        wrapping_aggregate_callees.len(),
        11,
        "{wrapping_aggregate_callees:?}"
    );
    for callee in aggregate_callees.iter().chain(&wrapping_aggregate_callees) {
        assert!(
            rows.iter()
                .any(|row| row.call.starts_with(callee) && row.expected.as_deref() == Some("0")),
            "{callee}"
        );
    }
    // 上の検査は接頭辞で絞るため、どれにも当たらないcalleeの行が紛れても見逃す。
    let all_callees = sorted_distinct_callees(&rows, |_| true);
    assert_eq!(all_callees.len(), 60 + 32 + 8 + 44 + 11, "{all_callees:?}");

    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        let ty = integer_name(&i(width, true));
        let (min, max) = signed_bounds(width);
        let callee = format!("test_mul_{ty}");
        for (call, should_trap) in [
            (format!("{callee}({min}, -1)"), true),
            (format!("{callee}({max}, -1)"), false),
            (format!("{callee}(2, {min})"), true),
            (format!("{callee}(-1, {max})"), false),
            (format!("{callee}(-1, {min})"), true),
            (format!("{callee}(-1, -({max}))"), false),
            (format!("{callee}(0, {min})"), false),
        ] {
            assert!(
                rows.iter()
                    .any(|row| row.call == call && row.expect_trap == should_trap),
                "missing signed multiplication quadrant row: {call}, trap={should_trap}"
            );
        }
    }

    let source = render_arith_harness_source(&helpers, &aggregates, &rows);
    assert_eq!(
        source.matches("static inline").count(),
        136,
        "the rendered source must contain exactly the 136 helper bodies:\n{source}"
    );
    assert!(source.contains("cytlus_test_trap"), "{source}");
    assert!(source.contains("\"--count\""), "{source}");

    std::fs::create_dir_all("target").expect("target directory must be creatable");
    std::fs::write("target/arith_harness.c", &source).expect("arith_harness.c must be writable");
}
