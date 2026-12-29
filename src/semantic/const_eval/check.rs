use std::collections::{HashMap, HashSet};

use crate::ast::{ConstSyntax, Expression, Identifier, ModuleId, Program, Statement};
use crate::diagnostic::{SemanticDiagnostic as Diagnostic, Span};
use crate::types::{FunctionId, ResolvedType};

use super::super::typing::{self, TypeResult, TypingContext, TypingOwner};
use super::budget::{Budget, report_limit};
use super::index::{ConstId, ConstLookup, ConstTarget};
use super::ir::*;
use super::{ConstIndex, ConstRoot};

#[derive(Default)]
pub(in crate::semantic) struct ResolutionOutput {
    pub(in crate::semantic) expression_types: HashMap<Span, ResolvedType>,
    pub(in crate::semantic) local_uses: HashMap<Span, Span>,
    constants: HashMap<Span, ConstId>,
    pub(in crate::semantic) runtime_shadows: HashSet<String>,
    invalid_cause: Option<Span>,
}

#[derive(Default)]
pub(in crate::semantic) struct TypingOutput {
    pub(in crate::semantic) valid: bool,
    pub(in crate::semantic) resolution: ResolutionOutput,
    pub(in crate::semantic) literals: typing::LiteralTable,
    pub(in crate::semantic) arithmetic: typing::ArithmeticTable,
    pub(in crate::semantic) declarations: super::super::DeclarationTypes,
    pub(in crate::semantic) calls: typing::CallFunctionTable,
}

pub(super) struct CheckedDeclarations {
    pub(super) bodies: Vec<TypedConstBody>,
    pub(super) failures: HashMap<ConstRoot, Span>,
    pub(super) capacities: super::ArrayLengths,
}

pub(crate) struct ConstChecker<'a> {
    program: &'a Program,
    index: &'a ConstIndex,
    globals: super::super::ResolvedGlobals,
}

impl<'a> ConstChecker<'a> {
    pub(crate) fn new(program: &'a Program, index: &'a ConstIndex) -> Self {
        Self {
            program,
            index,
            globals: super::super::constant_typing_globals(program, index),
        }
    }
}

