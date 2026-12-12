use super::{
    BytesArgument, Expectation, StrBytesArgument, TypeResult, TypingContext, argument_place,
    check_independent_calls, known_type, report_missing_reference, slice_parts,
    type_bytes_argument, type_expression, type_missing_reference_operand, type_str_bytes_argument,
};
use crate::ast::Expression;
use crate::diagnostic::Span;
use crate::semantic::ResolvedGlobals;
use crate::semantic::generic_types::{ConcreteOrigin, GenericCallTarget, InferredTypeArguments};
use crate::types::{
    EnumId, FloatWidth, FunctionId, IntWidth, ParameterPassing, ParameterType, ResolvedType,
    StructId,
};

#[cfg(test)]
mod tests;

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Bound,
    Literal,
    ShapeMismatch,
    Unit,
    Function,
    Uncertain,
}

enum Argument<'a> {
    Concrete,
    StrBytes(StrBytesArgument<'a>, Outcome),
    Function,
    PassingMismatch { typed_bytes_member: bool },
    MissingReference,
    ArrayLiteral,
    Typed(Outcome),
}

#[derive(PartialEq, Eq)]
struct Checkpoint {
    diagnostics: usize,
    coverage: usize,
    unusable: usize,
}

impl Checkpoint {
    fn at(cx: &TypingContext<'_>) -> Self {
        Self {
            diagnostics: cx.diagnostics.len(),
            coverage: cx.matches.coverage_diagnostics.len(),
            unusable: cx.unusable_generic_calls,
        }
    }
}

pub(super) fn infer_call(
    call: Span,
    callee: Span,
    id: FunctionId,
    arguments: &[Expression],
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let params = &cx.globals.signatures[id.0].params;
    if params.len() != arguments.len() {
        check_independent_calls(arguments, cx);
        return TypeResult::Poisoned;
    }

    let mut inference = Inference::new(id, cx.globals);
    let classified: Vec<_> = params
        .iter()
        .zip(arguments)
        .enumerate()
        .map(|(index, (param, arg))| inference.classify(param, arg, index + 1, cx))
        .collect();
    let decisions = inference.decide();
    let mut uncertain = false;
    for ((param, arg), class) in params.iter().zip(arguments).zip(classified) {
        let used_for_inference = matches!(class, Argument::Typed(_));
        let outcome = class.finish(param, arg, &decisions, cx);
        uncertain |= used_for_inference && outcome == Some(Outcome::Uncertain);
    }
    let inferred: Option<Vec<_>> = decisions
        .into_iter()
        .map(|decision| match decision {
            Decision::Inferred(ty) => Some(ty),
            _ => None,
        })
        .collect();
    if let Some(types) = inferred
        && !uncertain
    {
        cx.call_functions.generic_targets.insert(
            call,
            GenericCallTarget {
                function: id,
                deferred_after_error: None,
                inferred: Some(InferredTypeArguments::from_resolved(
                    &types, cx.globals, callee,
                )),
            },
        );
    } else {
        cx.report(
            "generic function requires explicit type arguments".to_string(),
            callee,
        );
    }

    TypeResult::Poisoned
}

fn needs_array_context(arg: &Expression) -> bool {
    match arg {
        Expression::ArrayLiteral { .. } => true,
        Expression::ValueIf {
            consequence,
            alternative,
            ..
        } => needs_array_context(consequence) || needs_array_context(alternative),
        Expression::Match { arms, .. } => arms.iter().any(|arm| needs_array_context(&arm.body)),
        Expression::LetIn { body, .. } => needs_array_context(body),
        _ => false,
    }
}

fn is_function_value(arg: &Expression, cx: &TypingContext<'_>) -> bool {
    match arg {
        Expression::FunctionLiteral { .. } => true,
        Expression::Identifier(name) => matches!(
            cx.scopes.resolved_binding_type(&name.value),
            Some(ResolvedType::Function { .. })
        ),
        _ => false,
    }
}

