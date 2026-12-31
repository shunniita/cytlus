use std::collections::HashMap;
use std::ops::Range;

use crate::types::{CastPlan, ExternArgumentCheck};

use super::evaluation::{CallOperand, ValueCandidate};
use super::{
    Diagnostic, FunctionAbi, Parameter, Program, ResolvedType, SemanticModel, Span, TypeSyntax,
    primitive_type,
};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ExternCParameter {
    Argument(usize),
    CallbackState { argument: usize, callback: usize },
    Length { slice: usize, ty: ResolvedType },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ExternCLayout {
    pub(crate) parameters: Vec<ExternCParameter>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct ExternArgumentTable(HashMap<Span, ExternArgumentCheck>);

pub(super) fn external_ids(program: &Program) -> Range<usize> {
    let start = program.functions.len();
    start..start + program.extern_functions.len()
}

impl ExternArgumentTable {
    pub(super) fn for_body(model: &SemanticModel, external: &Range<usize>) -> Self {
        if external.is_empty() {
            return Self::default();
        }
        let extern_calls: HashMap<_, _> = model
            .call_functions
            .entries()
            .iter()
            .filter_map(|&(site, function)| {
                let function = model.canonical_function(function);
                external.contains(&function.0).then_some((site, function))
            })
            .collect();
        let mut entries = HashMap::new();
        for (call, candidate) in &model.evaluation_candidates.values {
            let ValueCandidate::Call { arguments } = candidate else {
                continue;
            };
            let Some(function) = extern_calls.get(call) else {
                continue;
            };
            entries.extend(arguments.iter().filter_map(|argument| match argument {
                CallOperand::Value(value) if value.ty == ResolvedType::Str => {
                    Some((value.span, ExternArgumentCheck::CString))
                }
                _ => None,
            }));
            if let Some(layout) = model.extern_layouts.get(function) {
                entries.extend(
                    layout
                        .parameters
                        .iter()
                        .filter_map(|parameter| length_check(parameter, arguments)),
                );
            }
        }
        Self(entries)
    }

    pub(super) fn at(&self, site: Span) -> Option<&ExternArgumentCheck> {
        self.0.get(&site)
    }

    pub(super) fn checks(&self) -> impl Iterator<Item = (Span, &ExternArgumentCheck)> {
        self.0.iter().map(|(&site, check)| (site, check))
    }
}

fn length_check(
    parameter: &ExternCParameter,
    arguments: &[CallOperand],
) -> Option<(Span, ExternArgumentCheck)> {
    match *parameter {
        ExternCParameter::Argument(_) | ExternCParameter::CallbackState { .. } => None,
        ExternCParameter::Length { slice, ref ty } => {
            let CallOperand::Reference {
                argument,
                ty: slice,
                ..
            } = &arguments[slice]
            else {
                unreachable!("a length parameter describes a slice argument");
            };
            let cast = CastPlan::slice_length(ty);
            cast.needs_check().then(|| {
                (
                    *argument,
                    ExternArgumentCheck::Length {
                        slice: slice.clone(),
                        length: cast.target,
                    },
                )
            })
        }
    }
}

pub(crate) struct SplitParameters {
    pub(super) visible: Vec<usize>,
    pub(crate) layout: Option<ExternCLayout>,
}

fn is_slice(syntax: &TypeSyntax) -> bool {
    matches!(
        syntax,
        TypeSyntax::Reference { referent, .. } if matches!(referent.as_ref(), TypeSyntax::Slice { .. })
    )
}

fn unqualified_type(syntax: &TypeSyntax) -> Option<&str> {
    match syntax {
        TypeSyntax::Named {
            module: None,
            name,
            arguments,
            ..
        } if arguments.is_empty() => Some(name),
        _ => None,
    }
}

/// スライスと長さの仮引数の対応を検査し、Cytlus から見える仮引数と、C での並びに分けます。
///
/// 公開関数で対応が決まらなければ、長さも見える仮引数に残します。本体の検査は、仮引数の一覧と署名を
/// 添字で対応させるためです。
pub(crate) fn split_extern_parameters(
    params: &[Parameter],
    abi: Option<FunctionAbi>,
    diagnostics: &mut Vec<Diagnostic>,
) -> SplitParameters {
    let exported = abi == Some(FunctionAbi::Exported);
    if !(exported || abi == Some(FunctionAbi::External))
        || !params
            .iter()
            .any(|p| p.length_of.is_some() || p.callback_data.is_some() || is_slice(&p.param_type))
    {
        return SplitParameters {
            visible: (0..params.len()).collect(),
            layout: None,
        };
    }

    let before = diagnostics.len();
    let visible: Vec<_> = (0..params.len())
        .filter(|&index| params[index].length_of.is_none())
        .collect();
    let mut argument_at = vec![None; params.len()];
    for (argument, &index) in visible.iter().enumerate() {
        argument_at[index] = Some(argument);
    }
    let mut slice_is_bound = vec![false; params.len()];
    let mut lengths = HashMap::new();
    for (index, parameter) in params.iter().enumerate() {
        let Some(attribute) = &parameter.length_of else {
            continue;
        };
        let name = &attribute.target.value;
        let target = params
            .iter()
            .position(|p| p.binding_name().is_some_and(|n| n.value == *name));
        if let Some(target) = target
            && target != index
            && unqualified_type(&params[target].param_type) == Some("str")
        {
            diagnostics.push(Diagnostic::new(
                "`str` parameters are passed as NUL-terminated strings and cannot have a length parameter",
                attribute.span,
            ));
            continue;
        }
        let Some(target) =
            target.filter(|&target| target != index && is_slice(&params[target].param_type))
        else {
            diagnostics.push(Diagnostic::new(
                format!(
                    "`#[length_of({name})]` must name a slice parameter of the same declaration"
                ),
                attribute.span,
            ));
            continue;
        };
        if std::mem::replace(&mut slice_is_bound[target], true) {
            diagnostics.push(Diagnostic::new(
                format!("slice parameter `{name}` already has a length parameter"),
                attribute.span,
            ));
            continue;
        }
        let Some(ty) = unqualified_type(&parameter.param_type)
            .and_then(primitive_type)
            .filter(|ty| ty.is_integer() || ty.is_c_int())
        else {
            diagnostics.push(Diagnostic::new(
                "a length parameter must have a fixed-width integer or C integer type",
                parameter.param_type.span(),
            ));
            continue;
        };
        lengths.insert(index, (target, ty));
    }
    for (index, parameter) in params.iter().enumerate() {
        if is_slice(&parameter.param_type)
            && parameter.callback_data.is_none()
            && !slice_is_bound[index]
        {
            let name = &parameter
                .binding_name()
                .expect("external C parameters have names")
                .value;
            diagnostics.push(Diagnostic::new(
                format!(
                    "slice parameter `{name}` of an {} needs a length parameter marked `#[length_of({name})]`",
                    if exported { "exported function" } else { "external C function" }
                ),
                parameter.param_type.span(),
            ));
        }
    }
    // `mut` は仮引数の検査が診断するので、ここでは対応が決まらないものとして扱うだけにする。
    let binds_mutable_length = exported
        && params
            .iter()
            .any(|p| p.length_of.is_some() && p.mut_span.is_some());
    let valid = diagnostics.len() == before && !binds_mutable_length;
    let layout = valid.then(|| ExternCLayout {
        parameters: argument_at
            .iter()
            .enumerate()
            .map(|(index, argument)| {
                if let Some(argument) = argument {
                    if let Some(attribute) = &params[index].callback_data
                        && let Some(target) = params.iter().position(|p| {
                            p.binding_name()
                                .is_some_and(|n| n.value == attribute.target.value)
                        })
                        && let Some(callback) = argument_at[target]
                    {
                        return ExternCParameter::CallbackState {
                            argument: *argument,
                            callback,
                        };
                    }
                    ExternCParameter::Argument(*argument)
                } else {
                    let (target, ty) = lengths.remove(&index).expect("validated length parameter");
                    let slice = argument_at[target].expect("a slice parameter has an argument");
                    ExternCParameter::Length { slice, ty }
                }
            })
            .collect(),
    });
    let visible = if exported && layout.is_none() {
        (0..params.len()).collect()
    } else {
        visible
    };
    SplitParameters { visible, layout }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callback_state_indices_exclude_lengths_but_layout_keeps_c_order() {
        let mut parser = crate::parser::Parser::new(crate::lexer::Lexer::new(
            "extern \"C\" fn mixed(#[length_of(bytes)] count: size_t, #[callback_data(handler)] data: &mut i32, bytes: &[u8], handler: fn(&mut i32) -> Unit);".into(),
        ));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let mut diagnostics = Vec::new();
        let split = split_extern_parameters(
            &program.extern_functions[0].params,
            Some(FunctionAbi::External),
            &mut diagnostics,
        );
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(split.visible, [1, 2, 3]);
        assert_eq!(
            split.layout.unwrap().parameters,
            [
                ExternCParameter::Length {
                    slice: 1,
                    ty: ResolvedType::CInt(crate::types::CIntKind::SizeT)
                },
                ExternCParameter::CallbackState {
                    argument: 0,
                    callback: 2
                },
                ExternCParameter::Argument(1),
                ExternCParameter::Argument(2),
            ]
        );
    }
}
