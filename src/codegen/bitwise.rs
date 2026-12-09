use super::integer_bits;
use crate::cnames::{BitwiseHelperNames, integer_name};
use crate::types::{BitwiseOp, BitwisePlan, ResolvedType};

/// ビット単位論理演算1件のヘルパ本体を組み立てます。
///
/// 入力をいったん64bit符号なしへ変換してから演算することで、Cの整数拡張が符号bitを
/// 巻き込むのを避けます。Notを全1とのXorで表すのも同じ理由で、Cの `~` を直接使うと
/// 拡張後の符号bit反転や負のゼロを持ち込みうるためです
/// （根拠はWG14 N1570 6.3.1.1, 6.3.1.3, 6.5.10-12, 7.20.1.1）。符号付き型だけ、結果bitsを
/// 範囲内で符号付きへ戻します。停止入口や診断引数は持ちません。
pub(super) fn bitwise_helper(plan: &BitwisePlan, names: &BitwiseHelperNames) -> String {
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

    let symbol = match plan.op {
        BitwiseOp::And => Some('&'),
        BitwiseOp::Or => Some('|'),
        BitwiseOp::Xor => Some('^'),
        BitwiseOp::Not => None,
    };
    let (params, expr) = match symbol {
        None => (
            format!("{ty_name} {value}"),
            format!("UINT64_MAX ^ (u64){value}"),
        ),
        Some(symbol) => {
            let rhs = names
                .right
                .as_deref()
                .expect("二項ビット演算は割当て済みの右引数名を持つ");
            (
                format!("{ty_name} {value}, {ty_name} {rhs}"),
                format!("(u64){value} {symbol} (u64){rhs}"),
            )
        }
    };

    let mut body = format!("static inline {ty_name} {function}({params}) {{\n");
    body.push_str(&format!(
        "    {unsigned_ty_name} {bits_name} = ({unsigned_ty_name})({expr});\n"
    ));

    if plan.signed {
        let max = format!("INT{bits}_MAX");
        let min = format!("INT{bits}_MIN");
        body.push_str(&format!(
            "    if ({bits_name} <= ({unsigned_ty_name}){max}) {{ return ({ty_name}){bits_name}; }}\n"
        ));
        body.push_str(&format!(
            "    return ({ty_name})({bits_name} - ({unsigned_ty_name}){max} - 1) + {min};\n"
        ));
    } else {
        body.push_str(&format!("    return {bits_name};\n"));
    }
    body.push('}');
    body
}
