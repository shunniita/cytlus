use std::{collections::BTreeMap, sync::Arc};

use super::{Diagnostic, Program, ResolvedType, TypeSyntax, primitive_type};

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

pub(super) fn array_length(
    syntax: crate::types::ArrayLengthSyntax,
    evaluated: Option<u64>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<u64> {
    let Some(magnitude) = syntax.literal_magnitude() else {
        return evaluated;
    };
    if magnitude.value() == 0 {
        diagnostics.push(Diagnostic::new(
            "an array type cannot declare zero elements",
            syntax.span(),
        ));
        None
    } else {
        Some(magnitude.value())
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct ConstFacts {
    pub(crate) array_lengths: Arc<ArrayLengths>,
    pub(crate) index: ConstIndex,
    pub(crate) bodies: Vec<TypedConstBody>,
    pub(crate) values: Vec<evaluate::ConstantValue>,
}

pub(crate) struct ConstPreparation {
    pub(crate) facts: Arc<ConstFacts>,
    pub(crate) diagnostics: Vec<Diagnostic>,
}

pub(crate) fn prepare(program: &Program) -> ConstPreparation {
    let mut result = ConstPreparation {
        facts: Arc::default(),
        diagnostics: Vec::new(),
    };
    let Some(syntax) = &program.const_syntax else {
        let facts = Arc::make_mut(&mut result.facts);
        facts.index = ConstIndex::for_program(program);
        return result;
    };
    let mut index = ConstIndex::collect(program, &mut result.diagnostics);
    let functions = if program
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
    let checked = check::check_declarations(program, &index, &mut budget, &mut result.diagnostics);
    let mut bodies = checked.bodies;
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
            ConstRoot::ArrayLength(span) => {
                let value = match evaluator.evaluate_array_length(body, &mut budget) {
                    Ok(ir::TypedScalar::Integer { value, .. })
                        if value > 0 && value <= i128::from(i64::MAX) =>
                    {
                        Some(value as u64)
                    }
                    Ok(value) => {
                        let message = match value {
                            ir::TypedScalar::Bool(_) => "array length must be an integer",
                            ir::TypedScalar::Integer { value: 0, .. } => {
                                "an array type cannot declare zero elements"
                            }
                            ir::TypedScalar::Integer { value, .. } if value < 0 => {
                                "array length must be positive"
                            }
                            _ => "array length cannot exceed i64::MAX",
                        };
                        result.diagnostics.push(Diagnostic::new(message, span));
                        None
                    }
                    Err(error) => {
                        error.report(span, &mut result.diagnostics);
                        None
                    }
                };
                array_lengths.insert((span.start, span.end), value);
            }
            ConstRoot::Function(_) => {}
        }
    }
    let values = evaluator.values;
    result.facts = Arc::new(ConstFacts {
        array_lengths: Arc::new(array_lengths),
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
