use super::{integer_bits, integer_is_signed};
use crate::checked_operations::CheckedOperation;
use crate::cnames::integer_name;
use crate::types::{ArithmeticPlan, CheckedOp, ResolvedType};
use crate::validated::CheckedShift;

pub(super) fn shift_amount_out_of_range(ty: &ResolvedType, amount: &str) -> String {
    let width = integer_bits(ty);
    if integer_is_signed(ty) {
        format!("{amount} < 0 || {amount} >= {width}")
    } else {
        format!("{amount} >= {width}")
    }
}

pub(super) fn checked_shift_calculation(
    shift: &CheckedShift<'_>,
    value: &str,
    amount: &str,
    bits_name: Option<&str>,
) -> (Option<String>, String) {
    let ty = integer_name(shift.ty);
    match (shift.operation, integer_is_signed(shift.ty)) {
        (CheckedOperation::Shl, true) => {
            let width = integer_bits(shift.ty);
            let bits = bits_name.expect("signed checked left shift has a local name");
            let max = format!("(u{width})INT{width}_MAX");
            let declaration =
                format!("u{width} {bits} = (u{width})((0u + (u64){value}) << {amount});");
            let result = format!(
                "{bits} <= {max} ? ({ty}){bits} : ({ty})({bits} - {max} - 1) + INT{width}_MIN"
            );
            (Some(declaration), result)
        }
        (CheckedOperation::Shl, false) => {
            (None, format!("({ty})((0u + (u64){value}) << {amount})"))
        }
        (CheckedOperation::Shr, signed) => {
            let nonnegative = format!("({ty})((u64){value} >> {amount})");
            let result = if signed {
                format!(
                    "{value} >= 0 ? {nonnegative} : -({ty})((u64)(-({value} + 1)) >> {amount}) - 1"
                )
            } else {
                nonnegative
            };
            (None, result)
        }
        _ => unreachable!("only checked shifts have dedicated shift bodies"),
    }
}

/// 検査付き整数演算のうち1組ぶんのヘルパ本体を組み立てます。
///
/// 境界には `<stdint.h>` の限界マクロを使います。`i64`/`u64` の限界を10進リテラルで
/// 書くと、`int` から順に当てはまる型を選ぶCの規則により定数の型が処理系依存になります。
/// 狭い型はCの整数拡張で `int` へ載りますが、比較する境界もオペランドと同じ
/// Cytlus の型の限界マクロなので、検査は常にCytlusの型の範囲に対して行われます。
///
/// 乗算のみ除算を境界計算に使います。分岐条件が除数の非零を保証し、除数が `-1` になる
/// 枝では被除数が上限マクロなので、0除算にも最小値を `-1` で割る形にもなりません。
///
/// 除算・剰余は `lhs` が実行時の値であるため、乗算の境界計算とは違って `-1` そのものを
/// 除外できません。かわりに `lhs == MIN && rhs == -1` を直接検査します。符号なしは
/// `MIN` が存在しないのでゼロ検査だけを持ちます。単項マイナスは符号付きに限り、
/// オペランドが `MIN` のときだけ結果が表現できません。
pub(super) fn checked_helper(plan: &ArithmeticPlan, name: &str, trap: &str) -> String {
    if matches!(plan.op, CheckedOp::Shl | CheckedOp::Shr) {
        return shift_helper(plan, name, trap);
    }

    let ty = integer_name(&plan.ty);
    let signed = integer_is_signed(&plan.ty);
    let bits = integer_bits(&plan.ty);
    let max = if signed {
        format!("INT{bits}_MAX")
    } else {
        format!("UINT{bits}_MAX")
    };
    let min = format!("INT{bits}_MIN");

    if let CheckedOp::Neg = plan.op {
        assert!(
            signed,
            "単項マイナスは符号なし整数へは型検査が拒否するため到達しない"
        );
        return format!(
            concat!(
                "static inline {ty} {name}({ty} value) {{\n",
                "    if (value == {min}) {{ {trap}(); }}\n",
                "    return ({ty})(-value);\n",
                "}}"
            ),
            ty = ty,
            name = name,
            min = min,
            trap = trap
        );
    }

    let mut lines = vec![format!("static inline {ty} {name}({ty} lhs, {ty} rhs) {{")];
    match (plan.op, signed) {
        (CheckedOp::Add, true) => {
            lines.push(format!(
                "    if (rhs > 0 && lhs > {max} - rhs) {{ {trap}(); }}"
            ));
            lines.push(format!(
                "    if (rhs < 0 && lhs < {min} - rhs) {{ {trap}(); }}"
            ));
            lines.push(format!("    return ({ty})(lhs + rhs);"));
        }
        (CheckedOp::Add, false) => {
            lines.push(format!("    if (lhs > {max} - rhs) {{ {trap}(); }}"));
            lines.push(format!("    return ({ty})(lhs + rhs);"));
        }
        (CheckedOp::Sub, true) => {
            lines.push(format!(
                "    if (rhs > 0 && lhs < {min} + rhs) {{ {trap}(); }}"
            ));
            lines.push(format!(
                "    if (rhs < 0 && lhs > {max} + rhs) {{ {trap}(); }}"
            ));
            lines.push(format!("    return ({ty})(lhs - rhs);"));
        }
        (CheckedOp::Sub, false) => {
            lines.push(format!("    if (lhs < rhs) {{ {trap}(); }}"));
            lines.push(format!("    return ({ty})(lhs - rhs);"));
        }
        (CheckedOp::Mul, true) => {
            lines.push("    if (lhs > 0) {".to_string());
            lines.push(format!(
                "        if (rhs > 0) {{ if (lhs > {max} / rhs) {{ {trap}(); }} }}"
            ));
            lines.push(format!(
                "        else {{ if (rhs < {min} / lhs) {{ {trap}(); }} }}"
            ));
            lines.push("    } else {".to_string());
            lines.push(format!(
                "        if (rhs > 0) {{ if (lhs < {min} / rhs) {{ {trap}(); }} }}"
            ));
            lines.push(format!(
                "        else {{ if (lhs != 0 && rhs < {max} / lhs) {{ {trap}(); }} }}"
            ));
            lines.push("    }".to_string());
            lines.push(format!("    return ({ty})(lhs * rhs);"));
        }
        (CheckedOp::Mul, false) => {
            lines.push(format!(
                "    if (rhs != 0 && lhs > {max} / rhs) {{ {trap}(); }}"
            ));
            lines.push(format!("    return ({ty})(lhs * rhs);"));
        }
        (CheckedOp::Div, true) => {
            lines.push(format!("    if (rhs == 0) {{ {trap}(); }}"));
            lines.push(format!(
                "    if (lhs == {min} && rhs == -1) {{ {trap}(); }}"
            ));
            lines.push(format!("    return ({ty})(lhs / rhs);"));
        }
        (CheckedOp::Div, false) => {
            lines.push(format!("    if (rhs == 0) {{ {trap}(); }}"));
            lines.push(format!("    return ({ty})(lhs / rhs);"));
        }
        (CheckedOp::Rem, true) => {
            lines.push(format!("    if (rhs == 0) {{ {trap}(); }}"));
            lines.push(format!(
                "    if (lhs == {min} && rhs == -1) {{ {trap}(); }}"
            ));
            lines.push(format!("    return ({ty})(lhs % rhs);"));
        }
        (CheckedOp::Rem, false) => {
            lines.push(format!("    if (rhs == 0) {{ {trap}(); }}"));
            lines.push(format!("    return ({ty})(lhs % rhs);"));
        }
        (CheckedOp::Shl | CheckedOp::Shr, _) => {
            unreachable!("Shl と Shr は関数の先頭で処理済み")
        }
        (CheckedOp::Neg, _) => unreachable!("Neg は関数の先頭で処理済み"),
    }
    lines.push("}".to_string());
    lines.join("\n")
}

