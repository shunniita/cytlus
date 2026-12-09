use std::collections::HashSet;
use std::fmt::Write;

use crate::ast::{Expression, ModuleId};
use crate::lexer::Lexer;
use crate::modules::{BundledStd, LoadedProgram};
use crate::parser::Parser;
use crate::semantic::dependency_expressions;
use crate::types::{IntWidth, ResolvedType};

const WIDTHS: [IntWidth; 4] = [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64];

#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub(crate) enum CheckedOperation {
    Add,
    Sub,
    Neg,
    Mul,
    Div,
    Rem,
    Shl,
    Shr,
}

impl CheckedOperation {
    const ALL: [Self; 8] = [
        Self::Add,
        Self::Sub,
        Self::Neg,
        Self::Mul,
        Self::Div,
        Self::Rem,
        Self::Shl,
        Self::Shr,
    ];

    pub(crate) fn named(name: &str) -> Option<Self> {
        let stem = name.strip_prefix("checked_")?;
        Self::ALL.into_iter().find(|op| op.stem() == stem)
    }

    pub(crate) fn stem(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Sub => "sub",
            Self::Neg => "neg",
            Self::Mul => "mul",
            Self::Div => "div",
            Self::Rem => "rem",
            Self::Shl => "shl",
            Self::Shr => "shr",
        }
    }

    pub(crate) fn arity(self) -> usize {
        match self {
            Self::Add | Self::Sub | Self::Mul | Self::Div | Self::Rem | Self::Shl | Self::Shr => 2,
            Self::Neg => 1,
        }
    }

    pub(crate) fn signed_only(self) -> bool {
        self == Self::Neg
    }

    pub(crate) fn function_name(self, ty: &ResolvedType) -> String {
        let ResolvedType::Int { width, signed } = ty else {
            unreachable!("checked operations only resolve integer arguments");
        };
        format!("{}_{}", self.stem(), type_name(width.bits(), *signed))
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) struct CheckedOperations {
    pub(crate) standard_module: ModuleId,
    pub(crate) helper_module: Option<ModuleId>,
}

fn type_name(bits: u32, signed: bool) -> String {
    let prefix = if signed { 'i' } else { 'u' };
    format!("{prefix}{bits}")
}

pub(crate) fn attach(loaded: &mut LoadedProgram, std: BundledStd) -> CheckedOperations {
    let modules: HashSet<_> = loaded
        .program
        .imports
        .iter()
        .filter(|import| import.name.value == "std" && import.target_module == std.module)
        .map(|import| import.module)
        .collect();
    let mut needed: HashSet<_> = loaded
        .program
        .functions
        .iter()
        .filter(|function| modules.contains(&function.module))
        .flat_map(|function| dependency_expressions(&function.body))
        .filter_map(checked_call)
        .collect();
    if needed.contains(&CheckedOperation::Rem) {
        needed.insert(CheckedOperation::Div);
    }
    if !needed.is_empty() {
        let source = module_source(&needed);
        // 加算だけを使う失敗では、公開のSourceMapの内容を維持する。
        let display_path = if needed.len() == 1 && needed.contains(&CheckedOperation::Add) {
            "<cytlus:checked-add>"
        } else {
            "<cytlus:checked-operations>"
        };
        let base = loaded.sources.push(display_path, &source);
        let mut parser = Parser::new(Lexer::with_base(source, base));
        let helpers = parser.parse_program();
        assert!(
            parser.diagnostics.is_empty(),
            "invalid compiler-supplied checked operations module"
        );
        loaded
            .program
            .imports
            .extend(helpers.imports.into_iter().map(|mut import| {
                import.module = std.next_module;
                import.target_module = std.module;
                import
            }));
        loaded
            .program
            .functions
            .extend(helpers.functions.into_iter().map(|mut function| {
                function.module = std.next_module;
                function
            }));
    }
    CheckedOperations {
        standard_module: std.module,
        helper_module: (!needed.is_empty()).then_some(std.next_module),
    }
}

fn checked_call(expression: &Expression) -> Option<CheckedOperation> {
    let Expression::Call {
        function,
        type_arguments: None,
        arguments,
        ..
    } = expression
    else {
        return None;
    };
    let Expression::Identifier(name) = function.as_ref() else {
        return None;
    };
    let operation = CheckedOperation::named(&name.value)?;
    (arguments.len() == operation.arity()).then_some(operation)
}

