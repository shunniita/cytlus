use super::{
    BytesArgument, Expectation, StrBytesArgument, TypeResult, TypingContext, borrowed_type,
    check_independent_calls, known_type, report_missing_reference, resolve_value, slice_parts,
    type_bytes_argument, type_expression, type_str_bytes_argument,
};
use crate::ast::Expression;
use crate::diagnostic::Span;
use crate::semantic::ResolvedGlobals;
use crate::semantic::generic_types::{ConcreteOrigin, GenericCallTarget, InferredTypeArguments};
use crate::semantic::tagged_unions::{is_omitted, names_another_enum};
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
    Function,
    Uncertain,
}

enum Argument<'a> {
    Concrete,
    StrBytes(StrBytesArgument<'a>, Outcome),
    Function,
    PassingMismatch {
        typed_bytes_member: bool,
    },
    MissingReference,
    /// 期待型がなければ型が決まらない式。ほかの実引数から型引数が決まった後で検査します。
    NeedsExpected,
    /// 省略した構築子を借りる実引数。`&` の位置を持ちます。
    BorrowsOmitted(Span),
    Typed(Outcome),
    Mismatch(TypeResult),
    UncertainBranches(ResolvedType),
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
    function: &Expression,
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
    let uncertain = classified.iter().any(|class| {
        matches!(
            class,
            Argument::Typed(Outcome::Uncertain) | Argument::UncertainBranches(_)
        )
    });
    let mut outcomes = Vec::with_capacity(arguments.len());
    let mut references = Vec::new();
    for ((param, arg), class) in params.iter().zip(arguments).zip(classified) {
        if matches!(class, Argument::Concrete) && !cx.globals.source_types.probing_calls {
            super::check_call_argument(call, arg, Some(param), true, &mut references, cx);
            outcomes.push(None);
        } else {
            outcomes.push(class.finish(param, arg, &decisions, cx));
        }
    }

    if !uncertain && decisions.iter().all(|d| matches!(d, Decision::Inferred(_))) {
        let types: Vec<_> = decisions
            .into_iter()
            .filter_map(Decision::into_type)
            .collect();
        cx.call_functions.generic_targets.insert(
            call,
            GenericCallTarget {
                function: id,
                deferred_after_error: None,
                inferred: Some(InferredTypeArguments::from_resolved(
                    &types,
                    cx.globals,
                    function.span(),
                )),
            },
        );
    } else if !cx.globals.source_types.probing_calls {
        report_failure(function, id, arguments, &decisions, &outcomes, cx);
    }

    TypeResult::Poisoned
}

fn report_failure(
    function: &Expression,
    id: FunctionId,
    arguments: &[Expression],
    decisions: &[Decision],
    outcomes: &[Option<Outcome>],
    cx: &mut TypingContext<'_>,
) {
    let name = match function {
        Expression::Identifier(name) | Expression::QualifiedName { name, .. } => &name.value,
        _ => unreachable!(),
    };
    let parameters = cx.globals.function_type_parameters(id);
    let mut missing = Vec::new();
    for (index, decision) in decisions.iter().enumerate() {
        let parameter = &parameters[index].value;
        match decision {
            Decision::Conflict { first, second } => {
                // 同じ実引数で複数の型仮引数が矛盾しても、重複診断として落とさない。
                let diagnostic = super::Diagnostic::new(
                    format!(
                        "conflicting types for type parameter `{parameter}` of `{name}`: `{}` from argument {}, `{}` from argument {}",
                        cx.show(&first.ty),
                        first.position,
                        cx.show(&second.ty),
                        second.position,
                    ),
                    arguments[second.position - 1].span(),
                );
                cx.diagnostics.push(diagnostic.with_subject(index));
            }
            Decision::Undetermined if !suppressed(index, id, outcomes, cx.globals) => {
                missing.push(format!("`{parameter}`"));
            }
            _ => {}
        }
    }
    if !missing.is_empty() {
        let noun = if missing.len() == 1 {
            "argument"
        } else {
            "arguments"
        };
        let names = missing.join(", ");
        cx.report(
            format!("cannot infer type {noun} {names} of `{name}`; write them explicitly as `{name}::<...>`"),
            function.span(),
        );
    }
}

