use std::collections::HashMap;

use crate::diagnostic::{SemanticDiagnostic as Diagnostic, Span};
use crate::types::SaturatingOp;

use super::budget::{Budget, report_limit};
use super::ir::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConstantValue {
    Uncomputed,
    Ready(TypedScalar),
    Invalid(Span),
}

#[derive(Debug)]
pub(crate) enum EvalFailure {
    Arithmetic { span: Span, message: &'static str },
    Limit { span: Span, kind: &'static str },
    InvalidDependency(Span),
}

impl EvalFailure {
    fn span(&self) -> Span {
        match *self {
            Self::Arithmetic { span, .. }
            | Self::Limit { span, .. }
            | Self::InvalidDependency(span) => span,
        }
    }

    pub(crate) fn report(&self, root: Span, diagnostics: &mut Vec<Diagnostic>) {
        match *self {
            Self::Arithmetic { span, message } => diagnostics.push(Diagnostic::new(message, span)),
            Self::Limit { span, kind } => report_limit(diagnostics, kind, span, root),
            Self::InvalidDependency(_) => {}
        }
    }
}

pub(crate) struct ConstEvaluator<'a> {
    bodies: &'a [TypedConstBody],
    owners: HashMap<ConstRoot, usize>,
    invalid: HashMap<ConstRoot, Span>,
    pub(crate) values: Vec<ConstantValue>,
}

enum Action {
    Visit(NodeId),
    Unary(UnaryOp, ConstType, Span),
    BinaryLeft(BinaryOp, NodeId, ConstType, Span),
    BinaryRight(BinaryOp, TypedScalar, ConstType, Span),
    Branch(NodeId, NodeId, Span),
    Bind(SlotId, NodeId, Span),
    Arguments(NodeId, usize, Vec<TypedScalar>),
}

struct Frame<'a> {
    body: &'a TypedConstBody,
    locals: HashMap<usize, TypedScalar>,
    actions: Vec<Action>,
    operands: Vec<TypedScalar>,
}

impl<'a> Frame<'a> {
    fn new(body: &'a TypedConstBody, arguments: Vec<TypedScalar>) -> Self {
        Self {
            body,
            locals: arguments.into_iter().enumerate().collect(),
            actions: vec![Action::Visit(body.root)],
            operands: Vec::new(),
        }
    }

    fn pop(&mut self) -> TypedScalar {
        self.operands
            .pop()
            .expect("checked expression produces a scalar")
    }
}

impl<'a> ConstEvaluator<'a> {
    pub(crate) fn new(
        bodies: &'a [TypedConstBody],
        invalid: HashMap<ConstRoot, Span>,
        constants: usize,
    ) -> Self {
        let owners = bodies
            .iter()
            .enumerate()
            .map(|(i, b)| (b.owner, i))
            .collect();
        let values = (0..constants)
            .map(|id| {
                invalid
                    .get(&ConstRoot::Constant(super::index::ConstId(id)))
                    .map_or(ConstantValue::Uncomputed, |&cause| {
                        ConstantValue::Invalid(cause)
                    })
            })
            .collect();
        Self {
            bodies,
            owners,
            invalid,
            values,
        }
    }

    pub(crate) fn evaluate(
        &mut self,
        root: ConstRoot,
        budget: &mut Budget,
    ) -> Result<TypedScalar, EvalFailure> {
        if let Some(&cause) = self.invalid.get(&root) {
            return Err(EvalFailure::InvalidDependency(cause));
        }
        let body = &self.bodies[*self.owners.get(&root).expect("checked root")];
        self.evaluate_body(body, budget)
    }

    pub(crate) fn evaluate_array_length(
        &mut self,
        body: &TypedConstBody,
        budget: &mut Budget,
    ) -> Result<TypedScalar, EvalFailure> {
        debug_assert!(matches!(
            body.owner,
            ConstRoot::ArrayLength(_) | ConstRoot::Capacity(_)
        ));
        self.evaluate_body(body, budget)
    }

    fn evaluate_body(
        &mut self,
        body: &TypedConstBody,
        budget: &mut Budget,
    ) -> Result<TypedScalar, EvalFailure> {
        if let Some(&cause) = self.invalid.get(&body.owner) {
            return Err(EvalFailure::InvalidDependency(cause));
        }
        if let ConstRoot::Constant(id) = body.owner {
            match self.values[id.0] {
                ConstantValue::Ready(value) => return Ok(value),
                ConstantValue::Invalid(cause) => return Err(EvalFailure::InvalidDependency(cause)),
                ConstantValue::Uncomputed => {}
            }
        }
        let mut root_steps = 0;
        let mut frames = Vec::new();
        let result = self.run(body, budget, &mut root_steps, &mut frames);
        if let Err(error) = &result {
            self.poison(body.owner, error.span());
            for frame in &frames {
                self.poison(frame.body.owner, error.span());
            }
        }
        result
    }

