//! 型の2つの表現を定義します。
//!
//! ソースに書かれた型注釈を表す `TypeSyntax` と、意味解析が解決した結果を表す
//! `ResolvedType` を分けています。前者は診断のために位置を持ち、後者は意味だけを持ちます。
//!
//! この層は `ast` を参照しません。`ast` が型注釈のために `TypeSyntax` を保持するため、
//! ここから `ast` を参照すると循環します。構造体スキーマが `ast::Identifier` ではなく
//! `ResolvedStructField` を持つのはこの理由によります。

use crate::diagnostic::Span;
use crate::numeric::IntegerMagnitude;

/// ソースに書かれた型注釈です。
///
/// 4つの型注釈位置（変数宣言・パラメータ・構造体フィールド・戻り値）が同じ表現を共有します。
/// 意味の解釈は行わず、書かれた構造と位置だけを保ちます。
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum TypeSyntax {
    Function {
        parameters: Vec<TypeSyntax>,
        return_type: Box<TypeSyntax>,
        span: Span,
    },
    Slice {
        element: Box<TypeSyntax>,
        span: Span,
    },
    Tuple {
        elements: Vec<TypeSyntax>,
        span: Span,
    },
    Reference {
        amp_span: Span,
        mut_span: Option<Span>,
        referent: Box<TypeSyntax>,
        span: Span,
    },
    /// 名前で書かれた型。プリミティブ名と構造体名を字句として区別しません。
    /// `module` は `module.Name` の `module`（修飾が無ければ `None`）で、`span` は修飾を含む全体です。
    Named {
        name: String,
        module: Option<String>,
        arguments: Vec<TypeSyntax>,
        span: Span,
    },
    /// 固定長配列型。要素型は入れ子になり得ます。
    Array {
        element: Box<TypeSyntax>,
        length: ArrayLengthSyntax,
        span: Span,
    },
}

