use super::{MoveCheck, MoveKinds};
use crate::ast::{
    BlockStatement, DeferBody, DeferCondition, Expression, ForEachBinding, ForEachSource, MatchArm,
    Program, Statement,
};
use crate::diagnostic::{SemanticDiagnostic as Diagnostic, Span};
use crate::semantic::iterator_for::{Headers, Receiver, ResolvedHeader};
use crate::semantic::patterns::{PatternRegion, PatternRegions};
use crate::semantic::references::ReferenceTable;
use crate::semantic::tagged_unions::{ConstructorTable, MatchMode, MatchTable};
use crate::semantic::typing::{ArithmeticTable, CallFunctionTable, StructLiteralTable};
use crate::semantic::{DeclarationTypes, FunctionSignature, ResolvedGlobals, UsedTypesByFunction};
use crate::types::{
    CallOperandKey, FunctionId, MatchSite, ParameterPassing, ReferenceAccess, ReferenceArgument,
    ReferencePlacePath, ResolvedBinding, ResolvedType, StandardResult,
};
use std::collections::HashSet;

#[derive(Clone, Copy)]
pub(in crate::semantic) struct FlowInputs<'a> {
    pub body_analyses: &'a crate::semantic::bodies::BodyTable,
    pub body_facts: Option<&'a crate::types::BodyAnalysis>,
    pub kinds: &'a MoveKinds,
    pub globals: &'a ResolvedGlobals,
    pub declarations: &'a DeclarationTypes,
    pub references: &'a ReferenceTable,
    pub calls: &'a CallFunctionTable,
    pub literals: &'a StructLiteralTable,
    pub constructors: &'a ConstructorTable,
    pub matches: &'a MatchTable,
    pub iterator_headers: &'a Headers,
    pub arithmetic: &'a ArithmeticTable,
    pub used_types: &'a UsedTypesByFunction,
    pub standard_results: &'a [(FunctionId, StandardResult)],
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Availability {
    Available,
    Unavailable,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct FlowState {
    bindings: Vec<(Span, Availability)>,
}

impl FlowState {
    fn intersect(mut self, other: &Self) -> Self {
        debug_assert_eq!(self.bindings.len(), other.bindings.len());
        for ((span, availability), (other_span, other_availability)) in
            self.bindings.iter_mut().zip(&other.bindings)
        {
            debug_assert_eq!(span, other_span);
            if *other_availability == Availability::Unavailable {
                *availability = Availability::Unavailable;
            }
        }
        self
    }
}

enum FlowExit {
    Reachable(FlowState),
    Unreachable,
}

impl FlowExit {
    fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Reachable(left), Self::Reachable(right)) => {
                Self::Reachable(left.intersect(&right))
            }
            (Self::Unreachable, exit) | (exit, Self::Unreachable) => exit,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum UseMode {
    Value,
    PlaceRead,
    AssignmentPlace,
}

enum LoopHead<'a> {
    Conditional(Option<&'a Expression>),
    LegacyForEach(Span),
    Iterator(&'a ResolvedHeader, Span),
    InvalidForEach,
}

impl LoopHead<'_> {
    fn can_exit(&self) -> bool {
        !matches!(
            self,
            Self::Conditional(None | Some(Expression::Boolean { value: true, .. }))
        )
    }
}

#[derive(Clone)]
struct Loan<'a> {
    path: ReferencePlacePath,
    name: &'a crate::ast::Identifier,
}

#[derive(Clone, Default)]
struct Frame<'a> {
    deferred: Vec<Deferred<'a>>,
    loan: Option<Loan<'a>>,
}

#[derive(Clone)]
struct Deferred<'a> {
    body: &'a DeferBody,
    condition: &'a DeferCondition,
    captured_roots: Vec<Span>,
}

fn receiver_use_mode(reference: Option<&ReferenceArgument>) -> UseMode {
    if reference.is_some() {
        UseMode::PlaceRead
    } else {
        UseMode::Value
    }
}

fn expression_uses<'a>(
    expression: &'a Expression,
    mode: UseMode,
    inputs: &FlowInputs<'_>,
    uses: &mut Vec<(&'a Expression, UseMode)>,
) -> Option<()> {
    match expression {
        Expression::SliceAccess {
            array, start, end, ..
        } => {
            expression_uses(array, UseMode::PlaceRead, inputs, uses)?;
            expression_uses(start, UseMode::Value, inputs, uses)?;
            expression_uses(end, UseMode::Value, inputs, uses)?;
        }
        Expression::Identifier(_) => uses.push((expression, mode)),
        Expression::MemberAccess { object, .. } => {
            uses.push((expression, mode));
            expression_uses(object, UseMode::PlaceRead, inputs, uses)?;
        }
        Expression::IndexAccess { array, index, .. } => {
            uses.push((expression, mode));
            expression_uses(array, UseMode::PlaceRead, inputs, uses)?;
            expression_uses(index, UseMode::Value, inputs, uses)?;
        }
        Expression::Assign { left, value, .. } => {
            expression_uses(left, UseMode::AssignmentPlace, inputs, uses)?;
            expression_uses(value, UseMode::Value, inputs, uses)?;
        }
        Expression::CompoundAssign { left, right, .. } => {
            let bounded = inputs.is_bound_arithmetic(expression.span());
            let [left_mode, right_mode] = inputs.compound_operand_modes(left, right, bounded);
            expression_uses(left, left_mode, inputs, uses)?;
            expression_uses(right, right_mode, inputs, uses)?;
        }
        Expression::ReferenceArgument { place, .. } => {
            expression_uses(place, UseMode::PlaceRead, inputs, uses)?
        }
        Expression::Prefix { .. } => {
            let mut mode = mode;
            for node in expression.prefix_chain() {
                if let Expression::Prefix { right, .. } = node {
                    mode = inputs.operand_mode(right, inputs.is_bound_arithmetic(node.span()));
                } else {
                    expression_uses(node, mode, inputs, uses)?;
                }
            }
        }
        Expression::Cast { operand, .. } | Expression::Propagate { operand, .. } => {
            expression_uses(operand, UseMode::Value, inputs, uses)?
        }
        Expression::Infix {
            left,
            right,
            operator,
            ..
        } => {
            let [left_mode, right_mode] =
                inputs.infix_operand_modes(expression.span(), operator, left, right);
            let mut pending = vec![(right.as_ref(), right_mode), (left.as_ref(), left_mode)];
            while let Some((expression, mode)) = pending.pop() {
                if let Expression::Infix {
                    left,
                    right,
                    operator,
                    ..
                } = expression
                {
                    let [left_mode, right_mode] =
                        inputs.infix_operand_modes(expression.span(), operator, left, right);
                    pending.push((right, right_mode));
                    pending.push((left, left_mode));
                } else {
                    expression_uses(expression, mode, inputs, uses)?;
                }
            }
        }
        Expression::MethodCall {
            receiver,
            arguments,
            ..
        } => {
            let mode = receiver_use_mode(inputs.references.implicit_reference_at(CallOperandKey {
                call: expression.span(),
                index: 0,
            }));
            expression_uses(receiver, mode, inputs, uses)?;
            for argument in arguments {
                expression_uses(argument, UseMode::Value, inputs, uses)?;
            }
        }
        Expression::Call { arguments, .. } | Expression::Constructor { arguments, .. } => {
            for argument in arguments {
                expression_uses(argument, UseMode::Value, inputs, uses)?;
            }
        }
        Expression::StructLiteral { fields, .. } => {
            for (_, value) in fields {
                expression_uses(value, UseMode::Value, inputs, uses)?;
            }
        }
        Expression::ArrayLiteral { elements, .. } | Expression::TupleLiteral { elements, .. } => {
            for element in elements {
                expression_uses(element, UseMode::Value, inputs, uses)?;
            }
        }
        Expression::Match {
            scrutinee, arms, ..
        } => {
            expression_uses(scrutinee, UseMode::Value, inputs, uses)?;
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    expression_uses(guard, UseMode::Value, inputs, uses)?;
                }
                expression_uses(&arm.body, UseMode::Value, inputs, uses)?;
            }
        }
        Expression::ValueIf {
            condition,
            consequence,
            alternative,
            ..
        } => {
            expression_uses(condition, UseMode::Value, inputs, uses)?;
            expression_uses(consequence, UseMode::Value, inputs, uses)?;
            expression_uses(alternative, UseMode::Value, inputs, uses)?;
        }
        Expression::LetIn { value, body, .. } => {
            expression_uses(value, UseMode::Value, inputs, uses)?;
            expression_uses(body, UseMode::Value, inputs, uses)?;
        }
        Expression::If { .. } => return None,
        _ => {}
    }
    Some(())
}

fn block_uses<'a>(
    block: &'a BlockStatement,
    inputs: &FlowInputs<'_>,
    uses: &mut Vec<(&'a Expression, UseMode)>,
) -> Option<()> {
    for statement in &block.statements {
        statement_uses(statement, inputs, uses)?;
    }
    Some(())
}

fn statement_uses<'a>(
    statement: &'a Statement,
    inputs: &FlowInputs<'_>,
    uses: &mut Vec<(&'a Expression, UseMode)>,
) -> Option<()> {
    match statement {
        Statement::Let { value, .. }
        | Statement::PatternLet { value, .. }
        | Statement::TupleLet { value, .. }
        | Statement::TupleAssign { value, .. } => {
            expression_uses(value, UseMode::Value, inputs, uses)?
        }
        Statement::LetElse {
            value, alternative, ..
        } => {
            expression_uses(value, UseMode::Value, inputs, uses)?;
            block_uses(alternative, inputs, uses)?;
        }
        Statement::Expression {
            expression:
                Expression::If {
                    condition,
                    consequence,
                    alternative,
                    ..
                },
            ..
        } => {
            expression_uses(condition, UseMode::Value, inputs, uses)?;
            block_uses(consequence, inputs, uses)?;
            if let Some(alternative) = alternative {
                block_uses(alternative, inputs, uses)?;
            }
        }
        Statement::Expression { expression, .. } => {
            expression_uses(expression, UseMode::Value, inputs, uses)?
        }
        Statement::While {
            condition, body, ..
        } => {
            expression_uses(condition, UseMode::Value, inputs, uses)?;
            block_uses(body, inputs, uses)?;
        }
        Statement::ForEach {
            header,
            source,
            body,
            ..
        } => {
            for expression in source.expressions() {
                let mode = inputs.foreach_source_mode(*header, expression);
                expression_uses(expression, mode, inputs, uses)?;
            }
            block_uses(body, inputs, uses)?;
        }
        Statement::For {
            initializer,
            condition,
            update,
            body,
            ..
        } => {
            if let Some(initializer) = initializer {
                statement_uses(initializer, inputs, uses)?;
            }
            if let Some(condition) = condition {
                expression_uses(condition, UseMode::Value, inputs, uses)?;
            }
            block_uses(body, inputs, uses)?;
            if let Some(update) = update {
                expression_uses(update, UseMode::Value, inputs, uses)?;
            }
        }
        Statement::BorrowText {
            source,
            success,
            failure,
            ..
        } => {
            for value in source.expressions() {
                expression_uses(value, UseMode::Value, inputs, uses)?;
            }
            block_uses(success, inputs, uses)?;
            block_uses(failure, inputs, uses)?;
        }
        Statement::Match {
            scrutinee, arms, ..
        } => {
            expression_uses(scrutinee, UseMode::Value, inputs, uses)?;
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    expression_uses(guard, UseMode::Value, inputs, uses)?;
                }
                block_uses(&arm.body, inputs, uses)?;
            }
        }
        Statement::Return { .. } | Statement::Defer { .. } => {
            return None;
        }
        Statement::Break { .. } | Statement::Continue { .. } => {}
    }
    Some(())
}