    fn poison(&mut self, root: ConstRoot, cause: Span) {
        if let ConstRoot::Constant(id) = root {
            self.values[id.0] = ConstantValue::Invalid(cause);
        }
    }

    fn lookup(&self, owner: ConstRoot, span: Span) -> Result<&'a TypedConstBody, EvalFailure> {
        if let Some(&cause) = self.invalid.get(&owner) {
            return Err(EvalFailure::InvalidDependency(cause));
        }
        let Some(&i) = self.owners.get(&owner) else {
            return Err(EvalFailure::InvalidDependency(span));
        };
        Ok(&self.bodies[i])
    }

    fn run<'b>(
        &mut self,
        root: &'b TypedConstBody,
        budget: &mut Budget,
        root_steps: &mut usize,
        frames: &mut Vec<Frame<'b>>,
    ) -> Result<TypedScalar, EvalFailure>
    where
        'a: 'b,
    {
        enter(
            frames,
            root,
            Vec::new(),
            budget,
            root_steps,
            root.nodes[root.root.0].span,
        )?;
        loop {
            let frame = frames.last_mut().expect("active evaluation frame");
            let Some(action) = frame.actions.pop() else {
                let value = frame.pop();
                if let ConstRoot::Constant(id) = frame.body.owner {
                    self.values[id.0] = ConstantValue::Ready(value);
                }
                frames.pop();
                if let Some(parent) = frames.last_mut() {
                    parent.operands.push(value);
                    continue;
                }
                return Ok(value);
            };
            let span = action_span(&action, frame.body);
            if !budget.step(root_steps) {
                return Err(EvalFailure::Limit { span, kind: "step" });
            }
            match action {
                Action::Visit(id) => match &frame.body.nodes[id.0].op {
                    ConstOp::Literal(value) => frame.operands.push(*value),
                    ConstOp::Local(slot) => frame.operands.push(frame.locals[&slot.0]),
                    ConstOp::Constant(id) => match self.values[id.0] {
                        ConstantValue::Ready(value) => frame.operands.push(value),
                        ConstantValue::Invalid(cause) => {
                            return Err(EvalFailure::InvalidDependency(cause));
                        }
                        ConstantValue::Uncomputed => {
                            let body = self.lookup(ConstRoot::Constant(*id), span)?;
                            enter(frames, body, Vec::new(), budget, root_steps, span)?;
                        }
                    },
                    ConstOp::Unary { op, operand } => {
                        frame
                            .actions
                            .push(Action::Unary(*op, frame.body.nodes[id.0].ty, span));
                        frame.actions.push(Action::Visit(*operand));
                    }
                    ConstOp::Binary { op, left, right } => {
                        frame.actions.push(Action::BinaryLeft(
                            *op,
                            *right,
                            frame.body.nodes[id.0].ty,
                            span,
                        ));
                        frame.actions.push(Action::Visit(*left));
                    }
                    ConstOp::If {
                        condition,
                        consequence,
                        alternative,
                    } => {
                        frame
                            .actions
                            .push(Action::Branch(*consequence, *alternative, span));
                        frame.actions.push(Action::Visit(*condition));
                    }
                    ConstOp::Let { slot, value, body } => {
                        frame.actions.push(Action::Bind(*slot, *body, span));
                        frame.actions.push(Action::Visit(*value));
                    }
                    ConstOp::Call { .. } => {
                        frame.actions.push(Action::Arguments(id, 0, Vec::new()))
                    }
                },
                Action::Unary(op, ty, span) => {
                    let value = unary(op, frame.pop(), ty, span)?;
                    frame.operands.push(value);
                }
                Action::BinaryLeft(op, right, ty, span) => {
                    let left = frame.pop();
                    if matches!(
                        (op, left),
                        (BinaryOp::And, TypedScalar::Bool(false))
                            | (BinaryOp::Or, TypedScalar::Bool(true))
                    ) {
                        frame.operands.push(left);
                    } else {
                        frame.actions.push(Action::BinaryRight(op, left, ty, span));
                        frame.actions.push(Action::Visit(right));
                    }
                }
                Action::BinaryRight(op, left, ty, span) => {
                    let value = binary(op, left, frame.pop(), ty, span)?;
                    frame.operands.push(value);
                }
                Action::Branch(yes, no, _) => {
                    let TypedScalar::Bool(condition) = frame.pop() else {
                        unreachable!()
                    };
                    frame
                        .actions
                        .push(Action::Visit(if condition { yes } else { no }));
                }
                Action::Bind(slot, body, _) => {
                    let value = frame.pop();
                    frame.locals.insert(slot.0, value);
                    frame.actions.push(Action::Visit(body));
                }
                Action::Arguments(id, next, mut values) => {
                    let ConstOp::Call {
                        function,
                        arguments,
                    } = &frame.body.nodes[id.0].op
                    else {
                        unreachable!()
                    };
                    if next != 0 {
                        values.push(frame.pop());
                    }
                    if let Some(&argument) = arguments.get(next) {
                        frame.actions.push(Action::Arguments(id, next + 1, values));
                        frame.actions.push(Action::Visit(argument));
                    } else {
                        let body = self.lookup(ConstRoot::Function(*function), span)?;
                        enter(frames, body, values, budget, root_steps, span)?;
                    }
                }
            }
        }
    }
}