fn suppressed(
    index: usize,
    id: FunctionId,
    outcomes: &[Option<Outcome>],
    globals: &ResolvedGlobals,
) -> bool {
    let mut shape = false;
    let mut other = false;
    for (param, outcome) in globals.signatures[id.0].params.iter().zip(outcomes) {
        if !contains_parameter(&param.ty, index, globals) {
            continue;
        }
        match outcome {
            Some(Outcome::Function | Outcome::Uncertain) => return true,
            Some(Outcome::ShapeMismatch) => shape = true,
            _ => other = true,
        }
    }
    shape && !other
}

fn contains_parameter(ty: &ResolvedType, index: usize, globals: &ResolvedGlobals) -> bool {
    let arguments = match ty {
        ResolvedType::OpaqueParameter { index: i, .. } => return *i == index,
        ResolvedType::Array { element, .. } | ResolvedType::Slice { element, .. } => {
            return contains_parameter(element, index, globals);
        }
        ResolvedType::Struct(id) => &globals.struct_origins[id.0].arguments,
        ResolvedType::Enum(id) => &globals.enum_origins[id.0].arguments,
        _ => return false,
    };
    arguments
        .iter()
        .any(|ty| contains_parameter(ty, index, globals))
}

fn needs_array_context(arg: &Expression) -> bool {
    any_result(arg, &|result| {
        matches!(result, Expression::ArrayLiteral { .. })
    })
}

fn needs_expected_type(arg: &Expression, globals: &ResolvedGlobals) -> bool {
    needs_array_context(arg) || yields_omitted(arg, globals)
}

/// 省略した構築子の値になりうる式か。
pub(in crate::semantic) fn yields_omitted(arg: &Expression, globals: &ResolvedGlobals) -> bool {
    any_result(arg, &|result| is_omitted(result, globals))
}

/// 値になりうる省略した構築子があり、そのすべてが `ty` の列挙型を指すか。
pub(super) fn yields_omitted_of(
    arg: &Expression,
    ty: &ResolvedType,
    globals: &ResolvedGlobals,
) -> bool {
    yields_omitted(arg, globals)
        && !any_result(arg, &|result| names_another_enum(result, ty, globals))
}