#[cfg(test)]
#[test]
fn only_calls_without_type_arguments_attach_checked_helpers() {
    use crate::modules::{InMemoryModuleSource, load_for_compilation};

    for (call, expected) in [
        ("checked_add::<i32>(1, 2)", false),
        ("checked_add(1, 2)", true),
    ] {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "main.cyt",
            format!("import std; fn main() {{ let value = {call}; }}"),
        );
        let (mut loaded, std) = load_for_compilation("main.cyt", &sources).unwrap();
        let checked = attach(&mut loaded, std.unwrap());
        assert_eq!(checked.helper_module.is_some(), expected);
        assert_eq!(
            loaded
                .sources
                .files()
                .iter()
                .any(|file| file.display_path == "<cytlus:checked-add>"),
            expected
        );
    }
}

#[cfg(test)]
#[test]
fn checked_shift_helpers_attach_independently_with_standard_option_signatures() {
    use crate::modules::{InMemoryModuleSource, load_for_compilation};
    use crate::types::{FunctionId, ParameterPassing, ParameterType};
    use crate::validated::analyze_program;

    let integer_types = [
        ("i8", IntWidth::W8, true),
        ("u8", IntWidth::W8, false),
        ("i16", IntWidth::W16, true),
        ("u16", IntWidth::W16, false),
        ("i32", IntWidth::W32, true),
        ("u32", IntWidth::W32, false),
        ("i64", IntWidth::W64, true),
        ("u64", IntWidth::W64, false),
    ];
    let mut empty_sources = InMemoryModuleSource::new();
    empty_sources.add_file("main.cyt", "import std; fn main() {}");
    let (_, unused_std) = load_for_compilation("main.cyt", &empty_sources).unwrap();
    assert!(unused_std.is_none());

    for (body, stems) in [
        ("let _ = std.Option::<i32>::None();", &[][..]),
        ("checked_shl(1, 2);", &["shl"][..]),
        ("checked_shr(1, 2);", &["shr"][..]),
        ("checked_shr(1, 2); checked_shl(1, 2);", &["shl", "shr"]),
        ("checked_rem(1, 2);", &["div", "rem"]),
    ] {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("main.cyt", format!("import std; fn main() {{ {body} }}"));
        let (mut loaded, std) = load_for_compilation("main.cyt", &sources).unwrap();
        let std = std.unwrap();
        let standard_module = std.module;
        let checked = attach(&mut loaded, std);
        assert_eq!(checked.helper_module.is_some(), !stems.is_empty(), "{body}");

        let program = &loaded.program;
        let validated = analyze_program(program, Some(checked), None).unwrap();
        let helpers: Vec<_> = program
            .functions
            .iter()
            .enumerate()
            .filter(|(_, function)| Some(function.module) == checked.helper_module)
            .collect();
        let expected = stems.iter().flat_map(|stem| {
            integer_types.map(|(suffix, width, signed)| {
                (
                    format!("{stem}_{suffix}"),
                    ResolvedType::Int { width, signed },
                )
            })
        });
        assert_eq!(helpers.len(), stems.len() * integer_types.len(), "{body}");
        for ((index, helper), (name, ty)) in helpers.into_iter().zip(expected) {
            assert_eq!(helper.name.value, name);
            let signature = validated.function_signature(FunctionId(index));
            let param = ParameterType {
                ty: ty.clone(),
                passing: ParameterPassing::Value,
            };
            assert_eq!(signature.params, [param.clone(), param], "{name}");

            let ResolvedType::Enum(option) = signature.return_type else {
                panic!("{name}: expected an enum, got {:?}", signature.return_type);
            };
            let declaration = &program.enums[validated.enum_source_index(option)];
            assert_eq!(declaration.module, standard_module, "{name}");
            assert_eq!(declaration.name.value, "Option", "{name}");
            let some = validated.enum_schema(option).variant("Some").unwrap();
            assert_eq!(some.payload.len(), 1, "{name}");
            assert_eq!(some.payload[0].ty, ty, "{name}");
        }
    }
}

fn module_source(needed: &HashSet<CheckedOperation>) -> String {
    let mut source = String::from("import std;\n");
    for operation in CheckedOperation::ALL
        .into_iter()
        .filter(|op| needed.contains(op))
    {
        let signedness: &[bool] = if operation.signed_only() {
            &[true]
        } else {
            &[true, false]
        };
        for width in WIDTHS {
            for &signed in signedness {
                append_definition(&mut source, operation, width, signed);
            }
        }
    }
    source
}