fn enter<'a>(
    frames: &mut Vec<Frame<'a>>,
    body: &'a TypedConstBody,
    arguments: Vec<TypedScalar>,
    budget: &mut Budget,
    root_steps: &mut usize,
    span: Span,
) -> Result<(), EvalFailure> {
    if frames.len() == budget.limits.frames {
        return Err(EvalFailure::Limit {
            span,
            kind: "frame",
        });
    }
    if !budget.step(root_steps) {
        return Err(EvalFailure::Limit { span, kind: "step" });
    }
    // 局所slotは訪問した束縛だけ確保し、大きな本体の反復callでslot数ぶんの確保を繰り返さない
    frames.push(Frame::new(body, arguments));
    Ok(())
}

fn action_span(action: &Action, body: &TypedConstBody) -> Span {
    match *action {
        Action::Visit(id) | Action::Arguments(id, ..) => body.nodes[id.0].span,
        Action::Unary(_, _, span)
        | Action::BinaryLeft(_, _, _, span)
        | Action::BinaryRight(_, _, _, span) => span,
        Action::Branch(_, _, span) | Action::Bind(_, _, span) => span,
    }
}

fn shift_count_out_of_range(span: Span) -> EvalFailure {
    EvalFailure::Arithmetic {
        span,
        message: "constant evaluation shift count out of range",
    }
}

/// 整数幅 W の下位 W ビットだけを残すマスクを返します（64 ビット時のオーバーフローを回避）。
fn bit_mask(bits: u32) -> u64 {
    if bits == u64::BITS {
        u64::MAX
    } else {
        (1u64 << bits) - 1
    }
}

/// 確定済み整数値を対象幅の 2 の補数ビット列へ変換します。
fn to_bits(value: i128, bits: u32) -> u64 {
    (value as u64) & bit_mask(bits)
}

/// 対象幅のビット列を符号付きまたは符号なし `i128` 値へ戻します。
fn from_bits(raw: u64, ty: ConstIntegerType) -> i128 {
    let bits = ty.width.bits();
    let masked = raw & bit_mask(bits);
    let sign_bit = 1u64 << (bits - 1);
    if ty.signed && (masked & sign_bit) != 0 {
        i128::from(masked) - (1i128 << bits)
    } else {
        i128::from(masked)
    }
}

/// ビット単位二項演算を対象型の幅で 2 の補数として評価します。
fn eval_bitwise(op: BinaryOp, left: i128, right: i128, ty: ConstIntegerType) -> i128 {
    let bits = ty.width.bits();
    let lhs = to_bits(left, bits);
    let rhs = to_bits(right, bits);
    let raw = match op {
        BinaryOp::BitwiseAnd => lhs & rhs,
        BinaryOp::BitwiseOr => lhs | rhs,
        BinaryOp::BitwiseXor => lhs ^ rhs,
        _ => unreachable!("eval_bitwise receives bitwise binary ops only"),
    };
    from_bits(raw, ty)
}