impl TypeSyntax {
    /// 型字面全体を覆う位置を返します。
    pub fn span(&self) -> Span {
        match self {
            Self::Function { span, .. }
            | Self::Named { span, .. }
            | Self::Array { span, .. }
            | Self::Slice { span, .. }
            | Self::Reference { span, .. }
            | Self::Tuple { span, .. } => *span,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub enum ReferenceAccess {
    Shared,
    Mutable,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub enum ParameterPassing {
    Value,
    Reference(ReferenceAccess),
}

#[derive(Debug, PartialEq, Eq, Clone, Hash)]
pub struct ParameterType {
    pub ty: ResolvedType,
    pub passing: ParameterPassing,
}

impl ParameterType {
    pub(crate) fn assert_slice_passing(&self) {
        if let ResolvedType::Slice { access, .. } = &self.ty {
            assert_eq!(self.passing, ParameterPassing::Reference(*access));
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ReferencePlacePath {
    pub root_declaration: Span,
    pub projections: Vec<PlaceProjection>,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum PlaceProjection {
    Field(String),
    Index(Option<i128>),
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct ReferenceParameterUse {
    pub declaration: Span,
    pub access: ReferenceAccess,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct CallOperandKey {
    pub call: Span,
    pub index: usize,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ReferenceArgument {
    pub ty: ResolvedType,
    pub access: ReferenceAccess,
    pub path: ReferencePlacePath,
    pub anchors: Vec<PlaceAnchor>,
    pub kind: ReferenceArgumentKind,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum ReferenceArgumentKind {
    Address,
    ArraySlice { length: u64 },
    ForwardedSlice,
    SharedSliceReborrow,
    BufferSlice,
    StrBytes,
    OwnedStringView,
    OwnedStringBytes,
    Subslice { source: SubsliceSource },
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum SubsliceSource {
    Array { length: u64 },
    Slice { access: ReferenceAccess },
    StrBytes,
    OwnedStringBytes,
    Buffer,
}

/// 固定長配列型に書かれた要素数です。
///
/// `0` を表現できる必要があります。要素数0の拒否は意味解析の責務であり、
/// ここで表現できないと後段の診断へ届きません。単一リテラルの上限（`i64::MAX`）は構文解析が弾きます。
///
/// 書かれた基数は保持しません。式の整数リテラルが既に10進へ正規化されるため、
/// 配列長も同じ表記へ揃えます。値は変わりません。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum ArrayLengthSyntax {
    Literal {
        magnitude: IntegerMagnitude,
        span: Span,
    },
    Expression {
        span: Span,
    },
}

impl ArrayLengthSyntax {
    pub fn span(self) -> Span {
        match self {
            Self::Literal { span, .. } | Self::Expression { span } => span,
        }
    }

    pub fn literal_magnitude(self) -> Option<IntegerMagnitude> {
        match self {
            Self::Literal { magnitude, .. } => Some(magnitude),
            Self::Expression { .. } => None,
        }
    }
}

/// 整数型のビット幅です。
///
/// 宣言順が幅の昇順（8→64）と一致するため、導出した `Ord` をそのまま
/// ヘルパの列挙順に使えます。
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone, Copy, Hash)]
pub enum IntWidth {
    W8,
    W16,
    W32,
    W64,
}

impl IntWidth {
    pub(crate) const fn bits(self) -> u32 {
        match self {
            Self::W8 => 8,
            Self::W16 => 16,
            Self::W32 => 32,
            Self::W64 => 64,
        }
    }
}

/// Cの整数型の12の種類です。
///
/// 幅と `Char` の符号の有無は生成CをコンパイルするC処理系が決めるため、
/// 固定幅整数 `IntWidth` とは別の型として持ちます。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CIntKind {
    Char,
    SChar,
    UChar,
    Short,
    UShort,
    Int,
    UInt,
    Long,
    ULong,
    LongLong,
    ULongLong,
    SizeT,
}

/// Cの整数型の符号の区分です。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CIntSign {
    Signed,
    Unsigned,
    ImplementationDefined,
}

impl CIntKind {
    pub const ALL: [CIntKind; 12] = [
        Self::Char,
        Self::SChar,
        Self::UChar,
        Self::Short,
        Self::UShort,
        Self::Int,
        Self::UInt,
        Self::Long,
        Self::ULong,
        Self::LongLong,
        Self::ULongLong,
        Self::SizeT,
    ];

    pub const fn cytlus_name(self) -> &'static str {
        match self {
            Self::Char => "c_char",
            Self::SChar => "c_schar",
            Self::UChar => "c_uchar",
            Self::Short => "c_short",
            Self::UShort => "c_ushort",
            Self::Int => "c_int",
            Self::UInt => "c_uint",
            Self::Long => "c_long",
            Self::ULong => "c_ulong",
            Self::LongLong => "c_longlong",
            Self::ULongLong => "c_ulonglong",
            Self::SizeT => "size_t",
        }
    }

    pub const fn c_spelling(self) -> &'static str {
        match self {
            Self::Char => "char",
            Self::SChar => "signed char",
            Self::UChar => "unsigned char",
            Self::Short => "short",
            Self::UShort => "unsigned short",
            Self::Int => "int",
            Self::UInt => "unsigned int",
            Self::Long => "long",
            Self::ULong => "unsigned long",
            Self::LongLong => "long long",
            Self::ULongLong => "unsigned long long",
            Self::SizeT => "size_t",
        }
    }

    pub const fn sign(self) -> CIntSign {
        match self {
            Self::Char => CIntSign::ImplementationDefined,
            Self::SChar | Self::Short | Self::Int | Self::Long | Self::LongLong => CIntSign::Signed,
            Self::UChar
            | Self::UShort
            | Self::UInt
            | Self::ULong
            | Self::ULongLong
            | Self::SizeT => CIntSign::Unsigned,
        }
    }

    pub const fn limits(self) -> (&'static str, &'static str) {
        match self {
            Self::Char => ("CHAR_MIN", "CHAR_MAX"),
            Self::SChar => ("SCHAR_MIN", "SCHAR_MAX"),
            Self::UChar => ("0", "UCHAR_MAX"),
            Self::Short => ("SHRT_MIN", "SHRT_MAX"),
            Self::UShort => ("0", "USHRT_MAX"),
            Self::Int => ("INT_MIN", "INT_MAX"),
            Self::UInt => ("0", "UINT_MAX"),
            Self::Long => ("LONG_MIN", "LONG_MAX"),
            Self::ULong => ("0", "ULONG_MAX"),
            Self::LongLong => ("LLONG_MIN", "LLONG_MAX"),
            Self::ULongLong => ("0", "ULLONG_MAX"),
            Self::SizeT => ("0", "SIZE_MAX"),
        }
    }

    pub const fn minimum_size_bytes(self) -> u64 {
        match self {
            Self::Char | Self::SChar | Self::UChar => 1,
            Self::Short | Self::UShort | Self::Int | Self::UInt | Self::SizeT => 2,
            Self::Long | Self::ULong => 4,
            Self::LongLong | Self::ULongLong => 8,
        }
    }
}

/// 浮動小数型のビット幅です。
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub enum FloatWidth {
    F32,
    F64,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
pub enum FloatEmission {
    F32(u32),
    F64(u64),
}
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum FloatOp {
    Add,
    Sub,
    Mul,
    Div,
}
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct FloatPlan {
    pub op: FloatOp,
    pub width: FloatWidth,
}

/// 整数リテラルをCへ出すときの表記です。
///
/// `u64` の広い値と `i64` の最小値を移植可能な定数マクロで表します。素の10進のままだと、
/// C の整数定数は型接尾辞が無い場合に `int` から順に当てはまる型が選ばれるため、
/// `LLONG_MAX` を超える正の大きさの型が処理系依存になります。
///
/// 意味解析と生成の双方から見える必要があるため、依存方向上の共有点であるこの層に置きます。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum IntegerEmission {
    LegacyDecimal,
    Int64Minimum,
    Uint64Constant,
}

/// 受理した明示変換 1 件の変換元と変換先です。
///
/// `Expression::Cast` は変換先しか持ちません。`f() as u8` の `f()` の型を知っているのは
/// 型検査だけなので、記録しないと生成が式の型付けをもう一度実装することになります。
///
/// 意味解析と生成の双方から見える必要があるため、依存方向上の共有点であるこの層に置きます。
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct CastPlan {
    /// 変換元。固定幅整数型またはCの整数型に限ります。`char` は `char as u32` の変換元だけです。
    pub source: ResolvedType,
    /// 変換先。固定幅整数型またはCの整数型に限ります。`char` は `u8 as char` と `u32 as char` の変換先だけです。
    pub target: ResolvedType,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ExternArgumentCheck {
    Length {
        slice: ResolvedType,
        length: ResolvedType,
    },
    CString,
}

impl CastPlan {
    pub(crate) fn slice_length(target: &ResolvedType) -> Self {
        Self {
            source: ResolvedType::Int {
                width: IntWidth::W64,
                signed: true,
            },
            target: target.clone(),
        }
    }

    /// C から渡された長さを、スライスの長さに直す変換です。
    pub(crate) fn received_length(source: &ResolvedType) -> Self {
        let Self { source: target, .. } = Self::slice_length(source);
        Self {
            source: source.clone(),
            target,
        }
    }

    /// trapの入口と補助関数の両方がこの1つの判定を使います。
    /// 固定幅整数どうしはsourceの値域がtargetに含まれないとき、Cの整数型を含む組は同じ種類どうしを除いて実行時検査が必要です。
    pub(crate) fn needs_check(&self) -> bool {
        match (&self.source, &self.target) {
            (
                ResolvedType::Int {
                    width: source,
                    signed: source_signed,
                },
                ResolvedType::Int {
                    width: target,
                    signed: target_signed,
                },
            ) => match (*source_signed, *target_signed) {
                (true, false) => true,
                (false, true) => target <= source,
                (true, true) | (false, false) => target < source,
            },
            (ResolvedType::CInt(source), ResolvedType::CInt(target)) => source != target,
            (ResolvedType::CInt(_), ResolvedType::Int { .. })
            | (ResolvedType::Int { .. }, ResolvedType::CInt(_)) => true,
            (
                ResolvedType::Int {
                    width: IntWidth::W32,
                    signed: false,
                },
                ResolvedType::Char,
            ) => true,
            (
                ResolvedType::Int {
                    width: IntWidth::W8,
                    signed: false,
                },
                ResolvedType::Char,
            )
            | (
                ResolvedType::Char,
                ResolvedType::Int {
                    width: IntWidth::W32,
                    signed: false,
                },
            ) => false,
            _ => panic!("a cast plan requires integer or C integer source and target types"),
        }
    }

    /// 変換の補助関数を生成するかを返します。
    /// 固定幅整数どうしは拡大方向を含めて既存のとおり生成し、Cの整数型を含む組は検査が要るときだけ生成します。
    pub(crate) fn emits_helper(&self) -> bool {
        match (&self.source, &self.target) {
            (ResolvedType::Int { .. }, ResolvedType::Int { .. }) => true,
            _ => self.needs_check(),
        }
    }
}

/// 実行時検査が要る整数演算の種別です。
///
/// 比較・論理演算は含みません。それらに検査を要する未定義動作が無いためです。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum CheckedOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Shl,
    Shr,
    Neg,
}

/// 検査付き算術 1 件の演算種別とオペランドの整数型です。
///
/// 意味解析と生成の双方から見える必要があるため、依存方向上の共有点であるこの層に置きます。
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ArithmeticPlan {
    pub op: CheckedOp,
    pub ty: ResolvedType,
}

/// ビット単位論理演算の種別です。
///
/// 整数専用の演算分類として `CheckedOp` とは別に持ちます。`&`、`|`、`^` は値による停止が
/// 無いため `CheckedOp` の実行時検査の対象になりません。
///
/// 宣言順がヘルパの列挙順（And／Or／Xor／Not）と一致するため、導出した `Ord` を
/// そのまま使えます。
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
pub enum BitwiseOp {
    And,
    Or,
    Xor,
    Not,
}

/// ビット単位論理演算1件の演算種別と、オペランドの幅・符号です。
///
/// 整数専用の幅・符号だけを持つため、非整数型や未確定の型をそもそも格納できません。
/// 意味解析と生成の双方から見える必要があるため、依存方向上の共有点であるこの層に置きます。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct BitwisePlan {
    pub op: BitwiseOp,
    pub width: IntWidth,
    pub signed: bool,
}

/// 折り返し演算（`wrapping_*`）の種別です。
///
/// 桁あふれで停止する `CheckedOp` の意味を広げないため、整数専用の別の分類として持ちます。
///
/// 宣言順がヘルパの列挙順（Add／Sub／Mul／Neg／Div／Rem）と一致するため、導出した `Ord` を
/// そのまま使えます。
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
pub enum WrappingOp {
    Add,
    Sub,
    Mul,
    Neg,
    Div,
    Rem,
}

/// 折り返し演算1件の演算種別と、オペランドの幅・符号です。
///
/// 整数専用の幅・符号だけを持つため、非整数型や未確定の型をそもそも格納できません。
/// 符号なしの `Neg` は型付けが拒否するので、この組の計画は作られません。
/// 意味解析と生成の双方から見える必要があるため、依存方向上の共有点であるこの層に置きます。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct WrappingPlan {
    pub op: WrappingOp,
    pub width: IntWidth,
    pub signed: bool,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
pub(crate) enum SaturatingOp {
    Add,
    Sub,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) struct SaturatingPlan {
    pub op: SaturatingOp,
    pub width: IntWidth,
    pub signed: bool,
}

/// 受理した配列型代入をCへ写すために、意味解析が確定した型と評価位置を保持します。
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ArrayAssignPlan {
    /// 代入先と右辺に共通する配列型です。
    pub ty: ResolvedType,
    /// 左辺の場所をroot側から確定するために一時保存するアクセス列です。
    pub anchors: Vec<PlaceAnchor>,
    /// 右辺が配列リテラルなら、その式全体の位置です。
    pub literal: Option<Span>,
}

/// 配列型代入の左辺で、右辺より先に評価結果を固定する添字アクセスです。
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct PlaceAnchor {
    /// 添字アクセス式全体の位置です。
    pub access: Span,
    /// 添字アクセスの結果として得られる解決済み型です。
    pub ty: ResolvedType,
}

/// 関数呼出しの結果を起点とするfield・添字アクセスをCへ写すための計画です。
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct CallResultPlan {
    /// 起点となる関数呼出し式全体の位置です。
    pub call: Span,
    /// 起点の関数呼出しが返す解決済み型です。
    pub ty: ResolvedType,
}

/// 実引数または`return`の値に書かれた配列リテラルを、Cの式として組み立てるための計画です。
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ArrayLiteralValuePlan {
    /// リテラルの型です。常に`ResolvedType::Array`で、組み立て用slotの宣言型になります。
    pub ty: ResolvedType,
}

/// 繰り返しリテラル `[値; 長さ]` を C でどう作るか。
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum RepeatFill {
    /// 最初の要素だけを書いた初期化子。C が残りの要素をゼロにします。
    Zero,
    /// この名前の `let` で宣言した変数を、宣言の後で埋めます。
    Declared(String),
    /// 値の位置の配列リテラルと同じ一時領域を埋めて、その値を使います。
    Temporary,
}

/// 型付けできた繰り返しリテラルの計画です。
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct RepeatPlan {
    /// リテラルの型です。常に`ResolvedType::Array`になります。
    pub ty: ResolvedType,
    pub fill: RepeatFill,
}

impl RepeatPlan {
    fn parts(&self) -> (&ResolvedType, u64) {
        match &self.ty {
            ResolvedType::Array { element, length } => (element, *length),
            _ => unreachable!("a repeat literal has an array type"),
        }
    }

    pub fn element(&self) -> &ResolvedType {
        self.parts().0
    }

    pub fn length(&self) -> u64 {
        self.parts().1
    }
}

/// 一時領域を所有する式・用途・用途内の出現順を合わせた識別子です。
///
/// 同じspanのcall-resultと射影値captureは別用途になります。既存のspanだけの
/// 一時名は `Legacy` / ordinal 0 に対応し、既存の割当て経路を変更しません。
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct TempKey {
    pub owner: Span,
    pub role: TempRole,
    pub ordinal: usize,
}

/// 宣言順がそのままslot割当ての順序になり、生成Cの一時名に現れます。
#[derive(Debug, PartialEq, Eq, Clone, Copy, PartialOrd, Ord, Hash)]
pub enum TempRole {
    Legacy,
    OperandValue,
    AggregateValue,
    AccessIndex,
    PlaceAnchor,
    ReferenceAnchor,
    ReferenceAddress,
    MatchSubject,
    MatchBinding,
    ForEachCurrent,
    ForEachEnd,
    ForEachStride,
    ForEachArray,
    ForEachIndex,
    ForEachBinding,
    TupleBinding,
    SliceDescriptor,
    PatternLetSubject,
    PropagationInput,
    PropagationValue,
    PropagationAddress,
    PropagationOldValue,
    PropagationResult,
    BindingInitializer,
    SubsliceBase,
    SubsliceStart,
    SubsliceEnd,
    SubsliceUnsigned,
    ReceiverAnchor,
    CompoundAddress,
    CompoundOldValue,
    IteratorPlace,
    IteratorOwned,
    IteratorResult,
    IteratorProjectionBase,
    IteratorProjection,
    IteratorIndex,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ForEachPlan {
    pub binding: ValueCapture,
    pub source: ForEachSourcePlan,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum ForEachSourcePlan {
    Text {
        snapshot: TempKey,
        index: TempKey,
    },
    Range {
        ty: ResolvedType,
        current: TempKey,
        end: TempKey,
        stride: TempKey,
        check_zero: bool,
    },
    Array {
        ty: ResolvedType,
        snapshot: TempKey,
        index: TempKey,
    },
    /// スライスの仮引数。再代入できないので控えを取らず、仮引数から直接読む。
    Slice {
        element: ResolvedType,
        index: TempKey,
    },
    /// 所有する連続領域。要素列ではなく、位置と長さを持つ所有値だけを写す。
    Buffer {
        ty: ResolvedType,
        snapshot: TempKey,
        index: TempKey,
    },
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct IteratorForEachPlan {
    pub body: BodyId,
    pub site: Span,
    pub expression: Span,
    pub receiver: IteratorReceiverPlan,
    pub address: EvaluationTempRequest,
    pub next: FunctionId,
    pub result: EvaluationTempRequest,
    pub some: VariantId,
    pub none: VariantId,
    pub payload: ResolvedType,
    pub pattern: ResolvedMatchArm,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum IteratorReceiverPlan {
    Place(IteratorPlacePlan),
    Owned(EvaluationTempRequest),
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct IteratorPlacePlan {
    pub path: ReferencePlacePath,
    pub root: Span,
    pub root_reference: Option<ReferenceParameterUse>,
    pub root_storage: Option<EvaluationTempRequest>,
    pub projections: Vec<IteratorProjection>,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct IteratorProjection {
    pub site: Span,
    pub kind: IteratorProjectionKind,
    pub address: EvaluationTempRequest,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum IteratorProjectionKind {
    Field(String),
    Index {
        expression: Span,
        value: EvaluationTempRequest,
        bounds: BoundsSite,
    },
}

/// 完成した評価計画に含まれる、値の型と退避先です。
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ValueCapture {
    pub operand: Span,
    pub ty: ResolvedType,
    pub key: TempKey,
    pub bounds_checked: bool,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum OperandCapture {
    Value {
        value: ValueCapture,
        call_operand: Option<CallOperandKey>,
    },
    SliceDescriptor {
        argument: Span,
        ty: ResolvedType,
        kind: ReferenceArgumentKind,
        key: TempKey,
        call_operand: Option<CallOperandKey>,
    },
    ReferenceAddress {
        argument: Span,
        ty: ResolvedType,
        access: ReferenceAccess,
        key: TempKey,
        call_operand: Option<CallOperandKey>,
    },
}

impl OperandCapture {
    pub fn call_operand(&self) -> Option<CallOperandKey> {
        match self {
            Self::Value { call_operand, .. }
            | Self::ReferenceAddress { call_operand, .. }
            | Self::SliceDescriptor { call_operand, .. } => *call_operand,
        }
    }

    pub fn operand(&self) -> Span {
        match self {
            Self::Value { value, .. } => value.operand,
            Self::ReferenceAddress { argument, .. } | Self::SliceDescriptor { argument, .. } => {
                *argument
            }
        }
    }

    pub fn key(&self) -> TempKey {
        match self {
            Self::Value { value, .. } => value.key,
            Self::ReferenceAddress { key, .. } | Self::SliceDescriptor { key, .. } => *key,
        }
    }

    pub fn ty(&self) -> &ResolvedType {
        match self {
            Self::Value { value, .. } => &value.ty,
            Self::ReferenceAddress { ty, .. } | Self::SliceDescriptor { ty, .. } => ty,
        }
    }
}

/// 新しい場所計画のanchorです。既存配列代入の `PlaceAnchor` を変更せず、
/// pointer用の一時keyを値captureと分離します。
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct PlaceCapture {
    pub anchor: PlaceAnchor,
    pub key: TempKey,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct SubslicePlan {
    pub base: EvaluationTempRequest,
    pub start: ValueCapture,
    pub end: ValueCapture,
    pub unsigned: [TempKey; 3],
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum ResolvedPattern {
    Wildcard,
    Binding {
        declaration: Span,
    },
    Variant {
        enum_id: EnumId,
        variant: VariantId,
        payload: Vec<ResolvedPattern>,
    },
    Tuple(Vec<ResolvedPattern>),
    Array(Vec<(u64, ResolvedPattern)>),
    Struct {
        id: StructId,
        fields: Vec<ResolvedPattern>,
    },
    Integer {
        value: i128,
        ty: ResolvedType,
    },
    IntegerRange {
        interval: IntegerInterval,
        ty: ResolvedType,
    },
    Bool(bool),
    String(std::sync::Arc<str>),
    Or(Vec<ResolvedAlternative>),
}

impl ResolvedPattern {
    pub(crate) fn has_string_literal(&self) -> bool {
        match self {
            Self::String(_) => true,
            Self::Variant { payload, .. }
            | Self::Tuple(payload)
            | Self::Struct {
                fields: payload, ..
            } => payload.iter().any(Self::has_string_literal),
            Self::Array(elements) => elements.iter().any(|(_, child)| child.has_string_literal()),
            Self::Or(alternatives) => alternatives
                .iter()
                .any(|arm| arm.pattern.has_string_literal()),
            _ => false,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct IntegerInterval {
    pub(crate) first: i128,
    pub(crate) limit: i128,
}

impl IntegerInterval {
    pub(crate) fn domain(width: IntWidth, signed: bool) -> Self {
        let limit = 1i128 << (width.bits() - u32::from(signed));
        let first = if signed { -limit } else { 0 };
        Self { first, limit }
    }

    pub(crate) fn contains(self, value: i128) -> bool {
        self.first <= value && value < self.limit
    }

    pub(crate) fn intersection(self, other: Self) -> Option<Self> {
        let first = self.first.max(other.first);
        let limit = self.limit.min(other.limit);
        (first < limit).then_some(Self { first, limit })
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ResolvedAlternative {
    pub span: Span,
    pub pattern: ResolvedPattern,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ResolvedMatchArm {
    pub span: Span,
    pub legacy_variant: Option<Span>,
    pub pattern: ResolvedPattern,
    pub bindings: Vec<ResolvedBinding>,
    pub guard: Option<ResolvedMatchGuard>,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ResolvedMatchGuard {
    pub span: Span,
    pub captures: Vec<Span>,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ResolvedBinding {
    pub declaration: Span,
    pub ty: ResolvedType,
}

/// `match` がscrutineeを所有権付きで消費するか借用観測するかの区別です。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchMode {
    Owned,
    Observe,
}

/// 意味解析で確定した1つの `match` 文・式の情報です。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchSite {
    pub subject_type: ResolvedType,
    pub mode: MatchMode,
    pub arms: Vec<ResolvedMatchArm>,
    pub result_type: ResolvedType,
}

/// `match` 計画内の pattern 束縛1件分のstorage情報です。
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct MatchBindingCapture {
    pub declaration: Span,
    pub ty: ResolvedType,
    pub key: TempKey,
}

/// `match` 計画の1 arm分のpattern計画です。
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct MatchArmPlan {
    pub pattern: ResolvedPattern,
    pub bindings: Vec<MatchBindingCapture>,
    pub guard: Option<ResolvedMatchGuard>,
}

/// `match` の対象値・観測先の完成済み退避/参照情報です。
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum MatchSubjectCapture {
    OwnedValue {
        ty: ResolvedType,
        key: TempKey,
    },
    ObservedPlace {
        enum_id: EnumId,
        access: ReferenceAccess,
        anchors: Vec<PlaceCapture>,
        key: TempKey,
    },
}

/// 1つの `match` 文または式に対応する完成評価計画です。
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct MatchPlan {
    pub subject: MatchSubjectCapture,
    pub arms: Vec<MatchArmPlan>,
    pub result_type: ResolvedType,
}

/// 型確定と感受性判定を終えた評価計画の共有契約です。
///
/// 候補とは別の型で、型付けから直接生成側へ渡しません。同じsiteに複数の
/// 種別が共存できます。Unitとその配列は退避できます。完成時には型にUnknownが
/// 残っていないこと、keyの用途・ordinalの一意性、退避要求と計画の一致を検証します。
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum EvaluationPlan {
    /// 感受性のあるオペランドの最後以外をソース順に退避します。
    /// 算術境界から具体化した浮動小数点の加減乗算では、右辺より先に左値を確定します。
    OrderedValues {
        captures: Vec<OperandCapture>,
    },
    /// private slotへsource順に構築。Legacyなら既存literal slotを1回だけ使う。
    /// nested計画も自身で1回構築し、完成値を親へコピーする。
    OrderedAggregate {
        ty: ResolvedType,
        key: TempKey,
    },
    /// 最大chainだけに付く。keyはchain span/AccessIndex/添字のsource ordinal。
    /// 空indicesもrootのCallResult/OrderedAggregate backingへのprefix統合を指示する。
    /// 代入主経路には付けず、添字内部の独立したreadには付ける。
    ReadAccess {
        indices: Vec<ValueCapture>,
    },
    /// 非配列代入だけ。keyはanchorのaccess span/PlaceAnchor/0。
    AssignmentPlace {
        anchors: Vec<PlaceCapture>,
    },
    CompoundAssignment {
        address: Option<EvaluationTempRequest>,
        old_value: EvaluationTempRequest,
    },
    ReferencePlace {
        operand: Option<CallOperandKey>,
        access: ReferenceAccess,
        anchors: Vec<PlaceCapture>,
    },
    Subslice(Box<SubslicePlan>),
    /// `match` の対象storage・観測anchor・pattern束縛storageを保持する完成計画です。
    Match(MatchPlan),
}

/// 計画の種類です。codegenが計画ごとに描画したことを記録する識別子になります。
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub enum EvaluationPlanKind {
    IteratorForEach,
    ClosureCreation,
    OrderedValues,
    OrderedAggregate,
    ReadAccess,
    AssignmentPlace,
    ReferencePlace,
    Match,
    Propagation,
    Subslice,
    CompoundAssignment,
}

impl EvaluationPlan {
    pub fn kind(&self) -> EvaluationPlanKind {
        match self {
            EvaluationPlan::OrderedValues { .. } => EvaluationPlanKind::OrderedValues,
            EvaluationPlan::OrderedAggregate { .. } => EvaluationPlanKind::OrderedAggregate,
            EvaluationPlan::ReadAccess { .. } => EvaluationPlanKind::ReadAccess,
            EvaluationPlan::AssignmentPlace { .. } => EvaluationPlanKind::AssignmentPlace,
            EvaluationPlan::CompoundAssignment { .. } => EvaluationPlanKind::CompoundAssignment,
            EvaluationPlan::ReferencePlace { .. } => EvaluationPlanKind::ReferencePlace,
            EvaluationPlan::Subslice(_) => EvaluationPlanKind::Subslice,
            EvaluationPlan::Match(_) => EvaluationPlanKind::Match,
        }
    }
}

/// 評価計画が新たに要求するstorageの種類です。Cの宣言形への変換は命名層が行います。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum EvaluationTempKind {
    Value,
    PlacePointer,
    ReadOnlyPlacePointer,
}

/// 完成計画の新規storage要求です。既存のLegacy slotはこの一覧に重複登録しません。
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct EvaluationTempRequest {
    pub key: TempKey,
    pub ty: ResolvedType,
    pub kind: EvaluationTempKind,
}

/// 解決済みの構造体を指す識別子です。
#[derive(Debug, PartialEq, Eq, Clone, Copy, PartialOrd, Ord, Hash)]
pub struct StructId(pub usize);

#[derive(Debug, PartialEq, Eq, Clone, Copy, PartialOrd, Ord, Hash)]
pub struct EnumId(pub usize);

#[derive(Debug, PartialEq, Eq, Clone, Copy, PartialOrd, Ord, Hash)]
pub struct VariantId(pub usize);

#[derive(Debug, PartialEq, Eq, Clone, Copy, PartialOrd, Ord, Hash)]
pub enum NamedTypeId {
    Struct(StructId),
    Enum(EnumId),
}

impl NamedTypeId {
    pub(crate) fn resolved(self) -> ResolvedType {
        match self {
            Self::Struct(id) => ResolvedType::Struct(id),
            Self::Enum(id) => ResolvedType::Enum(id),
        }
    }

    pub(crate) fn kind(self) -> &'static str {
        match self {
            Self::Struct(_) => "struct",
            Self::Enum(_) => "enum",
        }
    }
}

/// 解決済みの関数を指す識別子です。
#[derive(Debug, PartialEq, Eq, Clone, Copy, PartialOrd, Ord, Hash)]
pub struct FunctionId(pub usize);

#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub enum BodyOwner {
    Concrete(FunctionId),
    Declaration(FunctionId),
}

#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub enum BodyId {
    Function(BodyOwner),
    Literal { owner: BodyOwner, site: Span },
}

impl BodyId {
    pub(crate) fn owner(self) -> BodyOwner {
        match self {
            Self::Function(owner) | Self::Literal { owner, .. } => owner,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum BoundArithmetic {
    Binary(CheckedOp),
    Neg,
    CompoundAssign(CheckedOp),
}

#[derive(Debug, PartialEq, Eq, Clone, Default)]
pub struct BodyAnalysis {
    pub(crate) validates_utf8: bool,
    pub(crate) takes_substring: bool,
    pub(crate) constants: std::collections::HashMap<Span, crate::semantic::const_eval::ConstantUse>,
    pub(crate) fixed_sites: std::collections::HashMap<Span, crate::semantic::FixedSite>,
    pub(crate) buffer_accesses: std::collections::HashMap<Span, BufferAccess>,
    pub(crate) string_accesses: Vec<(Span, StringAccess)>,
    pub(crate) string_substrings: Vec<(Span, StringSubstring)>,
    pub(crate) string_comparisons: Vec<(Span, StringComparison)>,
    pub parent: Option<BodyId>,
    pub standard_result: Option<StandardResult>,
    pub standard_propagation: Option<StandardPropagation>,
    pub parameters: Vec<Span>,
    pub locals: Vec<Span>,
    pub expressions: Vec<Span>,
    pub signature: Option<ResolvedType>,
    pub captures: Vec<ClosureCapture>,
    pub expression_types: Vec<(Span, ResolvedType)>,
    pub(crate) bound_arithmetic: std::collections::HashMap<Span, BoundArithmetic>,
    pub propagations: Vec<(Span, PropagationSite)>,
    pub calls: Vec<(Span, CallTarget)>,
    pub callback_arguments: Vec<(Span, FunctionId)>,
    pub children: Vec<(Span, BodyId)>,
    pub used_types: Vec<ResolvedType>,
}

impl BodyAnalysis {
    /// `alloc.fixed` の容量の式の内側かを返します。値はコンパイル時に確定しており、C には出力しません。
    pub(crate) fn in_fixed_capacity(&self, site: Span) -> bool {
        self.fixed_sites
            .keys()
            .any(|call| *call != site && call.start <= site.start && site.end <= call.end)
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct BindingIdentity {
    pub body: BodyId,
    pub declaration: Span,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ClosureCreationPlan {
    pub parent: BodyId,
    pub child: BodyId,
    pub signature: ResolvedType,
    pub captures: Vec<ClosureCapture>,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ClosureCapture {
    pub source: BindingIdentity,
    pub from: BindingIdentity,
    pub ty: ResolvedType,
    pub uses: Vec<Span>,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum CallTarget {
    Direct(FunctionId),
    Callable {
        binding: BindingIdentity,
        signature: ResolvedType,
    },
}

#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct OpaqueTypeId(pub usize);

/// 意味解析が解決した型です。
///
/// 位置を持ちません。位置が要るのは診断であり、それは `TypeSyntax` 側が持ちます。
/// 再帰enumとして構造をそのまま保つのは、将来の型引数の置換を木の書き換えとして
/// 表現できるようにするためです。
#[derive(Debug, PartialEq, Eq, Clone, Hash)]
pub enum ResolvedType {
    OpaqueHandle(OpaqueTypeId),
    CCallback {
        parameters: Vec<ParameterType>,
        return_type: Box<ResolvedType>,
    },
    Function {
        parameters: Vec<ResolvedType>,
        return_type: Box<ResolvedType>,
    },
    Slice {
        element: Box<ResolvedType>,
        access: ReferenceAccess,
    },
    Tuple(Vec<ResolvedType>),
    /// 値を返さない型。戻り値位置にだけ置けます。
    Unit,
    Bool,
    Int {
        width: IntWidth,
        signed: bool,
    },
    CInt(CIntKind),
    Float(FloatWidth),
    /// 不変のUTF-8テキスト。値は静的storageのbyte列と長さの組です。
    Str,
    /// A parameter-only borrowed UTF-8 string.
    StrView,
    /// Unicodeスカラー値。数値型ではありません。
    Char,
    Struct(StructId),
    Enum(EnumId),
    OpaqueParameter {
        declaration: FunctionId,
        index: usize,
    },
    /// 要素数は `1..=i64::MAX`。
    ///
    /// 2つの境界は所有者が違います。上限超過は構文解析が弾くので、この型を組み立てる
    /// 時点では既に除かれています。一方 `0` を弾くのは型解決自身の責務であり、
    /// 上流で除去済みではありません。型解決が `0` を検査しないと、この不変条件を
    /// 破った値がそのまま通り、要素数0のC配列宣言を生みます。
    Array {
        element: Box<ResolvedType>,
        length: u64,
    },
    /// 解決に失敗したことを表します。
    ///
    /// 停止の合図ではなく「検査できない」印です。この値が現れる位置では診断が既に
    /// 1件報告済みであり、これを入力とする検査は派生診断を出しません。
    Unknown,
}

/// Cへ出力する完全型の定義です。
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum TypeDefinition {
    Slice(ResolvedType),
    Tuple(ResolvedType),
    Struct(StructId),
    Enum(EnumId),
    /// 常に `ResolvedType::Array` です。
    Array(ResolvedType),
}

impl ResolvedType {
    /// 値が取りうる区間の列。整数は1区間、`char` はサロゲートを除く2区間、それ以外は `None`。
    pub(crate) fn scalar_domain(&self) -> Option<Vec<IntegerInterval>> {
        match *self {
            Self::Int { width, signed } => Some(vec![IntegerInterval::domain(width, signed)]),
            Self::Char => Some(vec![
                IntegerInterval {
                    first: 0,
                    limit: 0xD800,
                },
                IntegerInterval {
                    first: 0xE000,
                    limit: 0x11_0000,
                },
            ]),
            _ => None,
        }
    }

    /// 整数型であるかを返します。演算子の受理領域と明示変換の判定が共有します。
    pub fn is_integer(&self) -> bool {
        matches!(self, ResolvedType::Int { .. })
    }

    /// 符号付き整数型であるかを返します。単項マイナスの受理判定に使います。
    pub fn is_signed_integer(&self) -> bool {
        matches!(self, ResolvedType::Int { signed: true, .. })
    }

    /// 浮動小数型であるかを返します。
    pub fn is_float(&self) -> bool {
        matches!(self, ResolvedType::Float(_))
    }

    /// 数値型（整数または浮動小数）であるかを返します。
    pub fn is_numeric(&self) -> bool {
        self.is_integer() || self.is_float()
    }

    /// Cの整数型であるかを返します。
    pub fn is_c_int(&self) -> bool {
        matches!(self, ResolvedType::CInt(_))
    }

    /// 自身または配列・スライス・タプル・関数型の中に含まれる最初のCの整数型を返します。
    pub fn first_c_int(&self) -> Option<CIntKind> {
        match self {
            Self::CInt(kind) => Some(*kind),
            Self::CCallback {
                parameters,
                return_type,
            } => parameters
                .iter()
                .filter(|p| p.passing == ParameterPassing::Value)
                .find_map(|p| p.ty.first_c_int())
                .or_else(|| return_type.first_c_int()),
            Self::Function {
                parameters,
                return_type,
            } => parameters
                .iter()
                .find_map(Self::first_c_int)
                .or_else(|| return_type.first_c_int()),
            Self::Tuple(elements) => elements.iter().find_map(Self::first_c_int),
            Self::Array { element, .. } | Self::Slice { element, .. } => element.first_c_int(),
            _ => None,
        }
    }

    /// 自身または配列・スライス・タプル・関数型の中にCの整数型を含むかを返します。
    pub fn contains_c_int(&self) -> bool {
        self.first_c_int().is_some()
    }

    /// 解決に失敗した型を含むかどうかを返します。
    ///
    /// 配列の要素型に潜んだ失敗も検出します。カスケード抑止の判定に使います。
    pub fn contains_unknown(&self) -> bool {
        match self {
            Self::Unknown => true,
            Self::CCallback {
                parameters,
                return_type,
            } => {
                parameters.iter().any(|p| p.ty.contains_unknown()) || return_type.contains_unknown()
            }
            Self::Function {
                parameters,
                return_type,
            } => parameters.iter().any(Self::contains_unknown) || return_type.contains_unknown(),
            Self::Tuple(elements) => elements.iter().any(Self::contains_unknown),
            Self::Array { element, .. } | Self::Slice { element, .. } => element.contains_unknown(),
            _ => false,
        }
    }

    /// 配列の要素型を含めて文字列の C 表現を使うかを返します。structのfieldは辿りません。
    pub fn contains_str(&self) -> bool {
        match self {
            Self::Str | Self::StrView => true,
            Self::Tuple(elements) => elements.iter().any(Self::contains_str),
            Self::Array { element, .. } | Self::Slice { element, .. } => element.contains_str(),
            _ => false,
        }
    }
}

/// `str` の添字1件の範囲検査です。
///
/// 添字は符号に応じて `i64` か `u64` へ値を変えずに渡すので、検査helperは符号だけで選べます。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct StringIndexPlan {
    pub signed: bool,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum BoundsSite {
    Constant,
    Runtime { signed: bool, length: BoundsLength },
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum BoundsLength {
    Fixed(u64),
    Slice(Span),
    Buffer(Span),
}

/// 所有文字列の部分借用で順に評価する入力位置です。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) struct StringSubstring {
    pub base: Span,
    pub start: Span,
    pub end: Span,
}

/// 同梱の所有文字列を読み出す式の種別です。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum StringAccess {
    Length,
    Capacity,
    Element,
}

impl StringAccess {
    pub(crate) fn quantity(self) -> &'static str {
        match self {
            Self::Length => "length",
            Self::Capacity => "capacity",
            Self::Element => "byte",
        }
    }
}

/// 所有する連続領域（`alloc.Block` と `array.Array<T>`）の内部に触れる式の種別です。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum BufferAccess {
    Length,
    /// `array.Array<T>` だけが公開する。
    Capacity,
    Element,
    Range,
}

/// 生成時に専用の表現へ置き換える、同梱の `alloc` の型です。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum AllocType {
    Block,
    Fixed,
    Heap,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum AllocOperation {
    Alloc,
    Resize,
    Free,
}

/// 生成時に本体を置き換える、同梱の `alloc` の関数です。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum AllocLeaf {
    FixedInit,
    FixedFinish,
    HeapCreate,
    Fixed(AllocOperation),
    Heap(AllocOperation),
}

/// 生成時に専用の表現へ置き換える、同梱の `array` の型です。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum ArrayType {
    Source,
    Array,
}

/// 生成時に本体を置き換える、同梱の `array` の関数です。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum ArrayLeaf {
    Fixed,
    Heap,
    Finish,
    Create,
    /// 確保元と増分の照合。
    Check,
    Resize,
    Append,
    Truncate,
    Free,
}

/// 解決済みの構造体フィールドです。
///
/// `ast::Identifier` を持ちません。名前の位置診断に必要な情報は `name_span` として
/// 引き継ぐため、診断の質は落ちません。
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ResolvedStructField {
    pub name: String,
    pub name_span: Span,
    pub ty: ResolvedType,
}

/// 解決済みの構造体スキーマです。
///
/// `struct_graph` と `semantic` の双方から参照されるため、この層に置きます。
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct StructSchema {
    pub name: String,
    pub name_span: Span,
    pub fields: Vec<ResolvedStructField>,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct ConstructorSite {
    pub enum_id: EnumId,
    pub variant_id: VariantId,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct StandardResult {
    pub enum_id: EnumId,
    pub ok_variant: VariantId,
    pub err_variant: VariantId,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct PropagationEnum {
    pub enum_id: EnumId,
    pub success_variant: VariantId,
    pub failure_variant: VariantId,
}

impl From<StandardResult> for PropagationEnum {
    fn from(result: StandardResult) -> Self {
        Self {
            enum_id: result.enum_id,
            success_variant: result.ok_variant,
            failure_variant: result.err_variant,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum PropagationFailure {
    None,
    Error(ResolvedType),
}

impl PropagationFailure {
    pub fn error_type(&self) -> Option<&ResolvedType> {
        match self {
            Self::None => None,
            Self::Error(ty) => Some(ty),
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct StandardPropagation {
    pub schema: PropagationEnum,
    pub failure: PropagationFailure,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct PropagationSite {
    pub operator: Span,
    pub input: PropagationEnum,
    pub output: PropagationEnum,
    pub success_type: ResolvedType,
    pub failure: PropagationFailure,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct PropagationOperand {
    pub expression: Span,
    pub call_operand: Option<CallOperandKey>,
    pub storage: Option<EvaluationTempRequest>,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct PropagationArm {
    pub guard: Option<Span>,
    pub value: Span,
}

/// 子の評価が成功したときだけ、次の子と親の計算へ進む
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum PropagationAction {
    ValueIf {
        condition: Span,
        consequence: Span,
        alternative: Span,
    },
    LetIn {
        binding: BindingIdentity,
        initializer: Span,
        /// 同名の外側の束縛を隠す前に、初期値をこの保存先で確定する
        storage: EvaluationTempRequest,
        body: Span,
    },
    Input {
        operand: Span,
        storage: EvaluationTempRequest,
        proof: PropagationSite,
    },
    Ordered {
        operands: Vec<PropagationOperand>,
    },
    ShortCircuit {
        left: Span,
        right: Span,
        evaluate_right_when: bool,
    },
    Assignment {
        place: Span,
        address: EvaluationTempRequest,
        old_value: Option<EvaluationTempRequest>,
        value: Span,
    },
    Index {
        base: PropagationOperand,
        index: Span,
    },
    Unary {
        operand: Span,
    },
    Subslice {
        base: Span,
        start: Span,
        end: Span,
    },
    Branch {
        condition: Span,
        consequence: Span,
        alternative: Option<Span>,
    },
    Match {
        subject: Span,
        arms: Vec<PropagationArm>,
    },
}

/// reusesの既存計画は別描画せず、この計画の実行で消費する。子は自身の計画を所有する
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct PropagationEvaluationPlan {
    pub body: BodyId,
    pub site: Span,
    pub action: PropagationAction,
    /// 値if・局所束縛の末尾は祖先の保存先を共有する。領域の割当てはkey.ownerの計画だけが所有する
    pub result: Option<EvaluationTempRequest>,
    pub reuses: Vec<EvaluationPlanKind>,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct EnumSchema {
    pub name: String,
    pub name_span: Span,
    pub variants: Vec<ResolvedVariant>,
}

impl EnumSchema {
    pub fn variant(&self, name: &str) -> Option<&ResolvedVariant> {
        self.variants.iter().find(|variant| variant.name == name)
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ResolvedVariant {
    pub id: VariantId,
    pub name: String,
    pub name_span: Span,
    pub payload: Vec<ResolvedPayload>,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ResolvedPayload {
    pub ty: ResolvedType,
    pub span: Span,
}

impl StructSchema {
    /// 指定した名前のフィールドを返します。
    pub fn field(&self, name: &str) -> Option<&ResolvedStructField> {
        self.fields.iter().find(|field| field.name == name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StringComparison {
    Equality,
    Ordering,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::numeric::{IntegerRadix, parse_integer_literal};

    fn span(start: usize, end: usize) -> Span {
        Span::new(start, end)
    }

    fn magnitude(literal: &str) -> IntegerMagnitude {
        parse_integer_literal(literal, IntegerRadix::Decimal)
            .expect("test literal must parse")
            .magnitude
    }

    fn named(name: &str, start: usize, end: usize) -> TypeSyntax {
        TypeSyntax::Named {
            name: name.to_string(),
            module: None,
            arguments: Vec::new(),
            span: span(start, end),
        }
    }

    #[test]
    fn evaluation_temp_keys_distinguish_owner_role_and_ordinal() {
        let owner = span(10, 20);
        let key = TempKey {
            owner,
            role: TempRole::OperandValue,
            ordinal: 0,
        };
        assert_eq!(
            key,
            TempKey {
                owner,
                role: TempRole::OperandValue,
                ordinal: 0
            }
        );
        for role in [
            TempRole::Legacy,
            TempRole::AggregateValue,
            TempRole::AccessIndex,
            TempRole::PlaceAnchor,
        ] {
            assert_ne!(key, TempKey { role, ..key });
        }
        assert_ne!(key, TempKey { ordinal: 1, ..key });
        assert_ne!(
            key,
            TempKey {
                owner: span(11, 20),
                ..key
            }
        );
    }

    #[test]
    fn named_type_syntax_keeps_its_name_and_span() {
        let ty = named("i32", 10, 13);

        assert_eq!(
            ty,
            TypeSyntax::Named {
                name: "i32".to_string(),
                module: None,
                arguments: Vec::new(),
                span: span(10, 13),
            }
        );
        assert_eq!(ty.span(), span(10, 13));
    }

    #[test]
    fn nested_array_syntax_keeps_each_dimension_and_the_whole_literal_span() {
        // `[[i32; 3]; 2]` を外側から内側へ辿れることを確認する。
        let inner = TypeSyntax::Array {
            element: Box::new(named("i32", 3, 6)),
            length: ArrayLengthSyntax::Literal {
                magnitude: magnitude("3"),
                span: span(8, 9),
            },
            span: span(2, 10),
        };
        let outer = TypeSyntax::Array {
            element: Box::new(inner.clone()),
            length: ArrayLengthSyntax::Literal {
                magnitude: magnitude("2"),
                span: span(12, 13),
            },
            span: span(0, 14),
        };

        assert_eq!(outer.span(), span(0, 14));
        let TypeSyntax::Array {
            element, length, ..
        } = &outer
        else {
            panic!("outer must be an array");
        };
        assert_eq!(length.literal_magnitude().unwrap().value(), 2);
        assert_eq!(**element, inner);

        let TypeSyntax::Array {
            element, length, ..
        } = &**element
        else {
            panic!("inner must be an array");
        };
        assert_eq!(length.literal_magnitude().unwrap().value(), 3);
        assert_eq!(**element, named("i32", 3, 6));
    }

    #[test]
    fn array_length_syntax_represents_zero() {
        // 要素数0の拒否は意味解析の責務なので、構文側は0を表現できなければならない。
        let length = ArrayLengthSyntax::Literal {
            magnitude: magnitude("0"),
            span: span(4, 5),
        };

        assert_eq!(length.literal_magnitude().unwrap().value(), 0);
    }

    #[test]
    fn array_length_syntax_represents_the_legacy_upper_bound() {
        let length = ArrayLengthSyntax::Literal {
            magnitude: magnitude("9223372036854775807"),
            span: span(4, 23),
        };

        assert_eq!(length.literal_magnitude().unwrap().value(), i64::MAX as u64);
    }

    #[test]
    fn integer_types_of_different_width_or_sign_are_not_equal() {
        let i32_ty = ResolvedType::Int {
            width: IntWidth::W32,
            signed: true,
        };

        assert_eq!(
            i32_ty,
            ResolvedType::Int {
                width: IntWidth::W32,
                signed: true,
            }
        );
        assert_ne!(
            i32_ty,
            ResolvedType::Int {
                width: IntWidth::W64,
                signed: true,
            }
        );
        assert_ne!(
            i32_ty,
            ResolvedType::Int {
                width: IntWidth::W32,
                signed: false,
            }
        );
    }

    #[test]
    fn resolved_types_of_different_kinds_are_not_equal() {
        assert_ne!(ResolvedType::Unit, ResolvedType::Bool);
        assert_ne!(ResolvedType::Unit, ResolvedType::Unknown);
        assert_ne!(
            ResolvedType::Float(FloatWidth::F32),
            ResolvedType::Float(FloatWidth::F64)
        );
        assert_ne!(
            ResolvedType::Struct(StructId(0)),
            ResolvedType::Struct(StructId(1))
        );
    }

    #[test]
    fn nested_resolved_arrays_compare_by_element_type_and_length() {
        let make = |length: u64| ResolvedType::Array {
            element: Box::new(ResolvedType::Array {
                element: Box::new(ResolvedType::Int {
                    width: IntWidth::W32,
                    signed: true,
                }),
                length: 3,
            }),
            length,
        };

        assert_eq!(make(2), make(2));
        assert_ne!(make(2), make(4));
    }

    #[test]
    fn contains_unknown_reaches_through_array_elements() {
        let buried = ResolvedType::Array {
            element: Box::new(ResolvedType::Array {
                element: Box::new(ResolvedType::Unknown),
                length: 3,
            }),
            length: 2,
        };
        let resolved = ResolvedType::Array {
            element: Box::new(ResolvedType::Bool),
            length: 2,
        };

        assert!(ResolvedType::Unknown.contains_unknown());
        assert!(buried.contains_unknown());
        assert!(!resolved.contains_unknown());
        assert!(!ResolvedType::Unit.contains_unknown());
    }

    #[test]
    fn struct_schema_looks_up_fields_by_name() {
        let schema = StructSchema {
            name: "Point".to_string(),
            name_span: span(7, 12),
            fields: vec![
                ResolvedStructField {
                    name: "x".to_string(),
                    name_span: span(15, 16),
                    ty: ResolvedType::Int {
                        width: IntWidth::W32,
                        signed: true,
                    },
                },
                ResolvedStructField {
                    name: "y".to_string(),
                    name_span: span(23, 24),
                    ty: ResolvedType::Bool,
                },
            ],
        };

        assert_eq!(
            schema.field("y").map(|field| &field.ty),
            Some(&ResolvedType::Bool)
        );
        assert_eq!(
            schema.field("x").map(|field| field.name_span),
            Some(span(15, 16))
        );
        assert!(schema.field("z").is_none());
    }

    #[test]
    fn integer_widths_have_their_declared_bit_counts() {
        assert_eq!(IntWidth::W8.bits(), 8);
        assert_eq!(IntWidth::W16.bits(), 16);
        assert_eq!(IntWidth::W32.bits(), 32);
        assert_eq!(IntWidth::W64.bits(), 64);
    }

    #[test]
    fn resolved_types_classify_themselves_for_operator_rules() {
        let i32_ty = ResolvedType::Int {
            width: IntWidth::W32,
            signed: true,
        };
        let u8_ty = ResolvedType::Int {
            width: IntWidth::W8,
            signed: false,
        };
        let f64_ty = ResolvedType::Float(FloatWidth::F64);

        assert!(i32_ty.is_integer() && i32_ty.is_numeric() && i32_ty.is_signed_integer());
        assert!(u8_ty.is_integer() && u8_ty.is_numeric() && !u8_ty.is_signed_integer());
        assert!(f64_ty.is_float() && f64_ty.is_numeric() && !f64_ty.is_integer());
        assert!(!ResolvedType::Bool.is_numeric());
        assert!(!ResolvedType::Unit.is_numeric());
        assert!(!ResolvedType::Struct(StructId(0)).is_numeric());
    }

    #[test]
    fn integer_emission_lives_in_the_type_layer() {
        // numeric_context の撤去後も emission の置き場所が残るよう、共有点である
        // types 層へ移す
        assert_ne!(
            IntegerEmission::LegacyDecimal,
            IntegerEmission::Uint64Constant
        );
    }

    #[test]
    fn c_int_kind_table_matches_spec() {
        let expected = [
            (
                CIntKind::Char,
                "c_char",
                "char",
                CIntSign::ImplementationDefined,
                ("CHAR_MIN", "CHAR_MAX"),
                1,
            ),
            (
                CIntKind::SChar,
                "c_schar",
                "signed char",
                CIntSign::Signed,
                ("SCHAR_MIN", "SCHAR_MAX"),
                1,
            ),
            (
                CIntKind::UChar,
                "c_uchar",
                "unsigned char",
                CIntSign::Unsigned,
                ("0", "UCHAR_MAX"),
                1,
            ),
            (
                CIntKind::Short,
                "c_short",
                "short",
                CIntSign::Signed,
                ("SHRT_MIN", "SHRT_MAX"),
                2,
            ),
            (
                CIntKind::UShort,
                "c_ushort",
                "unsigned short",
                CIntSign::Unsigned,
                ("0", "USHRT_MAX"),
                2,
            ),
            (
                CIntKind::Int,
                "c_int",
                "int",
                CIntSign::Signed,
                ("INT_MIN", "INT_MAX"),
                2,
            ),
            (
                CIntKind::UInt,
                "c_uint",
                "unsigned int",
                CIntSign::Unsigned,
                ("0", "UINT_MAX"),
                2,
            ),
            (
                CIntKind::Long,
                "c_long",
                "long",
                CIntSign::Signed,
                ("LONG_MIN", "LONG_MAX"),
                4,
            ),
            (
                CIntKind::ULong,
                "c_ulong",
                "unsigned long",
                CIntSign::Unsigned,
                ("0", "ULONG_MAX"),
                4,
            ),
            (
                CIntKind::LongLong,
                "c_longlong",
                "long long",
                CIntSign::Signed,
                ("LLONG_MIN", "LLONG_MAX"),
                8,
            ),
            (
                CIntKind::ULongLong,
                "c_ulonglong",
                "unsigned long long",
                CIntSign::Unsigned,
                ("0", "ULLONG_MAX"),
                8,
            ),
            (
                CIntKind::SizeT,
                "size_t",
                "size_t",
                CIntSign::Unsigned,
                ("0", "SIZE_MAX"),
                2,
            ),
        ];

        assert_eq!(CIntKind::ALL.len(), expected.len());
        for (actual, (kind, cytlus, c_name, sign, limits, min_bytes)) in
            CIntKind::ALL.into_iter().zip(expected)
        {
            assert_eq!(actual, kind);
            assert_eq!(actual.cytlus_name(), cytlus);
            assert_eq!(actual.c_spelling(), c_name);
            assert_eq!(actual.sign(), sign);
            assert_eq!(actual.limits(), limits);
            assert_eq!(actual.minimum_size_bytes(), min_bytes);
        }
    }

    #[test]
    fn c_int_types_are_distinct_from_fixed_integers_and_detected_recursively() {
        let c_int = ResolvedType::CInt(CIntKind::Int);
        let c_long = ResolvedType::CInt(CIntKind::Long);
        let i32_ty = ResolvedType::Int {
            width: IntWidth::W32,
            signed: true,
        };

        assert!(c_int.is_c_int());
        assert!(!i32_ty.is_c_int());
        assert!(!c_int.is_integer());
        assert!(!c_int.is_signed_integer());
        assert!(!c_int.is_numeric());
        assert_ne!(c_int, c_long);
        assert_ne!(c_int, i32_ty);

        assert!(c_int.contains_c_int());
        assert!(!i32_ty.contains_c_int());
        assert!(ResolvedType::Tuple(vec![i32_ty.clone(), c_int.clone()]).contains_c_int());
        assert!(!ResolvedType::Tuple(vec![i32_ty.clone(), ResolvedType::Bool]).contains_c_int());
        assert!(
            ResolvedType::Array {
                element: Box::new(c_int.clone()),
                length: 2,
            }
            .contains_c_int()
        );
        assert!(
            ResolvedType::Slice {
                element: Box::new(c_int.clone()),
                access: ReferenceAccess::Shared,
            }
            .contains_c_int()
        );
        assert!(
            ResolvedType::Function {
                parameters: vec![i32_ty.clone()],
                return_type: Box::new(c_int.clone()),
            }
            .contains_c_int()
        );
        assert!(
            ResolvedType::Function {
                parameters: vec![c_int],
                return_type: Box::new(ResolvedType::Unit),
            }
            .contains_c_int()
        );
    }

    #[test]
    fn cast_plan_needs_check_matches_fixed_width_rules_and_c_int_rules() {
        let fixed_widths = [
            (IntWidth::W8, true),
            (IntWidth::W16, true),
            (IntWidth::W32, true),
            (IntWidth::W64, true),
            (IntWidth::W8, false),
            (IntWidth::W16, false),
            (IntWidth::W32, false),
            (IntWidth::W64, false),
        ];

        for (source_width, source_signed) in fixed_widths {
            for (target_width, target_signed) in fixed_widths {
                let plan = CastPlan {
                    source: ResolvedType::Int {
                        width: source_width,
                        signed: source_signed,
                    },
                    target: ResolvedType::Int {
                        width: target_width,
                        signed: target_signed,
                    },
                };
                let expected = match (source_signed, target_signed) {
                    (true, false) => true,
                    (false, true) => target_width <= source_width,
                    (true, true) | (false, false) => target_width < source_width,
                };
                assert_eq!(
                    plan.needs_check(),
                    expected,
                    "{:?} -> {:?}",
                    plan.source,
                    plan.target
                );
            }
        }

        let c_int = ResolvedType::CInt(CIntKind::Int);
        let i32_ty = ResolvedType::Int {
            width: IntWidth::W32,
            signed: true,
        };
        assert!(
            !CastPlan {
                source: c_int.clone(),
                target: c_int.clone(),
            }
            .needs_check()
        );
        assert!(
            CastPlan {
                source: c_int.clone(),
                target: i32_ty.clone(),
            }
            .needs_check()
        );
        assert!(
            CastPlan {
                source: i32_ty,
                target: c_int,
            }
            .needs_check()
        );

        for source_kind in CIntKind::ALL {
            for target_kind in CIntKind::ALL {
                let plan = CastPlan {
                    source: ResolvedType::CInt(source_kind),
                    target: ResolvedType::CInt(target_kind),
                };
                assert_eq!(
                    plan.needs_check(),
                    source_kind != target_kind,
                    "{:?} -> {:?}",
                    source_kind,
                    target_kind
                );
            }
            for (width, signed) in fixed_widths {
                let fixed = ResolvedType::Int { width, signed };
                let c_ty = ResolvedType::CInt(source_kind);
                assert!(
                    CastPlan {
                        source: c_ty.clone(),
                        target: fixed.clone(),
                    }
                    .needs_check(),
                    "{:?} -> {:?}",
                    source_kind,
                    fixed
                );
                assert!(
                    CastPlan {
                        source: fixed,
                        target: c_ty,
                    }
                    .needs_check(),
                    "{:?}({:?}) -> {:?}",
                    width,
                    signed,
                    source_kind
                );
            }
        }
    }
}