fn append_definition(
    source: &mut String,
    operation: CheckedOperation,
    width: IntWidth,
    signed: bool,
) {
    let bits = width.bits();
    let ty = type_name(bits, signed);
    let integer = ResolvedType::Int { width, signed };
    let name = operation.function_name(&integer);
    let min = -(1_i128 << (bits - 1));
    let max = (1_u128 << (bits - u32::from(signed))) - 1;
    // 境界の計算で停止入口が生成されないようにする。
    let overflow = match (operation, signed) {
        (CheckedOperation::Add, _) => addition_overflow(&ty, min, max, signed),
        (CheckedOperation::Sub, true) => format!(
            "(b > 0 && a < wrapping_add(({min}{ty}), b)) || (b < 0 && a > wrapping_add({max}{ty}, b))"
        ),
        (CheckedOperation::Sub, false) => "a < b".to_owned(),
        (CheckedOperation::Neg, _) => format!("a == {min}{ty}"),
        (CheckedOperation::Mul, _) => {
            append_multiplication(source, &name, &ty, bits, signed, min, max);
            return;
        }
        (CheckedOperation::Div, _) => {
            append_division(source, &name, &ty, bits, signed);
            return;
        }
        (CheckedOperation::Rem, _) => {
            let division = CheckedOperation::Div.function_name(&integer);
            writeln!(
                source,
                "fn {name}(a: {ty}, b: {ty}) -> std.Option<{ty}> {{
    return match({division}(a, b)) {{
        std.Option::Some(q) => std.Option::<{ty}>::Some(wrapping_sub(a, wrapping_mul(q, b))),
        std.Option::None() => std.Option::<{ty}>::None()
    }};
}}"
            )
            .expect("writing to a string is infallible");
            return;
        }
        (CheckedOperation::Shl | CheckedOperation::Shr, _) => {
            // 型付けに必要な署名と同梱Optionの具体化を与える
            writeln!(
                source,
                "fn {name}(a: {ty}, b: {ty}) -> std.Option<{ty}> {{
    return std.Option::<{ty}>::Some(a);
}}"
            )
            .expect("writing to a string is infallible");
            return;
        }
    };
    let (parameters, arguments) = if operation.arity() == 1 {
        (format!("a: {ty}"), "a")
    } else {
        (format!("a: {ty}, b: {ty}"), "a, b")
    };
    let wrapping = operation.stem();
    writeln!(
        source,
        "fn {name}({parameters}) -> std.Option<{ty}> {{
    if {overflow} {{ return std.Option::<{ty}>::None(); }}
    return std.Option::<{ty}>::Some(wrapping_{wrapping}({arguments}));
}}"
    )
    .expect("writing to a string is infallible");
}

fn addition_overflow(ty: &str, min: i128, max: u128, signed: bool) -> String {
    if signed {
        format!(
            "(b > 0 && a > wrapping_sub({max}{ty}, b)) || (b < 0 && a < wrapping_sub(({min}{ty}), b))"
        )
    } else {
        format!("a > wrapping_sub({max}{ty}, b)")
    }
}

fn append_division(source: &mut String, name: &str, ty: &str, bits: u32, signed: bool) {
    let sign_bit = 1_i128 << (bits - 1);
    let (top, magnitudes, compare, apply_sign) = if signed {
        (
            -sign_bit,
            format!(
                "    if b == -1 {{
        if a == top {{ return std.Option::<{ty}>::None(); }}
        return std.Option::<{ty}>::Some(wrapping_neg(a));
    }}
    let mut input = a;
    let mut divisor = b;
    if input < 0 {{ input = wrapping_neg(input); }}
    if divisor < 0 {{ divisor = wrapping_neg(divisor); }}
"
            ),
            "(remainder ^ top) >= (divisor ^ top)",
            "    if (a < 0) != (b < 0) { quotient = wrapping_neg(quotient); }\n",
        )
    } else {
        (
            sign_bit,
            "    let mut input = a;\n    let divisor = b;\n".to_owned(),
            "remainder >= divisor",
            "",
        )
    };
    // 余りは読み込んだ上位桁の値以下なので、次の1ビットを加えても幅内に収まる。
    writeln!(
        source,
        "fn {name}(a: {ty}, b: {ty}) -> std.Option<{ty}> {{
    if b == 0 {{ return std.Option::<{ty}>::None(); }}
    if a == 0 || b == 1 {{ return std.Option::<{ty}>::Some(a); }}
    let top: {ty} = {top};
{magnitudes}    let mut quotient: {ty} = 0;
    let mut remainder: {ty} = 0;
    let mut remaining: i32 = {bits};
    while remaining != 0 {{
        let digit = (input & top) != 0;
        input = wrapping_add(input, input);
        quotient = wrapping_add(quotient, quotient);
        remainder = wrapping_add(remainder, remainder);
        if digit {{ remainder = wrapping_add(remainder, 1); }}
        if {compare} {{
            remainder = wrapping_sub(remainder, divisor);
            quotient = wrapping_add(quotient, 1);
        }}
        remaining = wrapping_sub(remaining, 1);
    }}
{apply_sign}    return std.Option::<{ty}>::Some(quotient);
}}"
    )
    .expect("writing to a string is infallible");
}