pub(in crate::semantic) fn check(
    program: &Program,
    inputs: &FlowInputs<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> MoveCheck {
    check_functions(
        (crate::types::FunctionId(0), &program.functions),
        inputs,
        diagnostics,
    )
}

pub(in crate::semantic) fn check_literal(
    body: &BlockStatement,
    standard_result: Option<StandardResult>,
    inputs: &FlowInputs<'_>,
    diagnostics: &mut Vec<Diagnostic>,
    has_errors: bool,
) -> MoveCheck {
    let mut checked = MoveCheck::default();
    let recovering = has_errors || inputs.check_block_inputs(body, &mut checked).is_none();
    if recovering && inputs.iterator_headers.resolved.is_empty() {
        return MoveCheck::default();
    }
    let mut flow = MoveFlow::new(inputs, standard_result, recovering);
    let complete = flow.check_block(body).is_some() && !recovering;
    if complete {
        super::completion::record(&mut checked, body);
        diagnostics.extend(flow.diagnostics);
    } else {
        checked = MoveCheck::default();
    }
    checked.invalid_iterator_headers = flow.invalid_iterator_headers;
    checked
}

pub(in crate::semantic) fn check_functions(
    (first_id, functions): (crate::types::FunctionId, &[crate::ast::FunctionDef]),
    inputs: &FlowInputs<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> MoveCheck {
    let mut results = Vec::new();
    let mut checked = MoveCheck::default();
    for (index, function) in functions.iter().enumerate() {
        let start = function.export.unwrap_or(function.token.span).start;
        let has_errors = diagnostics.iter().any(|diagnostic| {
            diagnostic.span.start >= start && diagnostic.span.start < function.body.close.end
        });
        let Some(signature) = inputs.globals.signature_at(function.name.token.span) else {
            continue;
        };
        if signature.params.len() != function.params.len()
            || !inputs.valid_signature(signature)
            || inputs.declaration_type(function.name.token.span).is_none()
        {
            continue;
        }
        let Some((_, used_types)) = inputs
            .used_types
            .iter()
            .find(|(id, _)| id.0 == first_id.0 + index)
        else {
            continue;
        };
        let parameters_ready =
            function
                .params
                .iter()
                .zip(&signature.params)
                .all(|(parameter, ty)| {
                    if let Some(name) = parameter.binding_name() {
                        inputs.declaration_type(name.token.span).is_some()
                            && inputs.references.parameter_passing_at(name.token.span)
                                == Some(ty.passing)
                    } else if let Some(arm) =
                        inputs.matches.let_pattern_at(parameter.pattern.span())
                    {
                        ty.passing == ParameterPassing::Value
                            && arm.bindings.iter().all(|binding| {
                                inputs.declaration_type(binding.declaration).is_some()
                            })
                    } else {
                        false
                    }
                });
        let id = FunctionId(first_id.0 + index);
        let owner = crate::semantic::bodies::function_owner(
            id,
            function,
            inputs.globals.source_types.active,
        );
        let inputs = &FlowInputs {
            body_facts: inputs
                .body_analyses
                .get(crate::types::BodyId::Function(owner)),
            ..*inputs
        };
        let mut function_check = MoveCheck::default();
        let recovering = has_errors
            || !used_types.iter().all(|ty| inputs.kinds.type_is_valid(ty))
            || !parameters_ready
            || inputs
                .check_block_inputs(&function.body, &mut function_check)
                .is_none();
        if recovering
            && !inputs
                .iterator_headers
                .resolved
                .values()
                .any(|header| header.body == crate::types::BodyId::Function(owner))
        {
            continue;
        }
        let mut flow = MoveFlow::new(
            inputs,
            inputs
                .standard_results
                .iter()
                .find_map(|(id, result)| (id.0 == first_id.0 + index).then_some(*result)),
            recovering,
        );
        for (parameter, ty) in function.params.iter().zip(&signature.params) {
            if let Some(name) = parameter.binding_name() {
                if ty.passing == ParameterPassing::Value && inputs.kinds.contains_move(&ty.ty) {
                    flow.state
                        .bindings
                        .push((name.token.span, Availability::Available));
                }
            } else if let Some(arm) = inputs.matches.let_pattern_at(parameter.pattern.span())
                && ty.passing == ParameterPassing::Value
            {
                flow.bind_pattern_moves(&arm.bindings);
            }
        }
        if flow.check_block(&function.body).is_some() && !recovering {
            super::completion::record(&mut checked, &function.body);
            results.extend(flow.diagnostics);
            checked
                .discarded_values
                .extend(function_check.discarded_values);
            checked
                .self_assignments
                .extend(function_check.self_assignments);
        }
        checked
            .invalid_iterator_headers
            .extend(flow.invalid_iterator_headers);
    }
    diagnostics.extend(results);
    checked
}

impl FlowInputs<'_> {
    fn is_owned_string_source(&self, expression: &Expression) -> bool {
        self.body_facts.is_some_and(|facts| {
            facts
                .expression_types
                .iter()
                .any(|(site, ty)| *site == expression.span() && self.globals.is_owned_string(ty))
        })
    }

    /// 走査する間、写さずに元の場所を貸し出す値かを返します。
    fn is_lent_source(&self, expression: &Expression) -> bool {
        self.is_owned_string_source(expression)
            || self.body_facts.is_some_and(|facts| {
                let mut types = facts.expression_types.iter();
                types.any(|(site, ty)| {
                    *site == expression.span()
                        && (self.globals.is_owned_array(ty)
                            || matches!(ty, ResolvedType::Slice { .. }))
                })
            })
    }

    fn foreach_source_mode(&self, header: Span, expression: &Expression) -> UseMode {
        if self.is_lent_source(expression) {
            return UseMode::PlaceRead;
        }
        match self.iterator_headers.resolved.get(&header) {
            Some(resolved) if matches!(resolved.selected.receiver, Receiver::Place(_)) => {
                UseMode::PlaceRead
            }
            _ => UseMode::Value,
        }
    }

    fn check_block_inputs(&self, block: &BlockStatement, checked: &mut MoveCheck) -> Option<()> {
        for statement in &block.statements {
            self.check_statement_inputs(statement, checked)?;
        }
        Some(())
    }

    fn check_statement_inputs(&self, statement: &Statement, checked: &mut MoveCheck) -> Option<()> {
        match statement {
            Statement::PatternLet { token, value, .. } => {
                if let Some(arm) = self.matches.let_pattern_at(token.span) {
                    for binding in &arm.bindings {
                        self.declaration_type(binding.declaration)?;
                    }
                }
                self.check_expression_inputs(value, checked)?;
            }
            Statement::LetElse {
                token,
                value,
                alternative,
                ..
            } => {
                if let Some(arm) = self.matches.let_pattern_at(token.span) {
                    for binding in &arm.bindings {
                        self.declaration_type(binding.declaration)?;
                    }
                }
                self.check_expression_inputs(value, checked)?;
                self.check_block_inputs(alternative, checked)?;
            }
            Statement::TupleLet { names, value, .. } => {
                for name in names {
                    self.declaration_type(name.token.span)?;
                }
                self.check_expression_inputs(value, checked)?;
            }
            Statement::TupleAssign { names, value, .. } => {
                for name in names {
                    self.declaration_type(self.references.recorded_declaration(name.token.span)?)?;
                }
                self.check_expression_inputs(value, checked)?;
            }
            Statement::Let { name, value, .. } => {
                self.declaration_type(name.token.span)?;
                self.check_expression_inputs(value, checked)?;
            }
            Statement::Expression { expression, .. } => {
                self.check_discard_inputs(expression, checked)?;
            }
            Statement::Return { return_value, .. } => {
                if let Some(value) = return_value {
                    self.check_expression_inputs(value, checked)?;
                }
            }
            Statement::While {
                condition, body, ..
            } => {
                self.check_expression_inputs(condition, checked)?;
                self.check_block_inputs(body, checked)?;
            }
            Statement::ForEach {
                header,
                binding,
                source,
                body,
                ..
            } => {
                if let Some(resolved) = self.iterator_headers.resolved.get(header) {
                    for binding in &resolved.pattern.bindings {
                        self.declaration_type(binding.declaration)?;
                    }
                } else {
                    let ForEachBinding::Identifier(binding) = binding else {
                        return None;
                    };
                    self.declaration_type(binding.token.span)?;
                }
                for expression in source.expressions() {
                    self.check_expression_inputs(expression, checked)?;
                }
                self.check_block_inputs(body, checked)?;
            }
            Statement::For {
                initializer,
                condition,
                update,
                body,
                ..
            } => {
                if let Some(initializer) = initializer {
                    self.check_statement_inputs(initializer, checked)?;
                }
                if let Some(condition) = condition {
                    self.check_expression_inputs(condition, checked)?;
                }
                self.check_block_inputs(body, checked)?;
                if let Some(update) = update {
                    self.check_discard_inputs(update, checked)?;
                }
            }
            Statement::BorrowText {
                source,
                success,
                failure,
                ..
            } => {
                for value in source.expressions() {
                    self.check_expression_inputs(value, checked)?;
                }
                self.check_block_inputs(success, checked)?;
                self.check_block_inputs(failure, checked)?;
            }
            Statement::Match {
                token,
                scrutinee,
                arms,
                close,
            } => self.check_match_inputs(
                Span::new(token.span.start, close.end),
                scrutinee,
                arms,
                checked,
                |inputs, body, checked| inputs.check_block_inputs(body, checked),
            )?,
            Statement::Defer { body, .. } => match body {
                DeferBody::Statement(statement) => {
                    self.check_statement_inputs(statement, checked)?
                }
                DeferBody::Block(block) => self.check_block_inputs(block, checked)?,
            },
            Statement::Break { .. } | Statement::Continue { .. } => {}
        }
        Some(())
    }

    fn check_discard_inputs(&self, expression: &Expression, checked: &mut MoveCheck) -> Option<()> {
        self.check_expression_inputs(expression, checked)?;
        if self
            .aggregate_type(expression)?
            .as_ref()
            .is_some_and(|ty| self.kinds.contains_move(ty))
        {
            checked.discarded_values.push(expression.span());
        }
        Some(())
    }

    fn check_expression_inputs(
        &self,
        expression: &Expression,
        checked: &mut MoveCheck,
    ) -> Option<()> {
        if self.names_no_place(expression.span()) {
            return Some(());
        }
        self.aggregate_type(expression)?;
        match expression {
            Expression::Identifier(_) => {
                let path = self.references.place_path(expression)?;
                if matches!(
                    self.references.parameter_passing_at(path.root_declaration),
                    Some(ParameterPassing::Reference(_))
                ) {
                    self.references
                        .reference_parameter_use_at(expression.span())?;
                }
            }
            Expression::ReferenceArgument { place, .. } => {
                let argument = self.references.reference_argument_at(expression.span())?;
                if !self.kinds.type_is_valid(&argument.ty) {
                    return None;
                }
                self.references.place_path(place)?;
                self.check_expression_inputs(place, checked)?;
            }
            Expression::MemberAccess { object, .. } => {
                self.check_expression_inputs(object, checked)?
            }
            Expression::IndexAccess { array, index, .. } => {
                self.check_expression_inputs(array, checked)?;
                self.check_expression_inputs(index, checked)?;
            }
            Expression::SliceAccess {
                array, start, end, ..
            } => {
                self.check_expression_inputs(array, checked)?;
                self.check_expression_inputs(start, checked)?;
                self.check_expression_inputs(end, checked)?;
            }
            Expression::CompoundAssign { left, right, .. } => {
                self.check_expression_inputs(left, checked)?;
                self.check_expression_inputs(right, checked)?;
            }
            Expression::Assign { left, value, .. } => {
                self.check_expression_inputs(left, checked)?;
                self.check_expression_inputs(value, checked)?;
                if matches!(
                    (&**left, &**value),
                    (Expression::Identifier(_), Expression::Identifier(_))
                ) && self
                    .aggregate_type(left)?
                    .as_ref()
                    .is_some_and(|ty| self.kinds.contains_move(ty))
                    // 所有値の代入に絞った後なので、右辺が場所を持たない定数になることはない
                    && self.references.place_path(left)?.root_declaration
                        == self.references.place_path(value)?.root_declaration
                {
                    checked.self_assignments.push(expression.span());
                }
            }
            Expression::Prefix { right, .. } => {
                for operand in right.prefix_chain() {
                    if matches!(operand, Expression::Prefix { .. }) {
                        self.aggregate_type(operand)?;
                    } else {
                        self.check_expression_inputs(operand, checked)?;
                    }
                }
            }
            Expression::Cast { operand, .. } | Expression::Propagate { operand, .. } => {
                self.check_expression_inputs(operand, checked)?
            }
            Expression::Infix { left, right, .. } => {
                let mut pending = vec![right.as_ref(), left.as_ref()];
                while let Some(expression) = pending.pop() {
                    if let Expression::Infix { left, right, .. } = expression {
                        self.aggregate_type(expression)?;
                        pending.push(right);
                        pending.push(left);
                    } else {
                        self.check_expression_inputs(expression, checked)?;
                    }
                }
            }
            Expression::MethodCall { receiver, .. } => {
                self.check_method_receiver(expression, receiver)?;
                for operand in expression.call_operands()? {
                    self.check_expression_inputs(operand, checked)?;
                }
            }
            Expression::Call { arguments, .. } | Expression::Constructor { arguments, .. } => {
                let mut pending: Vec<_> = arguments.iter().rev().collect();
                while let Some(argument) = pending.pop() {
                    if let Expression::Call { arguments, .. } = argument {
                        self.aggregate_type(argument)?;
                        pending.extend(arguments.iter().rev());
                    } else {
                        self.check_expression_inputs(argument, checked)?;
                    }
                }
            }
            Expression::StructLiteral { fields, .. } => {
                for (_, value) in fields {
                    self.check_expression_inputs(value, checked)?;
                }
            }
            Expression::ArrayLiteral { elements, .. }
            | Expression::TupleLiteral { elements, .. } => {
                for element in elements {
                    self.check_expression_inputs(element, checked)?;
                }
            }
            Expression::ValueIf {
                condition,
                consequence,
                alternative,
                ..
            } => {
                self.check_expression_inputs(condition, checked)?;
                self.check_expression_inputs(consequence, checked)?;
                self.check_expression_inputs(alternative, checked)?;
            }
            Expression::LetIn {
                name, value, body, ..
            } => {
                self.check_expression_inputs(value, checked)?;
                self.declaration_type(name.token.span)?;
                self.check_expression_inputs(body, checked)?;
            }
            Expression::If {
                condition,
                consequence,
                alternative,
                ..
            } => {
                self.check_expression_inputs(condition, checked)?;
                self.check_block_inputs(consequence, checked)?;
                if let Some(alternative) = alternative {
                    self.check_block_inputs(alternative, checked)?;
                }
            }
            Expression::Match {
                token,
                scrutinee,
                arms,
                close,
            } => self.check_match_inputs(
                Span::new(token.span.start, close.end),
                scrutinee,
                arms,
                checked,
                |inputs, body, checked| inputs.check_expression_inputs(body, checked),
            )?,
            _ => {}
        }
        Some(())
    }

    fn check_match_inputs<B>(
        &self,
        site: Span,
        scrutinee: &Expression,
        arms: &[MatchArm<B>],
        checked: &mut MoveCheck,
        check_arm: impl Fn(&Self, &B, &mut MoveCheck) -> Option<()>,
    ) -> Option<()> {
        let match_site = self.matches.match_at(site)?;
        if match_site.arms.len() != arms.len() {
            return None;
        }
        match (match_site.mode, scrutinee) {
            (MatchMode::Observe, Expression::ReferenceArgument { place, .. }) => {
                self.references.place_path(place)?;
                self.check_expression_inputs(place, checked)?;
            }
            _ => self.check_expression_inputs(scrutinee, checked)?,
        }
        for (arm, resolved_arm) in arms.iter().zip(&match_site.arms) {
            for binding in &resolved_arm.bindings {
                self.declaration_type(binding.declaration)?;
            }
            if let Some(guard) = &arm.guard {
                self.check_expression_inputs(guard, checked)?;
            }
            check_arm(self, &arm.body, checked)?;
        }
        Some(())
    }

    fn valid_signature(&self, signature: &FunctionSignature) -> bool {
        self.kinds.type_is_valid(&signature.return_type)
            && signature
                .params
                .iter()
                .all(|parameter| self.kinds.type_is_valid(&parameter.ty))
    }

    fn declaration_type(&self, declaration: Span) -> Option<&ResolvedType> {
        self.declarations
            .type_at(declaration)
            .filter(|ty| self.kinds.type_is_valid(ty))
    }

    fn is_opaque_comparison(
        &self,
        site: Span,
        operator: &str,
        left: &Expression,
        right: &Expression,
    ) -> bool {
        if !super::super::typing::is_comparison(operator) {
            return false;
        }
        let Some(facts) = self.body_facts else {
            return false;
        };
        let type_at = |span| {
            facts
                .expression_types
                .iter()
                .find_map(|(site, ty)| (*site == span).then_some(ty))
        };
        type_at(site) == Some(&ResolvedType::Bool)
            && matches!(type_at(left.span()), Some(ty @ ResolvedType::OpaqueParameter { .. })
                if Some(ty) == type_at(right.span()))
    }

    fn is_bound_arithmetic(&self, site: Span) -> bool {
        self.body_facts
            .is_some_and(|facts| facts.bound_arithmetic.contains_key(&site))
    }

    fn infix_operand_modes(
        &self,
        site: Span,
        operator: &str,
        left: &Expression,
        right: &Expression,
    ) -> [UseMode; 2] {
        let string_comparison = self.body_facts.is_some_and(|facts| {
            facts
                .string_comparisons
                .iter()
                .any(|(span, _)| *span == site)
        });
        let read_owned = self.is_bound_arithmetic(site)
            || self.is_opaque_comparison(site, operator, left, right);
        [left, right].map(|operand| {
            if string_comparison && self.is_owned_string_source(operand) {
                UseMode::PlaceRead
            } else {
                self.operand_mode(operand, read_owned)
            }
        })
    }

    fn operand_mode(&self, operand: &Expression, read_owned: bool) -> UseMode {
        if read_owned
            && matches!(operand, Expression::Identifier(_))
            && self
                .references
                .reference_parameter_use_at(operand.span())
                .is_none()
        {
            UseMode::PlaceRead
        } else {
            UseMode::Value
        }
    }

    fn compound_operand_modes(
        &self,
        left: &Expression,
        right: &Expression,
        bounded: bool,
    ) -> [UseMode; 2] {
        if bounded {
            [left, right].map(|operand| self.operand_mode(operand, true))
        } else {
            [UseMode::PlaceRead, UseMode::Value]
        }
    }

    // 束縛を持たない名前。場所を求めると情報の欠落と誤認し、本体全体の所有検査が黙って飛ぶ。
    fn names_no_place(&self, site: Span) -> bool {
        self.body_facts.is_some_and(|facts| {
            facts.constants.contains_key(&site)
                || facts
                    .callback_arguments
                    .iter()
                    .any(|(argument, _)| *argument == site)
        })
    }

    // 内側のNoneは所有に関係しないscalar式、外側のNoneは解決情報の欠落を表す
    fn aggregate_type(&self, expression: &Expression) -> Option<Option<ResolvedType>> {
        if self.names_no_place(expression.span()) {
            return Some(None);
        }
        let ty = match expression {
            Expression::ValueIf { .. } | Expression::LetIn { .. } => self
                .body_facts?
                .expression_types
                .iter()
                .find_map(|(site, ty)| (*site == expression.span()).then(|| ty.clone()))?,
            Expression::Propagate { .. } => {
                self.body_facts?
                    .propagations
                    .iter()
                    .find_map(|(site, facts)| {
                        (*site == expression.span()).then(|| facts.success_type.clone())
                    })?
            }
            Expression::Identifier(_) => {
                let path = self.references.place_path(expression)?;
                self.declaration_type(path.root_declaration)?.clone()
            }
            Expression::Call { .. } | Expression::MethodCall { .. } => {
                if self
                    .arithmetic
                    .wrapping_plan_at(expression.span())
                    .is_some()
                    || self
                        .arithmetic
                        .saturating_plan_at(expression.span())
                        .is_some()
                {
                    return Some(None);
                }
                let signature = self.calls.signature_at(expression.span(), self.globals)?;
                if !self.valid_signature(signature) {
                    return None;
                }
                signature.return_type.clone()
            }
            Expression::StructLiteral { .. } => {
                ResolvedType::Struct(self.literals.struct_at(expression.span())?)
            }
            Expression::Constructor { .. } => {
                ResolvedType::Enum(self.constructors.constructor_at(expression.span())?.enum_id)
            }
            Expression::Match { .. } => self
                .matches
                .match_at(expression.span())?
                .result_type
                .clone(),
            Expression::MemberAccess { object, member, .. } => {
                let Some(ResolvedType::Struct(id)) = self.aggregate_type(object)? else {
                    return Some(None);
                };
                if self
                    .globals
                    .buffer_quantity(&ResolvedType::Struct(id), &member.value)
                    .is_some()
                    || (self.globals.is_owned_string(&ResolvedType::Struct(id))
                        && matches!(member.value.as_str(), "capacity" | "bytes"))
                {
                    return Some(None);
                }
                self.globals
                    .structs
                    .get(id.0)?
                    .field(&member.value)?
                    .ty
                    .clone()
            }
            Expression::IndexAccess { array, .. } => {
                let Some(ResolvedType::Array { element, .. } | ResolvedType::Slice { element, .. }) =
                    self.aggregate_type(array)?
                else {
                    return Some(None);
                };
                *element
            }
            _ => return Some(None),
        };
        self.kinds.type_is_valid(&ty).then_some(Some(ty))
    }

    fn implicit_receiver(&self, call: &Expression, index: usize) -> Option<&ReferenceArgument> {
        if index != 0 || !matches!(call, Expression::MethodCall { .. }) {
            return None;
        }
        self.references.implicit_reference_at(CallOperandKey {
            call: call.span(),
            index,
        })
    }

    fn check_method_receiver(&self, call: &Expression, receiver: &Expression) -> Option<()> {
        let parameter = self
            .calls
            .signature_at(call.span(), self.globals)?
            .params
            .first()?;
        match (parameter.passing, self.implicit_receiver(call, 0)) {
            (ParameterPassing::Value, None) => Some(()),
            (ParameterPassing::Reference(access), Some(reference))
                if reference.access == access
                    && reference.ty == parameter.ty
                    && self.references.place_path(receiver).as_ref() == Some(&reference.path) =>
            {
                Some(())
            }
            _ => None,
        }
    }

    fn consumed_roots(
        &self,
        expression: &Expression,
        mode: UseMode,
        roots: &mut Vec<ReferencePlacePath>,
    ) -> Option<()> {
        let mut uses = Vec::new();
        expression_uses(expression, mode, self, &mut uses)?;
        for (expression, mode) in uses {
            if matches!(expression, Expression::Identifier(_))
                && mode == UseMode::Value
                && self
                    .aggregate_type(expression)?
                    .as_ref()
                    .is_some_and(|ty| self.kinds.contains_move(ty))
            {
                let path = self.references.place_path(expression)?;
                if !matches!(
                    self.references.parameter_passing_at(path.root_declaration),
                    Some(ParameterPassing::Reference(_))
                ) {
                    roots.push(path);
                }
            }
        }
        Some(())
    }
}

#[derive(Clone, Debug)]
struct LoopFlowContext {
    frame_depth: usize,
    outer_bindings: usize,
    break_states: Vec<FlowState>,
    continue_states: Vec<FlowState>,
}

#[derive(Clone)]
struct MoveFlow<'a> {
    inputs: &'a FlowInputs<'a>,
    standard_result: Option<StandardResult>,
    return_move_exception: Option<Span>,
    state: FlowState,
    diagnostics: Vec<Diagnostic>,
    conflicting_roots: Vec<Span>,
    frames: Vec<Frame<'a>>,
    observed_guards: Vec<ReferencePlacePath>,
    loop_stack: Vec<LoopFlowContext>,
    recovering: bool,
    invalid_iterator_headers: HashSet<Span>,
}