/// 式の値になりうる式のどれかが、条件を満たすか調べます。
fn any_result(expression: &Expression, matches: &impl Fn(&Expression) -> bool) -> bool {
    match expression {
        Expression::ValueIf {
            consequence,
            alternative,
            ..
        } => any_result(consequence, matches) || any_result(alternative, matches),
        Expression::Match { arms, .. } => arms.iter().any(|arm| any_result(&arm.body, matches)),
        Expression::LetIn { body, .. } => any_result(body, matches),
        _ => matches(expression),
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
        if super::reject_text_reference(arg, cx) {
            return Argument::Typed(Outcome::Uncertain);
        }
        let before = Checkpoint::at(cx);
        let member = match type_bytes_argument(arg, Some(param), cx) {
            Some(BytesArgument::Str(bytes)) => {
                return self.classify_bytes(param, bytes, &before, position, cx);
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
                if yields_omitted(place, cx.globals) {
                    return Argument::BorrowsOmitted(token.span);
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
                borrowed_type(&param.ty, token.span, *access, place, typed, cx)
                    .map_or(TypeResult::Poisoned, TypeResult::Known)
            }
            _ if param.passing != ParameterPassing::Value => return Argument::MissingReference,
            _ if needs_expected_type(arg, cx.globals) => return Argument::NeedsExpected,
            _ => type_expression(arg, Expectation::AnyValue, cx),
        };
        let after = Checkpoint::at(cx);
        if before != after {
            if before.diagnostics == after.diagnostics
                && before.coverage == after.coverage
                && matches!(arg, Expression::ValueIf { .. } | Expression::Match { .. })
                && let TypeResult::Known(ty) = result
                && !ty.contains_unknown()
            {
                return Argument::UncertainBranches(ty);
            }
            return Argument::Typed(Outcome::Uncertain);
        }
        let outcome = match &result {
            TypeResult::Poisoned => Outcome::Uncertain,
            TypeResult::Known(ty) if ty.contains_unknown() => Outcome::Uncertain,
            TypeResult::Known(ResolvedType::Function { .. }) => Outcome::Function,
            TypeResult::Known(ty) => self.unify(&param.ty, ty, position),
            TypeResult::PendingInt { .. } => self.literal(&param.ty, Literal::Integer, position),
            TypeResult::PendingFloat { .. } => self.literal(&param.ty, Literal::Float, position),
        };
        if outcome == Outcome::ShapeMismatch {
            Argument::Mismatch(result)
        } else {
            Argument::Typed(outcome)
        }
    }
}

impl Inference<'_> {
    /// 文字列のバイト列は、スライスの仮引数にだけ `u8` の列として渡せます。
    /// 借用できない式から型引数を決めないよう、照合より先に検査します。
    fn classify_bytes<'a>(
        &mut self,
        param: &ParameterType,
        bytes: StrBytesArgument<'a>,
        before: &Checkpoint,
        position: usize,
        cx: &mut TypingContext<'_>,
    ) -> Argument<'a> {
        let lent = match param.ty {
            ResolvedType::Slice { access, .. } => Some(ResolvedType::Slice {
                element: Box::new(ResolvedType::Int {
                    width: IntWidth::W8,
                    signed: false,
                }),
                access,
            }),
            _ => None,
        };
        let matching = lent.filter(|lent| self.match_types(&param.ty, lent, &mut Vec::new()));
        let Some(lent) = matching else {
            let outcome = if *before == Checkpoint::at(cx) {
                Outcome::ShapeMismatch
            } else {
                Outcome::Uncertain
            };
            return Argument::StrBytes(bytes, outcome);
        };
        let declared = ParameterType {
            ty: lent.clone(),
            passing: param.passing,
        };
        let checked = type_str_bytes_argument(bytes, Some(&declared), super::display_type, cx);
        Argument::Typed(match checked {
            Some(_) => self.unify(&param.ty, &lent, position),
            None => Outcome::Uncertain,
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
        // 置換後の名前付き型がまだ具体化されていなくても、決まった型引数は表示できる。
        let display_expected = |globals: &ResolvedGlobals| {
            super::display_substituted_type(&param.ty, globals, false, &|index| {
                decisions[index].inferred()
            })
        };
        match self {
            Self::Typed(outcome) => {
                if outcome == Outcome::Function {
                    super::report_callable_binding(arg.span(), cx);
                }
                Some(outcome)
            }
            Self::UncertainBranches(ty) => {
                if !cx.globals.source_types.probing_calls
                    && decisions.iter().all(|d| d.inferred().is_some())
                {
                    check_branch_mismatch(arg, &ty, &param.ty, decisions, cx);
                }
                Some(Outcome::Uncertain)
            }
            Self::Mismatch(result) => {
                let Some(actual) = super::finalize_operand(result, None, cx) else {
                    return Some(Outcome::Uncertain);
                };
                let expected = display_expected(cx.globals);
                super::report_argument_mismatch(&expected, &actual, arg.span(), cx);
                Some(Outcome::ShapeMismatch)
            }
            Self::Function if !cx.globals.source_types.probing_calls => {
                super::type_argument(arg, Some(param), true, cx);
                Some(Outcome::Function)
            }
            Self::StrBytes(bytes, outcome) => {
                let (ty, _) = substitute(&param.ty, decisions, cx.globals);
                let declared = ParameterType {
                    ty,
                    passing: param.passing,
                };
                type_str_bytes_argument(
                    bytes,
                    Some(&declared),
                    |_, globals| display_expected(globals),
                    cx,
                );
                Some(outcome)
            }
            Self::MissingReference => {
                let (ty, complete) = substitute(&param.ty, decisions, cx.globals);
                Some(check_missing_reference(arg, complete.then_some(&ty), cx))
            }
            Self::NeedsExpected => {
                let before = Checkpoint::at(cx);
                check_undetermined(arg, cx);
                (before != Checkpoint::at(cx)).then_some(Outcome::Uncertain)
            }
            Self::BorrowsOmitted(amp) => {
                if let Expression::ReferenceArgument { place, .. } = arg {
                    check_undetermined(place, cx);
                }
                super::report_not_a_place(amp, cx);
                Some(Outcome::Uncertain)
            }
            Self::PassingMismatch { typed_bytes_member } => {
                if !typed_bytes_member {
                    independent(arg, cx);
                } else if let Expression::ReferenceArgument { place, .. } = arg
                    && let Some((start, end, _)) = slice_parts(place).1
                {
                    independent(start, cx);
                    independent(end, cx);
                }
                super::report_passing_mismatch(param.passing, arg.span(), cx);
                Some(Outcome::ShapeMismatch)
            }
            Self::Concrete | Self::Function => {
                independent(arg, cx);
                None
            }
        }
    }
}