fn append_multiplication(
    source: &mut String,
    name: &str,
    ty: &str,
    bits: u32,
    signed: bool,
    min: i128,
    max: u128,
) {
    if bits == 64 {
        append_wide_multiplication(source, name, ty, signed, min, max);
        return;
    }
    let wide = if signed { "i64" } else { "u64" };
    let overflow = if signed {
        format!("product < {min} || product > {max}")
    } else {
        format!("product > {max}")
    };
    writeln!(
        source,
        "fn {name}(a: {ty}, b: {ty}) -> std.Option<{ty}> {{
    let product = wrapping_mul(a as {wide}, b as {wide});
    if {overflow} {{ return std.Option::<{ty}>::None(); }}
    return std.Option::<{ty}>::Some(wrapping_mul(a, b));
}}"
    )
    .expect("writing to a string is infallible");
}

fn append_wide_multiplication(
    source: &mut String,
    name: &str,
    ty: &str,
    signed: bool,
    min: i128,
    max: u128,
) {
    let overflow = addition_overflow(ty, min, max, signed);
    let limit = if signed {
        3_037_000_499_u64
    } else {
        4_294_967_295
    };
    let magnitudes = if signed {
        format!(
            "    if a == {min} {{
        if b == 1 {{ return std.Option::<{ty}>::Some(a); }}
        return std.Option::<{ty}>::None();
    }}
    if b == {min} {{
        if a == 1 {{ return std.Option::<{ty}>::Some(b); }}
        return std.Option::<{ty}>::None();
    }}
    let mut step = a;
    if step < 0 {{ step = wrapping_neg(step); }}
    let mut factor = b;
    if factor < 0 {{ factor = wrapping_neg(factor); }}
"
        )
    } else {
        "    let mut step = a;\n    let mut factor = b;\n".to_owned()
    };
    let apply_sign = if signed {
        "    if (a < 0) != (b < 0) { step = wrapping_neg(step); }\n"
    } else {
        ""
    };
    // 途中の項が同符号なので、必要な項の倍増が値域外なら積も値域外になる。
    writeln!(
        source,
        "fn mul_sum_overflows_{ty}(a: {ty}, b: {ty}) -> bool {{ return {overflow}; }}
fn {name}(a: {ty}, b: {ty}) -> std.Option<{ty}> {{
    if a == 0 || b == 0 {{ return std.Option::<{ty}>::Some(0); }}
{magnitudes}    if step <= {limit} && factor <= {limit} {{
        return std.Option::<{ty}>::Some(wrapping_mul(a, b));
    }}
    if step > {limit} && factor > {limit} {{ return std.Option::<{ty}>::None(); }}
    if step < factor {{
        let old_step = step;
        step = factor;
        factor = old_step;
    }}
{apply_sign}    let mut mask: {ty} = 1;
    let mut value: {ty} = 0;
    while mask != 0 {{
        if (factor & mask) != 0 {{
            if mul_sum_overflows_{ty}(value, step) {{ return std.Option::<{ty}>::None(); }}
            value = wrapping_add(value, step);
        }}
        mask = wrapping_add(mask, mask);
        if (factor & wrapping_sub(0, mask)) == 0 {{ return std.Option::<{ty}>::Some(value); }}
        if mul_sum_overflows_{ty}(step, step) {{ return std.Option::<{ty}>::None(); }}
        step = wrapping_add(step, step);
    }}
    return std.Option::<{ty}>::Some(value);
}}"
    )
    .expect("writing to a string is infallible");
}