pub(super) fn check_declarations(
    program: &Program,
    syntax: &ConstSyntax,
    index: &ConstIndex,
    modules: super::FixedModules,
    budget: &mut Budget,
    diagnostics: &mut Vec<Diagnostic>,
) -> CheckedDeclarations {
    let checker = ConstChecker::new(program, index);
    let mut bodies = Vec::new();
    let mut failures = index.failure_causes.clone();
    let super::uses::Sites {
        lengths: sites,
        capacities: capacity_sites,
    } = super::uses::collect_sites(program, syntax, &index.type_impl_headers, modules);
    let mut capacities = super::ArrayLengths::new();
    let no_shadows = HashSet::new();
    let mut roots: Vec<_> = index
        .constants
        .iter()
        .enumerate()
        .map(|(i, _)| ConstRoot::Constant(ConstId(i)))
        .chain(
            program
                .functions
                .iter()
                .enumerate()
                .map(|(i, _)| ConstRoot::Function(FunctionId(i))),
        )
        .chain(
            sites
                .keys()
                .map(|&(start, end)| ConstRoot::ArrayLength(Span::new(start, end))),
        )
        .chain(
            capacity_sites
                .keys()
                .map(|&(start, end)| ConstRoot::Capacity(Span::new(start, end))),
        )
        .collect();
    roots.sort_by_key(|&root| {
        let span = super::dependencies::root_span(root, program, index);
        (span.start, span.end)
    });
    for root in roots {
        let (module, expression, parameters, expected, shadows) = match root {
            ConstRoot::Constant(id) => {
                let declaration = &index.constants[id.0];
                if index.lookup(declaration.module, None, &declaration.name)
                    != ConstLookup::Found(ConstTarget::Constant(id))
                {
                    continue;
                }
                (
                    declaration.module,
                    &syntax.constants[declaration.source].initializer,
                    Vec::new(),
                    declaration.ty.as_ref(),
                    &no_shadows,
                )
            }
            ConstRoot::Function(id) => {
                let definition = &program.functions[id.0];
                if index.lookup(definition.module, None, &definition.name.value)
                    != ConstLookup::Found(ConstTarget::Function(id))
                {
                    continue;
                }
                let [
                    Statement::Return {
                        return_value: Some(expression),
                        ..
                    },
                ] = definition.body.statements.as_slice()
                else {
                    unreachable!("constant index only publishes single-return functions")
                };
                let signature = &index.signatures[id.0];
                let parameters = definition
                    .params
                    .iter()
                    .zip(&signature.params)
                    .map(|(parameter, ty)| {
                        (
                            parameter.binding_name().expect("checked named parameter"),
                            ty.ty.clone(),
                        )
                    })
                    .collect();
                (
                    definition.module,
                    expression,
                    parameters,
                    Some(&signature.return_type),
                    &no_shadows,
                )
            }
            ConstRoot::ArrayLength(span) => {
                let key = (span.start, span.end);
                let site = &sites[&key];
                (
                    site.module,
                    &syntax.array_length_expressions[&key],
                    Vec::new(),
                    None,
                    &site.shadows,
                )
            }
            ConstRoot::Capacity(span) => {
                let key = (span.start, span.end);
                let (site, expression) = &capacity_sites[&key];
                // 配列長と同じく、単独のリテラルは既定の i32 に限定しない。
                if let Expression::IntegerLiteral { magnitude, .. } = expression {
                    let value = Some(i128::from(magnitude.value()));
                    capacities.insert(key, super::fixed_capacity(value, span, diagnostics));
                    continue;
                }
                capacities.insert(key, None);
                (site.module, *expression, Vec::new(), None, &site.shadows)
            }
        };
        match checker.check_root(
            root,
            module,
            expression,
            &parameters,
            shadows,
            expected,
            budget,
            diagnostics,
        ) {
            Ok(body) => bodies.push(body),
            Err(cause) => {
                failures.insert(root, cause);
            }
        }
    }
    CheckedDeclarations {
        bodies,
        failures,
        capacities,
    }
}

impl ConstChecker<'_> {
    #[cfg(test)]
    pub(crate) fn check_array_length(
        &self,
        module: ModuleId,
        runtime_shadows: &HashSet<String>,
        expression: &Expression,
        budget: &mut Budget,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<TypedConstBody> {
        self.check_root(
            ConstRoot::ArrayLength(expression.span()),
            module,
            expression,
            &[],
            runtime_shadows,
            None,
            budget,
            diagnostics,
        )
        .ok()
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "根の型と元の名前環境を型検査へ渡す"
    )]
    fn check_root(
        &self,
        root: ConstRoot,
        module: ModuleId,
        expression: &Expression,
        parameters: &[(&Identifier, ResolvedType)],
        runtime_shadows: &HashSet<String>,
        expected: Option<&ResolvedType>,
        budget: &mut Budget,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Result<TypedConstBody, Span> {
        let before = diagnostics.len();
        check_syntax(
            expression,
            super::dependencies::root_span(root, self.program, self.index),
            budget,
            diagnostics,
        );
        if before != diagnostics.len() {
            return Err(diagnostics[before].span);
        }
        let output = super::super::type_constant_expression(
            self.program,
            self.index,
            &self.globals,
            root,
            module,
            expression,
            parameters,
            runtime_shadows,
            expected,
            diagnostics,
        );
        // 拒否済みの宣言を条件などで使っても、式全体の型は決まり `valid` になる。
        if before != diagnostics.len() || !output.valid || output.resolution.invalid_cause.is_some()
        {
            return Err(diagnostics
                .get(before)
                .map(|d| d.span)
                .or(output.resolution.invalid_cause)
                .expect("poisoned typing retains its diagnostic cause"));
        }
        Ok(lower(root, expression, parameters, &output))
    }
}

