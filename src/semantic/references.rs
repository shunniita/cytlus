use super::scopes::{BindingOrigin, ScopeStack};
use super::typing::eval_integer_const;
use crate::ast::{BlockStatement, DeferBody, Expression, Identifier, Program, Statement};
use crate::diagnostic::{SemanticDiagnostic as Diagnostic, Span};
use crate::types::{
    CallOperandKey, ParameterPassing, PlaceProjection, ReferenceAccess, ReferenceArgument,
    ReferenceParameterUse, ReferencePlacePath,
};

impl ReferencePlacePath {
    pub(super) fn overlaps(&self, other: &Self) -> bool {
        self.root_declaration == other.root_declaration
            && self
                .projections
                .iter()
                .zip(&other.projections)
                .all(|(a, b)| match (a, b) {
                    (PlaceProjection::Field(a), PlaceProjection::Field(b)) => a == b,
                    (PlaceProjection::Index(Some(a)), PlaceProjection::Index(Some(b))) => a == b,
                    (PlaceProjection::Index(None), PlaceProjection::Index(_))
                    | (PlaceProjection::Index(_), PlaceProjection::Index(None)) => true,
                    // 同じrootの同じ段は型が同じなので、fieldと添字が並ぶことはない。
                    (PlaceProjection::Field(_), PlaceProjection::Index(_))
                    | (PlaceProjection::Index(_), PlaceProjection::Field(_)) => {
                        unreachable!("projections of one root differ in kind at the same depth")
                    }
                })
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct ReferenceTable {
    pub(super) parameters: Vec<(Span, ParameterPassing)>,
    uses: Vec<(Span, ReferenceParameterUse)>,
    bindings: Vec<(Span, Span)>,
    pub(super) arguments: Vec<(Span, Span, ReferenceArgument)>,
    pub(super) implicit_arguments: Vec<(CallOperandKey, ReferenceArgument)>,
    capture_reads: Vec<(Span, Span, Span)>,
}

impl ReferenceTable {
    pub(super) fn record_capture_read(&mut self, creation: Span, declaration: Span, usage: Span) {
        self.capture_reads.push((creation, declaration, usage));
    }

    pub(super) fn parameter_passing_at(&self, declaration: Span) -> Option<ParameterPassing> {
        self.parameters
            .iter()
            .find(|(site, _)| *site == declaration)
            .map(|(_, passing)| *passing)
    }

    pub(super) fn reference_parameter_use_at(&self, site: Span) -> Option<ReferenceParameterUse> {
        self.uses
            .iter()
            .find(|(span, _)| *span == site)
            .map(|(_, usage)| *usage)
    }

    pub(super) fn reference_argument_at(&self, site: Span) -> Option<&ReferenceArgument> {
        self.arguments
            .iter()
            .find(|(span, _, _)| *span == site)
            .map(|(_, _, argument)| argument)
    }

    pub(super) fn implicit_reference_at(&self, key: CallOperandKey) -> Option<&ReferenceArgument> {
        self.implicit_arguments
            .iter()
            .find_map(|(operand, argument)| (*operand == key).then_some(argument))
    }

    fn call_references(&self) -> impl Iterator<Item = (Span, &ReferenceArgument)> {
        self.arguments
            .iter()
            .map(|(_, call, argument)| (*call, argument))
            .chain(
                self.implicit_arguments
                    .iter()
                    .map(|(key, argument)| (key.call, argument)),
            )
    }

    pub(crate) fn recorded_declaration(&self, usage: Span) -> Option<Span> {
        self.bindings
            .iter()
            .find_map(|(site, declaration)| (*site == usage).then_some(*declaration))
    }

    pub(super) fn binding_uses_in(&self, span: Span) -> impl Iterator<Item = (Span, Span)> + '_ {
        self.bindings
            .iter()
            .copied()
            .filter(move |(usage, _)| contains(span, *usage))
            .chain(
                self.capture_reads
                    .iter()
                    .filter_map(move |(creation, declaration, usage)| {
                        contains(span, *creation).then_some((*usage, *declaration))
                    }),
            )
    }

    pub(super) fn record_use(&mut self, name: &Identifier, scopes: &ScopeStack) {
        if let Some(declaration) = scopes.binding_declaration(&name.value) {
            self.bindings.push((name.token.span, declaration));
            if let Some(BindingOrigin::ReferenceParameter(access)) =
                scopes.binding_origin(&name.value)
            {
                self.uses.push((
                    name.token.span,
                    ReferenceParameterUse {
                        declaration,
                        access,
                    },
                ));
            }
        }
    }

    pub(super) fn place_path(&self, expression: &Expression) -> Option<ReferencePlacePath> {
        match expression {
            Expression::SliceAccess { array, .. } => self.place_path(array),
            Expression::Identifier(name) => {
                let declaration = self
                    .bindings
                    .iter()
                    .find(|(site, _)| *site == name.token.span)?
                    .1;
                Some(ReferencePlacePath {
                    root_declaration: declaration,
                    projections: Vec::new(),
                })
            }
            Expression::MemberAccess { object, member, .. } => {
                let mut path = self.place_path(object)?;
                path.projections
                    .push(PlaceProjection::Field(member.value.clone()));
                Some(path)
            }
            Expression::IndexAccess { array, index, .. } => {
                let mut path = self.place_path(array)?;
                path.projections
                    .push(PlaceProjection::Index(eval_integer_const(index)));
                Some(path)
            }
            _ => None,
        }
    }

    pub(super) fn check_full_expressions(
        &self,
        program: &Program,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        if self
            .call_references()
            .all(|(_, arg)| arg.access != ReferenceAccess::Mutable)
        {
            return;
        }
        for function in &program.functions {
            self.check_block(&function.body, diagnostics);
        }
    }

    pub(super) fn check_block(&self, block: &BlockStatement, diagnostics: &mut Vec<Diagnostic>) {
        for statement in &block.statements {
            self.check_statement(statement, diagnostics);
        }
    }

    fn check_statement(&self, statement: &Statement, diagnostics: &mut Vec<Diagnostic>) {
        match statement {
            Statement::Defer { body, .. } => match body {
                DeferBody::Statement(statement) => self.check_statement(statement, diagnostics),
                DeferBody::Block(block) => self.check_block(block, diagnostics),
            },
            Statement::Let { value, .. }
            | Statement::PatternLet { value, .. }
            | Statement::TupleLet { value, .. }
            | Statement::TupleAssign { value, .. }
            | Statement::Expression {
                expression: value, ..
            } => self.check_full_expression(value, diagnostics),
            Statement::LetElse {
                value, alternative, ..
            } => {
                self.check_full_expression(value, diagnostics);
                self.check_block(alternative, diagnostics);
            }
            Statement::Return { return_value, .. } => {
                if let Some(value) = return_value {
                    self.check_full_expression(value, diagnostics);
                }
            }
            Statement::While {
                condition, body, ..
            } => {
                self.check_full_expression(condition, diagnostics);
                self.check_block(body, diagnostics);
            }
            Statement::ForEach { source, body, .. } => {
                for expression in source.expressions() {
                    self.check_full_expression(expression, diagnostics);
                }
                self.check_block(body, diagnostics);
            }
            Statement::For {
                initializer,
                condition,
                update,
                body,
                ..
            } => {
                if let Some(initializer) = initializer {
                    self.check_statement(initializer, diagnostics);
                }
                if let Some(condition) = condition {
                    self.check_full_expression(condition, diagnostics);
                }
                if let Some(update) = update {
                    self.check_full_expression(update, diagnostics);
                }
                self.check_block(body, diagnostics);
            }
            Statement::BorrowText {
                source,
                success,
                failure,
                ..
            } => {
                self.check_expression_group(&source.expressions().collect::<Vec<_>>(), diagnostics);
                self.check_block(success, diagnostics);
                self.check_block(failure, diagnostics);
            }
            Statement::Match {
                scrutinee, arms, ..
            } => {
                self.check_full_expression(scrutinee, diagnostics);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.check_full_expression(guard, diagnostics);
                    }
                    self.check_block(&arm.body, diagnostics);
                }
            }
            Statement::Break { .. } | Statement::Continue { .. } => {}
        }
    }

    fn check_full_expression(&self, expression: &Expression, diagnostics: &mut Vec<Diagnostic>) {
        if let Expression::If {
            condition,
            consequence,
            alternative,
            ..
        } = expression
        {
            self.check_full_expression(condition, diagnostics);
            self.check_block(consequence, diagnostics);
            if let Some(block) = alternative {
                self.check_block(block, diagnostics);
            }
            return;
        }
        if let Expression::Match {
            scrutinee, arms, ..
        } = expression
        {
            self.check_full_expression(scrutinee, diagnostics);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    self.check_full_expression(guard, diagnostics);
                }
                self.check_full_expression(&arm.body, diagnostics);
            }
            return;
        }
        self.check_expression_group(&[expression], diagnostics);
    }

    fn check_expression_group(
        &self,
        expressions: &[&Expression],
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let mutations: Vec<_> = self
            .call_references()
            .filter(|(call, arg)| {
                arg.access == ReferenceAccess::Mutable
                    && expressions
                        .iter()
                        .any(|expression| contains(expression.span(), *call))
            })
            .collect();
        if mutations.is_empty() {
            return;
        }
        let mut uses = Vec::new();
        for expression in expressions {
            self.collect_uses(expression, &mut uses);
        }
        for (site, evaluation, path) in uses {
            if mutations.iter().any(|(call, arg)| {
                !contains(*call, evaluation)
                    && path.overlaps(&arg.path)
                    && !expressions
                        .iter()
                        .any(|expression| separated_by_evaluation(expression, evaluation, *call))
            }) && !diagnostics.iter().any(|diagnostic| diagnostic.span == site)
            {
                diagnostics.push(Diagnostic::new(
                    "place overlaps a mutable reference call in the same full expression",
                    site,
                ));
            }
        }
    }

    fn collect_indices(
        &self,
        expression: &Expression,
        uses: &mut Vec<(Span, Span, ReferencePlacePath)>,
    ) {
        match expression {
            Expression::SliceAccess {
                array, start, end, ..
            } => {
                self.collect_indices(array, uses);
                self.collect_uses(start, uses);
                self.collect_uses(end, uses);
            }
            Expression::MemberAccess { object, .. } => self.collect_indices(object, uses),
            Expression::IndexAccess { array, index, .. } => {
                self.collect_indices(array, uses);
                self.collect_uses(index, uses);
            }
            _ => {}
        }
    }

    fn collect_uses(
        &self,
        expression: &Expression,
        uses: &mut Vec<(Span, Span, ReferencePlacePath)>,
    ) {
        if let Some(path) = self.place_path(expression) {
            uses.push((expression.span(), expression.span(), path));
            self.collect_indices(expression, uses);
            return;
        }
        match expression {
            Expression::FunctionLiteral { .. } => {
                for &(creation, declaration, usage) in &self.capture_reads {
                    if creation == expression.span() {
                        // 診断は自由変数を指すが、読み取りは本体実行時でなく作成時に属する
                        uses.push((
                            usage,
                            creation,
                            ReferencePlacePath {
                                root_declaration: declaration,
                                projections: Vec::new(),
                            },
                        ));
                    }
                }
            }
            Expression::Constructor { arguments, .. } => {
                for argument in arguments {
                    self.collect_uses(argument, uses);
                }
            }
            Expression::ReferenceArgument { place, .. } => {
                if let Some(path) = self.place_path(place) {
                    uses.push((expression.span(), expression.span(), path));
                    self.collect_indices(place, uses);
                }
            }
            Expression::Prefix { right, .. } => {
                self.collect_uses(right.innermost_prefix_operand(), uses)
            }
            Expression::Cast { operand, .. } | Expression::Propagate { operand, .. } => {
                self.collect_uses(operand, uses)
            }
            Expression::Infix { left, right, .. } => {
                self.collect_uses(left, uses);
                self.collect_uses(right, uses);
            }
            Expression::Assign { left, value, .. } => {
                self.collect_uses(left, uses);
                self.collect_uses(value, uses);
            }
            Expression::CompoundAssign { left, right, .. } => {
                self.collect_uses(left, uses);
                self.collect_uses(right, uses);
            }
            Expression::Call { arguments, .. } => {
                for argument in arguments {
                    self.collect_uses(argument, uses);
                }
            }
            Expression::MethodCall {
                receiver,
                arguments,
                ..
            } => {
                self.collect_uses(receiver, uses);
                for argument in arguments {
                    self.collect_uses(argument, uses);
                }
            }
            Expression::StructLiteral { fields, .. } => {
                for (_, value) in fields {
                    self.collect_uses(value, uses);
                }
            }
            Expression::ArrayLiteral { elements, .. }
            | Expression::TupleLiteral { elements, .. } => {
                for value in elements {
                    self.collect_uses(value, uses);
                }
            }
            Expression::MemberAccess { object, .. } => self.collect_uses(object, uses),
            Expression::IndexAccess { array, index, .. } => {
                self.collect_uses(array, uses);
                self.collect_uses(index, uses);
            }
            Expression::SliceAccess {
                array, start, end, ..
            } => {
                self.collect_uses(array, uses);
                self.collect_uses(start, uses);
                self.collect_uses(end, uses);
            }
            Expression::Match {
                scrutinee, arms, ..
            } => {
                self.collect_uses(scrutinee, uses);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.collect_uses(guard, uses);
                    }
                    self.collect_uses(&arm.body, uses);
                }
            }
            Expression::ValueIf {
                condition,
                consequence,
                alternative,
                ..
            } => {
                self.collect_uses(condition, uses);
                self.collect_uses(consequence, uses);
                self.collect_uses(alternative, uses);
            }
            Expression::LetIn { value, body, .. } => {
                self.collect_uses(value, uses);
                self.collect_uses(body, uses);
            }
            Expression::If { .. }
            | Expression::Identifier(_)
            | Expression::QualifiedName { .. }
            | Expression::TraitFunction { .. }
            | Expression::AssociatedFunction { .. }
            | Expression::IntegerLiteral { .. }
            | Expression::FloatLiteral { .. }
            | Expression::UnitLiteral { .. }
            | Expression::Boolean { .. }
            | Expression::StringLiteral { .. }
            | Expression::CharLiteral { .. } => {}
        }
    }
}

