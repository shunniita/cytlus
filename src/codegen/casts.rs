use super::{integer_bits, integer_is_signed};
use crate::cnames::integer_name;
use crate::types::{CIntSign, CastPlan, IntWidth, ResolvedType};

/// 範囲検査に必要な比較だけを、変換元の型どうしの形で並べます。
///
/// 「変換先の MIN/MAX と比較」を素朴に生成すると符号混在で壊れます。`u64` の値 5 に対する
/// `value < (i64)INT64_MIN` は `INT64_MIN` が `u64` へ変換されて 2^63 になり、正常な
/// 小さい値まで範囲外と判定されます。すべての比較を変換元の型 S どうしで行い、境界定数へ
/// `(S)` の明示 cast を付けることで、C の usual arithmetic conversions を経由させません。
///
/// 各行の境界定数が S で表現できることは行ごとに言えます（例: unsigned→signed で
/// Wt <= Ws のとき Tmax = 2^(Wt-1)-1 < 2^Ws-1）。したがって `(S)` cast は値を変えません。
/// unsigned が変換元のとき下限検査を出さないことが、上の誤判定を構造的に排除します。
fn range_checks(source: &ResolvedType, target: &ResolvedType, value: &str) -> Vec<String> {
    let s = integer_name(source);
    let (source_bits, target_bits) = (integer_bits(source), integer_bits(target));
    let lower = |bound: String| format!("{value} < ({s}){bound}");
    let upper = |bound: String| format!("{value} > ({s}){bound}");

    let target_max = if integer_is_signed(target) {
        (1u128 << (target_bits - 1)) - 1
    } else {
        (1u128 << target_bits) - 1
    };
    // `-2147483648` は MSVC では正の値になるため、どの処理系でも int に収まる綴りで書く
    let target_min = format!("(-{} - 1)", (1u128 << (target_bits - 1)) - 1);

    match (integer_is_signed(source), integer_is_signed(target)) {
        (true, true) if target_bits >= source_bits => Vec::new(),
        (true, true) => vec![lower(target_min), upper(target_max.to_string())],
        (false, false) if target_bits >= source_bits => Vec::new(),
        (false, false) => vec![upper(target_max.to_string())],
        (true, false) if target_bits >= source_bits => vec![lower("0".to_string())],
        (true, false) => vec![lower("0".to_string()), upper(target_max.to_string())],
        (false, true) if target_bits > source_bits => Vec::new(),
        (false, true) => vec![upper(target_max.to_string())],
    }
}

fn target_limits(target: &ResolvedType) -> (&'static str, &'static str) {
    match target {
        ResolvedType::Int {
            width,
            signed: true,
        } => match width {
            IntWidth::W8 => ("INT8_MIN", "INT8_MAX"),
            IntWidth::W16 => ("INT16_MIN", "INT16_MAX"),
            IntWidth::W32 => ("INT32_MIN", "INT32_MAX"),
            IntWidth::W64 => ("INT64_MIN", "INT64_MAX"),
        },
        ResolvedType::Int {
            width,
            signed: false,
        } => match width {
            IntWidth::W8 => ("0", "UINT8_MAX"),
            IntWidth::W16 => ("0", "UINT16_MAX"),
            IntWidth::W32 => ("0", "UINT32_MAX"),
            IntWidth::W64 => ("0", "UINT64_MAX"),
        },
        ResolvedType::CInt(kind) => kind.limits(),
        _ => unreachable!("a cast plan holds only integer or C integer types"),
    }
}

fn source_sign(source: &ResolvedType) -> CIntSign {
    match source {
        ResolvedType::Int { signed: true, .. } => CIntSign::Signed,
        ResolvedType::Int { signed: false, .. } => CIntSign::Unsigned,
        ResolvedType::CInt(kind) => kind.sign(),
        _ => unreachable!("a cast plan holds only integer or C integer types"),
    }
}

fn c_int_cast_check(source: &ResolvedType, target: &ResolvedType, value: &str) -> String {
    let (tmin, tmax) = target_limits(target);
    // 境界を定数で書くと、型の範囲から必ず偽になる組で GCC の -Wtype-limits が出る。複合リテラルは定数式ではない。
    let unsigned_check = || format!("(uintmax_t){value} > (uintmax_t){{ {tmax} }}");
    let signed_check = || {
        format!(
            "(intmax_t){value} < (intmax_t){{ {tmin} }} || ({value} > 0 && (uintmax_t){value} > (uintmax_t){{ {tmax} }})"
        )
    };
    match source_sign(source) {
        CIntSign::Unsigned => unsigned_check(),
        CIntSign::Signed => signed_check(),
        CIntSign::ImplementationDefined => {
            format!(
                "(CHAR_MIN < 0) ? ({}) : ({})",
                signed_check(),
                unsigned_check()
            )
        }
    }
}

fn cast_c_type(ty: &ResolvedType) -> String {
    match ty {
        ResolvedType::Int { .. } => integer_name(ty),
        ResolvedType::CInt(kind) => kind.c_spelling().to_string(),
        ResolvedType::Char => "u32".to_string(),
        _ => unreachable!("a cast plan holds only integer, C integer or char types"),
    }
}

/// `u32 as char` の検査です。スカラー値でない範囲（上限超過とサロゲート）を停止させます。
/// 定数は変換元の型へ明示キャストし、符号の混在による警告を出しません。
fn char_cast_check(value: &str) -> String {
    format!("{value} > (u32)0x10FFFF || ({value} >= (u32)0xD800 && {value} <= (u32)0xDFFF)")
}

pub(super) fn cast_condition(plan: &CastPlan, value: &str) -> Option<String> {
    plan.needs_check().then(|| {
        if plan.target == ResolvedType::Char {
            char_cast_check(value)
        } else if plan.source.is_c_int() || plan.target.is_c_int() {
            c_int_cast_check(&plan.source, &plan.target, value)
        } else {
            range_checks(&plan.source, &plan.target, value).join(" || ")
        }
    })
}

/// 変換組ひとつぶんのヘルパ関数を組み立てます。
///
/// オペランドは引数で 1 回だけ受け取ります。C の関数呼び出しは実引数をちょうど 1 回
/// 評価するので、オペランドの単一評価は言語仕様の側で保証されます。
///
/// 固定幅整数どうしは、検査が 1 つも要らない拡大方向でもヘルパは生成します。生成形を
/// 1 つに保つと、範囲検査の有無を決めるのが分類表だけになり、ビルド profile や C 処理系に
/// 依存する要素が無くなります。
pub(super) fn cast_helper(plan: &CastPlan, name: &str, value: &str, trap: Option<&str>) -> String {
    let source = cast_c_type(&plan.source);
    let target = cast_c_type(&plan.target);

    let mut lines = vec![format!(
        "static inline {target} {name}({source} {value}) {{"
    )];
    if plan.needs_check() {
        let trap = trap.expect("a checked conversion requires the trap entry");
        if plan.target == ResolvedType::Char {
            let check = char_cast_check(value);
            lines.push(format!("    if ({check}) {{ {trap}(); }}"));
        } else if matches!(
            (&plan.source, &plan.target),
            (ResolvedType::Int { .. }, ResolvedType::Int { .. })
        ) {
            for check in range_checks(&plan.source, &plan.target, value) {
                lines.push(format!("    if ({check}) {{ {trap}(); }}"));
            }
        } else {
            let check = c_int_cast_check(&plan.source, &plan.target, value);
            lines.push(format!("    if ({check}) {{ {trap}(); }}"));
        }
    }
    lines.push(format!("    return ({target}){value};"));
    lines.push("}".to_string());
    lines.join("\n")
}