fn check_syntax(
    expression: &Expression,
    root: Span,
    budget: &mut Budget,
    diagnostics: &mut Vec<Diagnostic>,
) {
    const DIRECT_CALL_REQUIRED: &str = "constant expressions require a direct const function call";
    let mut pending = vec![expression];
    while let Some(expression) = pending.pop() {
        if !budget.node() {
            report_limit(diagnostics, "type-check node", expression.span(), root);
            return;
        }
        match expression {
            Expression::IntegerLiteral { .. }
            | Expression::Boolean { .. }
            | Expression::Identifier(_)
            | Expression::QualifiedName { .. }
            | Expression::TraitFunction { .. }
            | Expression::AssociatedFunction { .. } => {}
            Expression::CharLiteral { .. } => {
                diagnostics.push(Diagnostic::new(super::CHAR_UNSUPPORTED, expression.span()))
            }
            Expression::Prefix {
                operator, right, ..
            } if matches!(operator.as_str(), "-" | "!" | "~") => pending.push(right),
            Expression::Infix {
                operator,
                left,
                right,
                ..
            } if matches!(
                operator.as_str(),
                "+" | "-"
                    | "*"
                    | "/"
                    | "%"
                    | "&"
                    | "|"
                    | "^"
                    | "<<"
                    | ">>"
                    | "=="
                    | "!="
                    | "<"
                    | "<="
                    | ">"
                    | ">="
                    | "&&"
                    | "||"
            ) =>
            {
                pending.extend([right.as_ref(), left.as_ref()]);
            }
            Expression::ValueIf {
                condition,
                consequence,
                alternative,
                ..
            } => {
                pending.extend([
                    alternative.as_ref(),
                    consequence.as_ref(),
                    condition.as_ref(),
                ]);
            }
            Expression::LetIn { value, body, .. } => {
                pending.extend([body.as_ref(), value.as_ref()])
            }
            Expression::Call {
                function,
                arguments,
                type_arguments,
                ..
            } => {
                if !matches!(
                    function.as_ref(),
                    Expression::Identifier(_) | Expression::QualifiedName { .. }
                ) {
                    diagnostics.push(Diagnostic::new(DIRECT_CALL_REQUIRED, function.span()));
                }
                if let Some(arguments) = type_arguments {
                    diagnostics.push(Diagnostic::new(
                        "constant expressions do not support type arguments",
                        arguments.span,
                    ));
                }
                pending.extend(arguments.iter().rev());
            }
            Expression::MethodCall {
                receiver,
                name,
                arguments,
                ..
            } => {
                diagnostics.push(Diagnostic::new(
                    DIRECT_CALL_REQUIRED,
                    Expression::member_access_span(receiver, name),
                ));
                pending.extend(arguments.iter().rev());
            }
            _ => diagnostics.push(Diagnostic::new(
                "expression is not allowed in a constant context",
                expression.span(),
            )),
        }
    }
}

fn lookup(
    module: Option<&Identifier>,
    name: &Identifier,
    cx: &mut TypingContext<'_>,
) -> ConstLookup {
    let TypingOwner::Constant {
        root,
        index,
        output,
    } = &cx.owner
    else {
        unreachable!()
    };
    if module.is_none() && output.runtime_shadows.contains(&name.value) {
        debug_assert!(matches!(
            root,
            ConstRoot::ArrayLength(_) | ConstRoot::Capacity(_)
        ));
        cx.report(
            format!(
                "constant expression cannot depend on runtime name `{}`",
                name.value
            ),
            name.token.span,
        );
        return ConstLookup::Rejected;
    }
    let lookup = index.lookup(
        cx.current_module,
        module.map(|m| m.value.as_str()),
        &name.value,
    );
    if lookup == ConstLookup::Rejected {
        let cause = index
            .rejection_cause(
                cx.current_module,
                module.map(|m| m.value.as_str()),
                &name.value,
            )
            .expect("rejected declaration retains its diagnostic cause");
        let TypingOwner::Constant { output, .. } = &mut cx.owner else {
            unreachable!()
        };
        output.invalid_cause.get_or_insert(cause);
    }
    match lookup {
        ConstLookup::Private => {
            let module = module.expect("private lookup is qualified");
            cx.report(
                format!(
                    "name `{}` is not public in module `{}`",
                    name.value, module.value
                ),
                name.token.span,
            );
        }
        ConstLookup::MissingImport => {
            let module = module.expect("missing import is qualified");
            cx.report(
                format!("unknown module `{}`", module.value),
                module.token.span,
            );
        }
        _ => {}
    }
    lookup
}