fn shift_helper(plan: &ArithmeticPlan, name: &str, trap: &str) -> String {
    let ty = integer_name(&plan.ty);
    let signed = integer_is_signed(&plan.ty);
    let bits = integer_bits(&plan.ty);
    let ResolvedType::Int { width, .. } = &plan.ty else {
        unreachable!("shift は型検査済みの整数型だけが到達する")
    };
    let unsigned_ty = integer_name(&ResolvedType::Int {
        width: *width,
        signed: false,
    });

    let count_check = if signed {
        format!("    if (rhs < 0 || rhs >= {bits}) {{ {trap}(); }}")
    } else {
        format!("    if (rhs >= {bits}) {{ {trap}(); }}")
    };

    match (plan.op, signed) {
        (CheckedOp::Shl, true) => {
            let max = format!("INT{bits}_MAX");
            let min = format!("INT{bits}_MIN");
            format!(
                concat!(
                    "static inline {ty} {name}({ty} lhs, {ty} rhs) {{\n",
                    "{count_check}\n",
                    "    {unsigned_ty} bits = ({unsigned_ty})((u64)lhs << rhs);\n",
                    "    if (bits <= ({unsigned_ty}){max}) {{ return ({ty})bits; }}\n",
                    "    return ({ty})(bits - ({unsigned_ty}){max} - 1) + {min};\n",
                    "}}"
                ),
                ty = ty,
                name = name,
                count_check = count_check,
                unsigned_ty = unsigned_ty,
                max = max,
                min = min
            )
        }
        (CheckedOp::Shl, false) => format!(
            concat!(
                "static inline {ty} {name}({ty} lhs, {ty} rhs) {{\n",
                "{count_check}\n",
                "    return ({ty})((u64)lhs << rhs);\n",
                "}}"
            ),
            ty = ty,
            name = name,
            count_check = count_check
        ),
        (CheckedOp::Shr, true) => format!(
            concat!(
                "static inline {ty} {name}({ty} lhs, {ty} rhs) {{\n",
                "{count_check}\n",
                "    if (lhs >= 0) {{ return ({ty})(lhs >> rhs); }}\n",
                "    return ({ty})(-(-(lhs + 1) >> rhs) - 1);\n",
                "}}"
            ),
            ty = ty,
            name = name,
            count_check = count_check
        ),
        (CheckedOp::Shr, false) => format!(
            concat!(
                "static inline {ty} {name}({ty} lhs, {ty} rhs) {{\n",
                "{count_check}\n",
                "    return ({ty})(lhs >> rhs);\n",
                "}}"
            ),
            ty = ty,
            name = name,
            count_check = count_check
        ),
        _ => unreachable!("shift_helper は Shl または Shr だけが到達する"),
    }
}
