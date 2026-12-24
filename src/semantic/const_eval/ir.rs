#![cfg_attr(not(test), expect(dead_code, reason = "評価段階へ渡す型付き定数IR"))]

use crate::diagnostic::Span;
use crate::types::{FunctionId, IntWidth, ResolvedType, SaturatingOp};

use super::index::ConstId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ConstRoot {
    Constant(ConstId),
    Function(FunctionId),
    ArrayLength(Span),
    /// `alloc.fixed` の引数。
    Capacity(Span),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ConstIntegerType {
    pub(crate) width: IntWidth,
    pub(crate) signed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConstType {
    Integer(ConstIntegerType),
    Bool,
}

impl ConstType {
    pub(super) fn checked(ty: &ResolvedType) -> Self {
        match *ty {
            ResolvedType::Int { width, signed } => {
                Self::Integer(ConstIntegerType { width, signed })
            }
            ResolvedType::Bool => Self::Bool,
            _ => unreachable!("only checked scalar expressions enter constant IR"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TypedScalar {
    Integer { ty: ConstIntegerType, value: i128 },
    Bool(bool),
}

impl TypedScalar {
    pub(crate) fn integer(ty: ConstIntegerType, value: i128) -> Option<Self> {
        super::super::typing::integer_fits(value, ty.width, ty.signed)
            .then_some(Self::Integer { ty, value })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NodeId(pub(crate) usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SlotId(pub(crate) usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnaryOp {
    Negate,
    Not,
    BitwiseNot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    BitwiseAnd,
    BitwiseOr,
    BitwiseXor,
    ShiftLeft,
    ShiftRight,
    Saturating(SaturatingOp),
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    And,
    Or,
}

impl BinaryOp {
    pub(super) fn checked(operator: &str) -> Self {
        match operator {
            "+" => Self::Add,
            "-" => Self::Subtract,
            "*" => Self::Multiply,
            "/" => Self::Divide,
            "%" => Self::Remainder,
            "&" => Self::BitwiseAnd,
            "|" => Self::BitwiseOr,
            "^" => Self::BitwiseXor,
            "<<" => Self::ShiftLeft,
            ">>" => Self::ShiftRight,
            "==" => Self::Equal,
            "!=" => Self::NotEqual,
            "<" => Self::Less,
            "<=" => Self::LessEqual,
            ">" => Self::Greater,
            ">=" => Self::GreaterEqual,
            "&&" => Self::And,
            "||" => Self::Or,
            _ => unreachable!("constant operators are checked before typing"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ConstOp {
    Literal(TypedScalar),
    Constant(ConstId),
    Local(SlotId),
    Unary {
        op: UnaryOp,
        operand: NodeId,
    },
    Binary {
        op: BinaryOp,
        left: NodeId,
        right: NodeId,
    },
    Call {
        function: FunctionId,
        arguments: Vec<NodeId>,
    },
    If {
        condition: NodeId,
        consequence: NodeId,
        alternative: NodeId,
    },
    Let {
        slot: SlotId,
        value: NodeId,
        body: NodeId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TypedConstNode {
    pub(crate) span: Span,
    pub(crate) ty: ConstType,
    pub(crate) op: ConstOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TypedConstBody {
    pub(crate) owner: ConstRoot,
    pub(crate) nodes: Vec<TypedConstNode>,
    pub(crate) root: NodeId,
    pub(crate) slots: usize,
}
