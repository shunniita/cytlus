use crate::cnames::integer_name;
use crate::types::{ResolvedType, SaturatingOp, SaturatingPlan};

pub(super) fn saturating_helper(
    plan: &SaturatingPlan,
    function: &str,
    left: &str,
    right: &str,
) -> String {
    let ty = integer_name(&ResolvedType::Int {
        width: plan.width,
        signed: plan.signed,
    });
    let bits = plan.width.bits();
    let max = format!("{}INT{bits}_MAX", if plan.signed { "" } else { "U" });
    let min = format!("INT{bits}_MIN");
    let mut lines = vec![format!(
        "static inline {ty} {function}({ty} {left}, {ty} {right}) {{"
    )];
    // 符号条件で境界式をTの範囲に収め、検査を通った和・差だけを実行する。16ビットintへの整数拡張でも範囲外の計算をしない
    match (plan.op, plan.signed) {
        (SaturatingOp::Add, true) => {
            lines.push(format!(
                "    if ({right} > 0 && {left} > {max} - {right}) {{ return {max}; }}"
            ));
            lines.push(format!(
                "    if ({right} < 0 && {left} < {min} - {right}) {{ return {min}; }}"
            ));
        }
        (SaturatingOp::Sub, true) => {
            lines.push(format!(
                "    if ({right} > 0 && {left} < {min} + {right}) {{ return {min}; }}"
            ));
            lines.push(format!(
                "    if ({right} < 0 && {left} > {max} + {right}) {{ return {max}; }}"
            ));
        }
        (SaturatingOp::Add, false) => {
            lines.push(format!(
                "    if ({left} > {max} - {right}) {{ return {max}; }}"
            ));
        }
        (SaturatingOp::Sub, false) => {
            lines.push(format!("    if ({left} < {right}) {{ return 0; }}"));
        }
    }
    let symbol = match plan.op {
        SaturatingOp::Add => '+',
        SaturatingOp::Sub => '-',
    };
    lines.push(format!("    return ({ty})({left} {symbol} {right});"));
    lines.push("}".to_string());
    lines.join("\n")
}

#[cfg(test)]
mod tests;
