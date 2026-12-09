use crate::types::{FloatEmission, FloatOp, FloatPlan, FloatWidth};

impl super::CodeGenerator<'_> {
    pub(super) fn float_format_checks(&self) -> String {
        let used = self.float_use.get();
        if !used.f32 && !used.f64 {
            return String::new();
        }
        let mut checks = String::from("#include <float.h>\n");
        if used.f32 {
            checks.push_str(
                "#if FLT_RADIX != 2 || FLT_MANT_DIG != 24 || FLT_MIN_EXP != -125 || FLT_MAX_EXP != 128\n\
                 #error \"Cytlus f32 requires C float to be IEEE 754 binary32; see docs/LANGUAGE_SPEC.md#c-float-format\"\n\
                 #endif\n",
            );
        }
        if used.f64 {
            checks.push_str(
                "#if FLT_RADIX != 2 || DBL_MANT_DIG != 53 || DBL_MIN_EXP != -1021 || DBL_MAX_EXP != 1024\n\
                 #error \"Cytlus f64 requires C double to be IEEE 754 binary64; see docs/LANGUAGE_SPEC.md#c-float-format\"\n\
                 #endif\n",
            );
        }
        checks
    }

    pub(super) fn emit_float(&self, value: FloatEmission) -> String {
        self.record_float_use(match value {
            FloatEmission::F32(_) => FloatWidth::F32,
            FloatEmission::F64(_) => FloatWidth::F64,
        });
        emit_float(value)
    }

    pub(super) fn float_helper(&self, plan: &FloatPlan, name: &str, trap: Option<&str>) -> String {
        self.record_float_use(plan.width);
        float_helper(plan, name, trap)
    }
}

pub(super) fn emit_float(value: FloatEmission) -> String {
    let (fraction, exponent, fraction_bits, bias, suffix, negative) = match value {
        FloatEmission::F32(bits) => (
            u64::from(bits & 0x7fffff),
            (bits >> 23) & 0xff,
            23,
            127,
            "f",
            bits >> 31 != 0,
        ),
        FloatEmission::F64(bits) => (
            bits & 0xfffffffffffff,
            ((bits >> 52) & 0x7ff) as u32,
            52,
            1023,
            "",
            bits >> 63 != 0,
        ),
    };
    let sign = if negative { "-" } else { "" };
    if exponent == 0 && fraction == 0 {
        return format!("{sign}0x0p+0{suffix}");
    }
    let (mantissa, power) = if exponent == 0 {
        (fraction, 1 - bias - fraction_bits)
    } else {
        (
            fraction | (1u64 << fraction_bits),
            exponent as i32 - bias - fraction_bits,
        )
    };
    format!("{sign}0x{mantissa:x}p{power:+}{suffix}")
}

pub(super) fn float_helper(plan: &FloatPlan, name: &str, trap: Option<&str>) -> String {
    let ty = match plan.width {
        FloatWidth::F32 => "float",
        FloatWidth::F64 => "double",
    };
    let op = match plan.op {
        FloatOp::Add => "+",
        FloatOp::Sub => "-",
        FloatOp::Mul => "*",
        FloatOp::Div => "/",
    };
    let guard = if plan.op == FloatOp::Div {
        let trap = trap.expect("a float division implies needs_trap");
        let zero = if plan.width == FloatWidth::F32 {
            "0.0f"
        } else {
            "0.0"
        };
        format!("    if (rhs == {zero}) {{ {trap}(); }}\n")
    } else {
        String::new()
    };
    format!(
        "static inline {ty} {name}({ty} lhs, {ty} rhs) {{\n{guard}    volatile {ty} result = lhs {op} rhs;\n    return result;\n}}"
    )
}
