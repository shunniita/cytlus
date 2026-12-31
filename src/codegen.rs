use crate::types::StringComparison;
mod allocator;
mod arithmetic;
mod array_repeat;
mod bitwise;
mod borrow_text;
#[cfg(test)]
mod borrow_text_tests;
mod bounds;
mod c_callbacks;
mod casts;
mod closures;
mod entry_point;
mod export_entry;
mod export_header;
mod extern_calls;
mod floats;
mod io;
mod iterator_foreach;
mod owned_array;
mod owned_string;
mod propagation;
mod range_foreach;
mod runtime;
mod saturating;
mod sequencing;
mod strings;
mod subslices;
mod tagged_unions;
mod wrapping;

#[cfg(test)]
mod postfix_integration_tests;
#[cfg(test)]
mod propagation_tests;

#[derive(Clone)]
struct CExpr {
    text: String,
    form: CExprForm,
}

const UNIT_VALUE: &str = "((unsigned char)0)";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Demand {
    Value,
    Discard,
}

struct CallStage<'a> {
    function: &'a str,
    scalar: Option<(ExpressionSpill, String)>,
}

struct InfixRenderStep<'a> {
    site: Span,
    operator: &'a str,
    owned_operands: [bool; 2],
    unit_equality: bool,
    sequenced_helper: Option<&'a str>,
}

#[derive(Clone, Copy)]
enum InfixSequence {
    Checked,
    Float { consume_root_ordering: bool },
}

struct SequencedInfixStep<'a> {
    helper: &'a str,
    left: String,
    result: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CBinaryOp {
    Mul,
    Div,
    Rem,
    Add,
    Sub,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    And,
    Or,
}

