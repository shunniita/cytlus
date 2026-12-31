//! 式に型を与える規則です。
//!
//! 名前解析と同じ走査の中で動きます。走査を分けると、スコープの状態遷移とカスケード
//! 抑止の判断を 2 箇所で守ることになり、規則がずれます。
//!
mod call_inference;
use crate::types::StringComparison;
pub(super) use call_inference::yields_omitted;
use std::collections::{HashMap, HashSet};

use super::evaluation::{
    AccessCandidate, AggregateCandidate, AssignmentCandidate, CallOperand, EvaluationCandidates,
    TypedOperand, ValueCandidate,
};
use super::generic_types::{GenericCall, GenericCallTarget, TypeArgumentState};
use super::traits;
use crate::ast::{Expression, Identifier, ModuleId, Mutability};
use crate::checked_operations::{CheckedOperation, CheckedOperations};
use crate::diagnostic::{SemanticDiagnostic as Diagnostic, Span};
use crate::io_format::spec::{Conversion, FormatKind, FormatPlan, Piece};
use crate::numeric::{FloatSuffix, IntegerSuffix, split_float_suffix};
use crate::semantic::{
    BindingKind, BindingOrigin, DeclarationTypes, FunctionSignature, GlobalLookup,
    NamedTypeResolver, ResolvedGlobals, ScopeStack, TypePosition, c_int_position_diagnostic,
    primitive_type, resolve_type,
};
use crate::token::{Token, TokenType};
use crate::types::{
    ArithmeticPlan, ArrayAssignPlan, ArrayLengthSyntax, ArrayLiteralValuePlan, BitwiseOp,
    BitwisePlan, BoundArithmetic, BoundsLength, BoundsSite, BufferAccess, CIntSign, CallOperandKey,
    CallResultPlan, CastPlan, CheckedOp, FloatEmission, FloatOp, FloatPlan, FloatWidth, FunctionId,
    IntWidth, IntegerEmission, NamedTypeId, ParameterPassing, ParameterType, PlaceAnchor,
    ReferenceAccess, ReferenceArgument, ReferenceArgumentKind, RepeatPlan, ResolvedType,
    SaturatingOp, SaturatingPlan, StringIndexPlan, StructId, StructSchema, TypeSyntax, WrappingOp,
    WrappingPlan,
};

/// 整数定数式を評価します。
///
/// 対象は整数リテラル、その周りの括弧、単項の `-` だけです。二項演算を含む式は
/// 値が定数に定まる場合でも評価しません。範囲を広げると、最適化によって偶然定数と
/// 判明する式まで診断対象になり、受理されるソースがコンパイラの版によって変わります。
///
/// 括弧は構文解析が構文木へ残さないため、ここでは現れません。
///
/// 値域は `i128` です。`u64::MAX` の符号反転まで損失なく表せます。
pub(crate) fn eval_integer_const(expr: &Expression) -> Option<i128> {
    match expr {
        Expression::IntegerLiteral { magnitude, .. } => Some(i128::from(magnitude.value())),
        Expression::Prefix {
            operator, right, ..
        } if operator == "-" => eval_integer_const(right).map(|value| -value),
        _ => None,
    }
}

/// 整数接尾辞が指す Cytlus の型を返します。
///
/// `isize` / `usize` は綴りとしては読み切りますが Cytlus の型ではないため `None` です。
/// 字句の段で 2 トークンへ割ってしまうと「接尾辞が型名でない」という診断そのものを
/// 出せなくなるので、型に写せないことをここで表します。
pub(crate) fn type_of_integer_suffix(suffix: IntegerSuffix) -> Option<ResolvedType> {
    let int = |width, signed| Some(ResolvedType::Int { width, signed });
    match suffix {
        IntegerSuffix::I8 => int(IntWidth::W8, true),
        IntegerSuffix::I16 => int(IntWidth::W16, true),
        IntegerSuffix::I32 => int(IntWidth::W32, true),
        IntegerSuffix::I64 => int(IntWidth::W64, true),
        IntegerSuffix::U8 => int(IntWidth::W8, false),
        IntegerSuffix::U16 => int(IntWidth::W16, false),
        IntegerSuffix::U32 => int(IntWidth::W32, false),
        IntegerSuffix::U64 => int(IntWidth::W64, false),
        IntegerSuffix::Isize | IntegerSuffix::Usize => None,
    }
}

/// 浮動小数接尾辞が指す型を返します。
pub(crate) fn type_of_float_suffix(suffix: FloatSuffix) -> ResolvedType {
    match suffix {
        FloatSuffix::F32 => ResolvedType::Float(FloatWidth::F32),
        FloatSuffix::F64 => ResolvedType::Float(FloatWidth::F64),
    }
}

/// 値が指定した幅と符号の整数型で表せるかを返します。
///
/// 判定は符号を含めた整数定数式の値で行います。`-128i8` はリテラル単体の `128` では
/// 収まりませんが、書かれた値は `i8` の最小値そのものです。
pub(crate) fn integer_fits(value: i128, width: IntWidth, signed: bool) -> bool {
    let bits = width.bits();
    if signed {
        let max = (1i128 << (bits - 1)) - 1;
        let min = -(1i128 << (bits - 1));
        (min..=max).contains(&value)
    } else {
        let max = (1i128 << bits) - 1;
        (0..=max).contains(&value)
    }
}

/// 式が置かれた位置から与えられる型です。
///
/// requirements の共通規則が定める「期待型を供給する位置」と「供給しない位置」を、
/// 呼び出し側が取り違えないよう型で分けています。
#[derive(Debug, Clone, Copy)]
pub(crate) enum Expectation<'a> {
    /// 期待型がある位置。
    Value(&'a ResolvedType),
    /// 値は要るが期待型は供給されない位置。接尾辞のないリテラルは既定型へ落ちます。
    AnyValue,
    /// 期待型があるはずなのに求められなかった位置。原因の誤りが別に診断されるか、型を具体化する
    /// 途中の検査で、後からやり直します。値は `AnyValue` と同じに検査しますが、ここに型を書いても
    /// 直らないので、型を求める診断は重ねません。
    Failed,
    /// 型の決まらない構築子の実引数。独立した誤りだけを調べるので、リテラルを既定型へ落とさず、
    /// 型を求める診断も出しません。
    Undetermined,
    /// 式文の位置。代入を許し、結果を捨てます。
    Statement,
}

/// 確定待ちの整数リテラル 1 個です。
///
/// 値を運ぶのは、確定した型に収まるかを確定の時点で判定するためです。位置だけでは
/// `300 + 2u8` の `300` が `u8` に収まらないことを後から確かめられません。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PendingInt {
    /// 表の鍵。生成が引くのはリテラルのトークンそのものです。
    pub(crate) token: Span,
    /// 診断の位置。符号を含めた整数定数式の全体で、`-300` では `token` と食い違います。
    pub(crate) span: Span,
    /// 符号を含めた整数定数式の値。
    pub(crate) value: i128,
}

/// 保留中の整数演算1件です。checkedとbitwiseの両方を表し、確定時に`finalize()`で
/// どちらの計画列へ記録するかを振り分けます。
///
/// shift だけが定数量とその位置を運びます。通常の算術演算に shift 量を誤って
/// 結び付けられないよう、演算種別ごとに表現を分けます。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PendingIntOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Shl {
        count: Option<(i128, Span)>,
    },
    Shr {
        count: Option<(i128, Span)>,
    },
    /// bitwise演算。checkedとは別系統の計画列（`record_bitwise`）へ確定するため、
    /// `finalize()` の戻り値で両者を振り分けます。
    Bitwise(BitwiseOp),
    /// 組み込みの二項折り返し呼び出し。計画は確定時に`finalize`だけが記録します。
    Wrapping(WrappingOp),
    Saturating(SaturatingOp),
    /// 組み込みの `wrapping_neg`。符号なしへ確定したときだけ拒否するので、診断の位置として
    /// 実引数のspanを運びます。
    WrappingNeg {
        operand: Span,
    },
}

/// 確定した `PendingIntOp` の行き先。
///
/// checked計画・bitwise計画・折り返し計画は記録先の列が異なるため、一箇所の全域写像で
/// 振り分けを閉じ、呼び出し側の網羅性チェックに委ねます。
enum FinalizedIntOp {
    Checked(CheckedOp),
    Bitwise(BitwiseOp),
    Wrapping(WrappingOp),
    Saturating(SaturatingOp),
}

impl PendingIntOp {
    fn finalize(self) -> FinalizedIntOp {
        match self {
            PendingIntOp::Add => FinalizedIntOp::Checked(CheckedOp::Add),
            PendingIntOp::Sub => FinalizedIntOp::Checked(CheckedOp::Sub),
            PendingIntOp::Mul => FinalizedIntOp::Checked(CheckedOp::Mul),
            PendingIntOp::Div => FinalizedIntOp::Checked(CheckedOp::Div),
            PendingIntOp::Rem => FinalizedIntOp::Checked(CheckedOp::Rem),
            PendingIntOp::Shl { .. } => FinalizedIntOp::Checked(CheckedOp::Shl),
            PendingIntOp::Shr { .. } => FinalizedIntOp::Checked(CheckedOp::Shr),
            PendingIntOp::Bitwise(op) => FinalizedIntOp::Bitwise(op),
            PendingIntOp::Wrapping(op) => FinalizedIntOp::Wrapping(op),
            PendingIntOp::Saturating(op) => FinalizedIntOp::Saturating(op),
            PendingIntOp::WrappingNeg { .. } => FinalizedIntOp::Wrapping(WrappingOp::Neg),
        }
    }

    fn shift_count(self) -> Option<(i128, Span)> {
        match self {
            PendingIntOp::Shl { count } | PendingIntOp::Shr { count } => count,
            _ => None,
        }
    }
}

/// 確定待ちの浮動小数リテラル 1 個です。
///
/// 字面を運ぶのは、最大有限値との比較が丸め前の数学的な値で行われるためです。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PendingFloat {
    /// 表の鍵。生成が引くのはリテラルのトークンそのものです。
    pub(crate) token: Span,
    /// 診断の位置。単項マイナスを含めた式の全体です。
    pub(crate) span: Span,
    /// 書かれた字面。境界判定の権威です。
    pub(crate) literal: String,
}

/// 式の型付け結果です。
///
/// 接尾辞のない数値リテラルは、その場では型が決まりません。確定を遅らせて 1 箇所へ
/// 集めるために、確定待ちのリテラルを運びます。左右を独立に解決してから合流させる
/// ので、走査順によって結果が変わりません。
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TypeResult {
    Known(ResolvedType),
    /// 接尾辞のない整数リテラルだけから成る式。
    PendingInt {
        literals: Vec<PendingInt>,
        /// 保留のまま `type_infix` を抜けた検査付き演算の位置。リテラルと同じ型で確定した
        /// ときだけ `ArithmeticTable` へ記録されるので、リテラルとは別に運びます。
        operations: Vec<(Span, PendingIntOp)>,
    },
    /// 接尾辞のない浮動小数リテラルだけから成る式。
    PendingFloat {
        literals: Vec<PendingFloat>,
        operations: Vec<(Span, FloatOp)>,
    },
    /// 診断済み。親は派生した型不一致を足しません。
    Poisoned,
}

/// 確定したリテラル 1 個の記録です。
#[derive(Debug, Clone, PartialEq)]
struct LiteralEntry {
    token: Span,
    /// 確定した型。生成が見るのは出力形だけですが、期待型が各リテラルまで届いたことを
    /// テストが位置ごとに確かめられるように残します。
    #[cfg_attr(not(test), allow(dead_code))]
    ty: ResolvedType,
    /// 整数リテラルの出力形です。
    emission: Option<IntegerEmission>,
    float_emission: Option<FloatEmission>,
}

/// 呼び出し位置ごとに解決された関数を記録する表です。
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct CallFunctionTable {
    pub(super) direct_targets: std::collections::HashMap<Span, FunctionId>,
    pub(super) deferred_trait_calls: HashMap<Span, (super::traits::TraitId, FunctionSignature)>,
    pub(super) methods: HashMap<Span, MethodResolution>,
    pub(super) generic_targets: HashMap<Span, super::generic_types::GenericCallTarget>,
    pub(super) generic_calls: std::collections::HashMap<Span, super::generic_types::GenericCall>,
    pub(super) indirect: std::collections::HashMap<Span, FunctionSignature>,
    entries: Vec<(Span, FunctionId)>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct MethodResolution {
    pub(super) selection: MethodSelection,
    pub(super) arguments_valid: bool,
}

impl MethodResolution {
    pub(super) fn target(
        &self,
        instance: Option<&super::generic_types::InstanceKey>,
        name: &str,
        globals: Option<&ResolvedGlobals>,
    ) -> Option<FunctionId> {
        if !self.arguments_valid {
            return None;
        }
        match self.selection {
            MethodSelection::Direct(target) => Some(target),
            MethodSelection::BoundTrait {
                trait_id,
                declaration,
                index,
                ..
            } => {
                let key = instance.filter(|key| key.declaration == declaration)?;
                let ty = key.arguments.get(index)?;
                let globals = globals?;
                let target = *globals.traits.lookup(trait_id, ty)?.functions.get(name)?;
                let expected = globals.traits.signature(trait_id, name)?.substitute(ty);
                (globals.signatures[target.0] == expected).then_some(target)
            }
            MethodSelection::Failed => None,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct InstanceTyping<'a> {
    pub(super) key: &'a super::generic_types::InstanceKey,
    pub(super) resolutions: &'a HashMap<Span, &'a MethodResolution>,
    pub(super) declaration_bodies: &'a super::bodies::BodyTable,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum MethodSelection {
    Direct(FunctionId),
    BoundTrait {
        trait_id: super::traits::TraitId,
        declaration: FunctionId,
        index: usize,
        signature: FunctionSignature,
    },
    Failed,
}

impl MethodSelection {
    fn direct_target(&self) -> Option<FunctionId> {
        match self {
            Self::Direct(target) => Some(*target),
            _ => None,
        }
    }
}

impl CallFunctionTable {
    pub(super) fn entries(&self) -> &[(Span, FunctionId)] {
        &self.entries
    }

    pub(crate) fn record(&mut self, call: Span, id: FunctionId) {
        self.entries.push((call, id));
    }

    pub(crate) fn function_at(&self, call: Span) -> Option<FunctionId> {
        self.entries
            .iter()
            .find(|(span, _)| *span == call)
            .map(|(_, id)| *id)
    }

    pub(super) fn signature_at<'a>(
        &'a self,
        site: Span,
        globals: &'a ResolvedGlobals,
    ) -> Option<&'a FunctionSignature> {
        if let Some(signature) = self.indirect.get(&site) {
            return Some(signature);
        }
        if let Some((_, signature)) = self.deferred_trait_calls.get(&site) {
            return Some(signature);
        }
        if let Some(MethodResolution {
            selection: MethodSelection::BoundTrait { signature, .. },
            arguments_valid: true,
        }) = self.methods.get(&site)
        {
            return Some(signature);
        }
        let function = self.function_at(site)?;
        match self.generic_calls.get(&site) {
            Some(call) => Some(&call.signature),
            None => globals.signatures.get(function.0),
        }
    }
}

/// 構造体リテラル位置ごとに解決された構造体を記録する表です。
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct StructLiteralTable {
    entries: Vec<(Span, StructId)>,
}

impl StructLiteralTable {
    pub(crate) fn record(&mut self, literal: Span, id: StructId) {
        self.entries.push((literal, id));
    }

    pub(crate) fn struct_at(&self, literal: Span) -> Option<StructId> {
        self.entries
            .iter()
            .find(|(span, _)| *span == literal)
            .map(|(_, id)| *id)
    }
}

/// 確定したリテラルの型と出力形を、リテラルのトークン位置ごとに覚える表です。
///
/// 型と出力形を 1 つの表に同居させるのは、出力形が型と値だけから決まるからです。
/// 別の表に分けると、両者を記録する場所が 2 つになり、片方だけ更新される余地が生まれます。
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct LiteralTable {
    entries: Vec<LiteralEntry>,
}

impl LiteralTable {
    fn record(&mut self, token: Span, ty: &ResolvedType, value: i128) {
        self.entries.push(LiteralEntry {
            token,
            ty: ty.clone(),
            emission: integer_emission_of(ty, value),
            float_emission: None,
        });
    }

    fn record_float(&mut self, token: Span, ty: &ResolvedType, literal: &str) {
        self.entries.push(LiteralEntry {
            token,
            ty: ty.clone(),
            emission: None,
            float_emission: Some(float_emission_of(ty, literal)),
        });
    }

    pub(crate) fn float_emission_at(&self, literal: Span) -> Option<FloatEmission> {
        self.entries
            .iter()
            .find(|entry| entry.token == literal)
            .and_then(|entry| entry.float_emission)
    }

    pub(crate) fn type_at(&self, literal: Span) -> Option<&ResolvedType> {
        self.entries
            .iter()
            .find(|entry| entry.token == literal)
            .map(|entry| &entry.ty)
    }

    pub(crate) fn emission_at(&self, literal: Span) -> Option<IntegerEmission> {
        self.entries
            .iter()
            .find(|entry| entry.token == literal)
            .and_then(|entry| entry.emission)
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// 整数リテラルを C へ書き出す形を決めます。
///
/// 素の10進のままだと、型接尾辞の無い C の整数定数は `int` から順に当てはまる型が
/// 選ばれるため、`LLONG_MAX` を超える正の大きさの型が処理系依存になります。広い `u64`
/// と `i64` の最小値は移植可能な定数マクロで表します。
pub(in crate::semantic) fn integer_emission_of(
    ty: &ResolvedType,
    value: i128,
) -> Option<IntegerEmission> {
    let ResolvedType::Int { width, signed } = ty else {
        return None;
    };
    let signed_minimum = *width == IntWidth::W64 && *signed && value == i128::from(i64::MIN);
    let wide_unsigned = *width == IntWidth::W64 && !*signed && value > i128::from(i64::MAX);
    Some(if signed_minimum {
        IntegerEmission::Int64Minimum
    } else if wide_unsigned {
        IntegerEmission::Uint64Constant
    } else {
        IntegerEmission::LegacyDecimal
    })
}

/// 診断メッセージに書く型名を描画します。
///
/// 型名の綴りをここ 1 箇所に集めるのは、同じ型が規則ごとに違う名前で現れると
/// 読み手が別の型だと受け取るためです。
///
/// 解決に失敗した型は `_` になります。この型が文面へ届くのは上流の抑止漏れですが、
/// 描画で倒れるとコンパイラごと落ちるので、文面の質を落とすだけに留めます。
pub(super) fn display_type(ty: &ResolvedType, globals: &ResolvedGlobals) -> String {
    display_type_in(ty, globals, false)
}

pub(super) fn display_type_in(
    ty: &ResolvedType,
    globals: &ResolvedGlobals,
    qualify: bool,
) -> String {
    display_substituted_type(ty, globals, qualify, &|_| None)
}

fn display_substituted_type<'a>(
    ty: &ResolvedType,
    globals: &ResolvedGlobals,
    qualify: bool,
    parameter: &impl Fn(usize) -> Option<&'a ResolvedType>,
) -> String {
    let named_type = |id| {
        let origin = match id {
            NamedTypeId::Enum(id) => globals.enum_origins.get(id.0),
            NamedTypeId::Struct(id) => globals.struct_origins.get(id.0),
        }?;
        Some((
            globals.type_name(id),
            globals.type_module(id),
            origin.arguments.as_slice(),
        ))
    };
    render_type(ty, globals, qualify, &named_type, parameter)
}

pub(super) fn display_type_with<'a>(
    ty: &ResolvedType,
    globals: &ResolvedGlobals,
    qualify: bool,
    named_type: &impl Fn(NamedTypeId) -> Option<(&'a str, ModuleId, &'a [ResolvedType])>,
) -> String {
    render_type(ty, globals, qualify, named_type, &|_| None)
}

fn render_type<'a, 'b>(
    ty: &ResolvedType,
    globals: &ResolvedGlobals,
    qualify: bool,
    named_type: &impl Fn(NamedTypeId) -> Option<(&'a str, ModuleId, &'a [ResolvedType])>,
    parameter: &impl Fn(usize) -> Option<&'b ResolvedType>,
) -> String {
    let render = |ty, qualify| render_type(ty, globals, qualify, named_type, parameter);
    match ty {
        ResolvedType::OpaqueHandle(id) => globals
            .opaque
            .names
            .iter()
            .find_map(|((_, name), candidate)| (candidate == id).then(|| name.clone()))
            .expect("opaque type ID has a name"),
        ResolvedType::Function {
            parameters,
            return_type,
        } => format!(
            "fn({}) -> {}",
            parameters
                .iter()
                .map(|ty| render(ty, true))
                .collect::<Vec<_>>()
                .join(", "),
            render(return_type, true)
        ),
        ResolvedType::CCallback {
            parameters,
            return_type,
        } => format!(
            "fn({}) -> {}",
            parameters
                .iter()
                .map(|p| format!(
                    "{}{}",
                    if p.passing == ParameterPassing::Value {
                        ""
                    } else {
                        "&mut "
                    },
                    render(&p.ty, true)
                ))
                .collect::<Vec<_>>()
                .join(", "),
            render(return_type, true)
        ),
        ResolvedType::Slice { element, access } => format!(
            "{}[{}]",
            if *access == ReferenceAccess::Shared {
                "&"
            } else {
                "&mut "
            },
            render(element, qualify)
        ),
        ResolvedType::Unit => "Unit".to_string(),
        ResolvedType::Bool => "bool".to_string(),
        ResolvedType::Int { width, signed } => integer_type_name(*width, *signed),
        ResolvedType::CInt(kind) => kind.cytlus_name().to_string(),
        ResolvedType::Float(width) => float_type_name(*width).to_string(),
        ResolvedType::Str => "str".to_string(),
        ResolvedType::StrView => "strview".to_string(),
        ResolvedType::Char => "char".to_string(),
        ResolvedType::Enum(_) | ResolvedType::Struct(_) => {
            let id = match ty {
                ResolvedType::Enum(id) => NamedTypeId::Enum(*id),
                ResolvedType::Struct(id) => NamedTypeId::Struct(*id),
                _ => unreachable!(),
            };
            let Some((name, module, arguments)) = named_type(id) else {
                return "_".to_string();
            };
            let mut name = name.to_string();
            if qualify || !arguments.is_empty() {
                let module = display_module_path(module, globals);
                if !module.is_empty() {
                    name = format!("{module}.{name}");
                }
            }
            if !arguments.is_empty() {
                let arguments = arguments
                    .iter()
                    .map(|ty| render(ty, true))
                    .collect::<Vec<_>>()
                    .join(", ");
                name = format!("{name}<{arguments}>");
            }
            name
        }
        ResolvedType::Tuple(elements) => format!(
            "({})",
            elements
                .iter()
                .map(|element| render(element, qualify))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        ResolvedType::Array { element, length } => {
            format!("[{}; {length}]", render(element, qualify))
        }
        ResolvedType::OpaqueParameter { declaration, index } => parameter(*index).map_or_else(
            || {
                globals.function_type_parameters(*declaration)[*index]
                    .value
                    .clone()
            },
            |actual| display_type_in(actual, globals, qualify),
        ),
        ResolvedType::Unknown => "_".to_string(),
    }
}

fn display_module_path(module: ModuleId, globals: &ResolvedGlobals) -> String {
    let mut paths = vec![(ModuleId(0), String::new())];
    let mut index = 0;
    while let Some((current, path)) = paths.get(index).cloned() {
        if current == module {
            return path;
        }
        for import in globals
            .imports
            .iter()
            .filter(|import| import.module == current)
        {
            if !paths
                .iter()
                .any(|(known, _)| *known == import.target_module)
            {
                let name = if path.is_empty() {
                    import.name.value.clone()
                } else {
                    format!("{path}.{}", import.name.value)
                };
                paths.push((import.target_module, name));
            }
        }
        index += 1;
    }
    String::new()
}

fn float_emission_of(ty: &ResolvedType, literal: &str) -> FloatEmission {
    let cleaned = literal.replace('_', "");
    let (body, _) = split_float_suffix(&cleaned);
    match ty {
        ResolvedType::Float(FloatWidth::F32) => FloatEmission::F32(
            body.parse::<f32>()
                .expect("accepted float literal must parse")
                .to_bits(),
        ),
        ResolvedType::Float(FloatWidth::F64) => FloatEmission::F64(
            body.parse::<f64>()
                .expect("accepted float literal must parse")
                .to_bits(),
        ),
        _ => unreachable!("a float literal must have a float type"),
    }
}

impl TypeResult {
    pub(crate) fn pending_int(token: Span, span: Span, value: i128) -> Self {
        TypeResult::PendingInt {
            literals: vec![PendingInt { token, span, value }],
            operations: Vec::new(),
        }
    }

    pub(crate) fn pending_float(token: Span, span: Span, literal: String) -> Self {
        TypeResult::PendingFloat {
            literals: vec![PendingFloat {
                token,
                span,
                literal,
            }],
            operations: Vec::new(),
        }
    }

    /// 同じ種類の保留どうしを 1 つにまとめます。
    ///
    /// `1 + (2 + 3u64)` のように保留が入れ子で合流しても、確定は最後に 1 回で済みます。
    ///
    /// 種類の違う保留や確定済みの型が混ざる場合は `None` を返します。ここで暗黙に
    /// 片方を選ぶと、左右を入れ替えたときに結果が変わってしまいます。混在をどう扱うかは
    /// 演算子の型規則が判断します。
    pub(crate) fn merge_pending(self, other: Self) -> Option<Self> {
        match (self, other) {
            // 診断済みはどちらの側にあっても診断済みのまま
            (TypeResult::Poisoned, _) | (_, TypeResult::Poisoned) => Some(TypeResult::Poisoned),
            (
                TypeResult::PendingInt {
                    mut literals,
                    mut operations,
                },
                TypeResult::PendingInt {
                    literals: mut rest_literals,
                    operations: mut rest_operations,
                },
            ) => {
                literals.append(&mut rest_literals);
                operations.append(&mut rest_operations);
                Some(TypeResult::PendingInt {
                    literals,
                    operations,
                })
            }
            (
                TypeResult::PendingFloat {
                    mut literals,
                    mut operations,
                },
                TypeResult::PendingFloat {
                    literals: mut rest,
                    operations: mut rest_operations,
                },
            ) => {
                literals.append(&mut rest);
                operations.append(&mut rest_operations);
                Some(TypeResult::PendingFloat {
                    literals,
                    operations,
                })
            }
            _ => None,
        }
    }

    /// 期待型に照らして型を確定させます。
    ///
    /// 保留リテラルの型割り当てと、確定した型に対する値域の判定はここだけで起きます。
    ///
    /// 診断を出すのは値域違反のときだけです。型どうしが噛み合わない場合は診断せずに
    /// `None` を返します。噛み合わせの誤りは受け手（初期値・引数・戻り値・オペランド）の
    /// 位置で報告するものであり、その位置を知っているのは呼び出し側だからです。
    pub(crate) fn finalize(
        self,
        expectation: Expectation<'_>,
        literals: &mut LiteralTable,
        arithmetic: &mut ArithmeticTable,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<ResolvedType> {
        match self {
            TypeResult::Poisoned => None,
            TypeResult::Known(ty) => match expectation {
                Expectation::Value(expected) if *expected != ty => None,
                _ => Some(ty),
            },
            TypeResult::PendingInt {
                literals: pending,
                operations,
            } => {
                // 期待型がなければ既定の i32 へ落ちる。値が入る最小型を自ら選ぶことはしない
                let annotated = matches!(expectation, Expectation::Value(_));
                let ty = match expectation {
                    Expectation::Value(expected) if expected.is_integer() => expected.clone(),
                    Expectation::Value(_) => return None,
                    _ => ResolvedType::Int {
                        width: IntWidth::W32,
                        signed: true,
                    },
                };
                let ResolvedType::Int { width, signed } = ty else {
                    return None;
                };
                let diagnostics_before = diagnostics.len();
                report_pending_int_errors(
                    &pending,
                    &operations,
                    width,
                    signed,
                    annotated,
                    diagnostics,
                );
                if diagnostics.len() != diagnostics_before {
                    return None;
                }
                for literal in pending {
                    literals.record(literal.token, &ty, literal.value);
                }
                record_int_operations(operations, &ty, width, signed, arithmetic);
                Some(ty)
            }
            TypeResult::PendingFloat {
                literals: pending,
                operations,
            } => {
                let ty = match expectation {
                    Expectation::Value(expected) if expected.is_float() => expected.clone(),
                    Expectation::Value(_) => return None,
                    _ => ResolvedType::Float(FloatWidth::F64),
                };
                let ResolvedType::Float(width) = ty else {
                    return None;
                };
                let mut fits = true;
                for literal in &pending {
                    if float_literal_exceeds(&literal.literal, width) {
                        fits = false;
                        diagnostics.push(float_out_of_range(&literal.literal, width, literal.span));
                    }
                }
                if !fits {
                    return None;
                }
                for literal in pending {
                    literals.record_float(literal.token, &ty, &literal.literal);
                }
                for (site, op) in operations {
                    arithmetic.record_float(site, FloatPlan { op, width });
                }
                Some(ty)
            }
        }
    }
}

/// 保留していた整数リテラルと演算を、確定した型 `width`/`signed` で検査します。
fn report_pending_int_errors(
    pending: &[PendingInt],
    operations: &[(Span, PendingIntOp)],
    width: IntWidth,
    signed: bool,
    annotated: bool,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let diagnostics_before = diagnostics.len();
    let mut fits = true;
    for literal in pending {
        if let Some(diagnostic) = integer_literal_error(literal, width, signed, annotated) {
            fits = false;
            diagnostics.push(diagnostic);
        }
    }
    // shift量の検査はリテラルが全て収まるときだけ走る。収まらない型での量の診断は
    // 原因の二重報告になる
    if fits {
        for (_, operation) in operations {
            if let Some((count, count_span)) = operation.shift_count() {
                report_shift_count(width, signed, count, count_span, diagnostics);
            }
        }
    }
    if signed {
        return;
    }
    // `wrapping_neg` の拒否は、この確定で既に出た診断が実引数の内側にあれば重ねない。
    // 即時の経路は内側の失敗で外側を Poisoned にするので、保留の経路も件数を揃える
    let type_name = integer_type_name(width, signed);
    for (_, operation) in operations {
        let PendingIntOp::WrappingNeg { operand } = *operation else {
            continue;
        };
        let covered = diagnostics[diagnostics_before..].iter().any(|reported| {
            operand.start <= reported.span.start && reported.span.end <= operand.end
        });
        if !covered {
            diagnostics.push(Diagnostic::new(
                format!("`wrapping_neg` does not accept `{type_name}`"),
                operand,
            ));
        }
    }
}

/// 確定した整数型で、保留していた各演算の計画を記録します。
fn record_int_operations(
    operations: Vec<(Span, PendingIntOp)>,
    ty: &ResolvedType,
    width: IntWidth,
    signed: bool,
    arithmetic: &mut ArithmeticTable,
) {
    for (site, op) in operations {
        match op.finalize() {
            FinalizedIntOp::Bitwise(op) => {
                arithmetic.record_bitwise(site, BitwisePlan { op, width, signed });
            }
            FinalizedIntOp::Wrapping(op) => {
                arithmetic.record_wrapping(site, WrappingPlan { op, width, signed });
            }
            FinalizedIntOp::Saturating(op) => {
                arithmetic.record_saturating(site, SaturatingPlan { op, width, signed });
            }
            FinalizedIntOp::Checked(op) => {
                arithmetic.record(site, ArithmeticPlan { op, ty: ty.clone() });
            }
        }
    }
}

/// 整数型の綴りを返します。
///
/// 構造体名の引き当てと配列の入れ子を含む一般の型名描画は TypeDisplay の担当です。
/// リテラルの接尾辞と値域の診断に現れるのは数値型だけなので、構造体表を要しません。
fn integer_type_name(width: IntWidth, signed: bool) -> String {
    let bits = width.bits();
    format!("{}{bits}", if signed { 'i' } else { 'u' })
}

fn integer_literal_error(
    literal: &PendingInt,
    width: IntWidth,
    signed: bool,
    annotated: bool,
) -> Option<Diagnostic> {
    if !signed && literal.span != literal.token {
        let type_name = integer_type_name(width, signed);
        return Some(Diagnostic::new(
            format!("unary `-` does not accept `{type_name}`"),
            literal.token,
        ));
    }
    if integer_fits(literal.value, width, signed) {
        return None;
    }
    let type_name = integer_type_name(width, signed);
    let mut message = format!("`{}` does not fit in `{type_name}`", literal.value);
    if !annotated {
        message.push_str(" and needs a type annotation");
    }
    Some(Diagnostic::new(message, literal.span))
}

fn suffixed_integer_literal_type(
    literal: &PendingInt,
    suffix: IntegerSuffix,
) -> Result<ResolvedType, Diagnostic> {
    let Some(ty @ ResolvedType::Int { width, signed }) = type_of_integer_suffix(suffix) else {
        return Err(Diagnostic::new(
            format!("`{}` is not a Cytlus type name", suffix_spelling(suffix)),
            literal.span,
        ));
    };
    match integer_literal_error(literal, width, signed, true) {
        Some(diagnostic) => Err(diagnostic),
        None => Ok(ty),
    }
}

pub(super) fn check_integer_pattern_literal(
    token: &Token,
    literal: &PendingInt,
    expected: &ResolvedType,
) -> Result<(), Diagnostic> {
    let ResolvedType::Int { width, signed } = *expected else {
        unreachable!("integer pattern checking requires an integer type");
    };
    if let Some(suffix) = integer_suffix_of(token) {
        let found = suffixed_integer_literal_type(literal, suffix)?;
        if found != *expected {
            let expected = integer_type_name(width, signed);
            let found = suffix_spelling(suffix);
            return Err(Diagnostic::new(
                format!("expected `{expected}`, found `{found}`"),
                literal.span,
            ));
        }
    } else if let Some(diagnostic) = integer_literal_error(literal, width, signed, true) {
        return Err(diagnostic);
    }
    Ok(())
}

fn float_type_name(width: FloatWidth) -> &'static str {
    match width {
        FloatWidth::F32 => "f32",
        FloatWidth::F64 => "f64",
    }
}

fn float_out_of_range(literal: &str, width: FloatWidth, span: Span) -> Diagnostic {
    Diagnostic::new(
        format!(
            "`{literal}` exceeds the largest finite value of `{}`",
            float_type_name(width)
        ),
        span,
    )
}

/// 数値リテラル式に型を与えます。
///
/// 対象は数値リテラルと、その上に単項マイナスを被せた形だけです。それ以外の式は
/// `None` を返し、演算子の型規則へ委ねます。
///
/// 単項マイナスをここで一緒に見るのは、値域の判定が符号を含めた値で行われるからです。
/// `-128i8` を内側の `128i8` から先に見ると `i8` の範囲外になりますが、書かれた値は
/// `i8` の最小値そのものです。
///
/// 期待型は受け取りません。接尾辞付きリテラルは自らの型を名乗り、接尾辞なしは確定を
/// 遅らせるので、期待型との突き合わせは確定の 1 箇所（`TypeResult::finalize`）だけで足ります。
///
/// 位置は 2 つ使い分けます。診断は符号を含めた式全体を指し、表の鍵はリテラルのトークン
/// そのものです。生成が引くのは書かれたリテラルであり、符号は別のトークンだからです。
///
/// 接尾辞付きリテラルはここで表へ記録します。期待型と噛み合わなかった場合も記録は
/// 残りますが、診断が 1 件でもあれば C は出力されないため、読まれることはありません。
pub(crate) fn type_literal_expression(
    expr: &Expression,
    literals: &mut LiteralTable,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<TypeResult> {
    let span = expr.span();
    match innermost_numeric_literal(expr)? {
        Expression::IntegerLiteral { token, .. } => {
            let value = eval_integer_const(expr)
                .expect("an integer literal under unary minus is a constant expression");
            let Some(suffix) = integer_suffix_of(token) else {
                return Some(TypeResult::pending_int(token.span, span, value));
            };
            let literal = PendingInt {
                token: token.span,
                span,
                value,
            };
            let ty = match suffixed_integer_literal_type(&literal, suffix) {
                Ok(ty) => ty,
                Err(diagnostic) => {
                    diagnostics.push(diagnostic);
                    return Some(TypeResult::Poisoned);
                }
            };
            literals.record(token.span, &ty, value);
            Some(TypeResult::Known(ty))
        }
        Expression::FloatLiteral { token, suffix, .. } => {
            // 境界判定は絶対値で行うので、単項マイナスは字面へ持ち込まない
            let literal = token.literal.clone();
            let Some(suffix) = suffix else {
                return Some(TypeResult::pending_float(token.span, span, literal));
            };
            let ty = type_of_float_suffix(*suffix);
            let ResolvedType::Float(width) = ty else {
                unreachable!("a float suffix names a float type");
            };
            if float_literal_exceeds(&literal, width) {
                diagnostics.push(float_out_of_range(&literal, width, span));
                return Some(TypeResult::Poisoned);
            }
            literals.record_float(token.span, &ty, &literal);
            Some(TypeResult::Known(ty))
        }
        _ => unreachable!("innermost_numeric_literal yields only numeric literals"),
    }
}

/// 明示変換の型を決めます。
///
/// 変換先の型はオペランドへ伝播させません。伝播させると `-1 as u8` の `-1` が `u8` として
/// 型付けされ、「符号なし整数への単項マイナス」という別の誤りに化けます。オペランドを
/// 独立に型付けしてから変換するので、`-1 as u8` は範囲外の変換として報告されます。
/// 例外は変換先が `char` の接尾辞なし整数リテラルで、`65 as char` が成立するよう `u32` を
/// 伝播させます。単項マイナス付きは伝播させると同じ誤りへ化けるので、値で判定します。
/// 負なら `-1 as u32` と同じ範囲外の診断、`-0` は 0 として受け付けます。
///
/// 診断の位置はすべて変換式の全体です。変換の可否は変換元と変換先の組で決まるので、
/// 片方だけを指しても書き手はどちらを直せばよいか分かりません。
fn type_cast(
    cast: Span,
    operand: &Expression,
    target: &TypeSyntax,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let resolved = resolve_type(
        target,
        TypePosition::ConversionTarget,
        cx.current_module,
        cx.globals,
        cx.diagnostics,
    );
    let invalid_storage = cx
        .move_kinds
        .check_aggregate_storage(target, &resolved, cx.diagnostics);
    // 接尾辞のないリテラルだけを u32 として型付けし、`65 as char` を i32 の変換にしない
    let unsuffixed_literal =
        resolved == ResolvedType::Char && is_unsuffixed_integer_literal(operand);
    let negated = matches!(operand, Expression::Prefix { .. });
    let supply = (unsuffixed_literal && !negated).then_some(ResolvedType::Int {
        width: IntWidth::W32,
        signed: false,
    });
    let source = operand_type(operand, supply.as_ref(), cx);
    if invalid_storage {
        return TypeResult::Poisoned;
    }
    let (Some(mut source), false) = (source, resolved.contains_unknown()) else {
        return TypeResult::Poisoned;
    };
    if unsuffixed_literal && negated {
        let value = eval_integer_const(operand).expect("a negated integer literal is a constant");
        if value < 0 {
            cx.report(format!("`{value}` does not fit in `u32`"), cast);
            return TypeResult::Poisoned;
        }
        source = ResolvedType::Int {
            width: IntWidth::W32,
            signed: false,
        };
    }

    let castable = conversion_is_supported(&source, &resolved);
    if !castable {
        let from = cx.show(&source);
        let to = cx.show(&resolved);
        cx.report(
            format!("a conversion from `{from}` to `{to}` is unsupported"),
            cast,
        );
        return TypeResult::Poisoned;
    }

    match resolved {
        ResolvedType::Int { width, signed } => {
            // 値がコンパイル時に決まるなら、実行時の検査を待たずにここで拒否する
            if let Some(value) = eval_integer_const(operand)
                && !integer_fits(value, width, signed)
            {
                let to = integer_type_name(width, signed);
                cx.report(format!("`{value}` does not fit in `{to}`"), cast);
                return TypeResult::Poisoned;
            }
        }
        ResolvedType::CInt(kind) => {
            if kind.sign() == CIntSign::Unsigned
                && let Some(value) = eval_c_int_cast_const(operand, cx)
                && value < 0
            {
                let to = kind.cytlus_name();
                cx.report(
                    format!("`{value}` does not fit in `{to}` on any C implementation"),
                    cast,
                );
                return TypeResult::Poisoned;
            }
        }
        ResolvedType::Char => {
            if let Some(value) = eval_integer_const(operand)
                && !is_scalar_value(value)
            {
                cx.report(format!("`{value}` is not a valid `char`"), cast);
                return TypeResult::Poisoned;
            }
        }
        _ => unreachable!("an integer, C integer or char type is accepted here"),
    }

    cx.casts.record(cast, source, resolved.clone());
    TypeResult::Known(resolved)
}

/// 整数どうしに加え、`char` は `c as u32`・`u8 as char`・`u32 as char` だけを受け付けます。
fn conversion_is_supported(source: &ResolvedType, target: &ResolvedType) -> bool {
    let fixed = |ty: &ResolvedType, bits| matches!(ty, ResolvedType::Int { width, signed: false } if width.bits() == bits);
    match (source, target) {
        (ResolvedType::Char, target) => fixed(target, 32),
        (source, ResolvedType::Char) => fixed(source, 8) || fixed(source, 32),
        (source, target) => {
            (source.is_integer() || source.is_c_int()) && (target.is_integer() || target.is_c_int())
        }
    }
}

fn is_unsuffixed_integer_literal(expr: &Expression) -> bool {
    matches!(
        innermost_numeric_literal(expr),
        Some(Expression::IntegerLiteral { token, .. }) if integer_suffix_of(token).is_none()
    )
}

fn is_scalar_value(value: i128) -> bool {
    (0..=0x10FFFF).contains(&value) && !(0xD800..=0xDFFF).contains(&value)
}

fn eval_c_int_cast_const(operand: &Expression, cx: &TypingContext<'_>) -> Option<i128> {
    if let Some(value) = eval_integer_const(operand) {
        return Some(value);
    }
    if !matches!(
        operand,
        Expression::Identifier(_) | Expression::QualifiedName { .. }
    ) {
        return None;
    }
    let TypingOwner::Body(body) = cx.owner else {
        return None;
    };
    let constant = cx.body_analyses.get(body)?.constants.get(&operand.span())?;
    match constant.value {
        super::const_eval::TypedScalar::Integer { value, .. } => Some(value),
        super::const_eval::TypedScalar::Bool(_) => None,
    }
}

/// 単項マイナスを剥がして、内側の数値リテラルを返します。
fn innermost_numeric_literal(expr: &Expression) -> Option<&Expression> {
    match expr {
        Expression::IntegerLiteral { .. } | Expression::FloatLiteral { .. } => Some(expr),
        Expression::Prefix {
            operator, right, ..
        } if operator == "-" => innermost_numeric_literal(right),
        _ => None,
    }
}

fn integer_suffix_of(token: &Token) -> Option<IntegerSuffix> {
    match &token.token_type {
        TokenType::Int(parsed) => parsed.suffix,
        _ => None,
    }
}

/// 接尾辞をソースに書かれた綴りへ戻します。
fn suffix_spelling(suffix: IntegerSuffix) -> &'static str {
    match suffix {
        IntegerSuffix::I8 => "i8",
        IntegerSuffix::I16 => "i16",
        IntegerSuffix::I32 => "i32",
        IntegerSuffix::I64 => "i64",
        IntegerSuffix::U8 => "u8",
        IntegerSuffix::U16 => "u16",
        IntegerSuffix::U32 => "u32",
        IntegerSuffix::U64 => "u64",
        IntegerSuffix::Isize => "isize",
        IntegerSuffix::Usize => "usize",
    }
}

/// 10進桁列を `doublings` 回だけ 2 倍します。
///
/// `(2^53 - 1) × 2^971` のような巨大な境界値を、任意精度ライブラリ無しで作るためのものです。
/// 数百桁 × 千回程度の計算なので、コンパイル時間に影響しません。
fn boundary_digits(mantissa: &str, doublings: u32) -> String {
    // 下位桁を先頭に置くと繰り上がりを前から後ろへ流せる
    let mut digits: Vec<u8> = mantissa.bytes().rev().map(|b| b - b'0').collect();
    for _ in 0..doublings {
        let mut carry = 0u8;
        for digit in digits.iter_mut() {
            let doubled = *digit * 2 + carry;
            *digit = doubled % 10;
            carry = doubled / 10;
        }
        while carry > 0 {
            digits.push(carry % 10);
            carry /= 10;
        }
    }
    digits.iter().rev().map(|d| (d + b'0') as char).collect()
}

/// 浮動小数リテラルの数学的な絶対値が、対象の幅で表せる最大有限値を超えるかを返します。
///
/// 判定に `f64` の値を使うことはできません。数学的に `f64::MAX + 1` にあたる10進リテラルは
/// `f64::MAX` と同じ有限値へ丸まり、`f32::MAX + 1` にあたるリテラルの `f64` 解釈も
/// `f32::MAX` ちょうどへ丸め戻ります。書かれた字面だけが権威です。
pub(crate) fn float_literal_exceeds(literal: &str, target: FloatWidth) -> bool {
    let cleaned = literal.replace('_', "");
    let (body, _) = split_float_suffix(&cleaned);

    let (mantissa, exponent_text) = match body.find(['e', 'E']) {
        Some(at) => (&body[..at], &body[at + 1..]),
        None => (body, ""),
    };

    let (integer_part, fraction_part) = match mantissa.find('.') {
        Some(at) => (&mantissa[..at], &mantissa[at + 1..]),
        None => (mantissa, ""),
    };
    let all_digits: String = format!("{integer_part}{fraction_part}");

    // ゼロ仮数は指数がどれほど大きくても厳密に 0 なので、指数を読む前に決める
    if all_digits.bytes().all(|b| b == b'0') {
        return false;
    }

    // 前置ゼロを落とし、小数点の位置を有効桁の先頭から測り直す
    let leading_zeros = all_digits.len() - all_digits.trim_start_matches('0').len();
    let significant = &all_digits[leading_zeros..];
    let base_exponent = integer_part.len() as i64 - leading_zeros as i64;

    let (exponent_negative, exponent_digits) = match exponent_text.as_bytes().first() {
        Some(b'-') => (true, &exponent_text[1..]),
        Some(b'+') => (false, &exponent_text[1..]),
        _ => (false, exponent_text),
    };
    // 前置ゼロを落としてから桁数で飽和させる。生の桁数で判定すると
    // `1e+0000000000000000000000000000000000000001`（数学的には 10）を巨大指数と誤認する
    let exponent_digits = exponent_digits.trim_start_matches('0');
    if exponent_digits.len() > 18 {
        // ここまで来る大きさは符号だけで方向が決まる
        return !exponent_negative;
    }
    let exponent: i64 = if exponent_digits.is_empty() {
        0
    } else {
        exponent_digits.parse().unwrap_or(0)
    };
    let exponent = if exponent_negative {
        -exponent
    } else {
        exponent
    };

    // 整数部の桁数。ここまでで有効桁は 1 個以上あることが保証されている
    let integer_digits = base_exponent + exponent;

    let boundary = match target {
        FloatWidth::F32 => boundary_digits(&(2u128.pow(24) - 1).to_string(), 104),
        FloatWidth::F64 => boundary_digits(&(2u128.pow(53) - 1).to_string(), 971),
    };
    let boundary_len = boundary.len() as i64;

    if integer_digits != boundary_len {
        return integer_digits > boundary_len;
    }

    // 桁数が同じなら辞書式。前置が一致したら、残りの桁に 0 以外があるかで決まる
    let compare_len = significant.len().min(boundary.len());
    match significant[..compare_len].cmp(&boundary[..compare_len]) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => significant
            .get(compare_len..)
            .is_some_and(|rest| rest.bytes().any(|b| b != b'0')),
    }
}

/// 型付けが参照する周辺情報の束です。
/// 受理した明示変換を、変換式全体の位置ごとに覚える表です。
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct CastTable {
    entries: Vec<(Span, CastPlan)>,
}

impl CastTable {
    pub(crate) fn sites(&self) -> &[(Span, CastPlan)] {
        &self.entries
    }

    fn record(&mut self, cast: Span, source: ResolvedType, target: ResolvedType) {
        self.entries.push((cast, CastPlan { source, target }));
    }

    pub(crate) fn plan_at(&self, cast: Span) -> Option<&CastPlan> {
        self.entries
            .iter()
            .find(|(span, _)| *span == cast)
            .map(|(_, plan)| plan)
    }

    /// 使われた変換組を、重複を除いた決定的な順序で返します。
    ///
    /// 生成するヘルパの並びを入力の書き方に依存させないため、幅と符号の全順序で並べます。
    pub(crate) fn pairs(&self) -> Vec<CastPlan> {
        let mut pairs: Vec<CastPlan> = Vec::new();
        for (_, plan) in &self.entries {
            if !pairs.contains(plan) {
                pairs.push(plan.clone());
            }
        }
        pairs.sort_by_key(|plan| (integer_order(&plan.source), integer_order(&plan.target)));
        pairs
    }
}

/// 整数型の全順序です。固定幅整数は符号付きを先に幅の狭い順、Cの整数型はその後に並べます。
fn integer_order(ty: &ResolvedType) -> (u8, u8) {
    match ty {
        ResolvedType::Int { width, signed } => {
            let bits = match width {
                IntWidth::W8 => 0,
                IntWidth::W16 => 1,
                IntWidth::W32 => 2,
                IntWidth::W64 => 3,
            };
            (u8::from(!*signed), bits)
        }
        ResolvedType::CInt(kind) => (2, *kind as u8),
        ResolvedType::Char => (3, 0),
        _ => unreachable!("a cast plan holds only integer, C integer or char types"),
    }
}

/// 検査付き算術の位置と型を、演算式全体の位置ごとに覚える表です。
///
/// `CastTable` と違い、ここに載らない演算（浮動小数・比較・論理）があるのが通常です。
/// そのため引き口は `Option` を返し、`CastTable::plan_at` のように未登録をパニックとして
/// 扱いません。
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct ArithmeticTable {
    entries: Vec<(Span, ArithmeticPlan)>,
    float_entries: Vec<(Span, FloatPlan)>,
    bitwise_entries: Vec<(Span, BitwisePlan)>,
    wrapping_entries: Vec<(Span, WrappingPlan)>,
    saturating_entries: Vec<(Span, SaturatingPlan)>,
}

impl ArithmeticTable {
    fn record_float(&mut self, site: Span, plan: FloatPlan) {
        self.float_entries.push((site, plan));
    }
    pub(crate) fn float_plan_at(&self, site: Span) -> Option<&FloatPlan> {
        self.float_entries
            .iter()
            .find(|(span, _)| *span == site)
            .map(|(_, plan)| plan)
    }
    pub(crate) fn float_operation_sites(&self) -> &[(Span, FloatPlan)] {
        &self.float_entries
    }

    fn record_bitwise(&mut self, site: Span, plan: BitwisePlan) {
        self.bitwise_entries.push((site, plan));
    }

    /// 1 つの演算式のbitwise計画を返します。計画が付かない演算には `None` を返します。
    pub(crate) fn bitwise_plan_at(&self, site: Span) -> Option<&BitwisePlan> {
        self.bitwise_entries
            .iter()
            .find(|(span, _)| *span == site)
            .map(|(_, plan)| plan)
    }

    /// 出現位置つきの全bitwise計画を、記録順のまま返します。
    pub(crate) fn bitwise_operation_sites(&self) -> &[(Span, BitwisePlan)] {
        &self.bitwise_entries
    }

    /// 事後条件: 同一siteのbitwise計画が重複登録されておらず、同じsiteがchecked／float
    /// 計画にも属さないことを検査します。
    ///
    /// 表の中身だけで判定する純粋な検査です。書き手を経由しなくても、直接組み立てた表に
    /// 対して呼べます。
    pub(crate) fn bitwise_sites_are_well_formed(&self) -> bool {
        let mut seen: Vec<Span> = Vec::with_capacity(self.bitwise_entries.len());
        for (site, _) in &self.bitwise_entries {
            if seen.contains(site) {
                return false;
            }
            seen.push(*site);
        }
        !self.entries.iter().any(|(site, _)| seen.contains(site))
            && !self
                .float_entries
                .iter()
                .any(|(site, _)| seen.contains(site))
    }

    fn record_wrapping(&mut self, site: Span, plan: WrappingPlan) {
        self.wrapping_entries.push((site, plan));
    }

    fn record_saturating(&mut self, site: Span, plan: SaturatingPlan) {
        self.saturating_entries.push((site, plan));
    }

    pub(crate) fn saturating_plan_at(&self, site: Span) -> Option<&SaturatingPlan> {
        self.saturating_entries
            .iter()
            .find(|(span, _)| *span == site)
            .map(|(_, plan)| plan)
    }

    pub(crate) fn saturating_operation_sites(&self) -> &[(Span, SaturatingPlan)] {
        &self.saturating_entries
    }

    pub(crate) fn saturating_sites_are_well_formed(&self) -> bool {
        let mut seen = Vec::new();
        self.saturating_entries.iter().all(|(site, _)| {
            let unique = !seen.contains(site);
            seen.push(*site);
            unique
                && self.plan_at(*site).is_none()
                && self.float_plan_at(*site).is_none()
                && self.bitwise_plan_at(*site).is_none()
                && self.wrapping_plan_at(*site).is_none()
        })
    }

    /// 1 つの組み込み呼び出しの折り返し計画を返します。計画が付かない式には `None` を返します。
    pub(crate) fn wrapping_plan_at(&self, site: Span) -> Option<&WrappingPlan> {
        self.wrapping_entries
            .iter()
            .find(|(span, _)| *span == site)
            .map(|(_, plan)| plan)
    }

    /// 出現位置つきの全折り返し計画を、記録順のまま返します。
    pub(crate) fn wrapping_operation_sites(&self) -> &[(Span, WrappingPlan)] {
        &self.wrapping_entries
    }

    /// 事後条件: 同一siteの折り返し計画が重複登録されておらず、同じsiteがchecked／float／
    /// bitwise計画にも属さないことを検査します。
    ///
    /// 表の中身だけで判定する純粋な検査です。書き手を経由しなくても、直接組み立てた表に
    /// 対して呼べます。
    pub(crate) fn wrapping_sites_are_well_formed(&self) -> bool {
        let mut seen: Vec<Span> = Vec::with_capacity(self.wrapping_entries.len());
        for (site, _) in &self.wrapping_entries {
            if seen.contains(site) {
                return false;
            }
            seen.push(*site);
        }
        !self.entries.iter().any(|(site, _)| seen.contains(site))
            && !self
                .float_entries
                .iter()
                .any(|(site, _)| seen.contains(site))
            && !self
                .bitwise_entries
                .iter()
                .any(|(site, _)| seen.contains(site))
    }

    fn record(&mut self, site: Span, plan: ArithmeticPlan) {
        self.entries.push((site, plan));
    }

    /// 1 つの演算式の検査計画を返します。計画が付かない演算には `None` を返します。
    pub(crate) fn plan_at(&self, site: Span) -> Option<&ArithmeticPlan> {
        self.entries
            .iter()
            .find(|(span, _)| *span == site)
            .map(|(_, plan)| plan)
    }

    /// 使われた検査計画を、重複を除いた決定的な順序で返します。
    pub(crate) fn checked_operations(&self) -> Vec<ArithmeticPlan> {
        let mut plans: Vec<ArithmeticPlan> = Vec::new();
        for (_, plan) in &self.entries {
            if !plans.contains(plan) {
                plans.push(plan.clone());
            }
        }
        plans
    }

    /// 出現位置つきの全計画を、記録順のまま返します。
    pub(crate) fn checked_operation_sites(&self) -> &[(Span, ArithmeticPlan)] {
        &self.entries
    }
}

/// 配列型代入の位置と、生成に必要な評価計画を記録する表です。
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct ArrayAssignmentTable {
    entries: Vec<(Span, ArrayAssignPlan)>,
}

impl ArrayAssignmentTable {
    fn record(&mut self, assignment: Span, plan: ArrayAssignPlan) {
        assert!(
            self.plan_at(assignment).is_none(),
            "array assignment at {assignment:?} was recorded more than once"
        );
        debug_assert!(matches!(plan.ty, ResolvedType::Array { .. }));
        self.entries.push((assignment, plan));
    }

    pub(crate) fn plan_at(&self, assignment: Span) -> Option<&ArrayAssignPlan> {
        self.entries
            .iter()
            .find(|(span, _)| *span == assignment)
            .map(|(_, plan)| plan)
    }

    pub(crate) fn sites(&self) -> &[(Span, ArrayAssignPlan)] {
        &self.entries
    }
}

/// 実引数と`return`の値に書かれた最も外側の配列リテラルを、式のspanを鍵に記録する表です。
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct ArrayLiteralValueTable {
    entries: Vec<(Span, ArrayLiteralValuePlan)>,
    repeats: Vec<(Span, RepeatPlan)>,
    /// 検査中の `let` の、初期値の位置と変数名
    declaration: Option<(Span, String)>,
}

impl ArrayLiteralValueTable {
    /// 期待型と一致して型付けできた配列リテラルを記録します。
    ///
    /// 同じspanの二重登録は、同じ式を再び型付けしたか、記録箇所が増えた印なので落とします。
    pub(crate) fn record(&mut self, literal: Span, ty: ResolvedType) {
        assert!(
            self.plan_at(literal).is_none(),
            "array literal at {literal:?} was recorded more than once"
        );
        debug_assert!(matches!(ty, ResolvedType::Array { .. }));
        self.entries.push((literal, ArrayLiteralValuePlan { ty }));
    }

    /// 繰り返しリテラルの計画は、位置によらず1つずつ記録します。
    pub(crate) fn record_repeat(&mut self, literal: Span, plan: RepeatPlan) {
        assert!(
            self.repeat_at(literal).is_none(),
            "repeat literal at {literal:?} was recorded more than once"
        );
        debug_assert!(matches!(plan.ty, ResolvedType::Array { .. }));
        self.repeats.push((literal, plan));
    }

    /// `let` の初期値そのものが繰り返しリテラルなら、宣言した変数を直接埋められるようにします。
    pub(crate) fn declare(&mut self, value: &Expression, name: &str) {
        self.declaration = Some((value.span(), name.to_owned()));
    }

    pub(crate) fn declared_name(&self, literal: Span) -> Option<&str> {
        self.declaration
            .as_ref()
            .filter(|(site, _)| *site == literal)
            .map(|(_, name)| name.as_str())
    }

    pub(crate) fn repeats(&self) -> &[(Span, RepeatPlan)] {
        &self.repeats
    }

    pub(crate) fn repeat_at(&self, literal: Span) -> Option<&RepeatPlan> {
        self.repeats
            .iter()
            .find(|(span, _)| *span == literal)
            .map(|(_, plan)| plan)
    }

    /// 値の位置に書かれた式が、要素を並べた配列リテラルなら記録します。
    ///
    /// 繰り返しリテラルの一時領域は、型付けのときに埋め方と合わせて決めます。
    pub(crate) fn record_listed(&mut self, value: &Expression, ty: &ResolvedType) {
        if value.listed_elements().is_some() {
            self.record(value.span(), ty.clone());
        }
    }

    pub(crate) fn plan_at(&self, literal: Span) -> Option<&ArrayLiteralValuePlan> {
        self.entries
            .iter()
            .find(|(span, _)| *span == literal)
            .map(|(_, plan)| plan)
    }

    pub(crate) fn sites(&self) -> &[(Span, ArrayLiteralValuePlan)] {
        &self.entries
    }
}

/// 関数呼出しの結果を起点とするアクセス列と、その生成計画を記録する表です。
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct CallResultTable {
    entries: Vec<(Span, CallResultPlan)>,
}

impl CallResultTable {
    /// 型付けに成功したfield・添字アクセスへ、起点の呼出し計画を記録または昇格します。
    ///
    /// `base`以外の部分木には触れないため、添字や実引数の中で記録された独立した計画は
    /// そのまま残ります。
    fn record_access(&mut self, chain: Span, base: &Expression, base_type: &ResolvedType) {
        let plan = match base {
            Expression::Call { .. } | Expression::MethodCall { .. } | Expression::Match { .. }
                if matches!(
                    base_type,
                    ResolvedType::Struct(_)
                        | ResolvedType::Array { .. }
                        | ResolvedType::Tuple(_)
                        | ResolvedType::Str
                ) =>
            {
                Some(CallResultPlan {
                    call: base.span(),
                    ty: base_type.clone(),
                })
            }
            Expression::MemberAccess { .. } | Expression::IndexAccess { .. } => self
                .entries
                .iter()
                .position(|(span, _)| *span == base.span())
                .map(|index| self.entries.remove(index).1),
            _ => None,
        };
        let Some(plan) = plan else {
            return;
        };

        assert!(
            self.plan_at(chain).is_none(),
            "call-result chain at {chain:?} was recorded more than once"
        );
        debug_assert!(chain.start <= plan.call.start && plan.call.end <= chain.end);
        debug_assert!(matches!(
            plan.ty,
            ResolvedType::Struct(_)
                | ResolvedType::Array { .. }
                | ResolvedType::Tuple(_)
                | ResolvedType::Str
        ));
        self.entries.push((chain, plan));
    }

    pub(crate) fn plan_at(&self, chain: Span) -> Option<&CallResultPlan> {
        self.entries
            .iter()
            .find(|(span, _)| *span == chain)
            .map(|(_, plan)| plan)
    }

    pub(crate) fn sites(&self) -> &[(Span, CallResultPlan)] {
        &self.entries
    }
}

/// `str` の演算位置と、文字列リテラルの出現の記録です。
///
/// 生成は式の型を引き直さないので、比較・長さ・添字の描画を選ぶための事実をここで渡します。
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct StringTable {
    literal_seen: bool,
    comparisons: Vec<(Span, StringComparison)>,
    lengths: Vec<Span>,
    indices: Vec<(Span, StringIndexPlan)>,
    byte_views: Vec<Span>,
}

impl StringTable {
    pub(crate) fn byte_view_base<'a>(&self, expression: &'a Expression) -> Option<&'a Expression> {
        if !self.byte_views.contains(&expression.span()) {
            return None;
        }
        let Expression::MemberAccess { object, .. } = expression else {
            unreachable!("a typed string byte view must be a member access");
        };
        Some(object)
    }

    pub(crate) fn comparison_sites(&self) -> &[(Span, StringComparison)] {
        &self.comparisons
    }

    pub(crate) fn index_sites(&self) -> &[(Span, StringIndexPlan)] {
        &self.indices
    }

    pub(crate) fn literal_seen(&self) -> bool {
        self.literal_seen
    }

    pub(crate) fn comparison_at(&self, site: Span) -> Option<StringComparison> {
        self.comparisons
            .iter()
            .find(|(span, _)| *span == site)
            .map(|(_, ordering)| *ordering)
    }

    pub(crate) fn has_comparisons(&self, ordering: StringComparison) -> bool {
        self.comparisons.iter().any(|(_, order)| *order == ordering)
    }

    pub(crate) fn is_length(&self, site: Span) -> bool {
        self.lengths.contains(&site)
    }

    pub(crate) fn index_at(&self, site: Span) -> Option<StringIndexPlan> {
        self.indices
            .iter()
            .find(|(span, _)| *span == site)
            .map(|(_, plan)| *plan)
    }

    pub(crate) fn index_plans(&self) -> impl Iterator<Item = StringIndexPlan> + '_ {
        self.indices.iter().map(|(_, plan)| *plan)
    }
}

pub(super) enum TypingOwner<'a> {
    Body(crate::types::BodyId),
    Constant {
        root: super::const_eval::ConstRoot,
        index: &'a super::const_eval::ConstIndex,
        output: &'a mut super::const_eval::check::ResolutionOutput,
    },
}

pub(crate) struct TypingContext<'a> {
    pub(super) owner: TypingOwner<'a>,
    pub(super) instance_typing: Option<InstanceTyping<'a>>,
    pub(super) iterator_check: super::iterator_for::Checking<'a>,
    pub(super) recovering_call_arguments: bool,
    pub(super) unusable_generic_calls: usize,
    pub(super) body_analyses: &'a mut super::bodies::BodyTable,
    pub(super) checked_operations: Option<CheckedOperations>,
    pub(super) move_kinds: &'a super::moves::MoveKinds,
    pub(crate) defer_names: &'a mut super::DeferShadowFrames,
    pub(super) references: &'a mut super::references::ReferenceTable,
    pub(crate) used_types: &'a mut Vec<ResolvedType>,
    /// 走査中のスコープ。`match` arm の pattern 束縛は局所スコープを開閉して登録します。
    /// 通常の式側の型参照は `peek` で覗くだけで、診断は出しません（未定義と初期化前使用は名前解決側で診断済み）。
    pub(crate) scopes: &'a mut ScopeStack,
    pub(crate) globals: &'a ResolvedGlobals,
    pub(crate) struct_names: &'a HashSet<&'a str>,
    pub(crate) import_names: &'a HashSet<&'a str>,
    pub(crate) current_module: ModuleId,
    pub(crate) declarations: &'a mut DeclarationTypes,
    pub(crate) literals: &'a mut LiteralTable,
    pub(crate) casts: &'a mut CastTable,
    pub(crate) arithmetic: &'a mut ArithmeticTable,
    pub(crate) array_assignments: &'a mut ArrayAssignmentTable,
    pub(crate) array_literal_values: &'a mut ArrayLiteralValueTable,
    pub(crate) call_results: &'a mut CallResultTable,
    pub(crate) call_functions: &'a mut CallFunctionTable,
    pub(crate) struct_literals: &'a mut StructLiteralTable,
    pub(crate) constructors: &'a mut super::tagged_unions::ConstructorTable,
    pub(crate) matches: &'a mut super::tagged_unions::MatchTable,
    pub(crate) strings: &'a mut StringTable,
    pub(crate) bounds_sites: &'a mut Vec<(Span, BoundsSite)>,
    pub(super) evaluation: &'a mut EvaluationCandidates,
    pub(crate) diagnostics: &'a mut Vec<Diagnostic>,
}

impl TypingContext<'_> {
    pub(super) fn body(&self) -> crate::types::BodyId {
        match self.owner {
            TypingOwner::Body(body) => body,
            TypingOwner::Constant { .. } => {
                unreachable!("body-only syntax was rejected before typing")
            }
        }
    }

    fn record_expression_type(&mut self, site: Span, ty: &ResolvedType) {
        match &mut self.owner {
            TypingOwner::Body(body) => self
                .body_analyses
                .get_mut(*body)
                .expression_types
                .push((site, ty.clone())),
            TypingOwner::Constant { output, .. } => {
                output.expression_types.insert(site, ty.clone());
            }
        }
    }

    fn has_known_expression_type(&self, site: Span) -> bool {
        match &self.owner {
            TypingOwner::Body(body) => self.body_analyses.get(*body).is_some_and(|facts| {
                facts
                    .expression_types
                    .iter()
                    .rev()
                    .any(|(span, _)| *span == site)
            }),
            TypingOwner::Constant { output, .. } => output.expression_types.contains_key(&site),
        }
    }

    fn record_bound_arithmetic(&mut self, site: Span, operation: BoundArithmetic) {
        self.body_analyses
            .get_mut(self.body())
            .bound_arithmetic
            .insert(site, operation);
    }

    fn is_bound_arithmetic(&self, site: Span) -> bool {
        let TypingOwner::Body(body) = self.owner else {
            return false;
        };
        self.body_analyses
            .get(body)
            .is_some_and(|facts| facts.bound_arithmetic.contains_key(&site))
    }

    fn record_direct_call(&mut self, site: Span, target: FunctionId) {
        self.call_functions.record(site, target);
        if let TypingOwner::Body(body) = self.owner {
            self.body_analyses
                .get_mut(body)
                .calls
                .push((site, crate::types::CallTarget::Direct(target)));
        }
    }

    fn schema(&self, id: StructId) -> Option<&StructSchema> {
        self.globals.schemas().get(id.0)
    }

    pub(super) fn show(&self, ty: &ResolvedType) -> String {
        display_type(ty, self.globals)
    }

    #[track_caller]
    pub(super) fn report(&mut self, message: String, span: Span) {
        self.diagnostics.push(Diagnostic::new(message, span));
    }
}

pub(super) fn declare_immutable_binding(
    ident: &Identifier,
    ty: ResolvedType,
    cx: &mut TypingContext<'_>,
) {
    let mut declaration_diagnostics = Vec::new();
    let declared = cx.scopes.declare_binding(
        ident,
        Mutability::Immutable,
        cx.struct_names,
        cx.import_names,
        &mut declaration_diagnostics,
    );
    if let Some(keyword) = cx.defer_names.conflicts_with_earlier_defer(&ident.value) {
        cx.report(
            format!(
                "`{}` is used by an earlier `{keyword}` in this block and cannot be declared again",
                ident.value
            ),
            ident.token.span,
        );
    } else {
        cx.diagnostics.extend(declaration_diagnostics);
    }
    cx.declarations.register(ident.token.span, ty.clone());
    if !ty.contains_unknown() {
        super::record_used_type(cx.used_types, &ty);
    }
    if let Some(id) = declared {
        if ty.contains_unknown() {
            cx.scopes.invalidate_binding(id);
        } else {
            cx.scopes.complete_binding(id, ty);
        }
    }
}

/// 二項演算子を、受理する型領域が同じものへまとめた分類です。
#[derive(Debug, Clone, Copy, PartialEq)]
enum BinaryKind {
    /// `+` `-` `*` `/`
    Arithmetic,
    /// `%`
    Remainder,
    /// `<<` `>>`
    Shift,
    /// `<` `<=` `>` `>=`
    Ordering,
    /// `==` `!=`
    Equality,
    /// `&&` `||`
    Logical,
    /// `&` `|` `^`
    ///
    /// 整数専用の演算分類として `Arithmetic` とは別に持ちます。`bool` を「整数型でない
    /// オペランド」として一般規則で拒否し、短絡しない論理演算として受理する経路へは
    /// 入れません。
    Bitwise,
}

impl BinaryKind {
    fn of(operator: &str) -> Option<Self> {
        match operator {
            "+" | "-" | "*" | "/" => Some(BinaryKind::Arithmetic),
            "%" => Some(BinaryKind::Remainder),
            "<<" | ">>" => Some(BinaryKind::Shift),
            "<" | "<=" | ">" | ">=" => Some(BinaryKind::Ordering),
            "==" | "!=" => Some(BinaryKind::Equality),
            "&&" | "||" => Some(BinaryKind::Logical),
            "&" | "|" | "^" => Some(BinaryKind::Bitwise),
            _ => None,
        }
    }

    /// オペランドとして受理する型かを返します。
    fn accepts(self, ty: &ResolvedType) -> bool {
        match self {
            BinaryKind::Arithmetic => ty.is_numeric(),
            BinaryKind::Ordering => {
                ty.is_numeric()
                    || matches!(
                        ty,
                        ResolvedType::Char | ResolvedType::Str | ResolvedType::StrView
                    )
            }
            BinaryKind::Remainder | BinaryKind::Shift | BinaryKind::Bitwise => ty.is_integer(),
            BinaryKind::Equality => {
                ty.is_numeric()
                    || matches!(
                        ty,
                        ResolvedType::Bool
                            | ResolvedType::Str
                            | ResolvedType::StrView
                            | ResolvedType::Unit
                            | ResolvedType::Char
                    )
            }
            BinaryKind::Logical => *ty == ResolvedType::Bool,
        }
    }

    /// オペランドの型から式全体の型を決めます。
    fn result(self, operand: ResolvedType) -> ResolvedType {
        match self {
            BinaryKind::Arithmetic
            | BinaryKind::Remainder
            | BinaryKind::Shift
            | BinaryKind::Bitwise => operand,
            BinaryKind::Ordering | BinaryKind::Equality | BinaryKind::Logical => ResolvedType::Bool,
        }
    }

    /// ゼロ除算・ゼロ剰余を検査する演算子かを返します。
    fn divides(self, operator: &str) -> bool {
        matches!(self, BinaryKind::Remainder) || operator == "/"
    }

    /// 式全体の型がオペランドの型と同じかを返します。
    fn yields_its_operand_type(self) -> bool {
        matches!(
            self,
            BinaryKind::Arithmetic
                | BinaryKind::Remainder
                | BinaryKind::Shift
                | BinaryKind::Bitwise
        )
    }
}

pub(super) fn is_comparison(operator: &str) -> bool {
    matches!(
        BinaryKind::of(operator),
        Some(BinaryKind::Ordering | BinaryKind::Equality)
    )
}

fn accepts_negation(ty: &ResolvedType) -> bool {
    ty.is_signed_integer() || ty.is_float()
}

impl traits::BuiltinBound {
    pub(super) fn accepts_concrete(
        self,
        ty: &ResolvedType,
        moves: &super::moves::MoveKinds,
    ) -> bool {
        debug_assert!(moves.type_is_valid(ty));
        match self {
            Self::Copy => !moves.contains_move(ty),
            Self::Eq => BinaryKind::Equality.accepts(ty),
            Self::Ord => BinaryKind::Ordering.accepts(ty),
            Self::Add | Self::Sub | Self::Mul | Self::Div => BinaryKind::Arithmetic.accepts(ty),
            Self::Rem => BinaryKind::Remainder.accepts(ty),
            Self::Neg => accepts_negation(ty),
            Self::Float => matches!(ty, ResolvedType::Float(_)),
        }
    }
}

/// 式の型を決めます。
///
/// 期待型は「この位置が求める型」であり、式が自ら名乗る型を上書きしません。噛み合わせの
/// 判定は確定の 1 箇所（`TypeResult::finalize`）に集めてあります。
pub(crate) fn type_expression(
    expr: &Expression,
    expectation: Expectation<'_>,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let result = type_expression_inner(expr, expectation, cx);
    if let TypeResult::Known(ty) = &result {
        record_known_expression(expr.span(), ty, cx);
    }
    result
}

fn borrowed_name(expression: &Expression, cx: &TypingContext<'_>) -> bool {
    matches!(expression, Expression::Identifier(name)
        if cx.scopes.resolved_binding_type(&name.value) == Some(&ResolvedType::StrView))
}

pub(super) fn text_operand(
    expression: &Expression,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    borrowed_operand(expression, |ty| *ty == ResolvedType::StrView, cx)
}

/// 反復元の型を返します。スライス引数は値として使えませんが、名前で書けば走査できます。
pub(super) fn foreach_operand(
    expression: &Expression,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    let borrowed =
        |ty: &ResolvedType| matches!(ty, ResolvedType::StrView | ResolvedType::Slice { .. });
    borrowed_operand(expression, borrowed, cx)
}

fn borrowed_operand(
    expression: &Expression,
    borrowed: impl FnOnce(&ResolvedType) -> bool,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    if let Expression::Identifier(name) = expression
        && cx
            .scopes
            .resolved_binding_type(&name.value)
            .is_some_and(borrowed)
    {
        cx.references.record_use(name, cx.scopes);
        cx.defer_names.record_local(name, cx.scopes);
        let ty = cx.scopes.resolve(name, cx.diagnostics)?;
        record_known_expression(expression.span(), &ty, cx);
        return Some(ty);
    }
    operand_type(expression, None, cx)
}

fn record_known_expression(site: Span, ty: &ResolvedType, cx: &mut TypingContext<'_>) {
    super::record_used_type(cx.used_types, ty);
    cx.record_expression_type(site, ty);
}

fn type_propagation(
    site: Span,
    operand: &Expression,
    operator: Span,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let in_cleanup = !cx.defer_names.references.is_empty();
    if let Some((_, _, keyword)) = cx.defer_names.references.last() {
        cx.report(
            format!("postfix `?` is not allowed inside `{keyword}`"),
            operator,
        );
    }
    // Unit も入力型の不一致として疑問符の位置に報告する。
    let Some(ty) = operand_type(operand, None, cx) else {
        return TypeResult::Poisoned;
    };
    if in_cleanup || ty.contains_unknown() {
        return TypeResult::Poisoned;
    }
    let Some(input) = cx.checked_operations.and_then(|checked| {
        cx.globals
            .standard_propagation(&ty, checked.standard_module)
    }) else {
        cx.report(
            "postfix `?` requires a bundled std.Result or std.Option operand".into(),
            operator,
        );
        return TypeResult::Poisoned;
    };
    let Some(output) = cx
        .body_analyses
        .get(cx.body())
        .and_then(|facts| facts.standard_propagation.as_ref())
    else {
        let family = match input.failure {
            crate::types::PropagationFailure::None => "Option",
            crate::types::PropagationFailure::Error(_) => "Result",
        };
        cx.report(
            format!("postfix `?` requires the current function to return bundled std.{family}"),
            operator,
        );
        return TypeResult::Poisoned;
    };
    match (&input.failure, &output.failure) {
        (crate::types::PropagationFailure::None, crate::types::PropagationFailure::None) => {}
        (
            crate::types::PropagationFailure::Error(error),
            crate::types::PropagationFailure::Error(expected),
        ) => {
            if error != expected {
                let found = display_type_in(error, cx.globals, true);
                let target = display_type_in(expected, cx.globals, true);
                cx.report(
                    format!("postfix `?` cannot propagate error type `{found}` into `{target}`"),
                    operator,
                );
                return TypeResult::Poisoned;
            }
        }
        _ => {
            cx.report(
                "postfix `?` cannot propagate between bundled std.Option and std.Result".into(),
                operator,
            );
            return TypeResult::Poisoned;
        }
    }
    let output = output.schema;
    let success_type = cx.globals.enums[input.schema.enum_id.0].variants
        [input.schema.success_variant.0]
        .payload[0]
        .ty
        .clone();
    let body = cx.body();
    cx.body_analyses.get_mut(body).propagations.push((
        site,
        crate::types::PropagationSite {
            operator,
            input: input.schema,
            output,
            success_type: success_type.clone(),
            failure: input.failure,
        },
    ));
    TypeResult::Known(success_type)
}

fn type_expression_inner(
    expr: &Expression,
    expectation: Expectation<'_>,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    // 数値リテラルを先に見ます。`-128i8` は単項マイナスの式ではなく 1 個のリテラルです
    if let Some(result) = type_literal_expression(expr, cx.literals, cx.diagnostics) {
        return result;
    }

    match expr {
        Expression::SliceAccess {
            array,
            start,
            end,
            range,
            ..
        } => {
            if let Some(typed) = type_bytes_object(array, cx) {
                if matches!(typed.object_type, ResolvedType::Str | ResolvedType::StrView)
                    || cx.globals.is_owned_string(&typed.object_type)
                {
                    let ty = cx.show(&typed.object_type);
                    cx.report(
                        format!("borrow the bytes of a `{ty}` as `&s.bytes`"),
                        expr.span(),
                    );
                    return TypeResult::Poisoned;
                }
                typed.type_member(array.span(), cx);
            } else {
                slice_place_type(array, cx);
            }
            report_subslice_as_value((start, end, *range), cx);
            TypeResult::Poisoned
        }
        Expression::Propagate { token, operand, .. } => {
            type_propagation(expr.span(), operand, token.span, cx)
        }
        Expression::FunctionLiteral { .. } => {
            super::closure_typing::type_literal(expr, cx);
            cx.report("function literals are only allowed in immutable let bindings or matching call arguments".to_string(), expr.span());
            TypeResult::Poisoned
        }
        Expression::Constructor {
            type_name,
            variant,
            arguments,
            ..
        } => {
            if matches!(type_name, TypeSyntax::Named { name, module: None, arguments, .. } if name == "strview" && arguments.is_empty())
                && variant.value == "from_utf8"
            {
                cx.report(
                    "the result of `strview::from_utf8` must be handled by `if let`".into(),
                    expr.span(),
                );
                TypeResult::Poisoned
            } else {
                super::tagged_unions::type_constructor(
                    expr.span(),
                    type_name,
                    variant,
                    arguments,
                    expectation,
                    cx,
                )
            }
        }
        Expression::UnitLiteral { .. } => TypeResult::Known(ResolvedType::Unit),
        Expression::Boolean { .. } => TypeResult::Known(ResolvedType::Bool),
        Expression::CharLiteral { .. } => TypeResult::Known(ResolvedType::Char),
        Expression::StringLiteral { .. } => {
            cx.strings.literal_seen = true;
            TypeResult::Known(ResolvedType::Str)
        }
        Expression::ReferenceArgument { token, .. } => {
            cx.report(
                "references are only allowed as call arguments".to_string(),
                token.span,
            );
            TypeResult::Poisoned
        }
        Expression::Identifier(identifier) => {
            if cx.scopes.binding_kind(&identifier.value).is_none()
                && matches!(cx.owner, TypingOwner::Constant { .. })
            {
                return super::const_eval::check::type_name(None, identifier, cx);
            }
            if cx.scopes.binding_kind(&identifier.value).is_none()
                && let Some(result) = super::const_eval::runtime::type_name(None, identifier, cx)
            {
                return result;
            }
            if cx.scopes.binding_kind(&identifier.value).is_none()
                && let GlobalLookup::Found((id, _)) = cx
                    .globals
                    .lookup_module_function(cx.current_module, &identifier.value)
                && !cx.globals.function_type_parameters(id).is_empty()
            {
                cx.report(
                    "generic functions cannot be used as values".to_string(),
                    identifier.token.span,
                );
                return TypeResult::Poisoned;
            }
            cx.references.record_use(identifier, cx.scopes);
            cx.defer_names.record_local(identifier, cx.scopes);
            match cx.scopes.resolve(identifier, cx.diagnostics) {
                // 型が決まらなかった束縛は宣言時に診断済み
                None | Some(ResolvedType::Unknown) => TypeResult::Poisoned,
                Some(ResolvedType::Function { .. }) => {
                    report_callable_binding(identifier.token.span, cx);
                    TypeResult::Poisoned
                }
                Some(ResolvedType::StrView) => {
                    cx.report(
                        "a borrowed string cannot be stored or used as a value".into(),
                        identifier.token.span,
                    );
                    TypeResult::Poisoned
                }
                Some(ResolvedType::Slice { .. }) => {
                    cx.report(
                        "a slice parameter cannot be used as a value".to_string(),
                        identifier.token.span,
                    );
                    TypeResult::Poisoned
                }
                Some(ty) => {
                    if let TypingOwner::Constant { output, .. } = &mut cx.owner {
                        let declaration = cx
                            .scopes
                            .binding_declaration(&identifier.value)
                            .expect("resolved binding has a declaration");
                        output.local_uses.insert(identifier.token.span, declaration);
                    }
                    TypeResult::Known(ty)
                }
            }
        }
        Expression::Prefix { .. } => type_prefix_chain(expr, expectation, cx),
        Expression::Infix { .. } => type_infix_chain(expr, expectation, cx),
        Expression::IndexAccess { array, index, .. } => {
            type_index_access(expr.span(), array, index, cx)
        }
        Expression::MemberAccess { object, member, .. } => {
            type_member_access(expr.span(), object, member, cx)
        }
        Expression::QualifiedName { module, name } => {
            if matches!(cx.owner, TypingOwner::Constant { .. }) {
                return super::const_eval::check::type_name(Some(module), name, cx);
            }
            if let Some(result) = super::const_eval::runtime::type_name(Some(module), name, cx) {
                return result;
            }
            report_qualified_non_value(module, name, "value", expr.span(), cx);
            TypeResult::Poisoned
        }
        Expression::AssociatedFunction { .. } => {
            unreachable!("associated-function typing requires path resolution")
        }
        Expression::TraitFunction { .. } => {
            cx.report("a trait function must be called".to_string(), expr.span());
            TypeResult::Poisoned
        }
        Expression::StructLiteral {
            name,
            module,
            fields,
            ..
        } => type_struct_literal(expr.span(), module.as_ref(), name, fields, cx),
        Expression::MethodCall {
            receiver,
            name,
            arguments,
            ..
        } => type_method_call(expr.span(), receiver, name, arguments, cx),
        Expression::Call {
            function,
            arguments,
            type_arguments,
            ..
        } => type_direct_value_call_chain(expr, cx).unwrap_or_else(|| {
            type_call(
                expr.span(),
                function,
                arguments,
                type_arguments.as_ref(),
                expectation,
                cx,
            )
        }),
        Expression::If { .. } => {
            // 文としての `if` は文の走査が直接扱う。ここへ来るのは値位置だけ
            cx.report("`if` as a value is unsupported".to_string(), expr.span());
            TypeResult::Poisoned
        }
        Expression::ValueIf { .. } => super::value_if::type_if(expr, expectation, cx),
        Expression::LetIn {
            name, value, body, ..
        } => super::value_if::type_binding(name, value, body, expectation, cx),
        Expression::Match {
            token,
            scrutinee,
            arms,
            close,
        } => super::tagged_unions::type_match_expression(
            Span::new(token.span.start, close.end),
            scrutinee,
            arms,
            expectation,
            cx,
        ),
        Expression::ArrayLiteral {
            elements, repeat, ..
        } => type_array_literal(expr.span(), elements, *repeat, expectation, cx),
        Expression::TupleLiteral { elements, .. } => {
            type_tuple_literal(expr.span(), elements, expectation, cx)
        }
        Expression::Assign { left, value, .. } => {
            let result = type_assign(expr.span(), left, value, cx);
            assignment_result(result, expectation, expr.span(), cx)
        }
        Expression::CompoundAssign {
            token,
            operator,
            left,
            right,
        } => {
            let result = type_compound_assign(expr.span(), token, operator, left, right, cx);
            assignment_result(result, expectation, expr.span(), cx)
        }
        Expression::Cast {
            operand, target, ..
        } => type_cast(expr.span(), operand, target, cx),
        // 数値リテラルは match の手前で処理済み
        Expression::IntegerLiteral { .. } | Expression::FloatLiteral { .. } => {
            unreachable!("numeric literals are typed before the match")
        }
    }
}

fn type_prefix_chain(
    mut expression: &Expression,
    expectation: Expectation<'_>,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let bool_ty = ResolvedType::Bool;
    let mut expectation = expectation;
    let mut operators = Vec::new();
    while let Expression::Prefix {
        token,
        operator,
        right,
    } = expression
    {
        if innermost_numeric_literal(expression).is_some() {
            break;
        }
        let supply = match (operator.as_str(), expectation) {
            ("!", _) => Some(&bool_ty),
            ("-", Expectation::Value(ty)) if ty.is_numeric() => Some(ty),
            ("~", Expectation::Value(ty)) if ty.is_integer() => Some(ty),
            _ => None,
        };
        expectation = supply.map_or(Expectation::AnyValue, Expectation::Value);
        operators.push((operator.as_str(), token.span.start, expectation));
        expression = right;
    }
    let mut result = type_expression(expression, expectation, cx);
    let mut operand_span = expression.span();
    let mut operators = operators.into_iter().rev().peekable();
    while let Some((operator, start, operand_expectation)) = operators.next() {
        let site = Span::new(start, operand_span.end);
        result = apply_prefix(
            operator,
            operand_span,
            site,
            operand_expectation,
            result,
            cx,
        );
        if operators.peek().is_some()
            && let TypeResult::Known(ty) = &result
        {
            record_known_expression(site, ty, cx);
        }
        operand_span = site;
    }
    result
}

fn apply_prefix(
    operator: &str,
    operand_span: Span,
    site: Span,
    operand_expectation: Expectation<'_>,
    result: TypeResult,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    match operator {
        "!" => {
            let bool_ty = ResolvedType::Bool;
            let Some(ty) = resolve_typed_value(result, operand_expectation, cx) else {
                return TypeResult::Poisoned;
            };
            if ty != bool_ty {
                let name = cx.show(&ty);
                let message = if matches!(ty, ResolvedType::CInt(_)) {
                    c_int_operator_unsupported(&name, "!")
                } else {
                    format!("`!` does not accept `{name}`")
                };
                cx.report(message, operand_span);
                return TypeResult::Poisoned;
            }
            TypeResult::Known(bool_ty)
        }
        "-" => {
            let Some(ty) = resolve_typed_value(result, operand_expectation, cx) else {
                return TypeResult::Poisoned;
            };
            if cx.globals.has_builtin_bound(&ty, traits::BuiltinBound::Neg) {
                cx.record_bound_arithmetic(site, BoundArithmetic::Neg);
                return TypeResult::Known(ty);
            }
            if !accepts_negation(&ty) {
                let name = cx.show(&ty);
                let message = if matches!(ty, ResolvedType::CInt(_)) {
                    c_int_operator_unsupported(&name, "-")
                } else {
                    format!("unary `-` does not accept `{name}`")
                };
                cx.report(message, operand_span);
                return TypeResult::Poisoned;
            }
            if ty.is_signed_integer() {
                cx.arithmetic.record(
                    site,
                    ArithmeticPlan {
                        op: CheckedOp::Neg,
                        ty: ty.clone(),
                    },
                );
            }
            TypeResult::Known(ty)
        }
        "~" => {
            // 整数の期待型だけを子へ渡す。単項`-`の`operand_type`（早期に既定型へ確定する）
            // を流用すると、期待型のないPendingIntがここで確定してしまい、外側の
            // suffixへ持ち上がる余地を失う。
            let supply = match operand_expectation {
                Expectation::Value(expected) => Some(expected),
                _ => None,
            };
            if supply.is_none()
                && let TypeResult::PendingInt {
                    literals,
                    mut operations,
                } = result
            {
                operations.push((site, PendingIntOp::Bitwise(BitwiseOp::Not)));
                return TypeResult::PendingInt {
                    literals,
                    operations,
                };
            }
            let Some(ty) = finalize_operand(result, supply, cx) else {
                return TypeResult::Poisoned;
            };
            let ResolvedType::Int { width, signed } = &ty else {
                let name = cx.show(&ty);
                let message = if matches!(ty, ResolvedType::CInt(_)) {
                    c_int_operator_unsupported(&name, "~")
                } else {
                    format!("`~` does not accept `{name}`")
                };
                cx.report(message, operand_span);
                return TypeResult::Poisoned;
            };
            let (width, signed) = (*width, *signed);
            cx.arithmetic.record_bitwise(
                site,
                BitwisePlan {
                    op: BitwiseOp::Not,
                    width,
                    signed,
                },
            );
            TypeResult::Known(ResolvedType::Int { width, signed })
        }
        other => unreachable!("the parser produces no prefix operator `{other}`"),
    }
}

/// 保留のまま持ち上げる式へ、この演算を型の確定まで持ち越す演算として加えます。
fn extend_pending(
    merged: TypeResult,
    operator: &str,
    left: &Expression,
    right: &Expression,
    site: Span,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    match merged {
        TypeResult::PendingInt {
            literals,
            mut operations,
        } => {
            operations.push((site, pending_int_op_of(operator, right)));
            TypeResult::PendingInt {
                literals,
                operations,
            }
        }
        TypeResult::PendingFloat {
            literals,
            mut operations,
        } => {
            if matches!(operator, "+" | "-" | "*") {
                cx.evaluation.values.push((
                    site,
                    ValueCandidate::FloatArithmetic {
                        left: left.span(),
                        right: right.span(),
                        capture_left: false,
                    },
                ));
            }
            operations.push((site, float_op_of(operator)));
            TypeResult::PendingFloat {
                literals,
                operations,
            }
        }
        other => other,
    }
}

fn c_int_operator_unsupported(name: &str, op: &str) -> String {
    format!(
        "C integer type `{name}` does not support `{op}`; convert to a fixed-width integer with `as` first"
    )
}

/// 演算子が受理しないオペランドの型を報告し、報告したら `true` を返します。
fn report_refused_operands(
    kind: BinaryKind,
    operator: &str,
    operator_span: Span,
    operands: [(&Expression, &ResolvedType); 2],
    cx: &mut TypingContext<'_>,
) -> bool {
    // Unit との異種比較は、相手が等値比較できない型でも型不一致として報告する。
    if matches!(kind, BinaryKind::Equality)
        && operands.iter().any(|(_, ty)| **ty == ResolvedType::Unit)
    {
        return false;
    }

    if let Some((_, ty @ ResolvedType::CInt(_))) = operands
        .iter()
        .find(|(_, ty)| matches!(ty, ResolvedType::CInt(_)))
    {
        let name = cx.show(ty);
        cx.report(c_int_operator_unsupported(&name, operator), operator_span);
        return true;
    }

    // 整数限定演算へ浮動小数を渡した場合は、オペランドではなく演算子そのものを拒否する
    if matches!(
        kind,
        BinaryKind::Remainder | BinaryKind::Shift | BinaryKind::Bitwise
    ) && let Some((_, float)) = operands.iter().find(|(_, ty)| ty.is_float())
    {
        let name = cx.show(float);
        cx.report(
            format!("`{operator}` does not accept `{name}`"),
            operator_span,
        );
        return true;
    }

    let mut refused = false;
    for (operand, ty) in operands {
        if kind.accepts(ty) {
            continue;
        }
        refused = true;
        let name = cx.show(ty);
        cx.report(
            format!("`{operator}` does not accept `{name}`"),
            operand.span(),
        );
    }
    refused
}

struct InfixStep<'a> {
    operator_span: Span,
    left: &'a Expression,
    operator: &'a str,
    right: &'a Expression,
    site: Span,
    kind: BinaryKind,
    supply: Option<ResolvedType>,
}

enum InfixFrame<'a> {
    Left(InfixStep<'a>),
    Right(InfixStep<'a>, TypeResult),
}

fn type_infix_chain(
    mut expression: &Expression,
    expectation: Expectation<'_>,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let mut pending = Vec::new();
    loop {
        let expected = match pending.last() {
            Some(InfixFrame::Left(parent) | InfixFrame::Right(parent, _)) => {
                operand_expectation(&parent.supply)
            }
            None => expectation,
        };
        if let Expression::Infix {
            token,
            left,
            operator,
            right,
        } = expression
        {
            let kind = BinaryKind::of(operator).unwrap_or_else(|| {
                unreachable!("the parser produces no infix operator `{operator}`")
            });
            pending.push(InfixFrame::Left(InfixStep {
                operator_span: token.span,
                left,
                operator,
                right,
                site: expression.span(),
                kind,
                supply: binary_type_supply(kind, expected),
            }));
            expression = left;
            continue;
        }

        let comparison = matches!(
            pending.last(),
            Some(InfixFrame::Left(step) | InfixFrame::Right(step, _))
                if matches!(step.kind, BinaryKind::Equality | BinaryKind::Ordering)
        );
        let mut result = if comparison && borrowed_name(expression, cx) {
            text_operand(expression, cx).map_or(TypeResult::Poisoned, TypeResult::Known)
        } else {
            type_expression(expression, expected, cx)
        };
        loop {
            match pending.pop() {
                Some(InfixFrame::Left(step)) => {
                    expression = step.right;
                    pending.push(InfixFrame::Right(step, result));
                    break;
                }
                Some(InfixFrame::Right(step, left)) => {
                    let site = step.site;
                    result = finish_infix(step, left, result, cx);
                    if !pending.is_empty()
                        && let TypeResult::Known(ty) = &result
                    {
                        record_known_expression(site, ty, cx);
                    }
                }
                None => return result,
            }
        }
    }
}

fn operand_expectation(supply: &Option<ResolvedType>) -> Expectation<'_> {
    supply
        .as_ref()
        .map_or(Expectation::AnyValue, Expectation::Value)
}

fn binary_type_supply(kind: BinaryKind, expectation: Expectation<'_>) -> Option<ResolvedType> {
    // 論理はオペランドへ bool を供給する。算術は式全体の期待型を両側へ渡すが、
    // 比較の結果に要求される bool はオペランドへ降ろさない
    match kind {
        BinaryKind::Logical => Some(ResolvedType::Bool),
        BinaryKind::Arithmetic
        | BinaryKind::Remainder
        | BinaryKind::Shift
        | BinaryKind::Bitwise => match expectation {
            Expectation::Value(expected) if kind.accepts(expected) => Some(expected.clone()),
            _ => None,
        },
        BinaryKind::Ordering | BinaryKind::Equality => None,
    }
}

fn finish_infix(
    step: InfixStep<'_>,
    left_result: TypeResult,
    right_result: TypeResult,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let InfixStep {
        operator_span,
        left,
        operator,
        right,
        site,
        kind,
        supply,
    } = step;
    if matches!(left_result, TypeResult::Poisoned) || matches!(right_result, TypeResult::Poisoned) {
        return TypeResult::Poisoned;
    }

    // 左右とも接尾辞なしリテラルだけから成るなら、確定させずに持ち上げる。
    // `(1 + 2) + 3u64` の内側をここで i32 に決めてしまうと、外側の u64 を受け取れない。
    // 結果が bool になる演算子は保留のまま返す先が無いので対象外
    if supply.is_none()
        && kind.yields_its_operand_type()
        && let Some(merged) = lift_pending(kind, &left_result, &right_result)
    {
        if let Some(poisoned) = report_zero_divisor(kind, operator, right, cx) {
            return poisoned;
        }
        return extend_pending(merged, operator, left, right, site, cx);
    }

    // 演算子が受理しない型は反対側へ伝播させない。伝播させると、直接原因ではない
    // オペランドまで巻き添えの診断を受ける
    let left_known = known_type(&left_result).filter(|ty| kind.accepts(ty));
    let right_known = known_type(&right_result).filter(|ty| kind.accepts(ty));

    let left_type = match known_type(&left_result) {
        Some(ty) => Some(ty),
        None => finalize_operand(left_result, right_known.as_ref().or(supply.as_ref()), cx),
    };
    let right_type = match known_type(&right_result) {
        Some(ty) => Some(ty),
        None => finalize_operand(right_result, left_known.as_ref().or(supply.as_ref()), cx),
    };
    let (Some(left_type), Some(right_type)) = (left_type, right_type) else {
        return TypeResult::Poisoned;
    };

    if let Some(op) = bounded_binary_op(operator, &left_type, &right_type, cx) {
        if !check_arithmetic_types(&left_type, &right_type, operator_span, cx) {
            return TypeResult::Poisoned;
        }
        cx.record_bound_arithmetic(site, BoundArithmetic::Binary(op));
        return TypeResult::Known(left_type);
    }

    if left_type == right_type
        && (matches!(kind, BinaryKind::Equality)
            && cx
                .globals
                .has_builtin_bound(&left_type, traits::BuiltinBound::Eq)
            || matches!(kind, BinaryKind::Ordering | BinaryKind::Equality)
                && cx
                    .globals
                    .has_builtin_bound(&left_type, traits::BuiltinBound::Ord))
    {
        return TypeResult::Known(kind.result(left_type));
    }

    let text_comparison = matches!(kind, BinaryKind::Equality | BinaryKind::Ordering)
        && [&left_type, &right_type].into_iter().all(|ty| {
            matches!(ty, ResolvedType::Str | ResolvedType::StrView)
                || cx.globals.is_owned_string(ty)
        });
    if text_comparison {
        let mut temporary = false;
        for (operand, ty) in [(left, &left_type), (right, &right_type)] {
            if cx.globals.is_owned_string(ty) && cx.references.place_path(operand).is_none() {
                cx.report(
                    "bind the `string.String` to a variable before comparing it".to_owned(),
                    operand.span(),
                );
                temporary = true;
            }
        }
        if temporary {
            return TypeResult::Poisoned;
        }
    }
    if !text_comparison
        && report_refused_operands(
            kind,
            operator,
            operator_span,
            [(left, &left_type), (right, &right_type)],
            cx,
        )
    {
        return TypeResult::Poisoned;
    }

    if let Some(poisoned) = report_zero_divisor(kind, operator, right, cx) {
        return poisoned;
    }

    if !text_comparison && !check_arithmetic_types(&left_type, &right_type, operator_span, cx) {
        return TypeResult::Poisoned;
    }

    if kind == BinaryKind::Shift
        && let Some(count) = eval_integer_const(right)
    {
        let ResolvedType::Int { width, signed } = &left_type else {
            unreachable!("a shift operand accepted by BinaryKind::Shift is an integer");
        };
        if report_shift_count(*width, *signed, count, right.span(), cx.diagnostics) {
            return TypeResult::Poisoned;
        }
    }

    if let (BinaryKind::Arithmetic | BinaryKind::Remainder | BinaryKind::Shift, true) =
        (kind, left_type.is_integer())
    {
        cx.arithmetic.record(
            site,
            ArithmeticPlan {
                op: checked_op_of(operator),
                ty: left_type.clone(),
            },
        );
    }

    if kind == BinaryKind::Bitwise {
        let ResolvedType::Int { width, signed } = &left_type else {
            unreachable!("a bitwise operand accepted by BinaryKind::Bitwise is an integer");
        };
        cx.arithmetic.record_bitwise(
            site,
            BitwisePlan {
                op: bitwise_op_of(operator),
                width: *width,
                signed: *signed,
            },
        );
    }

    if kind == BinaryKind::Arithmetic
        && let ResolvedType::Float(width) = left_type
    {
        cx.arithmetic.record_float(
            site,
            FloatPlan {
                op: float_op_of(operator),
                width,
            },
        );
    }
    if text_comparison {
        if (cx.globals.is_owned_string(&left_type) || cx.globals.is_owned_string(&right_type))
            && let TypingOwner::Body(body) = cx.owner
        {
            cx.body_analyses.get_mut(body).string_comparisons.push((
                site,
                if kind == BinaryKind::Ordering {
                    StringComparison::Ordering
                } else {
                    StringComparison::Equality
                },
            ));
        }
        cx.strings.comparisons.push((
            site,
            if kind == BinaryKind::Ordering {
                StringComparison::Ordering
            } else {
                StringComparison::Equality
            },
        ));
    }
    if matches!(kind, BinaryKind::Ordering | BinaryKind::Equality) {
        cx.evaluation.values.push((
            site,
            ValueCandidate::Comparison {
                left: TypedOperand {
                    span: left.span(),
                    ty: left_type.clone(),
                },
                right: TypedOperand {
                    span: right.span(),
                    ty: right_type,
                },
            },
        ));
    } else if left_type.is_float() && matches!(operator, "+" | "-" | "*") {
        cx.evaluation.values.push((
            site,
            ValueCandidate::FloatArithmetic {
                left: left.span(),
                right: right.span(),
                capture_left: cx.is_bound_arithmetic(site),
            },
        ));
    }
    TypeResult::Known(kind.result(left_type))
}

fn float_op_of(operator: &str) -> FloatOp {
    match operator {
        "+" => FloatOp::Add,
        "-" => FloatOp::Sub,
        "*" => FloatOp::Mul,
        "/" => FloatOp::Div,
        _ => unreachable!("not a float arithmetic operator"),
    }
}
fn bounded_binary_op(
    operator: &str,
    left: &ResolvedType,
    right: &ResolvedType,
    cx: &TypingContext<'_>,
) -> Option<CheckedOp> {
    use traits::BuiltinBound;
    let bound = match operator {
        "+" => BuiltinBound::Add,
        "-" => BuiltinBound::Sub,
        "*" => BuiltinBound::Mul,
        "/" => BuiltinBound::Div,
        "%" => BuiltinBound::Rem,
        _ => return None,
    };
    [left, right]
        .into_iter()
        .any(|ty| cx.globals.has_builtin_bound(ty, bound))
        .then(|| checked_op_of(operator))
}

fn check_arithmetic_types(
    left: &ResolvedType,
    right: &ResolvedType,
    operator: Span,
    cx: &mut TypingContext<'_>,
) -> bool {
    if left == right {
        return true;
    }
    let expected = cx.show(left);
    let found = cx.show(right);
    cx.report(format!("expected `{expected}`, found `{found}`"), operator);
    false
}

fn checked_op_of(operator: &str) -> CheckedOp {
    match operator {
        "+" => CheckedOp::Add,
        "-" => CheckedOp::Sub,
        "*" => CheckedOp::Mul,
        "/" => CheckedOp::Div,
        "%" => CheckedOp::Rem,
        "<<" => CheckedOp::Shl,
        ">>" => CheckedOp::Shr,
        other => unreachable!("`{other}` is not a checked binary operator"),
    }
}

fn pending_int_op_of(operator: &str, right: &Expression) -> PendingIntOp {
    let count = || eval_integer_const(right).map(|value| (value, right.span()));
    match operator {
        "+" => PendingIntOp::Add,
        "-" => PendingIntOp::Sub,
        "*" => PendingIntOp::Mul,
        "/" => PendingIntOp::Div,
        "%" => PendingIntOp::Rem,
        "<<" => PendingIntOp::Shl { count: count() },
        ">>" => PendingIntOp::Shr { count: count() },
        "&" | "|" | "^" => PendingIntOp::Bitwise(bitwise_op_of(operator)),
        other => unreachable!("`{other}` is not a pending integer operator"),
    }
}

/// bitwise二項演算子の種別を返します。
///
/// `type_infix` が整数のbitwiseだと確認した演算子しか渡さないので、それ以外は
/// 呼び出し側の誤りです。
fn bitwise_op_of(operator: &str) -> BitwiseOp {
    match operator {
        "&" => BitwiseOp::And,
        "|" => BitwiseOp::Or,
        "^" => BitwiseOp::Xor,
        other => unreachable!("`{other}` is not a bitwise binary operator"),
    }
}

/// 左右がどちらも確定待ちなら 1 つにまとめて返します。
///
/// 剰余・shift・ビット演算は整数だけを受理するので、浮動小数の保留は持ち上げません。持ち上げると、
/// 浮動小数を渡した誤りが外側で別の姿になって現れます。
fn lift_pending(kind: BinaryKind, left: &TypeResult, right: &TypeResult) -> Option<TypeResult> {
    if known_type(left).is_some() || known_type(right).is_some() {
        return None;
    }
    if matches!(
        kind,
        BinaryKind::Remainder | BinaryKind::Shift | BinaryKind::Bitwise
    ) && (!matches!(left, TypeResult::PendingInt { .. })
        || !matches!(right, TypeResult::PendingInt { .. }))
    {
        return None;
    }
    left.clone().merge_pending(right.clone())
}

/// 定数の shift 量が左オペランド型の幅に収まるかを検査します。
fn report_shift_count(
    width: IntWidth,
    signed: bool,
    count: i128,
    count_span: Span,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    let bits = width.bits();
    if (0..i128::from(bits)).contains(&count) {
        return false;
    }

    let type_name = integer_type_name(width, signed);
    diagnostics.push(Diagnostic::new(
        format!(
            "shift count `{count}` is out of range for `{type_name}`: expected 0 to {}",
            bits - 1
        ),
        count_span,
    ));
    true
}

/// 整数定数式のゼロ除算・ゼロ剰余を報告します。
fn report_zero_divisor(
    kind: BinaryKind,
    operator: &str,
    right: &Expression,
    cx: &mut TypingContext<'_>,
) -> Option<TypeResult> {
    if !kind.divides(operator) {
        return None;
    }
    report_constant_zero_divisor(operator == "/", right, cx)
}

/// 除数が整数定数式の0なら、bareな `/` `%` と組み込みの除算・剰余が共有する文面で報告します。
fn report_constant_zero_divisor(
    is_division: bool,
    right: &Expression,
    cx: &mut TypingContext<'_>,
) -> Option<TypeResult> {
    if eval_integer_const(right) != Some(0) {
        return None;
    }
    let what = if is_division { "division" } else { "remainder" };
    cx.report(format!("{what} by zero"), right.span());
    Some(TypeResult::Poisoned)
}

fn known_type(result: &TypeResult) -> Option<ResolvedType> {
    match result {
        TypeResult::Known(ty) => Some(ty.clone()),
        _ => None,
    }
}

pub(crate) fn resolve_value(
    expr: &Expression,
    expectation: Expectation<'_>,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    let result = type_expression(expr, expectation, cx);
    resolve_typed_value(result, expectation, cx)
}

fn report_callable_binding(span: Span, cx: &mut TypingContext<'_>) {
    cx.report(
        "callable bindings are only allowed as callees or matching call arguments".to_string(),
        span,
    );
}

fn resolve_typed_value(
    result: TypeResult,
    expectation: Expectation<'_>,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    let target = match expectation {
        Expectation::Value(ty) => Some(ty),
        Expectation::AnyValue
        | Expectation::Failed
        | Expectation::Undetermined
        | Expectation::Statement => None,
    };
    match result {
        TypeResult::Known(ty) => Some(ty),
        _ if matches!(expectation, Expectation::Undetermined) => None,
        other => finalize_operand(other, target, cx),
    }
}

/// オペランドを型付けして型を得ます。
pub(super) fn operand_type(
    expr: &Expression,
    supply: Option<&ResolvedType>,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    let expectation = match supply {
        Some(ty) => Expectation::Value(ty),
        None => Expectation::AnyValue,
    };
    resolve_value(expr, expectation, cx)
}

pub(super) fn expected_or_failed(supply: Option<&ResolvedType>) -> Expectation<'_> {
    supply.map_or(Expectation::Failed, Expectation::Value)
}

/// 値の型を照合しない位置で、リテラルなどの手掛かりとしてだけ渡す期待型です。
///
/// 省略した構築子は期待型との不一致を自分で示すので、別の型は渡しません。
pub(super) fn hint_or_failed<'t>(
    value: &Expression,
    hint: Option<&'t ResolvedType>,
    globals: &ResolvedGlobals,
) -> Expectation<'t> {
    expected_or_failed(
        hint.filter(|ty| !super::tagged_unions::names_another_enum(value, ty, globals)),
    )
}

pub(super) fn check_without_array_context(expression: &Expression, cx: &mut TypingContext<'_>) {
    if let Expression::ArrayLiteral { elements, .. } = expression {
        for element in elements {
            check_without_array_context(element, cx);
        }
    } else {
        resolve_value(expression, Expectation::Failed, cx);
    }
}

struct StrBytesArgument<'a> {
    argument: Span,
    amp: Span,
    access: ReferenceAccess,
    place: &'a Expression,
    object: &'a Expression,
    object_type: ResolvedType,
}

enum BytesArgument<'a> {
    Str(StrBytesArgument<'a>),
    Member(TypedMember<'a>),
}

fn type_bytes_argument<'a>(
    argument: &'a Expression,
    declared: Option<&ParameterType>,
    cx: &mut TypingContext<'_>,
) -> Option<BytesArgument<'a>> {
    let Expression::ReferenceArgument {
        token,
        access,
        place,
    } = argument
    else {
        return None;
    };
    let diagnostics_before = cx.diagnostics.len();
    let coverage_before = cx.matches.coverage_diagnostics.len();
    let typed = type_bytes_object(slice_parts(place).0, cx)?;
    if matches!(typed.object_type, ResolvedType::Str | ResolvedType::StrView)
        || cx.globals.is_owned_string(&typed.object_type)
    {
        return Some(BytesArgument::Str(StrBytesArgument {
            argument: argument.span(),
            amp: token.span,
            access: *access,
            place,
            object: typed.object,
            object_type: typed.object_type,
        }));
    }
    if declared.is_some_and(|parameter| {
        matches!(parameter.ty, ResolvedType::Function { .. })
            || (!parameter.ty.contains_unknown()
                && parameter.passing != ParameterPassing::Reference(*access))
    }) {
        // 診断を取り消しても、推論で基の式を再検査しないように型は残す。
        cx.diagnostics.truncate(diagnostics_before);
        cx.matches.coverage_diagnostics.truncate(coverage_before);
    }
    Some(BytesArgument::Member(typed))
}

fn reject_text_reference(argument: &Expression, cx: &mut TypingContext<'_>) -> bool {
    if let Expression::ReferenceArgument { place, token, .. } = argument
        && matches!(place.as_ref(), Expression::Identifier(name)
            if cx.scopes.resolved_binding_type(&name.value) == Some(&ResolvedType::StrView))
    {
        cx.report("a borrowed string cannot be referenced".into(), token.span);
        return true;
    }
    false
}

fn coerce_strview_value_argument(actual: &mut ResolvedType, expected: &ResolvedType) {
    if *actual == ResolvedType::Str && *expected == ResolvedType::StrView {
        *actual = ResolvedType::StrView;
    }
}

fn type_strview_argument(
    argument: &Expression,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    if let Expression::ReferenceArgument {
        token,
        access,
        place,
    } = argument
    {
        if cx.globals.string.is_none()
            || matches!(place.as_ref(), Expression::Identifier(name)
                if !cx.scopes.resolved_binding_type(&name.value).is_some_and(|ty| cx.globals.is_owned_string(ty)))
        {
            return text_operand(argument, cx);
        }
        let ty = if yields_omitted(place, cx.globals) {
            if !has_no_independent_error(place, cx) {
                return None;
            }
            ResolvedType::Unknown
        } else {
            operand_type(place, None, cx)?
        };
        if cx.globals.is_owned_string(&ty) {
            if cx.references.place_path(place).is_none() {
                cx.report(
                    "bind the `string.String` to a variable before borrowing it".into(),
                    place.span(),
                );
                return None;
            }
            if *access != ReferenceAccess::Shared {
                cx.report(
                    "borrow a `string.String` with `&` for a `strview` parameter".into(),
                    argument.span(),
                );
                return None;
            }
            let (_, mut reference) =
                reference_place(token.span, *access, place, false, Some(ty), cx)?;
            reference.ty = ResolvedType::StrView;
            reference.kind = ReferenceArgumentKind::OwnedStringView;
            cx.references
                .arguments
                .push((argument.span(), argument.span(), reference));
            return Some(ResolvedType::StrView);
        }
        cx.report(
            "references are only allowed as call arguments".into(),
            token.span,
        );
        return None;
    }
    // 省略した構築子は、期待型がなければ型を決められない。ほかの式は、借用できる文字列かどうかを先に見る。
    let mut actual = if yields_omitted(argument, cx.globals) {
        operand_type(argument, Some(&ResolvedType::StrView), cx)?
    } else {
        text_operand(argument, cx)?
    };
    if cx.globals.is_owned_string(&actual) {
        cx.report(
            "borrow a `string.String` with `&` for a `strview` parameter".into(),
            argument.span(),
        );
        return None;
    }
    coerce_strview_value_argument(&mut actual, &ResolvedType::StrView);
    Some(actual)
}

pub(super) fn type_argument(
    argument: &Expression,
    declared: Option<&ParameterType>,
    generic_call: bool,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    if reject_text_reference(argument, cx) {
        return None;
    }
    if declared
        .is_some_and(|p| p.ty == ResolvedType::StrView && p.passing == ParameterPassing::Value)
    {
        return type_strview_argument(argument, cx);
    }
    let typed_bytes_member = match type_bytes_argument(argument, declared, cx) {
        Some(BytesArgument::Str(bytes)) => {
            let lent = type_str_bytes_argument(bytes, declared, display_type, cx);
            // 拒否された呼び出しに残した仮のスライス型は、実引数の型と比べるためのものではない。
            let position_only = declared.is_some_and(|parameter| {
                matches!(parameter.ty, ResolvedType::Slice { .. })
                    && parameter.ty.contains_unknown()
            });
            return lent.filter(|_| !position_only);
        }
        Some(BytesArgument::Member(typed)) => Some(typed),
        None => None,
    };
    if let Some(parameter) = declared
        && matches!(parameter.ty, ResolvedType::Function { .. })
    {
        return super::closure_typing::type_callable_argument(argument, &parameter.ty, cx);
    }
    if declared.is_some_and(|parameter| parameter.ty.contains_unknown()) {
        match argument {
            Expression::ReferenceArgument {
                token,
                access,
                place,
            } if declared.is_some_and(|p| matches!(p.ty, ResolvedType::Slice { .. })) => {
                let typed = typed_bytes_member
                    .map(|typed| typed.type_member(slice_parts(place).0.span(), cx));
                let typed = typed.map(|result| known_type(&result));
                if typed != Some(None) {
                    lent_slice_type(token.span, *access, place, typed.flatten(), cx);
                }
            }
            Expression::ReferenceArgument { place, .. } => {
                if matches!(place.as_ref(), Expression::Identifier(name)
                    if matches!(cx.scopes.resolved_binding_type(&name.value), Some(ResolvedType::Slice { .. })))
                {
                    slice_place_type(place, cx);
                } else if let Some(typed) = typed_bytes_member {
                    let (base, range) = slice_parts(place);
                    typed.type_member(base.span(), cx);
                    if let Some(range) = range {
                        report_subslice_as_value(range, cx);
                    }
                } else {
                    resolve_value(place, Expectation::Failed, cx);
                }
            }
            Expression::ArrayLiteral { .. } if generic_call => {
                check_without_array_context(argument, cx);
            }
            _ => {
                resolve_value(argument, Expectation::Failed, cx);
            }
        }
        return None;
    }
    match (declared.map(|parameter| parameter.passing), argument) {
        (Some(passing), Expression::ReferenceArgument { access, .. })
            if passing != ParameterPassing::Reference(*access) =>
        {
            report_passing_mismatch(passing, argument.span(), cx);
            None
        }
        (Some(ParameterPassing::Reference(_)), expression)
            if !matches!(expression, Expression::ReferenceArgument { .. }) =>
        {
            let supply = declared.map(|parameter| &parameter.ty);
            if check_unborrowed_argument(argument, supply, cx) {
                report_missing_reference(argument, cx);
            }
            None
        }
        (_, Expression::ReferenceArgument { token, place, .. })
            if declared
                .is_some_and(|p| call_inference::yields_omitted_of(place, &p.ty, cx.globals)) =>
        {
            operand_type(place, declared.map(|parameter| &parameter.ty), cx);
            report_not_a_place(token.span, cx);
            None
        }
        (
            _,
            Expression::ReferenceArgument {
                token,
                access,
                place,
            },
        ) => {
            let typed = match typed_bytes_member {
                Some(typed) => Some(known_type(
                    &typed.type_member(slice_parts(place).0.span(), cx),
                )?),
                None => None,
            };
            if let Some(ParameterType {
                ty: destination @ ResolvedType::Slice { .. },
                ..
            }) = declared
            {
                type_slice_argument(
                    argument.span(),
                    token.span,
                    *access,
                    place,
                    destination,
                    typed,
                    cx,
                )
            } else {
                type_reference_argument(argument.span(), token.span, *access, place, typed, cx)
            }
        }
        _ => {
            let expectation = expected_or_failed(declared.map(|parameter| &parameter.ty));
            let ty = resolve_value(argument, expectation, cx)?;
            cx.array_literal_values.record_listed(argument, &ty);
            Some(ty)
        }
    }
}

fn report_passing_mismatch(passing: ParameterPassing, span: Span, cx: &mut TypingContext<'_>) {
    let message = match passing {
        ParameterPassing::Value => "reference argument cannot be passed to a value parameter",
        ParameterPassing::Reference(_) => "reference argument access does not match the parameter",
    };
    cx.report(message.to_string(), span);
}

/// 参照の仮引数へ `&` なしで渡した実引数を検査し、`&` の不足を示すべきなら真を返します。
fn check_unborrowed_argument(
    argument: &Expression,
    supply: Option<&ResolvedType>,
    cx: &mut TypingContext<'_>,
) -> bool {
    let unrelated =
        supply.is_some_and(|ty| super::tagged_unions::names_another_enum(argument, ty, cx.globals));
    if !unrelated {
        return operand_type(argument, supply, cx).is_some();
    }
    // 省略した構築子は別の型からは型を決められないが、`&` の不足はその型によらない。
    has_no_independent_error(argument, cx)
}

/// 型の決まらない式を検査し、型によらない誤りがなければ真を返します。
fn has_no_independent_error(expression: &Expression, cx: &mut TypingContext<'_>) -> bool {
    let errors_before = cx.diagnostics.len();
    resolve_value(expression, Expectation::Failed, cx);
    cx.diagnostics.len() == errors_before
}

fn report_not_a_place(amp: Span, cx: &mut TypingContext<'_>) {
    cx.report("reference argument requires a place".to_string(), amp);
}

fn report_missing_reference(argument: &Expression, cx: &mut TypingContext<'_>) {
    cx.report(
        "reference parameter requires an explicit reference argument with matching access"
            .to_string(),
        argument.span(),
    );
}

fn slice_place_type(place: &Expression, cx: &mut TypingContext<'_>) -> Option<ResolvedType> {
    if let Expression::Identifier(name) = place
        && matches!(
            cx.scopes.resolved_binding_type(&name.value),
            Some(ResolvedType::Slice { .. })
        )
    {
        cx.references.record_use(name, cx.scopes);
        cx.defer_names.record_local(name, cx.scopes);
        return cx.scopes.resolve(name, cx.diagnostics);
    }
    operand_type(place, None, cx)
}

type SliceRange<'a> = (&'a Expression, &'a Expression, Span);

fn slice_parts(place: &Expression) -> (&Expression, Option<SliceRange<'_>>) {
    match place {
        Expression::SliceAccess {
            array,
            start,
            end,
            range,
            ..
        } => (array, Some((start, end, *range))),
        _ => (place, None),
    }
}

fn report_subslice_as_value((start, end, range): SliceRange<'_>, cx: &mut TypingContext<'_>) {
    type_subslice_end(start, cx);
    type_subslice_end(end, cx);
    cx.report(
        "subslice ranges are only allowed in slice arguments".to_string(),
        range,
    );
}

fn type_str_bytes_argument(
    bytes: StrBytesArgument<'_>,
    declared: Option<&ParameterType>,
    show_expected: impl FnOnce(&ResolvedType, &ResolvedGlobals) -> String,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    let StrBytesArgument {
        argument,
        amp,
        access,
        place,
        object,
        object_type,
    } = bytes;
    let owned = cx.globals.is_owned_string(&object_type);
    if cx.references.place_path(object).is_none() {
        cx.report(
            if owned {
                "bind the `string.String` to a variable before borrowing its bytes"
            } else {
                "bind the `str` to a variable before borrowing its bytes"
            }
            .to_string(),
            argument,
        );
        return None;
    }
    if access == ReferenceAccess::Mutable {
        let ty = cx.show(&object_type);
        cx.report(
            format!("the bytes of a `{ty}` cannot be modified"),
            argument,
        );
        return None;
    }
    let ty = ResolvedType::Slice {
        element: Box::new(ResolvedType::Int {
            width: IntWidth::W8,
            signed: false,
        }),
        access,
    };
    if let Some(destination) = declared
        && !destination.ty.contains_unknown()
        && destination.ty != ty
    {
        let message = if let ResolvedType::Slice {
            element,
            access: ReferenceAccess::Mutable,
        } = &destination.ty
            && let ResolvedType::Slice { element: bytes, .. } = &ty
            && element == bytes
        {
            "reference argument access does not match the parameter".to_string()
        } else {
            let expected = show_expected(&destination.ty, cx.globals);
            format!("expected `{expected}`, found `&[u8]`")
        };
        cx.report(message, argument);
        return None;
    }
    let (_, mut reference) =
        reference_place(amp, access, object, true, Some(object_type.clone()), cx)?;
    let (view, range) = slice_parts(place);
    reference.kind = if let Some((start, end, range)) = range {
        let (start_type, end_type) = (type_subslice_end(start, cx), type_subslice_end(end, cx));
        let (start_type, end_type) = (start_type?, end_type?);
        if !check_subslice_bounds(start, end, range, None, cx) {
            return None;
        }
        if owned {
            record_known_expression(start.span(), &start_type, cx);
            record_known_expression(end.span(), &end_type, cx);
        }
        cx.evaluation.subslices.push((
            argument,
            super::evaluation::SubsliceCandidate {
                access,
                base: TypedOperand {
                    span: object.span(),
                    ty: if owned {
                        ResolvedType::Str
                    } else {
                        object_type
                    },
                },
                start: TypedOperand {
                    span: start.span(),
                    ty: start_type,
                },
                end: TypedOperand {
                    span: end.span(),
                    ty: end_type,
                },
            },
        ));
        ReferenceArgumentKind::Subslice {
            source: if owned {
                crate::types::SubsliceSource::OwnedStringBytes
            } else {
                crate::types::SubsliceSource::StrBytes
            },
        }
    } else if owned {
        ReferenceArgumentKind::OwnedStringBytes
    } else {
        ReferenceArgumentKind::StrBytes
    };
    reference.ty = ty.clone();
    cx.strings.byte_views.push(view.span());
    cx.references
        .arguments
        .push((argument, argument, reference));
    super::record_used_type(cx.used_types, &ty);
    Some(ty)
}

/// 貸し出すスライスの型を、要素型の決まっていない仮引数のために求めます。
/// 型引数が決まった後は `type_slice_argument` が範囲と競合を検査します。
fn lent_slice_type(
    amp: Span,
    access: ReferenceAccess,
    place: &Expression,
    typed: Option<ResolvedType>,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    let (base, range) = slice_parts(place);
    let source = reference_place(amp, access, base, true, typed, cx);
    let ends =
        range.map(|(start, end, _)| (type_subslice_end(start, cx), type_subslice_end(end, cx)));
    let (source, _) = source?;
    let argument = Span::new(amp.start, place.span().end);
    let element = lent_element(&source, argument, cx)?;
    if let Some((start, end)) = ends {
        start.and(end)?;
    }
    Some(ResolvedType::Slice { element, access })
}

fn lent_element(
    source: &ResolvedType,
    argument: Span,
    cx: &mut TypingContext<'_>,
) -> Option<Box<ResolvedType>> {
    if let ResolvedType::Array { element, .. } | ResolvedType::Slice { element, .. } = source {
        return Some(element.clone());
    }
    let element = cx.globals.buffer_element(source).map(Box::new);
    if element.is_none() {
        cx.report(
            "slice argument requires an array place or slice parameter".to_string(),
            argument,
        );
    }
    element
}

fn type_slice_argument(
    argument: Span,
    amp: Span,
    access: ReferenceAccess,
    place: &Expression,
    destination: &ResolvedType,
    typed: Option<ResolvedType>,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    let ResolvedType::Slice {
        element: expected_element,
        access: expected_access,
    } = destination
    else {
        unreachable!("slice argument requires a slice destination");
    };
    assert_eq!(access, *expected_access);
    let (base, range) = slice_parts(place);
    let source = reference_place(amp, access, base, true, typed, cx);
    let lent_buffer = source
        .as_ref()
        .map(|(ty, _)| ty.clone())
        .filter(|ty| cx.globals.buffer_element(ty).is_some());
    let ends =
        range.map(|(start, end, _)| (type_subslice_end(start, cx), type_subslice_end(end, cx)));
    let (source, mut reference) = source?;
    let source_type = source.clone();
    let subslice_source = match &source {
        ResolvedType::Array { length, .. } => {
            Some(crate::types::SubsliceSource::Array { length: *length })
        }
        ResolvedType::Slice { access, .. } => {
            Some(crate::types::SubsliceSource::Slice { access: *access })
        }
        _ if lent_buffer.is_some() => Some(crate::types::SubsliceSource::Buffer),
        _ => None,
    };
    let element = lent_element(&source, argument, cx)?;
    let kind = match source {
        ResolvedType::Array { length, .. } => ReferenceArgumentKind::ArraySlice { length },
        ResolvedType::Slice {
            access: source_access,
            ..
        } if source_access == access => ReferenceArgumentKind::ForwardedSlice,
        ResolvedType::Slice {
            access: source_access,
            ..
        } => {
            assert_eq!(source_access, ReferenceAccess::Mutable);
            assert_eq!(access, ReferenceAccess::Shared);
            ReferenceArgumentKind::SharedSliceReborrow
        }
        _ => ReferenceArgumentKind::BufferSlice,
    };
    if *element != **expected_element {
        cx.report(
            format!(
                "expected `{}`, found `{}`",
                cx.show(destination),
                cx.show(&ResolvedType::Slice { element, access })
            ),
            argument,
        );
        return None;
    }
    let kind = if let Some((start, end, range)) = range {
        let (start_type, end_type) = ends.expect("range endpoints have been checked");
        let (start_type, end_type) = (start_type?, end_type?);
        let length = match kind {
            ReferenceArgumentKind::ArraySlice { length } => Some(length),
            _ => None,
        };
        if !check_subslice_bounds(start, end, range, length, cx) {
            return None;
        }
        cx.evaluation.subslices.push((
            argument,
            super::evaluation::SubsliceCandidate {
                access,
                base: TypedOperand {
                    span: base.span(),
                    ty: source_type,
                },
                start: TypedOperand {
                    span: start.span(),
                    ty: start_type,
                },
                end: TypedOperand {
                    span: end.span(),
                    ty: end_type,
                },
            },
        ));
        ReferenceArgumentKind::Subslice {
            source: subslice_source.expect("slice source is checked"),
        }
    } else {
        if kind == ReferenceArgumentKind::BufferSlice {
            reference.anchors.push(PlaceAnchor {
                access: base.span(),
                ty: source_type,
            });
        }
        kind
    };
    if let Some(ty) = &lent_buffer {
        super::allocator::record_buffer_access(argument, base, ty, BufferAccess::Range, cx);
    }
    let ty = destination.clone();
    reference.ty = ty.clone();
    reference.kind = kind;
    cx.references
        .arguments
        .push((argument, argument, reference));
    super::record_used_type(cx.used_types, &ty);
    Some(ty)
}

fn type_subslice_end(expression: &Expression, cx: &mut TypingContext<'_>) -> Option<ResolvedType> {
    match operand_type(expression, None, cx) {
        Some(ty) if ty.is_integer() => Some(ty),
        Some(ty) => {
            cx.report(
                format!("a subslice endpoint does not accept `{}`", cx.show(&ty)),
                expression.span(),
            );
            None
        }
        None => None,
    }
}

fn check_subslice_bounds(
    start: &Expression,
    end: &Expression,
    range: Span,
    length: Option<u64>,
    cx: &mut TypingContext<'_>,
) -> bool {
    let mut valid = true;
    let start_value = eval_integer_const(start);
    let end_value = eval_integer_const(end);
    for (expression, value) in [(start, start_value), (end, end_value)] {
        if let Some(value) = value {
            if value < 0 {
                cx.report(
                    format!("subslice endpoint `{value}` cannot be negative"),
                    expression.span(),
                );
                valid = false;
            } else if let Some(length) = length
                && value > i128::from(length)
            {
                cx.report(
                    format!(
                        "subslice endpoint `{value}` is out of range for array of length {length}"
                    ),
                    expression.span(),
                );
                valid = false;
            }
        }
    }
    if let (Some(start), Some(end)) = (start_value, end_value)
        && start > end
    {
        cx.report(
            format!("subslice start `{start}` exceeds end `{end}`"),
            range,
        );
        valid = false;
    }
    valid
}

fn type_reference_argument(
    argument: Span,
    amp: Span,
    access: ReferenceAccess,
    place: &Expression,
    typed: Option<ResolvedType>,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    let (ty, reference) = argument_place(amp, access, place, typed, cx)?;
    cx.references
        .arguments
        .push((argument, argument, reference));
    Some(ty)
}

/// 型引数が決まる前の仮引数に借用を渡すときの、実引数の型を返します。
fn borrowed_type(
    parameter: &ResolvedType,
    amp: Span,
    access: ReferenceAccess,
    place: &Expression,
    typed: Option<ResolvedType>,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    if matches!(parameter, ResolvedType::Slice { .. }) {
        return lent_slice_type(amp, access, place, typed, cx);
    }
    argument_place(amp, access, place, typed, cx).map(|(ty, _)| ty)
}

fn argument_place(
    amp: Span,
    access: ReferenceAccess,
    place: &Expression,
    typed: Option<ResolvedType>,
    cx: &mut TypingContext<'_>,
) -> Option<(ResolvedType, ReferenceArgument)> {
    let Some(ty) = typed else {
        return type_reference_place(amp, access, place, cx);
    };
    if let Some(range) = slice_parts(place).1 {
        report_subslice_as_value(range, cx);
    }
    reference_place(amp, access, place, false, Some(ty), cx)
}

pub(super) fn type_reference_place(
    amp: Span,
    access: ReferenceAccess,
    place: &Expression,
    cx: &mut TypingContext<'_>,
) -> Option<(ResolvedType, ReferenceArgument)> {
    reference_place(amp, access, place, false, None, cx)
}

pub(super) fn check_iterator_receiver(
    expression: &Expression,
    ty: &ResolvedType,
    cx: &mut TypingContext<'_>,
) -> Option<super::iterator_for::Receiver> {
    if let AssignTarget::Place { root, .. } = assignment_place(expression)
        && cx.scopes.binding_origin(&root.value).is_some()
    {
        let (_, reference) = reference_place(
            expression.span(),
            ReferenceAccess::Mutable,
            expression,
            false,
            Some(ty.clone()),
            cx,
        )?;
        return Some(super::iterator_for::Receiver::Place(reference));
    }
    Some(super::iterator_for::Receiver::Owned)
}

fn reference_place(
    amp: Span,
    access: ReferenceAccess,
    place: &Expression,
    allow_slice: bool,
    typed: Option<ResolvedType>,
    cx: &mut TypingContext<'_>,
) -> Option<(ResolvedType, ReferenceArgument)> {
    if super::const_eval::runtime::reject_place(place, "borrow", cx) {
        return None;
    }
    let AssignTarget::Place { root, part } = assignment_place(place) else {
        let ty = match typed {
            None if allow_slice && matches!(place, Expression::ArrayLiteral { .. }) => {
                check_without_array_context(place, cx);
                None
            }
            // 場所でないことを必ず診断するので、省略した構築子に型を求めない。
            None => resolve_value(place, Expectation::Failed, cx),
            typed => typed,
        };
        if allow_slice
            && let Some(ty) = &ty
            && cx.globals.buffer_element(ty).is_some()
        {
            let access = BufferAccess::Range;
            super::allocator::record_buffer_access(place.span(), place, ty, access, cx);
            return None;
        }
        report_not_a_place(amp, cx);
        return None;
    };
    let ty = typed.or_else(|| {
        if allow_slice || access == ReferenceAccess::Mutable {
            slice_place_type(place, cx)
        } else {
            operand_type(place, None, cx)
        }
    })?;
    if let Some(access) = super::owned_string::external_access(place, cx) {
        cx.report(
            format!(
                "reference argument requires a place; the {} of a `string.String` is not a place",
                access.quantity()
            ),
            amp,
        );
        return None;
    }
    if is_slice_length(place, cx) {
        cx.report(
            "reference argument requires a place; slice length is not a place".to_string(),
            amp,
        );
        return None;
    }
    if let Some((quantity, _)) = super::allocator::read_only_quantity(place, cx) {
        cx.report(
            format!("reference argument requires a place; the {quantity} is not a place"),
            amp,
        );
        return None;
    }
    if contains_str_projection(place, cx) {
        let ty = projected_text_type(place, cx);
        cx.report(
            format!("reference argument requires a place; `{ty}` bytes and length are not places"),
            amp,
        );
        return None;
    }
    if access == ReferenceAccess::Mutable
        && !check_place_update(root, part, place.span(), PlaceUpdate::MutableReference, cx)
    {
        return None;
    }
    if !allow_slice && matches!(ty, ResolvedType::Slice { .. }) {
        cx.report(
            "a slice parameter can only be borrowed as a slice argument".to_string(),
            amp,
        );
        return None;
    }
    let path = cx.references.place_path(place)?;
    let reference = ReferenceArgument {
        ty: ty.clone(),
        access,
        path,
        anchors: place_anchors(place, root, cx, true),
        kind: ReferenceArgumentKind::Address,
    };
    super::record_used_type(cx.used_types, &ty);
    Some((ty, reference))
}

fn is_slice_length(expression: &Expression, cx: &TypingContext<'_>) -> bool {
    matches!(expression, Expression::MemberAccess { object, member, .. }
        if member.value == "len" && matches!(object.as_ref(), Expression::Identifier(name)
            if matches!(cx.scopes.resolved_binding_type(&name.value), Some(ResolvedType::Slice { .. }))))
}

/// `strview` は保存できないので、根の名前が借用文字列でなければ射影元は `str` に決まる。
fn projected_text_type(place: &Expression, cx: &TypingContext<'_>) -> &'static str {
    match place {
        Expression::MemberAccess { object: base, .. }
        | Expression::IndexAccess { array: base, .. } => projected_text_type(base, cx),
        _ if borrowed_name(place, cx) => "strview",
        _ => "str",
    }
}

fn contains_str_projection(expression: &Expression, cx: &TypingContext<'_>) -> bool {
    if cx.strings.index_at(expression.span()).is_some() || cx.strings.is_length(expression.span()) {
        return true;
    }
    match expression {
        Expression::MemberAccess { object, .. } => contains_str_projection(object, cx),
        Expression::IndexAccess { array, .. } => contains_str_projection(array, cx),
        _ => false,
    }
}

/// 呼び出しの型を決めます。
///
/// 実引数へは対応する仮引数の型を期待型として供給します。呼び出し先が引けなくても実引数は
/// 走査します。実引数の誤りは呼び出し先が何であるかと独立しているためです。
enum MethodLookup {
    Selected {
        selection: MethodSelection,
        signature: FunctionSignature,
    },
    Missing,
    Invalid,
}

fn type_method_call(
    call: Span,
    receiver: &Expression,
    name: &Identifier,
    arguments: &[Expression],
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let instance_target = if let Some(instance) = cx.instance_typing {
        let Some(target) = instance.resolutions.get(&call).and_then(|resolution| {
            resolution.target(Some(instance.key), &name.value, Some(cx.globals))
        }) else {
            return TypeResult::Poisoned;
        };
        Some(target)
    } else {
        None
    };
    if let Some(ty) = slice_place_type(receiver, cx).filter(|ty| !ty.contains_unknown()) {
        let lookup = match instance_target {
            Some(target) => MethodLookup::Selected {
                selection: MethodSelection::Direct(target),
                signature: cx.globals.signatures[target.0].clone(),
            },
            None => resolve_method_callee(&ty, name, cx),
        };
        match lookup {
            MethodLookup::Selected {
                selection,
                signature,
            } => {
                let target = selection.direct_target();
                let expected = signature.params.len() - 1;
                if expected != arguments.len() {
                    cx.report(
                        format!(
                            "`{}` takes {expected} argument(s) but {} were supplied",
                            name.value,
                            arguments.len()
                        ),
                        name.token.span,
                    );
                }
                let result = check_call_arguments(
                    call,
                    target,
                    Some(&signature),
                    Some((receiver, ty)),
                    arguments,
                    false,
                    cx,
                );
                let arguments_valid = matches!(result, TypeResult::Known(_));
                if arguments_valid && let Some(target) = target {
                    cx.call_functions.direct_targets.insert(call, target);
                }
                cx.call_functions.methods.insert(
                    call,
                    MethodResolution {
                        selection,
                        arguments_valid,
                    },
                );
                return result;
            }
            MethodLookup::Missing => report_missing_method(receiver, name, &ty, cx),
            MethodLookup::Invalid => {}
        }
    }
    cx.call_functions.methods.insert(
        call,
        MethodResolution {
            selection: MethodSelection::Failed,
            arguments_valid: false,
        },
    );
    check_call_arguments(call, None, None, None, arguments, false, cx)
}

fn report_missing_method(
    receiver: &Expression,
    name: &Identifier,
    ty: &ResolvedType,
    cx: &mut TypingContext<'_>,
) {
    let member = Expression::member_access_span(receiver, name);
    if let ResolvedType::Struct(id) = ty
        && let Some(field_type) = type_struct_field(member, receiver, *id, name, cx)
    {
        report_not_callable(Some(field_type), member, cx);
        return;
    }
    let mut message = format!("`{}` has no method `{}`", cx.show(ty), name.value);
    if !matches!(ty, ResolvedType::OpaqueParameter { .. })
        && cx.globals.depends_on_type_parameter(ty)
    {
        message.push_str(": receiver type depends on a type parameter");
    }
    cx.report(message, name.token.span);
}

fn resolve_method_callee(
    ty: &ResolvedType,
    name: &Identifier,
    cx: &mut TypingContext<'_>,
) -> MethodLookup {
    use super::traits::TypeFunctionReceiver;

    let globals = cx.globals;
    let inherent = globals
        .traits
        .type_functions
        .by_type
        .get(ty)
        .and_then(|methods| methods.get(&name.value))
        .map(|&target| {
            let signature = &globals.signatures[target.0];
            let receiver = TypeFunctionReceiver::classify(ty, signature);
            (target, signature, receiver)
        });
    if let Some((target, signature, receiver)) = inherent
        && receiver != TypeFunctionReceiver::Receiverless
    {
        if !check_type_function_visibility(ty, (&name.value, name.token.span), target, cx) {
            return MethodLookup::Invalid;
        }
        if receiver != TypeFunctionReceiver::Receiver {
            return MethodLookup::Invalid;
        }
        return MethodLookup::Selected {
            selection: MethodSelection::Direct(target),
            signature: signature.clone(),
        };
    }
    let Some(candidates) = globals.trait_methods(cx.current_module, ty, &name.value) else {
        return MethodLookup::Invalid;
    };
    match candidates.as_slice() {
        [] => MethodLookup::Missing,
        [candidate] => {
            let signature = candidate.signature.substitute(ty);
            let selection = if let ResolvedType::OpaqueParameter { declaration, index } = ty {
                MethodSelection::BoundTrait {
                    trait_id: candidate.trait_id,
                    declaration: *declaration,
                    index: *index,
                    signature: signature.clone(),
                }
            } else {
                let Some(target) = globals
                    .traits
                    .lookup(candidate.trait_id, ty)
                    .and_then(|implementation| implementation.functions.get(&name.value).copied())
                else {
                    return MethodLookup::Invalid;
                };
                if globals.signatures[target.0] != signature {
                    return MethodLookup::Invalid;
                }
                MethodSelection::Direct(target)
            };
            MethodLookup::Selected {
                selection,
                signature,
            }
        }
        _ => {
            let mut qualified: Vec<_> = candidates
                .iter()
                .map(|candidate| {
                    let module = method_module_name(candidate.module, globals);
                    let name = globals.traits.name(candidate.trait_id);
                    format!("`{module}.{name}`")
                })
                .collect();
            qualified.sort_unstable();
            cx.report(
                format!(
                    "method `{}` is ambiguous for `{}`: {}",
                    name.value,
                    cx.show(ty),
                    qualified.join(", ")
                ),
                name.token.span,
            );
            MethodLookup::Invalid
        }
    }
}

fn method_module_name(module: ModuleId, globals: &ResolvedGlobals) -> String {
    if module == ModuleId(0) {
        "<root>".to_owned()
    } else {
        display_module_path(module, globals)
    }
}

pub(super) fn check_type_function_visibility(
    ty: &ResolvedType,
    member: (&str, Span),
    target: FunctionId,
    cx: &mut TypingContext<'_>,
) -> bool {
    let globals = cx.globals;
    let module = super::traits::declaring_module(ty, globals)
        .expect("type functions belong to a named type");
    if module == cx.current_module || globals.is_function_public(target) {
        return true;
    }
    report_private_function(member, &method_module_name(module, globals), cx);
    false
}

fn type_direct_value_call_chain(
    mut expression: &Expression,
    cx: &mut TypingContext<'_>,
) -> Option<TypeResult> {
    if matches!(cx.owner, TypingOwner::Constant { .. }) {
        return None;
    }
    let mut calls = Vec::new();
    let globals = cx.globals;
    while let Expression::Call {
        function,
        type_arguments: None,
        arguments,
        ..
    } = expression
    {
        let ([argument @ Expression::Call { .. }], Expression::Identifier(name)) =
            (arguments.as_slice(), function.as_ref())
        else {
            break;
        };
        if cx.scopes.binding_kind(&name.value).is_some() {
            break;
        }
        let GlobalLookup::Found((id, signature)) =
            globals.lookup_module_function(cx.current_module, &name.value)
        else {
            break;
        };
        let [parameter] = signature.params.as_slice() else {
            break;
        };
        if parameter.passing != ParameterPassing::Value
            || parameter.ty.contains_unknown()
            || matches!(parameter.ty, ResolvedType::Function { .. })
            || !globals.function_type_parameters(id).is_empty()
        {
            break;
        }
        let site = expression.span();
        cx.defer_names.record_function(name);
        if !globals.source_types.parameters.is_empty() {
            cx.call_functions.direct_targets.insert(site, id);
        }
        calls.push((site, id, signature, argument.span()));
        expression = argument;
    }
    let (_, _, inner_signature, _) = calls.last()?;
    let mut result = type_expression(
        expression,
        Expectation::Value(&inner_signature.params[0].ty),
        cx,
    );
    let mut calls = calls.into_iter().rev().peekable();
    while let Some((site, id, signature, operand)) = calls.next() {
        let expected = &signature.params[0].ty;
        let Some(mut actual) = resolve_typed_value(result, Expectation::Value(expected), cx) else {
            return Some(TypeResult::Poisoned);
        };
        if *expected == ResolvedType::StrView && cx.globals.is_owned_string(&actual) {
            cx.report(
                "borrow a `string.String` with `&` for a `strview` parameter".into(),
                operand,
            );
            return Some(TypeResult::Poisoned);
        }
        coerce_strview_value_argument(&mut actual, expected);
        if &actual != expected {
            let expected = cx.show(expected);
            let found = cx.show(&actual);
            cx.report(format!("expected `{expected}`, found `{found}`"), operand);
            return Some(TypeResult::Poisoned);
        }
        result = finish_typed_call(
            site,
            Some(id),
            signature,
            vec![CallOperand::Value(TypedOperand {
                span: operand,
                ty: actual,
            })],
            cx,
        );
        if calls.peek().is_some()
            && let TypeResult::Known(ty) = &result
        {
            record_known_expression(site, ty, cx);
        }
    }
    Some(result)
}

fn type_call(
    call: Span,
    function: &Expression,
    arguments: &[Expression],
    type_arguments: Option<&crate::ast::CallTypeArguments>,
    expectation: Expectation<'_>,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    if let Expression::Identifier(name) = function
        && let Some(signature @ ResolvedType::Function { .. }) =
            cx.scopes.resolved_binding_type(&name.value).cloned()
    {
        return super::closure_typing::type_indirect_call(
            call,
            name,
            arguments,
            type_arguments,
            signature,
            cx,
        );
    }
    let (callee_func_id, signature) = match function {
        Expression::Identifier(name) => match resolve_callee(
            name,
            arguments.len(),
            type_arguments.map(|args| args.span),
            cx,
        ) {
            Callee::Function(id, signature) => {
                cx.defer_names.record_function(name);
                (Some(id), Some(signature))
            }
            Callee::Wrapping(op) => {
                return type_integer_call(
                    call,
                    name,
                    IntegerBuiltin::Wrapping(op),
                    arguments,
                    expectation,
                    cx,
                );
            }
            Callee::Saturating(op) => {
                return type_integer_call(
                    call,
                    name,
                    IntegerBuiltin::Saturating(op),
                    arguments,
                    expectation,
                    cx,
                );
            }
            Callee::Checked {
                operation,
                standard_module,
                helper_module,
            } => {
                return type_checked_operation(
                    call,
                    operation,
                    arguments,
                    expectation,
                    standard_module,
                    helper_module,
                    cx,
                );
            }
            Callee::Format { .. } => unreachable!("format calls require a module"),
            Callee::Unresolved => (None, None),
        },
        Expression::QualifiedName { module, name } => {
            // 修飾された呼び出しは局所変数に隠されないので、deferの名前として記録しない。
            match resolve_qualified_callee(call, module, name, arguments.len(), cx) {
                Callee::Function(id, signature) => (Some(id), Some(signature)),
                Callee::Format { kind, entry } => {
                    return type_format_call(call, kind, entry, arguments, cx);
                }
                Callee::Wrapping(_) | Callee::Saturating(_) | Callee::Checked { .. } => {
                    unreachable!("qualified callee never resolves to a built-in operation")
                }
                Callee::Unresolved => (None, None),
            }
        }
        Expression::TraitFunction {
            trait_ref,
            type_arguments,
            name,
            ..
        } => return type_trait_call(call, trait_ref, name, type_arguments, arguments, cx),
        Expression::AssociatedFunction {
            function_declaration,
            module,
            type_name,
            name,
            ..
        } => {
            let target = resolve_associated_callee(
                *function_declaration,
                module.as_ref(),
                type_name,
                name,
                arguments.len(),
                cx,
            );
            let signature = target.map(|id| &cx.globals.signatures[id.0]);
            let result = check_call_arguments(call, target, signature, None, arguments, false, cx);
            if matches!(result, TypeResult::Known(_))
                && let Some(target) = target
            {
                cx.call_functions.direct_targets.insert(call, target);
            }
            return result;
        }
        // 束縛名以外からの呼び出しは拒否し、型が分からなければ派生診断を重ねない
        other => {
            let ty = operand_type(other, None, cx);
            report_not_callable(ty, other.span(), cx);
            (None, None)
        }
    };

    let (Some(id), Some(signature)) = (callee_func_id, signature) else {
        return check_call_arguments(
            call,
            None,
            None,
            None,
            arguments,
            type_arguments.is_some(),
            cx,
        );
    };
    let prepared = cx.globals.generic_call_at(call);
    let generic_call = type_arguments.is_some() || prepared.is_some();
    let recover_arguments = generic_call
        && (cx.recovering_call_arguments
            || cx.globals.has_arithmetic_bounds(id)
            || enclosing_declaration(cx)
                .is_some_and(|caller| cx.globals.has_arithmetic_bounds(caller)));
    if let Some(prepared) = prepared
        && !check_prepared_call_bounds(id, prepared, type_arguments, call, cx)
    {
        cx.unusable_generic_calls += 1;
        if prepared.invalid_position || recover_arguments {
            check_independent_calls(arguments, cx);
        }
        return TypeResult::Poisoned;
    }
    let signature = match call_signature(call, id, signature, type_arguments, prepared, cx) {
        CallSignature::Ordinary(signature) => {
            if !cx.globals.source_types.parameters.is_empty() {
                cx.call_functions.direct_targets.insert(call, id);
            }
            Some(signature)
        }
        CallSignature::Prepared(signature) => Some(with_slice_positions(id, signature, cx.globals)),
        CallSignature::Infer => {
            return call_inference::infer_call(call, function, id, arguments, cx);
        }
        CallSignature::Rejected if recover_arguments || type_arguments.is_none() => {
            check_independent_calls(arguments, cx);
            return TypeResult::Poisoned;
        }
        CallSignature::Rejected => rejected_slice_signature(id, cx.globals),
    };
    let globals = cx.globals;
    if let (Some(signature), [capacity]) = (&signature, arguments)
        && (globals.alloc.as_ref().is_some_and(|b| b.creates_fixed(id))
            || globals.array.as_ref().is_some_and(|b| b.creates_fixed(id)))
    {
        return super::allocator::type_fixed_call(call, id, signature, capacity, cx);
    }
    check_call_arguments(
        call,
        Some(id),
        signature.as_ref(),
        None,
        arguments,
        generic_call,
        cx,
    )
}

/// 要素型を置き換えられずに型が不明になった仮引数へ、スライスの位置だけを戻します。
fn with_slice_positions(
    id: FunctionId,
    mut signature: FunctionSignature,
    globals: &ResolvedGlobals,
) -> FunctionSignature {
    let positions = rejected_slice_signature(id, globals).map_or_else(Vec::new, |s| s.params);
    for (parameter, position) in signature.params.iter_mut().zip(positions) {
        if parameter.ty == ResolvedType::Unknown {
            *parameter = position;
        }
    }
    signature
}

/// 型引数が不適格な呼び出しでも、依存するスライスを取る関数なら、どの仮引数がスライスかを残します。
/// 失うと、スライスとして正しい実引数まで通常の参照として診断してしまいます。
fn rejected_slice_signature(
    id: FunctionId,
    globals: &ResolvedGlobals,
) -> Option<FunctionSignature> {
    let declared = &globals.signatures[id.0];
    // 具体化した本体の検査では、要素型はすでに不明になっている。
    let dependent = |ty: &ResolvedType| {
        matches!(ty, ResolvedType::Slice { .. })
            && (globals.depends_on_type_parameter(ty) || ty.contains_unknown())
    };
    declared
        .params
        .iter()
        .any(|parameter| dependent(&parameter.ty))
        .then(|| FunctionSignature {
            params: declared
                .params
                .iter()
                .map(|parameter| ParameterType {
                    ty: match parameter.ty {
                        ResolvedType::Slice { access, .. } => ResolvedType::Slice {
                            element: Box::new(ResolvedType::Unknown),
                            access,
                        },
                        _ => ResolvedType::Unknown,
                    },
                    passing: parameter.passing,
                })
                .collect(),
            return_type: ResolvedType::Unknown,
        })
}

fn check_independent_calls(arguments: &[Expression], cx: &mut TypingContext<'_>) {
    let was_recovering = std::mem::replace(&mut cx.recovering_call_arguments, true);
    for argument in arguments {
        check_independent_calls_in(argument, cx);
    }
    cx.recovering_call_arguments = was_recovering;
}

fn is_generic_callee(function: &Expression, cx: &TypingContext<'_>) -> bool {
    let (module, name) = match function {
        Expression::Identifier(name) if cx.scopes.binding_kind(&name.value).is_none() => {
            (cx.current_module, name)
        }
        Expression::QualifiedName { module, name } => {
            let Some(module) = cx.globals.resolve_import(cx.current_module, &module.value) else {
                return false;
            };
            (module, name)
        }
        _ => return false,
    };
    matches!(
        cx.globals.lookup_module_function(module, &name.value),
        GlobalLookup::Found((id, _)) if !cx.globals.function_type_parameters(id).is_empty()
    )
}

fn check_independent_calls_in(argument: &Expression, cx: &mut TypingContext<'_>) {
    use super::evaluation::{BodyNode, walk_node_pruned};

    walk_node_pruned(BodyNode::Expression(argument), &mut |node| {
        match node {
            BodyNode::Expression(
                assignment @ (Expression::Assign { .. } | Expression::CompoundAssign { .. }),
            ) => {
                type_expression(assignment, Expectation::AnyValue, cx);
            }
            BodyNode::Expression(
                call @ Expression::Call {
                    function,
                    type_arguments,
                    ..
                },
            ) if type_arguments.is_some() || is_generic_callee(function, cx) => {
                type_expression(call, Expectation::AnyValue, cx);
            }
            BodyNode::Expression(literal @ Expression::FunctionLiteral { .. }) => {
                super::closure_typing::type_literal(literal, cx);
            }
            BodyNode::Expression(Expression::LetIn {
                name, value, body, ..
            }) => {
                let ty = if matches!(value.as_ref(), Expression::FunctionLiteral { .. }) {
                    super::closure_typing::type_literal(value, cx)
                } else {
                    super::resolve_let_type(value, None, cx)
                };
                cx.scopes.enter_scope();
                cx.defer_names.push_frame();
                declare_immutable_binding(name, ty, cx);
                check_independent_calls_in(body, cx);
                cx.defer_names.pop_frame();
                cx.scopes.leave_scope();
            }
            BodyNode::Expression(Expression::Match {
                scrutinee, arms, ..
            }) => {
                let matched = super::tagged_unions::MatchTyping::begin(scrutinee, cx);
                for arm in arms {
                    cx.scopes.enter_scope();
                    cx.defer_names.push_frame();
                    matched.check_arm(&arm.pattern, None, cx);
                    if let Some(guard) = &arm.guard {
                        check_independent_calls_in(guard, cx);
                    }
                    check_independent_calls_in(&arm.body, cx);
                    cx.defer_names.pop_frame();
                    cx.scopes.leave_scope();
                }
            }
            _ => return true,
        }
        false
    });
}

fn report_not_callable(ty: Option<ResolvedType>, span: Span, cx: &mut TypingContext<'_>) {
    if let Some(ty) = ty {
        let name = cx.show(&ty);
        cx.report(format!("`{name}` is not callable"), span);
    }
}

fn check_call_arguments(
    call: Span,
    callee_func_id: Option<FunctionId>,
    signature: Option<&FunctionSignature>,
    receiver: Option<(&Expression, ResolvedType)>,
    arguments: &[Expression],
    generic_call: bool,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let first_explicit = usize::from(receiver.is_some());
    let operand_count = first_explicit + arguments.len();
    let mut all_arguments_typed =
        signature.is_some_and(|signature| signature.params.len() == operand_count);
    let mut typed_arguments = Vec::with_capacity(operand_count);
    let mut references = Vec::<ReferenceArgument>::new();
    if let Some(((receiver, ty), parameter)) =
        receiver.zip(signature.and_then(|sig| sig.params.first()))
    {
        match type_receiver(call, receiver, ty, parameter.passing, cx) {
            Some((operand, reference)) => {
                typed_arguments.push(operand);
                references.extend(reference);
            }
            None => all_arguments_typed = false,
        }
    }
    for (index, argument) in arguments.iter().enumerate() {
        let declared = signature.and_then(|signature| signature.params.get(first_explicit + index));
        match check_call_argument(call, argument, declared, generic_call, &mut references, cx) {
            Some(operand) => typed_arguments.push(operand),
            None => all_arguments_typed = false,
        }
    }

    match signature {
        Some(signature) if all_arguments_typed && !signature.return_type.contains_unknown() => {
            finish_typed_call(call, callee_func_id, signature, typed_arguments, cx)
        }
        _ => TypeResult::Poisoned,
    }
}

fn report_argument_mismatch(
    expected: &str,
    actual: &ResolvedType,
    span: Span,
    cx: &mut TypingContext<'_>,
) {
    let found = cx.show(actual);
    cx.report(format!("expected `{expected}`, found `{found}`"), span);
}

fn check_call_argument(
    call: Span,
    argument: &Expression,
    declared: Option<&ParameterType>,
    generic_call: bool,
    references: &mut Vec<ReferenceArgument>,
    cx: &mut TypingContext<'_>,
) -> Option<CallOperand> {
    let span = argument.span();
    if let Some(parameter) = declared
        && matches!(parameter.ty, ResolvedType::CCallback { .. })
    {
        return type_callback_argument(argument, &parameter.ty, cx).then(|| {
            CallOperand::Value(TypedOperand {
                span,
                ty: parameter.ty.clone(),
            })
        });
    }
    let actual = type_argument(argument, declared, generic_call, cx)?;
    if declared.is_none_or(|parameter| actual != parameter.ty) {
        cx.references.arguments.retain(|(site, _, _)| *site != span);
        if let Some(parameter) = declared {
            let expected = cx.show(&parameter.ty);
            report_argument_mismatch(&expected, &actual, span, cx);
        }
        return None;
    }
    let Some(reference) = cx.references.reference_argument_at(span).cloned() else {
        return Some(CallOperand::Value(TypedOperand { span, ty: actual }));
    };
    let overlaps = references.iter().any(|previous| {
        (previous.access == ReferenceAccess::Mutable
            || reference.access == ReferenceAccess::Mutable)
            && previous.path.overlaps(&reference.path)
    });
    if overlaps {
        cx.report(
            "overlapping reference arguments are not allowed when either is mutable".to_string(),
            span,
        );
    }
    let access = reference.access;
    references.push(reference);
    if let Some((_, owner, _)) = cx
        .references
        .arguments
        .iter_mut()
        .find(|(site, _, _)| *site == span)
    {
        *owner = call;
    }
    (!overlaps).then_some(CallOperand::Reference {
        argument: span,
        ty: actual,
        access,
    })
}

fn type_callback_argument(
    argument: &Expression,
    expected: &ResolvedType,
    cx: &mut TypingContext<'_>,
) -> bool {
    let shape_error =
        "callback argument must name a non-generic top-level `#[callback]` function definition";
    let (module, name) = match argument {
        Expression::Identifier(name) => {
            if let Some(kind) = cx.scopes.binding_kind(&name.value) {
                match kind {
                    BindingKind::Initializing => {
                        cx.scopes.resolve(name, cx.diagnostics);
                    }
                    BindingKind::Invalid => {}
                    BindingKind::Initialized => cx.report(shape_error.to_string(), argument.span()),
                }
                return false;
            }
            (None, name)
        }
        Expression::QualifiedName { module, name } => (Some(module), name),
        Expression::Assign { .. } | Expression::CompoundAssign { .. } => {
            type_expression(argument, Expectation::AnyValue, cx);
            return false;
        }
        _ => {
            cx.report(shape_error.to_string(), argument.span());
            return false;
        }
    };
    let target_module = match module {
        Some(module) => match cx.globals.resolve_import(cx.current_module, &module.value) {
            Some(target) => target,
            None => {
                cx.report(
                    format!("unknown module `{}`", module.value),
                    module.token.span,
                );
                return false;
            }
        },
        None => cx.current_module,
    };
    let (target, signature) = match cx
        .globals
        .lookup_module_function(target_module, &name.value)
    {
        GlobalLookup::Found(found) => found,
        GlobalLookup::Rejected => return false,
        GlobalLookup::Missing => {
            cx.report(
                format!("undefined function `{}`", name.value),
                argument.span(),
            );
            return false;
        }
    };
    if let Some(module) = module
        && !cx.globals.is_function_public(target)
    {
        report_private_function((&name.value, name.token.span), &module.value, cx);
        return false;
    }
    if !cx.globals.callback_functions.contains(&target) {
        cx.report(shape_error.to_string(), argument.span());
        return false;
    }
    let ResolvedType::CCallback {
        parameters,
        return_type,
    } = expected
    else {
        unreachable!("callback arguments have a C callback parameter type")
    };
    if expected.contains_unknown()
        || signature.return_type.contains_unknown()
        || signature
            .params
            .iter()
            .any(|parameter| parameter.ty.contains_unknown())
    {
        return false;
    }
    if &signature.params != parameters || &signature.return_type != return_type.as_ref() {
        let actual = ResolvedType::CCallback {
            parameters: signature.params.clone(),
            return_type: Box::new(signature.return_type.clone()),
        };
        cx.report(
            format!(
                "expected callback `{}`, found `{}`",
                cx.show(expected),
                cx.show(&actual)
            ),
            argument.span(),
        );
        return false;
    }
    if module.is_none() {
        cx.defer_names.record_function(name);
    }
    let body = cx.body();
    cx.body_analyses
        .get_mut(body)
        .callback_arguments
        .push((argument.span(), target));
    true
}

pub(super) fn finish_typed_call(
    site: Span,
    callee: Option<FunctionId>,
    signature: &FunctionSignature,
    arguments: Vec<CallOperand>,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    if signature.return_type.contains_unknown() {
        return TypeResult::Poisoned;
    }
    if let Some(id) = callee {
        let instance = cx
            .call_functions
            .generic_calls
            .get(&site)
            .and_then(|call| call.instance);
        cx.record_direct_call(site, instance.unwrap_or(id));
    }
    cx.evaluation
        .values
        .push((site, ValueCandidate::Call { arguments }));
    TypeResult::Known(signature.return_type.clone())
}

fn type_receiver(
    call: Span,
    receiver: &Expression,
    ty: ResolvedType,
    passing: ParameterPassing,
    cx: &mut TypingContext<'_>,
) -> Option<(CallOperand, Option<ReferenceArgument>)> {
    let span = receiver.span();
    match passing {
        ParameterPassing::Value => {
            if matches!(ty, ResolvedType::OpaqueParameter { .. })
                && cx.references.reference_parameter_use_at(span).is_some()
                && cx.move_kinds.contains_move(&ty)
            {
                cx.report(
                    "cannot move a value through a reference parameter".to_string(),
                    span,
                );
                return None;
            }
            Some((CallOperand::Value(TypedOperand { span, ty }), None))
        }
        ParameterPassing::Reference(access) => {
            let (ty, reference) = reference_place(span, access, receiver, false, Some(ty), cx)?;
            cx.references
                .implicit_arguments
                .push((CallOperandKey { call, index: 0 }, reference.clone()));
            Some((
                CallOperand::Reference {
                    argument: span,
                    ty,
                    access,
                },
                Some(reference),
            ))
        }
    }
}

fn type_trait_call(
    call: Span,
    trait_ref: &crate::ast::TraitRef,
    name: &Identifier,
    type_arguments: &[TypeSyntax],
    arguments: &[Expression],
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let globals = cx.globals;
    let trait_id = match globals.resolve_trait_ref(cx.current_module, trait_ref) {
        Ok(id) => id,
        Err(error) => {
            cx.diagnostics.push(error);
            return TypeResult::Poisoned;
        }
    };
    let trait_name = &trait_ref.name.value;
    let Some(signature) = globals.traits.signature(trait_id, &name.value) else {
        cx.report(
            format!("trait `{trait_name}` has no function `{}`", name.value),
            call,
        );
        return TypeResult::Poisoned;
    };
    let syntax = match type_arguments {
        [syntax] => syntax,
        _ => {
            cx.report(
                "trait function call requires exactly one type argument".to_string(),
                type_arguments.get(1).map_or(call, TypeSyntax::span),
            );
            return TypeResult::Poisoned;
        }
    };
    let ty = resolve_type(
        syntax,
        TypePosition::TypeArgument,
        cx.current_module,
        globals,
        cx.diagnostics,
    );
    let Some(target) = trait_call_target(trait_id, trait_name, name, &ty, call, syntax.span(), cx)
    else {
        return TypeResult::Poisoned;
    };
    let signature = signature.substitute(&ty);
    if signature.params.len() != arguments.len() {
        cx.report(
            format!(
                "`{}` takes {} argument(s) but {} were supplied",
                name.value,
                signature.params.len(),
                arguments.len()
            ),
            name.token.span,
        );
        return TypeResult::Poisoned;
    }
    let result = check_call_arguments(call, target, Some(&signature), None, arguments, false, cx);
    if matches!(result, TypeResult::Known(_)) {
        if let Some(target) = target {
            cx.call_functions.direct_targets.insert(call, target);
        } else {
            cx.call_functions
                .deferred_trait_calls
                .insert(call, (trait_id, signature));
        }
    }
    result
}

fn trait_call_target(
    trait_id: super::traits::TraitId,
    trait_name: &str,
    name: &Identifier,
    ty: &ResolvedType,
    call: Span,
    type_site: Span,
    cx: &mut TypingContext<'_>,
) -> Option<Option<FunctionId>> {
    let globals = cx.globals;
    if ty.contains_unknown() {
        return None;
    }
    if let ResolvedType::OpaqueParameter { declaration, index } = ty {
        let bounds = globals.bounds_of(*declaration, *index)?;
        if !bounds.contains(&traits::Bound::Trait(trait_id)) {
            report_missing_bound(ty, trait_name, type_site, cx);
            return None;
        }
        return Some(None);
    }
    if globals.depends_on_type_parameter(ty) {
        cx.report(
            "trait function type argument must be a concrete type or a type parameter".to_string(),
            call,
        );
        return None;
    }
    if let Some(implementation) = globals.traits.lookup(trait_id, ty) {
        return implementation.functions.get(&name.value).copied().map(Some);
    }
    if globals.source_types.active.is_some() {
        debug_assert!(globals.has_prior_diagnostics || !cx.diagnostics.is_empty());
    } else {
        cx.report(
            format!("`{}` does not implement `{trait_name}`", cx.show(ty)),
            call,
        );
    }
    None
}

fn report_missing_bound(
    ty: &ResolvedType,
    trait_name: &str,
    site: Span,
    cx: &mut TypingContext<'_>,
) {
    cx.report(
        format!(
            "type parameter `{}` is missing trait bound `{trait_name}`",
            cx.show(ty)
        ),
        site,
    );
}

fn check_prepared_call_bounds(
    target: FunctionId,
    prepared: &GenericCall,
    supplied: Option<&crate::ast::CallTypeArguments>,
    call: Span,
    cx: &mut TypingContext<'_>,
) -> bool {
    if prepared.invalid_position {
        return false;
    }
    let globals = cx.globals;
    if prepared.argument_states.is_some() {
        return !rejected_generic_call(prepared)
            && !prepared
                .type_arguments
                .iter()
                .any(ResolvedType::contains_unknown);
    }
    let diagnostic_site = if supplied.is_some() {
        call
    } else {
        prepared.explicit_span
    };
    if globals.checks_builtin_call_bounds(enclosing_declaration(cx), target) {
        let Some(sizes) = &globals.source_types.argument_sizes else {
            return !prepared.bound_failed;
        };
        let states: Vec<_> = prepared
            .type_arguments
            .iter()
            .map(|ty| sizes.argument_state(ty, globals, cx.move_kinds))
            .collect();
        let forwarded = check_forwarded_bounds(target, prepared, supplied, cx);
        let concrete = check_concrete_bounds_at_declaration(
            target,
            prepared,
            diagnostic_site,
            Some(&states),
            cx,
        );
        let valid = forwarded && concrete && !states.contains(&TypeArgumentState::Invalid);
        if !valid {
            let deferred: Vec<_> = states
                .iter()
                .zip(&prepared.type_arguments)
                .map(|(state, ty)| {
                    *state == TypeArgumentState::Deferred
                        && !matches!(ty, ResolvedType::OpaqueParameter { .. })
                })
                .collect();
            if deferred.contains(&true) {
                cx.call_functions.generic_targets.insert(
                    call,
                    GenericCallTarget {
                        function: target,
                        deferred_after_error: Some(deferred),
                        inferred: prepared.inferred.clone(),
                    },
                );
            }
        }
        return valid;
    }
    !prepared.bound_failed
        && check_concrete_bounds_at_declaration(target, prepared, diagnostic_site, None, cx)
        && check_forwarded_bounds(target, prepared, supplied, cx)
}

fn enclosing_declaration(cx: &TypingContext<'_>) -> Option<FunctionId> {
    if let Some(instance) = cx.instance_typing {
        return Some(instance.key.declaration);
    }
    match cx.owner {
        TypingOwner::Body(body) => match body.owner() {
            crate::types::BodyOwner::Declaration(id) | crate::types::BodyOwner::Concrete(id) => {
                Some(id)
            }
        },
        TypingOwner::Constant { .. } => None,
    }
}

fn check_concrete_bounds_at_declaration(
    target: FunctionId,
    prepared: &super::generic_types::GenericCall,
    call: Span,
    states: Option<&[super::generic_types::TypeArgumentState]>,
    cx: &mut TypingContext<'_>,
) -> bool {
    let globals = cx.globals;
    if globals.source_types.concrete_check {
        return true;
    }
    let Some((ty, missing)) = globals.first_missing_bound(
        target,
        &prepared.type_arguments,
        states.map(|_| cx.move_kinds),
        |parameter, ty| {
            states.map_or_else(
                || !globals.depends_on_type_parameter(ty),
                |states| states[parameter] == super::generic_types::TypeArgumentState::Valid,
            )
        },
    ) else {
        return true;
    };
    cx.report(globals.concrete_bound_failure(&cx.show(ty), missing), call);
    false
}

fn check_forwarded_bounds(
    target: FunctionId,
    prepared: &GenericCall,
    supplied: Option<&crate::ast::CallTypeArguments>,
    cx: &mut TypingContext<'_>,
) -> bool {
    let globals = cx.globals;
    let mut valid = true;
    for (parameter, ty) in prepared.type_arguments.iter().enumerate() {
        let ResolvedType::OpaqueParameter { declaration, index } = ty else {
            continue;
        };
        let Some(required) = globals.bounds_of(target, parameter) else {
            continue;
        };
        if required.is_empty() {
            continue;
        }
        let Some(actual) = globals.bounds_of(*declaration, *index) else {
            valid = false;
            continue;
        };
        if let Some(missing) = required
            .iter()
            .copied()
            .find(|bound| !bound.is_guaranteed_by(actual))
        {
            let span = supplied.map_or(prepared.explicit_span, |args| {
                args.arguments[parameter].span()
            });
            match missing {
                traits::Bound::Trait(id) => {
                    report_missing_bound(ty, globals.traits.name(id), span, cx);
                }
                traits::Bound::Builtin(traits::BuiltinBound::Copy)
                    if globals.source_types.reported_elements.contains(ty) => {}
                traits::Bound::Builtin(bound) => cx.report(
                    format!(
                        "type parameter `{}` is missing built-in bound `{}`",
                        cx.show(ty),
                        bound.name()
                    ),
                    span,
                ),
            }
            valid = false;
        }
    }
    valid
}

enum CallSignature {
    Ordinary(FunctionSignature),
    Prepared(FunctionSignature),
    Infer,
    Rejected,
}

fn call_signature(
    call: Span,
    id: FunctionId,
    ordinary: FunctionSignature,
    supplied: Option<&crate::ast::CallTypeArguments>,
    prepared: Option<&GenericCall>,
    cx: &mut TypingContext<'_>,
) -> CallSignature {
    let arity = cx.globals.function_type_parameters(id).len();
    if arity != 0 && prepared.is_none_or(unusable_generic_call) {
        cx.unusable_generic_calls += 1;
    }
    match (arity, supplied) {
        (0, None) => CallSignature::Ordinary(ordinary),
        (0, Some(arguments)) => {
            cx.report(
                "only generic functions accept explicit type arguments".to_string(),
                arguments.span,
            );
            CallSignature::Rejected
        }
        (_, None) if prepared.is_none() => {
            if cx.globals.source_types.concrete_check {
                CallSignature::Rejected
            } else {
                CallSignature::Infer
            }
        }
        (_, Some(arguments)) if arity != arguments.arguments.len() => {
            cx.report(
                format!(
                    "expected {arity} type argument(s), found {}",
                    arguments.arguments.len()
                ),
                arguments.span,
            );
            CallSignature::Rejected
        }
        _ => {
            cx.call_functions.generic_targets.insert(
                call,
                GenericCallTarget {
                    function: id,
                    deferred_after_error: None,
                    inferred: prepared.and_then(|call| call.inferred.clone()),
                },
            );
            let Some(prepared) = prepared else {
                return CallSignature::Rejected;
            };
            debug_assert_eq!(prepared.target, id);
            cx.call_functions
                .generic_calls
                .insert(call, prepared.clone());
            CallSignature::Prepared(prepared.signature.clone())
        }
    }
}

fn rejected_generic_call(prepared: &GenericCall) -> bool {
    prepared.invalid_position
        || prepared.bound_failed
        || prepared.declaration_rejected
        || prepared
            .argument_states
            .as_ref()
            .is_some_and(|states| states.contains(&TypeArgumentState::Invalid))
}

fn unusable_generic_call(prepared: &GenericCall) -> bool {
    rejected_generic_call(prepared)
        || prepared.signature.return_type.contains_unknown()
        || prepared
            .signature
            .params
            .iter()
            .any(|parameter| parameter.ty.contains_unknown())
}

type FormatEntry<'a> = Result<(FunctionId, &'a FormatPlan), &'a crate::diagnostic::Diagnostic>;

fn type_format_call(
    call: Span,
    kind: FormatKind,
    entry: FormatEntry<'_>,
    arguments: &[Expression],
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let (target, plan) = match entry {
        Ok(binding) => binding,
        Err(error) => {
            cx.report(error.message.clone(), error.span);
            recover_format_arguments(call, kind, arguments, cx);
            return TypeResult::Poisoned;
        }
    };
    let signature = &cx.globals.signatures[target.0];
    if plan.kind != kind || signature.params.len() != arguments.len() {
        cx.report(
            "internal error: inconsistent bundled io declarations".into(),
            call,
        );
        return TypeResult::Poisoned;
    }
    let first_value = 1 + usize::from(kind == FormatKind::Buffer);
    let mut operands = Vec::with_capacity(arguments.len());
    let mut references = Vec::new();
    for (argument, parameter) in arguments[..first_value].iter().zip(&signature.params) {
        operands.extend(check_call_argument(
            call,
            argument,
            Some(parameter),
            false,
            &mut references,
            cx,
        ));
    }
    for piece in &plan.pieces {
        if let Piece::Convert { argument, spec } = piece {
            let index = first_value + argument;
            operands.extend(type_format_value(
                &arguments[index],
                spec.conversion,
                &signature.params[index].ty,
                cx,
            ));
        }
    }
    if operands.len() != arguments.len() {
        return TypeResult::Poisoned;
    }
    finish_typed_call(call, Some(target), signature, operands, cx)
}

fn type_format_value(
    argument: &Expression,
    conversion: Conversion,
    parameter: &ResolvedType,
    cx: &mut TypingContext<'_>,
) -> Option<CallOperand> {
    let span = argument.span();
    let found = if let Expression::ReferenceArgument { access, place, .. } = argument {
        format_reference_type(*access, place, cx)?
    } else {
        // A helper's wider parameter must not influence inference inside the expression.
        let result = type_expression(argument, Expectation::AnyValue, cx);
        let ty = resolve_typed_value(result, Expectation::Value(parameter), cx)?;
        let accepted = match (parameter, &ty) {
            (ResolvedType::Int { signed, .. }, ResolvedType::Int { signed: actual, .. }) => {
                signed == actual
            }
            (ResolvedType::Float(_), ResolvedType::Float(_))
            | (ResolvedType::Str, ResolvedType::Str)
            | (ResolvedType::Char, ResolvedType::Char) => true,
            _ => false,
        };
        if accepted {
            return Some(CallOperand::Value(TypedOperand { span, ty }));
        }
        cx.show(&ty)
    };
    let expected = match parameter {
        ResolvedType::Int { signed: true, .. } => "a signed integer",
        ResolvedType::Int { signed: false, .. } => "an unsigned integer",
        ResolvedType::Float(_) => "a floating-point number",
        ResolvedType::Str => "a string",
        ResolvedType::Char => "a character",
        _ => unreachable!("validated format parameter"),
    };
    let symbol = conversion.symbol();
    cx.report(
        format!("`%{symbol}` expects {expected}, found `{found}`"),
        span,
    );
    None
}

fn format_reference_type(
    access: ReferenceAccess,
    place: &Expression,
    cx: &mut TypingContext<'_>,
) -> Option<String> {
    let (base, range) = slice_parts(place);
    let prefix = if access == ReferenceAccess::Mutable {
        "&mut "
    } else {
        "&"
    };
    let ty = match type_bytes_object(base, cx) {
        Some(member)
            if matches!(
                member.object_type,
                ResolvedType::Str | ResolvedType::StrView
            ) =>
        {
            return Some(format!("{prefix}[u8]"));
        }
        Some(member) => known_type(&member.type_member(base.span(), cx))?,
        None => slice_place_type(base, cx)?,
    };
    match ty {
        ResolvedType::Slice { element, .. } => Some(format!("{prefix}[{}]", cx.show(&element))),
        ResolvedType::Array { element, .. } if range.is_some() => {
            Some(format!("{prefix}[{}]", cx.show(&element)))
        }
        _ => Some(format!("{prefix}{}", cx.show(&ty))),
    }
}

fn recover_format_arguments(
    call: Span,
    kind: FormatKind,
    arguments: &[Expression],
    cx: &mut TypingContext<'_>,
) {
    let mut references = Vec::new();
    for (index, argument) in arguments.iter().enumerate() {
        let buffer = (kind == FormatKind::Buffer && index == 0).then(super::io::format_buffer);
        if let (None, Expression::ReferenceArgument { access, place, .. }) = (&buffer, argument) {
            // Without a declared parameter, a subslice reference would add unrelated diagnostics.
            let _ = format_reference_type(*access, place, cx);
            continue;
        }
        check_call_argument(call, argument, buffer.as_ref(), false, &mut references, cx);
        if buffer.is_some() {
            cx.references
                .arguments
                .retain(|(site, _, _)| *site != argument.span());
        }
    }
}

fn type_checked_operation(
    call: Span,
    operation: CheckedOperation,
    arguments: &[Expression],
    expectation: Expectation<'_>,
    standard_module: ModuleId,
    helper_module: ModuleId,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let results: Vec<_> = arguments
        .iter()
        .map(|argument| type_expression(argument, Expectation::AnyValue, cx))
        .collect();
    if results
        .iter()
        .any(|result| matches!(result, TypeResult::Poisoned))
    {
        return TypeResult::Poisoned;
    }
    let known = results.iter().find_map(known_type);
    let supply = match (known, expectation) {
        (Some(ty), _) if ty.is_integer() => Some(ty),
        (None, Expectation::Value(expected)) => cx
            .globals
            .standard_integer_option(expected, standard_module),
        _ => None,
    };
    let operands: Vec<_> = arguments
        .iter()
        .zip(results)
        .filter_map(|(argument, result)| {
            let ty =
                known_type(&result).or_else(|| finalize_operand(result, supply.as_ref(), cx))?;
            Some(TypedOperand {
                span: argument.span(),
                ty,
            })
        })
        .collect();
    if operands.len() != arguments.len() {
        return TypeResult::Poisoned;
    }

    if let Some(operand) = operands
        .iter()
        .find(|operand| matches!(operand.ty, ResolvedType::CInt(_)))
    {
        let name = cx.show(&operand.ty);
        let op = format!("checked_{}", operation.stem());
        cx.report(c_int_operator_unsupported(&name, &op), call);
        return TypeResult::Poisoned;
    }

    let mut refused = false;
    for operand in &operands {
        if !operand.ty.is_integer() {
            cx.report(
                format!(
                    "`checked_{}` does not accept `{}`",
                    operation.stem(),
                    cx.show(&operand.ty)
                ),
                operand.span,
            );
            refused = true;
        } else if operation.signed_only()
            && matches!(&operand.ty, ResolvedType::Int { signed: false, .. })
        {
            cx.report(
                format!(
                    "`checked_neg` requires a signed integer, found `{}`",
                    cx.show(&operand.ty)
                ),
                operand.span,
            );
            refused = true;
        }
    }
    if refused {
        return TypeResult::Poisoned;
    }
    let (first, rest) = operands
        .split_first()
        .expect("a checked operation has at least one operand");
    if let [second] = rest
        && first.ty != second.ty
    {
        let expected = cx.show(&first.ty);
        let found = cx.show(&second.ty);
        cx.report(
            format!("expected `{expected}`, found `{found}`"),
            second.span,
        );
        return TypeResult::Poisoned;
    }

    let (id, signature) = cx
        .globals
        .signature_of_in(helper_module, &operation.function_name(&first.ty))
        .expect("each checked operation and operand type has a compiler-supplied function");
    cx.record_direct_call(call, id);
    cx.evaluation.values.push((
        call,
        ValueCandidate::Call {
            arguments: operands.into_iter().map(CallOperand::Value).collect(),
        },
    ));
    TypeResult::Known(signature.return_type.clone())
}

#[derive(Clone, Copy)]
enum IntegerBuiltin {
    Wrapping(WrappingOp),
    Saturating(SaturatingOp),
}

impl IntegerBuiltin {
    fn pending(self) -> PendingIntOp {
        match self {
            Self::Wrapping(op) => PendingIntOp::Wrapping(op),
            Self::Saturating(op) => PendingIntOp::Saturating(op),
        }
    }

    fn report_zero_divisor(
        self,
        right: &Expression,
        cx: &mut TypingContext<'_>,
    ) -> Option<TypeResult> {
        match self {
            Self::Wrapping(op) => report_wrapping_zero_divisor(op, right, cx),
            Self::Saturating(_) => None,
        }
    }
}

/// 組み込み整数演算の呼び出しの型を決めます。
///
/// 実引数へ仮引数の型は供給しません。二項は両引数が同じ整数型であることをここで決めるため、
/// 保留側はもう一方の型、供給された型、`i32` の順で確定させます。
///
/// 供給された整数型が無く実引数が全て保留整数のときは、型を決めずに演算を保留グループへ
/// 加えて保留整数を返します（持ち上げ）。計画は外側が型を決めたときに `finalize` が記録します。
fn type_integer_call(
    call: Span,
    callee: &Identifier,
    op: IntegerBuiltin,
    arguments: &[Expression],
    expectation: Expectation<'_>,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let supply = match expectation {
        Expectation::Value(expected) if expected.is_integer() => Some(expected.clone()),
        _ => None,
    };
    let operand_expectation = match &supply {
        Some(ty) => Expectation::Value(ty),
        None => Expectation::AnyValue,
    };
    if let [operand] = arguments {
        return type_wrapping_neg(
            call,
            callee,
            operand,
            supply.as_ref(),
            operand_expectation,
            cx,
        );
    }
    let [left, right] = arguments else {
        unreachable!("resolve_callee checks the arity of a built-in operation");
    };

    let left_result = type_expression(left, operand_expectation, cx);
    let right_result = type_expression(right, operand_expectation, cx);
    if matches!(left_result, TypeResult::Poisoned) || matches!(right_result, TypeResult::Poisoned) {
        return TypeResult::Poisoned;
    }

    // 外側が型を決めるまで確定を遅らせる。`wrapping_add(1, 2) + 3u64` の内側を
    // ここで i32 に決めてしまうと、外側の u64 を受け取れない。
    // 計画は確定時に `finalize` が記録するので、ここでは記録しない
    if supply.is_none()
        && matches!(left_result, TypeResult::PendingInt { .. })
        && matches!(right_result, TypeResult::PendingInt { .. })
    {
        if let Some(poisoned) = op.report_zero_divisor(right, cx) {
            return poisoned;
        }
        let Some(TypeResult::PendingInt {
            literals,
            mut operations,
        }) = left_result.merge_pending(right_result)
        else {
            unreachable!("two pending integer groups always merge");
        };
        operations.push((call, op.pending()));
        cx.evaluation.values.push((
            call,
            ValueCandidate::IntegerCall {
                arguments: vec![left.span(), right.span()],
            },
        ));
        return TypeResult::PendingInt {
            literals,
            operations,
        };
    }

    // 整数でない側の型は反対側へ伝播させない。直接原因ではない引数まで巻き添えの診断を受ける
    let left_known = known_type(&left_result).filter(ResolvedType::is_integer);
    let right_known = known_type(&right_result).filter(ResolvedType::is_integer);
    let left_type = match known_type(&left_result) {
        Some(ty) => Some(ty),
        None => finalize_operand(left_result, right_known.as_ref().or(supply.as_ref()), cx),
    };
    let right_type = match known_type(&right_result) {
        Some(ty) => Some(ty),
        None => finalize_operand(right_result, left_known.as_ref().or(supply.as_ref()), cx),
    };
    let (Some(left_type), Some(right_type)) = (left_type, right_type) else {
        return TypeResult::Poisoned;
    };

    if let Some((_, ty @ ResolvedType::CInt(_))) = [(left, &left_type), (right, &right_type)]
        .into_iter()
        .find(|(_, ty)| matches!(ty, ResolvedType::CInt(_)))
    {
        let name = cx.show(ty);
        cx.report(c_int_operator_unsupported(&name, &callee.value), call);
        return TypeResult::Poisoned;
    }

    let mut refused = false;
    for (operand, ty) in [(left, &left_type), (right, &right_type)] {
        if ty.is_integer() {
            continue;
        }
        refused = true;
        let shown = cx.show(ty);
        cx.report(
            format!("`{}` does not accept `{shown}`", callee.value),
            operand.span(),
        );
    }
    if refused {
        return TypeResult::Poisoned;
    }

    if let Some(poisoned) = op.report_zero_divisor(right, cx) {
        return poisoned;
    }

    if left_type != right_type {
        let expected = cx.show(&left_type);
        let found = cx.show(&right_type);
        cx.report(
            format!("expected `{expected}`, found `{found}`"),
            right.span(),
        );
        return TypeResult::Poisoned;
    }

    let ResolvedType::Int { width, signed } = left_type else {
        unreachable!("both arguments are integers here");
    };
    match op {
        IntegerBuiltin::Wrapping(op) => cx
            .arithmetic
            .record_wrapping(call, WrappingPlan { op, width, signed }),
        IntegerBuiltin::Saturating(op) => cx
            .arithmetic
            .record_saturating(call, SaturatingPlan { op, width, signed }),
    }
    cx.evaluation.values.push((
        call,
        ValueCandidate::IntegerCall {
            arguments: vec![left.span(), right.span()],
        },
    ));
    TypeResult::Known(left_type)
}

/// `wrapping_neg` の呼び出しの型を決めます。符号付き整数型だけを受け付けます。
///
/// 保留のまま持ち上げた場合の拒否は、符号なしへ確定した時点で `finalize` が出します。
fn type_wrapping_neg(
    call: Span,
    callee: &Identifier,
    operand: &Expression,
    supply: Option<&ResolvedType>,
    operand_expectation: Expectation<'_>,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let result = type_expression(operand, operand_expectation, cx);
    let result = match result {
        TypeResult::Poisoned => return TypeResult::Poisoned,
        TypeResult::PendingInt {
            literals,
            mut operations,
        } if supply.is_none() => {
            operations.push((
                call,
                PendingIntOp::WrappingNeg {
                    operand: operand.span(),
                },
            ));
            cx.evaluation.values.push((
                call,
                ValueCandidate::IntegerCall {
                    arguments: vec![operand.span()],
                },
            ));
            return TypeResult::PendingInt {
                literals,
                operations,
            };
        }
        other => other,
    };

    let ty = match known_type(&result) {
        Some(ty) => ty,
        None => match finalize_operand(result, supply, cx) {
            Some(ty) => ty,
            None => return TypeResult::Poisoned,
        },
    };
    let ResolvedType::Int {
        width,
        signed: true,
    } = ty
    else {
        let shown = cx.show(&ty);
        if matches!(ty, ResolvedType::CInt(_)) {
            cx.report(c_int_operator_unsupported(&shown, &callee.value), call);
        } else {
            cx.report(
                format!("`{}` does not accept `{shown}`", callee.value),
                operand.span(),
            );
        }
        return TypeResult::Poisoned;
    };
    cx.arithmetic.record_wrapping(
        call,
        WrappingPlan {
            op: WrappingOp::Neg,
            width,
            signed: true,
        },
    );
    cx.evaluation.values.push((
        call,
        ValueCandidate::IntegerCall {
            arguments: vec![operand.span()],
        },
    ));
    TypeResult::Known(ty)
}

/// `wrapping_div` と `wrapping_rem` の定数のゼロ除数を報告します。
fn report_wrapping_zero_divisor(
    op: WrappingOp,
    right: &Expression,
    cx: &mut TypingContext<'_>,
) -> Option<TypeResult> {
    match op {
        WrappingOp::Div => report_constant_zero_divisor(true, right, cx),
        WrappingOp::Rem => report_constant_zero_divisor(false, right, cx),
        WrappingOp::Add | WrappingOp::Sub | WrappingOp::Mul | WrappingOp::Neg => None,
    }
}

/// 呼び出し先の解決結果です。
enum Callee<'a> {
    Format {
        kind: FormatKind,
        entry: FormatEntry<'a>,
    },
    Function(FunctionId, FunctionSignature),
    Wrapping(WrappingOp),
    Saturating(SaturatingOp),
    Checked {
        operation: CheckedOperation,
        standard_module: ModuleId,
        helper_module: ModuleId,
    },
    /// 診断済みの呼び出し先、または診断を出さない拒否済み宣言
    Unresolved,
}

/// 組み込みの折り返し演算名を完全一致で引きます。名前と `WrappingOp` の対応はここだけが持ちます。
fn wrapping_op_named(name: &str) -> Option<WrappingOp> {
    Some(match name {
        "wrapping_add" => WrappingOp::Add,
        "wrapping_sub" => WrappingOp::Sub,
        "wrapping_mul" => WrappingOp::Mul,
        "wrapping_div" => WrappingOp::Div,
        "wrapping_rem" => WrappingOp::Rem,
        "wrapping_neg" => WrappingOp::Neg,
        _ => return None,
    })
}

fn saturating_op_named(name: &str) -> Option<SaturatingOp> {
    match name {
        "saturating_add" => Some(SaturatingOp::Add),
        "saturating_sub" => Some(SaturatingOp::Sub),
        _ => None,
    }
}

fn wrapping_arity(op: WrappingOp) -> usize {
    match op {
        WrappingOp::Neg => 1,
        WrappingOp::Add | WrappingOp::Sub | WrappingOp::Mul | WrappingOp::Div | WrappingOp::Rem => {
            2
        }
    }
}

/// 呼び出し先の名前を引き当てます。
///
/// スコープを先に通します。ローカルや仮引数が global 関数を shadow している場合に global へ
/// 落とすと、生成 C が変数を呼ぶ形になります。
fn resolve_callee(
    name: &Identifier,
    argument_count: usize,
    explicit_types: Option<Span>,
    cx: &mut TypingContext<'_>,
) -> Callee<'static> {
    if let Some(kind) = cx.scopes.binding_kind(&name.value) {
        match kind {
            // 初期値の中で自分自身を呼んでいる。resolve が初期化前使用として報告する
            BindingKind::Initializing => {
                cx.scopes.resolve(name, cx.diagnostics);
            }
            // 宣言時点で診断済み。呼び出し位置で重ねない
            BindingKind::Invalid => {}
            // 名前が何を指すかはこの層の責務。値は呼べない
            BindingKind::Initialized => {
                cx.report(
                    format!("`{}` is a variable, not a function", name.value),
                    name.token.span,
                );
            }
        }
        return Callee::Unresolved;
    }

    if matches!(cx.owner, TypingOwner::Constant { .. }) {
        if saturating_op_named(&name.value).is_some() {
            if !super::const_eval::check::builtin_is_unshadowed(name, cx) {
                return Callee::Unresolved;
            }
        } else {
            return super::const_eval::check::resolve_callee(None, name, argument_count, cx)
                .map_or(Callee::Unresolved, |(id, signature)| {
                    Callee::Function(id, signature)
                });
        }
    }

    let globals = cx.globals;
    let lookup = globals.lookup_module_function(cx.current_module, &name.value);
    if let Some(span) = explicit_types
        && !matches!(lookup, GlobalLookup::Rejected)
        && (CheckedOperation::named(&name.value).is_some()
            || wrapping_op_named(&name.value).is_some()
            || saturating_op_named(&name.value).is_some())
    {
        cx.report(
            "built-in operations do not accept explicit type arguments".to_string(),
            span,
        );
        return Callee::Unresolved;
    }
    if !matches!(lookup, GlobalLookup::Rejected)
        && let Some(operation) = CheckedOperation::named(&name.value)
    {
        let Some(checked) = cx.checked_operations.filter(|checked| {
            globals.resolve_import(cx.current_module, "std") == Some(checked.standard_module)
        }) else {
            cx.report(
                format!(
                    "`{}` is unavailable because this analysis was not given the checked operations of the bundled `std` module",
                    name.value
                ),
                name.token.span,
            );
            return Callee::Unresolved;
        };
        let arity = operation.arity();
        if argument_count != arity {
            cx.report(
                format!(
                    "`{}` takes {arity} argument(s) but {argument_count} were supplied",
                    name.value
                ),
                name.token.span,
            );
            return Callee::Unresolved;
        }
        return Callee::Checked {
            operation,
            standard_module: checked.standard_module,
            helper_module: checked
                .helper_module
                .expect("checked operation call has its helper module"),
        };
    }
    // 組み込み名は予約名なので利用者関数としては受理されない。拒否済み宣言だけは先に黙らせる
    if !matches!(lookup, GlobalLookup::Rejected)
        && let Some(op) = wrapping_op_named(&name.value)
    {
        let arity = wrapping_arity(op);
        if argument_count != arity {
            let message = format!(
                "`{}` takes {arity} argument(s) but {argument_count} were supplied",
                name.value
            );
            cx.report(message, name.token.span);
            return Callee::Unresolved;
        }
        return Callee::Wrapping(op);
    }
    if !matches!(lookup, GlobalLookup::Rejected)
        && let Some(op) = saturating_op_named(&name.value)
    {
        if argument_count != 2 {
            cx.report(
                format!(
                    "`{}` takes 2 argument(s) but {argument_count} were supplied",
                    name.value
                ),
                name.token.span,
            );
            return Callee::Unresolved;
        }
        return Callee::Saturating(op);
    }
    match lookup {
        // 宣言時点で診断済み。引数個数まで検査すると 2 件目が付く
        GlobalLookup::Rejected => Callee::Unresolved,
        GlobalLookup::Missing => {
            cx.report(
                format!("undefined function `{}`", name.value),
                name.token.span,
            );
            Callee::Unresolved
        }
        GlobalLookup::Found((id, signature)) => {
            if !check_call_arity(name, signature.params.len(), argument_count, cx)
                && cx.globals.function_type_parameters(id).is_empty()
            {
                return Callee::Unresolved;
            }
            Callee::Function(id, signature.clone())
        }
    }
}

fn report_qualified_non_value(
    module: &Identifier,
    name: &Identifier,
    role: &str,
    span: Span,
    cx: &mut TypingContext<'_>,
) {
    let Some(target_module) = cx.globals.resolve_import(cx.current_module, &module.value) else {
        cx.report(
            format!("unknown module `{}`", module.value),
            module.token.span,
        );
        return;
    };
    let function = cx
        .globals
        .lookup_module_function(target_module, &name.value);
    let named_type = cx.globals.lookup_named_type(target_module, &name.value);
    let (kind, public) = match (function, named_type) {
        (GlobalLookup::Found((id, _)), _) => ("function", cx.globals.is_function_public(id)),
        (_, GlobalLookup::Found(id)) => (id.kind(), cx.globals.is_type_public(id)),
        (GlobalLookup::Rejected, _) | (_, GlobalLookup::Rejected) => return,
        _ => {
            cx.report(
                format!(
                    "undefined name `{}` in module `{}`",
                    name.value, module.value
                ),
                span,
            );
            return;
        }
    };
    if public {
        let article = if kind == "enum" { "an" } else { "a" };
        cx.report(
            format!("`{}` is {article} {kind}, not a {role}", name.value),
            span,
        );
    } else {
        cx.report(
            format!(
                "{kind} `{}` is not public in module `{}`",
                name.value, module.value
            ),
            name.token.span,
        );
    }
}

/// 修飾付きの呼び出し先を引き当てます。
fn resolve_qualified_callee<'a>(
    call: Span,
    module: &Identifier,
    name: &Identifier,
    argument_count: usize,
    cx: &mut TypingContext<'a>,
) -> Callee<'a> {
    if matches!(cx.owner, TypingOwner::Constant { .. }) {
        return super::const_eval::check::resolve_callee(Some(module), name, argument_count, cx)
            .map_or(Callee::Unresolved, |(id, signature)| {
                Callee::Function(id, signature)
            });
    }
    let Some(target_module) = cx.globals.resolve_import(cx.current_module, &module.value) else {
        cx.report(
            format!("unknown module `{}`", module.value),
            module.token.span,
        );
        return Callee::Unresolved;
    };

    // 修飾呼び出しは組み込み演算には解決しない
    let globals = cx.globals;
    let io = globals.io.as_ref().filter(|io| io.module == target_module);
    if let Some(io) = io
        && let Some(kind) = FormatKind::from_name(&name.value)
        && let Some(entry) = globals
            .source_types
            .formats
            .as_ref()
            .and_then(|calls| calls.get(call))
    {
        let entry = entry.map(|helper| (io.format_targets[&helper.name], &helper.plan));
        return Callee::Format { kind, entry };
    }
    let lookup = globals.lookup_module_function(target_module, &name.value);
    match lookup {
        GlobalLookup::Rejected => Callee::Unresolved,
        GlobalLookup::Missing => {
            cx.report(
                format!("undefined function `{}`", name.value),
                name.token.span,
            );
            Callee::Unresolved
        }
        GlobalLookup::Found((id, signature)) => {
            if !cx.globals.is_function_public(id) {
                report_private_function((&name.value, name.token.span), &module.value, cx);
                return Callee::Unresolved;
            }
            if let Some(target) = io.and_then(|io| io.empty_line_target(id, argument_count)) {
                cx.call_functions.direct_targets.insert(call, target);
                return Callee::Function(target, globals.signatures[target.0].clone());
            }
            let expected = signature.params.len();
            let accepts_empty = expected
                .checked_sub(1)
                .is_some_and(|empty| io.and_then(|io| io.empty_line_target(id, empty)).is_some());
            let arity_ok = if accepts_empty && expected != argument_count {
                report_call_arity(
                    name,
                    format!("{} or {expected}", expected - 1),
                    argument_count,
                    cx,
                );
                false
            } else {
                check_call_arity(name, expected, argument_count, cx)
            };
            if !arity_ok && globals.function_type_parameters(id).is_empty() {
                return Callee::Unresolved;
            }
            Callee::Function(id, signature.clone())
        }
    }
}

fn resolve_associated_callee(
    declaration: crate::ast::SourceDeclarationId,
    qualifier: Option<&Identifier>,
    type_name: &Identifier,
    name: &Identifier,
    argument_count: usize,
    cx: &mut TypingContext<'_>,
) -> Option<FunctionId> {
    let globals = cx.globals;
    let &(target, ty) = globals.traits.type_functions.by_source.get(&declaration)?;
    if declaration.module != cx.current_module {
        let module = qualifier.map_or_else(
            || method_module_name(declaration.module, globals),
            |qualifier| qualifier.value.clone(),
        );
        if !globals.is_type_public(ty) {
            let span = type_name.token.span;
            cx.report(
                format!(
                    "{} `{}` is not public in module `{module}`",
                    ty.kind(),
                    globals.type_name(ty),
                ),
                Span::new(
                    qualifier.map_or(span.start, |q| q.token.span.start),
                    span.end,
                ),
            );
            return None;
        }
        if !globals.is_function_public(target) {
            report_private_function((&name.value, name.token.span), &module, cx);
            return None;
        }
    }
    check_call_arity(
        name,
        globals.signatures[target.0].params.len(),
        argument_count,
        cx,
    )
    .then_some(target)
}

fn check_call_arity(
    name: &Identifier,
    expected: usize,
    supplied: usize,
    cx: &mut TypingContext<'_>,
) -> bool {
    if expected == supplied {
        return true;
    }
    report_call_arity(name, expected, supplied, cx);
    false
}

fn report_call_arity(
    name: &Identifier,
    expected: impl std::fmt::Display,
    supplied: usize,
    cx: &mut TypingContext<'_>,
) {
    cx.report(
        format!(
            "`{}` takes {expected} argument(s) but {supplied} were supplied",
            name.value,
        ),
        name.token.span,
    );
}

fn report_private_function((name, span): (&str, Span), module: &str, cx: &mut TypingContext<'_>) {
    cx.report(
        format!("function `{name}` is not public in module `{module}`"),
        span,
    );
}

/// 保留リテラルを目標の型で確定させます。
///
/// 目標と形が合わない場合は既定型で確定させ直します。演算子が受理しない型を名指しするには
/// 決まらなかった側にも型が要り、そこで諦めると誤りの理由を言えなくなるためです。
/// 値域違反として診断済みの場合だけ `None` を返します。
pub(super) fn finalize_operand(
    result: TypeResult,
    target: Option<&ResolvedType>,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    if matches!(result, TypeResult::Poisoned) {
        return None;
    }
    let expectation = match target {
        Some(ty) => Expectation::Value(ty),
        None => Expectation::AnyValue,
    };
    let before = cx.diagnostics.len();
    if let Some(ty) =
        result
            .clone()
            .finalize(expectation, cx.literals, cx.arithmetic, cx.diagnostics)
    {
        return Some(ty);
    }
    if cx.diagnostics.len() != before {
        return None;
    }
    result.finalize(
        Expectation::AnyValue,
        cx.literals,
        cx.arithmetic,
        cx.diagnostics,
    )
}

/// 添字アクセスの型を決めます。
///
/// 対象と添字はそれぞれ独立した原因になり得るので、片方が誤っていても両方を検査します。
fn type_index_access(
    chain: Span,
    array: &Expression,
    index: &Expression,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let before = cx.diagnostics.len();
    let coverage_before = cx.matches.coverage_diagnostics.len();
    let array_type = if let Some(typed) = type_bytes_object(array, cx) {
        if matches!(typed.object_type, ResolvedType::Str | ResolvedType::StrView)
            || cx.globals.is_owned_string(&typed.object_type)
        {
            let ty = cx.show(&typed.object_type);
            cx.report(
                format!("index the `{ty}` directly with `s[i]` to read one byte"),
                chain,
            );
            return TypeResult::Poisoned;
        }
        known_type(&typed.type_member(array.span(), cx))
    } else {
        projection_base_type(array, cx)
    };
    let index_type = operand_type(index, None, cx);

    let buffer = array_type
        .as_ref()
        .and_then(|ty| cx.globals.buffer_element(ty));
    let is_owned_string = array_type
        .as_ref()
        .is_some_and(|ty| cx.globals.is_owned_string(ty));
    let element = match &array_type {
        Some(ResolvedType::Array { element, .. }) => Some(element.as_ref().clone()),
        Some(ResolvedType::Slice { element, .. }) => Some(element.as_ref().clone()),
        Some(ResolvedType::Str | ResolvedType::StrView) => Some(ResolvedType::Int {
            width: IntWidth::W8,
            signed: false,
        }),
        Some(_) if is_owned_string => super::owned_string::record_access(
            chain,
            array,
            crate::types::StringAccess::Element,
            cx,
        )
        .then(|| primitive_type("u8").expect("u8 is a primitive type")),
        Some(ty) if buffer.is_some() => {
            super::allocator::record_buffer_access(chain, array, ty, BufferAccess::Element, cx)
                .then(|| buffer.clone().expect("the guard found an element type"))
        }
        Some(other) => {
            let name = cx.show(other);
            cx.report(format!("indexing does not accept `{name}`"), array.span());
            None
        }
        None => None,
    };
    let index_accepted = match &index_type {
        Some(ty) if ty.is_integer() => true,
        Some(ty) => {
            let name = cx.show(ty);
            cx.report(
                format!("an array index does not accept `{name}`"),
                index.span(),
            );
            false
        }
        None => false,
    };

    match (element, index_accepted) {
        (Some(element), true) => {
            let array_type = array_type
                .as_ref()
                .expect("an accepted index access must have a resolved array type");
            if let ResolvedType::Array { length, .. } = array_type
                && cx.diagnostics.len() == before
                && cx.matches.coverage_diagnostics.len() == coverage_before
            {
                let site = match eval_integer_const(index) {
                    Some(value) if (0..i128::from(*length)).contains(&value) => {
                        BoundsSite::Constant
                    }
                    Some(value) => {
                        cx.report(
                            format!(
                                "array index `{value}` is out of range for array of length {length}"
                            ),
                            index.span(),
                        );
                        return TypeResult::Poisoned;
                    }
                    None => BoundsSite::Runtime {
                        signed: index_type
                            .as_ref()
                            .is_some_and(ResolvedType::is_signed_integer),
                        length: BoundsLength::Fixed(*length),
                    },
                };
                cx.bounds_sites.push((chain, site));
            }
            // 定数の添字も実行時の検査を持つと、後続の引数が解放する前に値を読む計画になる。
            let dynamic = match array_type {
                ResolvedType::Slice { .. } => Some(("slice", BoundsLength::Slice(array.span()))),
                _ if buffer.is_some() => {
                    let array_name = cx.globals.is_owned_array(array_type);
                    let name = if array_name { "array" } else { "block" };
                    Some((name, BoundsLength::Buffer(array.span())))
                }
                _ => None,
            };
            if let Some((name, length)) = dynamic
                && cx.diagnostics.len() == before
                && cx.matches.coverage_diagnostics.len() == coverage_before
            {
                if let Some(value) = eval_integer_const(index)
                    && value < 0
                {
                    cx.report(
                        format!("{name} index `{value}` cannot be negative"),
                        index.span(),
                    );
                    return TypeResult::Poisoned;
                }
                cx.bounds_sites.push((
                    chain,
                    BoundsSite::Runtime {
                        signed: index_type
                            .as_ref()
                            .is_some_and(ResolvedType::is_signed_integer),
                        length,
                    },
                ));
            }
            if is_owned_string || matches!(array_type, ResolvedType::Str | ResolvedType::StrView) {
                if let Some(value) = eval_integer_const(index)
                    && value < 0
                {
                    cx.report(
                        format!("string index `{value}` cannot be negative"),
                        index.span(),
                    );
                    return TypeResult::Poisoned;
                }
                let signed = index_type
                    .as_ref()
                    .is_some_and(ResolvedType::is_signed_integer);
                cx.strings.indices.push((chain, StringIndexPlan { signed }));
            }
            if is_owned_string {
                record_known_expression(
                    index.span(),
                    index_type.as_ref().expect("integer index"),
                    cx,
                );
            }
            cx.call_results.record_access(chain, array, array_type);
            cx.evaluation.accesses.push((
                chain,
                AccessCandidate {
                    array: TypedOperand {
                        span: array.span(),
                        ty: array_type.clone(),
                    },
                    index: TypedOperand {
                        span: index.span(),
                        ty: index_type.expect("an accepted index has an integer type"),
                    },
                    result: element.clone(),
                },
            ));
            TypeResult::Known(element)
        }
        _ => TypeResult::Poisoned,
    }
}

struct TypedMember<'a> {
    object: &'a Expression,
    member: &'a Identifier,
    object_type: ResolvedType,
}

impl TypedMember<'_> {
    fn type_member(self, chain: Span, cx: &mut TypingContext<'_>) -> TypeResult {
        if self.object_type.contains_unknown() {
            TypeResult::Poisoned
        } else {
            type_member_of(chain, self.object, self.object_type, self.member, cx)
        }
    }
}

// Only projections may read a borrowed name here. Ordinary places still use slice_place_type.
fn projection_base_type(base: &Expression, cx: &mut TypingContext<'_>) -> Option<ResolvedType> {
    if borrowed_name(base, cx) {
        return text_operand(base, cx);
    }
    slice_place_type(base, cx)
}

fn type_bytes_object<'a>(
    place: &'a Expression,
    cx: &mut TypingContext<'_>,
) -> Option<TypedMember<'a>> {
    let Expression::MemberAccess { object, member, .. } = place else {
        return None;
    };
    (member.value == "bytes").then(|| TypedMember {
        object,
        member,
        object_type: projection_base_type(object, cx).unwrap_or(ResolvedType::Unknown),
    })
}

/// メンバアクセスの型を決めます。
fn type_member_access(
    chain: Span,
    object: &Expression,
    member: &Identifier,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let Some(object_type) = projection_base_type(object, cx) else {
        return TypeResult::Poisoned;
    };
    type_member_of(chain, object, object_type, member, cx)
}

fn type_member_of(
    chain: Span,
    object: &Expression,
    object_type: ResolvedType,
    member: &Identifier,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    if matches!(object_type, ResolvedType::Slice { .. }) {
        if member.value != "len" {
            cx.report(
                format!("a slice has no member `{}`", member.value),
                member.token.span,
            );
            return TypeResult::Poisoned;
        }
        return TypeResult::Known(ResolvedType::Int {
            width: IntWidth::W64,
            signed: true,
        });
    }
    if member.token.is_tuple_index() {
        let ResolvedType::Tuple(ref elements) = object_type else {
            cx.report(
                "tuple positional access requires a tuple".to_string(),
                member.token.span,
            );
            return TypeResult::Poisoned;
        };
        if !matches!(object, Expression::Identifier(_))
            && !matches!(object, Expression::MemberAccess { member, .. } if member.token.is_tuple_index())
            && !cx.call_functions.indirect.contains_key(&object.span())
        {
            cx.report(
                "tuple positional access requires a bound variable".to_string(),
                object.span(),
            );
            return TypeResult::Poisoned;
        }
        if let Some(ty) = member
            .value
            .parse::<usize>()
            .ok()
            .and_then(|index| elements.get(index))
        {
            let ty = ty.clone();
            cx.call_results.record_access(chain, object, &object_type);
            return TypeResult::Known(ty);
        }
        cx.report(
            format!(
                "tuple index out of range: `{}` for {} elements",
                member.value,
                elements.len()
            ),
            member.token.span,
        );
        return TypeResult::Poisoned;
    }
    if matches!(object_type, ResolvedType::Str | ResolvedType::StrView) {
        let ty = cx.show(&object_type);
        if member.value == "bytes" {
            cx.report(format!("borrow the bytes of a `{ty}` as `&s.bytes`"), chain);
            return TypeResult::Poisoned;
        }
        if member.value != "len" {
            cx.report(
                format!("`{ty}` has no member `{}`", member.value),
                member.token.span,
            );
            return TypeResult::Poisoned;
        }
        cx.strings.lengths.push(chain);
        cx.call_results.record_access(chain, object, &object_type);
        return TypeResult::Known(ResolvedType::Int {
            width: IntWidth::W64,
            signed: true,
        });
    }
    let ResolvedType::Struct(id) = object_type else {
        let name = cx.show(&object_type);
        cx.report(
            format!("member access does not accept `{name}`"),
            object.span(),
        );
        return TypeResult::Poisoned;
    };

    if cx.globals.is_owned_string(&object_type)
        && cx
            .globals
            .string
            .as_ref()
            .is_some_and(|binding| binding.module != cx.current_module)
        && matches!(member.value.as_str(), "len" | "capacity")
    {
        let access = if member.value == "len" {
            crate::types::StringAccess::Length
        } else {
            crate::types::StringAccess::Capacity
        };
        if !super::owned_string::record_access(chain, object, access, cx) {
            return TypeResult::Poisoned;
        }
        cx.call_results.record_access(chain, object, &object_type);
        return TypeResult::Known(primitive_type("i64").expect("i64 is a primitive type"));
    }
    if member.value != "len"
        && super::owned_string::report_internal_use(
            id,
            &format!("does not expose field `{}`", member.value),
            member.token.span,
            cx,
        )
    {
        return TypeResult::Poisoned;
    }
    if let Some(access) = cx.globals.buffer_quantity(&object_type, &member.value) {
        if !super::allocator::record_buffer_access(chain, object, &object_type, access, cx) {
            return TypeResult::Poisoned;
        }
        return TypeResult::Known(primitive_type("i64").expect("i64 is a primitive type"));
    }
    if super::owned_array::report_internal_use(
        id,
        &format!("does not expose field `{}`", member.value),
        member.token.span,
        cx,
    ) {
        return TypeResult::Poisoned;
    }
    if let Some(field_type) = type_struct_field(chain, object, id, member, cx) {
        return TypeResult::Known(field_type);
    }

    if super::allocator::report_internal_use(
        id,
        &format!("does not expose field `{}`", member.value),
        member.token.span,
        cx,
    ) {
        return TypeResult::Poisoned;
    }
    if let Some(schema) = cx.schema(id) {
        let message = format!("`{}` has no field `{}`", schema.name, member.value);
        cx.report(message, member.token.span);
    }
    TypeResult::Poisoned
}

fn type_struct_field(
    chain: Span,
    object: &Expression,
    id: StructId,
    member: &Identifier,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    let ty = cx.schema(id)?.field(&member.value)?.ty.clone();
    cx.call_results
        .record_access(chain, object, &ResolvedType::Struct(id));
    Some(ty)
}

/// 同梱モジュールが所有する型の組み立てや分解なら、診断して `true` を返します。
pub(super) fn report_bundled_internal_use(
    id: StructId,
    operation: &str,
    span: Span,
    cx: &mut TypingContext<'_>,
) -> bool {
    super::owned_string::report_internal_use(id, operation, span, cx)
        || super::allocator::report_internal_use(id, operation, span, cx)
        || super::owned_array::report_internal_use(id, operation, span, cx)
}

/// 構造体リテラルの型を決めます。
///
/// 各フィールドの値へは宣言された型を期待型として供給します。構造体名とフィールド名の
/// 誤りは名前解決が診断済みなので、ここでは値の型だけを見ます。
fn type_struct_literal(
    literal: Span,
    module: Option<&Identifier>,
    name: &Identifier,
    fields: &[(Identifier, Expression)],
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let id = if let Some(ty) = cx.globals.source_types.checked_type_at(literal) {
        match ty {
            ResolvedType::Struct(id) => Some(*id),
            ResolvedType::Unknown => None,
            other => {
                let actual = cx.show(other);
                cx.report(format!("`{actual}` is not a struct"), name.token.span);
                None
            }
        }
    } else {
        match module {
            Some(mod_ident) => {
                if let Some(target_module) = cx
                    .globals
                    .resolve_import(cx.current_module, &mod_ident.value)
                {
                    match cx.globals.lookup_module_struct(target_module, &name.value) {
                        GlobalLookup::Found(id) => {
                            if !cx.globals.is_struct_public(id) {
                                cx.report(
                                    format!(
                                        "struct `{}` is not public in module `{}`",
                                        name.value, mod_ident.value
                                    ),
                                    name.token.span,
                                );
                                None
                            } else {
                                Some(id)
                            }
                        }
                        GlobalLookup::Rejected => None,
                        GlobalLookup::Missing => {
                            cx.report(
                                format!("undefined struct `{}`", name.value),
                                name.token.span,
                            );
                            None
                        }
                    }
                } else {
                    cx.report(
                        format!("unknown module `{}`", mod_ident.value),
                        mod_ident.token.span,
                    );
                    None
                }
            }
            None => match cx
                .globals
                .lookup_module_struct(cx.current_module, &name.value)
            {
                GlobalLookup::Found(id) => Some(id),
                // 宣言時点で診断済み。フィールドの過不足まで見ると 2 件目が付く
                GlobalLookup::Rejected => None,
                GlobalLookup::Missing => {
                    if primitive_type(&name.value).is_some_and(|ty| ty.is_c_int()) {
                        cx.diagnostics
                            .push(c_int_position_diagnostic(&name.value, name.token.span));
                    } else {
                        cx.report(
                            format!("undefined struct `{}`", name.value),
                            name.token.span,
                        );
                    }
                    None
                }
            },
        }
    };

    let id = id.filter(|&id| {
        !report_bundled_internal_use(id, "cannot be constructed directly", name.token.span, cx)
    });
    if let Some(struct_id) = id {
        cx.struct_literals.record(literal, struct_id);
    }

    let mut complete = id.is_some();
    let mut typed_fields = Vec::with_capacity(fields.len());
    let mut specified: Vec<String> = Vec::new();
    for (field, value) in fields {
        let declared = check_struct_field(id, field, &mut specified, cx);
        if declared.is_none() {
            complete = false;
        }

        // 値そのものの誤りはフィールド名の誤りとは独立した原因なので、型付けは行う
        if declared.is_none() && cx.globals.source_types.concrete_check {
            check_without_array_context(value, cx);
            continue;
        }
        let Some(actual) = resolve_value(value, expected_or_failed(declared.as_ref()), cx) else {
            complete = false;
            continue;
        };
        let Some(declared) = declared else {
            continue;
        };
        if actual != declared {
            let expected = cx.show(&declared);
            let found = cx.show(&actual);
            cx.report(
                format!("expected `{expected}`, found `{found}`"),
                value.span(),
            );
            complete = false;
        } else {
            typed_fields.push(TypedOperand {
                span: value.span(),
                ty: actual,
            });
        }
    }

    if let Some(id) = id {
        complete &= report_missing_fields(id, name, &specified, cx);
    }

    match id {
        Some(id) if complete => {
            let ty = ResolvedType::Struct(id);
            cx.evaluation.aggregates.push((
                literal,
                AggregateCandidate {
                    ty: ty.clone(),
                    members: typed_fields,
                },
            ));
            TypeResult::Known(ty)
        }
        _ => TypeResult::Poisoned,
    }
}

/// 構造体リテラルのフィールド 1 個を検査し、宣言された型を返します。
fn check_struct_field(
    id: Option<StructId>,
    field: &Identifier,
    specified: &mut Vec<String>,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    if specified.contains(&field.value) {
        cx.report(
            format!("duplicate field declaration `{}`", field.value),
            field.token.span,
        );
        return None;
    }
    specified.push(field.value.clone());

    let schema = cx.schema(id?)?;
    if let Some(declared) = schema.field(&field.value) {
        return Some(declared.ty.clone());
    }

    let message = format!("`{}` has no field `{}`", schema.name, field.value);
    cx.report(message, field.token.span);
    None
}

/// 与えられなかったフィールドを 1 件にまとめて報告します。
fn report_missing_fields(
    id: StructId,
    name: &Identifier,
    specified: &[String],
    cx: &mut TypingContext<'_>,
) -> bool {
    let Some(schema) = cx.schema(id) else {
        return false;
    };
    let missing: Vec<&str> = schema
        .fields
        .iter()
        .map(|field| field.name.as_str())
        .filter(|declared| !specified.iter().any(|given| given == declared))
        .collect();
    if missing.is_empty() {
        return true;
    }

    let message = format!(
        "`{}` literal is missing field(s) `{}`",
        schema.name,
        missing.join("`, `")
    );
    cx.report(message, name.token.span);
    false
}

pub(super) fn type_tuple_assignment(
    site: Span,
    destinations: &[Identifier],
    value: &Expression,
    cx: &mut TypingContext<'_>,
) {
    if destinations.len() < 2 {
        cx.diagnostics.push(Diagnostic::new(
            "tuple assignment requires at least two destinations",
            site,
        ));
    }
    let mut seen = HashSet::new();
    let mut types = Vec::new();
    for name in destinations {
        if super::const_eval::runtime::reject_place(
            &Expression::Identifier(name.clone()),
            "assign to",
            cx,
        ) {
            types.push(ResolvedType::Unknown);
            continue;
        }
        cx.references.record_use(name, cx.scopes);
        cx.defer_names.record_local(name, cx.scopes);
        let Some(ty) = cx.scopes.resolve(name, cx.diagnostics) else {
            types.push(ResolvedType::Unknown);
            continue;
        };
        match cx.scopes.binding_origin(&name.value) {
            Some(BindingOrigin::Local(Mutability::Mutable)) => {
                if !seen.insert(cx.scopes.binding_declaration(&name.value).unwrap()) {
                    cx.diagnostics.push(Diagnostic::new(
                        format!("duplicate tuple assignment destination `{}`", name.value),
                        name.token.span,
                    ));
                }
            }
            Some(BindingOrigin::Local(Mutability::Immutable)) => {
                cx.diagnostics.push(Diagnostic::new(
                    format!("cannot assign to immutable variable `{}`", name.value),
                    name.token.span,
                ));
            }
            Some(BindingOrigin::Parameter(_) | BindingOrigin::ReferenceParameter(_)) => {
                cx.diagnostics.push(Diagnostic::new(
                    format!("tuple assignment destination `{}` must be a mutable local, not a parameter", name.value),
                    name.token.span,
                ));
            }
            None => unreachable!("resolved binding has no origin"),
        }
        types.push(ty);
    }
    let expected = ResolvedType::Tuple(types);
    let expectation = expected_or_failed((!expected.contains_unknown()).then_some(&expected));
    if let Some(actual) = resolve_value(value, expectation, cx)
        && !expected.contains_unknown()
        && actual != expected
    {
        cx.diagnostics.push(Diagnostic::new(
            format!(
                "expected `{}`, found `{}`",
                display_type(&expected, cx.globals),
                display_type(&actual, cx.globals)
            ),
            value.span(),
        ));
    }
}

/// 要素の型を決められない集成体で、要素を検査するときの期待です。
fn without_element_type(expectation: Expectation<'_>) -> Expectation<'static> {
    match expectation {
        Expectation::Failed => Expectation::Failed,
        Expectation::Undetermined => Expectation::Undetermined,
        Expectation::Value(ty) if ty.contains_unknown() => Expectation::Failed,
        _ => Expectation::AnyValue,
    }
}

fn type_tuple_literal(
    literal: Span,
    elements: &[Expression],
    expectation: Expectation<'_>,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let expected = match expectation {
        Expectation::Value(ResolvedType::Tuple(types)) => Some(types.as_slice()),
        _ => None,
    };
    let element_fallback = without_element_type(expectation);
    let mut types = Vec::with_capacity(elements.len());
    let mut valid = true;
    for (index, value) in elements.iter().enumerate() {
        let supply = expected.and_then(|types| types.get(index));
        let expectation = supply.map_or(element_fallback, Expectation::Value);
        let Some(actual) = resolve_value(value, expectation, cx) else {
            valid = false;
            continue;
        };
        if supply.is_none()
            && let Some(kind) = actual.first_c_int()
        {
            cx.diagnostics
                .push(c_int_position_diagnostic(kind.cytlus_name(), value.span()));
            valid = false;
            continue;
        }
        if let Some(expected) = supply
            && actual != *expected
        {
            cx.report(
                format!(
                    "expected `{}`, found `{}`",
                    cx.show(expected),
                    cx.show(&actual)
                ),
                value.span(),
            );
            valid = false;
        }
        types.push(actual);
    }
    if let Some(expected) = expected
        && expected.len() != elements.len()
    {
        cx.report(
            format!(
                "expected {} elements, found {}",
                expected.len(),
                elements.len()
            ),
            literal,
        );
        valid = false;
    }
    if !valid {
        return TypeResult::Poisoned;
    }
    let members = elements
        .iter()
        .zip(&types)
        .map(|(value, ty)| TypedOperand {
            span: value.span(),
            ty: ty.clone(),
        })
        .collect();
    let ty = ResolvedType::Tuple(types);
    if cx.move_kinds.contains_move(&ty) {
        cx.report(
            "tuple element types cannot contain move types".to_string(),
            literal,
        );
        return TypeResult::Poisoned;
    }
    cx.declarations.aggregate_uses.push((literal, ty.clone()));
    cx.evaluation.aggregates.push((
        literal,
        AggregateCandidate {
            ty: ty.clone(),
            members,
        },
    ));
    TypeResult::Known(ty)
}

/// 配列リテラルの型を決めます。
///
/// 要素の型は注釈からしか来ません。`[1, 2]` だけを見て要素型を決めると、`i32` を選んだ
/// 根拠がリテラルの既定型でしかなく、書き手が意図した型と食い違ったまま C まで通ります。
fn type_array_literal(
    literal: Span,
    elements: &[Expression],
    repeat: Option<ArrayLengthSyntax>,
    expectation: Expectation<'_>,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let Expectation::Value(ResolvedType::Array { element, length }) = expectation else {
        let expectation = without_element_type(expectation);
        let errors_before = cx.diagnostics.len();
        let mut checked = Vec::with_capacity(elements.len());
        for value in elements {
            checked.push(super::closure_typing::check_untyped_storage(
                value,
                expectation,
                cx,
            ));
        }
        if cx.diagnostics.len() != errors_before {
            return TypeResult::Poisoned;
        }
        for (value, result) in elements.iter().zip(checked) {
            let actual = match result {
                Some(result) => known_type(&result),
                None => resolve_value(value, expectation, cx),
            };
            if let Some(kind) = actual.as_ref().and_then(ResolvedType::first_c_int) {
                cx.diagnostics
                    .push(c_int_position_diagnostic(kind.cytlus_name(), value.span()));
            }
        }
        if cx.diagnostics.len() != errors_before || matches!(expectation, Expectation::Undetermined)
        {
            return TypeResult::Poisoned;
        }
        report_unsupported(cx, "an array literal without a type annotation", literal);
        return TypeResult::Poisoned;
    };

    if let Some(repeat) = repeat {
        return super::array_repeat::type_repeat_literal(
            literal,
            &elements[0],
            repeat,
            element,
            *length,
            cx,
        );
    }

    let mut all_elements_typed = true;
    for value in elements {
        let Some(actual) = operand_type(value, Some(element), cx) else {
            all_elements_typed = false;
            continue;
        };
        if actual != **element {
            let expected = cx.show(element);
            let found = cx.show(&actual);
            cx.report(
                format!("expected `{expected}`, found `{found}`"),
                value.span(),
            );
            all_elements_typed = false;
        }
    }

    if elements.len() as u64 != *length {
        let count = elements.len();
        cx.report(
            format!("expected {length} elements, found {count}"),
            literal,
        );
        return TypeResult::Poisoned;
    }
    if !all_elements_typed {
        return TypeResult::Poisoned;
    }

    let ty = ResolvedType::Array {
        element: element.clone(),
        length: *length,
    };
    cx.evaluation.aggregates.push((
        literal,
        AggregateCandidate {
            ty: ty.clone(),
            members: elements
                .iter()
                .map(|value| TypedOperand {
                    span: value.span(),
                    ty: element.as_ref().clone(),
                })
                .collect(),
        },
    ));
    TypeResult::Known(ty)
}

/// 代入先の形。
///
/// field・添字を何段たどっても最初の識別子（root）を保持する。名前解決や型は見ない。
enum AssignTarget<'a> {
    /// `part`は、rootそのものではなくfield・要素を経由した更新であること。診断の文言だけが使う。
    Place {
        root: &'a Identifier,
        part: bool,
    },
    NotAPlace,
}

/// 代入の左辺を分類します。括弧はASTに残らないため、専用の分岐は無い。
fn assignment_place(left: &Expression) -> AssignTarget<'_> {
    fn part_root(expr: &Expression) -> AssignTarget<'_> {
        match expr {
            Expression::Identifier(root) => AssignTarget::Place { root, part: true },
            Expression::MemberAccess { member, .. } if member.token.is_tuple_index() => {
                AssignTarget::NotAPlace
            }
            Expression::MemberAccess { object, .. } => part_root(object),
            Expression::IndexAccess { array, .. } => part_root(array),
            _ => AssignTarget::NotAPlace,
        }
    }

    match left {
        Expression::Identifier(root) => AssignTarget::Place { root, part: false },
        _ => part_root(left),
    }
}

// 場所や可変性の誤りとは独立に値の使用を診断する。辺の型検査が失敗した場合は重ねない。
fn assignment_result(
    result: TypeResult,
    expectation: Expectation<'_>,
    site: Span,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    if matches!(expectation, Expectation::Statement) || matches!(result, TypeResult::Poisoned) {
        return result;
    }
    cx.report("assignment does not produce a value".to_string(), site);
    TypeResult::Poisoned
}

fn type_assign(
    assignment: Span,
    left: &Expression,
    value: &Expression,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    if super::const_eval::runtime::reject_place(left, "assign to", cx) {
        resolve_value(value, Expectation::Failed, cx);
        return TypeResult::Known(ResolvedType::Unit);
    }
    if let Expression::QualifiedName { module, name } = left {
        report_qualified_non_value(module, name, "variable", left.span(), cx);
        resolve_value(value, Expectation::Failed, cx);
        return TypeResult::Known(ResolvedType::Unit);
    }

    let AssignTarget::Place { root, part } = assignment_place(left) else {
        cx.report(
            "invalid left-hand side of assignment".to_string(),
            left.span(),
        );
        // 左辺の型は右辺のリテラルへの手掛かりとしてだけ渡す。渡さないと`g() = 3000000000`
        // （`g`は`i64`を返す）のリテラルが既定の`i32`に収まらないという派生診断が出る。
        let hint = operand_type(left, None, cx).filter(|ty| *ty != ResolvedType::Unit);
        resolve_value(value, hint_or_failed(value, hint.as_ref(), cx.globals), cx);
        return TypeResult::Known(ResolvedType::Unit);
    };

    let Some(target) = slice_place_type(left, cx) else {
        check_without_array_context(value, cx);
        return TypeResult::Poisoned;
    };
    if report_unassignable_projection(left, cx) {
        resolve_value(value, hint_or_failed(value, Some(&target), cx.globals), cx);
        return TypeResult::Known(ResolvedType::Unit);
    }
    let place_is_mutable = check_place_update(root, part, left.span(), PlaceUpdate::Assignment, cx);

    if matches!(target, ResolvedType::Slice { .. }) {
        if place_is_mutable {
            report_slice_assignment(left, cx);
        }
        check_without_array_context(value, cx);
        return TypeResult::Known(ResolvedType::Unit);
    }

    if place_is_mutable && is_slice_length(left, cx) {
        report_slice_assignment(left, cx);
        resolve_value(value, hint_or_failed(value, Some(&target), cx.globals), cx);
        return TypeResult::Known(ResolvedType::Unit);
    }

    let Some(actual) = operand_type(value, Some(&target), cx) else {
        return TypeResult::Poisoned;
    };
    if actual != target {
        let expected = cx.show(&target);
        let found = cx.show(&actual);
        cx.report(
            format!("expected `{expected}`, found `{found}`"),
            value.span(),
        );
        return TypeResult::Poisoned;
    }

    if place_is_mutable && !matches!(target, ResolvedType::Array { .. }) {
        cx.evaluation.assignments.push((
            assignment,
            AssignmentCandidate {
                place: TypedOperand {
                    span: left.span(),
                    ty: target.clone(),
                },
                value: value.span(),
                capture_old_value: false,
            },
        ));
    }

    if place_is_mutable && matches!(target, ResolvedType::Array { .. }) {
        let anchors = place_anchors(left, root, cx, false);
        let literal = value.listed_elements().map(|_| value.span());
        cx.array_assignments.record(
            assignment,
            ArrayAssignPlan {
                ty: target,
                anchors,
                literal,
            },
        );
    }

    TypeResult::Known(ResolvedType::Unit)
}

/// 複合代入式（`x += 1`, `arr[i] <<= 2` 等）の型を検査し、計画を登録します。
fn type_compound_assign(
    site: Span,
    token: &Token,
    operator: &str,
    left: &Expression,
    right: &Expression,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let base_op = operator.strip_suffix('=').unwrap_or(operator);
    let kind = BinaryKind::of(base_op)
        .unwrap_or_else(|| unreachable!("unsupported compound assign operator `{operator}`"));

    if super::const_eval::runtime::reject_place(left, "assign to", cx) {
        resolve_value(right, Expectation::Failed, cx);
        return TypeResult::Known(ResolvedType::Unit);
    }
    if let Expression::QualifiedName { module, name } = left {
        report_qualified_non_value(module, name, "variable", left.span(), cx);
        resolve_value(right, Expectation::Failed, cx);
        return TypeResult::Known(ResolvedType::Unit);
    }

    let AssignTarget::Place { root, part } = assignment_place(left) else {
        cx.report(
            "invalid left-hand side of assignment".to_string(),
            left.span(),
        );
        let hint = operand_type(left, None, cx).filter(|ty| *ty != ResolvedType::Unit);
        resolve_value(right, hint_or_failed(right, hint.as_ref(), cx.globals), cx);
        return TypeResult::Known(ResolvedType::Unit);
    };

    let left_ty = if matches!(left, Expression::Identifier(name)
        if matches!(cx.scopes.resolved_binding_type(&name.value),
            Some(ResolvedType::Slice { access: ReferenceAccess::Mutable, .. })))
    {
        slice_place_type(left, cx)
    } else {
        operand_type(left, None, cx)
    };
    let Some(left_ty) = left_ty else {
        resolve_value(right, Expectation::Failed, cx);
        return TypeResult::Poisoned;
    };

    if report_unassignable_projection(left, cx) {
        resolve_value(right, hint_or_failed(right, Some(&left_ty), cx.globals), cx);
        return TypeResult::Known(ResolvedType::Unit);
    }

    let place_is_mutable = check_place_update(root, part, left.span(), PlaceUpdate::Assignment, cx);

    if place_is_mutable
        && (matches!(left_ty, ResolvedType::Slice { .. }) || is_slice_length(left, cx))
    {
        report_slice_assignment(left, cx);
        resolve_value(right, Expectation::Failed, cx);
        return TypeResult::Known(ResolvedType::Unit);
    }

    // `place = place op e` の右辺 `place op e` を `type_infix` が型付けするのと同じ手順にする。
    // 受理しない型を右辺へ伝播させず、`Unit` などの拒否も演算子の診断として出す。
    let supply = kind.accepts(&left_ty).then(|| left_ty.clone());
    let right_result = match &supply {
        Some(ty) => type_expression(right, Expectation::Value(ty), cx),
        None => type_expression(right, Expectation::AnyValue, cx),
    };
    if matches!(right_result, TypeResult::Poisoned) {
        return TypeResult::Poisoned;
    }
    let right_ty = match known_type(&right_result) {
        Some(ty) => ty,
        None => match finalize_operand(right_result, supply.as_ref(), cx) {
            Some(ty) => ty,
            None => return TypeResult::Poisoned,
        },
    };

    if let Some(op) = bounded_binary_op(base_op, &left_ty, &right_ty, cx) {
        if !check_arithmetic_types(&left_ty, &right_ty, token.span, cx) {
            return TypeResult::Poisoned;
        }
        if place_is_mutable {
            cx.record_bound_arithmetic(site, BoundArithmetic::CompoundAssign(op));
        }
        return TypeResult::Known(ResolvedType::Unit);
    }

    if let Some((_, ty @ ResolvedType::CInt(_))) = [(left, &left_ty), (right, &right_ty)]
        .into_iter()
        .find(|(_, ty)| matches!(ty, ResolvedType::CInt(_)))
    {
        let name = cx.show(ty);
        cx.report(c_int_operator_unsupported(&name, operator), token.span);
        return TypeResult::Poisoned;
    }

    // 整数限定演算へ浮動小数を渡した場合は、オペランドではなく演算子そのものを拒否する
    if matches!(
        kind,
        BinaryKind::Remainder | BinaryKind::Shift | BinaryKind::Bitwise
    ) && (left_ty.is_float() || right_ty.is_float())
    {
        let float = if left_ty.is_float() {
            &left_ty
        } else {
            &right_ty
        };
        let name = cx.show(float);
        cx.report(format!("`{base_op}` does not accept `{name}`"), token.span);
        return TypeResult::Poisoned;
    }

    let mut refused = false;
    for (operand, ty) in [(left, &left_ty), (right, &right_ty)] {
        if kind.accepts(ty) {
            continue;
        }
        refused = true;
        let name = cx.show(ty);
        cx.report(
            format!("`{base_op}` does not accept `{name}`"),
            operand.span(),
        );
    }
    if refused {
        return TypeResult::Poisoned;
    }

    if let Some(poisoned) = report_zero_divisor(kind, base_op, right, cx) {
        return poisoned;
    }

    if !check_arithmetic_types(&left_ty, &right_ty, token.span, cx) {
        return TypeResult::Poisoned;
    }

    if kind == BinaryKind::Shift
        && let Some(count) = eval_integer_const(right)
    {
        let ResolvedType::Int { width, signed } = &left_ty else {
            unreachable!("a shift operand accepted by BinaryKind::Shift is an integer");
        };
        if report_shift_count(*width, *signed, count, right.span(), cx.diagnostics) {
            return TypeResult::Poisoned;
        }
    }

    if let (BinaryKind::Arithmetic | BinaryKind::Remainder | BinaryKind::Shift, true) =
        (kind, left_ty.is_integer())
    {
        cx.arithmetic.record(
            site,
            ArithmeticPlan {
                op: checked_op_of(base_op),
                ty: left_ty.clone(),
            },
        );
    }

    if kind == BinaryKind::Bitwise {
        let ResolvedType::Int { width, signed } = &left_ty else {
            unreachable!("a bitwise operand accepted by BinaryKind::Bitwise is an integer");
        };
        cx.arithmetic.record_bitwise(
            site,
            BitwisePlan {
                op: bitwise_op_of(base_op),
                width: *width,
                signed: *signed,
            },
        );
    }

    if kind == BinaryKind::Arithmetic
        && let ResolvedType::Float(width) = left_ty
    {
        cx.arithmetic.record_float(
            site,
            FloatPlan {
                op: float_op_of(base_op),
                width,
            },
        );
    }

    if place_is_mutable {
        cx.evaluation.assignments.push((
            site,
            AssignmentCandidate {
                place: TypedOperand {
                    span: left.span(),
                    ty: left_ty,
                },
                value: right.span(),
                capture_old_value: cx.is_bound_arithmetic(site),
            },
        ));
    }

    TypeResult::Known(ResolvedType::Unit)
}

/// 束縛の可変性によらず代入できない場所なので、可変性の診断より先に拒否します。
fn report_unassignable_projection(place: &Expression, cx: &mut TypingContext<'_>) -> bool {
    let span = place.span();
    let message = if let Some(access) = super::owned_string::external_access(place, cx) {
        format!(
            "the {} of a `string.String` cannot be assigned; change it with the string operations",
            access.quantity()
        )
    } else if cx.strings.index_at(span).is_some() || cx.strings.is_length(span) {
        let ty = projected_text_type(place, cx);
        format!("the bytes and length of a `{ty}` cannot be assigned")
    } else if let Some((quantity, operation)) = super::allocator::read_only_quantity(place, cx) {
        format!("the {quantity} cannot be assigned; change it with {operation}")
    } else {
        return false;
    };
    cx.report(message, span);
    true
}

fn report_slice_assignment(place: &Expression, cx: &mut TypingContext<'_>) {
    cx.report(
        "the body and length of a slice cannot be assigned".to_string(),
        place.span(),
    );
}

enum PlaceUpdate {
    Assignment,
    MutableReference,
}

/// 型付けに成功した代入先について、root束縛の可変性を検査します。
///
/// 型によらず同じ規則を適用し、更新できる場合だけ`true`を返します。
fn check_place_update(
    root: &Identifier,
    part: bool,
    span: Span,
    operation: PlaceUpdate,
    cx: &mut TypingContext<'_>,
) -> bool {
    // 左辺の型付けが成功していれば root は解決済みなので、由来は必ず引ける
    let Some(origin) = cx.scopes.binding_origin(&root.value) else {
        return false;
    };
    if origin.mutability() == Mutability::Mutable {
        return true;
    }
    if matches!(operation, PlaceUpdate::MutableReference) {
        cx.report(
            format!(
                "cannot create mutable reference to immutable place `{}`",
                root.value
            ),
            span,
        );
        return false;
    }
    let what = if part { "a field or element of " } else { "" };
    let message = match origin {
        BindingOrigin::Local(_) => {
            format!("cannot assign to {what}immutable variable `{}`", root.value)
        }
        BindingOrigin::Parameter(_) | BindingOrigin::ReferenceParameter(_) => format!(
            "cannot assign to {what}parameter `{}`; parameters are immutable",
            root.value
        ),
    };
    cx.report(message, span);
    false
}

/// 型付け済みの代入先から、右辺より先に評価結果を固定する添字アクセスを得ます。
///
/// 主経路だけをroot側からたどり、添字式の内部は走査しません。型付けは再実行せず、
/// ScopeStackと構造体schemaから型を投影します。
fn place_anchors(
    place: &Expression,
    root: &Identifier,
    cx: &TypingContext<'_>,
    include_static: bool,
) -> Vec<PlaceAnchor> {
    fn project(
        expression: &Expression,
        root: &Identifier,
        cx: &TypingContext<'_>,
        include_static: bool,
        anchors: &mut Vec<PlaceAnchor>,
    ) -> ResolvedType {
        match expression {
            Expression::Identifier(identifier) => {
                debug_assert_eq!(identifier.value, root.value);
                cx.scopes
                    .resolved_binding_type(&root.value)
                    .cloned()
                    .unwrap_or_else(|| {
                        panic!(
                            "resolved type for assignment root `{}` disappeared after typing",
                            root.value
                        )
                    })
            }
            Expression::MemberAccess { object, member, .. } => {
                let object_ty = project(object, root, cx, include_static, anchors);
                let ResolvedType::Struct(id) = object_ty else {
                    panic!("typed assignment member base was not a struct")
                };
                cx.schema(id)
                    .and_then(|schema| schema.field(&member.value))
                    .map(|field| field.ty.clone())
                    .unwrap_or_else(|| {
                        panic!(
                            "typed assignment field `{}` disappeared from its struct",
                            member.value
                        )
                    })
            }
            Expression::IndexAccess { array, index, .. } => {
                let array_ty = project(array, root, cx, include_static, anchors);
                let element = match array_ty {
                    ResolvedType::Array { element, .. } | ResolvedType::Slice { element, .. } => {
                        *element
                    }
                    ty => cx.globals.buffer_element(&ty).unwrap_or_else(|| {
                        panic!("typed assignment index base was not an array, slice or buffer")
                    }),
                };
                if include_static
                    || !matches!(
                        index.as_ref(),
                        Expression::IntegerLiteral { .. } | Expression::Identifier(_)
                    )
                    || cx.bounds_sites.iter().any(|(site, bounds)| {
                        *site == expression.span() && matches!(bounds, BoundsSite::Runtime { .. })
                    })
                {
                    anchors.push(PlaceAnchor {
                        access: expression.span(),
                        ty: element.clone(),
                    });
                }
                element
            }
            _ => panic!("typed assignment place had no projectable root path"),
        }
    }

    let mut anchors = Vec::new();
    project(place, root, cx, include_static, &mut anchors);
    anchors
}

/// 未対応の機能を、機能を指す語とともに報告します。
#[track_caller]
fn report_unsupported(cx: &mut TypingContext<'_>, feature: &str, span: Span) {
    cx.report(format!("{feature} is unsupported"), span);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Statement;
    use crate::lexer::Lexer;
    use crate::parser::Parser;
    use crate::semantic::{FunctionId, FunctionSignature, ResolvedGlobals, ScopeStack};
    use crate::token::TokenType;
    use crate::types::{BitwiseOp, ResolvedStructField, WrappingOp};
    use std::collections::HashSet;

    // --- ArithmeticTableのbitwise不変条件 ---
    //
    // 複数site・checked/floatとの重複といった不変条件を、書き手の型付けと独立に検査する。

    #[test]
    fn duplicate_bitwise_registration_at_the_same_site_is_not_well_formed() {
        let mut table = ArithmeticTable::default();
        let site = Span::new(5, 9);
        table.record_bitwise(
            site,
            BitwisePlan {
                op: BitwiseOp::And,
                width: IntWidth::W32,
                signed: true,
            },
        );
        table.record_bitwise(
            site,
            BitwisePlan {
                op: BitwiseOp::Or,
                width: IntWidth::W8,
                signed: false,
            },
        );

        assert!(!table.bitwise_sites_are_well_formed());
    }

    #[test]
    fn a_bitwise_site_sharing_a_span_with_a_checked_site_is_not_well_formed() {
        let mut table = ArithmeticTable::default();
        let site = Span::new(10, 15);
        table.record(
            site,
            ArithmeticPlan {
                op: CheckedOp::Add,
                ty: ResolvedType::Int {
                    width: IntWidth::W32,
                    signed: true,
                },
            },
        );
        table.record_bitwise(
            site,
            BitwisePlan {
                op: BitwiseOp::Xor,
                width: IntWidth::W32,
                signed: true,
            },
        );

        assert!(!table.bitwise_sites_are_well_formed());
    }

    #[test]
    fn a_bitwise_site_sharing_a_span_with_a_float_site_is_not_well_formed() {
        let mut table = ArithmeticTable::default();
        let site = Span::new(20, 24);
        table.record_float(
            site,
            FloatPlan {
                op: FloatOp::Add,
                width: FloatWidth::F32,
            },
        );
        table.record_bitwise(
            site,
            BitwisePlan {
                op: BitwiseOp::And,
                width: IntWidth::W32,
                signed: false,
            },
        );

        assert!(!table.bitwise_sites_are_well_formed());
    }

    // --- ArithmeticTableのwrapping不変条件 ---

    fn wrapping_add_i32() -> WrappingPlan {
        WrappingPlan {
            op: WrappingOp::Add,
            width: IntWidth::W32,
            signed: true,
        }
    }

    #[test]
    fn a_wrapping_table_with_distinct_sites_is_well_formed_and_readable() {
        let mut table = ArithmeticTable::default();
        let first = Span::new(1, 5);
        let second = Span::new(6, 12);
        let neg = WrappingPlan {
            op: WrappingOp::Neg,
            width: IntWidth::W8,
            signed: true,
        };
        table.record_wrapping(first, wrapping_add_i32());
        table.record_wrapping(second, neg);

        assert!(table.wrapping_sites_are_well_formed());
        assert_eq!(table.wrapping_plan_at(first), Some(&wrapping_add_i32()));
        assert_eq!(table.wrapping_plan_at(second), Some(&neg));
        assert_eq!(table.wrapping_plan_at(Span::new(0, 1)), None);
        assert_eq!(
            table.wrapping_operation_sites(),
            &[(first, wrapping_add_i32()), (second, neg)]
        );
    }

    #[test]
    fn an_empty_wrapping_column_is_well_formed() {
        assert!(ArithmeticTable::default().wrapping_sites_are_well_formed());
    }

    #[test]
    fn duplicate_wrapping_registration_at_the_same_site_is_not_well_formed() {
        let mut table = ArithmeticTable::default();
        let site = Span::new(5, 9);
        table.record_wrapping(site, wrapping_add_i32());
        table.record_wrapping(
            site,
            WrappingPlan {
                op: WrappingOp::Mul,
                width: IntWidth::W8,
                signed: false,
            },
        );

        assert!(!table.wrapping_sites_are_well_formed());
    }

    #[test]
    fn a_wrapping_site_sharing_a_span_with_a_checked_site_is_not_well_formed() {
        let mut table = ArithmeticTable::default();
        let site = Span::new(10, 15);
        table.record(
            site,
            ArithmeticPlan {
                op: CheckedOp::Add,
                ty: ResolvedType::Int {
                    width: IntWidth::W32,
                    signed: true,
                },
            },
        );
        table.record_wrapping(site, wrapping_add_i32());

        assert!(!table.wrapping_sites_are_well_formed());
    }

    #[test]
    fn a_wrapping_site_sharing_a_span_with_a_float_site_is_not_well_formed() {
        let mut table = ArithmeticTable::default();
        let site = Span::new(20, 24);
        table.record_float(
            site,
            FloatPlan {
                op: FloatOp::Add,
                width: FloatWidth::F32,
            },
        );
        table.record_wrapping(site, wrapping_add_i32());

        assert!(!table.wrapping_sites_are_well_formed());
    }

    #[test]
    fn a_wrapping_site_sharing_a_span_with_a_bitwise_site_is_not_well_formed() {
        let mut table = ArithmeticTable::default();
        let site = Span::new(30, 34);
        table.record_bitwise(
            site,
            BitwisePlan {
                op: BitwiseOp::And,
                width: IntWidth::W32,
                signed: true,
            },
        );
        table.record_wrapping(site, wrapping_add_i32());

        assert!(!table.wrapping_sites_are_well_formed());
    }

    /// 名前だけを持つ識別子を作ります。位置はテストでは使いません。
    fn identifier(name: &str) -> Identifier {
        Identifier {
            token: Token {
                token_type: TokenType::Ident(name.to_string()),
                literal: name.to_string(),
                span: Span::new(0, name.len()),
            },
            value: name.to_string(),
        }
    }

    /// 与えた束縛だけを持つスコープを作ります。
    fn scope_of(bindings: &[(&str, ResolvedType)]) -> ScopeStack {
        let mut scopes = ScopeStack::new();
        scopes.enter_scope();
        let reserved = HashSet::new();
        for (name, ty) in bindings {
            scopes.declare_parameter(
                &identifier(name),
                Mutability::Immutable,
                &reserved,
                &reserved,
                ty.clone(),
            );
        }
        scopes
    }

    /// 与えた構造体と関数だけを持つ global 表を作ります。
    fn globals_of(
        structs: &[StructSchema],
        functions: &[(&str, FunctionSignature)],
    ) -> ResolvedGlobals {
        ResolvedGlobals {
            string: None,
            array: None,
            io: None,
            alloc: None,
            callback_functions: HashSet::new(),
            extern_layouts: HashMap::new(),
            nullable_opaque_returns: HashMap::new(),
            opaque: Default::default(),
            type_impl_headers: Default::default(),
            traits: Default::default(),
            function_bounds: Vec::new(),
            invalid_function_bounds: HashSet::new(),
            has_prior_diagnostics: false,
            constants: Default::default(),
            array_lengths: Default::default(),
            type_declarations: Vec::new(),
            struct_origins: structs
                .iter()
                .enumerate()
                .map(
                    |(index, _)| crate::semantic::generic_types::ConcreteOrigin {
                        declaration: crate::semantic::generic_types::NamedTypeDeclId::Struct(index),
                        arguments: Vec::new(),
                    },
                )
                .collect(),
            enum_origins: Vec::new(),
            source_types: crate::semantic::generic_types::SourceTypeUses::default(),
            enums: Vec::new(),
            enum_names: Vec::new(),
            enum_public: Vec::new(),
            rejected_enum_names: Vec::new(),
            structs: structs.to_vec(),
            struct_names: structs
                .iter()
                .enumerate()
                .map(|(index, schema)| ((ModuleId(0), schema.name.clone()), StructId(index)))
                .collect(),
            struct_public: vec![true; structs.len()],
            function_names: functions
                .iter()
                .enumerate()
                .map(|(index, (name, _))| ((ModuleId(0), (*name).to_string()), FunctionId(index)))
                .collect(),
            function_public: vec![true; functions.len()],
            signature_spans: Vec::new(),
            rejected_struct_names: Vec::new(),
            rejected_function_names: Vec::new(),
            signatures: functions
                .iter()
                .map(|(_, signature)| signature.clone())
                .collect(),
            imports: Vec::new(),
        }
    }

    /// 式ひとつを関数の中へ埋め込んだソースを返します。
    fn wrapped(source: &str) -> String {
        format!("fn main() -> i32 {{ {source}; return 0; }}")
    }

    /// 埋め込んだソース上で断片が占める Span を返します。
    ///
    /// 断片は元のソースの中から探します。包む側の `fn main() -> i32` にも数字や記号が
    /// 現れるため、包んだ文字列を丸ごと探すと関係の無い位置を拾います。
    fn at(source: &str, fragment: &str) -> Span {
        let embedded = wrapped(source)
            .find(source)
            .expect("the wrapper embeds the source verbatim");
        let offset = source
            .find(fragment)
            .unwrap_or_else(|| panic!("`{fragment}` must occur in `{source}`"));
        let start = embedded + offset;
        Span::new(start, start + fragment.len())
    }

    /// 式ひとつだけを含む関数を parse し、その式を返します。
    fn expression_of(source: &str) -> Expression {
        let wrapped = wrapped(source);
        let mut parser = Parser::new(Lexer::new(wrapped));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let Statement::Expression { expression, .. } = &program.functions[0].body.statements[0]
        else {
            panic!("expected an expression statement");
        };
        expression.clone()
    }

    fn assignment_left_of(source: &str) -> Expression {
        let Expression::Assign { left, .. } = expression_of(source) else {
            panic!("expected an assignment expression");
        };
        *left
    }

    #[test]
    fn a_bare_identifier_is_a_direct_place() {
        let left = assignment_left_of("x = 1");
        let AssignTarget::Place { root, part: false } = assignment_place(&left) else {
            panic!("expected a direct place");
        };
        assert_eq!(root.value, "x");
    }

    #[test]
    fn member_and_index_access_are_part_places_rooted_at_the_first_identifier() {
        for (source, root_name) in [
            ("p.x = 1", "p"),
            ("a[i] = 1", "a"),
            ("a[i].x = 1", "a"),
            ("p.xs[0] = 1", "p"),
        ] {
            let left = assignment_left_of(source);
            let AssignTarget::Place { root, part: true } = assignment_place(&left) else {
                panic!("expected a part place for `{source}`");
            };
            assert_eq!(root.value, root_name, "{source}");
        }
    }

    #[test]
    fn call_and_non_place_expressions_are_not_a_place() {
        for source in ["f() = 1", "f().x = 1", "x + 1 = 1", "[1, 2][0] = 1"] {
            let left = assignment_left_of(source);
            assert!(
                matches!(assignment_place(&left), AssignTarget::NotAPlace),
                "{source}"
            );
        }
    }

    #[test]
    fn an_integer_literal_and_its_negation_are_constant() {
        assert_eq!(eval_integer_const(&expression_of("128")), Some(128));
        assert_eq!(eval_integer_const(&expression_of("-128")), Some(-128));
        assert_eq!(eval_integer_const(&expression_of("0")), Some(0));
    }

    #[test]
    fn parentheses_do_not_change_the_evaluated_value() {
        // 構文解析が括弧を残さないので、括弧付きでも同じ式として評価される
        assert_eq!(eval_integer_const(&expression_of("(128)")), Some(128));
        assert_eq!(eval_integer_const(&expression_of("-(128)")), Some(-128));
    }

    #[test]
    fn an_expression_with_a_binary_operator_is_not_a_constant_expression() {
        // 値が定数に定まっても対象外。範囲を広げると、受理されるソースが
        // コンパイラの版によって変わる
        for source in ["1 + 2", "2 * 3", "1 - 1", "8 / 2"] {
            assert_eq!(eval_integer_const(&expression_of(source)), None, "{source}");
        }
    }

    #[test]
    fn a_non_literal_expression_is_not_a_constant_expression() {
        for source in ["x", "f()", "true", "1.5", "!true"] {
            assert_eq!(eval_integer_const(&expression_of(source)), None, "{source}");
        }
    }

    #[test]
    fn the_full_unsigned_range_and_its_negation_are_representable() {
        let source = format!("{}", u64::MAX);
        assert_eq!(
            eval_integer_const(&expression_of(&source)),
            Some(i128::from(u64::MAX))
        );
        let negated = format!("-{}", u64::MAX);
        assert_eq!(
            eval_integer_const(&expression_of(&negated)),
            Some(-i128::from(u64::MAX))
        );
    }

    #[test]
    fn bitwise_not_never_evaluates_to_a_constant() {
        // design.md BitwiseTyping: `eval_integer_const`の単項`-`分岐に`~`を加えない。
        // 定数式の範囲は本仕様で広げない（Requirement 4 criteria 5-7）。
        for source in ["~0", "~-1", "~-9", "~(-129i16)", "~~0"] {
            assert_eq!(eval_integer_const(&expression_of(source)), None, "{source}");
        }
    }

    #[test]
    fn innermost_numeric_literal_does_not_look_through_bitwise_not() {
        // design.md BitwiseTyping: `innermost_numeric_literal`の単項`-`分岐にも
        // `~`を加えない。単項`-`とは違い、`~1`は1個のリテラルへ畳み込まれない。
        assert_eq!(innermost_numeric_literal(&expression_of("~1")), None);
    }

    // --- 浮動小数リテラルの境界判定 ---

    /// f64 の最大有限値の10進展開（309 桁）。
    fn f64_max_digits() -> String {
        boundary_digits(&(2u128.pow(53) - 1).to_string(), 971)
    }

    /// f32 の最大有限値の10進展開（39 桁）。
    fn f32_max_digits() -> String {
        boundary_digits(&(2u128.pow(24) - 1).to_string(), 104)
    }

    /// 10進桁列に 1 を足します。境界値 +1 のテスト入力を作るために使います。
    fn increment_digits(digits: &str) -> String {
        let mut out: Vec<u8> = digits.bytes().map(|b| b - b'0').collect();
        let mut carry = 1u8;
        for d in out.iter_mut().rev() {
            let v = *d + carry;
            *d = v % 10;
            carry = v / 10;
            if carry == 0 {
                break;
            }
        }
        let mut s: String = out.iter().map(|d| (d + b'0') as char).collect();
        if carry > 0 {
            s.insert(0, (carry + b'0') as char);
        }
        s
    }

    #[test]
    fn the_generated_boundary_digits_match_the_exact_maximum() {
        // 倍加で作った桁列が厳密値と一致することを、桁数と先頭・末尾で確かめる
        let f64_max = f64_max_digits();
        assert_eq!(f64_max.len(), 309);
        assert!(f64_max.starts_with("17976931348623157"));

        let f32_max = f32_max_digits();
        assert_eq!(f32_max, "340282346638528859811704183484516925440");
    }

    #[test]
    fn a_literal_exactly_at_the_maximum_is_accepted() {
        // 浮動小数の字句として書く。数字列だけでは整数トークンになり、この経路を通らない
        let f64_exact = format!("{}.0", f64_max_digits());
        assert!(!float_literal_exceeds(&f64_exact, FloatWidth::F64));

        let f32_exact = format!("{}.0", f32_max_digits());
        assert!(!float_literal_exceeds(&f32_exact, FloatWidth::F32));
    }

    #[test]
    fn a_literal_one_above_the_maximum_is_rejected() {
        // f64 へ parse すると両者は同じ有限値へ丸まる。桁列比較でしか区別できない
        let f64_over = format!("{}.0", increment_digits(&f64_max_digits()));
        assert!(float_literal_exceeds(&f64_over, FloatWidth::F64));

        let f32_over = format!("{}.0", increment_digits(&f32_max_digits()));
        assert!(float_literal_exceeds(&f32_over, FloatWidth::F32));
    }

    #[test]
    fn an_exponent_form_at_the_boundary_is_handled_like_the_expanded_form() {
        // ゼロ埋め指数でも同じ判定になる
        assert!(!float_literal_exceeds(
            "3.40282346638528859811704183484516925440e+000038",
            FloatWidth::F32
        ));
        assert!(float_literal_exceeds(
            "3.40282346638528859811704183484516925441e38",
            FloatWidth::F32
        ));
    }

    #[test]
    fn a_zero_mantissa_never_exceeds_whatever_the_exponent_says() {
        for literal in ["0e999999999", "0.0e309", "0.000e99999999999999999999"] {
            assert!(
                !float_literal_exceeds(literal, FloatWidth::F32),
                "{literal}"
            );
            assert!(
                !float_literal_exceeds(literal, FloatWidth::F64),
                "{literal}"
            );
        }
    }

    #[test]
    fn a_huge_negative_exponent_never_exceeds() {
        // 指数を整数へ読むと overflow する長さ。桁数で飽和させる
        for literal in ["1e-99999999999999999999", "1.5e-000000000000000000000009"] {
            assert!(
                !float_literal_exceeds(literal, FloatWidth::F32),
                "{literal}"
            );
        }
    }

    #[test]
    fn leading_zeros_in_the_exponent_are_normalized_before_saturating() {
        // 40 桁の前置ゼロ指数でも数学的には 10。生の桁数で飽和させると誤って拒否する
        assert!(!float_literal_exceeds(
            "1e+0000000000000000000000000000000000000001",
            FloatWidth::F32
        ));
        assert!(!float_literal_exceeds(
            "1e0000000000000000000",
            FloatWidth::F32
        ));
        assert!(!float_literal_exceeds(
            "1e-0000000000000000001",
            FloatWidth::F32
        ));
    }

    #[test]
    fn separators_leading_zeros_and_suffixes_do_not_change_the_verdict() {
        assert!(!float_literal_exceeds("0003.4e38", FloatWidth::F32));
        assert!(!float_literal_exceeds("3.4e38f32", FloatWidth::F32));
        assert!(!float_literal_exceeds("3.4_0e3_8", FloatWidth::F32));
        // f32 には収まらないが f64 には収まる値
        assert!(float_literal_exceeds("1.0e39", FloatWidth::F32));
        assert!(!float_literal_exceeds("1.0e39", FloatWidth::F64));
    }

    // --- 型付けの状態と保留確定 ---

    fn int(width: IntWidth, signed: bool) -> ResolvedType {
        ResolvedType::Int { width, signed }
    }

    #[test]
    fn a_known_type_stays_known_through_finalization() {
        let mut sink = LiteralTable::default();
        let result = TypeResult::Known(ResolvedType::Bool);

        let ty = result.finalize(
            Expectation::AnyValue,
            &mut sink,
            &mut ArithmeticTable::default(),
            &mut Vec::new(),
        );

        assert_eq!(ty, Some(ResolvedType::Bool));
        assert!(sink.is_empty());
    }

    #[test]
    fn a_pending_integer_takes_the_expected_integer_type() {
        let mut sink = LiteralTable::default();
        let span = Span::new(0, 2);
        let u64_ty = int(IntWidth::W64, false);

        let ty = TypeResult::pending_int(span, span, 2).finalize(
            Expectation::Value(&u64_ty),
            &mut sink,
            &mut ArithmeticTable::default(),
            &mut Vec::new(),
        );

        assert_eq!(ty, Some(u64_ty.clone()));
        assert_eq!(sink.type_at(span), Some(&u64_ty));
    }

    #[test]
    fn a_pending_integer_without_an_expectation_defaults_to_i32() {
        let mut sink = LiteralTable::default();
        let span = Span::new(3, 5);

        let ty = TypeResult::pending_int(span, span, 7).finalize(
            Expectation::AnyValue,
            &mut sink,
            &mut ArithmeticTable::default(),
            &mut Vec::new(),
        );

        assert_eq!(ty, Some(int(IntWidth::W32, true)));
        assert_eq!(sink.type_at(span), Some(&int(IntWidth::W32, true)));
    }

    #[test]
    fn a_pending_float_without_an_expectation_defaults_to_f64() {
        let mut sink = LiteralTable::default();
        let span = Span::new(1, 4);

        let ty = TypeResult::pending_float(span, span, "1.5".to_string()).finalize(
            Expectation::AnyValue,
            &mut sink,
            &mut ArithmeticTable::default(),
            &mut Vec::new(),
        );

        assert_eq!(ty, Some(ResolvedType::Float(FloatWidth::F64)));
    }

    #[test]
    fn a_pending_float_takes_the_expected_float_type() {
        let mut sink = LiteralTable::default();
        let span = Span::new(1, 4);
        let f32_ty = ResolvedType::Float(FloatWidth::F32);

        let ty = TypeResult::pending_float(span, span, "1.5".to_string()).finalize(
            Expectation::Value(&f32_ty),
            &mut sink,
            &mut ArithmeticTable::default(),
            &mut Vec::new(),
        );

        assert_eq!(ty, Some(f32_ty));
    }

    #[test]
    fn every_pending_literal_in_the_group_is_recorded_at_once() {
        // `1 + (2 + 3u64)` のように保留が合流しても、確定は 1 箇所で全部に効く
        let mut sink = LiteralTable::default();
        let spans = [Span::new(0, 1), Span::new(4, 5), Span::new(8, 9)];
        let mut pending = TypeResult::pending_int(spans[0], spans[0], 1);
        for span in &spans[1..] {
            pending = pending
                .merge_pending(TypeResult::pending_int(*span, *span, 2))
                .expect("same kind must merge");
        }
        let u64_ty = int(IntWidth::W64, false);

        pending.finalize(
            Expectation::Value(&u64_ty),
            &mut sink,
            &mut ArithmeticTable::default(),
            &mut Vec::new(),
        );

        for span in spans {
            assert_eq!(sink.type_at(span), Some(&u64_ty), "{span:?}");
        }
    }

    #[test]
    fn a_pending_integer_that_does_not_fit_the_expected_type_does_not_finalize() {
        // `300 + 2u8` の `300` は u8 に収まらない。確定の時点で値域を見るので、
        // 位置だけでなく値も運ぶ必要がある
        let mut sink = LiteralTable::default();
        let mut diagnostics = Vec::new();
        let u8_ty = int(IntWidth::W8, false);
        let literal = Span::new(0, 3);

        let ty = TypeResult::pending_int(literal, literal, 300).finalize(
            Expectation::Value(&u8_ty),
            &mut sink,
            &mut ArithmeticTable::default(),
            &mut diagnostics,
        );

        assert_eq!(ty, None);
        assert!(sink.is_empty());
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span, literal);
        assert!(diagnostics[0].message.contains("u8"), "{diagnostics:?}");
    }

    #[test]
    fn a_pending_float_beyond_the_target_maximum_does_not_finalize() {
        let mut sink = LiteralTable::default();
        let mut diagnostics = Vec::new();
        let f32_ty = ResolvedType::Float(FloatWidth::F32);
        let literal = Span::new(0, 6);

        let ty = TypeResult::pending_float(literal, literal, "1.0e39".to_string()).finalize(
            Expectation::Value(&f32_ty),
            &mut sink,
            &mut ArithmeticTable::default(),
            &mut diagnostics,
        );

        assert_eq!(ty, None);
        assert!(sink.is_empty());
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span, literal);
    }

    #[test]
    fn a_poisoned_result_stays_poisoned_and_records_nothing() {
        let mut sink = LiteralTable::default();

        let ty = TypeResult::Poisoned.finalize(
            Expectation::AnyValue,
            &mut sink,
            &mut ArithmeticTable::default(),
            &mut Vec::new(),
        );

        assert_eq!(ty, None);
        assert!(sink.is_empty());
    }

    #[test]
    fn a_pending_integer_against_a_non_integer_expectation_does_not_finalize() {
        // `let b: bool = 42` は型不一致。確定させず、受け手の位置で呼び手が診断を出す
        let mut sink = LiteralTable::default();
        let mut diagnostics = Vec::new();

        let ty = TypeResult::pending_int(Span::new(0, 2), Span::new(0, 2), 42).finalize(
            Expectation::Value(&ResolvedType::Bool),
            &mut sink,
            &mut ArithmeticTable::default(),
            &mut diagnostics,
        );

        assert_eq!(ty, None);
        assert!(sink.is_empty());
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }

    #[test]
    fn a_pending_float_against_an_integer_expectation_does_not_finalize() {
        let mut sink = LiteralTable::default();
        let mut diagnostics = Vec::new();
        let i32_ty = int(IntWidth::W32, true);

        let ty = TypeResult::pending_float(Span::new(0, 3), Span::new(0, 3), "1.5".to_string())
            .finalize(
                Expectation::Value(&i32_ty),
                &mut sink,
                &mut ArithmeticTable::default(),
                &mut diagnostics,
            );

        assert_eq!(ty, None);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }

    #[test]
    fn a_statement_expectation_accepts_unit() {
        let mut sink = LiteralTable::default();

        let ty = TypeResult::Known(ResolvedType::Unit).finalize(
            Expectation::Statement,
            &mut sink,
            &mut ArithmeticTable::default(),
            &mut Vec::new(),
        );

        assert_eq!(ty, Some(ResolvedType::Unit));
    }

    // --- 接尾辞の型付けと値域規則 ---

    #[test]
    fn an_integer_suffix_names_the_type_of_its_literal() {
        let cases = [
            (IntegerSuffix::I8, int(IntWidth::W8, true)),
            (IntegerSuffix::U8, int(IntWidth::W8, false)),
            (IntegerSuffix::I64, int(IntWidth::W64, true)),
            (IntegerSuffix::U64, int(IntWidth::W64, false)),
        ];
        for (suffix, expected) in cases {
            assert_eq!(type_of_integer_suffix(suffix), Some(expected));
        }
    }

    #[test]
    fn isize_and_usize_are_not_cytlus_type_names() {
        // 字句は 1 トークンで読み切るが、型としては存在しない
        assert_eq!(type_of_integer_suffix(IntegerSuffix::Isize), None);
        assert_eq!(type_of_integer_suffix(IntegerSuffix::Usize), None);
    }

    #[test]
    fn a_float_suffix_names_the_type_of_its_literal() {
        assert_eq!(
            type_of_float_suffix(FloatSuffix::F32),
            ResolvedType::Float(FloatWidth::F32)
        );
        assert_eq!(
            type_of_float_suffix(FloatSuffix::F64),
            ResolvedType::Float(FloatWidth::F64)
        );
    }

    #[test]
    fn a_value_inside_the_range_of_its_type_is_representable() {
        let cases = [
            (0i128, IntWidth::W8, false, true),
            (255, IntWidth::W8, false, true),
            (256, IntWidth::W8, false, false),
            (-1, IntWidth::W8, false, false),
            (127, IntWidth::W8, true, true),
            (128, IntWidth::W8, true, false),
            (-128, IntWidth::W8, true, true),
            (-129, IntWidth::W8, true, false),
            (i128::from(i64::MAX), IntWidth::W64, true, true),
            (i128::from(u64::MAX), IntWidth::W64, false, true),
            (i128::from(u64::MAX) + 1, IntWidth::W64, false, false),
        ];
        for (value, width, signed, expected) in cases {
            assert_eq!(
                integer_fits(value, width, signed),
                expected,
                "{value} in {width:?} signed={signed}"
            );
        }
    }

    #[test]
    fn the_signed_minimum_is_representable_when_the_sign_is_part_of_the_constant() {
        // `-128i8` はリテラル単体では収まらないが、書かれた値は i8 の最小値そのもの
        assert!(!integer_fits(128, IntWidth::W8, true));
        assert!(integer_fits(-128, IntWidth::W8, true));
    }

    // --- 保留の合流は左右対称であること ---

    #[test]
    fn merging_two_pendings_of_the_same_kind_succeeds() {
        let a = TypeResult::pending_int(Span::new(0, 1), Span::new(0, 1), 1);
        let b = TypeResult::pending_int(Span::new(4, 5), Span::new(4, 5), 2);

        let merged = a.merge_pending(b).expect("same kind must merge");

        let TypeResult::PendingInt { literals, .. } = merged else {
            panic!("expected a pending integer");
        };
        assert_eq!(literals.len(), 2);
    }

    #[test]
    fn merging_a_pending_with_a_known_type_is_refused_in_both_orders() {
        // 混在の可否は演算子の型規則が判断する。ここで暗黙に片方を選ぶと
        // 左右を入れ替えたときに結果が変わる
        let known = TypeResult::Known(int(IntWidth::W64, false));
        let pending = TypeResult::pending_int(Span::new(0, 1), Span::new(0, 1), 1);

        assert!(pending.clone().merge_pending(known.clone()).is_none());
        assert!(known.merge_pending(pending).is_none());
    }

    #[test]
    fn merging_pendings_of_different_kinds_is_refused_in_both_orders() {
        let integer = TypeResult::pending_int(Span::new(0, 1), Span::new(0, 1), 1);
        let float = TypeResult::pending_float(Span::new(4, 7), Span::new(4, 7), "1.5".to_string());

        assert!(integer.clone().merge_pending(float.clone()).is_none());
        assert!(float.merge_pending(integer).is_none());
    }

    #[test]
    fn merging_with_a_poisoned_result_is_poisoned_in_both_orders() {
        let pending = TypeResult::pending_int(Span::new(0, 1), Span::new(0, 1), 1);

        assert_eq!(
            pending.clone().merge_pending(TypeResult::Poisoned),
            Some(TypeResult::Poisoned)
        );
        assert_eq!(
            TypeResult::Poisoned.merge_pending(pending),
            Some(TypeResult::Poisoned)
        );
    }

    // --- リテラル式の型付けと値域（Task 2.4） ---

    /// リテラル式ひとつを型付けし、期待型のもとで確定させます。
    fn type_literal(
        source: &str,
        expectation: Expectation<'_>,
    ) -> (Option<ResolvedType>, Vec<String>) {
        let expr = expression_of(source);
        let mut literals = LiteralTable::default();
        let mut diagnostics = Vec::new();

        let result = type_literal_expression(&expr, &mut literals, &mut diagnostics)
            .unwrap_or_else(|| panic!("{source}: expected a numeric literal expression"));
        let ty = result.finalize(
            expectation,
            &mut literals,
            &mut ArithmeticTable::default(),
            &mut diagnostics,
        );

        let messages = diagnostics.iter().map(|d| d.message.clone()).collect();
        (ty, messages)
    }

    fn accepted(source: &str, expectation: Expectation<'_>) -> ResolvedType {
        let (ty, messages) = type_literal(source, expectation);
        assert!(messages.is_empty(), "{source}: {messages:?}");
        ty.unwrap_or_else(|| panic!("{source}: expected a resolved type"))
    }

    fn rejected(source: &str, expectation: Expectation<'_>) -> String {
        let (ty, messages) = type_literal(source, expectation);
        assert_eq!(ty, None, "{source}: expected no type");
        assert_eq!(messages.len(), 1, "{source}: {messages:?}");
        messages.into_iter().next().expect("one diagnostic")
    }

    #[test]
    fn a_suffixed_literal_names_its_own_type() {
        assert_eq!(
            accepted("42u8", Expectation::AnyValue),
            int(IntWidth::W8, false)
        );
        assert_eq!(
            accepted("42i64", Expectation::AnyValue),
            int(IntWidth::W64, true)
        );
        assert_eq!(
            accepted("1.5f32", Expectation::AnyValue),
            ResolvedType::Float(FloatWidth::F32)
        );
    }

    #[test]
    fn the_signed_minimum_is_accepted_with_and_without_a_suffix() {
        // リテラル単体の `128` は i8 に収まらないが、書かれた値は i8 の最小値そのもの
        assert_eq!(
            accepted("-128i8", Expectation::AnyValue),
            int(IntWidth::W8, true)
        );

        let i8_ty = int(IntWidth::W8, true);
        assert_eq!(accepted("-128", Expectation::Value(&i8_ty)), i8_ty);
    }

    #[test]
    fn a_value_outside_the_suffix_type_is_rejected() {
        let message = rejected("300i8", Expectation::AnyValue);

        assert!(message.contains("300"), "{message}");
        assert!(message.contains("i8"), "{message}");
    }

    #[test]
    fn a_literal_carrying_isize_or_usize_is_rejected() {
        for (source, spelling) in [("42usize", "usize"), ("42isize", "isize")] {
            let message = rejected(source, Expectation::AnyValue);
            assert!(message.contains(spelling), "{source}: {message}");
        }
    }

    #[test]
    fn a_rejected_suffix_poisons_the_result_so_the_parent_stays_quiet() {
        let expr = expression_of("300i8");
        let mut diagnostics = Vec::new();

        let result = type_literal_expression(&expr, &mut LiteralTable::default(), &mut diagnostics)
            .expect("a numeric literal");

        assert_eq!(result, TypeResult::Poisoned);
        assert_eq!(diagnostics.len(), 1);
    }

    #[test]
    fn a_float_literal_beyond_its_suffix_maximum_is_rejected() {
        let message = rejected("1.0e39f32", Expectation::AnyValue);

        assert!(message.contains("f32"), "{message}");
    }

    #[test]
    fn a_suffix_conflicting_with_the_expected_type_yields_no_type_here() {
        // 型どうしの不一致は受け手の位置で診断する。ここは型を確定させないだけ
        let u8_ty = int(IntWidth::W8, false);
        let (ty, messages) = type_literal("42i64", Expectation::Value(&u8_ty));

        assert_eq!(ty, None);
        assert!(messages.is_empty(), "{messages:?}");
    }

    #[test]
    fn an_unsuffixed_literal_stays_pending_until_the_context_decides() {
        let expr = expression_of("42");
        let mut diagnostics = Vec::new();

        let result = type_literal_expression(&expr, &mut LiteralTable::default(), &mut diagnostics)
            .expect("a numeric literal");

        assert!(matches!(result, TypeResult::PendingInt { .. }));
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn an_unsuffixed_literal_takes_the_expected_integer_type() {
        let u64_ty = int(IntWidth::W64, false);
        assert_eq!(accepted("42", Expectation::Value(&u64_ty)), u64_ty);
    }

    #[test]
    fn an_unsuffixed_value_too_wide_for_the_default_type_asks_for_an_annotation() {
        // 値が入る最小型を自ら選ばない。書き手に型を書かせる
        let message = rejected("3000000000", Expectation::AnyValue);

        assert!(message.contains("3000000000"), "{message}");
        assert!(message.contains("i32"), "{message}");
        assert!(message.contains("type annotation"), "{message}");
    }

    #[test]
    fn an_unsuffixed_value_outside_an_annotated_type_names_that_type() {
        // 注釈は既にあるので、注釈を足せとは言わない
        let u8_ty = int(IntWidth::W8, false);
        let message = rejected("300", Expectation::Value(&u8_ty));

        assert!(message.contains("300"), "{message}");
        assert!(message.contains("u8"), "{message}");
        assert!(!message.contains("type annotation"), "{message}");
    }

    #[test]
    fn an_expression_that_is_not_a_numeric_literal_is_left_to_other_rules() {
        for source in ["true", "1 + 2", "-x", "f()"] {
            let expr = expression_of(source);
            let mut diagnostics = Vec::new();

            assert!(
                type_literal_expression(&expr, &mut LiteralTable::default(), &mut diagnostics)
                    .is_none(),
                "{source}"
            );
            assert!(diagnostics.is_empty(), "{source}");
        }
    }

    // --- 型名の描画（Task 2.5） ---

    fn schema(name: &str) -> StructSchema {
        StructSchema {
            name: name.to_string(),
            name_span: Span::new(0, name.len()),
            fields: Vec::new(),
        }
    }

    #[test]
    fn primitive_types_render_as_their_cytlus_spelling() {
        let globals = globals_of(&[], &[]);

        assert_eq!(display_type(&int(IntWidth::W8, true), &globals), "i8");
        assert_eq!(display_type(&int(IntWidth::W64, false), &globals), "u64");
        assert_eq!(
            display_type(&ResolvedType::Float(FloatWidth::F32), &globals),
            "f32"
        );
        assert_eq!(display_type(&ResolvedType::Bool, &globals), "bool");
        assert_eq!(display_type(&ResolvedType::Unit, &globals), "Unit");
    }

    #[test]
    fn a_struct_type_renders_as_its_declared_name() {
        let structs = [schema("Point"), schema("Line")];
        let globals = globals_of(&structs, &[]);

        assert_eq!(
            display_type(&ResolvedType::Struct(StructId(1)), &globals),
            "Line"
        );
    }

    #[test]
    fn an_array_type_renders_with_its_element_type_and_length() {
        let globals = globals_of(&[], &[]);
        let inner = ResolvedType::Array {
            element: Box::new(int(IntWidth::W32, true)),
            length: 2,
        };
        let outer = ResolvedType::Array {
            element: Box::new(inner),
            length: 3,
        };

        assert_eq!(display_type(&outer, &globals), "[[i32; 2]; 3]");
    }

    #[test]
    fn an_unresolved_type_does_not_name_itself() {
        // ここへ来るのは上流の抑止漏れ。文面を落とすだけで、コンパイラは倒さない
        let globals = globals_of(&[], &[]);

        assert_eq!(display_type(&ResolvedType::Unknown, &globals), "_");
    }

    // --- 整数リテラルの出力形（Task 2.5） ---

    /// リテラル式ひとつを確定させ、記録された表を返します。
    fn record_literal(source: &str, expectation: Expectation<'_>) -> LiteralTable {
        let expr = expression_of(source);
        let mut table = LiteralTable::default();
        let mut diagnostics = Vec::new();

        let result = type_literal_expression(&expr, &mut table, &mut diagnostics)
            .unwrap_or_else(|| panic!("{source}: expected a numeric literal expression"));
        result.finalize(
            expectation,
            &mut table,
            &mut ArithmeticTable::default(),
            &mut diagnostics,
        );

        assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
        table
    }

    #[test]
    fn a_u64_literal_beyond_the_signed_range_is_recorded_as_a_portable_constant() {
        let source = "18446744073709551615u64";
        let table = record_literal(source, Expectation::AnyValue);

        assert_eq!(
            table.emission_at(at(source, source)),
            Some(IntegerEmission::Uint64Constant)
        );
    }

    #[test]
    fn a_u64_literal_at_the_signed_maximum_keeps_the_plain_decimal() {
        // ちょうど i64::MAX。従来と同じ10進で出す境界そのもの
        let source = "9223372036854775807u64";
        let table = record_literal(source, Expectation::AnyValue);

        assert_eq!(
            table.emission_at(at(source, source)),
            Some(IntegerEmission::LegacyDecimal)
        );
    }

    #[test]
    fn the_i64_minimum_is_recorded_as_its_portable_c_constant() {
        let source = "-9223372036854775808";
        let i64_ty = int(IntWidth::W64, true);
        let table = record_literal(source, Expectation::Value(&i64_ty));

        assert_eq!(
            table.emission_at(at(source, "9223372036854775808")),
            Some(IntegerEmission::Int64Minimum)
        );
    }

    #[test]
    fn an_integer_literal_of_another_type_keeps_the_plain_decimal() {
        let u32_ty = int(IntWidth::W32, false);
        let table = record_literal("42", Expectation::Value(&u32_ty));

        assert_eq!(
            table.emission_at(at("42", "42")),
            Some(IntegerEmission::LegacyDecimal)
        );
    }

    #[test]
    fn a_float_literal_has_no_integer_emission() {
        let literal = at("1.5", "1.5");
        let table = record_literal("1.5", Expectation::AnyValue);

        assert_eq!(table.emission_at(literal), None);
        assert_eq!(
            table.type_at(literal),
            Some(&ResolvedType::Float(FloatWidth::F64))
        );
    }

    #[test]
    fn the_table_is_keyed_by_the_literal_token_not_the_signed_expression() {
        // 生成が引くのはリテラルのトークンそのもの。符号は別のトークンである
        let source = "-128i8";
        let table = record_literal(source, Expectation::AnyValue);

        assert_eq!(
            table.type_at(at(source, "128i8")),
            Some(&int(IntWidth::W8, true))
        );
        assert_eq!(table.type_at(at(source, source)), None);
    }

    #[test]
    fn an_unsuffixed_literal_under_a_minus_is_also_keyed_by_its_token() {
        let source = "-300";
        let i16_ty = int(IntWidth::W16, true);
        let table = record_literal(source, Expectation::Value(&i16_ty));

        assert_eq!(table.type_at(at(source, "300")), Some(&i16_ty));
        assert_eq!(
            table.emission_at(at(source, "300")),
            Some(IntegerEmission::LegacyDecimal)
        );
    }

    // --- 演算子の型規則と期待型の伝播（Task 2.6） ---

    /// 式ひとつを型付けした結果です。
    struct Typed {
        ty: Option<ResolvedType>,
        calls: CallFunctionTable,
        unusable_generic_calls: usize,
        diagnostics: Vec<Diagnostic>,
        literals: LiteralTable,
        arithmetic: ArithmeticTable,
        candidates: EvaluationCandidates,
    }

    impl Typed {
        fn messages(&self) -> Vec<&str> {
            self.diagnostics
                .iter()
                .map(|d| d.message.as_str())
                .collect()
        }

        fn only_message(&self) -> &str {
            assert_eq!(self.diagnostics.len(), 1, "{:?}", self.messages());
            &self.diagnostics[0].message
        }
    }

    /// 変数と構造体と関数を与えて式ひとつを型付けします。
    fn type_in(
        source: &str,
        expectation: Expectation<'_>,
        bindings: &[(&str, ResolvedType)],
        structs: &[StructSchema],
        functions: &[(&str, FunctionSignature)],
    ) -> Typed {
        let globals = globals_of(structs, functions);
        type_with_globals(&expression_of(source), expectation, bindings, &globals)
    }

    fn type_with_globals(
        expr: &Expression,
        expectation: Expectation<'_>,
        bindings: &[(&str, ResolvedType)],
        globals: &ResolvedGlobals,
    ) -> Typed {
        let mut scopes = scope_of(bindings);
        let mut declarations = DeclarationTypes::default();
        let empty_names = HashSet::new();
        let mut literals = LiteralTable::default();
        let mut diagnostics = Vec::new();
        let mut arithmetic = ArithmeticTable::default();
        let mut array_assignments = ArrayAssignmentTable::default();
        let mut array_literal_values = ArrayLiteralValueTable::default();
        let mut call_results = CallResultTable::default();
        let mut call_functions = CallFunctionTable::default();
        let mut struct_literals = StructLiteralTable::default();
        let mut candidates = EvaluationCandidates::default();
        let mut cx = TypingContext {
            owner: TypingOwner::Body(crate::types::BodyId::Function(
                crate::types::BodyOwner::Concrete(FunctionId(0)),
            )),
            body_analyses: &mut crate::semantic::bodies::BodyTable::testing(),
            instance_typing: None,
            iterator_check: Default::default(),
            recovering_call_arguments: false,
            unusable_generic_calls: 0,
            checked_operations: None,
            move_kinds: &super::super::moves::MoveKinds::default(),
            references: &mut crate::semantic::references::ReferenceTable::default(),
            defer_names: &mut crate::semantic::DeferShadowFrames::default(),
            used_types: &mut Vec::new(),
            scopes: &mut scopes,
            globals,
            struct_names: &empty_names,
            import_names: &empty_names,
            current_module: ModuleId(0),
            declarations: &mut declarations,
            literals: &mut literals,
            casts: &mut CastTable::default(),
            arithmetic: &mut arithmetic,
            array_assignments: &mut array_assignments,
            array_literal_values: &mut array_literal_values,
            call_results: &mut call_results,
            call_functions: &mut call_functions,
            struct_literals: &mut struct_literals,
            constructors: &mut super::super::tagged_unions::ConstructorTable::default(),
            matches: &mut super::super::tagged_unions::MatchTable::default(),
            strings: &mut StringTable::default(),
            bounds_sites: &mut Vec::new(),
            evaluation: &mut candidates,
            diagnostics: &mut diagnostics,
        };

        let ty = resolve_value(expr, expectation, &mut cx);

        Typed {
            ty,
            unusable_generic_calls: cx.unusable_generic_calls,
            calls: call_functions,
            diagnostics,
            literals,
            arithmetic,
            candidates,
        }
    }

    /// 変数の型を与えて式ひとつを型付けします。
    fn type_with(
        source: &str,
        expectation: Expectation<'_>,
        bindings: &[(&str, ResolvedType)],
        structs: &[StructSchema],
    ) -> Typed {
        type_in(source, expectation, bindings, structs, &[])
    }

    fn type_of(source: &str, expectation: Expectation<'_>) -> Typed {
        type_with(source, expectation, &[], &[])
    }

    #[test]
    fn a_suffix_on_either_side_types_the_whole_expression() {
        let u64_ty = int(IntWidth::W64, false);

        for (source, unsuffixed, suffixed) in [("1 + 2u64", "1", "2u64"), ("1u64 + 2", "2", "1u64")]
        {
            let typed = type_of(source, Expectation::AnyValue);

            assert!(
                typed.diagnostics.is_empty(),
                "{source}: {:?}",
                typed.messages()
            );
            assert_eq!(typed.ty.as_ref(), Some(&u64_ty), "{source}");
            for fragment in [unsuffixed, suffixed] {
                assert_eq!(
                    typed.literals.type_at(at(source, fragment)),
                    Some(&u64_ty),
                    "{source}: {fragment}"
                );
            }
        }
    }

    #[test]
    fn a_suffix_reaches_every_unsuffixed_literal_through_nesting() {
        let source = "1 + (2 + 3u64)";
        let u64_ty = int(IntWidth::W64, false);
        let typed = type_of(source, Expectation::AnyValue);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty.as_ref(), Some(&u64_ty));
        for fragment in ["1", "2", "3u64"] {
            assert_eq!(
                typed.literals.type_at(at(source, fragment)),
                Some(&u64_ty),
                "{fragment}"
            );
        }
    }

    #[test]
    fn an_expected_type_reaches_both_operands() {
        let i64_ty = int(IntWidth::W64, true);
        let source = "1 + 2";
        let typed = type_of(source, Expectation::Value(&i64_ty));

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty.as_ref(), Some(&i64_ty));
        assert_eq!(typed.literals.type_at(at(source, "1")), Some(&i64_ty));
    }

    #[test]
    fn without_an_expected_type_both_operands_take_the_default() {
        let typed = type_of("1 + 2", Expectation::AnyValue);

        assert_eq!(typed.ty, Some(int(IntWidth::W32, true)));
    }

    #[test]
    fn an_integer_and_a_float_literal_do_not_unify() {
        // 既定型どうしで比べるので i32 と f64 になり、噛み合わない
        let typed = type_of("1 + 2.0", Expectation::AnyValue);

        let message = typed.only_message();
        assert!(
            message.contains("i32") && message.contains("f64"),
            "{message}"
        );
        assert_eq!(typed.ty, None);
    }

    #[test]
    fn two_suffixed_literals_of_different_types_are_rejected_once() {
        let typed = type_of("1u64 + 2i64", Expectation::AnyValue);

        let message = typed.only_message();
        assert!(
            message.contains("u64") && message.contains("i64"),
            "{message}"
        );
    }

    #[test]
    fn a_mismatch_is_reported_at_the_operator() {
        let source = "1u64 + 2i64";
        let typed = type_of(source, Expectation::AnyValue);

        assert_eq!(typed.diagnostics[0].span, at(source, "+"));
    }

    #[test]
    fn remainder_accepts_integers_and_rejects_floats() {
        assert_eq!(
            type_of("7 % 3", Expectation::AnyValue).ty,
            Some(int(IntWidth::W32, true))
        );

        let source = "1.5 % 2.5";
        let typed = type_of(source, Expectation::AnyValue);
        let message = typed.only_message();
        assert!(
            message.contains('%') && message.contains("f64"),
            "{message}"
        );
        // 浮動小数の剰余は演算子の位置で報告する
        assert_eq!(typed.diagnostics[0].span, at(source, "%"));
    }

    #[test]
    fn arithmetic_rejects_a_non_numeric_operand_at_that_operand() {
        let source = "true + 1";
        let typed = type_of(source, Expectation::AnyValue);

        let message = typed.only_message();
        assert!(message.contains("bool"), "{message}");
        assert_eq!(typed.diagnostics[0].span, at(source, "true"));
    }

    #[test]
    fn equality_accepts_bool_but_ordering_does_not() {
        assert_eq!(
            type_of("true == false", Expectation::AnyValue).ty,
            Some(ResolvedType::Bool)
        );

        // 順序比較は左右それぞれが直接原因なので、オペランドごとに報告する
        let typed = type_of("true < false", Expectation::AnyValue);
        assert_eq!(typed.diagnostics.len(), 2, "{:?}", typed.messages());
        assert!(typed.messages().iter().all(|m| m.contains("bool")));
    }

    #[test]
    fn comparisons_produce_bool() {
        assert_eq!(
            type_of("1 < 2", Expectation::AnyValue).ty,
            Some(ResolvedType::Bool)
        );
    }

    #[test]
    fn equality_rejects_struct_operands() {
        // C は構造体どうしの `==` を受け付けない
        let structs = [schema("Point")];
        let point = ResolvedType::Struct(StructId(0));
        let bindings = [("p", point.clone()), ("q", point)];

        let source = "p == q";
        let typed = type_with(source, Expectation::AnyValue, &bindings, &structs);

        assert_eq!(typed.diagnostics.len(), 2, "{:?}", typed.messages());
        assert!(typed.messages().iter().all(|m| m.contains("Point")));
        assert_eq!(typed.diagnostics[0].span, at(source, "p"));
    }

    #[test]
    fn logical_operators_require_bool_on_both_sides() {
        let source = "1 && true";
        let typed = type_of(source, Expectation::AnyValue);

        let message = typed.only_message();
        assert!(message.contains("&&"), "{message}");
        assert_eq!(typed.diagnostics[0].span, at(source, "1"));
    }

    #[test]
    fn logical_not_requires_bool() {
        assert_eq!(
            type_of("!true", Expectation::AnyValue).ty,
            Some(ResolvedType::Bool)
        );
        assert!(!type_of("!1", Expectation::AnyValue).diagnostics.is_empty());
    }

    #[test]
    fn unary_minus_accepts_signed_and_float_but_not_unsigned() {
        let i32_ty = int(IntWidth::W32, true);
        let u8_ty = int(IntWidth::W8, false);
        let bindings = [("s", i32_ty.clone()), ("u", u8_ty)];

        let signed = type_with("-s", Expectation::AnyValue, &bindings, &[]);
        assert!(signed.diagnostics.is_empty(), "{:?}", signed.messages());
        assert_eq!(signed.ty, Some(i32_ty));

        let unsigned = type_with("-u", Expectation::AnyValue, &bindings, &[]);
        assert!(unsigned.only_message().contains("u8"));
    }

    #[test]
    fn nested_unary_minus_cannot_hide_an_unsigned_integer_literal() {
        let source = "--1";
        let u64_ty = int(IntWidth::W64, false);
        let typed = type_of(source, Expectation::Value(&u64_ty));

        assert_eq!(typed.only_message(), "unary `-` does not accept `u64`");
        assert_eq!(typed.diagnostics[0].span, at(source, "1"));
    }

    #[test]
    fn suffixed_unsigned_zero_cannot_hide_under_unary_minus() {
        let source = "-0u64";
        let typed = type_of(source, Expectation::AnyValue);

        assert_eq!(typed.only_message(), "unary `-` does not accept `u64`");
        assert_eq!(typed.diagnostics[0].span, at(source, "0u64"));
    }

    #[test]
    fn a_constant_zero_divisor_is_rejected() {
        for source in ["1 / 0", "1 % 0"] {
            let typed = type_of(source, Expectation::AnyValue);
            assert_eq!(
                typed.diagnostics.len(),
                1,
                "{source}: {:?}",
                typed.messages()
            );
            assert_eq!(typed.diagnostics[0].span, at(source, "0"), "{source}");
        }
    }

    #[test]
    fn a_divisor_that_is_not_a_constant_expression_is_left_alone() {
        // `2 - 2` は値が 0 でも整数定数式ではない。版によって受理が変わるのを避ける
        let typed = type_of("1 / (2 - 2)", Expectation::AnyValue);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty, Some(int(IntWidth::W32, true)));
    }

    #[test]
    fn a_variable_divisor_is_left_alone() {
        let i32_ty = int(IntWidth::W32, true);
        let bindings = [("n", i32_ty.clone()), ("m", i32_ty.clone())];

        let typed = type_with("n / m", Expectation::AnyValue, &bindings, &[]);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty, Some(i32_ty));
    }

    #[test]
    fn independently_faulty_operands_do_not_add_a_parent_diagnostic() {
        // 左右それぞれの値域違反が主診断。親の型不一致は足さない
        let typed = type_of("300i8 + 70000i16", Expectation::AnyValue);

        assert_eq!(typed.diagnostics.len(), 2, "{:?}", typed.messages());
        assert_eq!(typed.ty, None);
    }

    #[test]
    fn a_type_the_operator_refuses_is_not_propagated_to_the_other_side() {
        // bool は算術が受理しない。反対側の保留リテラルへ bool を渡さず、
        // 直接原因である bool のオペランドだけを診断する
        let source = "true + 1";
        let typed = type_of(source, Expectation::AnyValue);

        assert_eq!(typed.diagnostics.len(), 1, "{:?}", typed.messages());
        assert!(
            !typed.messages()[0].contains("expected"),
            "{:?}",
            typed.messages()
        );
    }

    // --- 添字・メンバ・構造体リテラル（Task 2.7） ---

    fn schema_with(name: &str, fields: &[(&str, ResolvedType)]) -> StructSchema {
        StructSchema {
            name: name.to_string(),
            name_span: Span::new(0, name.len()),
            fields: fields
                .iter()
                .map(|(field, ty)| ResolvedStructField {
                    name: (*field).to_string(),
                    name_span: Span::new(0, field.len()),
                    ty: ty.clone(),
                })
                .collect(),
        }
    }

    fn array_of(element: ResolvedType, length: u64) -> ResolvedType {
        ResolvedType::Array {
            element: Box::new(element),
            length,
        }
    }

    #[test]
    fn indexing_an_array_yields_the_element_type() {
        let i32_ty = int(IntWidth::W32, true);
        let bindings = [("a", array_of(i32_ty.clone(), 3))];

        let typed = type_with("a[0]", Expectation::AnyValue, &bindings, &[]);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty, Some(i32_ty));
    }

    #[test]
    fn indexing_a_non_array_is_rejected_at_the_object() {
        let source = "a[0]";
        let bindings = [("a", int(IntWidth::W32, true))];

        let typed = type_with(source, Expectation::AnyValue, &bindings, &[]);

        assert!(
            typed.only_message().contains("i32"),
            "{}",
            typed.only_message()
        );
        assert_eq!(typed.diagnostics[0].span, at(source, "a"));
    }

    #[test]
    fn a_non_integer_index_is_rejected_at_the_index() {
        let source = "a[true]";
        let bindings = [("a", array_of(int(IntWidth::W32, true), 3))];

        let typed = type_with(source, Expectation::AnyValue, &bindings, &[]);

        assert!(
            typed.only_message().contains("bool"),
            "{}",
            typed.only_message()
        );
        assert_eq!(typed.diagnostics[0].span, at(source, "true"));
    }

    #[test]
    fn a_member_of_a_struct_yields_the_field_type() {
        let f64_ty = ResolvedType::Float(FloatWidth::F64);
        let structs = [schema_with("Point", &[("x", f64_ty.clone())])];
        let bindings = [("p", ResolvedType::Struct(StructId(0)))];

        let typed = type_with("p.x", Expectation::AnyValue, &bindings, &structs);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty, Some(f64_ty));
    }

    #[test]
    fn a_member_of_a_non_struct_is_rejected_at_the_object() {
        let source = "n.x";
        let bindings = [("n", int(IntWidth::W32, true))];

        let typed = type_with(source, Expectation::AnyValue, &bindings, &[]);

        assert!(
            typed.only_message().contains("i32"),
            "{}",
            typed.only_message()
        );
        assert_eq!(typed.diagnostics[0].span, at(source, "n"));
    }

    #[test]
    fn a_struct_literal_supplies_each_declared_field_type_to_its_value() {
        let source = "Point { x: 1 }";
        let i64_ty = int(IntWidth::W64, true);
        let structs = [schema_with("Point", &[("x", i64_ty.clone())])];

        let typed = type_with(source, Expectation::AnyValue, &[], &structs);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty, Some(ResolvedType::Struct(StructId(0))));
        assert_eq!(typed.literals.type_at(at(source, "1")), Some(&i64_ty));
    }

    #[test]
    fn a_struct_literal_field_value_of_another_type_is_rejected_at_the_value() {
        let source = "Point { x: true }";
        let structs = [schema_with("Point", &[("x", int(IntWidth::W32, true))])];

        let typed = type_with(source, Expectation::AnyValue, &[], &structs);

        let message = typed.only_message();
        assert!(
            message.contains("i32") && message.contains("bool"),
            "{message}"
        );
        assert_eq!(typed.diagnostics[0].span, at(source, "true"));
    }

    #[test]
    fn an_unknown_struct_name_is_reported_once() {
        let typed = type_with("Nowhere { x: 1 }", Expectation::AnyValue, &[], &[]);

        assert!(
            typed.only_message().contains("undefined struct"),
            "{}",
            typed.only_message()
        );
        assert_eq!(typed.ty, None);
    }

    #[test]
    fn a_field_the_struct_does_not_declare_is_reported_with_the_missing_one() {
        // フィールド名の誤りと、そのせいで与えられていない宣言済みフィールドは別の原因
        let structs = [schema_with("Point", &[("x", int(IntWidth::W32, true))])];

        let typed = type_with("Point { y: 1 }", Expectation::AnyValue, &[], &structs);

        assert_eq!(typed.diagnostics.len(), 2, "{:?}", typed.messages());
        assert!(
            typed.messages()[0].contains("has no field `y`"),
            "{:?}",
            typed.messages()
        );
        assert!(
            typed.messages()[1].contains("missing field(s) `x`"),
            "{:?}",
            typed.messages()
        );
        assert_eq!(typed.ty, None);
    }

    #[test]
    fn a_duplicate_field_is_reported_at_the_repeat() {
        let source = "Point { x: 1, x: 2 }";
        let structs = [schema_with("Point", &[("x", int(IntWidth::W32, true))])];

        let typed = type_with(source, Expectation::AnyValue, &[], &structs);

        assert_eq!(typed.diagnostics.len(), 1, "{:?}", typed.messages());
        assert!(
            typed.messages()[0].contains("duplicate"),
            "{:?}",
            typed.messages()
        );
    }

    // --- 呼び出し・値位置の Unit・値としての if（Task 2.8） ---

    fn signature(params: &[ResolvedType], return_type: ResolvedType) -> FunctionSignature {
        FunctionSignature {
            params: params
                .iter()
                .cloned()
                .map(|ty| ParameterType {
                    ty,
                    passing: ParameterPassing::Value,
                })
                .collect(),
            return_type,
        }
    }

    /// 関数のシグネチャも与えて式ひとつを型付けします。
    fn type_calling(
        source: &str,
        expectation: Expectation<'_>,
        functions: &[(&str, FunctionSignature)],
    ) -> Typed {
        type_in(source, expectation, &[], &[], functions)
    }

    fn generic_expression(source: &str) -> (Expression, ResolvedGlobals) {
        let mut parser = Parser::new(Lexer::new(source.into()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let (_, inputs, _, _) = crate::semantic::generic_types::type_declaration_bodies(
            &program,
            None,
            &Default::default(),
            Default::default(),
        );
        let Statement::Expression { expression, .. } = &program.functions[0].body.statements[0]
        else {
            panic!("expected an expression statement");
        };
        (expression.clone(), inputs.globals)
    }

    fn omit_prepared_arguments(expr: &mut Expression, globals: &mut ResolvedGlobals) -> Span {
        let site = expr.span();
        let Expression::Call {
            function,
            type_arguments,
            ..
        } = expr
        else {
            panic!("expected a call");
        };
        assert!(type_arguments.take().is_some());
        let callee = function.span();
        let inferred = crate::semantic::generic_types::InferredTypeArguments::from_resolved(
            &globals.source_types.calls[&site].type_arguments,
            globals,
            callee,
        );
        let prepared = globals.source_types.calls.get_mut(&site).unwrap();
        prepared.inferred = Some(inferred);
        prepared.explicit_span = callee;
        callee
    }

    #[test]
    fn generic_call_reuses_prepared_inference_in_both_stages() {
        let (mut expr, mut globals) = generic_expression(
            "fn outer() { id::<[u8; 2]>([1, 2]); } fn id<T>(x: T) -> T { return x; }",
        );
        omit_prepared_arguments(&mut expr, &mut globals);
        let site = expr.span();
        for concrete in [false, true] {
            globals.source_types.concrete_check = concrete;
            let typed = type_with_globals(&expr, Expectation::AnyValue, &[], &globals);
            assert_eq!(typed.diagnostics, []);
            assert_eq!(typed.unusable_generic_calls, 0);
            let prepared = &globals.source_types.calls[&site];
            assert_eq!(typed.ty.as_ref(), Some(&prepared.type_arguments[0]));
            assert_eq!(typed.calls.generic_calls[&site], *prepared);
            assert_eq!(
                typed.calls.generic_targets[&site].inferred,
                prepared.inferred
            );
            assert!(!typed.calls.direct_targets.contains_key(&site));
        }
    }

    #[test]
    fn generic_call_preserves_inference_after_forwarded_bound_failure() {
        let (mut expr, mut globals) = generic_expression(
            "fn outer<T>(x: T, y: [T; 1]) { leaf::<T, [T; 1]>(x, y); }
             fn leaf<A: Add, B: Sub>(x: A, y: B) {}",
        );
        let callee = omit_prepared_arguments(&mut expr, &mut globals);
        let typed = type_with_globals(&expr, Expectation::Statement, &[], &globals);
        assert_eq!(
            typed.diagnostics,
            [Diagnostic::new(
                "type parameter `T` is missing built-in bound `Add`",
                callee,
            )]
        );
        let target = &typed.calls.generic_targets[&expr.span()];
        assert_eq!(typed.unusable_generic_calls, 1);
        assert_eq!(target.deferred_after_error, Some(vec![false, true]));
        assert_eq!(
            target.inferred,
            globals.source_types.calls[&expr.span()].inferred
        );
    }

    #[test]
    fn generic_call_recovers_nested_arguments_after_inferred_arithmetic_bound_failure() {
        let (mut expr, mut globals) = generic_expression(
            "fn outer() { add::<bool>(id::<bool>(1)); }
             fn add<T: Add>(x: T) {} fn id<T>(x: T) -> T { return x; }",
        );
        let callee = omit_prepared_arguments(&mut expr, &mut globals);
        let Expression::Call { arguments, .. } = &expr else {
            unreachable!()
        };
        let inner = arguments[0].span();
        let typed = type_with_globals(&expr, Expectation::Statement, &[], &globals);
        assert_eq!(typed.ty, None);
        assert_eq!(typed.unusable_generic_calls, 1);
        assert_eq!(
            typed.messages(),
            [
                "`bool` does not satisfy built-in bound `Add`",
                "expected `bool`, found `i32`",
            ]
        );
        assert_eq!(typed.diagnostics[0].span, callee);
        assert_eq!(
            typed.calls.generic_calls[&inner],
            globals.source_types.calls[&inner]
        );
    }

    #[test]
    fn inference_waits_for_calls_even_when_the_argument_type_is_known() {
        let (expr, mut globals) = generic_expression(
            "fn outer() { take(if id(true) { true } else { false }); }
             fn id<T>(x: T) -> T { return x; } fn take<T>(x: T) {}",
        );
        let Expression::Call { arguments, .. } = &expr else {
            unreachable!()
        };
        let Expression::ValueIf { condition, .. } = &arguments[0] else {
            unreachable!()
        };
        let inner = condition.span();
        let outer = globals.source_types.calls.remove(&expr.span()).unwrap();
        let prepared = globals.source_types.calls.remove(&inner).unwrap();
        let first = type_with_globals(&expr, Expectation::Statement, &[], &globals);
        assert_eq!(first.unusable_generic_calls, 2);
        assert_eq!(first.calls.generic_targets.len(), 1);
        assert_eq!(
            first.calls.generic_targets[&inner].inferred,
            prepared.inferred
        );

        globals.source_types.calls.insert(inner, prepared);
        let second = type_with_globals(&expr, Expectation::Statement, &[], &globals);
        assert_eq!(second.unusable_generic_calls, 1);
        assert_eq!(
            second.calls.generic_targets[&expr.span()].inferred,
            outer.inferred
        );
        assert!(second.diagnostics.is_empty());
        assert_eq!(second.ty, None);
    }

    #[test]
    fn inference_visits_each_call_once_during_argument_classification() {
        for (param, arg, calls) in [
            ("i32", "id(1)", 2),
            ("T", "&(if id(true) { \"a\" } else { \"b\" }).bytes", 2),
            ("T", "&f(&f(&1.bytes, 1).bytes, 1).bytes", 3),
            ("&mut T", "&f(&1.bytes, 1).bytes", 2),
            ("T", "&id(1).bytes[id(0)..id(1)]", 4),
            ("T", "&id(1).other", 2),
            ("&T", "id(1)", 2),
            ("T", "[id(1)]", 2),
            ("T", "missing=id(1)", 2),
            ("T", "[missing=id(1)]", 2),
            ("&T", "[missing+=id(1)]", 2),
            ("&T", "&id(1).bytes", 2),
            ("T", "id(1)", 2),
        ] {
            let source = format!(
                "fn outer() {{ f({arg}, 1); }}
                 fn f<T>(a: {param}, b: T) -> T {{ return b; }}
                 fn id<T>(x: T) -> T {{ return x; }}"
            );
            let (expr, mut globals) = generic_expression(&source);
            // 準備済みの署名がなければ、同じ呼び出しを再検査した分も回数に含まれる。
            globals.source_types.calls.clear();
            let typed = type_with_globals(&expr, Expectation::Statement, &[], &globals);
            assert_eq!(typed.unusable_generic_calls, calls, "{arg}");
            let nested = typed
                .calls
                .generic_targets
                .keys()
                .filter(|span| **span != expr.span())
                .count();
            assert_eq!(nested, calls - 1, "{arg}");
        }
    }

    #[test]
    fn uncertain_or_conflicting_inference_operands_prevent_preparation() {
        for (param, arg, prepared) in [
            ("T", "undefined", false),
            ("T", "match (true) { true => 1 }", false),
            ("&T", "&undefined", false),
            ("&T", "undefined", true),
            ("&T", "256", true),
            ("&[T; 2]", "[1, 300]", true),
            ("T", "&s.bytes", true),
            ("T", "u()", false),
            ("T", "fn(x: i32) -> i32 { return x; }", true),
        ] {
            let source = format!(
                "fn outer(s: str) {{ f({arg}, 1u8); }} fn f<T>(a: {param}, b: T) {{}} fn u() {{}}"
            );
            let (expr, globals) = generic_expression(&source);
            assert_eq!(
                globals.source_types.calls.contains_key(&expr.span()),
                prepared,
                "{source}"
            );
        }
    }

    #[test]
    fn wrong_arity_discovers_nested_calls_but_skips_shadowed_names() {
        let (expr, mut globals) = generic_expression(
            "fn outer() { f(1, id(true)); } fn f<T>(x: T) {} fn id<T>(x: T) -> T { return x; }",
        );
        let Expression::Call { arguments, .. } = &expr else {
            unreachable!()
        };
        let inner = arguments[1].span();
        assert!(globals.source_types.calls.remove(&inner).is_some());
        for bindings in [&[][..], &[("id", ResolvedType::Bool)]] {
            let typed = type_with_globals(&expr, Expectation::Statement, bindings, &globals);
            assert_eq!(
                typed.only_message(),
                "`f` takes 1 argument(s) but 2 were supplied"
            );
            assert_eq!(
                typed.calls.generic_targets.contains_key(&inner),
                bindings.is_empty()
            );
            assert!(!typed.calls.generic_targets.contains_key(&expr.span()));
        }
    }

    #[test]
    fn generic_call_without_preparation_checks_nested_calls_in_concrete_stage() {
        let (expr, mut globals) = generic_expression(
            "fn outer() { id(id::<i32>(true)); } fn id<T>(x: T) -> T { return x; }",
        );
        globals.source_types.concrete_check = true;
        let typed = type_with_globals(&expr, Expectation::AnyValue, &[], &globals);
        assert_eq!(typed.ty, None);
        assert_eq!(typed.only_message(), "expected `i32`, found `bool`");
        assert_eq!(typed.unusable_generic_calls, 1);
        assert_eq!(typed.calls.generic_calls, globals.source_types.calls);
        assert!(!typed.calls.direct_targets.contains_key(&expr.span()));
    }

    #[test]
    fn generic_call_rejects_omitted_and_partial_arguments_at_their_original_spans() {
        for (call, fragment, message) in [
            (
                "f(1)",
                "f",
                "cannot infer type arguments `T`, `U` of `f`; write them explicitly as `f::<...>`",
            ),
            (
                "f::<i32>(1)",
                "<i32>",
                "expected 2 type argument(s), found 1",
            ),
        ] {
            let mut globals = globals_of(
                &[],
                &[("f", signature(&[ResolvedType::Unknown], ResolvedType::Unit))],
            );
            globals.source_types.parameters = vec![vec![identifier("T"), identifier("U")]];
            let typed =
                type_with_globals(&expression_of(call), Expectation::Statement, &[], &globals);
            assert_eq!(
                typed.diagnostics,
                [Diagnostic::new(message, at(call, fragment))]
            );
            assert_eq!(typed.unusable_generic_calls, 1);
        }
    }

    #[test]
    fn generic_call_with_unknown_signature_counts_even_in_a_known_expression() {
        let (expr, globals) = generic_expression(
            "fn outer() { (if id::<c_int>(1) { true } else { false }); }
             fn id<T>(x: T) -> T { return x; }",
        );
        let typed = type_with_globals(&expr, Expectation::AnyValue, &[], &globals);
        let prepared = typed.calls.generic_calls.values().next().unwrap();
        assert!(prepared.signature.return_type.contains_unknown());
        assert!(!rejected_generic_call(prepared));
        assert_eq!(typed.diagnostics, []);
        assert_eq!(typed.ty, Some(ResolvedType::Bool));
        assert_eq!(typed.unusable_generic_calls, 1);
    }

    #[test]
    fn invalid_unit_position_recovers_arguments_without_a_result() {
        let source = "fn outer(v: i32) { see::<i32>(&v, id::<i32>(true)); }
                      fn see<T>(v: &T, n: i32) -> i32 { return n; }
                      fn id<T>(x: T) -> T { return x; }";
        let (see, mut globals) = generic_expression(source);
        let start = source.find("true").unwrap();
        let expected = Diagnostic::new("expected `i32`, found `bool`", Span::new(start, start + 4));
        for states in [None, Some(vec![TypeArgumentState::Valid])] {
            let call = globals.source_types.calls.get_mut(&see.span()).unwrap();
            call.type_arguments[0] = ResolvedType::Unit;
            call.signature.params[0].ty = ResolvedType::Unit;
            call.invalid_position = true;
            call.argument_states = states;
            assert!(rejected_generic_call(call));
            assert!(unusable_generic_call(call));
            let typed = type_with_globals(&see, Expectation::AnyValue, &[], &globals);
            assert_eq!(typed.ty, None);
            assert_eq!(typed.unusable_generic_calls, 1);
            assert_eq!(typed.diagnostics, std::slice::from_ref(&expected));
            assert!(!typed.calls.generic_targets.contains_key(&see.span()));
            assert!(!typed.calls.generic_calls.contains_key(&see.span()));
        }
    }

    #[test]
    fn invalid_unit_position_cannot_supply_an_inference_candidate() {
        let (expr, mut globals) = generic_expression(
            "fn outer(v: i32) { id(see(&v)); }
             fn see<T>(v: &T) -> i32 { return 1; }
             fn id<T>(x: T) -> T { return x; }",
        );
        let Expression::Call { arguments, .. } = &expr else {
            unreachable!()
        };
        let outer = globals.source_types.calls.remove(&expr.span()).unwrap();
        assert!(outer.inferred.is_some());
        let see = globals
            .source_types
            .calls
            .get_mut(&arguments[0].span())
            .unwrap();
        see.type_arguments[0] = ResolvedType::Unit;
        see.signature.params[0].ty = ResolvedType::Unit;
        see.invalid_position = true;
        let bindings = [("v", ResolvedType::Unit)];
        let typed = type_with_globals(&expr, Expectation::AnyValue, &bindings, &globals);
        assert_eq!(typed.ty, None);
        assert_eq!(typed.diagnostics, []);
        assert_eq!(typed.unusable_generic_calls, 2);
        assert!(typed.calls.generic_targets.is_empty());
    }

    #[test]
    fn generic_call_counts_each_rejected_preparation_once() {
        let (expr, mut globals) = generic_expression(
            "fn outer() { id::<bool>(true); } fn id<T>(x: T) -> T { return x; }",
        );
        let prepared = globals.source_types.calls[&expr.span()].clone();
        for call in [
            GenericCall {
                bound_failed: true,
                ..prepared.clone()
            },
            GenericCall {
                declaration_rejected: true,
                ..prepared.clone()
            },
            GenericCall {
                argument_states: Some(vec![TypeArgumentState::Invalid]),
                ..prepared.clone()
            },
            GenericCall {
                signature: signature(&[ResolvedType::Unknown], ResolvedType::Bool),
                ..prepared
            },
        ] {
            globals.source_types.calls.insert(expr.span(), call);
            let typed = type_with_globals(&expr, Expectation::AnyValue, &[], &globals);
            assert_eq!(typed.unusable_generic_calls, 1);
        }
    }

    #[test]
    fn generic_call_with_deferred_parameter_is_usable_in_a_generic_body() {
        let (expr, mut globals) = generic_expression(
            "fn outer<T: Add>(x: T) { id::<T>(x); } fn id<U: Add>(x: U) -> U { return x; }",
        );
        let ty = globals.signatures[0].params[0].ty.clone();
        for states in [None, Some(vec![TypeArgumentState::Deferred])] {
            globals
                .source_types
                .calls
                .get_mut(&expr.span())
                .unwrap()
                .argument_states = states;
            let typed =
                type_with_globals(&expr, Expectation::AnyValue, &[("x", ty.clone())], &globals);
            assert_eq!(typed.diagnostics, []);
            assert_eq!(typed.ty.as_ref(), Some(&ty));
            assert_eq!(typed.unusable_generic_calls, 0);
        }
    }

    #[test]
    fn a_call_takes_the_return_type_of_its_function() {
        let source = "f(1)";
        let i64_ty = int(IntWidth::W64, true);
        let i32_ty = int(IntWidth::W32, true);
        let functions = [(
            "f",
            signature(std::slice::from_ref(&i64_ty), i32_ty.clone()),
        )];

        let typed = type_calling(source, Expectation::AnyValue, &functions);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty, Some(i32_ty));
        // 仮引数の型が実引数へ期待型として届く
        assert_eq!(typed.literals.type_at(at(source, "1")), Some(&i64_ty));
    }

    #[test]
    fn an_argument_of_another_type_is_rejected_at_that_argument() {
        let source = "f(true)";
        let i32_ty = int(IntWidth::W32, true);
        let functions = [(
            "f",
            signature(std::slice::from_ref(&i32_ty), i32_ty.clone()),
        )];

        let typed = type_calling(source, Expectation::AnyValue, &functions);

        let message = typed.only_message();
        assert!(
            message.contains("i32") && message.contains("bool"),
            "{message}"
        );
        assert_eq!(typed.diagnostics[0].span, at(source, "true"));
    }

    #[test]
    fn a_call_to_an_undefined_function_is_reported_once() {
        let typed = type_calling("nowhere(1)", Expectation::AnyValue, &[]);

        assert!(
            typed.only_message().contains("undefined function"),
            "{}",
            typed.only_message()
        );
        assert_eq!(typed.ty, None);
    }

    #[test]
    fn an_argument_count_mismatch_is_reported_at_the_callee() {
        let source = "f(1, 2)";
        let i32_ty = int(IntWidth::W32, true);
        let functions = [(
            "f",
            signature(std::slice::from_ref(&i32_ty), i32_ty.clone()),
        )];

        let typed = type_calling(source, Expectation::AnyValue, &functions);

        assert!(
            typed
                .only_message()
                .contains("takes 1 argument(s) but 2 were supplied"),
            "{}",
            typed.only_message()
        );
        assert_eq!(typed.diagnostics[0].span, at(source, "f"));
        assert_eq!(typed.ty, None);
    }

    #[test]
    fn a_unit_returning_call_supplies_a_known_value() {
        let functions = [("g", signature(&[], ResolvedType::Unit))];
        let typed = type_calling("g()", Expectation::AnyValue, &functions);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty, Some(ResolvedType::Unit));
    }

    #[test]
    fn a_unit_returning_call_is_allowed_as_a_statement() {
        let functions = [("g", signature(&[], ResolvedType::Unit))];

        let typed = type_calling("g()", Expectation::Statement, &functions);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty, Some(ResolvedType::Unit));
    }

    #[test]
    fn an_if_in_value_position_infers_its_branch_type() {
        let typed = type_calling("(if true { 1 } else { 2 })", Expectation::AnyValue, &[]);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty, Some(int(IntWidth::W32, true)));
    }

    #[test]
    fn a_grouped_if_retains_its_type_in_statement_position() {
        let typed = type_calling("(if true { 1 } else { 2 })", Expectation::Statement, &[]);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty, Some(int(IntWidth::W32, true)));
    }

    #[test]
    fn a_group_of_unsuffixed_literals_stays_unresolved_until_a_type_arrives() {
        // 共通規則の「期待型なし型解決」。演算子や括弧を含んでいても、接尾辞なしリテラル
        // だけから成る式は未解決のままにする。ここで i32 に決めると外側の u64 を受け取れない
        let u64_ty = int(IntWidth::W64, false);

        for source in ["(1 + 2) + 3u64", "3u64 + (1 + 2)"] {
            let typed = type_of(source, Expectation::AnyValue);

            assert!(
                typed.diagnostics.is_empty(),
                "{source}: {:?}",
                typed.messages()
            );
            assert_eq!(typed.ty.as_ref(), Some(&u64_ty), "{source}");
            for fragment in ["1", "2", "3u64"] {
                assert_eq!(
                    typed.literals.type_at(at(source, fragment)),
                    Some(&u64_ty),
                    "{source}: {fragment}"
                );
            }
        }
    }

    #[test]
    fn a_group_of_unsuffixed_literals_still_takes_the_expected_type() {
        let i64_ty = int(IntWidth::W64, true);
        let source = "(1 + 2) * 3";

        let typed = type_of(source, Expectation::Value(&i64_ty));

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty.as_ref(), Some(&i64_ty));
        assert_eq!(typed.literals.type_at(at(source, "3")), Some(&i64_ty));
    }

    #[test]
    fn a_zero_divisor_is_still_caught_inside_an_unresolved_group() {
        let source = "(1 + 2) / 0";

        let typed = type_of(source, Expectation::AnyValue);

        assert_eq!(typed.diagnostics.len(), 1, "{:?}", typed.messages());
        assert_eq!(typed.diagnostics[0].span, at(source, "0"));
    }

    #[test]
    fn a_comparison_of_two_unresolved_groups_falls_back_to_the_default_type() {
        // 比較の結果は bool なので、保留のまま持ち上げる余地が無い
        let typed = type_of("(1 + 2) < 3", Expectation::AnyValue);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty, Some(ResolvedType::Bool));
    }

    #[test]
    fn a_remainder_of_two_unresolved_float_groups_is_still_rejected() {
        let source = "(1.5 + 2.5) % 3.5";

        let typed = type_of(source, Expectation::AnyValue);

        assert_eq!(typed.diagnostics.len(), 1, "{:?}", typed.messages());
        assert_eq!(typed.diagnostics[0].span, at(source, "%"));
    }

    // --- 二項bitwiseの型規則と計画記録 ---

    #[test]
    fn bitwise_binary_operators_accept_matching_known_integers_and_record_one_plan() {
        let cases = [
            ("a & b", BitwiseOp::And),
            ("a | b", BitwiseOp::Or),
            ("a ^ b", BitwiseOp::Xor),
        ];
        let u8_ty = int(IntWidth::W8, false);

        for (source, op) in cases {
            let bindings = [("a", u8_ty.clone()), ("b", u8_ty.clone())];
            let typed = type_with(source, Expectation::AnyValue, &bindings, &[]);

            assert!(
                typed.diagnostics.is_empty(),
                "{source}: {:?}",
                typed.messages()
            );
            // Requirement 1 criterion 6: 式全体の型は左オペランドの型と同じ
            assert_eq!(typed.ty.as_ref(), Some(&u8_ty), "{source}");

            let site = at(source, source);
            assert_eq!(
                typed.arithmetic.bitwise_plan_at(site),
                Some(&BitwisePlan {
                    op,
                    width: IntWidth::W8,
                    signed: false,
                }),
                "{source}"
            );
            // 事後条件: 成功したbitwise nodeの計画はcheckedにもfloatにも属さない
            assert_eq!(
                typed.arithmetic.plan_at(site),
                None,
                "{source}: must not also be a checked plan"
            );
            assert_eq!(
                typed.arithmetic.float_plan_at(site),
                None,
                "{source}: must not also be a float plan"
            );
        }
    }

    #[test]
    fn bitwise_rejects_a_non_integer_operand_and_records_no_plan() {
        let source = "true & 1";
        let typed = type_of(source, Expectation::AnyValue);

        assert!(!typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert!(typed.messages().iter().any(|m| m.contains("bool")));
        assert_eq!(typed.ty, None);
        assert_eq!(typed.arithmetic.bitwise_plan_at(at(source, source)), None);
    }

    #[test]
    fn bitwise_rejects_bool_on_both_sides_instead_of_accepting_it_as_short_circuit_logic() {
        // Requirement 1 criterion 9: 両辺boolは、短絡しない論理演算として受理せず、
        // 一般規則どおり両オペランドを「整数型でない」として拒否する。
        let source = "true & false";
        let typed = type_of(source, Expectation::AnyValue);

        assert_eq!(typed.diagnostics.len(), 2, "{:?}", typed.messages());
        assert!(typed.messages().iter().all(|m| m.contains("bool")));
        assert_eq!(typed.ty, None);
        assert_eq!(typed.arithmetic.bitwise_plan_at(at(source, source)), None);
    }

    #[test]
    fn bitwise_lifts_pending_int_literals_and_records_exactly_one_plan_on_confirmation() {
        let source = "3 & 5";
        let typed = type_of(source, Expectation::AnyValue);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        let i32_ty = int(IntWidth::W32, true);
        assert_eq!(typed.ty.as_ref(), Some(&i32_ty));

        let site = at(source, source);
        assert_eq!(
            typed.arithmetic.bitwise_plan_at(site),
            Some(&BitwisePlan {
                op: BitwiseOp::And,
                width: IntWidth::W32,
                signed: true,
            })
        );
        assert_eq!(typed.arithmetic.plan_at(site), None);
        assert_eq!(typed.arithmetic.float_plan_at(site), None);
        // 持ち上げたリテラルの値そのものは変えない
        assert_eq!(typed.literals.type_at(at(source, "3")), Some(&i32_ty));
        assert_eq!(typed.literals.type_at(at(source, "5")), Some(&i32_ty));
    }

    #[test]
    fn bitwise_rejects_pending_float_operands_without_panicking_and_emits_no_plan() {
        // `1.0 & 2.0` は両辺ともPendingFloatで、Bitwiseへ持ち上げると`float_op_of`の
        // `unreachable!`へ到達しうる（design.md BitwiseTyping）。持ち上げを止めて
        // 通常の非統合経路で診断させることを固定する。
        for (source, operator) in [("1.0 & 2.0", "&"), ("1.0 | 2", "|"), ("1 ^ 2.0", "^")] {
            let typed = type_of(source, Expectation::AnyValue);

            assert_eq!(typed.ty, None, "{source}");
            // 既知floatの拒否分岐から外れると、同じ文言の診断がオペランド側に出て見分けられない。
            assert_eq!(
                typed.diagnostics.first().map(|diagnostic| diagnostic.span),
                Some(at(source, operator)),
                "{source}: {:?}",
                typed.diagnostics
            );
            assert_eq!(
                typed.arithmetic.bitwise_plan_at(at(source, source)),
                None,
                "{source}"
            );
        }
    }

    // --- 前置bitwise `~` の型規則と計画記録 ---

    #[test]
    fn bitwise_not_does_not_let_the_expectation_overwrite_a_known_operand_type() {
        // design.md BitwiseTyping: 既知型を期待型で上書きしない。型どうしの不一致は
        // 受け手の位置で診断するので(`a_suffix_conflicting_with_the_expected_type_yields_no_type_here`
        // と同じ規則)、ここでは診断を出さずオペランドの実際の型i32のまま返す。
        let source = "~x";
        let i32_ty = int(IntWidth::W32, true);
        let u8_ty = int(IntWidth::W8, false);
        let typed = type_with(
            source,
            Expectation::Value(&u8_ty),
            &[("x", i32_ty.clone())],
            &[],
        );

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty.as_ref(), Some(&i32_ty));
        assert_eq!(
            typed.arithmetic.bitwise_plan_at(at(source, source)),
            Some(&BitwisePlan {
                op: BitwiseOp::Not,
                width: IntWidth::W32,
                signed: true,
            })
        );
    }

    #[test]
    fn bitwise_not_over_an_unsuffixed_group_takes_the_type_from_the_surrounding_bitwise_and() {
        // `(~1) & 3u8`。`~`の順位が`&`より強いので括弧は無くても同じ木になる。
        let source = "~1 & 3u8";
        let typed = type_of(source, Expectation::AnyValue);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        let u8_ty = int(IntWidth::W8, false);
        assert_eq!(typed.ty.as_ref(), Some(&u8_ty));

        let not_site = at(source, "~1");
        let expected_not = BitwisePlan {
            op: BitwiseOp::Not,
            width: IntWidth::W8,
            signed: false,
        };
        assert_eq!(
            typed.arithmetic.bitwise_plan_at(not_site),
            Some(&expected_not)
        );
        // 事後条件: Not siteの計画はcheckedにもfloatにも属さない
        assert_eq!(typed.arithmetic.plan_at(not_site), None);
        assert_eq!(typed.arithmetic.float_plan_at(not_site), None);

        let and_site = at(source, source);
        assert_eq!(
            typed.arithmetic.bitwise_plan_at(and_site),
            Some(&BitwisePlan {
                op: BitwiseOp::And,
                width: IntWidth::W8,
                signed: false,
            })
        );
    }

    #[test]
    fn bitwise_not_over_a_parenthesized_or_group_types_every_site_from_the_outer_and() {
        // `~(1 | 2) & 3u8`。内側の`|`と`~`のどちらのsiteもu8で確定する。
        let source = "~(1 | 2) & 3u8";
        let typed = type_of(source, Expectation::AnyValue);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        let u8_ty = int(IntWidth::W8, false);
        assert_eq!(typed.ty.as_ref(), Some(&u8_ty));

        let sites = typed.arithmetic.bitwise_operation_sites();
        assert_eq!(sites.len(), 3, "{:?}", sites);
        for (_, plan) in sites {
            assert_eq!(plan.width, IntWidth::W8, "{sites:?}");
            assert!(!plan.signed, "{sites:?}");
        }
        let ops: Vec<BitwiseOp> = sites.iter().map(|(_, plan)| plan.op).collect();
        for expected_op in [BitwiseOp::Not, BitwiseOp::Or, BitwiseOp::And] {
            assert!(ops.contains(&expected_op), "{ops:?}");
        }
        assert!(typed.arithmetic.bitwise_sites_are_well_formed());
    }

    #[test]
    fn bitwise_not_applied_twice_records_two_independent_plans() {
        let source = "~~x";
        let u8_ty = int(IntWidth::W8, false);
        let typed = type_with(source, Expectation::AnyValue, &[("x", u8_ty.clone())], &[]);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty.as_ref(), Some(&u8_ty));

        let expected_plan = BitwisePlan {
            op: BitwiseOp::Not,
            width: IntWidth::W8,
            signed: false,
        };
        assert_eq!(
            typed.arithmetic.bitwise_plan_at(at(source, "~x")),
            Some(&expected_plan)
        );
        assert_eq!(
            typed.arithmetic.bitwise_plan_at(at(source, "~~x")),
            Some(&expected_plan)
        );
        assert_eq!(typed.arithmetic.bitwise_operation_sites().len(), 2);
        assert!(typed.arithmetic.bitwise_sites_are_well_formed());
    }

    #[test]
    fn bitwise_not_with_no_context_defaults_to_i32() {
        let source = "~1";
        let typed = type_of(source, Expectation::AnyValue);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        let i32_ty = int(IntWidth::W32, true);
        assert_eq!(typed.ty.as_ref(), Some(&i32_ty));
        assert_eq!(
            typed.arithmetic.bitwise_plan_at(at(source, source)),
            Some(&BitwisePlan {
                op: BitwiseOp::Not,
                width: IntWidth::W32,
                signed: true,
            })
        );
    }

    #[test]
    fn bitwise_not_rejects_a_pending_float_operand_without_panicking_and_emits_no_plan() {
        let source = "~1.0";
        let typed = type_of(source, Expectation::AnyValue);

        assert_eq!(typed.ty, None, "{:?}", typed.messages());
        assert!(
            typed.messages().iter().any(|m| m.contains("f64")),
            "{:?}",
            typed.messages()
        );
        assert_eq!(typed.arithmetic.bitwise_plan_at(at(source, source)), None);
    }

    #[test]
    fn bitwise_not_accepts_the_signed_minimum_without_any_range_check() {
        // Requirement 4.3/4.4: `~`に桁あふれは無く、単項`-`と違い値を理由に拒否しない。
        // 前置演算子は右側で再帰的に自身を呼ぶため、`~`と`-`が同じ順位でも
        // 括弧なしに`~(-128i8)`と同じ木になる（design.md BitwiseSyntax）。
        let source = "~-128i8";
        let typed = type_of(source, Expectation::AnyValue);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        let i8_ty = int(IntWidth::W8, true);
        assert_eq!(typed.ty.as_ref(), Some(&i8_ty));
        assert_eq!(
            typed.arithmetic.bitwise_plan_at(at(source, source)),
            Some(&BitwisePlan {
                op: BitwiseOp::Not,
                width: IntWidth::W8,
                signed: true,
            })
        );
    }

    #[test]
    fn bitwise_not_rejects_a_unit_operand_the_same_way_binary_bitwise_operators_do() {
        let source = "~g()";
        let functions = [("g", signature(&[], ResolvedType::Unit))];
        let typed = type_calling(source, Expectation::AnyValue, &functions);

        assert_eq!(typed.only_message(), "`~` does not accept `Unit`");
        assert_eq!(typed.diagnostics[0].span, at(source, "g()"));
        assert_eq!(typed.arithmetic.bitwise_plan_at(at(source, source)), None);
    }

    #[test]
    fn bitwise_not_adds_no_extra_diagnostic_when_the_operand_is_already_poisoned() {
        // design.md BitwiseTyping: Poisonedは追加診断なしとする。オペランド側の診断
        // 1件だけが残る。
        let source = "~x";
        let typed = type_of(source, Expectation::AnyValue);

        assert_eq!(typed.diagnostics.len(), 1, "{:?}", typed.messages());
        assert_eq!(typed.ty, None);
        assert_eq!(typed.arithmetic.bitwise_plan_at(at(source, source)), None);
    }

    // --- 組み込みの折り返し呼び出し（二項） ---

    const INTEGER_TYPES: [(IntWidth, bool); 8] = [
        (IntWidth::W8, true),
        (IntWidth::W16, true),
        (IntWidth::W32, true),
        (IntWidth::W64, true),
        (IntWidth::W8, false),
        (IntWidth::W16, false),
        (IntWidth::W32, false),
        (IntWidth::W64, false),
    ];

    const WRAPPING_BINARY_NAMES: [(&str, WrappingOp); 5] = [
        ("wrapping_add", WrappingOp::Add),
        ("wrapping_sub", WrappingOp::Sub),
        ("wrapping_mul", WrappingOp::Mul),
        ("wrapping_div", WrappingOp::Div),
        ("wrapping_rem", WrappingOp::Rem),
    ];

    #[test]
    fn a_binary_wrapping_call_accepts_every_integer_type_and_records_its_plan() {
        for (name, op) in WRAPPING_BINARY_NAMES {
            for (width, signed) in INTEGER_TYPES {
                let ty = int(width, signed);
                let source = format!("{name}(x, y)");
                let bindings = [("x", ty.clone()), ("y", ty.clone())];

                let typed = type_with(&source, Expectation::AnyValue, &bindings, &[]);

                assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
                assert_eq!(typed.ty, Some(ty), "{source}");
                assert_eq!(
                    typed.arithmetic.wrapping_plan_at(at(&source, &source)),
                    Some(&WrappingPlan { op, width, signed }),
                    "{source}"
                );
                assert_eq!(typed.arithmetic.wrapping_operation_sites().len(), 1);
            }
        }
    }

    #[test]
    fn a_wrapping_call_between_literals_settles_on_the_supplied_type_else_i32() {
        let u8_ty = int(IntWidth::W8, false);
        let source = "wrapping_add(1, 2)";

        let supplied = type_of(source, Expectation::Value(&u8_ty));
        assert!(supplied.diagnostics.is_empty(), "{:?}", supplied.messages());
        assert_eq!(supplied.ty, Some(u8_ty.clone()));
        assert_eq!(supplied.literals.type_at(at(source, "1")), Some(&u8_ty));
        assert_eq!(supplied.literals.type_at(at(source, "2")), Some(&u8_ty));

        let defaulted = type_of(source, Expectation::AnyValue);
        assert_eq!(defaulted.ty, Some(int(IntWidth::W32, true)));
        assert_eq!(
            defaulted.arithmetic.wrapping_plan_at(at(source, source)),
            Some(&WrappingPlan {
                op: WrappingOp::Add,
                width: IntWidth::W32,
                signed: true,
            })
        );
    }

    #[test]
    fn a_literal_argument_takes_the_type_of_the_other_argument() {
        let u8_ty = int(IntWidth::W8, false);
        let source = "wrapping_sub(1, x)";

        let typed = type_with(source, Expectation::AnyValue, &[("x", u8_ty.clone())], &[]);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty, Some(u8_ty.clone()));
        assert_eq!(typed.literals.type_at(at(source, "1")), Some(&u8_ty));
    }

    #[test]
    fn a_literal_that_does_not_fit_the_other_argument_is_the_only_diagnostic() {
        let source = "wrapping_add(300, x)";

        let typed = type_with(
            source,
            Expectation::AnyValue,
            &[("x", int(IntWidth::W8, false))],
            &[],
        );

        assert_eq!(typed.ty, None);
        assert!(
            typed.only_message().contains("`300` does not fit in `u8`"),
            "{:?}",
            typed.messages()
        );
    }

    #[test]
    fn a_non_integer_argument_is_refused_at_that_argument() {
        let point = ResolvedType::Struct(StructId(0));
        let kinds = [
            ("bool", ResolvedType::Bool),
            ("f32", ResolvedType::Float(FloatWidth::F32)),
            ("f64", ResolvedType::Float(FloatWidth::F64)),
            ("P", point),
            (
                "[i32; 2]",
                ResolvedType::Array {
                    element: Box::new(int(IntWidth::W32, true)),
                    length: 2,
                },
            ),
        ];
        for (shown, ty) in kinds {
            for source in ["wrapping_add(x, 1)", "wrapping_add(1, x)"] {
                let typed = type_with(
                    source,
                    Expectation::AnyValue,
                    &[("x", ty.clone())],
                    &[schema("P")],
                );

                assert_eq!(typed.ty, None, "{source}: {shown}");
                assert_eq!(
                    typed.only_message(),
                    format!("`wrapping_add` does not accept `{shown}`"),
                    "{source}"
                );
                assert_eq!(typed.diagnostics[0].span, at(source, "x"));
                assert_eq!(typed.arithmetic.wrapping_operation_sites().len(), 0);
            }
        }

        let source = "wrapping_add(g(), 1)";
        let functions = [("g", signature(&[], ResolvedType::Unit))];
        let typed = type_calling(source, Expectation::AnyValue, &functions);
        assert_eq!(
            typed.only_message(),
            "`wrapping_add` does not accept `Unit`"
        );
        assert_eq!(typed.diagnostics[0].span, at(source, "g()"));
    }

    #[test]
    fn both_non_integer_arguments_are_reported_in_order() {
        let source = "wrapping_mul(x, y)";
        let typed = type_with(
            source,
            Expectation::AnyValue,
            &[
                ("x", ResolvedType::Bool),
                ("y", ResolvedType::Float(FloatWidth::F64)),
            ],
            &[],
        );

        assert_eq!(
            typed.messages(),
            [
                "`wrapping_mul` does not accept `bool`",
                "`wrapping_mul` does not accept `f64`"
            ]
        );
        assert_eq!(typed.diagnostics[0].span, at(source, "x"));
        assert_eq!(typed.diagnostics[1].span, at(source, "y"));
    }

    #[test]
    fn arguments_of_different_integer_types_are_refused_at_the_right_argument() {
        let source = "wrapping_add(x, y)";
        let typed = type_with(
            source,
            Expectation::AnyValue,
            &[
                ("x", int(IntWidth::W32, true)),
                ("y", int(IntWidth::W8, false)),
            ],
            &[],
        );

        assert_eq!(typed.ty, None);
        assert_eq!(typed.only_message(), "expected `i32`, found `u8`");
        assert_eq!(typed.diagnostics[0].span, at(source, "y"));
        assert_eq!(typed.arithmetic.wrapping_operation_sites().len(), 0);
    }

    #[test]
    fn a_wrong_argument_count_is_reported_at_the_callee_like_a_user_function() {
        for (source, supplied) in [("wrapping_add(1)", 1), ("wrapping_rem(1, 2, 3)", 3)] {
            let name = &source[..source.find('(').unwrap()];

            let typed = type_of(source, Expectation::AnyValue);

            assert_eq!(typed.ty, None);
            assert_eq!(
                typed.only_message(),
                format!("`{name}` takes 2 argument(s) but {supplied} were supplied")
            );
            assert_eq!(typed.diagnostics[0].span, at(source, name));
            assert_eq!(typed.arithmetic.wrapping_operation_sites().len(), 0);
        }

        // 実引数の内部の誤りは、呼び出し先が解決できなくても報告される
        let typed = type_of("wrapping_add(nope)", Expectation::AnyValue);
        assert_eq!(typed.diagnostics.len(), 2, "{:?}", typed.messages());
    }

    #[test]
    fn a_constant_zero_divisor_is_reported_once_with_the_bare_operator_text() {
        for (source, message, divisor) in [
            ("wrapping_div(x, 0)", "division by zero", "0"),
            ("wrapping_rem(x, 0)", "remainder by zero", "0"),
            ("wrapping_div(1, 0)", "division by zero", "0"),
            ("wrapping_rem(1, -0)", "remainder by zero", "-0"),
        ] {
            let typed = type_with(
                source,
                Expectation::AnyValue,
                &[("x", int(IntWidth::W32, true))],
                &[],
            );

            assert_eq!(typed.ty, None, "{source}");
            assert_eq!(typed.only_message(), message, "{source}");
            assert_eq!(typed.diagnostics[0].span, at(source, divisor), "{source}");
        }
    }

    #[test]
    fn a_zero_dividend_or_a_non_constant_divisor_is_accepted() {
        for source in [
            "wrapping_div(0, x)",
            "wrapping_add(x, 0)",
            "wrapping_div(x, 1)",
        ] {
            let typed = type_with(
                source,
                Expectation::AnyValue,
                &[("x", int(IntWidth::W32, true))],
                &[],
            );
            assert!(
                typed.diagnostics.is_empty(),
                "{source}: {:?}",
                typed.messages()
            );
        }
    }

    #[test]
    fn unlisted_overflow_style_names_stay_undefined() {
        for name in ["wrapping_shl", "checked_pow", "saturating_mul"] {
            let source = format!("{name}(1, 2)");

            let typed = type_of(&source, Expectation::AnyValue);

            assert_eq!(typed.ty, None, "{source}");
            assert_eq!(typed.only_message(), format!("undefined function `{name}`"));
            assert_eq!(typed.diagnostics[0].span, at(&source, name));
        }
    }

    #[test]
    fn a_wrapping_name_used_as_a_value_is_an_undefined_variable() {
        let typed = type_of("wrapping_add", Expectation::AnyValue);

        assert_eq!(typed.only_message(), "undefined variable `wrapping_add`");
    }

    #[test]
    fn a_rejected_local_named_like_a_wrapping_op_is_not_called_again() {
        // 予約名の局所束縛は宣言時点で拒否済みなので、呼び出し位置では黙る
        let typed = type_with(
            "wrapping_add(1, 2)",
            Expectation::AnyValue,
            &[("wrapping_add", int(IntWidth::W32, true))],
            &[],
        );

        assert_eq!(typed.ty, None);
        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.arithmetic.wrapping_operation_sites().len(), 0);
    }

    #[test]
    fn nested_wrapping_calls_are_recorded_inner_first() {
        let source = "wrapping_add(wrapping_mul(x, 2), 3)";
        let u16_ty = int(IntWidth::W16, false);

        let typed = type_with(source, Expectation::AnyValue, &[("x", u16_ty.clone())], &[]);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty, Some(u16_ty));
        let sites: Vec<_> = typed
            .arithmetic
            .wrapping_operation_sites()
            .iter()
            .map(|(site, plan)| (*site, plan.op))
            .collect();
        assert_eq!(
            sites,
            [
                (at(source, "wrapping_mul(x, 2)"), WrappingOp::Mul),
                (at(source, source), WrappingOp::Add)
            ]
        );
        assert!(typed.arithmetic.wrapping_sites_are_well_formed());
    }

    #[test]
    fn a_wrapping_call_is_not_an_integer_constant_expression() {
        for source in [
            "wrapping_add(1, 2)",
            "wrapping_sub(1, 1)",
            "wrapping_div(8, 2)",
        ] {
            assert_eq!(eval_integer_const(&expression_of(source)), None, "{source}");
        }
    }

    // --- 期待型の無い保留どうしの持ち上げ ---

    fn wrapping_call_candidate_sites(typed: &Typed) -> Vec<Span> {
        typed
            .candidates
            .values
            .iter()
            .filter(|(_, candidate)| matches!(candidate, ValueCandidate::IntegerCall { .. }))
            .map(|(site, _)| *site)
            .collect()
    }

    fn wrapping_plan(op: WrappingOp, ty: &ResolvedType) -> WrappingPlan {
        let ResolvedType::Int { width, signed } = ty else {
            panic!("an integer type is expected");
        };
        WrappingPlan {
            op,
            width: *width,
            signed: *signed,
        }
    }

    #[test]
    fn a_lifted_call_takes_the_type_of_the_outer_suffixed_operand() {
        let u64_ty = int(IntWidth::W64, false);
        let source = "wrapping_add(1, 2) + 3u64";
        let call = at(source, "wrapping_add(1, 2)");

        let typed = type_of(source, Expectation::AnyValue);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty.as_ref(), Some(&u64_ty));
        assert_eq!(
            typed.arithmetic.wrapping_plan_at(call),
            Some(&wrapping_plan(WrappingOp::Add, &u64_ty))
        );
        assert_eq!(typed.arithmetic.wrapping_operation_sites().len(), 1);
        for literal in ["1", "2", "3u64"] {
            assert_eq!(
                typed.literals.type_at(at(source, literal)),
                Some(&u64_ty),
                "{literal}"
            );
        }
        assert_eq!(wrapping_call_candidate_sites(&typed), [call]);
        assert!(typed.arithmetic.wrapping_sites_are_well_formed());
    }

    #[test]
    fn nested_lifted_calls_settle_together_on_the_known_argument_type() {
        let u8_ty = int(IntWidth::W8, false);
        let source = "wrapping_add(wrapping_add(1, 2), x)";
        let inner = at(source, "wrapping_add(1, 2)");

        let typed = type_with(source, Expectation::AnyValue, &[("x", u8_ty.clone())], &[]);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty.as_ref(), Some(&u8_ty));
        let plans: Vec<_> = typed.arithmetic.wrapping_operation_sites().to_vec();
        assert_eq!(
            plans,
            [
                (inner, wrapping_plan(WrappingOp::Add, &u8_ty)),
                (at(source, source), wrapping_plan(WrappingOp::Add, &u8_ty)),
            ]
        );
        assert_eq!(typed.literals.type_at(at(source, "1")), Some(&u8_ty));
        assert_eq!(typed.literals.type_at(at(source, "2")), Some(&u8_ty));
        assert_eq!(
            wrapping_call_candidate_sites(&typed),
            [inner, at(source, source)]
        );
        assert!(typed.arithmetic.wrapping_sites_are_well_formed());
    }

    #[test]
    fn a_lifted_call_in_a_comparison_settles_on_the_other_operand_type() {
        let u8_ty = int(IntWidth::W8, false);
        let source = "wrapping_add(1, 2) == x";
        let call = at(source, "wrapping_add(1, 2)");

        let typed = type_with(source, Expectation::AnyValue, &[("x", u8_ty.clone())], &[]);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty, Some(ResolvedType::Bool));
        assert_eq!(
            typed.arithmetic.wrapping_plan_at(call),
            Some(&wrapping_plan(WrappingOp::Add, &u8_ty))
        );
        assert_eq!(typed.literals.type_at(at(source, "1")), Some(&u8_ty));
        assert_eq!(wrapping_call_candidate_sites(&typed), [call]);
    }

    #[test]
    fn a_lifted_call_with_nothing_else_to_decide_it_defaults_to_i32() {
        let i32_ty = int(IntWidth::W32, true);
        let source = "wrapping_mul(1, 2) == 2";
        let call = at(source, "wrapping_mul(1, 2)");

        let typed = type_of(source, Expectation::AnyValue);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(
            typed.arithmetic.wrapping_plan_at(call),
            Some(&wrapping_plan(WrappingOp::Mul, &i32_ty))
        );
        assert_eq!(typed.arithmetic.wrapping_operation_sites().len(), 1);
        assert_eq!(wrapping_call_candidate_sites(&typed), [call]);
    }

    #[test]
    fn an_integer_expectation_keeps_the_call_from_lifting() {
        let u64_ty = int(IntWidth::W64, false);
        let wrapping = "wrapping_add(1, 2) + 3u8";
        let bare = "(1 + 2) + 3u8";

        let typed = type_of(wrapping, Expectation::Value(&u64_ty));
        let reference = type_of(bare, Expectation::Value(&u64_ty));

        assert_eq!(typed.ty, None);
        assert_eq!(typed.messages(), reference.messages());
        assert_eq!(typed.messages(), ["expected `u64`, found `u8`"]);
        assert_eq!(
            typed.diagnostics[0].span,
            at(wrapping, "+"),
            "reported at the operator like the bare form"
        );
        assert_eq!(typed.arithmetic.wrapping_operation_sites().len(), 1);
    }

    #[test]
    fn a_lifted_call_is_finalized_by_each_kind_of_receiving_position() {
        let u8_ty = int(IntWidth::W8, false);
        let expected = Some(wrapping_plan(WrappingOp::Sub, &u8_ty));

        // 注釈付き let と return は、どちらも戻り値・初期値の期待型として整数型を渡す
        let source = "wrapping_sub(1, 2)";
        let typed = type_of(source, Expectation::Value(&u8_ty));
        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(
            typed.arithmetic.wrapping_plan_at(at(source, source)),
            expected.as_ref()
        );
        assert_eq!(typed.literals.type_at(at(source, "1")), Some(&u8_ty));

        let array = ResolvedType::Array {
            element: Box::new(u8_ty.clone()),
            length: 2,
        };
        let source = "[wrapping_sub(1, 2), 3]";
        let typed = type_of(source, Expectation::Value(&array));
        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(
            typed
                .arithmetic
                .wrapping_plan_at(at(source, "wrapping_sub(1, 2)")),
            expected.as_ref()
        );
        assert_eq!(typed.literals.type_at(at(source, "1")), Some(&u8_ty));

        let source = "f(wrapping_sub(1, 2))";
        let functions = [("f", signature(std::slice::from_ref(&u8_ty), u8_ty.clone()))];
        let typed = type_calling(source, Expectation::AnyValue, &functions);
        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(
            typed
                .arithmetic
                .wrapping_plan_at(at(source, "wrapping_sub(1, 2)")),
            expected.as_ref()
        );
        assert_eq!(typed.literals.type_at(at(source, "2")), Some(&u8_ty));
    }

    #[test]
    fn a_constant_zero_divisor_between_pending_literals_is_reported_once() {
        for (wrapping, bare, divisor) in [
            ("wrapping_div(1, 0)", "1 / 0", "0"),
            ("wrapping_rem(1, 0)", "1 % 0", "0"),
            ("wrapping_add(wrapping_div(1, 0), 2)", "(1 / 0) + 2", "0"),
        ] {
            let typed = type_of(wrapping, Expectation::AnyValue);
            let reference = type_of(bare, Expectation::AnyValue);

            assert_eq!(typed.ty, None, "{wrapping}");
            assert_eq!(typed.messages(), reference.messages(), "{wrapping}");
            assert_eq!(typed.diagnostics.len(), 1, "{wrapping}");
            assert_eq!(
                typed.diagnostics[0].span,
                at(wrapping, divisor),
                "{wrapping}"
            );
            assert_eq!(typed.arithmetic.wrapping_operation_sites().len(), 0);
        }
    }

    #[test]
    fn a_lifted_call_records_nothing_when_its_group_fails_to_settle() {
        let source = "wrapping_add(300, 1) + 3u8";

        let typed = type_of(source, Expectation::AnyValue);

        assert_eq!(typed.ty, None);
        assert!(
            typed.only_message().contains("`300` does not fit in `u8`"),
            "{:?}",
            typed.messages()
        );
        assert_eq!(typed.arithmetic.wrapping_operation_sites().len(), 0);
    }

    #[test]
    fn pending_floats_are_not_lifted_and_are_refused_as_floats() {
        for (source, refused) in [("wrapping_add(1.0, 2.0)", 2), ("wrapping_add(1, 2.0)", 1)] {
            let typed = type_of(source, Expectation::AnyValue);

            assert_eq!(typed.ty, None, "{source}");
            assert_eq!(
                typed.messages(),
                vec!["`wrapping_add` does not accept `f64`"; refused],
                "{source}"
            );
            assert_eq!(typed.arithmetic.wrapping_operation_sites().len(), 0);
        }
    }

    // --- wrapping_neg ---

    const SIGNED_TYPES: [(IntWidth, bool); 4] = [
        (IntWidth::W8, true),
        (IntWidth::W16, true),
        (IntWidth::W32, true),
        (IntWidth::W64, true),
    ];

    #[test]
    fn wrapping_neg_accepts_every_signed_type_and_records_its_plan() {
        for (width, signed) in SIGNED_TYPES {
            let ty = int(width, signed);
            let expected = Some(wrapping_plan(WrappingOp::Neg, &ty));

            let source = "wrapping_neg(x)";
            let typed = type_with(source, Expectation::AnyValue, &[("x", ty.clone())], &[]);
            assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
            assert_eq!(typed.ty, Some(ty.clone()));
            assert_eq!(
                typed.arithmetic.wrapping_plan_at(at(source, source)),
                expected.as_ref()
            );
            assert_eq!(typed.arithmetic.wrapping_operation_sites().len(), 1);
            assert_eq!(wrapping_call_candidate_sites(&typed), [at(source, source)]);

            // 即時の経路: 期待型が実引数のリテラルまで届く
            let source = "wrapping_neg(5)";
            let typed = type_of(source, Expectation::Value(&ty));
            assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
            assert_eq!(
                typed.arithmetic.wrapping_plan_at(at(source, source)),
                expected.as_ref()
            );
            assert_eq!(typed.literals.type_at(at(source, "5")), Some(&ty));
            assert_eq!(typed.arithmetic.wrapping_operation_sites().len(), 1);
            assert_eq!(wrapping_call_candidate_sites(&typed), [at(source, source)]);

            // 持ち上げた経路
            let source = "wrapping_neg(5) == x";
            let call = at(source, "wrapping_neg(5)");
            let typed = type_with(source, Expectation::AnyValue, &[("x", ty.clone())], &[]);
            assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
            assert_eq!(typed.arithmetic.wrapping_plan_at(call), expected.as_ref());
            assert_eq!(typed.literals.type_at(at(source, "5")), Some(&ty));
            assert_eq!(typed.arithmetic.wrapping_operation_sites().len(), 1);
            assert_eq!(wrapping_call_candidate_sites(&typed), [call]);
            assert!(typed.arithmetic.wrapping_sites_are_well_formed());
        }
    }

    #[test]
    fn wrapping_neg_on_a_minimum_literal_and_on_i32_by_default() {
        let i8_ty = int(IntWidth::W8, true);
        let source = "wrapping_neg(-128i8)";
        let typed = type_of(source, Expectation::AnyValue);
        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.ty, Some(i8_ty.clone()));
        assert_eq!(
            typed.arithmetic.wrapping_plan_at(at(source, source)),
            Some(&wrapping_plan(WrappingOp::Neg, &i8_ty))
        );

        let i32_ty = int(IntWidth::W32, true);
        let source = "wrapping_neg(5) == 2";
        let call = at(source, "wrapping_neg(5)");
        let typed = type_of(source, Expectation::AnyValue);
        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(
            typed.arithmetic.wrapping_plan_at(call),
            Some(&wrapping_plan(WrappingOp::Neg, &i32_ty))
        );
        assert_eq!(wrapping_call_candidate_sites(&typed), [call]);
    }

    /// 設計の表の5例。確定先は `u8`。
    const WRAPPING_NEG_UNSIGNED_CASES: [(&str, &[(&str, &str)]); 5] = [
        (
            "wrapping_neg(1)",
            &[("1", "`wrapping_neg` does not accept `u8`")],
        ),
        (
            "wrapping_add(wrapping_neg(1), wrapping_neg(2))",
            &[
                ("1", "`wrapping_neg` does not accept `u8`"),
                ("2", "`wrapping_neg` does not accept `u8`"),
            ],
        ),
        (
            "wrapping_neg(wrapping_neg(1))",
            &[("1", "`wrapping_neg` does not accept `u8`")],
        ),
        (
            "wrapping_neg(300)",
            &[("300", "`300` does not fit in `u8`")],
        ),
        (
            "wrapping_add(wrapping_neg(300), wrapping_neg(2))",
            &[
                ("300", "`300` does not fit in `u8`"),
                ("2", "`wrapping_neg` does not accept `u8`"),
            ],
        ),
    ];

    #[test]
    fn wrapping_neg_into_unsigned_is_refused_identically_on_both_paths() {
        let u8_ty = int(IntWidth::W8, false);
        for (expression, expected) in WRAPPING_NEG_UNSIGNED_CASES {
            let immediate = type_of(expression, Expectation::Value(&u8_ty));
            let lifted_comparison = format!("{expression} == x");
            let lifted = type_with(
                &lifted_comparison,
                Expectation::AnyValue,
                &[("x", u8_ty.clone())],
                &[],
            );
            let lifted_sum = format!("{expression} + 1u8");
            let lifted_by_sum = type_of(&lifted_sum, Expectation::AnyValue);

            for (typed, source) in [
                (&immediate, expression),
                (&lifted, lifted_comparison.as_str()),
                (&lifted_by_sum, lifted_sum.as_str()),
            ] {
                let found: Vec<_> = typed
                    .diagnostics
                    .iter()
                    .map(|diagnostic| (diagnostic.span, diagnostic.message.as_str()))
                    .collect();
                let wanted: Vec<_> = expected
                    .iter()
                    .map(|(text, message)| (at(source, text), *message))
                    .collect();
                assert_eq!(found, wanted, "{source}");
                assert_eq!(typed.ty, None, "{source}");
                assert_eq!(
                    typed.arithmetic.wrapping_operation_sites().len(),
                    0,
                    "{source}"
                );
            }
        }
    }

    #[test]
    fn wrapping_neg_refuses_an_unsigned_known_operand_at_the_operand() {
        for (width, signed) in [
            (IntWidth::W8, false),
            (IntWidth::W16, false),
            (IntWidth::W32, false),
            (IntWidth::W64, false),
        ] {
            let ty = int(width, signed);
            let source = "wrapping_neg(x)";

            let typed = type_with(source, Expectation::AnyValue, &[("x", ty.clone())], &[]);

            assert_eq!(typed.ty, None);
            assert_eq!(
                typed.only_message(),
                format!("`wrapping_neg` does not accept `{}`", cx_name(&ty))
            );
            assert_eq!(typed.diagnostics[0].span, at(source, "x"));
            assert_eq!(typed.arithmetic.wrapping_operation_sites().len(), 0);
        }
    }

    fn cx_name(ty: &ResolvedType) -> String {
        let ResolvedType::Int { width, signed } = ty else {
            panic!("an integer type is expected");
        };
        integer_type_name(*width, *signed)
    }

    #[test]
    fn wrapping_neg_refuses_non_integer_operands_at_the_operand() {
        let point = ResolvedType::Struct(StructId(0));
        let kinds = [
            ("bool", ResolvedType::Bool),
            ("f32", ResolvedType::Float(FloatWidth::F32)),
            ("f64", ResolvedType::Float(FloatWidth::F64)),
            ("P", point),
            (
                "[i32; 2]",
                ResolvedType::Array {
                    element: Box::new(int(IntWidth::W32, true)),
                    length: 2,
                },
            ),
        ];
        for (shown, ty) in kinds {
            let source = "wrapping_neg(x)";
            let typed = type_with(source, Expectation::AnyValue, &[("x", ty)], &[schema("P")]);

            assert_eq!(typed.ty, None, "{shown}");
            assert_eq!(
                typed.only_message(),
                format!("`wrapping_neg` does not accept `{shown}`")
            );
            assert_eq!(typed.diagnostics[0].span, at(source, "x"));
            assert_eq!(typed.arithmetic.wrapping_operation_sites().len(), 0);
        }

        let source = "wrapping_neg(g())";
        let functions = [("g", signature(&[], ResolvedType::Unit))];
        let typed = type_calling(source, Expectation::AnyValue, &functions);
        assert_eq!(
            typed.only_message(),
            "`wrapping_neg` does not accept `Unit`"
        );
        assert_eq!(typed.diagnostics[0].span, at(source, "g()"));

        // 整数の期待型があっても浮動小数リテラルはf64の拒否になる
        let i32_ty = int(IntWidth::W32, true);
        for (source, expectation) in [
            ("wrapping_neg(1.5)", Expectation::AnyValue),
            ("wrapping_neg(1.5)", Expectation::Value(&i32_ty)),
        ] {
            let typed = type_of(source, expectation);
            assert_eq!(typed.only_message(), "`wrapping_neg` does not accept `f64`");
            assert_eq!(typed.diagnostics[0].span, at(source, "1.5"));
            assert_eq!(typed.arithmetic.wrapping_operation_sites().len(), 0);
        }
    }

    #[test]
    fn wrapping_neg_with_a_wrong_argument_count_is_reported_at_the_callee() {
        for (source, supplied) in [("wrapping_neg()", 0), ("wrapping_neg(1, 2)", 2)] {
            let typed = type_of(source, Expectation::AnyValue);

            assert_eq!(typed.ty, None);
            assert_eq!(
                typed.only_message(),
                format!("`wrapping_neg` takes 1 argument(s) but {supplied} were supplied")
            );
            assert_eq!(typed.diagnostics[0].span, at(source, "wrapping_neg"));
            assert_eq!(typed.arithmetic.wrapping_operation_sites().len(), 0);
        }

        // 二項は1引数で呼べない
        let typed = type_of("wrapping_add(1)", Expectation::AnyValue);
        assert_eq!(
            typed.only_message(),
            "`wrapping_add` takes 2 argument(s) but 1 were supplied"
        );
    }

    #[test]
    fn wrapping_neg_nests_with_binary_calls_one_plan_and_one_candidate_each() {
        let i16_ty = int(IntWidth::W16, true);
        let source = "wrapping_add(wrapping_neg(1), wrapping_neg(wrapping_neg(2))) == x";
        let typed = type_with(source, Expectation::AnyValue, &[("x", i16_ty.clone())], &[]);

        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        let sites: Vec<_> = typed
            .arithmetic
            .wrapping_operation_sites()
            .iter()
            .map(|(site, plan)| (*site, plan.op, plan.width, plan.signed))
            .collect();
        let w = IntWidth::W16;
        assert_eq!(
            sites,
            [
                (at(source, "wrapping_neg(1)"), WrappingOp::Neg, w, true),
                (at(source, "wrapping_neg(2)"), WrappingOp::Neg, w, true),
                (
                    at(source, "wrapping_neg(wrapping_neg(2))"),
                    WrappingOp::Neg,
                    w,
                    true
                ),
                (
                    at(
                        source,
                        "wrapping_add(wrapping_neg(1), wrapping_neg(wrapping_neg(2)))"
                    ),
                    WrappingOp::Add,
                    w,
                    true
                ),
            ]
        );
        let candidates = wrapping_call_candidate_sites(&typed);
        assert_eq!(
            candidates,
            sites.iter().map(|(site, ..)| *site).collect::<Vec<_>>()
        );
        assert!(typed.arithmetic.wrapping_sites_are_well_formed());

        // 即時の経路でも同じ表になる
        let source = "wrapping_add(wrapping_neg(x), 1)";
        let typed = type_with(
            source,
            Expectation::Value(&i16_ty),
            &[("x", i16_ty.clone())],
            &[],
        );
        assert!(typed.diagnostics.is_empty(), "{:?}", typed.messages());
        assert_eq!(typed.arithmetic.wrapping_operation_sites().len(), 2);
        assert_eq!(wrapping_call_candidate_sites(&typed).len(), 2);
        assert!(typed.arithmetic.wrapping_sites_are_well_formed());
    }
}

#[cfg(test)]
#[path = "typing/owned_string_index_tests.rs"]
mod owned_string_index_tests;

#[cfg(test)]
#[path = "typing/owned_string_comparison_tests.rs"]
mod owned_string_comparison_tests;
