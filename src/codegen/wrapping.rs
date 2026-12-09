use super::integer_bits;
use crate::cnames::{WrappingHelperNames, integer_name};
use crate::types::{ResolvedType, WrappingOp, WrappingPlan};

/// 折り返し演算1件のヘルパ本体を組み立てます。
///
/// add・sub・mul・negは、値をいったん64bit符号なしへ変換してから演算します。符号付きどうしの
/// 演算は桁あふれが未定義動作になり、狭い型はCの整数拡張で `int` 幅の演算になるためです。
/// 左端の `0u`／`1u` は、`u64` が整数拡張で `int` になる処理系でも、通常の算術変換で演算を
/// 符号なしに固定します。外すとその処理系では符号付きの演算に戻ります。結果は同幅の符号なし型へ
/// 縮約してCytlusの幅で折り返し、符号付き型だけ範囲内の計算で符号を戻します
/// （根拠はWG14 N1570 6.2.5, 6.3.1.1, 6.3.1.3, 6.3.1.8, 7.20.1.1）。
///
/// div・remは `u64` を経由せず、ゼロ除数を停止入口へ渡してから直接割ります。符号付きの
/// `MIN / -1` を値で返した後に残る組合せは、拡張後の型でも商が表現できるためです。この分岐は
/// i8・i16にも要ります。`int` では `-128 / -1` が128になり、Tへ戻す変換が範囲外になるためです
/// （6.5.5）。`trap` を使うのはdiv・remだけです。
pub(super) fn wrapping_helper(
    plan: &WrappingPlan,
    names: &WrappingHelperNames,
    trap: Option<&str>,
) -> String {
    let ty = ResolvedType::Int {
        width: plan.width,
        signed: plan.signed,
    };
    let ty_name = integer_name(&ty);
    let unsigned_ty_name = integer_name(&ResolvedType::Int {
        width: plan.width,
        signed: false,
    });
    let bits = integer_bits(&ty);

    let value = &names.value;
    let bits_name = &names.bits;
    let function = &names.function;

    let mut lines = Vec::new();
    if matches!(plan.op, WrappingOp::Div | WrappingOp::Rem) {
        let rhs = names
            .right
            .as_deref()
            .expect("除算・剰余は割当て済みの右引数名を持つ");
        let trap = trap.expect("除算・剰余は停止入口名を持つ");
        let (symbol, on_min) = if plan.op == WrappingOp::Div {
            ('/', value.as_str())
        } else {
            ('%', "0")
        };
        lines.push(format!(
            "static inline {ty_name} {function}({ty_name} {value}, {ty_name} {rhs}) {{"
        ));
        lines.push(format!("    if ({rhs} == 0) {{ {trap}(); }}"));
        if plan.signed {
            lines.push(format!(
                "    if ({value} == INT{bits}_MIN && {rhs} == -1) {{ return {on_min}; }}"
            ));
        }
        lines.push(format!("    return ({ty_name})({value} {symbol} {rhs});"));
    } else {
        let (params, expr) = if plan.op == WrappingOp::Neg {
            assert!(
                plan.signed,
                "符号反転は符号なし整数へは型検査が拒否するため到達しない"
            );
            (format!("{ty_name} {value}"), format!("0u - (u64){value}"))
        } else {
            let rhs = names
                .right
                .as_deref()
                .expect("二項演算は割当て済みの右引数名を持つ");
            let expr = match plan.op {
                WrappingOp::Add => format!("0u + (u64){value} + (u64){rhs}"),
                WrappingOp::Sub => format!("0u + (u64){value} - (u64){rhs}"),
                WrappingOp::Mul => format!("1u * (u64){value} * (u64){rhs}"),
                WrappingOp::Neg | WrappingOp::Div | WrappingOp::Rem => {
                    unreachable!("neg・div・remは別の分岐で処理済み")
                }
            };
            (format!("{ty_name} {value}, {ty_name} {rhs}"), expr)
        };
        lines.push(format!("static inline {ty_name} {function}({params}) {{"));
        if plan.signed {
            let max = format!("INT{bits}_MAX");
            let min = format!("INT{bits}_MIN");
            lines.push(format!(
                "    {unsigned_ty_name} {bits_name} = ({unsigned_ty_name})({expr});"
            ));
            lines.push(format!(
                "    if ({bits_name} <= ({unsigned_ty_name}){max}) {{ return ({ty_name}){bits_name}; }}"
            ));
            lines.push(format!(
                "    return ({ty_name})({bits_name} - ({unsigned_ty_name}){max} - 1) + {min};"
            ));
        } else {
            lines.push(format!("    return ({unsigned_ty_name})({expr});"));
        }
    }
    lines.push("}".to_string());
    lines.join("\n")
}