/// シフト量の範囲検査を行い、左折り返し・右（符号付き算術/符号なし論理）シフトを評価します。
fn eval_shift(
    op: BinaryOp,
    left: i128,
    right: i128,
    ty: ConstIntegerType,
    span: Span,
) -> Result<i128, EvalFailure> {
    let bits = ty.width.bits();
    if right < 0 || right >= i128::from(bits) {
        return Err(shift_count_out_of_range(span));
    }
    let shift = right as u32;
    match op {
        BinaryOp::ShiftLeft => Ok(from_bits(to_bits(left, bits) << shift, ty)),
        BinaryOp::ShiftRight => {
            if ty.signed {
                // `left` は W ビット符号付き範囲内であり上位ビットは符号拡張済みのため算術シフトと一致する。
                Ok(left >> shift)
            } else {
                Ok(i128::from(to_bits(left, bits) >> shift))
            }
        }
        _ => unreachable!("eval_shift receives shift binary ops only"),
    }
}

fn overflow(span: Span) -> EvalFailure {
    EvalFailure::Arithmetic {
        span,
        message: "constant evaluation overflow",
    }
}

fn integer(value: Option<i128>, ty: ConstType, span: Span) -> Result<TypedScalar, EvalFailure> {
    let ConstType::Integer(ty) = ty else {
        unreachable!()
    };
    value
        .and_then(|value| TypedScalar::integer(ty, value))
        .ok_or_else(|| overflow(span))
}

fn unary(
    op: UnaryOp,
    operand: TypedScalar,
    ty: ConstType,
    span: Span,
) -> Result<TypedScalar, EvalFailure> {
    match (op, operand) {
        (UnaryOp::Negate, TypedScalar::Integer { value, .. }) => {
            integer(value.checked_neg(), ty, span)
        }
        (UnaryOp::Not, TypedScalar::Bool(value)) => Ok(TypedScalar::Bool(!value)),
        (
            UnaryOp::BitwiseNot,
            TypedScalar::Integer {
                value,
                ty: operand_ty,
            },
        ) => integer(
            Some(from_bits(
                !to_bits(value, operand_ty.width.bits()),
                operand_ty,
            )),
            ty,
            span,
        ),
        _ => unreachable!("typed unary operation"),
    }
}

fn binary(
    op: BinaryOp,
    left: TypedScalar,
    right: TypedScalar,
    ty: ConstType,
    span: Span,
) -> Result<TypedScalar, EvalFailure> {
    use BinaryOp::*;
    let (left, right, operand_type) = match (left, right) {
        (TypedScalar::Integer { value: left, ty }, TypedScalar::Integer { value: right, .. }) => {
            (left, right, Some(ty))
        }
        (TypedScalar::Bool(left), TypedScalar::Bool(right)) => {
            (i128::from(left), i128::from(right), None)
        }
        _ => unreachable!("typed binary operands"),
    };
    let comparison = match op {
        Equal => Some(left == right),
        NotEqual => Some(left != right),
        Less => Some(left < right),
        LessEqual => Some(left <= right),
        Greater => Some(left > right),
        GreaterEqual => Some(left >= right),
        And => Some(left != 0 && right != 0),
        Or => Some(left != 0 || right != 0),
        _ => None,
    };
    if let Some(value) = comparison {
        return Ok(TypedScalar::Bool(value));
    }
    if matches!(op, Divide | Remainder) {
        if right == 0 {
            return Err(EvalFailure::Arithmetic {
                span,
                message: "constant evaluation division by zero",
            });
        }
        let operand_type = operand_type.expect("integer arithmetic");
        if operand_type.signed && left == -(1i128 << (operand_type.width.bits() - 1)) && right == -1
        {
            return Err(overflow(span));
        }
    }
    let value = match op {
        Add => left.checked_add(right),
        Subtract => left.checked_sub(right),
        Multiply => left.checked_mul(right),
        Divide => left.checked_div(right),
        Remainder => left.checked_rem(right),
        BitwiseAnd | BitwiseOr | BitwiseXor => {
            let operand_type = operand_type.expect("bitwise operands are integers");
            Some(eval_bitwise(op, left, right, operand_type))
        }
        ShiftLeft | ShiftRight => {
            let operand_type = operand_type.expect("shift operands are integers");
            Some(eval_shift(op, left, right, operand_type, span)?)
        }
        Saturating(op) => {
            let operand_type = operand_type.expect("saturating operands are integers");
            let bits = operand_type.width.bits();
            let min = if operand_type.signed {
                -(1i128 << (bits - 1))
            } else {
                0
            };
            let max = (1i128 << (bits - u32::from(operand_type.signed))) - 1;
            // u64同士の最大の和と最小の差もi128に収まる
            let value = match op {
                SaturatingOp::Add => left + right,
                SaturatingOp::Sub => left - right,
            };
            Some(value.clamp(min, max))
        }
        _ => unreachable!(),
    };
    integer(value, ty, span)
}
