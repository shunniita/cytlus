use std::{collections::BTreeMap, sync::Arc};

use super::{Diagnostic, Program, ResolvedType, TypeSyntax, primitive_type};
use crate::ast::{ConstSyntax, ModuleId};
use crate::diagnostic::Span;

mod budget;
pub(super) mod check;
#[cfg(test)]
mod check_tests;
mod dependencies;
mod evaluate;
#[cfg(test)]
mod evaluate_tests;
mod index;
mod ir;
#[cfg(test)]
mod length_tests;
pub(super) mod runtime;
#[cfg(test)]
mod tests;
pub(super) mod uses;
pub(crate) use index::{ConstId, ConstIndex};
pub(crate) use ir::{ConstRoot, TypedConstBody, TypedScalar};

pub(crate) type ArrayLengths = BTreeMap<(usize, usize), Option<u64>>;

const ZERO_ELEMENTS: &str = "an array type cannot declare zero elements";

/// 真偽値の結果は `None` で渡します。
fn positive_length(
    value: Option<i128>,
    (subject, zero): (&str, &str),
    span: Span,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<u64> {
    let message = match value {
        Some(value) if value > 0 && value <= i128::from(i64::MAX) => return Some(value as u64),
        Some(0) => zero.to_owned(),
        Some(value) if value < 0 => format!("{subject} must be positive"),
        Some(_) => format!("{subject} cannot exceed i64::MAX"),
        None => format!("{subject} must be an integer"),
    };
    diagnostics.push(Diagnostic::new(message, span));
    None
}

fn fixed_capacity(
    value: Option<i128>,
    span: Span,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<u64> {
    let subject = (
        "fixed allocator capacity",
        "a fixed allocator cannot have zero capacity",
    );
    positive_length(value, subject, span, diagnostics)
}

pub(super) fn array_length(
    syntax: crate::types::ArrayLengthSyntax,
    evaluated: Option<u64>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<u64> {
    let Some(magnitude) = syntax.literal_magnitude() else {
        return evaluated;
    };
    if magnitude.value() == 0 {
        diagnostics.push(Diagnostic::new(ZERO_ELEMENTS, syntax.span()));
        None
    } else {
        Some(magnitude.value())
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct ConstFacts {
    pub(crate) array_lengths: Arc<ArrayLengths>,
    /// `alloc.fixed` と `array.fixed` の引数の位置ごとの容量。診断済みの位置は `None`。
    pub(crate) capacities: ArrayLengths,
    pub(crate) index: ConstIndex,
    pub(crate) bodies: Vec<TypedConstBody>,
    pub(crate) values: Vec<evaluate::ConstantValue>,
}

pub(crate) struct ConstPreparation {
    pub(crate) facts: Arc<ConstFacts>,
    pub(crate) diagnostics: Vec<Diagnostic>,
}

#[cfg(test)]
pub(crate) fn prepare(program: &Program) -> ConstPreparation {
    prepare_with_sources(program, None)
}

/// 固定領域を作る関数を持つ同梱モジュールです。
#[derive(Debug, Clone, Copy, Default)]
struct FixedModules {
    alloc: Option<ModuleId>,
    array: Option<ModuleId>,
}

pub(crate) fn prepare_with_sources(
    program: &Program,
    sources: Option<&crate::source_map::SourceMap>,
) -> ConstPreparation {
    let modules = sources.map_or_else(FixedModules::default, |sources| FixedModules {
        alloc: sources.bundled_alloc_module,
        array: sources.bundled_array_module,
    });
    let mut result = ConstPreparation {
        facts: Arc::default(),
        diagnostics: Vec::new(),
    };
    let no_syntax = ConstSyntax::default();
    let syntax = match &program.const_syntax {
        Some(syntax) => syntax,
        // 同梱の `array` は必ず `alloc` を読み込む。
        None if modules.alloc.is_some() => &no_syntax,
        None => {
            let facts = Arc::make_mut(&mut result.facts);
            facts.index = ConstIndex::for_program(program);
            return result;
        }
    };
    let mut index = ConstIndex::collect(program, syntax, &mut result.diagnostics);
    let functions = if program.const_syntax.is_none() {
        // 定数構文がないと後段は同じ診断の重複を除かないため、宣言をここで重ねて診断しない。
        Vec::new()
    } else if program
        .functions
        .iter()
        .any(|f| !f.type_parameters.is_empty())
        || super::generic_types::requires_instantiation(program)
    {
        let declarations = super::generic_types::collect_with_constants(
            program,
            &index,
            Default::default(),
            &mut result.diagnostics,
        );
        super::generic_types::collect_function_declarations_with_constants(
            program,
            &declarations,
            &index,
            &mut result.diagnostics,
        )
        .function_names
    } else {
        super::collect_globals_with_constants(
            program,
            &index,
            Default::default(),
            &mut result.diagnostics,
        )
        .function_names
    };
    index.retain_functions(program, &functions, &result.diagnostics);
    let mut budget = budget::Budget::default();
    let checked = check::check_declarations(
        program,
        syntax,
        &index,
        modules,
        &mut budget,
        &mut result.diagnostics,
    );
    let mut bodies = checked.bodies;
    let mut capacities = checked.capacities;
    bodies.sort_by_key(|body| {
        let span = dependencies::root_span(body.owner, program, &index);
        (span.start, span.end)
    });
    let invalid = dependencies::validate(
        program,
        &index,
        &bodies,
        checked.failures,
        &mut result.diagnostics,
    );
    let mut evaluator = evaluate::ConstEvaluator::new(&bodies, invalid, index.constants.len());
    let mut array_lengths: ArrayLengths = syntax
        .array_length_expressions
        .keys()
        .map(|&key| (key, None))
        .collect();
    for body in &bodies {
        match body.owner {
            ConstRoot::Constant(_) => {
                if let Err(error) = evaluator.evaluate(body.owner, &mut budget) {
                    error.report(
                        dependencies::root_span(body.owner, program, &index),
                        &mut result.diagnostics,
                    );
                }
            }
            ConstRoot::ArrayLength(span) | ConstRoot::Capacity(span) => {
                let value = match evaluator.evaluate_array_length(body, &mut budget) {
                    Ok(value) => {
                        let value = match value {
                            TypedScalar::Integer { value, .. } => Some(value),
                            TypedScalar::Bool(_) => None,
                        };
                        if matches!(body.owner, ConstRoot::Capacity(_)) {
                            fixed_capacity(value, span, &mut result.diagnostics)
                        } else {
                            let subject = ("array length", ZERO_ELEMENTS);
                            positive_length(value, subject, span, &mut result.diagnostics)
                        }
                    }
                    Err(error) => {
                        error.report(span, &mut result.diagnostics);
                        None
                    }
                };
                let values = match body.owner {
                    ConstRoot::Capacity(_) => &mut capacities,
                    _ => &mut array_lengths,
                };
                values.insert((span.start, span.end), value);
            }
            ConstRoot::Function(_) => {}
        }
    }
    let values = evaluator.values;
    result.facts = Arc::new(ConstFacts {
        array_lengths: Arc::new(array_lengths),
        capacities,
        index,
        bodies,
        values,
    });
    // Runtime pattern checking never visits these expressions.
    for expression in syntax
        .constants
        .iter()
        .map(|constant| &constant.initializer)
        .chain(syntax.array_length_expressions.values())
    {
        super::patterns::report_float_patterns_in_constant(expression, &mut result.diagnostics);
    }
    result
        .diagnostics
        .sort_by_key(|d| (d.span.start, d.span.end));
    result
}

pub(super) const CHAR_UNSUPPORTED: &str = "constant evaluation does not support `char`";

pub(super) fn scalar_type(
    syntax: &TypeSyntax,
    context: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<ResolvedType> {
    if let TypeSyntax::Named {
        name,
        module: None,
        arguments,
        ..
    } = syntax
        && arguments.is_empty()
        && let Some(ty) = primitive_type(name)
    {
        if ty.is_integer() || ty == ResolvedType::Bool {
            return Some(ty);
        }
        if ty == ResolvedType::Char {
            diagnostics.push(Diagnostic::new(CHAR_UNSUPPORTED, syntax.span()));
            return None;
        }
        if let ResolvedType::CInt(kind) = ty {
            diagnostics.push(super::c_int_position_diagnostic(
                kind.cytlus_name(),
                syntax.span(),
            ));
            return None;
        }
    }
    diagnostics.push(Diagnostic::new(
        format!("{context} must be a concrete integer or bool"),
        syntax.span(),
    ));
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ConstantUse {
    pub(crate) id: ConstId,
    pub(crate) value: TypedScalar,
}

pub(crate) fn integer_emission(
    ty: &crate::types::ResolvedType,
    value: i128,
) -> crate::types::IntegerEmission {
    super::typing::integer_emission_of(ty, value).expect("constant integer type")
}