pub(in crate::semantic) fn type_name(
    module: Option<&Identifier>,
    name: &Identifier,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    match lookup(module, name, cx) {
        ConstLookup::Found(ConstTarget::Constant(id)) => {
            let TypingOwner::Constant { index, output, .. } = &mut cx.owner else {
                unreachable!()
            };
            let ty = index.constants[id.0]
                .ty
                .clone()
                .expect("published constant has a scalar type");
            let site = module.map_or(name.token.span, |module| {
                Span::new(module.token.span.start, name.token.span.end)
            });
            output.constants.insert(site, id);
            TypeResult::Known(ty)
        }
        ConstLookup::Found(ConstTarget::Function(_)) => {
            cx.report(
                "function values are not allowed in a constant expression".into(),
                name.token.span,
            );
            TypeResult::Poisoned
        }
        ConstLookup::Missing => {
            cx.report(format!("undefined name `{}`", name.value), name.token.span);
            TypeResult::Poisoned
        }
        _ => TypeResult::Poisoned,
    }
}

pub(in crate::semantic) fn builtin_is_unshadowed(
    name: &Identifier,
    cx: &mut TypingContext<'_>,
) -> bool {
    lookup(None, name, cx) == ConstLookup::Missing
}

pub(in crate::semantic) fn resolve_callee(
    module: Option<&Identifier>,
    name: &Identifier,
    argument_count: usize,
    cx: &mut TypingContext<'_>,
) -> Option<(FunctionId, super::super::FunctionSignature)> {
    match lookup(module, name, cx) {
        ConstLookup::Found(ConstTarget::Function(id)) => {
            let signature = cx.globals.signatures[id.0].clone();
            if signature.params.len() != argument_count {
                cx.report(
                    format!(
                        "`{}` takes {} argument(s) but {} were supplied",
                        name.value,
                        signature.params.len(),
                        argument_count
                    ),
                    name.token.span,
                );
                None
            } else {
                Some((id, signature))
            }
        }
        ConstLookup::Found(ConstTarget::Constant(_)) => {
            cx.report(
                format!("`{}` is a constant, not a function", name.value),
                name.token.span,
            );
            None
        }
        ConstLookup::Missing => {
            cx.report(
                format!("undefined const function `{}`", name.value),
                name.token.span,
            );
            None
        }
        _ => None,
    }
}

fn literal(expression: &Expression, output: &TypingOutput) -> Option<(ConstType, TypedScalar)> {
    let value = typing::eval_integer_const(expression)?;
    let mut token = expression;
    while let Expression::Prefix { right, .. } = token {
        token = right;
    }
    let ty = ConstType::checked(
        output
            .literals
            .type_at(token.span())
            .expect("typed numeric literal"),
    );
    let ConstType::Integer(integer) = ty else {
        unreachable!()
    };
    Some((
        ty,
        TypedScalar::integer(integer, value).expect("literal was range checked"),
    ))
}

fn children(expression: &Expression) -> Vec<&Expression> {
    match expression {
        Expression::Prefix { right, .. } => vec![right],
        Expression::Infix { left, right, .. } => vec![left, right],
        Expression::Call { arguments, .. } => arguments.iter().collect(),
        Expression::ValueIf {
            condition,
            consequence,
            alternative,
            ..
        } => vec![condition, consequence, alternative],
        Expression::LetIn { value, body, .. } => vec![value, body],
        _ => Vec::new(),
    }
}