fn branch_type_is_final(expr: &Expression, cx: &TypingContext<'_>) -> bool {
    match expr {
        Expression::TupleLiteral { elements, .. } | Expression::ArrayLiteral { elements, .. } => {
            elements
                .iter()
                .all(|element| branch_type_is_final(element, cx))
        }
        Expression::ValueIf {
            consequence,
            alternative,
            ..
        } => branch_type_is_final(consequence, cx) && branch_type_is_final(alternative, cx),
        Expression::Match { arms, .. } => {
            arms.iter().all(|arm| branch_type_is_final(&arm.body, cx))
        }
        Expression::LetIn { body, .. } => branch_type_is_final(body, cx),
        _ => cx.has_known_expression_type(expr.span()),
    }
}

fn check_branch_mismatch(
    arg: &Expression,
    actual: &ResolvedType,
    parameter: &ResolvedType,
    decisions: &[Decision],
    cx: &mut TypingContext<'_>,
) {
    let (expected, complete) = substitute(parameter, decisions, cx.globals);
    if !complete || *actual == expected {
        return;
    }
    // 合流後の型には、タプルの要素も含めて接尾辞のない数値の既定幅が入っている。
    let contextual_width = (actual.is_integer() && expected.is_integer())
        || (actual.is_float() && expected.is_float())
        || matches!(actual, ResolvedType::Tuple(_) | ResolvedType::Array { .. });
    let branch = |expr: &Expression| {
        let span = expr.span();
        let known = !contextual_width || branch_type_is_final(expr, cx);
        (span, known.then(|| actual.clone()))
    };
    let results = match arg {
        Expression::ValueIf {
            consequence,
            alternative,
            ..
        } => vec![branch(consequence), branch(alternative)],
        Expression::Match { arms, .. } => arms.iter().map(|arm| branch(&arm.body)).collect(),
        _ => unreachable!(),
    };
    crate::semantic::tagged_unions::unify_branch_types(&results, Expectation::Value(&expected), cx);
}

/// 型引数が決まらなかった呼び出しの実引数から、独立した誤りだけを示します。
fn check_undetermined(arg: &Expression, cx: &mut TypingContext<'_>) {
    if yields_omitted(arg, cx.globals) {
        resolve_value(arg, Expectation::Undetermined, cx);
    } else {
        check_independent_calls(std::slice::from_ref(arg), cx);
    }
}

fn check_missing_reference(
    arg: &Expression,
    supply: Option<&ResolvedType>,
    cx: &mut TypingContext<'_>,
) -> Outcome {
    let before = Checkpoint::at(cx);
    if supply.is_none() && needs_expected_type(arg, cx.globals) {
        check_undetermined(arg, cx);
        if before != Checkpoint::at(cx) {
            return Outcome::Uncertain;
        }
        report_missing_reference(arg, cx);
        return Outcome::ShapeMismatch;
    }
    if !super::check_unborrowed_argument(arg, supply, cx) {
        return Outcome::Uncertain;
    }
    let outcome = if before != Checkpoint::at(cx) {
        Outcome::Uncertain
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
        ResolvedType::Slice { element, access } => {
            let (element, complete) = substitute(element, decisions, globals);
            (
                ResolvedType::Slice {
                    element: Box::new(element),
                    access: *access,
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

impl Decision {
    fn inferred(&self) -> Option<&ResolvedType> {
        match self {
            Self::Inferred(ty) => Some(ty),
            _ => None,
        }
    }

    fn into_type(self) -> Option<ResolvedType> {
        match self {
            Self::Inferred(ty) => Some(ty),
            _ => None,
        }
    }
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
        if let (
            ResolvedType::Slice { element: p, access },
            ResolvedType::Slice {
                element: a,
                access: lent,
            },
        ) = (parameter, argument)
        {
            return access == lent && self.match_types(p, a, pending);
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