impl Inference<'_> {
    fn classify<'a>(
        &mut self,
        param: &ParameterType,
        arg: &'a Expression,
        position: usize,
        cx: &mut TypingContext<'_>,
    ) -> Argument<'a> {
        if !self.globals.depends_on_type_parameter(&param.ty) {
            return Argument::Concrete;
        }
        let before = Checkpoint::at(cx);
        let member = match type_bytes_argument(arg, Some(param), cx) {
            Some(BytesArgument::Str(bytes)) => {
                let outcome = if before == Checkpoint::at(cx) {
                    Outcome::ShapeMismatch
                } else {
                    Outcome::Uncertain
                };
                return Argument::StrBytes(bytes, outcome);
            }
            Some(BytesArgument::Member(typed)) => Some(typed),
            None => None,
        };
        if is_function_value(arg, cx) {
            return Argument::Function;
        }
        let result = match arg {
            Expression::ReferenceArgument {
                token,
                access,
                place,
            } => {
                if param.passing != ParameterPassing::Reference(*access) {
                    return Argument::PassingMismatch {
                        typed_bytes_member: member.is_some(),
                    };
                }
                let typed = if let Some(member) = member {
                    let ty = member.type_member(slice_parts(place).0.span(), cx);
                    let Some(ty) = known_type(&ty) else {
                        return Argument::Typed(Outcome::Uncertain);
                    };
                    Some(ty)
                } else {
                    None
                };
                argument_place(token.span, *access, place, typed, cx)
                    .map_or(TypeResult::Poisoned, |(ty, _)| TypeResult::Known(ty))
            }
            _ if param.passing != ParameterPassing::Value => return Argument::MissingReference,
            _ if needs_array_context(arg) => return Argument::ArrayLiteral,
            _ => type_expression(arg, Expectation::AnyValue, cx),
        };
        if before != Checkpoint::at(cx) {
            return Argument::Typed(Outcome::Uncertain);
        }
        Argument::Typed(match result {
            TypeResult::Poisoned => Outcome::Uncertain,
            TypeResult::Known(ty) if ty.contains_unknown() => Outcome::Uncertain,
            TypeResult::Known(ResolvedType::Unit) => Outcome::Unit,
            TypeResult::Known(ResolvedType::Function { .. }) => Outcome::Function,
            TypeResult::Known(ty) => self.unify(&param.ty, &ty, position),
            TypeResult::PendingInt { .. } => self.literal(&param.ty, Literal::Integer, position),
            TypeResult::PendingFloat { .. } => self.literal(&param.ty, Literal::Float, position),
        })
    }
}

impl Argument<'_> {
    fn finish(
        self,
        param: &ParameterType,
        arg: &Expression,
        decisions: &[Decision],
        cx: &mut TypingContext<'_>,
    ) -> Option<Outcome> {
        let independent = |arg: &Expression, cx: &mut TypingContext<'_>| {
            check_independent_calls(std::slice::from_ref(arg), cx);
        };
        match self {
            Self::Typed(outcome) => Some(outcome),
            Self::StrBytes(bytes, outcome) => {
                let (ty, _) = substitute(&param.ty, decisions, cx.globals);
                let declared = ParameterType {
                    ty,
                    passing: param.passing,
                };
                type_str_bytes_argument(bytes, Some(&declared), cx);
                Some(outcome)
            }
            Self::MissingReference => {
                let (ty, complete) = substitute(&param.ty, decisions, cx.globals);
                Some(check_missing_reference(arg, complete.then_some(&ty), cx))
            }
            Self::ArrayLiteral => {
                let before = Checkpoint::at(cx);
                independent(arg, cx);
                (before != Checkpoint::at(cx)).then_some(Outcome::Uncertain)
            }
            Self::PassingMismatch {
                typed_bytes_member: true,
            } => {
                if let Expression::ReferenceArgument { place, .. } = arg
                    && let Some((start, end, _)) = slice_parts(place).1
                {
                    independent(start, cx);
                    independent(end, cx);
                }
                None
            }
            Self::Concrete | Self::Function | Self::PassingMismatch { .. } => {
                independent(arg, cx);
                None
            }
        }
    }
}