fn lower(
    owner: ConstRoot,
    expression: &Expression,
    parameters: &[(&Identifier, ResolvedType)],
    output: &TypingOutput,
) -> TypedConstBody {
    let mut slots: HashMap<_, _> = parameters
        .iter()
        .enumerate()
        .map(|(i, (name, _))| (name.token.span, SlotId(i)))
        .collect();
    let mut nodes = Vec::new();
    let mut ids = HashMap::new();
    let mut pending = vec![(expression, false)];
    while let Some((expression, visited)) = pending.pop() {
        let number = literal(expression, output);
        if !visited && number.is_none() {
            if let Expression::LetIn { name, .. } = expression {
                let next = SlotId(slots.len());
                slots.entry(name.token.span).or_insert(next);
            }
            pending.push((expression, true));
            pending.extend(
                children(expression)
                    .into_iter()
                    .rev()
                    .map(|child| (child, false)),
            );
            continue;
        }
        let site = expression.span();
        let child = |expression: &Expression| ids[&expression.span()];
        let (ty, op) = if let Some((ty, value)) = number {
            (ty, ConstOp::Literal(value))
        } else {
            let saturating = output.arithmetic.saturating_plan_at(site);
            let plan_type = saturating
                .map(|plan| (plan.width, plan.signed))
                .or_else(|| {
                    output
                        .arithmetic
                        .bitwise_plan_at(site)
                        .map(|plan| (plan.width, plan.signed))
                })
                .map(|(width, signed)| ResolvedType::Int { width, signed });
            let ty = plan_type
                .as_ref()
                .or_else(|| {
                    output
                        .resolution
                        .local_uses
                        .get(&site)
                        .and_then(|declaration| output.declarations.type_at(*declaration))
                        .or_else(|| output.resolution.expression_types.get(&site))
                        .or_else(|| output.arithmetic.plan_at(site).map(|plan| &plan.ty))
                })
                .expect("checked expression has a settled type");
            let op = match expression {
                Expression::Boolean { value, .. } => ConstOp::Literal(TypedScalar::Bool(*value)),
                Expression::Identifier(_) | Expression::QualifiedName { .. } => {
                    if let Some(id) = output.resolution.constants.get(&site) {
                        ConstOp::Constant(*id)
                    } else {
                        ConstOp::Local(slots[&output.resolution.local_uses[&site]])
                    }
                }
                Expression::Prefix {
                    operator, right, ..
                } => ConstOp::Unary {
                    op: match operator.as_str() {
                        "-" => UnaryOp::Negate,
                        "!" => UnaryOp::Not,
                        "~" => UnaryOp::BitwiseNot,
                        other => unreachable!("unsupported constant prefix operator `{other}`"),
                    },
                    operand: child(right),
                },
                Expression::Infix {
                    operator,
                    left,
                    right,
                    ..
                } => ConstOp::Binary {
                    op: BinaryOp::checked(operator),
                    left: child(left),
                    right: child(right),
                },
                Expression::Call { arguments, .. } => {
                    if let Some(plan) = saturating {
                        let [left, right] = arguments.as_slice() else {
                            unreachable!("a checked saturating call has two operands");
                        };
                        ConstOp::Binary {
                            op: BinaryOp::Saturating(plan.op),
                            left: child(left),
                            right: child(right),
                        }
                    } else {
                        ConstOp::Call {
                            function: output
                                .calls
                                .function_at(site)
                                .expect("checked direct call has a function id"),
                            arguments: arguments.iter().map(child).collect(),
                        }
                    }
                }
                Expression::ValueIf {
                    condition,
                    consequence,
                    alternative,
                    ..
                } => ConstOp::If {
                    condition: child(condition),
                    consequence: child(consequence),
                    alternative: child(alternative),
                },
                Expression::LetIn {
                    name, value, body, ..
                } => {
                    let next = SlotId(slots.len());
                    let slot = *slots.entry(name.token.span).or_insert(next);
                    ConstOp::Let {
                        slot,
                        value: child(value),
                        body: child(body),
                    }
                }
                _ => unreachable!("constant syntax was checked before typing"),
            };
            (ConstType::checked(ty), op)
        };
        ids.insert(site, NodeId(nodes.len()));
        nodes.push(TypedConstNode { span: site, ty, op });
    }
    TypedConstBody {
        owner,
        root: ids[&expression.span()],
        slots: slots.len(),
        nodes,
    }
}