impl<'a> MoveFlow<'a> {
    fn new(
        inputs: &'a FlowInputs<'a>,
        standard_result: Option<StandardResult>,
        recovering: bool,
    ) -> Self {
        Self {
            inputs,
            standard_result,
            recovering,
            loop_stack: Vec::new(),
            return_move_exception: None,
            state: FlowState::default(),
            diagnostics: Vec::new(),
            conflicting_roots: Vec::new(),
            frames: Vec::new(),
            observed_guards: Vec::new(),
            invalid_iterator_headers: HashSet::new(),
        }
    }

    fn report(&mut self, message: &str, span: Span) {
        if !self
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.span == span && diagnostic.message == message)
        {
            self.diagnostics.push(Diagnostic::new(message, span));
        }
    }

    fn report_moved(&mut self, expression: &Expression) -> Option<()> {
        let path = self.inputs.references.place_path(expression)?;
        self.report_moved_at(&path, expression.span());
        Some(())
    }

    fn report_moved_at(&mut self, path: &ReferencePlacePath, site: Span) {
        if !self.conflicting_roots.contains(&path.root_declaration) {
            self.report("use of moved value", site);
        }
    }

    fn check_call(&mut self, mut call: &Expression) -> Option<()> {
        while let Expression::Call { arguments, .. } = call
            && let [argument @ Expression::Call { .. }] = arguments.as_slice()
        {
            self.inputs.aggregate_type(argument)?;
            call = argument;
        }
        let outer = self.conflicting_roots.len();
        let operands = call.call_operands()?;
        let mut consumed = Vec::new();
        for (index, argument) in operands.clone().enumerate() {
            let mode = receiver_use_mode(self.inputs.implicit_receiver(call, index));
            let mut roots = Vec::new();
            self.inputs.consumed_roots(argument, mode, &mut roots)?;
            consumed.push(roots);
        }
        for (index, argument) in operands.clone().enumerate() {
            let reference = if matches!(argument, Expression::ReferenceArgument { .. }) {
                Some(
                    self.inputs
                        .references
                        .reference_argument_at(argument.span())?,
                )
            } else {
                self.inputs.implicit_receiver(call, index)
            };
            let Some(reference) = reference else {
                continue;
            };
            let path = &reference.path;
            if consumed.iter().enumerate().any(|(other, roots)| {
                other != index && roots.iter().any(|root| path.overlaps(root))
            }) && !self.conflicting_roots.contains(&path.root_declaration)
            {
                self.report(
                    "reference argument overlaps a move in another argument of the same call",
                    argument.span(),
                );
                self.conflicting_roots.push(path.root_declaration);
            }
        }
        for (index, argument) in operands.enumerate() {
            if let Some(reference) = self.inputs.implicit_receiver(call, index) {
                if reference.access == ReferenceAccess::Mutable {
                    self.check_protected_write(&reference.path, argument.span());
                }
                self.check_expression(argument, UseMode::PlaceRead)?;
            } else {
                self.check_expression(argument, UseMode::Value)?;
            }
        }
        self.conflicting_roots.truncate(outer);
        Some(())
    }

    fn register_defer(
        &mut self,
        body: &'a DeferBody,
        condition: &'a DeferCondition,
        registration: Span,
    ) -> Option<()> {
        let mut uses = Vec::new();
        match body {
            DeferBody::Statement(statement) => statement_uses(statement, self.inputs, &mut uses)?,
            DeferBody::Block(block) => block_uses(block, self.inputs, &mut uses)?,
        }
        let mut captured_roots = Vec::new();
        for (expression, mode) in uses {
            let Some(path) = self.inputs.references.place_path(expression) else {
                continue;
            };
            // defer内の宣言spanは登録位置より後にあり、同名の外側束縛とは区別できる
            if path.root_declaration.start >= registration.start
                || (mode == UseMode::AssignmentPlace && path.projections.is_empty())
                || captured_roots.contains(&path.root_declaration)
                || !self
                    .inputs
                    .kinds
                    .contains_move(self.inputs.declaration_type(path.root_declaration)?)
            {
                continue;
            }
            if !self.place_is_available(expression)? {
                self.report_moved(expression)?;
            }
            captured_roots.push(path.root_declaration);
        }
        self.frames.last_mut()?.deferred.push(Deferred {
            body,
            condition,
            captured_roots,
        });
        Some(())
    }

    fn unwind(&mut self, depth: usize) -> Option<FlowExit> {
        while self.frames.len() > depth {
            if let Some(deferred) = self.frames.last_mut()?.deferred.pop() {
                let exit = match deferred.body {
                    DeferBody::Statement(statement) => self.check_child_statement(statement)?,
                    DeferBody::Block(block) => self.check_block(block)?,
                };
                match exit {
                    FlowExit::Reachable(state) => self.state = state,
                    FlowExit::Unreachable => return Some(FlowExit::Unreachable),
                }
            } else {
                self.frames.pop();
            }
        }
        Some(FlowExit::Reachable(self.state.clone()))
    }

    fn return_outcome(&self, value: &Expression) -> Option<bool> {
        let result = self.standard_result?;
        let constructor = self.inputs.constructors.constructor_at(value.span())?;
        if constructor.enum_id != result.enum_id {
            return None;
        }
        if constructor.variant_id == result.ok_variant {
            Some(true)
        } else if constructor.variant_id == result.err_variant {
            Some(false)
        } else {
            None
        }
    }

    fn unwind_return(&mut self, success: bool) -> Option<FlowExit> {
        if success {
            // 成功時は、実行しない登録をすべて外してから通常deferのmoveを検査する
            for frame in &mut self.frames {
                frame
                    .deferred
                    .retain(|deferred| *deferred.condition == DeferCondition::Always);
            }
        }
        self.unwind(0)
    }

    fn check_return(&mut self, value: Option<&Expression>) -> Option<()> {
        let conditional = self
            .frames
            .iter()
            .flat_map(|frame| &frame.deferred)
            .any(|deferred| *deferred.condition == DeferCondition::OnError);
        if !conditional {
            if let Some(value) = value {
                self.check_expression(value, UseMode::Value)?;
            }
            self.unwind(0)?;
            return Some(());
        }
        let outcome = value.and_then(|value| self.return_outcome(value));
        if outcome == Some(true)
            && let Some(Expression::Constructor { arguments, .. }) = value
            && let [argument @ Expression::Identifier(_)] = arguments.as_slice()
        {
            self.return_move_exception = Some(argument.span());
        }
        if let Some(value) = value {
            self.check_expression(value, UseMode::Value)?;
        }
        self.return_move_exception = None;
        if let Some(success) = outcome {
            self.unwind_return(success)?;
        } else {
            // 戻り式評価後の状態を共有せず、非復帰の片側からも他方を独立に検査する
            let mut failure = self.clone();
            failure.diagnostics.clear();
            self.unwind_return(true)?;
            failure.unwind_return(false)?;
            self.invalid_iterator_headers
                .extend(failure.invalid_iterator_headers);
            for diagnostic in failure.diagnostics {
                self.report(&diagnostic.message, diagnostic.span);
            }
        }
        Some(())
    }

    fn check_recoverably<T>(&mut self, check: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        // 不完全な文の状態を後続のヘッダの借用検査に持ち込まない。
        let snapshot = self.recovering.then(|| self.clone());
        let result = check(self);
        if result.is_none()
            && let Some(mut snapshot) = snapshot
        {
            snapshot.invalid_iterator_headers = std::mem::take(&mut self.invalid_iterator_headers);
            *self = snapshot;
        }
        result
    }

    fn check_child_statement(&mut self, statement: &'a Statement) -> Option<FlowExit> {
        self.check_recoverably(|flow| flow.check_statement(statement))
            .or_else(|| {
                self.recovering
                    .then(|| FlowExit::Reachable(self.state.clone()))
            })
    }

    fn check_block(&mut self, block: &'a BlockStatement) -> Option<FlowExit> {
        let outer = self.state.bindings.len();
        let depth = self.frames.len();
        self.frames.push(Frame::default());
        let result = (|| {
            for statement in &block.statements {
                match self.check_child_statement(statement)? {
                    FlowExit::Reachable(state) => self.state = state,
                    FlowExit::Unreachable => return Some(FlowExit::Unreachable),
                }
            }
            match self.unwind(depth)? {
                FlowExit::Reachable(mut state) => {
                    state.bindings.truncate(outer);
                    self.state = state.clone();
                    Some(FlowExit::Reachable(state))
                }
                FlowExit::Unreachable => Some(FlowExit::Unreachable),
            }
        })();
        self.frames.truncate(depth);
        result
    }

    fn check_text_header(
        &mut self,
        source: &'a crate::ast::TextSource,
        name: &'a crate::ast::Identifier,
    ) -> Option<()> {
        let (base, endpoints) = match source {
            crate::ast::TextSource::Substring { place, start, end } => {
                (place.as_ref(), Some((start.as_ref(), end.as_ref())))
            }
            crate::ast::TextSource::Utf8 { argument } => {
                let Expression::ReferenceArgument { place, .. } = argument.as_ref() else {
                    return None;
                };
                match place.as_ref() {
                    Expression::SliceAccess {
                        array, start, end, ..
                    } => (array.as_ref(), Some((start.as_ref(), end.as_ref()))),
                    base => (base, None),
                }
            }
        };
        self.check_expression(base, UseMode::PlaceRead)?;
        let path = self.inputs.references.place_path(base)?;
        self.frames.push(Frame {
            deferred: Vec::new(),
            loan: Some(Loan { path, name }),
        });
        if let Some((start, end)) = endpoints {
            self.check_expression(start, UseMode::Value)?;
            self.check_expression(end, UseMode::Value)?;
        }
        Some(())
    }

    fn check_statement(&mut self, statement: &'a Statement) -> Option<FlowExit> {
        match statement {
            Statement::PatternLet { token, value, .. } => {
                self.check_expression(value, UseMode::Value)?;
                if let Some(arm) = self.inputs.matches.let_pattern_at(token.span) {
                    self.bind_pattern_moves(&arm.bindings);
                }
            }
            Statement::LetElse {
                token,
                value,
                alternative,
                ..
            } => {
                self.check_expression(value, UseMode::Value)?;
                let entry = self.state.clone();
                let frames = self.frames.clone();
                let _ = self.check_block(alternative)?;
                self.state = entry;
                self.frames = frames;
                if let Some(arm) = self.inputs.matches.let_pattern_at(token.span) {
                    self.bind_pattern_moves(&arm.bindings);
                }
            }
            Statement::TupleLet { value, .. } => {
                self.check_expression(value, UseMode::Value)?;
            }
            Statement::TupleAssign { names, value, .. } => {
                self.check_expression(value, UseMode::Value)?;
                if self.has_protected_places() {
                    for name in names {
                        let span = name.token.span;
                        let path = ReferencePlacePath {
                            root_declaration: self.inputs.references.recorded_declaration(span)?,
                            projections: Vec::new(),
                        };
                        self.check_protected_write(&path, span);
                    }
                }
            }
            Statement::Let { name, value, .. } => {
                self.check_expression(value, UseMode::Value)?;
                let ty = self.inputs.declaration_type(name.token.span)?;
                if self.inputs.kinds.contains_move(ty) {
                    self.state
                        .bindings
                        .push((name.token.span, Availability::Available));
                }
            }
            Statement::Expression {
                expression:
                    Expression::If {
                        condition,
                        consequence,
                        alternative,
                        ..
                    },
                ..
            } => {
                self.check_expression(condition, UseMode::Value)?;
                let entry = self.state.clone();
                let frames = self.frames.clone();
                let then_exit = self.check_block(consequence)?;
                self.state = entry.clone();
                self.frames = frames.clone();
                let else_exit = if let Some(alternative) = alternative {
                    self.check_block(alternative)?
                } else {
                    FlowExit::Reachable(entry)
                };
                self.frames = frames;
                return Some(then_exit.join(else_exit));
            }
            Statement::Expression { expression, .. } => {
                self.check_expression(expression, UseMode::Value)?;
            }
            Statement::Return { return_value, .. } => {
                self.check_return(return_value.as_ref())?;
                return Some(FlowExit::Unreachable);
            }
            Statement::While {
                condition, body, ..
            } => return self.check_loop(LoopHead::Conditional(Some(condition)), body, None),
            Statement::ForEach {
                header,
                binding,
                source,
                body,
                ..
            } => {
                if let (Some(resolved), ForEachSource::Array { expression }) = (
                    self.inputs.iterator_headers.resolved.get(header),
                    source.as_ref(),
                ) {
                    return self.check_iterator_loop(*header, resolved, expression, body);
                }
                let binding = match binding {
                    ForEachBinding::Identifier(binding)
                        if self.inputs.declaration_type(binding.token.span).is_some() =>
                    {
                        binding.token.span
                    }
                    _ if self.recovering => {
                        for expression in source.expressions() {
                            let mode = if self.inputs.references.place_path(expression).is_some() {
                                UseMode::PlaceRead
                            } else {
                                UseMode::Value
                            };
                            let _ = self
                                .check_recoverably(|flow| flow.check_expression(expression, mode));
                        }
                        return self.check_loop(LoopHead::InvalidForEach, body, None);
                    }
                    _ => return None,
                };
                for expression in source.expressions() {
                    let mode = self.inputs.foreach_source_mode(*header, expression);
                    self.check_expression(expression, mode)?;
                }
                if let ForEachSource::Array { expression } = source.as_ref()
                    && self.inputs.is_lent_source(expression)
                {
                    let Statement::ForEach {
                        binding: ForEachBinding::Identifier(name),
                        ..
                    } = statement
                    else {
                        unreachable!()
                    };
                    // 反復元は場所として読むので、要素を値で受け取れるかはここで確かめる。
                    let element = self.inputs.declaration_type(binding)?;
                    if self.inputs.kinds.contains_move(element) {
                        self.report("cannot move an element out of an array", expression.span());
                    }
                    let path = self.inputs.references.place_path(expression)?;
                    let depth = self.frames.len();
                    self.frames.push(Frame {
                        deferred: Vec::new(),
                        loan: Some(Loan { path, name }),
                    });
                    let exit = self.check_loop(LoopHead::LegacyForEach(binding), body, None);
                    self.frames.truncate(depth);
                    return exit;
                }
                return self.check_loop(LoopHead::LegacyForEach(binding), body, None);
            }
            Statement::For {
                initializer,
                condition,
                update,
                body,
                ..
            } => {
                let outer = self.state.bindings.len();
                if let Some(initializer) = initializer {
                    match self.check_statement(initializer)? {
                        FlowExit::Reachable(state) => self.state = state,
                        FlowExit::Unreachable => return Some(FlowExit::Unreachable),
                    }
                }
                let mut exit = self.check_loop(
                    LoopHead::Conditional(condition.as_ref()),
                    body,
                    update.as_deref(),
                )?;
                if let FlowExit::Reachable(state) = &mut exit {
                    state.bindings.truncate(outer);
                }
                return Some(exit);
            }
            Statement::Defer {
                token,
                body,
                condition,
            } => {
                self.register_defer(body, condition, token.span)?;
            }
            Statement::BorrowText {
                name,
                source,
                success,
                failure,
                ..
            } => {
                let frames = self.frames.clone();
                self.check_text_header(source, name)?;
                let entry = self.state.clone();
                let success_exit = self.check_block(success)?;
                self.state = entry;
                self.frames = frames.clone();
                let failure_exit = self.check_block(failure)?;
                self.frames = frames;
                return Some(success_exit.join(failure_exit));
            }
            Statement::Match {
                token,
                scrutinee,
                arms,
                close,
            } => {
                return self.check_match_arms(
                    Span::new(token.span.start, close.end),
                    scrutinee,
                    arms,
                    |flow, body| flow.check_block(body),
                );
            }
            Statement::Break { .. } => {
                let (target_depth, outer_bindings) = match self.loop_stack.last() {
                    Some(ctx) => (ctx.frame_depth, ctx.outer_bindings),
                    None => return Some(FlowExit::Unreachable),
                };
                if let FlowExit::Reachable(mut state) = self.unwind(target_depth)? {
                    state.bindings.truncate(outer_bindings);
                    if let Some(ctx) = self.loop_stack.last_mut() {
                        ctx.break_states.push(state);
                    }
                }
                return Some(FlowExit::Unreachable);
            }
            Statement::Continue { .. } => {
                let (target_depth, outer_bindings) = match self.loop_stack.last() {
                    Some(ctx) => (ctx.frame_depth, ctx.outer_bindings),
                    None => return Some(FlowExit::Unreachable),
                };
                if let FlowExit::Reachable(mut state) = self.unwind(target_depth)? {
                    state.bindings.truncate(outer_bindings);
                    if let Some(ctx) = self.loop_stack.last_mut() {
                        ctx.continue_states.push(state);
                    }
                }
                return Some(FlowExit::Unreachable);
            }
        }
        Some(FlowExit::Reachable(self.state.clone()))
    }

    fn bind_pattern_moves(&mut self, bindings: &[ResolvedBinding]) {
        for binding in bindings {
            if self.inputs.kinds.contains_move(&binding.ty) {
                self.state
                    .bindings
                    .push((binding.declaration, Availability::Available));
            }
        }
    }

    fn check_match_arms<'b, B>(
        &mut self,
        site: Span,
        scrutinee: &'b Expression,
        arms: &'b [MatchArm<B>],
        mut check_arm: impl FnMut(&mut Self, &'b B) -> Option<FlowExit>,
    ) -> Option<FlowExit> {
        let match_site = self.inputs.matches.match_at(site)?;
        match match_site.mode {
            MatchMode::Owned => self.check_expression(scrutinee, UseMode::Value)?,
            MatchMode::Observe => self.check_expression(scrutinee, UseMode::PlaceRead)?,
        }
        if arms.iter().any(|arm| arm.guard.is_some()) {
            let observed = if match_site.mode == MatchMode::Observe {
                let place = match scrutinee {
                    Expression::ReferenceArgument { place, .. } => place,
                    place => place,
                };
                Some(self.inputs.references.place_path(place)?)
            } else {
                None
            };
            return self.check_guarded_match(match_site, arms, observed.as_ref(), check_arm);
        }
        let entry = self.state.clone();
        let frames = self.frames.clone();
        let mut joined: Option<FlowExit> = None;
        for (arm, resolved_arm) in arms.iter().zip(&match_site.arms) {
            self.state = entry.clone();
            self.frames = frames.clone();
            let exit =
                self.check_selected_arm(&resolved_arm.bindings, &arm.body, &mut check_arm)?;
            joined = Some(match joined {
                None => exit,
                Some(prev) => prev.join(exit),
            });
        }
        self.frames = frames;
        Some(joined.unwrap_or(FlowExit::Reachable(entry)))
    }

    fn check_guarded_match<'b, B>(
        &mut self,
        site: &MatchSite,
        arms: &'b [MatchArm<B>],
        observed: Option<&ReferencePlacePath>,
        mut check_arm: impl FnMut(&mut Self, &'b B) -> Option<FlowExit>,
    ) -> Option<FlowExit> {
        let globals = self.inputs.globals;
        let space = PatternRegions::new(site, &globals.enums, &globals.structs);
        let entry = self.state.clone();
        let frames = self.frames.clone();
        let mut pending = vec![(space.whole(), entry.clone())];
        let mut joined = FlowExit::Unreachable;
        for (index, (arm, resolved)) in arms.iter().zip(&site.arms).enumerate() {
            let mut next = Vec::new();
            let mut reached = false;
            for (region, state) in pending {
                let (matched, missed) = space.split(&region, index);
                let Some(matched) = matched else {
                    next.push((region, state));
                    continue;
                };
                reached = true;
                self.state = state.clone();
                self.frames = frames.clone();
                if let Some(guard) = &arm.guard {
                    self.check_match_guard(guard, observed)?;
                    keep_guard_fallback(&mut next, region, state, matched, missed, &self.state);
                } else if let Some(missed) = missed {
                    next.push((missed, state));
                }
                let exit =
                    self.check_selected_arm(&resolved.bindings, &arm.body, &mut check_arm)?;
                joined = joined.join(exit);
            }
            if !reached {
                let saved_breaks = self.loop_stack.last().map(|c| c.break_states.len());
                let saved_conts = self.loop_stack.last().map(|c| c.continue_states.len());
                self.state = entry.clone();
                self.frames = frames.clone();
                if let Some(guard) = &arm.guard {
                    self.check_match_guard(guard, observed)?;
                }
                self.check_selected_arm(&resolved.bindings, &arm.body, &mut check_arm)?;
                if let (Some(len), Some(ctx)) = (saved_breaks, self.loop_stack.last_mut()) {
                    ctx.break_states.truncate(len);
                }
                if let (Some(len), Some(ctx)) = (saved_conts, self.loop_stack.last_mut()) {
                    ctx.continue_states.truncate(len);
                }
            }
            pending = next;
        }
        self.frames = frames;
        Some(joined)
    }

    fn check_selected_arm<'b, B>(
        &mut self,
        bindings: &[ResolvedBinding],
        body: &'b B,
        check_arm: &mut impl FnMut(&mut Self, &'b B) -> Option<FlowExit>,
    ) -> Option<FlowExit> {
        let outer = self.state.bindings.len();
        self.bind_pattern_moves(bindings);
        let mut exit = check_arm(self, body)?;
        if let FlowExit::Reachable(state) = &mut exit {
            state.bindings.truncate(outer);
        }
        Some(exit)
    }

    fn check_match_guard(
        &mut self,
        guard: &Expression,
        observed: Option<&ReferencePlacePath>,
    ) -> Option<()> {
        let outer = self.observed_guards.len();
        self.observed_guards.extend(observed.cloned());
        let result = self.check_expression(guard, UseMode::Value);
        self.observed_guards.truncate(outer);
        result
    }

    fn has_protected_places(&self) -> bool {
        !self.observed_guards.is_empty() || self.frames.iter().any(|frame| frame.loan.is_some())
    }

    fn check_protected_write(&mut self, path: &ReferencePlacePath, span: Span) -> bool {
        let mut overlaps = self
            .observed_guards
            .iter()
            .any(|observed| observed.overlaps(path));
        if overlaps {
            self.report(
                "`match` guard cannot change or consume the observed place",
                span,
            );
        }
        let names: Vec<_> = self
            .frames
            .iter()
            .filter_map(|frame| frame.loan.as_ref())
            .filter(|loan| loan.path.overlaps(path))
            .map(|loan| loan.name.value.clone())
            .collect();
        for name in names {
            overlaps = true;
            self.report(
                &format!(
                    "cannot change, mutably borrow or move this place while `{name}` borrows it"
                ),
                span,
            );
        }
        overlaps
    }

    fn check_iterator_loop(
        &mut self,
        header: Span,
        resolved: &'a ResolvedHeader,
        source: &'a Expression,
        body: &'a BlockStatement,
    ) -> Option<FlowExit> {
        let before = self.diagnostics.len();
        let mode = self.inputs.foreach_source_mode(header, source);
        let exit = self.check_expression(source, mode).and_then(|()| {
            self.check_loop(LoopHead::Iterator(resolved, source.span()), body, None)
        });
        let site = source.span();
        if exit.is_none()
            || self.diagnostics[before..]
                .iter()
                .any(|error| site.start <= error.span.start && error.span.end <= site.end)
        {
            self.invalid_iterator_headers.insert(header);
        }
        exit
    }

    fn check_loop(
        &mut self,
        check: LoopHead<'a>,
        body: &'a BlockStatement,
        update: Option<&'a Expression>,
    ) -> Option<FlowExit> {
        let entry = self.state.clone();
        let frames = self.frames.clone();
        let frame_depth = self.frames.len();
        let outer_bindings = self.state.bindings.len();
        self.loop_stack.push(LoopFlowContext {
            frame_depth,
            outer_bindings,
            break_states: Vec::new(),
            continue_states: Vec::new(),
        });
        let mut head = entry.clone();
        let result = (|| loop {
            if let Some(ctx) = self.loop_stack.last_mut() {
                ctx.break_states.clear();
                ctx.continue_states.clear();
            }
            self.state = head.clone();
            self.frames = frames.clone();
            self.check_loop_head(&check)?;
            let condition_exit = self.state.clone();
            let outer = self.state.bindings.len();
            self.bind_loop_item(&check)?;
            let body_exit = self.check_block(body)?;
            let mut back_edge_states = Vec::new();
            if let FlowExit::Reachable(mut body_state) = body_exit {
                body_state.bindings.truncate(outer);
                if let Some(update) = update {
                    self.state = body_state;
                    self.frames = frames.clone();
                    self.check_expression(update, UseMode::Value)?;
                    body_state = self.state.clone();
                }
                back_edge_states.push(body_state);
            }
            let continue_states = if let Some(ctx) = self.loop_stack.last_mut() {
                std::mem::take(&mut ctx.continue_states)
            } else {
                Vec::new()
            };
            for mut cont_state in continue_states {
                if let Some(update) = update {
                    self.state = cont_state;
                    self.frames = frames.clone();
                    self.check_expression(update, UseMode::Value)?;
                    cont_state = self.state.clone();
                }
                back_edge_states.push(cont_state);
            }
            let next = if back_edge_states.is_empty() {
                entry.clone()
            } else {
                let joined_back = back_edge_states
                    .into_iter()
                    .reduce(|a, b| a.intersect(&b))
                    .unwrap();
                entry.clone().intersect(&joined_back)
            };
            self.frames = frames.clone();
            if next == head {
                let break_states = if let Some(ctx) = self.loop_stack.last_mut() {
                    std::mem::take(&mut ctx.break_states)
                } else {
                    Vec::new()
                };
                return Some(if !check.can_exit() {
                    if let Some(joined_breaks) =
                        break_states.into_iter().reduce(|a, b| a.intersect(&b))
                    {
                        FlowExit::Reachable(joined_breaks)
                    } else {
                        FlowExit::Unreachable
                    }
                } else {
                    let mut exit_state = condition_exit;
                    for break_state in break_states {
                        exit_state = exit_state.intersect(&break_state);
                    }
                    FlowExit::Reachable(exit_state)
                });
            }
            head = next;
        })();
        self.loop_stack.pop();
        result
    }

    fn check_loop_head(&mut self, check: &LoopHead<'_>) -> Option<()> {
        match check {
            LoopHead::Conditional(Some(condition)) => {
                self.check_expression(condition, UseMode::Value)?;
            }
            LoopHead::Iterator(resolved, site) => {
                if let Receiver::Place(reference) = &resolved.selected.receiver {
                    self.check_protected_write(&reference.path, *site);
                    if !self.path_is_available(&reference.path)? {
                        self.report_moved_at(&reference.path, *site);
                    }
                }
            }
            _ => {}
        }
        Some(())
    }

    fn bind_loop_item(&mut self, check: &LoopHead<'_>) -> Option<()> {
        match *check {
            LoopHead::LegacyForEach(binding) => {
                if self
                    .inputs
                    .kinds
                    .contains_move(self.inputs.declaration_type(binding)?)
                {
                    self.state.bindings.push((binding, Availability::Available));
                }
            }
            LoopHead::Iterator(resolved, _) => self.bind_pattern_moves(&resolved.pattern.bindings),
            LoopHead::Conditional(_) | LoopHead::InvalidForEach => {}
        }
        Some(())
    }

    fn check_infix_chain(&mut self, expression: &Expression) -> Option<()> {
        enum Frame<'a> {
            Operand(&'a Expression, UseMode),
            ConditionalRight(&'a Expression, UseMode),
            Join(FlowState),
            VerifyReadPlace(&'a Expression, bool),
        }
        let mut pending = vec![Frame::Operand(expression, UseMode::Value)];
        while let Some(frame) = pending.pop() {
            match frame {
                Frame::Operand(expression, mode) => {
                    if let Expression::Infix {
                        left,
                        right,
                        operator,
                        ..
                    } = expression
                    {
                        self.inputs.aggregate_type(expression)?;
                        let [left_mode, right_mode] = self.inputs.infix_operand_modes(
                            expression.span(),
                            operator,
                            left,
                            right,
                        );
                        // 文字列比較は左辺の所有領域を右辺評価後まで読むため、右辺での移動を許さない
                        if left_mode == UseMode::PlaceRead
                            && self.inputs.is_owned_string_source(left)
                        {
                            let before = self.place_is_available(left)?;
                            pending.push(Frame::VerifyReadPlace(left, before));
                        }
                        let right = if matches!(operator.as_str(), "&&" | "||") {
                            Frame::ConditionalRight(right, right_mode)
                        } else {
                            Frame::Operand(right, right_mode)
                        };
                        pending.push(right);
                        pending.push(Frame::Operand(left, left_mode));
                    } else {
                        self.check_expression(expression, mode)?;
                    }
                }
                Frame::ConditionalRight(right, mode) => {
                    pending.push(Frame::Join(self.state.clone()));
                    pending.push(Frame::Operand(right, mode));
                }
                Frame::Join(left) => self.state = self.state.clone().intersect(&left),
                Frame::VerifyReadPlace(place, before) => {
                    if before && !self.place_is_available(place)? {
                        self.report_moved(place)?;
                    }
                }
            }
        }
        Some(())
    }

    fn check_expression(&mut self, expression: &Expression, mode: UseMode) -> Option<()> {
        let ty = self.inputs.aggregate_type(expression)?;
        match expression {
            Expression::SliceAccess {
                array, start, end, ..
            } => {
                self.check_expression(array, UseMode::PlaceRead)?;
                let available_before_endpoints = self.place_is_available(array)?;
                self.check_expression(start, UseMode::Value)?;
                self.check_expression(end, UseMode::Value)?;
                if available_before_endpoints && !self.place_is_available(array)? {
                    self.report_moved(expression)?;
                }
            }
            Expression::Identifier(_) => self.check_identifier(expression, mode, ty.as_ref())?,
            Expression::MemberAccess { .. } | Expression::IndexAccess { .. } => {
                self.check_projection(expression, mode, ty.as_ref())?
            }
            Expression::Assign { left, value, .. } => self.check_assignment(left, value)?,
            Expression::CompoundAssign { left, right, .. } => {
                self.check_compound_assignment(expression.span(), left, right)?
            }
            Expression::Call { .. } | Expression::MethodCall { .. } => {
                self.check_call(expression)?;
            }
            Expression::StructLiteral { fields, .. } => {
                for (_, value) in fields {
                    self.check_expression(value, UseMode::Value)?;
                }
            }
            Expression::Constructor { arguments, .. } => {
                for argument in arguments {
                    self.check_expression(argument, UseMode::Value)?;
                }
            }
            Expression::ReferenceArgument { place, access, .. } => {
                if *access == ReferenceAccess::Mutable && self.has_protected_places() {
                    let path = self.inputs.references.place_path(place)?;
                    self.check_protected_write(&path, expression.span());
                }
                self.check_expression(place, UseMode::PlaceRead)?;
            }
            Expression::Prefix { .. } => {
                let mut mode = mode;
                for node in expression.prefix_chain() {
                    if let Expression::Prefix { right, .. } = node {
                        self.inputs.aggregate_type(node)?;
                        mode = self
                            .inputs
                            .operand_mode(right, self.inputs.is_bound_arithmetic(node.span()));
                    } else {
                        self.check_expression(node, mode)?;
                    }
                }
            }
            Expression::Cast { operand, .. } => self.check_expression(operand, UseMode::Value)?,
            Expression::Propagate { operand, .. } => self.check_propagate(operand)?,
            Expression::Infix { .. } => self.check_infix_chain(expression)?,
            Expression::ArrayLiteral { elements, .. }
            | Expression::TupleLiteral { elements, .. } => {
                for element in elements {
                    self.check_expression(element, UseMode::Value)?;
                }
            }
            Expression::Match {
                token,
                scrutinee,
                arms,
                close,
            } => {
                if let FlowExit::Reachable(state) = self.check_match_arms(
                    Span::new(token.span.start, close.end),
                    scrutinee,
                    arms,
                    |flow, body| {
                        flow.check_expression(body, UseMode::Value)?;
                        Some(FlowExit::Reachable(flow.state.clone()))
                    },
                )? {
                    self.state = state;
                }
            }
            Expression::ValueIf {
                condition,
                consequence,
                alternative,
                ..
            } => {
                self.check_expression(condition, UseMode::Value)?;
                let entry = self.state.clone();
                self.check_expression(consequence, UseMode::Value)?;
                let consequence_state = self.state.clone();
                self.state = entry;
                self.check_expression(alternative, UseMode::Value)?;
                self.state = self.state.clone().intersect(&consequence_state);
            }
            Expression::LetIn {
                name, value, body, ..
            } => self.check_let_in(name.token.span, value, body)?,
            Expression::If { .. } => return None,
            _ => {}
        }
        Some(())
    }

    /// フィールドや要素の読み出しを検査します。
    fn check_projection(
        &mut self,
        expression: &Expression,
        mode: UseMode,
        ty: Option<&ResolvedType>,
    ) -> Option<()> {
        let before = self.place_is_available(expression)?;
        self.check_place_inputs(expression)?;
        let available = before && self.place_is_available(expression)?;
        if !available {
            self.report_moved(expression)?;
        }
        if available
            && mode == UseMode::Value
            && ty.is_some_and(|ty| self.inputs.kinds.contains_move(ty))
        {
            let message = if matches!(expression, Expression::IndexAccess { .. }) {
                "cannot move an element out of an array"
            } else {
                "cannot move a field out of a struct"
            };
            self.report(message, expression.span());
        }
        Some(())
    }

    /// 後置 `?` の失敗側は関数から抜けるので、複製した状態で戻り経路の後始末を検査します。
    fn check_propagate(&mut self, operand: &Expression) -> Option<()> {
        self.check_expression(operand, UseMode::Value)?;
        let mut failure = self.clone();
        failure.diagnostics.clear();
        failure.observed_guards.clear();
        failure.unwind_return(false)?;
        self.invalid_iterator_headers
            .extend(failure.invalid_iterator_headers);
        for diagnostic in failure.diagnostics {
            self.report(&diagnostic.message, diagnostic.span);
        }
        Some(())
    }

    /// `let ... in` の束縛は本体の間だけ有効なので、抜けたら外側の束縛数へ戻します。
    fn check_let_in(&mut self, name: Span, value: &Expression, body: &Expression) -> Option<()> {
        self.check_expression(value, UseMode::Value)?;
        let outer = self.state.bindings.len();
        if self
            .inputs
            .kinds
            .contains_move(self.inputs.declaration_type(name)?)
        {
            self.state.bindings.push((name, Availability::Available));
        }
        let result = self.check_expression(body, UseMode::Value);
        self.state.bindings.truncate(outer);
        result
    }

    fn check_identifier(
        &mut self,
        expression: &Expression,
        mode: UseMode,
        ty: Option<&ResolvedType>,
    ) -> Option<()> {
        if !ty.is_some_and(|ty| self.inputs.kinds.contains_move(ty)) {
            return Some(());
        }
        let path = self.inputs.references.place_path(expression)?;
        if mode == UseMode::Value && self.check_protected_write(&path, expression.span()) {
            return Some(());
        }
        if matches!(
            self.inputs
                .references
                .parameter_passing_at(path.root_declaration),
            Some(ParameterPassing::Reference(_))
        ) {
            match mode {
                UseMode::Value => self.report(
                    "cannot move a value through a reference parameter",
                    expression.span(),
                ),
                UseMode::AssignmentPlace => self.report(
                    "cannot replace a move value through a reference parameter",
                    expression.span(),
                ),
                UseMode::PlaceRead => {}
            }
            return Some(());
        }
        let (_, availability) = self
            .state
            .bindings
            .iter_mut()
            .find(|(span, _)| *span == path.root_declaration)?;
        if mode == UseMode::AssignmentPlace {
            return Some(());
        }
        if *availability == Availability::Unavailable {
            self.report_moved(expression)?;
        } else if mode == UseMode::Value {
            let protector = self
                .frames
                .iter()
                .flat_map(|frame| &frame.deferred)
                .find(|deferred| {
                    deferred.captured_roots.contains(&path.root_declaration)
                        && (*deferred.condition == DeferCondition::Always
                            || self.return_move_exception != Some(expression.span()))
                })
                .map(|deferred| deferred.condition.keyword());
            if let Some(keyword) = protector {
                self.report(
                    &format!("cannot move a value protected by {keyword}"),
                    expression.span(),
                );
            } else {
                *availability = Availability::Unavailable;
            }
        }
        Some(())
    }

    fn check_place_inputs(&mut self, expression: &Expression) -> Option<()> {
        match expression {
            Expression::Identifier(_) => {}
            Expression::MemberAccess { object, .. } => self.check_place_inputs(object)?,
            Expression::IndexAccess { array, index, .. } => {
                self.check_place_inputs(array)?;
                self.check_expression(index, UseMode::Value)?;
            }
            _ => self.check_expression(expression, UseMode::Value)?,
        }
        Some(())
    }

    fn place_is_available(&self, expression: &Expression) -> Option<bool> {
        let Some(path) = self.inputs.references.place_path(expression) else {
            return Some(true);
        };
        self.path_is_available(&path)
    }

    fn path_is_available(&self, path: &ReferencePlacePath) -> Option<bool> {
        if !self
            .inputs
            .kinds
            .contains_move(self.inputs.declaration_type(path.root_declaration)?)
            || matches!(
                self.inputs
                    .references
                    .parameter_passing_at(path.root_declaration),
                Some(ParameterPassing::Reference(_))
            )
        {
            return Some(true);
        }
        self.state
            .bindings
            .iter()
            .find(|(span, _)| *span == path.root_declaration)
            .map(|(_, availability)| *availability == Availability::Available)
    }

    fn check_assignment(&mut self, left: &Expression, value: &Expression) -> Option<()> {
        let path = self.inputs.references.place_path(left)?;
        if self.check_protected_write(&path, left.span()) {
            self.check_place_inputs(left)?;
            return self.check_expression(value, UseMode::Value);
        }
        if path.projections.is_empty() {
            self.check_expression(left, UseMode::AssignmentPlace)?;
            self.check_expression(value, UseMode::Value)?;
            self.restore_local(path.root_declaration);
            return Some(());
        }
        let before = self.place_is_available(left)?;
        self.check_expression(left, UseMode::PlaceRead)?;
        self.check_expression(value, UseMode::Value)?;
        if before && !self.place_is_available(left)? {
            self.report_moved(left)?;
        } else if before
            && let Some(ty) = self.inputs.aggregate_type(left)?
            && self.inputs.kinds.contains_move(&ty)
        {
            let message = if matches!(left, Expression::IndexAccess { .. }) {
                "cannot replace a move array element"
            } else {
                "cannot replace a move field"
            };
            self.report(message, left.span());
        }
        Some(())
    }

    fn restore_local(&mut self, declaration: Span) {
        if let Some((_, availability)) = self
            .state
            .bindings
            .iter_mut()
            .find(|(span, _)| *span == declaration)
        {
            *availability = Availability::Available;
        }
    }

    fn check_compound_assignment(
        &mut self,
        site: Span,
        left: &Expression,
        right: &Expression,
    ) -> Option<()> {
        let path = self.inputs.references.place_path(left)?;
        let bounded = self.inputs.is_bound_arithmetic(site);
        let [left_mode, right_mode] = self.inputs.compound_operand_modes(left, right, bounded);
        if self.check_protected_write(&path, left.span()) {
            self.check_place_inputs(left)?;
            return self.check_expression(right, right_mode);
        }
        let before = self.place_is_available(left)?;
        self.check_expression(left, left_mode)?;
        self.check_expression(right, right_mode)?;
        if path.projections.is_empty() {
            if bounded && before {
                self.restore_local(path.root_declaration);
            }
        } else if before && !self.place_is_available(left)? {
            self.report_moved(left)?;
        }
        Some(())
    }
}

fn keep_guard_fallback(
    next: &mut Vec<(PatternRegion, FlowState)>,
    region: PatternRegion,
    before: FlowState,
    matched: PatternRegion,
    missed: Option<PatternRegion>,
    after: &FlowState,
) {
    if &before == after {
        next.push((region, before));
    } else {
        if let Some(missed) = missed {
            next.push((missed, before));
        }
        next.push((matched, after.clone()));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn borrow_completion_is_recorded() {
        with_typed(
            "fn f(s: str) { if let t = s[0..1] {} else {} }",
            |program, inputs| {
                let mut diagnostics = Vec::new();
                let checked = check(program, &inputs, &mut diagnostics);
                assert!(diagnostics.is_empty());
                assert_ne!(
                    checked,
                    MoveCheck::default(),
                    "completed borrow body needs a completion record"
                );
            },
        );
    }
    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;
    use crate::semantic::{analyze_bodies, collect_globals, resolve_globals};

    fn with_typed(source: &str, run: impl FnOnce(&Program, FlowInputs<'_>)) {
        let mut parser = Parser::new(Lexer::new(source.to_owned()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty());
        let mut diagnostics = Vec::new();
        let raw = collect_globals(&program, &mut diagnostics);
        let mut declarations = DeclarationTypes::default();
        let (globals, mut kinds) =
            resolve_globals(&program, &raw, &mut declarations, &mut diagnostics);
        kinds.refresh_validity(&program, &globals.structs, &globals.enums, &diagnostics);
        let mut references = ReferenceTable::default();
        for (raw_signature, signature) in raw.raw_signatures.iter().zip(&globals.signatures) {
            for ((pattern, _), parameter) in raw_signature.params.iter().zip(&signature.params) {
                if let Some(name) = pattern.binding_name() {
                    references
                        .parameters
                        .push((name.token.span, parameter.passing));
                }
            }
        }
        let bodies = analyze_bodies(
            &program,
            &globals,
            &kinds,
            &mut declarations,
            &mut references,
            &mut diagnostics,
        );
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        run(
            &program,
            FlowInputs {
                body_analyses: &bodies.body_analyses,
                iterator_headers: &bodies.iterator_headers,
                body_facts: None,
                kinds: &kinds,
                globals: &globals,
                declarations: &declarations,
                references: &references,
                calls: &bodies.call_functions,
                literals: &bodies.struct_literals,
                constructors: &bodies.constructors,
                matches: &bodies.matches,
                arithmetic: &bodies.arithmetic,
                used_types: &bodies.used_types,
                standard_results: &bodies.standard_results,
            },
        );
    }

    #[test]
    fn borrow_missing_inputs_fail_closed_and_recheck_can_complete() {
        let source = "fn f(s: str) { if let t = s[0..1] {} else {} }";
        with_typed(source, |program, inputs| {
            let missing = DeclarationTypes::default();
            let incomplete = FlowInputs {
                declarations: &missing,
                ..inputs
            };
            let mut diagnostics = Vec::new();
            let checked = check(program, &incomplete, &mut diagnostics);
            assert!(checked.completed_bodies.is_empty());
            super::super::check_completion(
                &program.functions[0].body,
                crate::types::BodyOwner::Concrete(FunctionId(0)),
                &checked,
                inputs.body_analyses,
                &mut diagnostics,
            );
            let start = source.find("if let").unwrap();
            assert_eq!(
                diagnostics,
                vec![Diagnostic::new(
                    "internal error: borrow text move analysis did not complete",
                    Span::new(start, start + 2)
                )]
            );
            let mut diagnostics = Vec::new();
            let checked = check(program, &inputs, &mut diagnostics);
            super::super::check_completion(
                &program.functions[0].body,
                crate::types::BodyOwner::Concrete(FunctionId(0)),
                &checked,
                inputs.body_analyses,
                &mut diagnostics,
            );
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
        });
    }

    #[test]
    fn slice_elements_have_the_types_of_fixed_array_reference_elements() {
        let source = "struct P { n: i32, cells: [i64; 2] }
            fn array(xs: &mut [P; 1]) { xs[0]; xs[0].n; xs[0].cells; xs[0].cells[1]; }
            fn slice(xs: &mut [P]) { xs[0]; xs[0].n; xs[0].cells; xs[0].cells[1]; }";
        with_typed(source, |program, inputs| {
            let types = |index: usize| -> Vec<_> {
                let statements = &program.functions[index].body.statements;
                let types = statements.iter().map(|statement| {
                    let Statement::Expression { expression, .. } = statement else {
                        panic!("expected an element read")
                    };
                    inputs.aggregate_type(expression).unwrap()
                });
                types.collect()
            };
            let [array, slice] = [types(0), types(1)];
            assert_eq!(array.len(), 4);
            assert!(array.iter().all(Option::is_some), "{array:?}");
            assert_eq!(slice, array);
        });
    }

    #[test]
    fn typed_shadowing_uses_declaration_identity_and_removes_inner_bindings() {
        let source = "#[move] struct Handle {} fn run(x: Handle) { if true { let mut x = Handle {}; x; x = Handle {}; x; } x; }";
        with_typed(source, |program, inputs| {
            let function = &program.functions[0];
            let outer = function.params[0].span();
            let Statement::Expression {
                expression: Expression::If { consequence, .. },
                ..
            } = &function.body.statements[0]
            else {
                panic!("typed if fixture")
            };
            let Statement::Let { name, .. } = &consequence.statements[0] else {
                panic!("inner declaration")
            };
            let inner = name.token.span;
            let Statement::Expression {
                expression: inner_use,
                ..
            } = &consequence.statements[1]
            else {
                panic!("inner use")
            };
            let Statement::Expression {
                expression: outer_use,
                ..
            } = &function.body.statements[1]
            else {
                panic!("outer use")
            };
            assert_ne!(outer, inner);
            assert_eq!(
                inputs
                    .references
                    .place_path(inner_use)
                    .unwrap()
                    .root_declaration,
                inner
            );
            assert_eq!(
                inputs
                    .references
                    .place_path(outer_use)
                    .unwrap()
                    .root_declaration,
                outer
            );
            let mut flow = MoveFlow::new(&inputs, None, false);
            flow.state.bindings.push((outer, Availability::Available));
            assert!(matches!(
                flow.check_block(consequence),
                Some(FlowExit::Reachable(_))
            ));
            assert!(flow.diagnostics.is_empty(), "{:?}", flow.diagnostics);
            assert_eq!(flow.state.bindings, [(outer, Availability::Available)]);
            flow.check_expression(outer_use, UseMode::Value).unwrap();
            assert_eq!(flow.state.bindings, [(outer, Availability::Unavailable)]);
            assert!(flow.diagnostics.is_empty());
        });
    }

    #[test]
    fn missing_tables_discard_only_the_incomplete_functions_ownership_results() {
        let source = "#[move] struct Handle {} fn make() -> Handle { return Handle {}; } fn incomplete(x: Handle) { x; x; make(); } fn complete(x: Handle) { x; x; }";
        with_typed(source, |program, inputs| {
            let missing_calls = CallFunctionTable::default();
            let inputs = FlowInputs {
                calls: &missing_calls,
                ..inputs
            };
            let mut diagnostics = Vec::new();
            check(program, &inputs, &mut diagnostics);
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            assert_eq!(diagnostics[0].message, "use of moved value");
            let start = source.rfind("x;").unwrap();
            assert_eq!(diagnostics[0].span, Span::new(start, start + 1));
        });

        let enum_source = "#[move] enum E { A } fn incomplete(x: E) { x; x; E::A(); } fn complete(x: E) { x; x; }";
        with_typed(enum_source, |program, inputs| {
            let missing_constructors = ConstructorTable::default();
            let inputs = FlowInputs {
                constructors: &missing_constructors,
                ..inputs
            };
            let mut diagnostics = Vec::new();
            check(program, &inputs, &mut diagnostics);
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            assert_eq!(diagnostics[0].message, "use of moved value");
            let start = enum_source.rfind("x;").unwrap();
            assert_eq!(diagnostics[0].span, Span::new(start, start + 1));
        });
    }

    #[test]
    fn incomplete_branch_and_loop_inputs_discard_only_their_functions_results() {
        for body in [
            "if b { x; x; make(); }",
            "while b { x; x; make(); }",
            "for (; b; make()) { x; x; }",
        ] {
            let source = format!(
                "#[move] struct Handle {{}} fn make() -> Handle {{ return Handle {{}}; }} fn incomplete(x: Handle, b: bool) {{ {body} }} fn complete(x: Handle) {{ x; x; }}"
            );
            with_typed(&source, |program, inputs| {
                let missing_calls = CallFunctionTable::default();
                let inputs = FlowInputs {
                    calls: &missing_calls,
                    ..inputs
                };
                let mut diagnostics = Vec::new();
                check(program, &inputs, &mut diagnostics);
                assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
                assert_eq!(diagnostics[0].message, "use of moved value");
                let start = source.rfind("x;").unwrap();
                assert_eq!(diagnostics[0].span, Span::new(start, start + 1));
            });
        }
    }

    #[test]
    fn incomplete_defer_inputs_discard_only_their_functions_results() {
        for body in [
            "defer { x; x; make(); }",
            "defer if b { x; x; make(); }",
            "if b { defer { x; x; make(); } }",
            "while b { defer { x; x; make(); } }",
        ] {
            let source = format!(
                "#[move] struct Handle {{}} fn make() -> Handle {{ return Handle {{}}; }} fn incomplete(x: Handle, b: bool) {{ {body} }} fn complete(x: Handle) {{ x; x; }}"
            );
            with_typed(&source, |program, inputs| {
                let missing_calls = CallFunctionTable::default();
                let inputs = FlowInputs {
                    calls: &missing_calls,
                    ..inputs
                };
                let mut diagnostics = Vec::new();
                check(program, &inputs, &mut diagnostics);
                assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
                assert_eq!(diagnostics[0].message, "use of moved value");
                let start = source.rfind("x;").unwrap();
                assert_eq!(diagnostics[0].span, Span::new(start, start + 1));
            });
        }
    }

    #[test]
    fn missing_call_records_in_unreachable_syntax_discard_the_whole_function() {
        for body in [
            "x; x; return 0; make();",
            "x; x; while true {} make(); return 0;",
            "x; x; defer { make(); } while true {} return 0;",
            "x; x; return 0; for (; false; make()) {}",
        ] {
            let source = format!(
                "#[move] struct Handle {{}} fn make() -> Handle {{ return Handle {{}}; }} fn incomplete(x: Handle) -> i32 {{ {body} }} fn complete(x: Handle) {{ x; x; }}"
            );
            with_typed(&source, |program, inputs| {
                let missing_calls = CallFunctionTable::default();
                let inputs = FlowInputs {
                    calls: &missing_calls,
                    ..inputs
                };
                let mut diagnostics = Vec::new();
                check(program, &inputs, &mut diagnostics);
                assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
                let start = source.rfind("x;").unwrap();
                assert_eq!(
                    diagnostics[0],
                    Diagnostic::new("use of moved value", Span::new(start, start + 1))
                );
            });
        }
    }

    #[test]
    fn missing_literal_records_after_return_discard_only_the_incomplete_function() {
        let source = "#[move] struct Handle { n: i32 } fn incomplete(x: Handle) -> i32 { x; x; return 0; Handle { n: 1 }; } fn complete(x: Handle) { x; x; }";
        with_typed(source, |program, inputs| {
            let missing_literals = StructLiteralTable::default();
            let inputs = FlowInputs {
                literals: &missing_literals,
                ..inputs
            };
            let mut diagnostics = Vec::new();
            check(program, &inputs, &mut diagnostics);
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            let start = source.rfind("x;").unwrap();
            assert_eq!(
                diagnostics[0],
                Diagnostic::new("use of moved value", Span::new(start, start + 1))
            );
        });
    }

    #[test]
    fn missing_declaration_records_after_return_discard_only_the_incomplete_function() {
        let source = "#[move] struct Handle {} fn incomplete(x: Handle) -> i32 { x; x; return 0; let y = 1; } fn complete(x: Handle) { x; x; }";
        with_typed(source, |program, inputs| {
            let mut declarations = inputs.declarations.clone();
            let start = source.find("y =").unwrap();
            declarations
                .entries
                .retain(|(span, _)| *span != Span::new(start, start + 1));
            let inputs = FlowInputs {
                declarations: &declarations,
                ..inputs
            };
            let mut diagnostics = Vec::new();
            check(program, &inputs, &mut diagnostics);
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            let start = source.rfind("x;").unwrap();
            assert_eq!(
                diagnostics[0],
                Diagnostic::new("use of moved value", Span::new(start, start + 1))
            );
        });
    }

    #[test]
    fn missing_reference_arguments_after_return_discard_only_the_incomplete_function() {
        let source = "#[move] struct Handle {} fn read(x: &Handle) {} fn incomplete(x: Handle) -> i32 { x; x; return 0; read(&x); } fn complete(x: Handle) { x; x; }";
        with_typed(source, |program, inputs| {
            let mut references = inputs.references.clone();
            references.arguments.clear();
            let inputs = FlowInputs {
                references: &references,
                ..inputs
            };
            let mut diagnostics = Vec::new();
            check(program, &inputs, &mut diagnostics);
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            let start = source.rfind("x;").unwrap();
            assert_eq!(
                diagnostics[0],
                Diagnostic::new("use of moved value", Span::new(start, start + 1))
            );
        });
    }

    #[test]
    fn missing_parameter_records_discard_only_the_incomplete_function() {
        let source = "#[move] struct Handle {} fn incomplete(x: Handle) { x; x; } fn complete(x: Handle) { x; x; }";
        with_typed(source, |program, inputs| {
            let mut references = inputs.references.clone();
            let start = source.find("incomplete(x").unwrap() + "incomplete(".len();
            references
                .parameters
                .retain(|(span, _)| *span != Span::new(start, start + 1));
            let inputs = FlowInputs {
                references: &references,
                ..inputs
            };
            let mut diagnostics = Vec::new();
            check(program, &inputs, &mut diagnostics);
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            let start = source.rfind("x;").unwrap();
            assert_eq!(
                diagnostics[0],
                Diagnostic::new("use of moved value", Span::new(start, start + 1))
            );
        });
    }

    #[test]
    fn missing_function_return_declarations_discard_only_the_incomplete_function() {
        let source = "#[move] struct Handle {} fn incomplete(x: Handle) { x; x; } fn complete(x: Handle) { x; x; }";
        with_typed(source, |program, inputs| {
            let mut declarations = inputs.declarations.clone();
            let start = source.find("incomplete").unwrap();
            declarations
                .entries
                .retain(|(span, _)| *span != Span::new(start, start + "incomplete".len()));
            let inputs = FlowInputs {
                declarations: &declarations,
                ..inputs
            };
            let mut diagnostics = Vec::new();
            check(program, &inputs, &mut diagnostics);
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            let start = source.rfind("x;").unwrap();
            assert_eq!(
                diagnostics[0],
                Diagnostic::new("use of moved value", Span::new(start, start + 1))
            );
        });
    }

    #[test]
    fn missing_identifier_bindings_after_return_preserve_independent_temporary_errors() {
        let source = "#[move] struct Handle { n: i32 } struct Pair { item: Handle } fn incomplete(x: Handle) -> i32 { Pair { item: Handle { n: 0 } }.item; return 0; x; } fn complete() { Pair { item: Handle { n: 1 } }.item; }";
        with_typed(source, |program, inputs| {
            let mut references = ReferenceTable::default();
            references.parameters = inputs.references.parameters.clone();
            let inputs = FlowInputs {
                references: &references,
                ..inputs
            };
            let mut diagnostics = Vec::new();
            check(program, &inputs, &mut diagnostics);
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            let needle = "Pair { item: Handle { n: 1 } }.item";
            let start = source.find(needle).unwrap();
            assert_eq!(
                diagnostics[0],
                Diagnostic::new(
                    "cannot move a field out of a struct",
                    Span::new(start, start + needle.len())
                )
            );
        });
    }

    #[test]
    fn discard_sites_cover_unreachable_syntax_and_exclude_incomplete_functions() {
        let source = "#[move] struct Handle { n: i32 } fn make() -> Handle { return Handle { n: 1 }; } fn incomplete(x: Handle) -> i32 { x; x; return 0; make(); } fn complete(x: Handle) -> i32 { x; return 0; x; for (; false; Handle { n: 2 }) {} }";
        with_typed(source, |program, inputs| {
            let missing_calls = CallFunctionTable::default();
            let inputs = FlowInputs {
                calls: &missing_calls,
                ..inputs
            };
            let mut diagnostics = Vec::new();
            let checked = check(program, &inputs, &mut diagnostics);
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
            assert_eq!(checked.discarded_values.len(), 3);
            let needle = "Handle { n: 2 }";
            let start = source.find(needle).unwrap();
            assert!(checked.discards_value(Span::new(start, start + needle.len())));
            let start = source.find("incomplete(x").unwrap();
            assert!(
                checked
                    .discarded_values
                    .iter()
                    .all(|site| site.start > start + source[start..].find("fn complete").unwrap())
            );
        });
    }

    #[test]
    fn self_assignment_sites_cover_unreachable_syntax_and_exclude_incomplete_functions() {
        let source = "#[move] struct Handle { n: i32 } fn make() -> Handle { return Handle { n: 1 }; } fn incomplete() { let mut x = Handle { n: 1 }; x = x; make(); } fn complete() -> i32 { let mut x = Handle { n: 2 }; x = x; return x.n; x = x; }";
        with_typed(source, |program, inputs| {
            let missing_calls = CallFunctionTable::default();
            let inputs = FlowInputs {
                calls: &missing_calls,
                ..inputs
            };
            let mut diagnostics = Vec::new();
            let checked = check(program, &inputs, &mut diagnostics);
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
            assert_eq!(checked.self_assignments.len(), 2);
            let complete = source.find("fn complete").unwrap();
            for (offset, _) in source[complete..].match_indices("x = x") {
                let start = complete + offset;
                assert!(checked.is_self_assignment(Span::new(start, start + 5)));
            }
        });
    }

    fn with_typed_match(source: &str, run: impl FnOnce(&Program, FlowInputs<'_>)) {
        let mut parser = Parser::new(Lexer::new(source.to_owned()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let mut diagnostics = Vec::new();
        let raw = collect_globals(&program, &mut diagnostics);
        let mut declarations = DeclarationTypes::default();
        let (globals, mut kinds) =
            resolve_globals(&program, &raw, &mut declarations, &mut diagnostics);
        kinds.refresh_validity(&program, &globals.structs, &globals.enums, &diagnostics);
        let mut references = ReferenceTable::default();
        for (raw_signature, signature) in raw.raw_signatures.iter().zip(&globals.signatures) {
            for ((pattern, _), parameter) in raw_signature.params.iter().zip(&signature.params) {
                if let Some(name) = pattern.binding_name() {
                    references
                        .parameters
                        .push((name.token.span, parameter.passing));
                }
            }
        }
        let bodies = analyze_bodies(
            &program,
            &globals,
            &kinds,
            &mut declarations,
            &mut references,
            &mut diagnostics,
        );
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        run(
            &program,
            FlowInputs {
                body_analyses: &bodies.body_analyses,
                iterator_headers: &bodies.iterator_headers,
                body_facts: None,
                kinds: &kinds,
                globals: &globals,
                declarations: &declarations,
                references: &references,
                calls: &bodies.call_functions,
                literals: &bodies.struct_literals,
                constructors: &bodies.constructors,
                matches: &bodies.matches,
                arithmetic: &bodies.arithmetic,
                used_types: &bodies.used_types,
                standard_results: &bodies.standard_results,
            },
        );
    }

    mod match_tests {
        use super::*;

        #[test]
        fn match_consumes_move_scrutinee_whole_across_bind_ignore_and_empty_arms() {
            for source in [
                "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn f(b: Boxed) -> i32 { let v = match (b) { Boxed::Some(h) => h.n, Boxed::Empty() => 0 }; match (b) { Boxed::Some(h) => h.n, Boxed::Empty() => 0 }; return v; }",
                "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn f(b: Boxed) -> i32 { match (b) { Boxed::Some(_) => {}, Boxed::Empty() => {} } match (b) { Boxed::Some(_) => {}, Boxed::Empty() => {} } return 0; }",
                "#[move] enum Flag { On, Off } fn f(flag: Flag) -> i32 { let n = match (flag) { Flag::On() => 1, Flag::Off() => 0 }; match (flag) { Flag::On() => 1, Flag::Off() => 0 }; return n; }",
            ] {
                with_typed_match(source, |program, inputs| {
                    let mut diagnostics = Vec::new();
                    check(program, &inputs, &mut diagnostics);
                    assert_eq!(diagnostics.len(), 1, "{source} => {diagnostics:?}");
                    assert_eq!(diagnostics[0].message, "use of moved value", "{source}");
                });
            }

            let copy_source = "enum Flag { On, Off } fn f(flag: Flag) -> i32 { let a = match (flag) { Flag::On() => 1, Flag::Off() => 0 }; let b = match (flag) { Flag::On() => 1, Flag::Off() => 0 }; return a + b; }";
            with_typed_match(copy_source, |program, inputs| {
                let mut diagnostics = Vec::new();
                check(program, &inputs, &mut diagnostics);
                assert!(diagnostics.is_empty(), "{diagnostics:?}");
            });

            let reinit_source = "#[move] enum Flag { On, Off } fn f() -> i32 { let mut flag = Flag::On(); let a = match (flag) { Flag::On() => 1, Flag::Off() => 0 }; flag = Flag::Off(); let b = match (flag) { Flag::On() => 1, Flag::Off() => 0 }; return a + b; }";
            with_typed_match(reinit_source, |program, inputs| {
                let mut diagnostics = Vec::new();
                check(program, &inputs, &mut diagnostics);
                assert!(diagnostics.is_empty(), "{diagnostics:?}");
            });
        }

        #[test]
        fn match_rejects_partial_move_from_field_defer_and_borrowed_scrutinee() {
            for (source, expected) in [
                (
                    "#[move] enum Flag { On, Off } struct Boxed { f: Flag } fn test(b: Boxed) -> i32 { return match (b.f) { Flag::On() => 1, Flag::Off() => 0 }; }",
                    "cannot move a field out of a struct",
                ),
                (
                    "#[move] enum Flag { On, Off } struct Boxed { f: Flag } fn test(b: &Boxed) -> i32 { return match (b.f) { Flag::On() => 1, Flag::Off() => 0 }; }",
                    "cannot move a field out of a struct",
                ),
                (
                    "#[move] enum Flag { On, Off } fn touch(f: &Flag) {} fn test(flag: Flag) -> i32 { defer touch(&flag); return match (flag) { Flag::On() => 1, Flag::Off() => 0 }; }",
                    "cannot move a value protected by defer",
                ),
            ] {
                with_typed_match(source, |program, inputs| {
                    let mut diagnostics = Vec::new();
                    check(program, &inputs, &mut diagnostics);
                    assert_eq!(diagnostics.len(), 1, "{source} => {diagnostics:?}");
                    assert_eq!(diagnostics[0].message, expected, "{source}");
                });
            }
        }

        #[test]
        fn pattern_move_binding_ownership_isolation_and_arm_joins() {
            let double_use_in_arm = "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn eat(h: Handle) -> i32 { return h.n; } fn f(b: Boxed) -> i32 { match (b) { Boxed::Some(h) => { eat(h); eat(h); }, Boxed::Empty() => {} } return 0; }";
            with_typed_match(double_use_in_arm, |program, inputs| {
                let mut diagnostics = Vec::new();
                check(program, &inputs, &mut diagnostics);
                assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
                assert_eq!(diagnostics[0].message, "use of moved value");
            });

            let sibling_expr_isolated = "#[move] struct Handle { n: i32 } enum Two { Left(Handle), Right(Handle) } fn eat(h: Handle) -> i32 { return h.n; } fn f(t: Two, outer: Handle) -> i32 { return match (t) { Two::Left(h) => eat(h), Two::Right(h) => eat(h) } + eat(outer); }";
            let sibling_stmt_isolated = "#[move] struct Handle { n: i32 } enum Two { Left(Handle), Right(Handle) } fn eat(h: Handle) -> i32 { return h.n; } fn f(t: Two, outer: Handle) -> i32 { match (t) { Two::Left(h) => { eat(h); }, Two::Right(h) => { eat(h); } } return eat(outer); }";
            for source in [sibling_expr_isolated, sibling_stmt_isolated] {
                with_typed_match(source, |program, inputs| {
                    let mut diagnostics = Vec::new();
                    check(program, &inputs, &mut diagnostics);
                    assert!(diagnostics.is_empty(), "{source} => {diagnostics:?}");
                });
            }

            let partial_outer_move = "enum Flag { On, Off } #[move] struct Handle { n: i32 } fn eat(h: Handle) -> i32 { return h.n; } fn f(flag: Flag, outer: Handle) -> i32 { let n = match (flag) { Flag::On() => eat(outer), Flag::Off() => 0 }; return n + eat(outer); }";
            with_typed_match(partial_outer_move, |program, inputs| {
                let mut diagnostics = Vec::new();
                check(program, &inputs, &mut diagnostics);
                assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
                assert_eq!(diagnostics[0].message, "use of moved value");
            });

            let diverging_arm_excluded = "enum Flag { On, Off } #[move] struct Handle { n: i32 } fn eat(h: Handle) -> i32 { return h.n; } fn f(flag: Flag, outer: Handle) -> i32 { match (flag) { Flag::On() => { return eat(outer); }, Flag::Off() => {} } return eat(outer); }";
            with_typed_match(diverging_arm_excluded, |program, inputs| {
                let mut diagnostics = Vec::new();
                check(program, &inputs, &mut diagnostics);
                assert!(diagnostics.is_empty(), "{diagnostics:?}");
            });

            let nested_bind_and_outer = "#[move] struct Handle { n: i32 } enum Two { A(Handle), B } fn eat(h: Handle) -> i32 { return h.n; } fn f(t: Two) -> i32 { return match (t) { Two::A(h) => eat(h), Two::B() => 0 }; }";
            with_typed_match(nested_bind_and_outer, |program, inputs| {
                let mut diagnostics = Vec::new();
                check(program, &inputs, &mut diagnostics);
                assert!(diagnostics.is_empty(), "{diagnostics:?}");
            });
        }

        #[test]
        fn match_in_loops_short_circuit_discard_and_call_arguments() {
            let loop_move = "#[move] enum Flag { On, Off } fn f(cond: bool, flag: Flag) -> i32 { while cond { match (flag) { Flag::On() => {}, Flag::Off() => {} } } return 0; }";
            with_typed_match(loop_move, |program, inputs| {
                let mut diagnostics = Vec::new();
                check(program, &inputs, &mut diagnostics);
                assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
                assert_eq!(diagnostics[0].message, "use of moved value");
            });

            let short_circuit_move = "#[move] enum Flag { On, Off } fn f(cond: bool, flag: Flag) -> bool { let ok = cond && match (flag) { Flag::On() => true, Flag::Off() => false }; return ok && match (flag) { Flag::On() => true, Flag::Off() => false }; }";
            with_typed_match(short_circuit_move, |program, inputs| {
                let mut diagnostics = Vec::new();
                check(program, &inputs, &mut diagnostics);
                assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
                assert_eq!(diagnostics[0].message, "use of moved value");
            });

            let discard_source = "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn f(b: Boxed) { match (b) { Boxed::Some(h) => h, Boxed::Empty() => Handle { n: 0 } }; }";
            with_typed_match(discard_source, |program, inputs| {
                let mut diagnostics = Vec::new();
                let checked = check(program, &inputs, &mut diagnostics);
                assert!(diagnostics.is_empty(), "{diagnostics:?}");
                let needle = "match (b) { Boxed::Some(h) => h, Boxed::Empty() => Handle { n: 0 } }";
                let start = discard_source.find(needle).unwrap();
                assert!(
                    checked.discards_value(Span::new(start, start + needle.len())),
                    "{checked:?}"
                );
            });

            let sibling_conflict = "enum Flag { On, Off } #[move] struct Handle { n: i32 } fn eat(h: Handle) -> i32 { return h.n; } fn pair(h: &Handle, n: i32) -> i32 { return h.n + n; } fn f(flag: Flag, outer: Handle) -> i32 { return pair(&outer, match (flag) { Flag::On() => eat(outer), Flag::Off() => 0 }); }";
            with_typed_match(sibling_conflict, |program, inputs| {
                let mut diagnostics = Vec::new();
                check(program, &inputs, &mut diagnostics);
                assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            });

            let shadowed_call_ok = "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn eat(h: Handle) -> i32 { return h.n; } fn pair(h: &Handle, n: i32) -> i32 { return h.n + n; } fn f(b: Boxed, outer: Handle) -> i32 { return pair(&outer, match (b) { Boxed::Some(outer) => eat(outer), Boxed::Empty() => 0 }); }";
            with_typed_match(shadowed_call_ok, |program, inputs| {
                let mut diagnostics = Vec::new();
                check(program, &inputs, &mut diagnostics);
                assert!(diagnostics.is_empty(), "{diagnostics:?}");
            });

            let missing_matches_source = "#[move] enum Flag { On, Off } fn incomplete(f: Flag) -> i32 { f; f; return match (f) { Flag::On() => 1, Flag::Off() => 0 }; } fn complete(f: Flag) { f; f; }";
            with_typed_match(missing_matches_source, |program, inputs| {
                let missing_matches = MatchTable::default();
                let inputs = FlowInputs {
                    matches: &missing_matches,
                    ..inputs
                };
                let mut diagnostics = Vec::new();
                check(program, &inputs, &mut diagnostics);
                assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
                assert_eq!(diagnostics[0].message, "use of moved value");
                let start = missing_matches_source.rfind("f;").unwrap();
                assert_eq!(diagnostics[0].span, Span::new(start, start + 1));
            });
        }

        fn check_match_program(source: &str) -> Vec<Diagnostic> {
            let mut parser = Parser::new(Lexer::new(source.to_owned()));
            let program = parser.parse_program();
            assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
            let mut diagnostics = Vec::new();
            let raw = collect_globals(&program, &mut diagnostics);
            let mut declarations = DeclarationTypes::default();
            let (globals, mut kinds) =
                resolve_globals(&program, &raw, &mut declarations, &mut diagnostics);
            kinds.refresh_validity(&program, &globals.structs, &globals.enums, &diagnostics);
            let mut references = ReferenceTable::default();
            for (raw_signature, signature) in raw.raw_signatures.iter().zip(&globals.signatures) {
                for ((pattern, _), parameter) in raw_signature.params.iter().zip(&signature.params)
                {
                    if let Some(name) = pattern.binding_name() {
                        references
                            .parameters
                            .push((name.token.span, parameter.passing));
                    }
                }
            }
            let bodies = analyze_bodies(
                &program,
                &globals,
                &kinds,
                &mut declarations,
                &mut references,
                &mut diagnostics,
            );
            references.check_full_expressions(&program, &mut diagnostics);
            let inputs = FlowInputs {
                body_analyses: &bodies.body_analyses,
                iterator_headers: &bodies.iterator_headers,
                body_facts: None,
                kinds: &kinds,
                globals: &globals,
                declarations: &declarations,
                references: &references,
                calls: &bodies.call_functions,
                literals: &bodies.struct_literals,
                constructors: &bodies.constructors,
                matches: &bodies.matches,
                arithmetic: &bodies.arithmetic,
                used_types: &bodies.used_types,
                standard_results: &bodies.standard_results,
            };
            check(&program, &inputs, &mut diagnostics);
            diagnostics
        }

        #[test]
        fn guarded_string_patterns_move_only_on_equal_byte_values() {
            for (pattern, expected) in [
                (r#""a\0b""#, &["use of moved value"][..]),
                (r#""a\0c""#, &[][..]),
                (r#""a""#, &[][..]),
            ] {
                let source = format!(
                    r#"#[move] struct Handle {{ n: i32 }}
                    fn take(h: Handle) -> bool {{ return false; }}
                    fn eat(h: Handle) {{}}
                    fn f(value: str, h: Handle) {{
                        match (value) {{
                            "a\0b" if take(h) => {{}},
                            {pattern} => {{ eat(h); }},
                            _ => {{}}
                        }}
                    }}"#
                );
                let diagnostics = check_match_program(&source);
                let messages: Vec<_> = diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.message.as_str())
                    .collect();
                assert_eq!(messages, expected, "{pattern}");
            }
        }

        #[test]
        fn array_pattern_guards_pass_move_state_only_for_overlapping_positions() {
            for (later, expected) in [
                ("[true, _]", &["use of moved value"][..]),
                ("[false, _]", &[][..]),
            ] {
                let source = format!(
                    "#[move] struct Handle {{ n: i32 }}
                    fn take(h: Handle) -> bool {{ return false; }}
                    fn eat(h: Handle) {{}}
                    fn f(value: [bool; 2], h: Handle) {{
                        match (value) {{
                            [true, _] if take(h) => {{}},
                            {later} => {{ eat(h); }},
                            _ => {{}}
                        }}
                    }}"
                );
                let diagnostics = check_match_program(&source);
                let messages: Vec<_> = diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.message.as_str())
                    .collect();
                assert_eq!(messages, expected, "{later}");
            }
        }

        #[test]
        fn struct_pattern_guards_keep_moves_on_overlapping_field_conditions() {
            for (later, expected) in [("true", &["use of moved value"][..]), ("false", &[][..])] {
                let source = format!(
                    "#[move] struct Handle {{ n: i32 }}
                    struct S {{ b: bool, n: i32 }}
                    fn take(h: Handle) -> bool {{ return false; }}
                    fn eat(h: Handle) {{}}
                    fn f(value: S, h: Handle) {{
                        match (value) {{
                            S {{ b: true, n: _ }} if take(h) => {{}},
                            S {{ n: _, b: {later} }} => {{ eat(h); }},
                            _ => {{}}
                        }}
                    }}"
                );
                let diagnostics = check_match_program(&source);
                let messages: Vec<_> = diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.message.as_str())
                    .collect();
                assert_eq!(messages, expected, "{later}");
            }
        }

        #[test]
        fn guarded_integer_ranges_pass_move_state_only_to_overlapping_patterns() {
            for (pattern, expected) in [
                ("10..=20", &[][..]),
                ("9..=20", &["use of moved value"][..]),
                ("9", &["use of moved value"][..]),
                ("10", &[][..]),
            ] {
                let source = format!(
                    "#[move] struct Handle {{ n: i32 }}
                    fn take(h: Handle) -> bool {{ return false; }}
                    fn eat(h: Handle) {{}}
                    fn f(value: u8, h: Handle) {{
                        match (value) {{
                            0..10 if take(h) => {{}},
                            {pattern} => {{ eat(h); }},
                            _ => {{}}
                        }}
                    }}"
                );
                let diagnostics = check_match_program(&source);
                let messages: Vec<_> = diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.message.as_str())
                    .collect();
                assert_eq!(messages, expected, "{pattern}");
            }
        }

        #[test]
        fn guarded_match_flow_keeps_match_and_miss_separate() {
            let prefix = "#[move] struct Handle { n: i32 }
                fn take(h: Handle) -> bool { return h.n > 0; }
                fn eat(h: Handle) {}";
            for (suffix, expected) in [
                ("false => { eat(h); }, true => {} }", &[][..]),
                (
                    "true => { eat(h); }, false => {} }",
                    &["use of moved value"][..],
                ),
                (
                    "true => {}, false => {} } eat(h);",
                    &["use of moved value"][..],
                ),
            ] {
                let source = format!(
                    "{prefix} fn f(b: bool, h: Handle) {{ match (b) {{ true if take(h) => {{}}, {suffix} }}"
                );
                let diagnostics = check_match_program(&source);
                let messages: Vec<_> = diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.message.as_str())
                    .collect();
                assert_eq!(messages, expected, "{source}");
            }
        }

        #[test]
        fn guarded_match_protects_only_the_observed_place() {
            let prefix = "enum Choice { A, B }
                struct Pair { left: Choice, right: Choice }
                fn replace(value: &mut Choice) -> bool { value = Choice::B(); return false; }";
            for (place, expected) in [
                (
                    "p.left",
                    &["`match` guard cannot change or consume the observed place"][..],
                ),
                ("p.right", &[][..]),
            ] {
                let source = format!(
                    "{prefix} fn f(p: &mut Pair) {{ match (&p.left) {{ Choice::A() if replace(&mut {place}) => {{ replace(&mut p.left); }}, _ => {{}} }} }}"
                );
                let diagnostics = check_match_program(&source);
                let messages: Vec<_> = diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.message.as_str())
                    .collect();
                assert_eq!(messages, expected, "{source}");
            }

            let source = "#[move] enum Choice { A, B }
                fn take(value: Choice) -> bool { return false; }
                fn f(value: Choice) {
                    match (&value) { _ if take(value) => {}, _ => {} }
                }";
            let diagnostics = check_match_program(source);
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            assert_eq!(
                diagnostics[0].message,
                "`match` guard cannot change or consume the observed place"
            );
        }

        #[test]
        fn guarded_match_walks_defer_captures_and_separates_reference_phases() {
            let deferred = "#[move] struct Handle { n: i32 }
                fn take(h: Handle) -> bool { return h.n > 0; }
                fn eat(h: Handle) {}
                fn f(b: bool, h: Handle) {
                    defer match (b) { true if take(h) => {}, _ => {} }
                    eat(h);
                }";
            let diagnostics = check_match_program(deferred);
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            assert_eq!(
                diagnostics[0].message,
                "cannot move a value protected by defer"
            );

            let prefix = "fn set(value: &mut i32) -> bool { value = 1; return true; }";
            for (guard, expected) in [
                ("set(&mut n)", &[][..]),
                (
                    "set(&mut n) && n == 1",
                    &["place overlaps a mutable reference call in the same full expression"][..],
                ),
            ] {
                let source = format!(
                    "{prefix} fn f(b: bool) -> i32 {{ let mut n = 0; return 1 + match (b) {{ _ if {guard} => n, _ => n }}; }}"
                );
                let diagnostics = check_match_program(&source);
                let messages: Vec<_> = diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.message.as_str())
                    .collect();
                assert_eq!(messages, expected, "{source}");
            }
        }

        #[test]
        fn compound_assignment_rejects_observed_match_guard_place() {
            let source = "fn run() { let mut x = 1; x += 1; }";
            with_typed(source, |program, inputs| {
                let function = &program.functions[0];
                let Statement::Expression {
                    expression: expression @ Expression::CompoundAssign { left, right, .. },
                    ..
                } = &function.body.statements[1]
                else {
                    panic!("expected compound assign");
                };
                let mut flow = MoveFlow::new(&inputs, None, false);
                let path = inputs.references.place_path(left).unwrap();
                flow.observed_guards.push(path);
                flow.check_compound_assignment(expression.span(), left, right);
                assert_eq!(flow.diagnostics.len(), 1);
                assert_eq!(
                    flow.diagnostics[0].message,
                    "`match` guard cannot change or consume the observed place"
                );
            });
        }

        #[test]
        fn observed_match_accepts_shared_place_and_direct_ref_params_without_consuming() {
            for source in [
                "#[move] enum Flag { On, Off } fn eat(f: Flag) -> i32 { return 1; } fn ok(f: Flag) -> i32 { let n = match (&f) { Flag::On() => 1, Flag::Off() => 0 }; return n + eat(f); }",
                "#[move] enum Flag { On, Off } fn ok_shared(f: &Flag) -> i32 { return match (f) { Flag::On() => 1, Flag::Off() => 0 }; }",
                "#[move] enum Flag { On, Off } fn ok_mut(f: &mut Flag) -> i32 { return match ((f)) { Flag::On() => 1, Flag::Off() => 0 }; }",
                "#[move] struct Handle { n: i32 } enum Packet { Code(i32), Handle(Handle), Empty } fn ok(p: &Packet, pm: &mut Packet) -> i32 { let a = match (p) { Packet::Code(c) => c, Packet::Handle(_) => 1, Packet::Empty() => 0 }; let b = match (&pm) { Packet::Code(c) => c, _ => 0 }; return a + b; }",
                "#[move] enum Flag { On, Off } struct Boxed { f: Flag } fn ok(b: &Boxed) -> i32 { return match (&b.f) { Flag::On() => 1, Flag::Off() => 0 }; }",
                "enum Opt { Some(i32), None } fn ok(items: [Opt; 2], i: i32) -> i32 { return match (&items[i]) { Opt::Some(n) => n, Opt::None() => 0 }; }",
                "#[move] enum Flag { On, Off } fn read(f: &Flag) -> i32 { return 1; } fn pair(a: i32, b: i32) -> i32 { return a + b; } fn ok(f: Flag) -> i32 { return pair(read(&f), match (&f) { Flag::On() => 1, Flag::Off() => 0 }); }",
            ] {
                let diagnostics = check_match_program(source);
                assert!(diagnostics.is_empty(), "{source} => {diagnostics:?}");
            }
        }

        #[test]
        fn observed_match_rejects_mut_ref_temporaries_move_bindings_and_moved_roots() {
            for (source, expected) in [
                (
                    "#[move] enum Flag { On, Off } fn bad(src: Flag) -> i32 { let mut f = src; return match (&mut f) { Flag::On() => 1, Flag::Off() => 0 }; }",
                    "mutable reference",
                ),
                (
                    "enum Flag { On, Off } fn make() -> Flag { return Flag::On(); } fn bad() -> i32 { return match (&make()) { Flag::On() => 1, Flag::Off() => 0 }; }",
                    "reference argument requires a place",
                ),
                (
                    "#[move] struct Handle { n: i32 } enum Packet { Code(i32), Handle(Handle) } fn bad(p: &Packet) -> i32 { return match (p) { Packet::Code(c) => c, Packet::Handle(h) => h.n }; }",
                    "cannot bind a move payload in an observed `match`",
                ),
                (
                    "#[move] struct Handle { n: i32 } enum Packet { Code(i32), Handle(Handle) } fn bad(p: Packet) -> i32 { return match (&p) { Packet::Code(c) => c, Packet::Handle(h) => h.n }; }",
                    "cannot bind a move payload in an observed `match`",
                ),
                (
                    "#[move] enum Flag { On, Off } fn eat(f: Flag) {} fn bad(f: Flag) -> i32 { eat(f); return match (&f) { Flag::On() => 1, Flag::Off() => 0 }; }",
                    "use of moved value",
                ),
                (
                    "#[move] enum Flag { On, Off } fn bad(f: &mut Flag) { match (f) { Flag::On() => { f = Flag::Off(); }, Flag::Off() => {} } }",
                    "cannot replace a move value through a reference parameter",
                ),
            ] {
                let diagnostics = check_match_program(source);
                assert_eq!(diagnostics.len(), 1, "{source} => {diagnostics:?}");
                assert!(
                    diagnostics[0].message.contains(expected),
                    "{source} => {:?} (expected {expected:?})",
                    diagnostics[0].message
                );
            }
        }

        #[test]
        fn observed_match_phases_accept_arm_update_and_reject_outer_call_overlaps() {
            for accepted in [
                "enum Opt { Some(i32), None } fn set(o: &mut Opt) -> i32 { return 1; } fn ok() -> i32 { let mut o = Opt::Some(5); return match (&o) { Opt::Some(n) => set(&mut o) + n, Opt::None() => 0 }; }",
                "enum Opt { Some(i32), None } fn ok(src: Opt) -> i32 { let mut o = src; match (&o) { Opt::Some(n) => { o = Opt::None(); return n; }, Opt::None() => {} } return 0; }",
                "enum Opt { Some(i32), None } fn set(o: &mut Opt) -> i32 { return 1; } fn read(o: &Opt) -> i32 { return 2; } fn pair(a: i32, b: i32) -> i32 { return a + b; } fn ok(src_a: Opt, src_o: Opt) -> i32 { let mut a = src_a; let mut o = src_o; return pair(1, match (&a) { Opt::Some(_) => set(&mut a) + read(&o), Opt::None() => set(&mut o) }); }",
                "enum Opt { Some(i32), None } fn bump(i: &mut i32) -> i32 { return 0; } fn ok() -> i32 { let mut arr: [Opt; 2] = [Opt::Some(1), Opt::None()]; let mut i = 0; return match (&arr[bump(&mut i)]) { Opt::Some(v) => v + bump(&mut i), Opt::None() => 0 }; }",
                "enum Opt { Some(i32), None } fn set(o: &mut Opt) -> i32 { return 1; } fn ok(src_a: Opt, src_b: Opt) -> i32 { let mut a = src_a; let mut b = src_b; return match (&a) { Opt::Some(x) => match (&b) { Opt::Some(y) => set(&mut b) + set(&mut a) + x + y, Opt::None() => 0 }, Opt::None() => 0 }; }",
                "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn eat(b: Boxed) -> i32 { return 1; } fn ok(b: Boxed) -> i32 { return match (&b) { Boxed::Some(_) => eat(b), Boxed::Empty() => 0 }; }",
                "enum Opt { Some(i32), None } fn set(o: &mut Opt) -> i32 { return 1; } fn ok(o: &mut Opt) -> i32 { return match (o) { Opt::Some(n) => set(&mut o) + n, Opt::None() => 0 }; }",
            ] {
                let diagnostics = check_match_program(accepted);
                assert!(diagnostics.is_empty(), "{accepted} => {diagnostics:?}");
            }

            for (rejected, expected) in [
                (
                    "enum Opt { Some(i32), None } enum Flag { On, Off } fn set(o: &mut Opt) -> i32 { return 1; } fn use_ref(o: &Opt, n: i32) -> i32 { return n; } fn bad(c: Flag, src: Opt) -> i32 { let mut o = src; return use_ref(&o, match (c) { Flag::On() => set(&mut o), Flag::Off() => 0 }); }",
                    "place overlaps a mutable reference call in the same full expression",
                ),
                (
                    "enum Opt { Some(i32), None } fn set(o: &mut Opt) -> i32 { return 1; } fn use_ref(o: &Opt, n: i32) -> i32 { return n; } fn bad(src: Opt) -> i32 { let mut o = src; return use_ref(&o, match (&o) { Opt::Some(_) => set(&mut o), Opt::None() => 0 }); }",
                    "place overlaps a mutable reference call in the same full expression",
                ),
                (
                    "enum Opt { Some(i32), None } fn set(o: &mut Opt) -> i32 { return 1; } fn bad(src: Opt) -> i32 { let mut o = src; return set(&mut o) + match (&o) { Opt::Some(n) => n, Opt::None() => 0 }; }",
                    "place overlaps a mutable reference call in the same full expression",
                ),
                (
                    "enum Opt { Some(i32), None } fn bump(i: &mut i32) -> i32 { return 0; } fn use_idx(i: &i32, n: i32) -> i32 { return n; } fn bad() -> i32 { let mut arr: [Opt; 2] = [Opt::Some(1), Opt::None()]; let mut i = 0; return use_idx(&i, match (&arr[bump(&mut i)]) { Opt::Some(v) => v, Opt::None() => 0 }); }",
                    "place overlaps a mutable reference call in the same full expression",
                ),
                (
                    "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn eat(b: Boxed) -> i32 { return 1; } fn use_ref(b: &Boxed, n: i32) -> i32 { return n; } fn bad(b: Boxed) -> i32 { return use_ref(&b, match (&b) { Boxed::Some(_) => eat(b), Boxed::Empty() => 0 }); }",
                    "reference argument overlaps a move in another argument of the same call",
                ),
                (
                    "enum Opt { Some(i32), None } fn set(o: &mut Opt) -> i32 { return 1; } fn bad(o: &mut Opt) -> i32 { return set(&mut o) + match (o) { Opt::Some(n) => n, Opt::None() => 0 }; }",
                    "place overlaps a mutable reference call in the same full expression",
                ),
            ] {
                let diagnostics = check_match_program(rejected);
                assert_eq!(diagnostics.len(), 1, "{rejected} => {diagnostics:?}");
                assert!(
                    diagnostics[0].message.contains(expected),
                    "{rejected} => {:?} (expected {expected:?})",
                    diagnostics[0].message
                );
            }
        }

        #[test]
        fn match_arm_defers_unwind_in_reverse_order_isolate_arms_and_check_return_order() {
            for accepted in [
                "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn read(h: &Handle) {} fn eat(h: Handle) {} fn ok(b: Boxed) { match (b) { Boxed::Some(h) => { defer eat(h); defer read(&h); }, Boxed::Empty() => {} } }",
                "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn read(h: &Handle) {} fn eat(h: Handle) {} fn ok(b: Boxed, outer: Handle) { match (b) { Boxed::Some(_) => { defer read(&outer); }, Boxed::Empty() => {} } eat(outer); }",
                "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn eat(h: Handle) {} fn ok(b: Boxed, outer: Handle) { match (b) { Boxed::Some(_) => { defer eat(outer); }, Boxed::Empty() => { eat(outer); } } }",
                "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn read(h: &Handle) {} fn eat(h: Handle) {} fn pass(h: Handle) -> Handle { return h; } fn ok(b: Boxed, outer: Handle) -> Handle { defer eat(outer); match (b) { Boxed::Some(h) => { defer read(&outer); return pass(h); }, Boxed::Empty() => { return Handle { n: 0 }; } } }",
                "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn read(h: &Handle) {} fn ok(b: Boxed, outer: Handle) -> Handle { match (b) { Boxed::Some(h) => { defer read(&outer); return h; }, Boxed::Empty() => { return Handle { n: 0 }; } } }",
                "#[move] struct Handle { n: i32 } enum Flag { On, Off } fn read(h: &Handle) {} fn ok(flag: Flag, outer: Handle) -> Handle { match (flag) { Flag::On() => { let local = Handle { n: 2 }; defer read(&local); return outer; }, Flag::Off() => { return outer; } } }",
            ] {
                let diagnostics = check_match_program(accepted);
                assert!(diagnostics.is_empty(), "{accepted} => {diagnostics:?}");
            }

            for (rejected, expected) in [
                (
                    "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn read(h: &Handle) {} fn eat(h: Handle) {} fn bad(b: Boxed) { match (b) { Boxed::Some(h) => { defer read(&h); defer eat(h); }, Boxed::Empty() => {} } }",
                    "cannot move a value protected by defer",
                ),
                (
                    "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn read(h: &Handle) {} fn eat(h: Handle) {} fn bad(b: Boxed) { match (b) { Boxed::Some(h) => { eat(h); defer read(&h); }, Boxed::Empty() => {} } }",
                    "use of moved value",
                ),
                (
                    "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn read(h: &Handle) {} fn bad(b: Boxed) -> Handle { match (b) { Boxed::Some(h) => { defer read(&h); return h; }, Boxed::Empty() => { return Handle { n: 0 }; } } }",
                    "cannot move a value protected by defer",
                ),
                (
                    "#[move] struct Handle { n: i32 } enum Flag { On, Off } fn read(h: &Handle) {} fn bad(flag: Flag, outer: Handle) -> Handle { match (flag) { Flag::On() => { defer read(&outer); return outer; }, Flag::Off() => { return outer; } } }",
                    "cannot move a value protected by defer",
                ),
                (
                    "#[move] struct Handle { n: i32 } enum Flag { On, Off } fn read(h: &Handle) {} fn bad(flag: Flag, outer: Handle) -> Handle { defer read(&outer); return match (flag) { Flag::On() => Handle { n: 1 }, Flag::Off() => outer }; }",
                    "cannot move a value protected by defer",
                ),
                (
                    "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn read(h: &Handle) {} fn eat(h: Handle) {} fn bad(b: Boxed, outer: Handle) { defer read(&outer); match (b) { Boxed::Some(_) => { defer eat(outer); }, Boxed::Empty() => {} } }",
                    "cannot move a value protected by defer",
                ),
                (
                    "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn read(h: &Handle) {} fn eat(h: Handle) {} fn bad(b: Boxed, outer: Handle) { match (b) { Boxed::Some(_) => { defer eat(outer); }, Boxed::Empty() => {} } eat(outer); }",
                    "use of moved value",
                ),
            ] {
                let diagnostics = check_match_program(rejected);
                assert_eq!(diagnostics.len(), 1, "{rejected} => {diagnostics:?}");
                assert!(
                    diagnostics[0].message.contains(expected),
                    "{rejected} => {:?} (expected {expected:?})",
                    diagnostics[0].message
                );
            }
        }

        #[test]
        fn defer_match_protects_all_arms_ignores_arm_locals_and_propagates_unwind_state() {
            for accepted in [
                "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn read(h: &Handle) {} fn eat(h: Handle) {} fn ok(src: Boxed) { let mut flag = false; let mut b = src; defer { match (b) { Boxed::Some(h) => { if flag { eat(h); } else { eat(h); } }, Boxed::Empty() => {} } } flag = true; b = Boxed::Empty(); }",
                "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn eat_box(b: Boxed) {} fn eat(h: Handle) {} fn ok(src: Boxed) { let mut b = src; defer eat_box(b); defer { match (&b) { Boxed::Some(_) => {}, Boxed::Empty() => {} } } b = Boxed::Empty(); }",
                "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn eat(h: Handle) {} fn ok(b: Boxed) { let h = Handle { n: 1 }; let local = Handle { n: 2 }; defer match (b) { Boxed::Some(h) => { let local = Handle { n: 3 }; eat(local); eat(h); }, Boxed::Empty() => {} } eat(h); eat(local); }",
                "#[move] struct Handle { n: i32 } enum Flag { On, Off } fn read(h: &Handle) {} fn pass(h: Handle) -> Handle { return h; } fn eat(h: Handle) {} fn ok(flag: Flag, h: Handle) { defer { let k = match (&flag) { Flag::On() => Handle { n: 1 }, Flag::Off() => Handle { n: 2 } }; eat(k); } eat(h); }",
            ] {
                let diagnostics = check_match_program(accepted);
                assert!(diagnostics.is_empty(), "{accepted} => {diagnostics:?}");
            }

            for (rejected, expected) in [
                (
                    "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn eat(h: Handle) {} fn eat_box(b: Boxed) {} fn bad(b: Boxed) { eat_box(b); defer { match (&b) { Boxed::Some(_) => {}, Boxed::Empty() => {} } } }",
                    "use of moved value",
                ),
                (
                    "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn eat(h: Handle) {} fn bad(h: Handle) { let b = Boxed::Empty(); defer { match (b) { Boxed::Some(x) => { eat(x); eat(h); }, Boxed::Empty() => {} } } eat(h); }",
                    "cannot move a value protected by defer",
                ),
                (
                    "#[move] struct Handle { n: i32 } enum Flag { On, Off } fn eat(h: Handle) {} fn pass(h: Handle) -> Handle { return h; } fn bad(h: Handle) { let flag = Flag::Off(); defer { let k = match (flag) { Flag::On() => pass(h), Flag::Off() => Handle { n: 0 } }; eat(k); } eat(h); }",
                    "cannot move a value protected by defer",
                ),
                (
                    "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn eat(h: Handle) {} fn bad(b: Boxed) { defer match (&b) { Boxed::Some(_) => {}, Boxed::Empty() => {} } defer match (b) { Boxed::Some(h) => { eat(h); }, Boxed::Empty() => {} } }",
                    "cannot move a value protected by defer",
                ),
                (
                    "#[move] struct Handle { n: i32 } enum Flag { On, Off } fn eat(h: Handle) {} fn bad(cond: bool, flag: Flag, outer: Handle) { if cond { defer { match (flag) { Flag::On() => { eat(outer); }, Flag::Off() => {} } } } eat(outer); }",
                    "use of moved value",
                ),
                (
                    "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn read(h: &Handle) {} fn eat(h: Handle) {} fn bad(b: Boxed, h: Handle) { defer read(&h); match (b) { Boxed::Some(h) => { eat(h); }, Boxed::Empty() => {} } }",
                    "`h` is used by an earlier `defer` in this block and cannot be declared again",
                ),
                (
                    "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn read(h: &Handle) {} fn bad(b: Boxed, h: Handle) -> i32 { defer read(&h); return match (b) { Boxed::Some(h) => 1, Boxed::Empty() => 0 }; }",
                    "`h` is used by an earlier `defer` in this block and cannot be declared again",
                ),
            ] {
                let diagnostics = check_match_program(rejected);
                assert_eq!(diagnostics.len(), 1, "{rejected} => {diagnostics:?}");
                assert!(
                    diagnostics[0].message.contains(expected),
                    "{rejected} => {:?} (expected {expected:?})",
                    diagnostics[0].message
                );
            }
        }

        #[test]
        fn defer_match_preserves_nested_return_defer_loop_scope_and_non_returning_exit() {
            for accepted in [
                "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn make_box() -> Boxed { return Boxed::Some(Handle { n: 1 }); } fn eat(h: Handle) {} fn ok(cond: bool) { while cond { let b = make_box(); defer { match (b) { Boxed::Some(h) => { eat(h); }, Boxed::Empty() => {} } } } }",
                "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn make_box() -> Boxed { return Boxed::Some(Handle { n: 1 }); } fn eat(h: Handle) {} fn ok(cond: bool) { while cond { match (make_box()) { Boxed::Some(h) => { defer eat(h); }, Boxed::Empty() => {} } } }",
                "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn eat(h: Handle) {} fn ok(b: Boxed) { defer { match (b) { Boxed::Some(h) => { eat(h); eat(h); }, Boxed::Empty() => {} } } while true {} }",
                "#[move] struct Handle { n: i32 } enum Boxed { Some(Handle), Empty } fn eat(h: Handle) {} fn ok(b: Boxed) { match (b) { Boxed::Some(h) => { defer { eat(h); eat(h); } while true {} }, Boxed::Empty() => {} } }",
            ] {
                let diagnostics = check_match_program(accepted);
                assert!(diagnostics.is_empty(), "{accepted} => {diagnostics:?}");
            }

            for (rejected, expected) in [
                (
                    "enum Flag { On, Off } fn bad(flag: Flag) -> i32 { defer { match (flag) { Flag::On() => { return 1; }, Flag::Off() => {} } } return 0; }",
                    "`return` is not allowed inside `defer`",
                ),
                (
                    "enum Flag { On, Off } fn bad(flag: Flag) { defer match (flag) { Flag::On() => { defer {}; }, Flag::Off() => {} } }",
                    "`defer` is not allowed inside `defer`",
                ),
                (
                    "#[move] struct Handle { n: i32 } enum Flag { On, Off } fn eat(h: Handle) {} fn bad(cond: bool, flag: Flag, outer: Handle) { while cond { match (flag) { Flag::On() => { defer eat(outer); }, Flag::Off() => {} } } }",
                    "use of moved value",
                ),
                (
                    "#[move] struct Handle { n: i32 } fn read(h: &Handle) {} fn eat(h: Handle) {} fn hangs() -> i32 { while true {} return 0; } fn bad(h: Handle) { defer read(&h); hangs(); eat(h); }",
                    "cannot move a value protected by defer",
                ),
            ] {
                let diagnostics = check_match_program(rejected);
                assert_eq!(diagnostics.len(), 1, "{rejected} => {diagnostics:?}");
                assert!(
                    diagnostics[0].message.contains(expected),
                    "{rejected} => {:?} (expected {expected:?})",
                    diagnostics[0].message
                );
            }
        }
    }

    #[test]
    fn while_true_double_consume_rejected_as_use_of_moved_value() {
        let source = "#[move] struct Handle {} fn eat(h: Handle) {} fn run(h: Handle) { while true { defer eat(h); break; } eat(h); }";
        with_typed(source, |program, inputs| {
            let mut diagnostics = Vec::new();
            check(program, &inputs, &mut diagnostics);
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            assert_eq!(diagnostics[0].message, "use of moved value");
            let second_eat = source.rfind("eat(h);").unwrap();
            let h_pos = second_eat + 4;
            assert_eq!(diagnostics[0].span, Span::new(h_pos, h_pos + 1));
        });
    }

    #[test]
    fn move_in_body_then_continue_then_use_next_iteration_rejected() {
        let source = "#[move] struct Handle {} fn eat(h: Handle) {} fn run(h: Handle, b: bool) { while b { eat(h); continue; } }";
        with_typed(source, |program, inputs| {
            let mut diagnostics = Vec::new();
            check(program, &inputs, &mut diagnostics);
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            assert_eq!(diagnostics[0].message, "use of moved value");
            let eat_h = source.find("eat(h);").unwrap();
            let h_pos = eat_h + 4;
            assert_eq!(diagnostics[0].span, Span::new(h_pos, h_pos + 1));
        });
    }

    #[test]
    fn move_before_break_then_use_after_loop_rejected() {
        let source = "#[move] struct Handle {} fn eat(h: Handle) {} fn run(h: Handle, b: bool) { while b { eat(h); break; } eat(h); }";
        with_typed(source, |program, inputs| {
            let mut diagnostics = Vec::new();
            check(program, &inputs, &mut diagnostics);
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            assert_eq!(diagnostics[0].message, "use of moved value");
            let second_eat = source.rfind("eat(h);").unwrap();
            let h_pos = second_eat + 4;
            assert_eq!(diagnostics[0].span, Span::new(h_pos, h_pos + 1));
        });
    }

    #[test]
    fn move_in_one_branch_with_break_in_other_handled_soundly() {
        let source = "#[move] struct Handle {} fn eat(h: Handle) {} fn run(h: Handle, b: bool, c: bool) { while b { if c { eat(h); break; } } eat(h); }";
        with_typed(source, |program, inputs| {
            let mut diagnostics = Vec::new();
            check(program, &inputs, &mut diagnostics);
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            assert_eq!(diagnostics[0].message, "use of moved value");
        });

        let source2 = "#[move] struct Handle {} fn eat(h: Handle) {} fn run(h: Handle, b: bool, c: bool) { while b { if c { break; } else { eat(h); } } }";
        with_typed(source2, |program, inputs| {
            let mut diagnostics = Vec::new();
            check(program, &inputs, &mut diagnostics);
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            assert_eq!(diagnostics[0].message, "use of moved value");
        });
    }

    #[test]
    fn break_inside_match_arm_in_loop() {
        let source = "#[move] struct Handle {} fn eat(h: Handle) {} enum Status { Done, Other } fn run(h: Handle, s: Status) { while true { match (s) { Status::Done() => { eat(h); break; }, Status::Other() => {} } } eat(h); }";
        with_typed(source, |program, inputs| {
            let mut diagnostics = Vec::new();
            check(program, &inputs, &mut diagnostics);
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            assert_eq!(diagnostics[0].message, "use of moved value");
        });
    }

    #[test]
    fn defer_protection_when_deferred_value_moved_before_break() {
        let source = "#[move] struct Handle {} fn eat(h: Handle) {} fn run(h: Handle) { while true { defer eat(h); eat(h); break; } }";
        with_typed(source, |program, inputs| {
            let mut diagnostics = Vec::new();
            check(program, &inputs, &mut diagnostics);
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            assert_eq!(
                diagnostics[0].message,
                "cannot move a value protected by defer"
            );
        });
    }

    #[test]
    fn unreachable_match_arm_break_does_not_pollute_loop_context() {
        let source = "#[move] struct Handle {} fn eat(h: Handle) {} fn run(h: Handle, b: bool) { while true { match (b) { true => { break; }, false => { break; }, _ if false => { eat(h); break; } } } eat(h); }";
        with_typed(source, |program, inputs| {
            let mut diagnostics = Vec::new();
            check(program, &inputs, &mut diagnostics);
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
        });
    }
}