fn separated_by_evaluation(expression: &Expression, a: Span, b: Span) -> bool {
    if !contains(expression.span(), a) || !contains(expression.span(), b) {
        return false;
    }
    match expression {
        Expression::ValueIf {
            condition,
            consequence,
            alternative,
            ..
        } => {
            let phase = |span| {
                [
                    condition.as_ref(),
                    consequence.as_ref(),
                    alternative.as_ref(),
                ]
                .into_iter()
                .find(|part| contains(part.span(), span))
            };
            match (phase(a), phase(b)) {
                (Some(left), Some(right)) => {
                    !std::ptr::eq(left, right) || separated_by_evaluation(left, a, b)
                }
                _ => false,
            }
        }
        Expression::LetIn { value, body, .. } => {
            let phase = |span| {
                [value.as_ref(), body.as_ref()]
                    .into_iter()
                    .find(|part| contains(part.span(), span))
            };
            match (phase(a), phase(b)) {
                (Some(left), Some(right)) => {
                    !std::ptr::eq(left, right) || separated_by_evaluation(left, a, b)
                }
                _ => false,
            }
        }
        Expression::Match {
            scrutinee, arms, ..
        } => {
            let phase = |span| {
                if contains(scrutinee.span(), span) {
                    Some(scrutinee.as_ref())
                } else {
                    arms.iter().find_map(|arm| {
                        arm.guard
                            .as_deref()
                            .filter(|guard| contains(guard.span(), span))
                            .or_else(|| {
                                contains(arm.body.span(), span).then_some(arm.body.as_ref())
                            })
                    })
                }
            };
            match (phase(a), phase(b)) {
                (Some(left), Some(right)) => {
                    !std::ptr::eq(left, right) || separated_by_evaluation(left, a, b)
                }
                _ => false,
            }
        }
        Expression::Call {
            function,
            arguments,
            ..
        }
        | Expression::MethodCall {
            receiver: function,
            arguments,
            ..
        } => {
            separated_by_evaluation(function, a, b)
                || arguments
                    .iter()
                    .any(|arg| separated_by_evaluation(arg, a, b))
        }
        Expression::Constructor { arguments, .. } => arguments
            .iter()
            .any(|arg| separated_by_evaluation(arg, a, b)),
        Expression::ReferenceArgument { place, .. } => separated_by_evaluation(place, a, b),
        Expression::Prefix { right, .. } => {
            separated_by_evaluation(right.innermost_prefix_operand(), a, b)
        }
        Expression::Cast { operand, .. } | Expression::Propagate { operand, .. } => {
            separated_by_evaluation(operand, a, b)
        }
        Expression::Infix { left, right, .. }
        | Expression::Assign {
            left, value: right, ..
        }
        | Expression::CompoundAssign { left, right, .. } => {
            separated_by_evaluation(left, a, b) || separated_by_evaluation(right, a, b)
        }
        Expression::StructLiteral { fields, .. } => fields
            .iter()
            .any(|(_, value)| separated_by_evaluation(value, a, b)),
        Expression::TupleLiteral { elements, .. } => {
            let phase = |span| {
                elements
                    .iter()
                    .position(|element| contains(element.span(), span))
            };
            match (phase(a), phase(b)) {
                (Some(left), Some(right)) if left != right => true,
                (Some(index), Some(_)) => separated_by_evaluation(&elements[index], a, b),
                _ => false,
            }
        }
        Expression::ArrayLiteral { elements, .. } => elements
            .iter()
            .any(|element| separated_by_evaluation(element, a, b)),
        Expression::MemberAccess { object, .. } => separated_by_evaluation(object, a, b),
        Expression::IndexAccess { array, index, .. } => {
            separated_by_evaluation(array, a, b) || separated_by_evaluation(index, a, b)
        }
        Expression::SliceAccess {
            array, start, end, ..
        } => {
            separated_by_evaluation(array, a, b)
                || separated_by_evaluation(start, a, b)
                || separated_by_evaluation(end, a, b)
        }
        _ => false,
    }
}

fn contains(outer: Span, inner: Span) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}