impl CBinaryOp {
    fn from_operator(op: &str) -> Self {
        match op {
            "*" => Self::Mul,
            "/" => Self::Div,
            "%" => Self::Rem,
            "+" => Self::Add,
            "-" => Self::Sub,
            "<" => Self::Lt,
            "<=" => Self::Le,
            ">" => Self::Gt,
            ">=" => Self::Ge,
            "==" => Self::Eq,
            "!=" => Self::Ne,
            "&&" => Self::And,
            "||" => Self::Or,
            _ => unreachable!("the gate rejects an unsupported operator"),
        }
    }
    fn precedence(self) -> u8 {
        match self {
            Self::Mul | Self::Div | Self::Rem => 7,
            Self::Add | Self::Sub => 6,
            Self::Lt | Self::Le | Self::Gt | Self::Ge => 5,
            Self::Eq | Self::Ne => 4,
            Self::And => 3,
            Self::Or => 2,
        }
    }
    fn comparison(self) -> bool {
        matches!(
            self,
            Self::Lt | Self::Le | Self::Gt | Self::Ge | Self::Eq | Self::Ne
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CExprForm {
    Atom,
    Postfix,
    Prefix,
    Binary(CBinaryOp),
    Assign,
    Comma,
}

impl CExprForm {
    fn precedence(self) -> u8 {
        match self {
            Self::Atom => 10,
            Self::Postfix => 9,
            Self::Prefix => 8,
            Self::Binary(op) => op.precedence(),
            Self::Assign => 1,
            Self::Comma => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OperandSide {
    Left,
    Right,
}
enum CExprContext {
    Value,
    AssignmentValue,
    Condition,
    Operand {
        parent: CExprForm,
        side: OperandSide,
    },
}

fn in_context(expr: CExpr, context: CExprContext) -> String {
    let group = match context {
        CExprContext::Value => false,
        CExprContext::AssignmentValue => expr.form == CExprForm::Comma,
        CExprContext::Condition => expr.form == CExprForm::Assign,
        CExprContext::Operand { parent, side } => {
            let weaker = expr.form.precedence() < parent.precedence();
            let different_association = expr.form.precedence() == parent.precedence()
                && match parent {
                    CExprForm::Binary(_) | CExprForm::Comma => side == OperandSide::Right,
                    CExprForm::Assign | CExprForm::Prefix => side == OperandSide::Left,
                    _ => false,
                };
            let warning = matches!(
                (parent, expr.form),
                (
                    CExprForm::Binary(CBinaryOp::Or),
                    CExprForm::Binary(CBinaryOp::And)
                )
            ) || matches!((parent, expr.form),
                    (CExprForm::Binary(parent), CExprForm::Binary(child)) if parent.comparison() && child.comparison());
            weaker || different_association || warning
        }
    };
    if group {
        format!("({})", expr.text)
    } else {
        expr.text
    }
}

use crate::TargetProfile;
use crate::ast::{
    BlockStatement, DeferBody, DeferCondition, Expression, FunctionDef, Mutability, Parameter,
    Statement,
};
use crate::cnames::{CNames, CTempType, ExpressionSpill, integer_name};
use crate::creserved::{self, NamePosition};
use crate::diagnostic::Span;
use crate::numeric::{IntegerMagnitude, IntegerRadix, parse_integer_literal};
use crate::reachability::KeepSet;
use crate::semantic::SemanticModel;
use crate::token::Token;
use crate::types::{
    AllocLeaf, ArrayAssignPlan, BitwiseOp, BufferAccess, CallResultPlan, CheckedOp, EvaluationPlan,
    EvaluationPlanKind, FloatOp, FloatWidth, FunctionId, IntegerEmission, ParameterPassing,
    ResolvedType, StructId, TypeDefinition, WrappingOp,
};
use crate::validated::{FunctionDeclaration, ValidatedProgram};
use arithmetic::{checked_helper, checked_shift_calculation, shift_amount_out_of_range};
use bitwise::bitwise_helper;
use casts::cast_helper;
#[cfg(test)]
use floats::emit_float;
use runtime::trap_entry;
use saturating::saturating_helper;
use strings::{StringHelperNeeds, string_literal, string_support};
use wrapping::wrapping_helper;

fn join_c_expression_groups(mut parts: Vec<String>, separator: &str) -> String {
    while parts.len() > 32 {
        parts = parts
            .chunks(32)
            .map(|chunk| format!("({})", chunk.join(separator)))
            .collect();
    }
    parts.join(separator)
}

/// 検証済みの大きさと出力文脈から、Cの整数式を組み立てます。
///
/// `u64` の広い値は `UINT64_C`、`i64` の最小値は単項マイナス列の外側で
/// `INT64_MIN`として出します。素の10進のままだと、Cの整数定数は型接尾辞が無い場合に
/// `int`から順に当てはまる型が選ばれるため、`LLONG_MAX`を超える正の大きさの型が
/// 処理系依存になります。
fn emit_integer(magnitude: IntegerMagnitude, emission: IntegerEmission) -> String {
    match emission {
        IntegerEmission::LegacyDecimal => magnitude.value().to_string(),
        IntegerEmission::Int64Minimum => {
            unreachable!("the signed minimum is emitted by its enclosing unary minus")
        }
        IntegerEmission::Uint64Constant => format!("UINT64_C({})", magnitude.value()),
    }
}

/// 大きさ `magnitude` の負の10進定数を、どの C 処理系でも負の値になる綴りで返します。
///
/// MSVC は `2147483648`〜`4294967295` の接尾辞なし10進定数を C90 の規則で `unsigned long` とし、
/// 単項マイナスを付けても正のままになります。この範囲だけを書き換え、他は `None` を返します。
fn portable_negative_decimal(magnitude: u64) -> Option<String> {
    match magnitude {
        2_147_483_648 => Some("INT32_MIN".to_string()),
        2_147_483_649..=4_294_967_295 => Some(format!("-INT64_C({magnitude})")),
        _ => None,
    }
}

fn negated_integer_literal_span(expr: &Expression) -> Option<crate::diagnostic::Span> {
    let Expression::Prefix {
        operator, right, ..
    } = expr
    else {
        return None;
    };
    if operator != "-" {
        return None;
    }
    match right.as_ref() {
        Expression::IntegerLiteral { token, .. } => Some(token.span),
        nested => negated_integer_literal_span(nested),
    }
}

#[cfg(test)]
fn c_declarator(
    ty: &ResolvedType,
    name: &str,
    validated: &ValidatedProgram,
    names: &CNames,
) -> String {
    format_declaration(ty, name, |ty| c_base_type(ty, validated, names))
}

fn c_return_type(ty: &ResolvedType, resolve: impl FnOnce(&ResolvedType) -> String) -> String {
    match ty {
        ResolvedType::Unit => "void".to_owned(),
        _ => resolve(ty),
    }
}

fn format_declaration(
    ty: &ResolvedType,
    name: &str,
    mut c_type: impl FnMut(&ResolvedType) -> String,
) -> String {
    if let ResolvedType::CCallback {
        parameters,
        return_type,
    } = ty
    {
        let params: Vec<_> = parameters
            .iter()
            .map(|p| {
                if p.passing == ParameterPassing::Value {
                    c_type(&p.ty)
                } else {
                    "void *".to_owned()
                }
            })
            .collect();
        let params = if params.is_empty() {
            "void".to_owned()
        } else {
            params.join(", ")
        };
        format!("{} (*{name})({params})", c_return_type(return_type, c_type))
    } else if name.is_empty() {
        c_type(ty)
    } else {
        format!("{} {name}", c_type(ty))
    }
}

/// ハンドルの基本型はポインターなので、`const` を前に置くと指す先の修飾になってしまう。
fn format_const_declaration(base: String, ty: &ResolvedType, name: &str) -> String {
    if matches!(ty, ResolvedType::OpaqueHandle(_)) {
        format!("{base} const {name}")
    } else {
        format!("const {base} {name}")
    }
}

#[cfg(test)]
fn c_temp_declarator(
    ty: &CTempType,
    name: &str,
    validated: &ValidatedProgram,
    names: &CNames,
) -> String {
    format_temp_declaration(ty, name, |ty| c_base_type(ty, validated, names))
}

/// C の関数は、ハンドルを持つ変数ではなく、ハンドルが指す先への参照を受け取ります。
fn format_borrowed_handle(
    access: crate::types::ReferenceAccess,
    ty: &ResolvedType,
    name: &str,
    c_type: impl FnOnce(&ResolvedType) -> String,
) -> String {
    let qualifier = if access == crate::types::ReferenceAccess::Shared {
        "const "
    } else {
        ""
    };
    format!("{qualifier}{}{name}", c_type(ty))
}

fn format_temp_declaration(
    ty: &CTempType,
    name: &str,
    c_type: impl FnOnce(&ResolvedType) -> String,
) -> String {
    match ty {
        CTempType::Value(ty) => format!("{} {name}", c_type(ty)),
        CTempType::ReadOnlyPlacePointer(ty) => {
            format_const_declaration(c_type(ty), ty, &format!("*{name}"))
        }
        CTempType::PlacePointer(ty) => format!("{} *{name}", c_type(ty)),
    }
}

/// 宣言のうち、名前より前に置く部分を返します。
///
/// スカラはpreludeのtypedefと同じ綴りを使います。
fn c_base_type(ty: &ResolvedType, validated: &ValidatedProgram, names: &CNames) -> String {
    match ty {
        ResolvedType::OpaqueHandle(id) => format!("struct {} *", validated.opaque_name(*id)),
        ResolvedType::Unit => "unsigned char".to_string(),
        ResolvedType::Bool => "bool".to_string(),
        ResolvedType::Int { .. } => integer_name(ty),
        ResolvedType::CInt(kind) => kind.c_spelling().to_string(),
        ResolvedType::Float(width) => match width {
            FloatWidth::F32 => "f32".to_string(),
            FloatWidth::F64 => "f64".to_string(),
        },
        ResolvedType::Str | ResolvedType::StrView => names.string_names().ty.clone(),
        ResolvedType::Char => "u32".to_string(),
        ResolvedType::Struct(id) => names.struct_c_name(*id).to_string(),
        ResolvedType::Enum(id) => names.enum_c_name(*id).to_string(),
        ResolvedType::Tuple(_) => names.tuple_type(ty).to_string(),
        ResolvedType::Array { .. } => names.array_type(ty).to_string(),
        ResolvedType::Slice { .. } => names.slice_type(ty).to_string(),
        ResolvedType::Function { .. } => names.closures.signature(ty).ty.clone(),
        ResolvedType::CCallback { .. } => {
            unreachable!("a C callback requires a function pointer declarator")
        }
        ResolvedType::Unknown | ResolvedType::OpaqueParameter { .. } => {
            unreachable!("an unresolved type never reaches code generation")
        }
    }
}

/// ブロックが「if式ひとつだけ」で構成される場合に、その中身を返します。
/// パーサが `else if` をこの形で表現するため、ここで検出して `} else if` に畳み込みます。
fn single_if_expression(
    block: &BlockStatement,
) -> Option<(&Expression, &BlockStatement, Option<&BlockStatement>)> {
    match block.statements.as_slice() {
        [
            Statement::Expression {
                expression:
                    Expression::If {
                        condition,
                        consequence,
                        alternative,
                        ..
                    },
                ..
            },
        ] => Some((condition, consequence, alternative.as_ref())),
        _ => None,
    }
}

/// 整数型のビット幅を返します。
fn integer_bits(ty: &ResolvedType) -> u32 {
    let ResolvedType::Int { width, .. } = ty else {
        unreachable!("a cast plan holds only integer types");
    };
    width.bits()
}

fn integer_is_signed(ty: &ResolvedType) -> bool {
    let ResolvedType::Int { signed, .. } = ty else {
        unreachable!("a cast plan holds only integer types");
    };
    *signed
}

#[derive(Default, Clone, Copy)]
struct FloatUse {
    f32: bool,
    f64: bool,
}

/// C言語のコード生成を行う構造体
///
/// 意味解析と数値文脈検証の両方を通した境界からのみ構築できます。未検証の `Program` や
/// 片方だけの検証結果を受け取れないようにすることで、値域が確定していない整数リテラルと
/// 解決されていない型がCへ出ていく経路を、ともに型で塞いでいます。
pub struct CodeGenerator<'a> {
    /// 生成されたコード行のリスト
    output: Vec<String>,
    /// 現在のインデントレベル
    indent_level: usize,
    /// 整数リテラルの出力文脈と宣言位置の型を引く検証済み境界
    validated: &'a ValidatedProgram<'a>,
    /// 生成 C の識別子。宣言・参照・ヘルパ定義がこの 1 つの表を引きます。
    names: CNames,
    /// 描画した評価計画の台帳。描画し忘れと二重描画を生成の最後に検出します。
    plan_ledger: sequencing::PlanLedger,
    /// prelude のヘッダと停止の入口の形を選ぶ対象環境。
    profile: TargetProfile,
    keep_set: KeepSet,
    entry_plan: Option<crate::entry_point::EntryPointPlan>,
    defer_frames: Vec<DeferFrame>,
    current_body: Option<crate::types::BodyId>,
    expression_spills: std::cell::Cell<[usize; ExpressionSpill::ALL.len()]>,
    match_string_eq_used: std::cell::Cell<bool>,
    /// 次に出力する本体の先頭で、読まれないかもしれない長さの変数の数。
    unread_length_bindings: usize,
    float_use: std::cell::Cell<FloatUse>,
    pub(crate) loop_stack: Vec<LoopControlContext>,
    pub(crate) next_loop_id: usize,
}

pub(crate) struct LoopControlContext {
    pub(crate) loop_entry_depth: usize,
    pub(crate) break_label: String,
    pub(crate) continue_label: String,
    pub(crate) break_used: bool,
    pub(crate) continue_used: bool,
}

struct RenderedDefer {
    condition: DeferCondition,
    lines: Vec<String>,
}

#[derive(Default)]
struct DeferFrame {
    reached: Vec<RenderedDefer>,
}

impl<'a> CodeGenerator<'a> {
    fn record_float_use(&self, width: FloatWidth) {
        let mut used = self.float_use.get();
        match width {
            FloatWidth::F32 => used.f32 = true,
            FloatWidth::F64 => used.f64 = true,
        }
        self.float_use.set(used);
    }

    fn c_type(&self, ty: &ResolvedType) -> String {
        if let ResolvedType::Float(width) = ty {
            self.record_float_use(*width);
        }
        c_base_type(ty, self.validated, &self.names)
    }

    fn c_decl(&self, ty: &ResolvedType, name: &str) -> String {
        format_declaration(ty, name, |ty| self.c_type(ty))
    }

    fn c_const_decl(&self, ty: &ResolvedType, name: &str) -> String {
        format_const_declaration(self.c_type(ty), ty, name)
    }

    fn c_temp_decl(&self, ty: &CTempType, name: &str) -> String {
        format_temp_declaration(ty, name, |ty| self.c_type(ty))
    }

    /// 検証済み境界からコード生成器を作ります。
    pub fn new(validated: &'a ValidatedProgram<'a>) -> Self {
        Self::with_profile(validated, TargetProfile::Hosted)
    }

    /// 対象環境を指定してコード生成器を作ります。
    pub fn with_profile(validated: &'a ValidatedProgram<'a>, profile: TargetProfile) -> Self {
        Self::build(validated, profile, None, KeepSet::compute(validated))
    }

    pub(crate) fn with_entry_plan(
        validated: &'a ValidatedProgram<'a>,
        profile: TargetProfile,
        plan: crate::entry_point::EntryPointPlan,
        keep_set: KeepSet,
    ) -> Self {
        Self::build(validated, profile, Some(plan), keep_set)
    }

    fn build(
        validated: &'a ValidatedProgram<'a>,
        profile: TargetProfile,
        entry_plan: Option<crate::entry_point::EntryPointPlan>,
        keep_set: KeepSet,
    ) -> Self {
        let names = CNames::build_with_entry_plan(
            validated,
            entry_plan
                .as_ref()
                .unwrap_or(&crate::entry_point::EntryPointPlan::None),
            &keep_set,
        );
        CodeGenerator {
            profile,
            keep_set,
            entry_plan,
            output: vec![],
            indent_level: 0,
            validated,
            names,
            plan_ledger: sequencing::PlanLedger::default(),
            defer_frames: Vec::new(),
            current_body: None,
            expression_spills: Default::default(),
            match_string_eq_used: std::cell::Cell::new(false),
            unread_length_bindings: 0,
            float_use: Default::default(),
            loop_stack: Vec::new(),
            next_loop_id: 0,
        }
    }

    pub fn with_keep_set(mut self, keep_set: KeepSet) -> Self {
        if self
            .validated
            .type_definitions()
            .iter()
            .any(|definition| matches!(definition, TypeDefinition::Slice(_)))
            || self.keep_set.needs_substring != keep_set.needs_substring
            || self.keep_set.io_needs() != keep_set.io_needs()
            || self.keep_set.alloc_needs() != keep_set.alloc_needs()
            || self.keep_set.array_needs() != keep_set.array_needs()
            || self.validated.has_callables()
            || !self.validated.callback_arguments().is_empty()
            || self.validated.uses_c_int(&keep_set) != self.names.size_fits_uintmax_name().is_some()
        {
            self.names = CNames::build_with_entry_plan(
                self.validated,
                self.entry_plan
                    .as_ref()
                    .unwrap_or(&crate::entry_point::EntryPointPlan::None),
                &keep_set,
            );
        }
        self.keep_set = keep_set;
        self
    }

    /// プログラム全体のCコードを生成します。
    /// 必要なヘッダや型定義を含みます。
    ///
    /// # 戻り値
    ///
    /// 生成されたCコードの文字列
    pub fn generate(&mut self) -> String {
        self.keep_set.alloc_needs().check_profile(self.profile);
        self.keep_set.array_needs().check_profile(self.profile);
        // 取り込むヘッダをプログラムの内容で変えると、拒否する名前の集合が内容依存になる
        for header in creserved::HEADERS {
            if self.profile == TargetProfile::Hosted || header.freestanding {
                self.emit(header.spelling);
            }
        }
        let uses_c_int = self.validated.uses_c_int(&self.keep_set);
        let entry_guard = self.emit_entry_prelude(uses_c_int);
        for &header in self.names.io.headers() {
            if header != "#include <limits.h>" || !self.output.iter().any(|line| line == header) {
                self.emit(header);
            }
        }
        let float_checks_at = self.output.len();
        self.emit("");
        self.emit("// Basic Type Definitions");
        for typedef in creserved::TYPEDEFS {
            self.emit(&format!("typedef {} {};", typedef.source, typedef.alias));
        }
        if let Some(name) = self.names.size_fits_uintmax_name() {
            self.emit(&format!(
                "typedef char {name}[(SIZE_MAX <= UINTMAX_MAX) ? 1 : -1];"
            ));
        }
        self.emit("");

        // siteから一覧を作り直すと、最初の使用箇所を除いたときにhelperの順序が変わる。
        let arithmetic_plans: Vec<_> = self
            .validated
            .checked_operations()
            .into_iter()
            .filter(|plan| self.keeps_plan(SemanticModel::checked_operation_sites, plan))
            .collect();
        let received_lengths: Vec<_> = self.validated.received_length_casts().collect();
        let cast_plans: Vec<_> = self
            .names
            .cast_helpers()
            .filter(|(plan, _)| {
                self.keeps_plan(SemanticModel::cast_operation_sites, plan)
                    || received_lengths.contains(plan)
            })
            .collect();
        let float_plans: Vec<_> = self
            .names
            .float_helpers()
            .filter(|(plan, _)| self.keeps_plan(SemanticModel::float_operation_sites, plan))
            .collect();
        let bitwise_plans: Vec<_> = self
            .names
            .bitwise_helpers()
            .filter(|(plan, _)| self.keeps_plan(SemanticModel::bitwise_operation_sites, plan))
            .collect();
        let wrapping_plans: Vec<_> = self
            .names
            .wrapping_helpers()
            .filter(|(plan, _)| self.keeps_plan(SemanticModel::wrapping_operation_sites, plan))
            .collect();
        let saturating_plans: Vec<_> = self
            .names
            .saturating_helpers()
            .filter(|(plan, _)| self.keeps_plan(SemanticModel::saturating_operation_sites, plan))
            .collect();
        let string_needs = StringHelperNeeds {
            next_char: self.kept_uses(SemanticModel::foreach_sources).any(|ty| {
                matches!(ty, ResolvedType::Str | ResolvedType::StrView)
                    || self
                        .validated
                        .owned_string_type()
                        .is_some_and(|id| *ty == ResolvedType::Struct(id))
            }),
            eq: self
                .validated
                .body_uses(|body| {
                    body.strings()
                        .comparison_sites()
                        .iter()
                        .filter(|(_, kind)| *kind == StringComparison::Equality)
                        .map(|(site, _)| (*site, ()))
                })
                .any(|((body, _), ())| self.keep_set.keeps_body(body)),
            compare: self
                .validated
                .body_uses(|body| {
                    body.strings()
                        .comparison_sites()
                        .iter()
                        .filter(|(_, kind)| *kind == StringComparison::Ordering)
                        .map(|(site, _)| (*site, ()))
                })
                .any(|((body, _), ())| self.keep_set.keeps_body(body)),
            at_signed: self
                .kept_uses(|body| body.strings().index_sites())
                .any(|plan| plan.signed),
            at_unsigned: self
                .kept_uses(|body| body.strings().index_sites())
                .any(|plan| !plan.signed),
            c_string: self
                .validated
                .body_uses(SemanticModel::extern_argument_checks)
                .any(|((body, _), check)| {
                    self.keep_set.keeps_body(body)
                        && matches!(check, crate::types::ExternArgumentCheck::CString)
                }),
        };
        let bounds_plans = self.bounds_helper_plans();
        let needs_trap = self
            .validated
            .body_uses(|body| {
                body.foreach_sources().iter().filter_map(move |(site, _)| {
                    matches!(
                        &body.foreach_plan_at(*site)?.source,
                        crate::types::ForEachSourcePlan::Range {
                            check_zero: true,
                            ..
                        }
                    )
                    .then_some((*site, ()))
                })
            })
            .any(|((body, _), ())| self.keep_set.keeps_body(body))
            || self
                .validated
                .evaluation_plan_uses()
                .any(|((body, _), kind)| {
                    kind == crate::types::EvaluationPlanKind::Subslice
                        && self.keep_set.keeps_body(body)
                })
            || !bounds_plans.is_empty()
            || !arithmetic_plans.is_empty()
            || float_plans.iter().any(|(plan, _)| plan.op == FloatOp::Div)
            || cast_plans.iter().any(|(plan, _)| plan.needs_check())
            || wrapping_plans
                .iter()
                .any(|(plan, _)| matches!(plan.op, WrappingOp::Div | WrappingOp::Rem))
            || string_needs.at_signed
            || string_needs.at_unsigned
            || string_needs.c_string
            || self.keep_set.owned_string_needs().needs_checked_next_char
            || !self.names.extern_length_checks().is_empty()
            || self.validated.export_entries().next().is_some()
            || self.keep_set.alloc_needs().trap()
            || self.keep_set.array_needs().trap();
        let trap_name = needs_trap.then(|| self.names.trap().to_string());

        let bounds_helpers: Vec<_> = bounds_plans
            .into_iter()
            .map(|signed| {
                let trap = trap_name
                    .as_deref()
                    .expect("a runtime bounds site implies needs_trap");
                if signed {
                    bounds::signed_index_helper(self.names.index_signed().unwrap(), trap)
                } else {
                    bounds::unsigned_index_helper(self.names.index_unsigned().unwrap(), trap)
                }
            })
            .collect();

        let conversion_helpers: Vec<String> = cast_plans
            .into_iter()
            .map(|(plan, name)| {
                cast_helper(plan, name, self.names.cast_value(), trap_name.as_deref())
            })
            .collect();

        let arithmetic_helpers: Vec<String> = arithmetic_plans
            .iter()
            .map(|plan| {
                let name = self.names.arithmetic_helper(plan).to_string();
                checked_helper(
                    plan,
                    &name,
                    trap_name
                        .as_deref()
                        .expect("a checked op implies needs_trap"),
                )
            })
            .collect();

        let float_helpers: Vec<String> = float_plans
            .into_iter()
            .map(|(plan, name)| self.float_helper(plan, name, trap_name.as_deref()))
            .collect();

        let bitwise_helpers: Vec<String> = bitwise_plans
            .into_iter()
            .map(|(plan, names)| bitwise_helper(plan, names))
            .collect();

        let wrapping_helpers: Vec<String> = wrapping_plans
            .into_iter()
            .map(|(plan, names)| {
                let trap = matches!(plan.op, WrappingOp::Div | WrappingOp::Rem).then(|| {
                    trap_name
                        .as_deref()
                        .expect("a wrapping div/rem implies needs_trap")
                });
                wrapping_helper(plan, names, trap)
            })
            .collect();

        let string_helpers = self
            .names
            .strings()
            .filter(|_| self.keep_set.uses_str())
            .map(|names| string_support(names, string_needs, trap_name.as_deref()))
            .unwrap_or_default();
        let saturating_helpers: Vec<_> = saturating_plans
            .into_iter()
            .map(|(plan, names)| {
                saturating_helper(plan, &names.function, &names.left, &names.right)
            })
            .collect();
        // 呼ぶhelperより先に定義し、停止の入口のprototypeを不要にする。
        if let Some(trap_name) = trap_name.as_deref() {
            self.emit("// Runtime");
            self.emit(&trap_entry(trap_name, self.profile));
            self.emit("");
        }
        for line in bounds_helpers.iter().flat_map(|helper| helper.lines()) {
            self.emit(line);
        }
        if !bounds_helpers.is_empty() {
            self.emit("");
        }
        self.emit_helper_section("// Conversion Helpers", &conversion_helpers);
        self.emit_helper_section("// Arithmetic Helpers", &arithmetic_helpers);
        self.emit_helper_section("// Float Helpers", &float_helpers);
        self.emit_helper_section("// Bitwise Helpers", &bitwise_helpers);
        self.emit_helper_section("// Wrapping Helpers", &wrapping_helpers);
        self.emit_helper_section("// Saturating Helpers", &saturating_helpers);
        let string_start = self.output.len();
        self.emit_helper_section("// String Support", &string_helpers);
        let string_end = self.output.len();
        let io_runtime = self.io_runtime();
        self.emit_helper_section("// IO Runtime", &io_runtime);

        let functions = self.generate_declarations();

        for (func_id, func) in functions {
            self.generate_function(func_id, func);
            self.emit("");
            self.generate_export_entry(func_id, func);
        }
        self.generate_closure_bodies();

        if self.match_string_eq_used.get() && !string_needs.eq {
            let helpers = string_support(
                self.names.string_names(),
                StringHelperNeeds {
                    eq: true,
                    ..string_needs
                },
                trap_name.as_deref(),
            );
            let end = self.output.len();
            self.emit_helper_section("// String Support", &helpers);
            let section = self.output.split_off(end);
            self.output.splice(string_start..string_end, section);
        }

        let float_checks = self.float_format_checks();
        self.output.splice(
            float_checks_at..float_checks_at,
            float_checks.lines().map(str::to_owned),
        );

        self.emit_entry_startup();
        if entry_guard {
            self.emit("#endif");
            self.emit("");
        }
        self.plan_ledger
            .assert_kept_rendered(self.validated, &self.keep_set);
        self.output.join("\n")
    }

    fn generate_type_definitions(&mut self) {
        for (id, tag) in self.validated.opaque_types() {
            if self.keep_set.keeps_type(&ResolvedType::OpaqueHandle(id)) {
                self.emit(&format!("struct {tag};"));
            }
        }
        // struct・enum・配列wrapperは意味解析が決めた順に出す。Cは不完全型を値として
        // 持てないので、含まれる側が先に出ている必要がある。構文木自体は並べ替えない。
        let definitions: Vec<_> = self
            .validated
            .type_definitions()
            .iter()
            .filter(|definition| match definition {
                TypeDefinition::Struct(id) => self.keep_set.keeps_type(&ResolvedType::Struct(*id)),
                TypeDefinition::Enum(id) => self.keep_set.keeps_type(&ResolvedType::Enum(*id)),
                TypeDefinition::Array(ty)
                | TypeDefinition::Tuple(ty)
                | TypeDefinition::Slice(ty) => self.keep_set.keeps_type(ty),
            })
            .collect();
        if let Some(control) = self.alloc_forward_declaration() {
            self.emit(&control);
        }
        for control in self.array_forward_declarations() {
            self.emit(&control);
        }
        if !definitions.is_empty() {
            self.emit("// Struct Definitions");
            for definition in definitions {
                match definition {
                    TypeDefinition::Struct(id) => self.generate_struct(*id),
                    TypeDefinition::Enum(id) => self.generate_enum(*id),
                    TypeDefinition::Tuple(ty) => self.generate_tuple(ty),
                    TypeDefinition::Array(ty) => self.generate_array_wrapper(ty),
                    TypeDefinition::Slice(ty) => self.generate_slice(ty),
                }
                self.emit("");
            }
        }
    }

    fn generate_declarations(&mut self) -> Vec<(FunctionId, &'a FunctionDef)> {
        self.generate_type_definitions();
        self.emit_helper_section("// Owned String Support", &self.owned_string_view_helper());
        self.emit_helper_section("// Allocator Support", &self.alloc_support());
        self.emit_helper_section("// Owned Array Support", &self.array_support());
        self.emit_helper_section("// Repeated Array Elements", &self.repeat_helpers());

        if let Some(slice) = self
            .validated
            .body_uses(SemanticModel::string_byte_borrow_sites)
            .find_map(|((body, _), ty)| self.keep_set.keeps_body(body).then_some(ty))
        {
            self.emit(&strings::byte_view_helper(
                self.names.string_names(),
                self.names.slice_type(slice),
                self.names.slice_members(),
            ));
            self.emit("");
        }
        self.generate_nullable_opaque_helpers();
        self.generate_closure_types();

        // 定義順に依存せず呼び出せるよう、本体より前に全関数を宣言する。
        // これが無いと後方定義の関数呼び出しが暗黙の関数宣言となり、C99以降ではエラーになる。
        let functions: Vec<_> = self
            .validated
            .defined_functions()
            .filter(|(id, _)| {
                // 呼び出しは領域ごとの初期化に置き換わるので、関数としては使われない。
                self.keep_set.keeps_function(*id)
                    && self.validated.alloc_leaf(*id) != Some(AllocLeaf::FixedInit)
            })
            .collect();
        let externs: Vec<_> = self
            .validated
            .extern_functions()
            .filter(|(id, _)| {
                self.validated.canonical_function(*id) == *id && self.keep_set.keeps_extern(*id)
            })
            .collect();
        if !functions.is_empty() || !externs.is_empty() {
            self.emit("// Function Prototypes");
            for (func_id, func) in &functions {
                let signature = self.format_signature(*func_id, &func.params);
                self.emit(&format!("{};", signature));
                if self.names.export_entry(*func_id).is_some() {
                    let entry = self.format_entry_signature(
                        *func_id,
                        func,
                        |ty| self.c_type(ty),
                        |name| name,
                    );
                    self.emit(&format!("{entry};"));
                }
            }
            for &(func_id, func) in &externs {
                let signature = self.format_signature(func_id, &func.params);
                self.emit(&format!("extern {signature};"));
            }
            self.emit("");
        }

        self.generate_callback_entries();
        self.generate_extern_thunks(&externs);
        self.generate_extern_length_checks();
        self.generate_closure_prototypes();
        functions
    }

    fn convert_nullable_opaque_result(&self, function: Option<FunctionId>, call: String) -> String {
        if let Some(result) = function.and_then(|id| self.validated.nullable_opaque_return(id)) {
            format!(
                "{}({call})",
                self.names.nullable_opaque_helper(result.option)
            )
        } else {
            call
        }
    }

    fn generate_nullable_opaque_helpers(&mut self) {
        for result in self.keep_set.nullable_opaque_returns(self.validated) {
            let schema = self.validated.enum_schema(result.option);
            let some = schema
                .variant("Some")
                .expect("validated std.Option has Some")
                .id;
            let none = schema
                .variant("None")
                .expect("validated std.Option has None")
                .id;
            let name = self.names.nullable_opaque_helper(result.option);
            let ty = self.names.enum_c_name(result.option);
            let parameter = self.names.cast_value();
            let declaration = self.c_decl(&ResolvedType::OpaqueHandle(result.handle), parameter);
            let some = self.render_enum_value(result.option, some, &[parameter.to_owned()]);
            let none = self.render_enum_value(result.option, none, &[]);
            self.emit(&format!(
                "static {ty} {name}({declaration}) {{ return {parameter} != 0 ? {some} : {none}; }}"
            ));
            self.emit("");
        }
    }

    fn kept_uses<'s, T: 's>(
        &'s self,
        sites: impl Fn(&'s SemanticModel) -> &'s [(Span, T)] + 's,
    ) -> impl Iterator<Item = &'s T> + 's {
        self.validated
            .body_uses(move |body| sites(body).iter().map(|(span, value)| (*span, value)))
            .filter_map(|((body, site), value)| {
                let kept = match body {
                    crate::types::BodyId::Function(crate::types::BodyOwner::Concrete(id)) => {
                        self.keep_set.keeps_function_site((id, site))
                    }
                    _ => self.keep_set.keeps_body(body),
                };
                (kept && !self.validated.in_fixed_capacity(body, site)).then_some(value)
            })
    }

    fn bounds_helper_plans(&self) -> Vec<bool> {
        [true, false].into_iter().filter(|signed| {
            self.kept_uses(SemanticModel::bounds_sites).any(|plan| {
                matches!(plan, crate::types::BoundsSite::Runtime { signed: sign, .. } if sign == signed)
            })
        }).collect()
    }

    fn body(&self) -> &SemanticModel {
        self.current_body.map_or_else(
            || self.validated.body(None),
            |body| {
                self.validated
                    .body_semantics(body)
                    .expect("emitted body has semantics")
            },
        )
    }

    fn temp_for(&self, key: crate::types::TempKey) -> &str {
        self.try_body_temp(key)
            .expect("emitted plan has a temporary")
    }

    fn temp_at(&self, span: Span) -> &str {
        self.temp_for(crate::cnames::legacy_temp_key(span))
    }

    fn keeps_plan<T: PartialEq>(
        &self,
        sites: impl for<'s> Fn(&'s SemanticModel) -> &'s [(Span, T)],
        plan: &T,
    ) -> bool {
        self.kept_uses(sites).any(|candidate| candidate == plan)
    }

    /// 指定されたコード行を現在のインデントレベルで出力バッファに追加します。
    fn emit(&mut self, code: &str) {
        let indent = "    ".repeat(self.indent_level);
        self.output.push(format!("{}{}", indent, code));
    }

    /// ヘルパー定義群を見出し付きで出力します。空なら何も出しません。
    fn emit_helper_section(&mut self, heading: &str, helpers: &[String]) {
        if helpers.is_empty() {
            return;
        }
        self.emit(heading);
        for line in helpers.iter().flat_map(|helper| helper.lines()) {
            self.emit(line);
        }
        self.emit("");
    }

    /// 構造体定義のコードを生成します。
    fn generate_struct(&mut self, id: StructId) {
        for line in self.format_struct(id, |ty| self.c_type(ty)) {
            self.emit(&line);
        }
    }

    fn format_struct(
        &self,
        id: StructId,
        c_type: impl Fn(&ResolvedType) -> String + Copy,
    ) -> Vec<String> {
        let name = self.names.struct_c_name(id).to_string();
        let mut lines = vec![format!("typedef struct {name} {{")];
        if let Some(members) = self.array_members(id, c_type) {
            lines.extend(members.iter().map(|member| format!("    {member}")));
            lines.push(format!("}} {name};"));
            return lines;
        }
        if self.validated.struct_fields(id).is_empty() {
            // 標準Cには空structが無い。Cytlusのfield集合には加えず、値コピーに使える
            // 完全型として1byteのstorageを持たせる（C互換layoutの保証はしない）。
            let members = match self.validated.alloc_type(id) {
                Some(ty) => self.alloc_members(ty),
                None => vec![format!(
                    "unsigned char {};",
                    self.names.empty_struct_member()
                )],
            };
            lines.extend(members.iter().map(|member| format!("    {member}")));
        }
        for field in self.validated.struct_fields(id) {
            let field_name = self
                .names
                .c_name(&field.name, NamePosition::Member)
                .to_string();
            lines.push(format!(
                "    {};",
                format_declaration(&field.ty, &field_name, c_type)
            ));
        }
        lines.push(format!("}} {name};"));
        lines
    }

    fn generate_tuple(&mut self, ty: &ResolvedType) {
        let ResolvedType::Tuple(elements) = ty else {
            unreachable!()
        };
        let name = self.names.tuple_type(ty).to_string();
        self.emit(&format!("typedef struct {name} {{"));
        self.indent_level += 1;
        for (index, element) in elements.iter().enumerate() {
            self.emit(&format!(
                "{};",
                self.c_decl(element, self.names.tuple_member(index))
            ));
        }
        self.indent_level -= 1;
        self.emit(&format!("}} {name};"));
    }

    /// 固定長配列を値として扱うためのstruct wrapperを生成します。
    fn generate_array_wrapper(&mut self, ty: &ResolvedType) {
        let ResolvedType::Array { element, length } = ty else {
            unreachable!("an array type definition must contain an array type")
        };
        let name = self.names.array_type(ty).to_string();
        let items = self.names.array_items().to_string();
        self.emit(&format!("typedef struct {name} {{"));
        self.indent_level += 1;
        self.emit(&format!(
            "{};",
            self.c_decl(element, &format!("{items}[{length}]"))
        ));
        self.indent_level -= 1;
        self.emit(&format!("}} {name};"));
    }

    fn generate_slice(&mut self, ty: &ResolvedType) {
        let ResolvedType::Slice { element, access } = ty else {
            unreachable!()
        };
        let name = self.names.slice_type(ty).to_string();
        let (data, len) = self.names.slice_members();
        let qualifier = if *access == crate::types::ReferenceAccess::Shared {
            "const "
        } else {
            ""
        };
        let pointer = format!("{qualifier}{} *{data};", self.c_type(element));
        let length = format!("int64_t {len};");
        self.emit(&format!("typedef struct {name} {{"));
        self.indent_level += 1;
        self.emit(&pointer);
        self.emit(&length);
        self.indent_level -= 1;
        self.emit(&format!("}} {name};"));
    }

    fn parameter_name<'b>(&'b self, parameter: &'b Parameter) -> &'b str {
        match parameter.binding_name() {
            Some(id) => self.names.c_name(&id.value, NamePosition::BlockScope),
            None => self.names.parameter_c_name(parameter.pattern.span()),
        }
    }

    /// 関数のシグネチャ（`i32 add(i32 a, i32 b)`）を組み立てます。
    /// プロトタイプ宣言と定義の両方から使うため、ここに1箇所だけ置いています。
    fn format_signature(&self, func_id: FunctionId, parameters: &[Parameter]) -> String {
        self.format_signature_with_type(func_id, parameters, |ty| self.c_type(ty), |name| name)
    }

    fn format_signature_with_type(
        &self,
        func_id: FunctionId,
        parameters: &[Parameter],
        c_type: impl Fn(&ResolvedType) -> String + Copy,
        parameter_name: impl Fn(&str) -> &str,
    ) -> String {
        let signature = self.validated.function_signature(func_id);
        let params: Vec<_> = if self.validated.lowers_extern_call(func_id) {
            self.extern_parameter_declarations(func_id, parameters, c_type, parameter_name)
        } else if let Some(site) = self.array_fixed_parameter(func_id) {
            vec![site]
        } else {
            parameters
                .iter()
                .zip(&signature.params)
                .map(|(p, param)| {
                    let name = parameter_name(self.parameter_name(p));
                    self.format_parameter_with_type(func_id, param, name, c_type)
                })
                .collect()
        };
        // C では引数なしを `()` にすると「引数の情報なし」の意味になるため `void` と明記する
        let params_str = if params.is_empty() {
            "void".to_string()
        } else {
            params.join(", ")
        };

        let name = self.names.function_c_name(func_id);
        let declarator = self.format_abi_declarator_with_type(func_id, name, c_type);
        let exported = matches!(
            self.validated.function(func_id),
            FunctionDeclaration::Defined(definition) if definition.export.is_some()
        ) && !self.validated.needs_export_entry(func_id);
        let external = self.validated.is_extern(func_id)
            || exported
            || (self.validated.is_public_main(func_id) && !self.is_entry_body(func_id));
        let linkage = if external { "" } else { "static " };
        format!("{linkage}{declarator}({params_str})")
    }

    fn format_abi_declarator(&self, func_id: FunctionId, name: &str) -> String {
        self.format_abi_declarator_with_type(func_id, name, |ty| self.c_type(ty))
    }

    fn format_abi_declarator_with_type(
        &self,
        func_id: FunctionId,
        name: &str,
        c_type: impl Fn(&ResolvedType) -> String,
    ) -> String {
        let abi_return = self
            .validated
            .nullable_opaque_return(func_id)
            .map(|result| ResolvedType::OpaqueHandle(result.handle));
        let return_type = abi_return
            .as_ref()
            .unwrap_or(&self.validated.function_signature(func_id).return_type);
        match return_type {
            ResolvedType::Unit => format!("void {name}"),
            _ => format_declaration(return_type, name, c_type),
        }
    }

    fn format_parameter(
        &self,
        func_id: FunctionId,
        parameter: &crate::types::ParameterType,
        name: &str,
    ) -> String {
        self.format_parameter_with_type(func_id, parameter, name, |ty| self.c_type(ty))
    }

    fn format_parameter_with_type(
        &self,
        func_id: FunctionId,
        parameter: &crate::types::ParameterType,
        name: &str,
        c_type: impl Fn(&ResolvedType) -> String,
    ) -> String {
        use crate::types::ReferenceAccess::Shared;
        let ty = &parameter.ty;
        match parameter.passing {
            ParameterPassing::Value => format_declaration(ty, name, c_type),
            ParameterPassing::Reference(_) if matches!(ty, ResolvedType::Slice { .. }) => {
                format_declaration(ty, name, c_type)
            }
            ParameterPassing::Reference(access)
                if self.validated.is_extern(func_id)
                    && matches!(ty, ResolvedType::OpaqueHandle(_)) =>
            {
                format_borrowed_handle(access, ty, name, c_type)
            }
            ParameterPassing::Reference(access) => format_temp_declaration(
                &if access == Shared {
                    CTempType::ReadOnlyPlacePointer(ty.clone())
                } else {
                    CTempType::PlacePointer(ty.clone())
                },
                name,
                c_type,
            ),
        }
    }

    /// 関数定義のコードを生成します。
    fn generate_function(&mut self, func_id: FunctionId, func: &FunctionDef) {
        if let Some(shift) = self.validated.checked_shift(func_id) {
            self.generate_checked_shift(func_id, &func.params, &shift);
            return;
        }
        if self.validated.io_leaf(func_id).is_some()
            || self.validated.format_plan(func_id).is_some()
        {
            self.generate_io_body(func_id, &func.params);
            return;
        }
        if let Some(leaf) = self.validated.alloc_leaf(func_id) {
            self.generate_alloc_body(func_id, &func.params, leaf);
            return;
        }
        if let Some((leaf, element)) = self.validated.array_leaf(func_id) {
            let element = element.clone();
            self.generate_array_body(func_id, &func.params, leaf, &element);
            return;
        }
        self.current_body = Some(crate::types::BodyId::Function(
            crate::types::BodyOwner::Concrete(func_id),
        ));
        self.next_loop_id = 0;
        let signature = self.format_signature(func_id, &func.params);
        self.emit(&format!("{} {{", signature));
        self.indent_level += 1;
        self.generate_closure_storage(crate::types::BodyId::Function(
            crate::types::BodyOwner::Concrete(func_id),
        ));
        self.indent_level -= 1;

        // `self.names` の借用を `self.emit` の呼び出しより先に終わらせるため、
        // 宣言文字列へ先に落とす。
        let temp_decls = self.temp_declarations(
            self.names
                .temps_in(func_id)
                .iter()
                .chain(self.names.evaluation_temps_in(func_id)),
            self.names.temp_sites_in(func_id),
        );
        if !temp_decls.is_empty() {
            self.indent_level += 1;
            for decl in &temp_decls {
                self.emit(&format!("{decl};"));
            }
            self.indent_level -= 1;
            self.emit("");
        }

        self.emit_function_parameters(&func.params);
        self.unread_length_bindings = func.length_bindings();
        self.emit_function_body(&func.body);
        self.emit("}");
        self.current_body = None;
    }

    fn generate_checked_shift(
        &mut self,
        id: FunctionId,
        params: &[Parameter],
        shift: &crate::validated::CheckedShift<'_>,
    ) {
        let signature = self.format_signature(id, params);
        let [value, amount] = params else {
            unreachable!("checked shifts have two parameters");
        };
        let value = self.parameter_name(value);
        let amount = self.parameter_name(amount);
        let invalid_amount = shift_amount_out_of_range(shift.ty, amount);
        let (declaration, result) =
            checked_shift_calculation(shift, value, amount, self.names.checked_shl_bits_name());
        let schema = self.validated.enum_schema(shift.option);
        let none = self.render_enum_value(shift.option, schema.variant("None").unwrap().id, &[]);
        let some =
            self.render_enum_value(shift.option, schema.variant("Some").unwrap().id, &[result]);

        self.emit(&format!("{signature} {{"));
        self.indent_level += 1;
        self.emit(&format!("if ({invalid_amount}) {{ return {none}; }}"));
        if let Some(declaration) = declaration {
            self.emit(&declaration);
        }
        self.emit(&format!("return {some};"));
        self.indent_level -= 1;
        self.emit("}");
    }

    fn temp_declarations<'temps>(
        &self,
        temps: impl Iterator<Item = &'temps (String, CTempType)>,
        sites: impl Iterator<Item = (&'temps crate::types::TempKey, &'temps str)>,
    ) -> Vec<String> {
        let superseded = self.superseded_propagation_temps();
        let facts = self.validated.body_analysis(self.body_context());
        let facts = facts.expect("emitted body has an analysis");
        let used_names = (!superseded.is_empty() || !facts.fixed_sites.is_empty()).then(|| {
            sites
                .filter(|(key, _)| !superseded.contains(key) && !facts.in_fixed_capacity(key.owner))
                .map(|(_, name)| name)
                .collect::<std::collections::HashSet<_>>()
        });
        temps
            .filter(|(name, _)| {
                used_names
                    .as_ref()
                    .is_none_or(|names| names.contains(name.as_str()))
            })
            .map(|(name, ty)| self.c_temp_decl(ty, name))
            .collect()
    }

    fn emit_function_parameters(&mut self, parameters: &[Parameter]) {
        for p in parameters {
            if p.binding_name().is_none() {
                let param_name = self.names.parameter_c_name(p.pattern.span()).to_string();
                let arm = self
                    .body()
                    .let_pattern_at(p.pattern.span())
                    .expect("parameter pattern arm must exist");
                let declarations = self.pattern_binding_declarations(&p.pattern, arm, &param_name);
                self.indent_level += 1;
                for declaration in declarations {
                    self.emit(&declaration);
                }
                self.indent_level -= 1;
            }
        }
    }

    fn emit_function_body(&mut self, block: &BlockStatement) {
        let declarations_at = self.output.len();
        self.emit_block_body(block);
        let counts = self
            .expression_spills
            .replace([0; ExpressionSpill::ALL.len()]);
        let indent = "    ".repeat(self.indent_level + 1);
        let declarations = ExpressionSpill::ALL
            .into_iter()
            .zip(counts)
            .filter(|(_, count)| *count > 0)
            .map(|(kind, count)| {
                match kind {
                    ExpressionSpill::F32 => self.record_float_use(FloatWidth::F32),
                    ExpressionSpill::F64 => self.record_float_use(FloatWidth::F64),
                    _ => {}
                }
                let name = self.names.expression_spill_name(kind);
                let ty = kind.c_type();
                format!("{indent}{ty} {name}[{count}];")
            })
            .collect::<Vec<_>>();
        self.output
            .splice(declarations_at..declarations_at, declarations);
    }

    /// ブロック内の文を1段深いインデントで出力します（`{` と `}` は呼び出し側が出力）。
    fn emit_block_body(&mut self, block: &BlockStatement) {
        self.defer_frames.push(DeferFrame::default());
        self.indent_level += 1;
        // 長さの仮引数は、本体で読まなくても変数になる。
        let lengths = std::mem::take(&mut self.unread_length_bindings);
        for (index, stmt) in block.statements.iter().enumerate() {
            self.generate_statement(stmt);
            if index < lengths
                && let Statement::Let { name, .. } = stmt
            {
                let name = self.names.c_name(&name.value, NamePosition::BlockScope);
                self.emit(&format!("(void){name};"));
            }
        }
        // 最後の`return`、`break`、`continue`がこのframeのdeferを貼り終えているので、到達しない終わりへは重ねない。
        if !matches!(
            block.statements.last(),
            Some(Statement::Return { .. } | Statement::Break { .. } | Statement::Continue { .. })
        ) {
            self.emit_defers(1, None);
        }
        self.defer_frames.pop();
        self.indent_level -= 1;
    }

    fn render_defer(&mut self, condition: DeferCondition, body: &DeferBody) {
        let output = std::mem::take(&mut self.output);
        let indent_level = std::mem::replace(&mut self.indent_level, 0);
        match body {
            DeferBody::Statement(statement) => self.generate_statement(statement),
            DeferBody::Block(block) => {
                self.emit("{");
                self.emit_block_body(block);
                self.emit("}");
            }
        }
        let lines = std::mem::replace(&mut self.output, output);
        self.indent_level = indent_level;
        self.defer_frames
            .last_mut()
            .expect("defer belongs to a block")
            .reached
            .push(RenderedDefer { condition, lines });
    }

    fn emit_defers(&mut self, frame_count: usize, error_condition: Option<&str>) {
        let indent = "    ".repeat(self.indent_level);
        for deferred in self
            .defer_frames
            .iter()
            .rev()
            .take(frame_count)
            .flat_map(|frame| frame.reached.iter().rev())
        {
            let body_indent = match deferred.condition {
                DeferCondition::Always => indent.clone(),
                DeferCondition::OnError => {
                    let Some(condition) = error_condition else {
                        continue;
                    };
                    self.output.push(format!("{indent}if ({condition}) {{"));
                    format!("{indent}    ")
                }
            };
            self.output.extend(
                deferred
                    .lines
                    .iter()
                    .map(|line| format!("{body_indent}{line}")),
            );
            if deferred.condition == DeferCondition::OnError {
                self.output.push(format!("{indent}}}"));
            }
        }
    }

    fn generate_return(&mut self, value: Option<&Expression>) {
        let value = value.map(|value| self.evaluate_expression(value));
        if *self.body_return().1 == ResolvedType::Unit {
            if let Some(value) = value {
                let code = in_context(value, CExprContext::Value);
                self.emit(&format!("(void)({code});"));
            }
            self.generate_prepared_return(None);
        } else {
            self.generate_prepared_return(value);
        }
    }

    fn generate_prepared_return(&mut self, value: Option<CExpr>) {
        let Some(value) = value else {
            self.emit_defers(self.defer_frames.len(), None);
            self.emit("return;");
            return;
        };
        if self
            .defer_frames
            .iter()
            .all(|frame| frame.reached.is_empty())
        {
            let code = in_context(value, CExprContext::Value);
            self.emit(&format!("return {code};"));
            return;
        }

        let code = in_context(value, CExprContext::AssignmentValue);
        let (name, ty) = self.body_return();
        let name = name.to_string();
        let declaration = self.c_decl(ty, &name);
        self.emit("{");
        self.indent_level += 1;
        self.emit(&format!("{declaration} = {code};"));
        let error_condition = self
            .defer_frames
            .iter()
            .flat_map(|frame| &frame.reached)
            .any(|deferred| deferred.condition == DeferCondition::OnError)
            .then(|| {
                let result = self
                    .validated
                    .body_standard_result(self.body_context())
                    .expect("errdefer belongs to a standard Result function");
                format!(
                    "{name}.{} == UINT64_C({})",
                    self.names.enum_tag_member(),
                    result.err_variant.0
                )
            });
        self.emit_defers(self.defer_frames.len(), error_condition.as_deref());
        self.emit(&format!("return {name};"));
        self.indent_level -= 1;
        self.emit("}");
    }

    /// 伝播を含む条件は到達した枝内で評価するため、`else if`を畳み込まない
    fn generate_if_statement(
        &mut self,
        site: Span,
        condition: &Expression,
        consequence: &BlockStatement,
        alternative: Option<&BlockStatement>,
    ) {
        if self
            .validated
            .propagation_evaluation_at(self.body_context(), site)
            .is_some()
        {
            let cond = in_context(self.evaluate_expression(condition), CExprContext::Condition);
            self.emit(&format!("if ({cond}) {{"));
            self.emit_block_body(consequence);
            if let Some(alt) = alternative {
                self.emit("} else {");
                self.emit_block_body(alt);
            }
            self.emit("}");
            return;
        }
        let mut keyword = "if";
        let mut condition = condition;
        let mut consequence = consequence;
        let mut alternative = alternative;

        loop {
            let cond_code = self.expression_in(condition, CExprContext::Condition);
            self.emit(&format!("{} ({}) {{", keyword, cond_code));
            self.emit_block_body(consequence);

            let Some(alt) = alternative else {
                self.emit("}");
                return;
            };

            match single_if_expression(alt) {
                Some((next_cond, next_conseq, next_alt)) => {
                    keyword = "} else if";
                    condition = next_cond;
                    consequence = next_conseq;
                    alternative = next_alt;
                }
                None => {
                    self.emit("} else {");
                    self.emit_block_body(alt);
                    self.emit("}");
                    return;
                }
            }
        }
    }

    /// 文 (Statement) のコードを生成します。
    fn generate_statement(&mut self, stmt: &Statement) {
        match stmt {
            Statement::Defer {
                condition, body, ..
            } => self.render_defer(condition.clone(), body),
            Statement::BorrowText { .. } => self.generate_borrow_text(stmt),
            Statement::Match {
                token,
                scrutinee,
                arms,
                close,
            } => self.generate_match_statement(
                Span::new(token.span.start, close.end),
                scrutinee,
                arms,
            ),
            Statement::Return { return_value, .. } => {
                self.generate_return(return_value.as_ref());
            }
            Statement::TupleLet {
                token,
                names,
                value,
            }
            | Statement::TupleAssign {
                token,
                names,
                value,
            } => {
                let temp = self
                    .temp_for(crate::types::TempKey {
                        owner: token.span,
                        role: crate::types::TempRole::TupleBinding,
                        ordinal: 0,
                    })
                    .to_string();
                let expr_code = self.generate_initializer(value);
                self.emit(&format!("{temp} = {expr_code};"));
                for (index, binding) in names.iter().enumerate() {
                    let name = self.names.c_name(&binding.value, NamePosition::BlockScope);
                    let destination = if matches!(stmt, Statement::TupleAssign { .. }) {
                        name.to_string()
                    } else {
                        let ty = self.body().resolved_type_at(binding.token.span);
                        self.c_const_decl(ty, name)
                    };
                    self.emit(&format!(
                        "{destination} = {temp}.{};",
                        self.names.tuple_member(index)
                    ));
                }
            }
            Statement::PatternLet {
                token,
                pattern,
                value,
                ..
            } => {
                self.emit_pattern_let(token, pattern, value, None);
            }
            Statement::LetElse {
                token,
                pattern,
                value,
                alternative,
                ..
            } => {
                self.emit_pattern_let(token, pattern, value, Some(alternative));
            }
            Statement::Let {
                name,
                value,
                mutability,
                ..
            } => {
                let fills_declaration = self.repeat_literal(value).is_some_and(|(_, plan)| {
                    matches!(plan.fill, crate::types::RepeatFill::Declared(_))
                });
                // 型注釈の有無で分けない。注釈が無い宣言の型を決めるのは意味解析の責務で、
                // ここで規則を持ち直すと二重になる。
                let ty = self.body().resolved_type_at(name.token.span);
                let name = self.names.c_name(&name.value, NamePosition::BlockScope);
                let declaration = match mutability {
                    Mutability::Immutable if !fills_declaration => self.c_const_decl(ty, name),
                    _ => self.c_decl(ty, name),
                };
                let expr_code = self.generate_initializer(value);
                if fills_declaration {
                    self.emit(&format!("{declaration};"));
                    self.emit(&format!("{expr_code};"));
                } else {
                    self.emit(&format!("{declaration} = {expr_code};"));
                }
            }
            Statement::While {
                condition, body, ..
            } => {
                self.enter_loop();
                self.emit_loop_start(Some(condition));
                self.emit_block_body(body);
                let context = self.finish_loop_body();
                self.emit("}");
                self.emit_break_target(context);
            }
            Statement::ForEach {
                token,
                header,
                binding,
                source,
                body,
            } => {
                if let Some(plan) = self
                    .validated
                    .iterator_foreach_at(self.body_context(), *header)
                {
                    let crate::ast::ForEachSource::Array { expression } = source.as_ref() else {
                        unreachable!("an iterator plan requires an expression source");
                    };
                    self.generate_iterator_foreach(plan, expression, binding, body);
                } else {
                    self.generate_range_foreach(token.span, source, body);
                }
            }
            Statement::For {
                initializer,
                condition,
                update,
                body,
                ..
            } => {
                self.emit("{");
                self.indent_level += 1;
                if let Some(initializer) = initializer {
                    self.generate_statement(initializer);
                }
                self.enter_loop();
                self.emit_loop_start(condition.as_ref());
                self.indent_level += 1;
                self.emit("{");
                self.emit_block_body(body);
                self.emit("}");
                let context = self.finish_loop_body();
                if let Some(update) = update {
                    self.generate_expression_statement(update);
                }
                self.indent_level -= 1;
                self.emit("}");
                self.indent_level -= 1;
                self.emit("}");
                self.emit_break_target(context);
            }
            Statement::Expression { expression, .. } => {
                // if式を文として使う場合、Cのif/else文として生成
                if let Expression::If {
                    condition,
                    consequence,
                    alternative,
                    ..
                } = expression
                {
                    if self
                        .validated
                        .propagation_evaluation_at(self.body_context(), expression.span())
                        .is_some()
                    {
                        self.record_plan(expression.span(), EvaluationPlanKind::Propagation);
                    }
                    self.generate_if_statement(
                        expression.span(),
                        condition,
                        consequence,
                        alternative.as_ref(),
                    );
                } else {
                    self.generate_expression_statement(expression);
                }
            }
            Statement::Break { .. } => {
                let (count, label) = {
                    let context = self.loop_stack.last_mut().expect("break belongs to a loop");
                    context.break_used = true;
                    (
                        self.defer_frames.len() - context.loop_entry_depth,
                        context.break_label.clone(),
                    )
                };
                self.emit_defers(count, None);
                self.emit(&format!("goto {label};"));
            }
            Statement::Continue { .. } => {
                let (count, label) = {
                    let context = self
                        .loop_stack
                        .last_mut()
                        .expect("continue belongs to a loop");
                    context.continue_used = true;
                    (
                        self.defer_frames.len() - context.loop_entry_depth,
                        context.continue_label.clone(),
                    )
                };
                self.emit_defers(count, None);
                self.emit(&format!("goto {label};"));
            }
        }
    }

    fn emit_pattern_let(
        &mut self,
        token: &Token,
        pattern: &crate::ast::Pattern,
        value: &Expression,
        alternative: Option<&BlockStatement>,
    ) {
        let temp = self
            .temp_for(crate::types::TempKey {
                owner: token.span,
                role: crate::types::TempRole::PatternLetSubject,
                ordinal: 0,
            })
            .to_string();
        // An assignment needs a compound literal; the brace initializer is valid only in a declaration.
        let expr_code = in_context(
            self.evaluate_expression(value),
            CExprContext::AssignmentValue,
        );
        self.emit(&format!("{temp} = {expr_code};"));
        let arm = self
            .body()
            .let_pattern_at(token.span)
            .expect("pattern let arm must exist");
        let else_branch =
            alternative.map(|block| (block, self.pattern_let_condition(&arm.pattern, &temp)));
        let declarations = self.pattern_binding_declarations(pattern, arm, &temp);
        if let Some((alternative, cond)) = else_branch {
            self.emit(&format!("if (!({cond})) {{"));
            self.emit_block_body(alternative);
            self.emit("}");
        }
        for declaration in declarations {
            self.emit(&declaration);
        }
    }

    fn generate_expression_statement(&mut self, expression: &Expression) {
        if let Expression::Match {
            scrutinee, arms, ..
        } = expression
            && self
                .body()
                .match_plan_at(expression.span())
                .is_some_and(|plan| plan.result_type == ResolvedType::Unit)
        {
            if let Some(plan) = self
                .validated
                .propagation_evaluation_at(self.body_context(), expression.span())
            {
                assert!(plan.result.is_none(), "discarded Unit match owns a result");
                self.record_plan(expression.span(), EvaluationPlanKind::Propagation);
            }
            self.generate_expression_match_statement(expression.span(), scrutinee, arms);
            return;
        }
        let value = self.evaluate_expression_for(expression, Demand::Discard);
        let code = in_context(value, CExprContext::Value);
        if self.body().discards_move_value(expression.span())
            || self.is_unit_read(expression)
            || self.is_unit_equality(expression)
            || matches!(
                expression,
                Expression::Constructor { .. }
                    | Expression::Match { .. }
                    | Expression::Propagate { .. }
            )
        {
            self.emit(&format!("(void)({code});"));
        } else {
            self.emit(&format!("{code};"));
        }
    }

    fn is_unit_read(&self, expression: &Expression) -> bool {
        !matches!(
            expression,
            Expression::Call { .. }
                | Expression::MethodCall { .. }
                | Expression::Assign { .. }
                | Expression::CompoundAssign { .. }
                | Expression::If { .. }
                | Expression::ValueIf { .. }
                | Expression::LetIn { .. }
        ) && self.expression_type(expression.span()) == Some(&ResolvedType::Unit)
    }

    fn enter_loop(&mut self) {
        let id = self.next_loop_id;
        self.next_loop_id += 1;
        self.loop_stack.push(LoopControlContext {
            loop_entry_depth: self.defer_frames.len(),
            break_label: format!("cytlus_break_{id}"),
            continue_label: format!("cytlus_continue_{id}"),
            break_used: false,
            continue_used: false,
        });
    }

    fn finish_loop_body(&mut self) -> LoopControlContext {
        let context = self.loop_stack.pop().expect("loop context present");
        if context.continue_used {
            self.emit(&format!("{}:;", context.continue_label));
        }
        context
    }

    fn emit_break_target(&mut self, context: LoopControlContext) {
        if context.break_used {
            self.emit(&format!("{}:;", context.break_label));
        }
    }

    fn emit_loop_start(&mut self, condition: Option<&Expression>) {
        let Some(condition) = condition else {
            self.emit("while (1) {");
            return;
        };
        if self
            .validated
            .propagation_evaluation_at(self.body_context(), condition.span())
            .is_some()
        {
            self.emit("while (1) {");
            self.indent_level += 1;
            let code = in_context(self.evaluate_expression(condition), CExprContext::Condition);
            self.emit(&format!("if (!({code})) {{ break; }}"));
            self.indent_level -= 1;
            return;
        }
        let code = self.expression_in(condition, CExprContext::Condition);
        if matches!(condition, Expression::Boolean { .. }) {
            self.emit(&format!("while ({code}) {{"));
        } else {
            // C11's loop-termination assumption must not erase Cytlus's nontermination.
            self.emit("while (1) {");
            self.indent_level += 1;
            self.emit(&format!("if (!({code})) {{"));
            self.indent_level += 1;
            self.emit("break;");
            self.indent_level -= 1;
            self.emit("}");
            self.indent_level -= 1;
        }
    }

    fn expression_in(&self, expr: &Expression, context: CExprContext) -> String {
        self.expression_in_with(expr, context, &[], true)
    }

    fn expression_in_with(
        &self,
        expr: &Expression,
        context: CExprContext,
        replacements: &[(Span, CExpr)],
        recognize_current_call_result: bool,
    ) -> String {
        in_context(
            self.render_expression_with(expr, replacements, recognize_current_call_result),
            context,
        )
    }

    fn generate_initializer(&mut self, expr: &Expression) -> String {
        if self
            .validated
            .propagation_evaluation_at(self.body_context(), expr.span())
            .is_some()
        {
            in_context(
                self.evaluate_expression(expr),
                CExprContext::AssignmentValue,
            )
        } else {
            self.generate_initializer_with(expr, &[])
        }
    }

    fn generate_initializer_with(
        &self,
        expr: &Expression,
        replacements: &[(Span, CExpr)],
    ) -> String {
        let replaced = replacements.iter().any(|(site, _)| *site == expr.span());
        if let Some(elements) = expr.listed_elements()
            && self.ordered_aggregate_key(expr).is_none()
            && !replaced
        {
            let elements: Vec<_> = elements
                .iter()
                .map(|e| self.generate_initializer_with(e, replacements))
                .collect();
            format!("{{ {{ {} }} }}", elements.join(", "))
        } else if !replaced && let Some(zero) = self.zero_initializer(expr) {
            zero
        } else {
            self.expression_in_with(expr, CExprContext::AssignmentValue, replacements, true)
        }
    }

    fn render_expression_with(
        &self,
        expr: &Expression,
        replacements: &[(Span, CExpr)],
        recognize_current_call_result: bool,
    ) -> CExpr {
        self.render_expression_for(
            expr,
            replacements,
            recognize_current_call_result,
            Demand::Value,
        )
    }

    fn render_expression_for(
        &self,
        expr: &Expression,
        replacements: &[(Span, CExpr)],
        recognize_current_call_result: bool,
        demand: Demand,
    ) -> CExpr {
        // A replacement is local to this render traversal. Returning here also prevents the
        // replaced call or anchor from being evaluated a second time through its children.
        if let Some((_, replacement)) = replacements
            .iter()
            .rev()
            .find(|(span, _)| *span == expr.span())
        {
            return replacement.clone();
        }

        let value = if let Expression::Match {
            scrutinee, arms, ..
        } = expr
        {
            self.render_match_expression(expr.span(), scrutinee, arms, replacements, demand)
        } else {
            self.render_expression_before_extern_check(
                expr,
                replacements,
                recognize_current_call_result,
            )
        };
        let value = self.finish_call(expr, demand, value);
        self.wrap_extern_argument(expr.span(), value)
    }

    fn expression_type(&self, site: Span) -> Option<&ResolvedType> {
        self.validated
            .body_analysis(self.body_context())?
            .expression_types
            .iter()
            .find_map(|(span, ty)| (*span == site).then_some(ty))
    }

    fn needs_unit_value(&self, expr: &Expression, demand: Demand) -> bool {
        demand == Demand::Value
            && matches!(
                expr,
                Expression::Call { .. } | Expression::MethodCall { .. }
            )
            && self.expression_type(expr.span()) == Some(&ResolvedType::Unit)
    }

    fn finish_call(&self, expr: &Expression, demand: Demand, raw: CExpr) -> CExpr {
        if self.needs_unit_value(expr, demand) {
            CExpr {
                text: format!("{}, {UNIT_VALUE}", raw.text),
                form: CExprForm::Comma,
            }
        } else {
            raw
        }
    }

    fn render_expression_before_extern_check(
        &self,
        expr: &Expression,
        replacements: &[(Span, CExpr)],
        recognize_current_call_result: bool,
    ) -> CExpr {
        if let Some(captures) = self.ordered_value_captures(expr.span()) {
            if self.large_float_tree(expr, replacements) {
                return self.render_sequenced_infix_tree(
                    expr,
                    replacements,
                    InfixSequence::Float {
                        consume_root_ordering: true,
                    },
                );
            }
            return self.render_ordered_values(
                expr,
                captures,
                replacements,
                recognize_current_call_result,
            );
        }

        self.render_expression_without_ordered_values(
            expr,
            replacements,
            recognize_current_call_result,
        )
    }

    fn ordered_value_captures(&self, site: Span) -> Option<&[crate::types::OperandCapture]> {
        self.body()
            .evaluation_plans_at(site)
            .iter()
            .find_map(|plan| match plan {
                EvaluationPlan::OrderedValues { captures } => Some(captures.as_slice()),
                _ => None,
            })
    }

    /// 現在のOrderedValuesだけを消費した後も、別役割のplanと子式の計画を維持する。
    fn render_expression_without_ordered_values(
        &self,
        expr: &Expression,
        replacements: &[(Span, CExpr)],
        recognize_current_call_result: bool,
    ) -> CExpr {
        use CExprContext::AssignmentValue;
        use CExprForm::{Atom, Comma, Postfix, Prefix};

        if let Some(function) = self
            .current_body
            .and_then(|body| self.validated.callback_argument_at(body, expr.span()))
        {
            return CExpr {
                text: self.names.callback_entry(function).function.clone(),
                form: Atom,
            };
        }

        if let Some(key) = self.ordered_aggregate_key(expr) {
            return self.render_ordered_aggregate(expr, key, replacements);
        }
        if let Some(access) = self.render_read_access(expr, replacements) {
            return access;
        }

        if recognize_current_call_result && let Some(plan) = self.body().call_result_at(expr.span())
        {
            return self.render_call_result(expr, plan, replacements);
        }

        let operand = |expr: &Expression, parent, side| {
            self.expression_in_with(
                expr,
                CExprContext::Operand { parent, side },
                replacements,
                true,
            )
        };
        if matches!(
            expr,
            Expression::Identifier(_) | Expression::QualifiedName { .. }
        ) && let Some(constant) = self
            .current_body
            .and_then(|body| self.validated.body_analysis(body))
            .and_then(|body| body.constants.get(&expr.span()))
        {
            use crate::semantic::const_eval::TypedScalar;
            let (ty, text) = match constant.value {
                TypedScalar::Bool(value) => (ResolvedType::Bool, value.to_string()),
                TypedScalar::Integer { ty, value } => {
                    let ty = ResolvedType::Int {
                        width: ty.width,
                        signed: ty.signed,
                    };
                    let text = match crate::semantic::const_eval::integer_emission(&ty, value) {
                        IntegerEmission::Int64Minimum => "INT64_MIN".to_string(),
                        IntegerEmission::Uint64Constant => format!("UINT64_C({value})"),
                        IntegerEmission::LegacyDecimal => u64::try_from(value.unsigned_abs())
                            .ok()
                            .filter(|_| value < 0)
                            .and_then(portable_negative_decimal)
                            .unwrap_or_else(|| value.to_string()),
                    };
                    (ty, text)
                }
            };
            return CExpr {
                text: format!("(({})({text}))", self.c_type(&ty)),
                form: Atom,
            };
        }
        let (text, form) = match expr {
            Expression::SliceAccess { .. } => {
                unreachable!("subslice access is rendered through its reference argument")
            }
            Expression::Propagate { .. } => {
                unreachable!("propagation is lowered before C expression rendering")
            }
            Expression::FunctionLiteral { .. } => return self.render_closure_creation(expr.span()),
            Expression::Constructor { arguments, .. } => {
                self.render_constructor(expr.span(), arguments, replacements)
            }
            Expression::ReferenceArgument { place, .. } => {
                return self.render_reference_argument(expr.span(), place, replacements);
            }
            Expression::QualifiedName { .. }
            | Expression::TraitFunction { .. }
            | Expression::AssociatedFunction { .. } => {
                unreachable!("typing rejects non-value names before this stage")
            }
            Expression::IntegerLiteral { token, magnitude } => (
                emit_integer(*magnitude, self.body().emission_for(token.span)),
                Atom,
            ),
            Expression::FloatLiteral { token, .. } => (
                self.emit_float(self.body().float_emission_at(token.span)),
                Atom,
            ),
            Expression::Identifier(ident) => {
                if let Some(text) = self.capture_use(ident.token.span) {
                    return CExpr { text, form: Atom };
                }
                if let Some(declaration) = self.body().binding_declaration_at(ident.token.span)
                    && let Some(temp) = [
                        crate::types::TempRole::MatchBinding,
                        crate::types::TempRole::ForEachBinding,
                    ]
                    .into_iter()
                    .find_map(|role| {
                        self.try_body_temp(crate::types::TempKey {
                            owner: declaration,
                            role,
                            ordinal: 0,
                        })
                    })
                {
                    return CExpr {
                        text: temp.to_string(),
                        form: Atom,
                    };
                }
                let name = self.names.c_name(&ident.value, NamePosition::BlockScope);
                let text = if self
                    .body()
                    .reference_parameter_use_at(ident.token.span)
                    .is_some()
                    && !self.is_slice_parameter(expr)
                {
                    format!("(*{name})")
                } else {
                    name.to_string()
                };
                (text, Atom)
            }
            Expression::UnitLiteral { .. } => (UNIT_VALUE.to_string(), Atom),
            Expression::Boolean { value, .. } => (value.to_string(), Atom),
            Expression::CharLiteral { value, .. } => {
                let scalar =
                    parse_integer_literal(&u32::from(*value).to_string(), IntegerRadix::Decimal)
                        .expect("a scalar value is a valid decimal literal");
                (
                    emit_integer(scalar.magnitude, IntegerEmission::LegacyDecimal),
                    Atom,
                )
            }
            Expression::StringLiteral { value, .. } => {
                (string_literal(value, self.names.string_names()), Postfix)
            }
            Expression::Infix { .. } => return self.render_infix_tree(expr, replacements),
            Expression::Prefix {
                operator, right, ..
            } => {
                if let Some(value) = self.render_sequenced_prefix(expr, replacements) {
                    return value;
                }
                if let Some(literal) = negated_integer_literal_span(expr)
                    && self.body().emission_for(literal) == IntegerEmission::Int64Minimum
                {
                    return CExpr {
                        text: "INT64_MIN".to_string(),
                        form: Atom,
                    };
                }
                if operator == "-"
                    && let Expression::IntegerLiteral { token, magnitude } = right.as_ref()
                    && self.body().emission_for(token.span) == IntegerEmission::LegacyDecimal
                    && let Some(text) = portable_negative_decimal(magnitude.value())
                {
                    return CExpr {
                        text: format!("({text})"),
                        form: Atom,
                    };
                }
                if let Some(plan) = self.body().arithmetic_plan_at(expr.span()) {
                    let helper = self.names.arithmetic_helper(plan);
                    let rhs = self.expression_in_with(right, AssignmentValue, replacements, true);
                    (format!("{helper}({rhs})"), Postfix)
                } else if let Some(plan) = self.body().bitwise_plan_at(expr.span()) {
                    let helper = &self.names.bitwise_helper_names(plan).function;
                    let rhs = self.expression_in_with(right, AssignmentValue, replacements, true);
                    (format!("{helper}({rhs})"), Postfix)
                } else if operator == "~" {
                    // `~`には素のC演算子へのfallback表現が無いため、計画のない `~` は
                    // ValidatedProgramの事後条件違反として明示的に止める。
                    unreachable!(
                        "a bitwise prefix node reached codegen without a BitwisePlan at {:?}",
                        expr.span()
                    )
                } else {
                    let rhs = operand(right, Prefix, OperandSide::Right);
                    let sep = if operator == "-" && rhs.starts_with('-') {
                        " "
                    } else {
                        ""
                    };
                    (format!("{operator}{sep}{rhs}"), Prefix)
                }
            }
            Expression::MethodCall { .. } => {
                return self.render_method_call(expr, replacements, &[]);
            }
            Expression::Call {
                function,
                arguments,
                ..
            } => {
                if let Some(call) = self.fixed_init_call(expr) {
                    return call;
                }
                if let Some(value) = self.render_unary_call_chain(expr, replacements) {
                    return value;
                }
                if let Some(call) =
                    self.render_closure_call(expr.span(), function, arguments, replacements)
                {
                    return call;
                }
                match function.as_ref() {
                    Expression::Identifier(_)
                    | Expression::QualifiedName { .. }
                    | Expression::TraitFunction { .. }
                    | Expression::AssociatedFunction { .. } => {}
                    _ => unreachable!("the gate rejects an unsupported callee"),
                }
                let func_id = self.body().call_function_at(expr.span());
                let name = if let Some(plan) = self.body().wrapping_plan_at(expr.span()) {
                    self.names.wrapping_helper_names(plan).function.as_str()
                } else if let Some(plan) = self.body().saturating_plan_at(expr.span()) {
                    self.names.saturating_helper_names(plan).function.as_str()
                } else {
                    self.direct_callee_name(
                        func_id.expect("call site must have a resolved function id"),
                    )
                };
                let args: Vec<_> = arguments
                    .iter()
                    .enumerate()
                    .map(|(index, argument)| {
                        let value = self.render_expression_with(argument, replacements, true);
                        if func_id.is_some_and(|id| {
                            self.validated.is_extern(id)
                                && !self.is_callback_state(id, index)
                                && matches!(
                                    self.validated.function_signature(id).params[index],
                                    crate::types::ParameterType {
                                        ty: ResolvedType::OpaqueHandle(_),
                                        passing: ParameterPassing::Reference(_),
                                    }
                                )
                        }) {
                            format!(
                                "*{}",
                                in_context(
                                    value,
                                    CExprContext::Operand {
                                        parent: Prefix,
                                        side: OperandSide::Right,
                                    }
                                )
                            )
                        } else {
                            in_context(value, AssignmentValue)
                        }
                    })
                    .collect();
                (
                    self.convert_nullable_opaque_result(
                        func_id,
                        format!("{name}({})", args.join(", ")),
                    ),
                    Postfix,
                )
            }
            Expression::If { .. } | Expression::ValueIf { .. } | Expression::LetIn { .. } => {
                unreachable!(
                    "branch and binding expressions are lowered before C expression rendering"
                )
            }
            Expression::Match { .. } => unreachable!("match rendering requires the result demand"),
            Expression::TupleLiteral { .. } => {
                unreachable!("tuple literals have an ordered aggregate plan")
            }
            Expression::StructLiteral { fields, .. } => {
                let fields: Vec<_> = fields
                    .iter()
                    .map(|(name, value)| {
                        let name = self.names.c_name(&name.value, NamePosition::Member);
                        format!(
                            ".{name} = {}",
                            self.generate_initializer_with(value, replacements)
                        )
                    })
                    .collect();
                // C99〜C17は空の初期化子を受理しない。空structの内部storageを初期化する。
                let fields = if fields.is_empty() {
                    "0".to_string()
                } else {
                    fields.join(", ")
                };
                let struct_id = self
                    .body()
                    .struct_literal_at(expr.span())
                    .expect("struct literal site must have a resolved struct id");
                let name = self.names.struct_c_name(struct_id);
                (format!("({name}){{ {fields} }}"), Postfix)
            }
            Expression::MemberAccess { object, member, .. } => {
                let member = self.member_name(expr.span(), object, &member.value);
                let object = operand(object, Postfix, OperandSide::Left);
                (format!("{object}.{member}"), Postfix)
            }
            Expression::Cast { operand, .. } => {
                let plan = self.body().cast_plan_at(expr.span());
                if plan.target == ResolvedType::Char && !plan.emits_helper() {
                    // u8 を u32 の値として明示し、暗黙の整数拡張に頼らない
                    let rhs = self.expression_in_with(
                        operand,
                        CExprContext::Operand {
                            parent: Prefix,
                            side: OperandSide::Right,
                        },
                        replacements,
                        true,
                    );
                    (format!("(u32){rhs}"), Prefix)
                } else if !plan.emits_helper() {
                    return self.render_expression_with(operand, replacements, true);
                } else {
                    let name = self.names.cast_helper(plan);
                    let value =
                        self.expression_in_with(operand, AssignmentValue, replacements, true);
                    (format!("{name}({value})"), Postfix)
                }
            }
            Expression::Assign { left, value, .. } => {
                if let Some(plan) = self.body().array_assignment_at(expr.span()) {
                    return self.render_array_assignment(left, value, plan, replacements);
                }
                return self.render_assignment(expr.span(), left, value, replacements);
            }
            Expression::CompoundAssign { left, right, .. } => {
                return self.render_compound_assignment(expr.span(), left, right, replacements);
            }
            Expression::ArrayLiteral { .. } => {
                if let Some(repeat) = self.render_repeat_literal(expr, replacements) {
                    return repeat;
                }
                // 初期化子と代入の右辺は別の経路で組み立てる。ここへ来るのは計画を持つ値位置だけ。
                if self.body().array_literal_value_at(expr.span()).is_none() {
                    unreachable!("array literal requires initializer context");
                }
                let temp = self.temp_at(expr.span());
                let mut parts = Vec::new();
                self.render_array_literal_assignments(expr, temp, replacements, &mut parts);
                parts.push(temp.to_string());
                (parts.join(", "), Comma)
            }
            Expression::IndexAccess { array, index, .. } => {
                if let Some(call) = self.string_index(
                    expr.span(),
                    || self.expression_in_with(array, AssignmentValue, replacements, true),
                    index,
                    replacements,
                ) {
                    return call;
                }
                let index = self.array_index(expr.span(), array, index, replacements, false);
                let array = operand(array, Postfix, OperandSide::Left);
                let items = self.index_member(expr.span());
                (format!("{array}.{items}[{index}]"), Postfix)
            }
        };
        CExpr { text, form }
    }

    fn render_unary_call_chain(
        &self,
        root: &Expression,
        replacements: &[(Span, CExpr)],
    ) -> Option<CExpr> {
        let mut expression = root;
        let mut stages = Vec::new();
        let mut string_calls = Vec::new();
        while let Some((id, ty, argument)) = self.unary_value_call(root, expression, replacements) {
            if stages.is_empty() && matches!(ty, ResolvedType::Str | ResolvedType::StrView) {
                string_calls.push(self.direct_callee_name(id));
                expression = argument;
                continue;
            }
            if !string_calls.is_empty() {
                break;
            }
            let Some(stage) = self.call_stage(self.names.function_c_name(id), ty, stages.last())
            else {
                break;
            };
            stages.push(stage);
            expression = argument;
        }
        if string_calls.is_empty() {
            return self.render_call_sequence(expression, &stages, replacements);
        }
        if string_calls.len() == 1 {
            return None;
        }
        // str and strview share a C representation. Keep the original nested
        // expression without recursing through the renderer for each call.
        let mut text = String::new();
        for name in &string_calls {
            text.push_str(name);
            text.push('(');
        }
        text.push_str(&self.expression_in_with(
            expression,
            CExprContext::AssignmentValue,
            replacements,
            true,
        ));
        text.extend(std::iter::repeat_n(')', string_calls.len()));
        Some(CExpr {
            text,
            form: CExprForm::Postfix,
        })
    }

    fn unary_value_call<'e>(
        &self,
        root: &Expression,
        expression: &'e Expression,
        replacements: &[(Span, CExpr)],
    ) -> Option<(FunctionId, &ResolvedType, &'e Expression)> {
        let Expression::Call { arguments, .. } = expression else {
            return None;
        };
        let [argument] = arguments.as_slice() else {
            return None;
        };
        let site = expression.span();
        if !std::ptr::eq(root, expression)
            && (replacements.iter().any(|(span, _)| *span == site)
                || self.ordered_value_captures(site).is_some())
        {
            return None;
        }
        let id = self.body().call_function_at(site)?;
        let [parameter] = self.validated.function_signature(id).params.as_slice() else {
            return None;
        };
        if parameter.passing != ParameterPassing::Value
            || self.validated.nullable_opaque_return(id).is_some()
        {
            return None;
        }
        Some((id, &parameter.ty, argument))
    }

    fn call_stage<'f>(
        &self,
        function: &'f str,
        ty: &ResolvedType,
        outer: Option<&CallStage<'_>>,
    ) -> Option<CallStage<'f>> {
        let kind = match ty {
            ResolvedType::Unit => {
                return Some(CallStage {
                    function,
                    scalar: None,
                });
            }
            ResolvedType::Bool => ExpressionSpill::Bool,
            ResolvedType::Int { signed: true, .. } => ExpressionSpill::I64,
            ResolvedType::Int { signed: false, .. } => ExpressionSpill::U64,
            ResolvedType::Char => ExpressionSpill::U64,
            ResolvedType::Float(FloatWidth::F32) => ExpressionSpill::F32,
            ResolvedType::Float(FloatWidth::F64) => ExpressionSpill::F64,
            _ => return None,
        };
        if let Some((prior, _)) = outer.and_then(|stage| stage.scalar.as_ref())
            && *prior != kind
        {
            return None;
        }
        Some(CallStage {
            function,
            scalar: Some((kind, self.c_type(ty))),
        })
    }

    fn render_sequenced_prefix(
        &self,
        expression: &Expression,
        replacements: &[(Span, CExpr)],
    ) -> Option<CExpr> {
        let mut operand = expression;
        let mut helpers = Vec::new();
        let end = expression.span().end;
        while let Expression::Prefix { token, right, .. } = operand {
            let site = Span::new(token.span.start, end);
            if !std::ptr::eq(expression, operand)
                && replacements.iter().any(|(span, _)| *span == site)
            {
                break;
            }
            let Some((helper, ty)) = self
                .body()
                .arithmetic_plan_at(site)
                .filter(|plan| plan.op == CheckedOp::Neg && plan.ty.is_signed_integer())
                .map(|plan| (self.names.arithmetic_helper(plan), plan.ty.clone()))
                .or_else(|| {
                    self.body()
                        .bitwise_plan_at(site)
                        .filter(|plan| plan.op == BitwiseOp::Not && plan.signed)
                        .map(|plan| {
                            (
                                self.names.bitwise_helper_names(plan).function.as_str(),
                                ResolvedType::Int {
                                    width: plan.width,
                                    signed: true,
                                },
                            )
                        })
                })
            else {
                break;
            };
            helpers.push(CallStage {
                function: helper,
                scalar: Some((ExpressionSpill::I64, self.c_type(&ty))),
            });
            operand = right;
        }
        self.render_call_sequence(operand, &helpers, replacements)
    }

    fn render_call_sequence(
        &self,
        operand: &Expression,
        stages: &[CallStage<'_>],
        replacements: &[(Span, CExpr)],
    ) -> Option<CExpr> {
        if stages.len() <= 64 {
            return None;
        }
        let mut value =
            self.expression_in_with(operand, CExprContext::AssignmentValue, replacements, true);
        let mut spills: [Option<String>; ExpressionSpill::ALL.len()] = Default::default();
        let mut sequence = Vec::with_capacity(stages.len() + 1);
        for stage in stages.iter().rev() {
            if let Some((kind, ty)) = &stage.scalar {
                let spill =
                    spills[*kind as usize].get_or_insert_with(|| self.next_expression_spill(*kind));
                sequence.push(format!("{spill} = {value}"));
                // 退避先は64bit幅で共有するため、狭い仮引数へ渡すときは明示して処理系の縮小警告を避ける
                value = format!("{}(({ty}){spill})", stage.function);
            } else {
                // 初期式だけが値を持ち、途中の Unit 呼び出しは C では void のまま。
                sequence.push(if sequence.is_empty() {
                    format!("(void)({value})")
                } else {
                    value
                });
                value = format!("{}({UNIT_VALUE})", stage.function);
            }
        }
        sequence.push(value);
        Some(CExpr {
            text: join_c_expression_groups(sequence, ", "),
            form: CExprForm::Comma,
        })
    }

    fn is_unit_equality(&self, expression: &Expression) -> bool {
        matches!(expression, Expression::Infix { left, operator, right, .. }
            if matches!(operator.as_str(), "==" | "!=")
                && self.expression_type(left.span()) == Some(&ResolvedType::Unit)
                && self.expression_type(right.span()) == Some(&ResolvedType::Unit))
    }

    fn render_infix_tree(&self, expression: &Expression, replacements: &[(Span, CExpr)]) -> CExpr {
        enum Frame<'a> {
            Operand(&'a Expression),
            Finish(InfixRenderStep<'a>),
        }
        let mut frames = vec![Frame::Operand(expression)];
        let mut values = Vec::new();
        while let Some(frame) = frames.pop() {
            match frame {
                Frame::Operand(operand) => {
                    if let Expression::Infix {
                        left,
                        operator,
                        right,
                        ..
                    } = operand
                        && (std::ptr::eq(operand, expression)
                            || !self.infix_render_boundary(operand, replacements))
                    {
                        let site = operand.span();
                        let sequenced_helper = self.sequenced_infix_helper(site);
                        let visible = |child: &Expression| {
                            std::ptr::eq(child, operand)
                                || !self.infix_render_boundary(child, replacements)
                        };
                        if self.large_float_tree(operand, replacements) {
                            values.push(self.render_sequenced_infix_tree(
                                operand,
                                replacements,
                                InfixSequence::Float {
                                    consume_root_ordering: false,
                                },
                            ));
                        } else if sequenced_helper.is_some()
                            && Self::large_infix_tree(operand, |child, _| {
                                visible(child)
                                    && self.sequenced_infix_helper(child.span()).is_some()
                            })
                        {
                            values.push(self.render_sequenced_infix_tree(
                                operand,
                                replacements,
                                InfixSequence::Checked,
                            ));
                        } else if matches!(operator.as_str(), "&&" | "||")
                            && Self::large_infix_tree(operand, |child, op| {
                                visible(child) && op == operator
                            })
                        {
                            values.push(self.render_logical_tree(operand, operator, replacements));
                        } else if matches!(operator.as_str(), "&&" | "||")
                            && Self::large_infix_tree(operand, |child, op| {
                                visible(child) && matches!(op, "&&" | "||")
                            })
                        {
                            values.push(self.render_mixed_logical_tree(operand, replacements));
                        } else {
                            frames.push(Frame::Finish(InfixRenderStep {
                                site,
                                operator,
                                owned_operands: [left, right].map(|operand| {
                                    self.validated.owned_string_type().is_some_and(|ty| {
                                        self.expression_type(operand.span())
                                            == Some(&ResolvedType::Struct(ty))
                                    })
                                }),
                                unit_equality: self.is_unit_equality(operand),
                                sequenced_helper,
                            }));
                            frames.push(Frame::Operand(right));
                            frames.push(Frame::Operand(left));
                        }
                    } else {
                        values.push(self.render_expression_with(operand, replacements, true));
                    }
                }
                Frame::Finish(step) => {
                    let right = values.pop().expect("rendered right operand");
                    let left = values.pop().expect("rendered left operand");
                    values.push(self.render_infix(&step, left, right));
                }
            }
        }
        values.pop().expect("rendered infix expression")
    }

    fn infix_render_boundary(
        &self,
        expression: &Expression,
        replacements: &[(Span, CExpr)],
    ) -> bool {
        let site = expression.span();
        replacements.iter().any(|(span, _)| *span == site)
            || self
                .body()
                .evaluation_plans_at(site)
                .iter()
                .any(|plan| matches!(plan, EvaluationPlan::OrderedValues { .. }))
    }

    fn large_infix_tree(
        expression: &Expression,
        matches_operator: impl Fn(&Expression, &str) -> bool,
    ) -> bool {
        let mut pending = vec![expression];
        let mut count = 0;
        while let Some(operand) = pending.pop() {
            if let Expression::Infix {
                left,
                operator,
                right,
                ..
            } = operand
                && matches_operator(operand, operator)
            {
                count += 1;
                if count > 64 {
                    return true;
                }
                pending.push(right);
                pending.push(left);
            }
        }
        false
    }

    fn large_float_tree(&self, expression: &Expression, replacements: &[(Span, CExpr)]) -> bool {
        if !matches!(expression, Expression::Infix { .. })
            || self.body().float_plan_at(expression.span()).is_none()
        {
            return false;
        }
        Self::large_infix_tree(expression, |operand, _| {
            let site = operand.span();
            self.body().float_plan_at(site).is_some()
                && !replacements.iter().any(|(span, _)| *span == site)
        })
    }

    fn render_logical_tree(
        &self,
        expression: &Expression,
        operator: &str,
        replacements: &[(Span, CExpr)],
    ) -> CExpr {
        let form = CExprForm::Binary(CBinaryOp::from_operator(operator));
        let mut pending = vec![expression];
        let mut parts = Vec::new();
        while let Some(operand) = pending.pop() {
            if let Expression::Infix {
                left,
                operator: candidate,
                right,
                ..
            } = operand
                && candidate == operator
                && (std::ptr::eq(operand, expression)
                    || !self.infix_render_boundary(operand, replacements))
            {
                pending.push(right);
                pending.push(left);
            } else {
                parts.push(self.expression_in_with(
                    operand,
                    CExprContext::Operand {
                        parent: form,
                        side: OperandSide::Right,
                    },
                    replacements,
                    true,
                ));
            }
        }
        CExpr {
            text: join_c_expression_groups(parts, &format!(" {operator} ")),
            form,
        }
    }

    fn render_mixed_logical_tree(
        &self,
        expression: &Expression,
        replacements: &[(Span, CExpr)],
    ) -> CExpr {
        enum Frame<'a> {
            Operand(&'a Expression, Option<String>),
            Right {
                expression: &'a Expression,
                enabled: Option<String>,
                evaluate_when: bool,
            },
        }
        // 左辺の値は右辺を評価するかの判定にだけ使うため、結果の格納先を共有できる。
        let result = self.next_expression_spill(ExpressionSpill::Bool);
        let mut parts = Vec::new();
        let mut pending = vec![Frame::Operand(expression, None)];
        while let Some(frame) = pending.pop() {
            match frame {
                Frame::Operand(operand, enabled) => {
                    if let Expression::Infix {
                        left,
                        operator,
                        right,
                        ..
                    } = operand
                        && matches!(operator.as_str(), "&&" | "||")
                        && (std::ptr::eq(operand, expression)
                            || !self.infix_render_boundary(operand, replacements))
                    {
                        pending.push(Frame::Right {
                            expression: right,
                            enabled: enabled.clone(),
                            evaluate_when: operator == "&&",
                        });
                        pending.push(Frame::Operand(left, enabled));
                    } else {
                        let value = self.expression_in_with(
                            operand,
                            CExprContext::AssignmentValue,
                            replacements,
                            true,
                        );
                        let value = match enabled {
                            Some(guard) => format!("{guard} ? {value} : {result}"),
                            None => value,
                        };
                        parts.push(format!("{result} = {value}"));
                    }
                }
                Frame::Right {
                    expression,
                    enabled,
                    evaluate_when,
                } => {
                    let guard = self.next_expression_spill(ExpressionSpill::Bool);
                    let negate = if evaluate_when { "" } else { "!" };
                    let condition = match enabled {
                        Some(parent) => format!("{parent} & {negate}{result}"),
                        None => format!("{negate}{result}"),
                    };
                    parts.push(format!("{guard} = {condition}"));
                    pending.push(Frame::Operand(expression, Some(guard)));
                }
            }
        }
        parts.push(result);
        CExpr {
            text: join_c_expression_groups(parts, ", "),
            form: CExprForm::Comma,
        }
    }

    fn sequenced_infix_helper(&self, site: Span) -> Option<&str> {
        let body = self.body();
        if let Some(plan) = body.bitwise_plan_at(site) {
            Some(&self.names.bitwise_helper_names(plan).function)
        } else if let Some(plan) = body.arithmetic_plan_at(site) {
            Some(self.names.arithmetic_helper(plan))
        } else {
            body.float_plan_at(site)
                .filter(|plan| plan.op == FloatOp::Div)
                .map(|plan| self.names.float_helper(plan))
        }
    }

    fn render_sequenced_infix_tree(
        &self,
        expression: &Expression,
        replacements: &[(Span, CExpr)],
        sequence: InfixSequence,
    ) -> CExpr {
        enum Frame<'a> {
            Operand(&'a Expression),
            SaveLeft(String),
            Finish(SequencedInfixStep<'a>),
        }
        let mut pending = vec![Frame::Operand(expression)];
        let mut assignments = Vec::new();
        let mut value = String::new();
        while let Some(frame) = pending.pop() {
            match frame {
                Frame::Operand(operand) => {
                    if let Expression::Infix { left, right, .. } = operand
                        && let Some(step) = self.sequenced_infix_step(
                            operand,
                            left,
                            std::ptr::eq(operand, expression),
                            replacements,
                            sequence,
                        )
                    {
                        let left_save = Frame::SaveLeft(step.left.clone());
                        pending.push(Frame::Finish(step));
                        pending.push(Frame::Operand(right));
                        pending.push(left_save);
                        pending.push(Frame::Operand(left));
                    } else {
                        value = self.expression_in_with(
                            operand,
                            CExprContext::AssignmentValue,
                            replacements,
                            true,
                        );
                    }
                }
                Frame::SaveLeft(slot) => assignments.push(format!("{slot} = {value}")),
                Frame::Finish(step) => {
                    let SequencedInfixStep {
                        helper,
                        left,
                        result,
                    } = step;
                    assignments.push(format!("{result} = {helper}({left}, {value})"));
                    value = result;
                }
            }
        }
        assignments.push(value);
        CExpr {
            text: join_c_expression_groups(assignments, ", "),
            form: CExprForm::Comma,
        }
    }

    fn sequenced_infix_step(
        &self,
        expression: &Expression,
        left: &Expression,
        root: bool,
        replacements: &[(Span, CExpr)],
        sequence: InfixSequence,
    ) -> Option<SequencedInfixStep<'_>> {
        let site = expression.span();
        match sequence {
            InfixSequence::Checked => {
                if !root && self.infix_render_boundary(expression, replacements) {
                    return None;
                }
                let helper = self.sequenced_infix_helper(site)?;
                let result = self.temp_at(site).to_owned();
                Some(SequencedInfixStep {
                    helper,
                    left: result.clone(),
                    result,
                })
            }
            InfixSequence::Float {
                consume_root_ordering,
            } => {
                if replacements.iter().any(|(span, _)| *span == site) {
                    return None;
                }
                let plan = self.body().float_plan_at(site)?;
                let result = if plan.op == FloatOp::Div {
                    self.temp_at(site).to_owned()
                } else {
                    self.next_float_spill(plan.width)
                };
                let left = if (!root || consume_root_ordering)
                    && let Some(captures) = self.ordered_value_captures(site)
                {
                    let [
                        capture @ crate::types::OperandCapture::Value {
                            call_operand: None, ..
                        },
                    ] = captures
                    else {
                        unreachable!("floating-point infix captures only its left value")
                    };
                    assert_eq!(capture.operand(), left.span());
                    self.record_plan(site, EvaluationPlanKind::OrderedValues);
                    self.temp_for(capture.key()).to_owned()
                } else {
                    result.clone()
                };
                Some(SequencedInfixStep {
                    helper: self.names.float_helper(plan),
                    left,
                    result,
                })
            }
        }
    }

    fn next_float_spill(&self, width: FloatWidth) -> String {
        self.next_expression_spill(match width {
            FloatWidth::F32 => ExpressionSpill::F32,
            FloatWidth::F64 => ExpressionSpill::F64,
        })
    }

    fn next_expression_spill(&self, kind: ExpressionSpill) -> String {
        let index = kind as usize;
        let mut counts = self.expression_spills.get();
        let slot = counts[index];
        counts[index] += 1;
        self.expression_spills.set(counts);
        let name = self.names.expression_spill_name(kind);
        format!("{name}[{slot}]")
    }

    fn render_infix(&self, step: &InfixRenderStep<'_>, left: CExpr, right: CExpr) -> CExpr {
        use CExprContext::AssignmentValue;
        use CExprForm::{Binary, Comma, Postfix, Prefix};

        let InfixRenderStep {
            site,
            operator,
            owned_operands,
            unit_equality,
            sequenced_helper,
        } = *step;
        if unit_equality {
            let result = u8::from(operator == "==");
            return CExpr {
                text: format!("(void)({}), (void)({}), {result}", left.text, right.text),
                form: Comma,
            };
        }
        if let Some(ordering) = self.body().strings().comparison_at(site) {
            let names = self.names.string_names();
            let helper = match ordering {
                StringComparison::Ordering => &names.compare,
                StringComparison::Equality => &names.eq,
            }
            .as_deref()
            .expect("a string comparison implies its helper");
            let [left, right] =
                [(left, owned_operands[0]), (right, owned_operands[1])].map(|(value, owned)| {
                    if owned {
                        self.owned_string_view(
                            sequencing::AccessRender {
                                prefix: Vec::new(),
                                rooted_tail: value,
                            }
                            .address(),
                        )
                    } else {
                        value
                    }
                });
            let lhs = in_context(left, AssignmentValue);
            let rhs = in_context(right, AssignmentValue);
            let call = format!("{helper}({lhs}, {rhs})");
            let (text, form) = match operator {
                "==" => (call, Postfix),
                "!=" => (format!("!{call}"), Prefix),
                "<" | "<=" | ">" | ">=" => (
                    format!("{call} {operator} 0"),
                    Binary(CBinaryOp::from_operator(operator)),
                ),
                other => unreachable!("a string comparison uses `{other}`"),
            };
            return CExpr { text, form };
        }

        let (text, form) = {
            // Cは関数引数の評価順序を規定しないため、左辺を先に評価してから
            // helperを呼ぶ順序を確定するにはcomma式へ退避する必要がある
            // （bitwise/checkedは常に、floatはtrapしうる`/`だけ）。
            if let Some(helper) = sequenced_helper {
                let lhs = in_context(left, AssignmentValue);
                let rhs = in_context(right, AssignmentValue);
                let temp = self.temp_at(site);
                (format!("{temp} = {lhs}, {helper}({temp}, {rhs})"), Comma)
            } else if let Some(plan) = self.body().float_plan_at(site) {
                let helper = self.names.float_helper(plan);
                let lhs = in_context(left, AssignmentValue);
                let rhs = in_context(right, AssignmentValue);
                (format!("{helper}({lhs}, {rhs})"), Postfix)
            } else {
                // `&`/`|`/`^` はここへ来る前にBitwisePlanで処理済みのはずなので、
                // 未対応演算子の網羅性は`CBinaryOp::from_operator`のpanicに委ねる。
                let form = Binary(CBinaryOp::from_operator(operator));
                let lhs = in_context(
                    left,
                    CExprContext::Operand {
                        parent: form,
                        side: OperandSide::Left,
                    },
                );
                let rhs = in_context(
                    right,
                    CExprContext::Operand {
                        parent: form,
                        side: OperandSide::Right,
                    },
                );
                (format!("{lhs} {operator} {rhs}"), form)
            }
        };
        CExpr { text, form }
    }

    fn is_slice_parameter(&self, expression: &Expression) -> bool {
        self.body()
            .reference_parameter_use_at(expression.span())
            .is_some_and(|reference| {
                matches!(
                    self.body().resolved_type_at(reference.declaration),
                    ResolvedType::Slice { .. }
                )
            })
    }

    fn member_name<'s>(
        &'s self,
        access: Span,
        object: &Expression,
        member: &'s str,
    ) -> std::borrow::Cow<'s, str> {
        use std::borrow::Cow::Borrowed;
        if let Some(member) = self.owned_string_member(access) {
            member
        } else if self.is_slice_parameter(object) {
            Borrowed(self.names.slice_members().1)
        } else if let Some(member) = self.buffer_quantity_member(access) {
            Borrowed(member)
        } else if self.body().strings().is_length(access) {
            Borrowed(&self.names.string_names().len)
        } else if member.bytes().all(|byte| byte.is_ascii_digit()) {
            Borrowed(
                self.names
                    .tuple_member(member.parse().expect("typed tuple index must fit usize")),
            )
        } else {
            Borrowed(self.names.c_name(member, NamePosition::Member))
        }
    }

    fn buffer_quantity_member(&self, access: Span) -> Option<&str> {
        match self.validated.buffer_access(self.current_body?, access)? {
            BufferAccess::Length => Some(&self.buffer_members().len),
            BufferAccess::Capacity => Some(self.array_capacity_member()),
            BufferAccess::Element | BufferAccess::Range => None,
        }
    }

    /// `str` の添字なら範囲検査helperの呼び出しを返します。配列の添字には `None` を返します。
    ///
    /// 基底の描画を遅延させるのは、通常の描画とchainの射影で基底の作り方が違うためです。
    fn string_index(
        &self,
        access: Span,
        object: impl FnOnce() -> String,
        index: &Expression,
        replacements: &[(Span, CExpr)],
    ) -> Option<CExpr> {
        let plan = self.body().strings().index_at(access)?;
        let names = self.names.string_names();
        let helper = if plan.signed {
            &names.at_signed
        } else {
            &names.at_unsigned
        };
        let helper = helper
            .as_deref()
            .expect("a string index implies its range-check helper");
        let mut object = object();
        if self.validated.string_access(self.body_context(), access)
            == Some(crate::types::StringAccess::Element)
        {
            let view = &names
                .owned_view
                .as_ref()
                .expect("owned index has a view helper")
                .helper;
            object = format!("{view}(&({object}))");
        }
        let index =
            self.expression_in_with(index, CExprContext::AssignmentValue, replacements, true);
        Some(CExpr {
            text: format!("{helper}({object}, {index})"),
            form: CExprForm::Postfix,
        })
    }

    fn render_array_assignment(
        &self,
        place: &Expression,
        value: &Expression,
        plan: &ArrayAssignPlan,
        replacements: &[(Span, CExpr)],
    ) -> CExpr {
        let mut access = self.render_place_access(
            place,
            plan.anchors
                .iter()
                .map(|anchor| (anchor.access, crate::cnames::legacy_temp_key(anchor.access))),
            replacements,
        );

        let rhs = if let Some(literal_span) = plan.literal {
            let literal = expression_at(value, literal_span).unwrap_or_else(|| {
                panic!(
                    "array-assignment plan refers to a literal outside its value: {literal_span:?}"
                )
            });
            let temp = self.temp_at(literal_span);
            // Legacy slotを使う計画は、この既存の構築がsource順に1回だけ満たす。
            self.record_plan_if_present(literal_span, EvaluationPlanKind::OrderedAggregate);
            self.render_array_literal_assignments(literal, temp, replacements, &mut access.prefix);
            temp.to_string()
        } else {
            // Anchors describe only the destination. The source must be rendered in the caller's
            // context so an anchor replacement can never leak into the right-hand side.
            self.expression_in_with(value, CExprContext::AssignmentValue, replacements, true)
        };

        access.assign(rhs)
    }

    fn render_array_literal_assignments(
        &self,
        literal: &Expression,
        target: &str,
        replacements: &[(Span, CExpr)],
        parts: &mut Vec<String>,
    ) {
        let elements = literal
            .listed_elements()
            .expect("an array-assignment literal plan must refer to listed elements");
        let items = self.names.array_items();

        for (index, element) in elements.iter().enumerate() {
            let element_target = format!("{target}.{items}[{index}]");
            self.render_aggregate_member(element, &element_target, replacements, parts);
        }
    }

    fn render_call_result(
        &self,
        chain: &Expression,
        plan: &CallResultPlan,
        replacements: &[(Span, CExpr)],
    ) -> CExpr {
        let call = expression_at(chain, plan.call).unwrap_or_else(|| {
            panic!(
                "call-result plan at {:?} refers to a call outside its chain {:?}",
                plan.call,
                chain.span()
            )
        });
        let temp = self.temp_at(chain.span());
        // Render the call before installing its own replacement. Its arguments still use the
        // ordinary traversal, so independent call-result plans inside them remain active.
        let call = self.expression_in_with(call, CExprContext::AssignmentValue, replacements, true);

        let mut chain_replacements = replacements.to_vec();
        chain_replacements.push((
            plan.call,
            CExpr {
                text: temp.to_string(),
                form: CExprForm::Atom,
            },
        ));
        // Only the current chain skips plan recognition. Children use the normal path, which is
        // what preserves plans in indexes and other independent subexpressions.
        let chain = self.render_expression_before_extern_check(chain, &chain_replacements, false);

        CExpr {
            text: format!("{temp} = {call}, {}", chain.text),
            form: CExprForm::Comma,
        }
    }
}

/// Finds the call named by a validated plan without rewriting the AST.
fn expression_at(expression: &Expression, target: Span) -> Option<&Expression> {
    if expression.span() == target {
        return Some(expression);
    }

    match expression {
        Expression::FunctionLiteral { .. } => None,
        Expression::Constructor { arguments, .. } => arguments
            .iter()
            .find_map(|argument| expression_at(argument, target)),
        Expression::ReferenceArgument { place, .. } => expression_at(place, target),
        Expression::Prefix { right, .. } => {
            for operand in right.prefix_chain() {
                if !matches!(operand, Expression::Prefix { .. }) {
                    return expression_at(operand, target);
                }
                if operand.span() == target {
                    return Some(operand);
                }
            }
            None
        }
        Expression::Infix { left, right, .. }
        | Expression::Assign {
            left, value: right, ..
        }
        | Expression::CompoundAssign { left, right, .. } => {
            expression_at(left, target).or_else(|| expression_at(right, target))
        }
        Expression::ValueIf {
            condition,
            consequence,
            alternative,
            ..
        } => expression_at(condition, target)
            .or_else(|| expression_at(consequence, target))
            .or_else(|| expression_at(alternative, target)),
        Expression::LetIn { value, body, .. } => {
            expression_at(value, target).or_else(|| expression_at(body, target))
        }
        Expression::If { condition, .. } => expression_at(condition, target),
        Expression::Match {
            scrutinee, arms, ..
        } => expression_at(scrutinee, target).or_else(|| {
            arms.iter().find_map(|arm| {
                arm.guard
                    .as_deref()
                    .and_then(|guard| expression_at(guard, target))
                    .or_else(|| expression_at(&arm.body, target))
            })
        }),
        Expression::Call {
            function,
            arguments,
            ..
        }
        | Expression::MethodCall {
            receiver: function,
            arguments,
            ..
        } => expression_at(function, target).or_else(|| {
            arguments
                .iter()
                .find_map(|argument| expression_at(argument, target))
        }),
        Expression::StructLiteral { fields, .. } => fields
            .iter()
            .find_map(|(_, value)| expression_at(value, target)),
        Expression::MemberAccess { object, .. } => expression_at(object, target),
        Expression::ArrayLiteral { elements, .. } | Expression::TupleLiteral { elements, .. } => {
            elements
                .iter()
                .find_map(|element| expression_at(element, target))
        }
        Expression::Cast { operand, .. } | Expression::Propagate { operand, .. } => {
            expression_at(operand, target)
        }
        Expression::IndexAccess { array, index, .. } => {
            expression_at(array, target).or_else(|| expression_at(index, target))
        }
        Expression::SliceAccess {
            array, start, end, ..
        } => expression_at(array, target)
            .or_else(|| expression_at(start, target))
            .or_else(|| expression_at(end, target)),
        Expression::QualifiedName { .. }
        | Expression::TraitFunction { .. }
        | Expression::AssociatedFunction { .. }
        | Expression::Identifier(_)
        | Expression::IntegerLiteral { .. }
        | Expression::FloatLiteral { .. }
        | Expression::UnitLiteral { .. }
        | Expression::Boolean { .. }
        | Expression::StringLiteral { .. }
        | Expression::CharLiteral { .. } => None,
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod reachability_tests;

#[cfg(test)]
mod associated_function_tests;

#[cfg(test)]
mod slice_type_tests;

#[cfg(test)]
mod opaque_declarator_tests {
    use super::*;

    #[test]
    fn opaque_readonly_temporary_qualifies_the_slot() {
        let program = crate::parser::Parser::new(crate::lexer::Lexer::new(
            "extern \"C\" type Handle; fn main() {}".to_string(),
        ))
        .parse_program();
        let validated = crate::validated::validate_program(&program).unwrap();
        let names = CNames::build(&validated);
        let ty = ResolvedType::OpaqueHandle(crate::types::OpaqueTypeId(0));
        assert_eq!(
            c_temp_declarator(
                &CTempType::ReadOnlyPlacePointer(ty.clone()),
                "slot",
                &validated,
                &names
            ),
            "struct Handle * const *slot"
        );
        assert_eq!(
            c_temp_declarator(&CTempType::PlacePointer(ty), "slot", &validated, &names),
            "struct Handle * *slot"
        );
    }
}

#[cfg(test)]
mod string_comparison_tests;

#[cfg(test)]
mod string_iteration_tests;