fn check_missing_reference(
    arg: &Expression,
    supply: Option<&ResolvedType>,
    cx: &mut TypingContext<'_>,
) -> Outcome {
    let before = Checkpoint::at(cx);
    if supply.is_none() && needs_array_context(arg) {
        check_independent_calls(std::slice::from_ref(arg), cx);
        if before != Checkpoint::at(cx) {
            return Outcome::Uncertain;
        }
        report_missing_reference(arg, cx);
        return Outcome::ShapeMismatch;
    }
    let Some(ty) = type_missing_reference_operand(arg, supply, cx) else {
        return Outcome::Uncertain;
    };
    let outcome = if before != Checkpoint::at(cx) {
        Outcome::Uncertain
    } else if ty == ResolvedType::Unit {
        Outcome::Unit
    } else {
        Outcome::ShapeMismatch
    };
    report_missing_reference(arg, cx);
    outcome
}

fn substitute(
    ty: &ResolvedType,
    decisions: &[Decision],
    globals: &ResolvedGlobals,
) -> (ResolvedType, bool) {
    match ty {
        // 再帰呼び出しでは、決まった型引数も同じ宣言の型仮引数になり得る。
        ResolvedType::OpaqueParameter { index, .. } => match &decisions[*index] {
            Decision::Inferred(actual) => (actual.clone(), true),
            _ => (ty.clone(), false),
        },
        ResolvedType::Array { element, length } => {
            let (element, complete) = substitute(element, decisions, globals);
            (
                ResolvedType::Array {
                    element: Box::new(element),
                    length: *length,
                },
                complete,
            )
        }
        ResolvedType::Struct(_) | ResolvedType::Enum(_) => substitute_named(ty, decisions, globals),
        _ => (ty.clone(), true),
    }
}

fn substitute_named(
    ty: &ResolvedType,
    decisions: &[Decision],
    globals: &ResolvedGlobals,
) -> (ResolvedType, bool) {
    let (origins, index) = match ty {
        ResolvedType::Struct(id) => (&globals.struct_origins, id.0),
        ResolvedType::Enum(id) => (&globals.enum_origins, id.0),
        _ => unreachable!(),
    };
    let origin = &origins[index];
    let mut complete = true;
    let arguments: Vec<_> = origin
        .arguments
        .iter()
        .map(|argument| {
            let (ty, known) = substitute(argument, decisions, globals);
            complete &= known;
            ty
        })
        .collect();
    match origins.iter().position(|candidate| {
        candidate.declaration == origin.declaration && candidate.arguments == arguments
    }) {
        Some(index) if matches!(ty, ResolvedType::Struct(_)) => {
            (ResolvedType::Struct(StructId(index)), complete)
        }
        Some(index) => (ResolvedType::Enum(EnumId(index)), complete),
        None => (ty.clone(), false),
    }
}

enum Literal {
    Integer,
    Float,
}

#[derive(Debug, PartialEq, Eq)]
struct Binding {
    ty: ResolvedType,
    position: usize,
}

#[derive(Debug, PartialEq, Eq)]
enum Decision {
    Undetermined,
    Inferred(ResolvedType),
    Conflict { first: Binding, second: Binding },
}

#[derive(Default)]
struct Bindings {
    first: Option<Binding>,
    conflict: Option<Binding>,
}

impl Bindings {
    fn record(&mut self, ty: &ResolvedType, position: usize) {
        let binding = || Binding {
            ty: ty.clone(),
            position,
        };
        match &self.first {
            None => self.first = Some(binding()),
            Some(first) if first.ty != *ty && self.conflict.is_none() => {
                self.conflict = Some(binding());
            }
            _ => {}
        }
    }

    fn decide(self) -> Decision {
        let Some(first) = self.first else {
            return Decision::Undetermined;
        };
        match self.conflict {
            Some(second) => Decision::Conflict { first, second },
            None => Decision::Inferred(first.ty),
        }
    }
}

#[derive(Default)]
struct ParameterBindings {
    known: Bindings,
    literals: Bindings,
}

struct Inference<'a> {
    callee: FunctionId,
    globals: &'a ResolvedGlobals,
    parameters: Vec<ParameterBindings>,
}

impl<'a> Inference<'a> {
    fn new(callee: FunctionId, globals: &'a ResolvedGlobals) -> Self {
        let parameters = globals
            .function_type_parameters(callee)
            .iter()
            .map(|_| ParameterBindings::default())
            .collect();
        Self {
            callee,
            globals,
            parameters,
        }
    }

    fn parameter_index(&self, ty: &ResolvedType) -> Option<usize> {
        match ty {
            ResolvedType::OpaqueParameter { declaration, index } if *declaration == self.callee => {
                Some(*index)
            }
            _ => None,
        }
    }

    fn unify(
        &mut self,
        parameter: &ResolvedType,
        argument: &ResolvedType,
        position: usize,
    ) -> Outcome {
        // 後続の具体型が合わなければ、先に見つけた結び付きも矛盾も残せない。
        let mut pending = Vec::new();
        if !self.match_types(parameter, argument, &mut pending) {
            return Outcome::ShapeMismatch;
        }
        for (index, ty) in pending {
            self.parameters[index].known.record(ty, position);
        }
        Outcome::Bound
    }

    fn match_types<'b>(
        &self,
        parameter: &ResolvedType,
        argument: &'b ResolvedType,
        pending: &mut Vec<(usize, &'b ResolvedType)>,
    ) -> bool
    where
        'a: 'b,
    {
        if let Some(index) = self.parameter_index(parameter) {
            pending.push((index, argument));
            return true;
        }
        if let (ResolvedType::Array { element: p, .. }, ResolvedType::Array { element: a, .. }) =
            (parameter, argument)
        {
            // 配列の長さを本番の検査に委ねるのは、要素から型引数を推論するときだけ。
            let before = pending.len();
            return self.match_types(p, a, pending)
                && (pending.len() > before || parameter == argument);
        }
        let (Some(p), Some(a)) = (self.origin(parameter), self.origin(argument)) else {
            return parameter == argument;
        };
        p.declaration == a.declaration
            && p.arguments.len() == a.arguments.len()
            && p.arguments
                .iter()
                .zip(&a.arguments)
                .all(|(p, a)| self.match_types(p, a, pending))
    }

    fn origin(&self, ty: &ResolvedType) -> Option<&'a ConcreteOrigin> {
        match ty {
            ResolvedType::Struct(id) => self.globals.struct_origins.get(id.0),
            ResolvedType::Enum(id) => self.globals.enum_origins.get(id.0),
            _ => None,
        }
    }

    fn literal(&mut self, parameter: &ResolvedType, literal: Literal, position: usize) -> Outcome {
        let Some(index) = self.parameter_index(parameter) else {
            return Outcome::ShapeMismatch;
        };
        let default = match literal {
            Literal::Integer => ResolvedType::Int {
                width: IntWidth::W32,
                signed: true,
            },
            Literal::Float => ResolvedType::Float(FloatWidth::F64),
        };
        self.parameters[index].literals.record(&default, position);
        Outcome::Literal
    }

    fn decide(self) -> Vec<Decision> {
        self.parameters
            .into_iter()
            .map(|parameter| match parameter.known.decide() {
                Decision::Undetermined => parameter.literals.decide(),
                known => known,
            })
            .collect()
    }
}
