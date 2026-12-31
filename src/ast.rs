use crate::diagnostic::Span;
use crate::numeric::{FloatSuffix, IntegerMagnitude};
use crate::token::Token;
use crate::types::{ArrayLengthSyntax, ReferenceAccess, TypeSyntax};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// 宣言が属するmoduleの番号。単一ファイルでは常に `ModuleId(0)`。
#[derive(Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Clone, Copy)]
pub struct ModuleId(pub usize);

/// `import <name>;`
#[derive(Debug, PartialEq, Clone)]
pub struct Import {
    pub name: Identifier,
    pub module: ModuleId,
    pub target_module: ModuleId,
}

impl Import {
    pub(crate) fn resolve(imports: &[Self], module: ModuleId, name: &str) -> Option<ModuleId> {
        imports
            .iter()
            .find(|import| import.module == module && import.name.value == name)
            .map(|import| import.target_module)
    }
}

/// 解析されたプログラム全体を表すルートノード
#[derive(Debug, PartialEq, Clone)]
pub struct Program {
    pub const_syntax: Option<ConstSyntax>,
    /// ファイル先頭の `import` 宣言（書いた順）
    pub imports: Vec<Import>,
    /// プログラムに含まれる関数定義のリスト
    pub functions: Vec<FunctionDef>,
    pub extern_functions: Vec<ExternFunctionDecl>,
    pub extern_types: Vec<ExternTypeDecl>,
    /// プログラムに含まれる構造体定義のリスト
    pub structs: Vec<StructDef>,
    pub enums: Vec<EnumDef>,
    pub traits: Vec<TraitDef>,
    pub impls: Vec<ImplDef>,
}

#[derive(Debug, PartialEq, Clone)]
pub struct TraitRef {
    pub module: Option<Identifier>,
    pub name: Identifier,
    pub span: Span,
}

#[derive(Debug, PartialEq, Clone)]
pub struct TraitSignature {
    pub token: Token,
    pub name: Identifier,
    pub params: Vec<Parameter>,
    pub return_type: Option<TypeSyntax>,
}

#[derive(Debug, PartialEq, Clone)]
pub struct TraitDef {
    pub token: Token,
    pub module: ModuleId,
    pub public: Option<Span>,
    pub name: Identifier,
    pub signatures: Vec<TraitSignature>,
}

#[derive(Debug, PartialEq, Clone)]
pub struct ImplDef {
    pub token: Token,
    pub module: ModuleId,
    pub trait_ref: Option<TraitRef>,
    pub self_type: TypeSyntax,
    pub self_type_uses: Vec<Span>,
    pub header_span: Span,
}

#[derive(Debug, PartialEq, Eq, Hash, Clone, Copy)]
pub struct ImplId(pub usize);

#[derive(Debug, PartialEq, Eq, Hash, Clone, Copy)]
pub struct SourceDeclarationId {
    pub module: ModuleId,
    pub name_span: Span,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum FunctionOwner {
    TopLevel,
    Impl(ImplId),
}

#[derive(Debug, PartialEq, Clone, Default)]
pub struct ConstSyntax {
    pub constants: Vec<ConstDef>,
    pub array_length_expressions: std::collections::BTreeMap<(usize, usize), Expression>,
    pub const_functions: std::collections::BTreeMap<(usize, usize), Span>,
}

impl ConstSyntax {
    pub fn array_length_expression(&self, span: Span) -> Option<&Expression> {
        self.array_length_expressions.get(&(span.start, span.end))
    }

    pub fn const_function(&self, name: Span) -> Option<Span> {
        self.const_functions.get(&(name.start, name.end)).copied()
    }
}

#[derive(Debug, PartialEq, Clone)]
pub struct ConstDef {
    pub token: Token,
    pub name: Identifier,
    pub module: ModuleId,
    pub public: Option<Span>,
    pub declared_type: TypeSyntax,
    pub initializer: Expression,
}

#[derive(Debug, PartialEq, Clone)]
pub struct EnumDef {
    pub token: Token,
    pub name: Identifier,
    pub type_parameters: Vec<Identifier>,
    pub module: ModuleId,
    pub public: Option<Span>,
    pub move_span: Option<Span>,
    pub variants: Vec<EnumVariant>,
    pub close: Span,
}

#[derive(Debug, PartialEq, Clone)]
pub struct EnumVariant {
    pub name: Identifier,
    pub payload: Vec<TypeSyntax>,
    pub span: Span,
}

#[derive(Debug, PartialEq, Clone)]
pub enum Pattern {
    Wildcard(Span),
    Binding(Identifier),
    Variant {
        type_name: TypeSyntax,
        variant: Box<Identifier>,
        payload: Vec<Pattern>,
        rest: Option<(usize, Span)>,
        open: Span,
        close: Span,
    },
    Tuple {
        elements: Vec<Pattern>,
        rest: Option<(usize, Span)>,
        open: Span,
        close: Span,
    },
    Array {
        elements: Vec<Pattern>,
        rest: Option<(usize, Span)>,
        open: Span,
        close: Span,
    },
    Struct {
        type_name: TypeSyntax,
        fields: Vec<(Identifier, Pattern)>,
        rest: Option<Span>,
        close: Span,
    },
    Integer {
        minus: Option<Span>,
        token: Token,
        magnitude: IntegerMagnitude,
    },
    IntegerRange {
        first: IntegerPatternLiteral,
        last: IntegerPatternLiteral,
        endpoint: RangeEnd,
    },
    Char {
        value: char,
        span: Span,
    },
    CharRange {
        first: char,
        last: char,
        endpoint: RangeEnd,
        span: Span,
    },
    Float {
        minus: Option<Span>,
        token: Token,
    },
    Bool {
        value: bool,
        span: Span,
    },
    String {
        value: String,
        span: Span,
    },
    Or(Vec<Pattern>),
}

impl Pattern {
    pub fn span(&self) -> Span {
        match self {
            Pattern::Wildcard(span)
            | Pattern::Bool { span, .. }
            | Pattern::String { span, .. }
            | Pattern::Char { span, .. }
            | Pattern::CharRange { span, .. } => *span,
            Pattern::Binding(ident) => ident.token.span,
            Pattern::Variant {
                type_name, close, ..
            }
            | Pattern::Struct {
                type_name, close, ..
            } => Span::new(type_name.span().start, close.end),
            Pattern::Tuple { open, close, .. } | Pattern::Array { open, close, .. } => {
                Span::new(open.start, close.end)
            }
            Pattern::Integer { minus, token, .. } | Pattern::Float { minus, token } => {
                let start = minus.map(|s| s.start).unwrap_or(token.span.start);
                Span::new(start, token.span.end)
            }
            Pattern::IntegerRange { first, last, .. } => {
                let start = first
                    .minus
                    .map(|s| s.start)
                    .unwrap_or(first.token.span.start);
                Span::new(start, last.token.span.end)
            }
            Pattern::Or(alternatives) => {
                let [first, .., last] = alternatives.as_slice() else {
                    unreachable!("an or-pattern has at least two alternatives");
                };
                Span::new(first.span().start, last.span().end)
            }
        }
    }

    pub fn binding_name(&self) -> Option<&Identifier> {
        match self {
            Pattern::Binding(ident) => Some(ident),
            _ => None,
        }
    }

    pub fn collect_binding_identifiers<'a>(&'a self, idents: &mut Vec<&'a Identifier>) {
        match self {
            Pattern::Binding(ident) => idents.push(ident),
            Pattern::Tuple { elements, .. } | Pattern::Array { elements, .. } => {
                for elem in elements {
                    elem.collect_binding_identifiers(idents);
                }
            }
            Pattern::Struct { fields, .. } => {
                for (_, pat) in fields {
                    pat.collect_binding_identifiers(idents);
                }
            }
            Pattern::Variant { payload, .. } => {
                for pat in payload {
                    pat.collect_binding_identifiers(idents);
                }
            }
            Pattern::Or(pats) => {
                if let Some(first) = pats.first() {
                    first.collect_binding_identifiers(idents);
                }
            }
            _ => {}
        }
    }
}

#[derive(Debug, PartialEq, Clone)]
pub struct IntegerPatternLiteral {
    pub minus: Option<Span>,
    pub token: Token,
    pub magnitude: IntegerMagnitude,
}

#[derive(Debug, PartialEq, Clone)]
pub struct MatchArm<B> {
    pub pattern: Pattern,
    pub guard: Option<Box<Expression>>,
    pub body: B,
}

#[derive(Debug, PartialEq, Clone)]
pub struct ExternTypeDecl {
    pub token: Token,
    pub module: ModuleId,
    pub name: Identifier,
    /// 末尾のセミコロンを含む宣言全体の範囲。
    pub span: Span,
}

/// 本体を持たず、C側の固定symbolを参照する関数宣言。
#[derive(Debug, PartialEq, Clone)]
pub struct ExternFunctionDecl {
    pub token: Token,
    pub module: ModuleId,
    pub name: Identifier,
    pub params: Vec<Parameter>,
    pub return_type: Option<TypeSyntax>,
}

/// 構造体定義を表すASTノード
#[derive(Debug, PartialEq, Clone)]
pub struct StructDef {
    /// 'struct' トークン
    pub token: Token,
    /// `#[repr(C)]` 属性の位置（`#` から `]` まで。属性が無ければ `None`）。
    pub repr_c: Option<Span>,
    /// `#[move]` の `#` から `]` までの位置
    pub move_span: Option<Span>,
    pub module: ModuleId,
    /// `pub` の位置（無ければ `None`）。
    pub public: Option<Span>,
    /// 構造体名
    pub name: Identifier,
    pub type_parameters: Vec<Identifier>,
    /// フィールドのリスト
    pub fields: Vec<StructField>,
}

/// 構造体のフィールド定義
#[derive(Debug, PartialEq, Clone)]
pub struct StructField {
    /// フィールド名
    pub name: Identifier,
    /// ソースに書かれた型注釈
    pub field_type: TypeSyntax,
}

/// 関数定義を表すASTノード
#[derive(Debug, PartialEq, Clone)]
pub struct FunctionDef {
    /// 'fn' トークン
    pub token: Token,
    /// 引数なしの `#[export]` 属性の位置（属性が無ければ `None`）。
    pub export: Option<Span>,
    pub callback: Option<Span>,
    pub module: ModuleId,
    pub owner: FunctionOwner,
    /// `pub` の位置（無ければ `None`）。
    pub public: Option<Span>,
    /// 関数名
    pub name: Identifier,
    pub type_parameters: Vec<Identifier>,
    pub bounds: Vec<Vec<TraitRef>>,
    /// パラメータ（引数）のリスト
    pub params: Vec<Parameter>,
    /// 長さの仮引数を本体の変数に置き換えた公開関数で、置き換える前の仮引数の並び。
    pub export_parameters: Option<Vec<Parameter>>,
    /// 戻り値の型注釈（省略時はNone）
    pub return_type: Option<TypeSyntax>,
    /// 関数の本体ブロック
    pub body: BlockStatement,
}

impl FunctionDef {
    /// 利用者が宣言した仮引数の並び。
    pub fn declared_parameters(&self) -> &[Parameter] {
        self.export_parameters.as_deref().unwrap_or(&self.params)
    }

    /// 本体の先頭にある、長さの仮引数から作った変数の宣言の数。
    pub fn length_bindings(&self) -> usize {
        self.declared_parameters().len() - self.params.len()
    }
}

#[derive(Debug, PartialEq, Clone)]
pub struct LengthOf {
    pub target: Identifier,
    pub span: Span,
}

#[derive(Debug, PartialEq, Clone)]
pub struct CallbackData {
    pub target: Identifier,
    pub span: Span,
}

/// 関数のパラメータ定義を表すASTノード
#[derive(Debug, PartialEq, Clone)]
pub struct Parameter {
    /// `mut` キーワードの位置（無ければ `None`）。拒否は意味解析が行う。
    pub mut_span: Option<Span>,
    /// パラメータのパターン
    pub pattern: Pattern,
    /// パラメータの型注釈
    pub param_type: TypeSyntax,
    pub length_of: Option<LengthOf>,
    pub callback_data: Option<CallbackData>,
}

impl Parameter {
    pub fn binding_name(&self) -> Option<&Identifier> {
        self.pattern.binding_name()
    }

    pub fn span(&self) -> Span {
        self.pattern.span()
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Mutability {
    Immutable,
    Mutable,
}

/// ブロックステートメント（`{ ... }`）を表すASTノード
#[derive(Debug, PartialEq, Clone)]
pub struct BlockStatement {
    /// '{' トークン
    pub token: Token,
    /// ブロック内のステートメントのリスト
    pub statements: Vec<Statement>,
    /// 閉じ `}` の位置。
    ///
    /// ブロックで終わる式の範囲を作るために保持します。回復のためブロックが
    /// 閉じられないまま終わることがあるので、その場合は最後に読んだ位置が入ります。
    pub close: Span,
}

#[derive(Debug, PartialEq, Clone)]
pub enum DeferCondition {
    Always,
    OnError,
}

impl DeferCondition {
    pub(crate) fn keyword(&self) -> &'static str {
        match self {
            Self::Always => "defer",
            Self::OnError => "errdefer",
        }
    }
}

#[derive(Debug, PartialEq, Clone)]
pub enum DeferBody {
    Statement(Box<Statement>),
    Block(BlockStatement),
}

#[derive(Debug, PartialEq, Clone)]
pub enum RangeEnd {
    Exclusive,
    Inclusive,
}

#[derive(Debug, PartialEq, Clone)]
pub enum ForEachBinding {
    Identifier(Identifier),
    Pattern(Box<Pattern>),
}

impl ForEachBinding {
    pub(crate) fn iterator_pattern(&self) -> std::borrow::Cow<'_, Pattern> {
        use std::borrow::Cow;
        match self {
            Self::Identifier(name) if name.value == "_" => {
                Cow::Owned(Pattern::Wildcard(name.token.span))
            }
            Self::Identifier(name) => Cow::Owned(Pattern::Binding(name.clone())),
            Self::Pattern(pattern) => Cow::Borrowed(pattern),
        }
    }

    pub(crate) fn legacy_identifier(&self) -> &Identifier {
        match self {
            Self::Identifier(identifier) => identifier,
            Self::Pattern(_) => unreachable!("legacy for-each requires an identifier"),
        }
    }

    pub(crate) fn collect_binding_identifiers<'a>(&'a self, idents: &mut Vec<&'a Identifier>) {
        match self {
            Self::Identifier(identifier) => idents.push(identifier),
            Self::Pattern(pattern) => pattern.collect_binding_identifiers(idents),
        }
    }
}

#[derive(Debug, PartialEq, Clone)]
pub enum ForEachSource {
    Range {
        start: Expression,
        end: Box<Expression>,
        step: Option<Box<Expression>>,
        endpoint: RangeEnd,
    },
    Array {
        expression: Expression,
    },
}

impl ForEachSource {
    pub(crate) fn expressions(&self) -> impl Iterator<Item = &Expression> {
        match self {
            Self::Range {
                start, end, step, ..
            } => [Some(start), Some(end.as_ref()), step.as_deref()],
            Self::Array { expression } => [Some(expression), None, None],
        }
        .into_iter()
        .flatten()
    }
}

#[derive(Debug, PartialEq, Clone)]
pub enum TextSource {
    Substring {
        place: Box<Expression>,
        start: Box<Expression>,
        end: Box<Expression>,
    },
    Utf8 {
        argument: Box<Expression>,
    },
}

impl TextSource {
    pub(crate) fn expressions(&self) -> impl Iterator<Item = &Expression> {
        match self {
            Self::Substring { place, start, end } => [
                Some(place.as_ref()),
                Some(start.as_ref()),
                Some(end.as_ref()),
            ],
            Self::Utf8 { argument } => [Some(argument.as_ref()), None, None],
        }
        .into_iter()
        .flatten()
    }

    pub(crate) fn expressions_mut(&mut self) -> impl Iterator<Item = &mut Expression> {
        match self {
            Self::Substring { place, start, end } => [
                Some(place.as_mut()),
                Some(start.as_mut()),
                Some(end.as_mut()),
            ],
            Self::Utf8 { argument } => [Some(argument.as_mut()), None, None],
        }
        .into_iter()
        .flatten()
    }
}

/// 文 (Statement) を表す列挙型
#[derive(Debug, PartialEq, Clone)]
pub enum Statement {
    BorrowText {
        token: Token,
        name: Identifier,
        source: TextSource,
        success: BlockStatement,
        failure_name: Option<Identifier>,
        failure: BlockStatement,
    },
    Defer {
        token: Token,
        condition: DeferCondition,
        body: DeferBody,
    },
    /// `let` 文（変数宣言）
    Let {
        /// 'let' トークン
        token: Token,
        mutability: Mutability,
        /// 変数名
        name: Identifier,
        /// 初期値の式
        value: Expression,
        /// 型注釈（省略可能な場合がある）
        value_type: Option<TypeSyntax>,
    },
    PatternLet {
        token: Token,
        pattern: Pattern,
        value_type: Option<TypeSyntax>,
        value: Expression,
    },
    LetElse {
        token: Token,
        pattern: Pattern,
        value_type: Option<TypeSyntax>,
        value: Expression,
        else_token: Token,
        alternative: BlockStatement,
    },
    TupleLet {
        token: Token,
        names: Vec<Identifier>,
        value: Expression,
    },
    TupleAssign {
        token: Token,
        names: Vec<Identifier>,
        value: Expression,
    },
    /// `return` 文
    Return {
        /// 'return' トークン
        token: Token,
        /// 戻り値の式（省略時はNone）
        return_value: Option<Expression>,
    },
    /// `while` 文
    While {
        /// 'while' トークン
        token: Token,
        /// 条件式
        condition: Expression,
        /// 本体ブロック
        body: BlockStatement,
    },
    /// `for (initializer; condition; update) { body }` 文
    For {
        token: Token,
        initializer: Option<Box<Statement>>,
        condition: Option<Expression>,
        update: Option<Box<Expression>>,
        body: BlockStatement,
    },
    ForEach {
        token: Token,
        header: Span,
        binding: ForEachBinding,
        source: Box<ForEachSource>,
        body: BlockStatement,
    },
    /// 式文（式単体で文となるもの）
    Expression {
        /// 式の最初のトークン
        token: Token,
        /// 評価される式
        expression: Expression,
    },
    /// `match` 文
    Match {
        token: Token,
        scrutinee: Expression,
        arms: Vec<MatchArm<BlockStatement>>,
        close: Span,
    },
    /// `break;` 文
    Break { token: Token },
    /// `continue;` 文
    Continue { token: Token },
}

#[derive(Debug, PartialEq, Clone)]
pub struct CallTypeArguments {
    pub arguments: Vec<TypeSyntax>,
    pub span: Span,
}

// 前置演算が連なるときに複製と破棄を反復処理できるよう、右辺の所有権を取り出せる形で保持する
pub struct PrefixOperand {
    expression: Option<Box<Expression>>,
    cached_end: AtomicUsize,
}

impl PrefixOperand {
    pub fn new(expression: Expression) -> Self {
        Self {
            expression: Some(Box::new(expression)),
            cached_end: AtomicUsize::new(0),
        }
    }

    pub fn into_inner(mut self) -> Expression {
        *self.expression.take().expect("prefix operand")
    }

    fn end(&self) -> usize {
        let mut operand = self;
        let end = loop {
            let cached = operand.cached_end.load(Relaxed);
            if cached != 0 {
                break cached;
            }
            match operand.as_ref() {
                Expression::Prefix { right, .. } => operand = right,
                expression => break expression.span().end,
            }
        };

        // 不変の木から求めた終端は連鎖全体で同じなので、途中の節でも再利用できる
        let mut operand = self;
        while operand.cached_end.load(Relaxed) == 0 {
            operand.cached_end.store(end, Relaxed);
            let Expression::Prefix { right, .. } = operand.as_ref() else {
                break;
            };
            operand = right;
        }
        end
    }
}

impl std::fmt::Debug for PrefixOperand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.as_ref().fmt(f)
    }
}

impl PartialEq for PrefixOperand {
    fn eq(&self, other: &Self) -> bool {
        self.as_ref() == other.as_ref()
    }
}

impl std::ops::Deref for PrefixOperand {
    type Target = Expression;

    fn deref(&self) -> &Self::Target {
        self.expression.as_deref().expect("prefix operand")
    }
}

impl std::ops::DerefMut for PrefixOperand {
    fn deref_mut(&mut self) -> &mut Self::Target {
        *self.cached_end.get_mut() = 0;
        self.expression.as_deref_mut().expect("prefix operand")
    }
}

impl AsRef<Expression> for PrefixOperand {
    fn as_ref(&self) -> &Expression {
        self
    }
}

impl AsMut<Expression> for PrefixOperand {
    fn as_mut(&mut self) -> &mut Expression {
        self
    }
}

impl Clone for PrefixOperand {
    fn clone(&self) -> Self {
        let mut operand = self.as_ref();
        let mut operators = Vec::new();
        while let Expression::Prefix {
            token,
            operator,
            right,
        } = operand
        {
            operators.push((token, operator));
            operand = right;
        }
        operators
            .into_iter()
            .rev()
            .fold(Self::new(operand.clone()), |right, (token, operator)| {
                Self::new(Expression::Prefix {
                    token: token.clone(),
                    operator: operator.clone(),
                    right,
                })
            })
    }
}

impl Drop for PrefixOperand {
    fn drop(&mut self) {
        let mut operand = self.expression.take();
        while let Some(node) = operand {
            match *node {
                Expression::Prefix { mut right, .. } => operand = right.expression.take(),
                _ => break,
            }
        }
    }
}

/// 式 (Expression) を表す列挙型
#[derive(Debug, PartialEq, Clone)]
pub enum Expression {
    ValueIf {
        token: Token,
        condition: Box<Expression>,
        consequence: Box<Expression>,
        alternative: Box<Expression>,
        close: Span,
    },
    LetIn {
        token: Token,
        name: Identifier,
        value: Box<Expression>,
        delimiter: Span,
        body: Box<Expression>,
    },
    Propagate {
        token: Token,
        operand: Box<Expression>,
        span: Span,
    },
    FunctionLiteral {
        token: Token,
        params: Vec<Parameter>,
        return_type: TypeSyntax,
        body: BlockStatement,
    },
    Constructor {
        type_name: TypeSyntax,
        name_span: Span,
        type_arguments_span: Option<Span>,
        variant: Identifier,
        open: Span,
        arguments: Vec<Expression>,
        close: Span,
    },
    ReferenceArgument {
        token: Token,
        access: ReferenceAccess,
        place: Box<Expression>,
    },
    /// 識別子
    Identifier(Identifier),
    /// import名で修飾した名前（`module.name`）。parserがimport名で確定する。
    QualifiedName {
        module: Identifier,
        name: Identifier,
    },
    TraitFunction {
        trait_ref: TraitRef,
        type_arguments: Vec<TypeSyntax>,
        type_arguments_span: Option<Span>,
        name: Identifier,
        span: Span,
    },
    AssociatedFunction {
        type_declaration: SourceDeclarationId,
        function_declaration: SourceDeclarationId,
        module: Option<Identifier>,
        type_name: Identifier,
        name: Identifier,
    },
    UnitLiteral {
        token: Token,
        close: Token,
    },
    /// 整数リテラル
    IntegerLiteral {
        /// トークン
        token: Token,
        /// 検証済みの非負の数学的な大きさ
        magnitude: IntegerMagnitude,
    },
    /// 浮動小数点リテラル
    FloatLiteral {
        /// トークン
        token: Token,
        /// 浮動小数点値
        value: f64,
        /// 字面に書かれていた接尾辞
        suffix: Option<FloatSuffix>,
    },
    /// 真偽値リテラル
    Boolean {
        /// トークン
        token: Token,
        /// 真偽値
        value: bool,
    },
    /// 文字列リテラル。`value` はエスケープを復号済みのUTF-8テキストです。
    StringLiteral {
        token: Token,
        value: String,
    },
    /// 文字リテラル。`value` は復号済みのUnicodeスカラー値です。
    CharLiteral {
        token: Token,
        value: char,
    },
    /// 構造体リテラル (インスタンス化)
    StructLiteral {
        /// トークン (構造体名に対応するトークン)
        token: Token,
        /// 構造体名
        name: Identifier,
        /// `module.Name { .. }` の `module`（修飾が無ければ `None`）
        module: Option<Identifier>,
        type_arguments: Vec<TypeSyntax>,
        /// フィールド名と値のペア
        fields: Vec<(Identifier, Expression)>,
        /// 閉じ `}` の位置。式全体の範囲を作るために保持します。
        close: Span,
    },
    /// 前置演算子式 (`-x`, `!y` など)
    Prefix {
        /// 演算子トークン
        token: Token,
        /// 演算子文字列
        operator: String,
        /// 被演算子（右辺）
        right: PrefixOperand,
    },
    /// 中置演算子式 (`x + y`, `a == b` など)
    Infix {
        /// 演算子トークン
        token: Token,
        /// 左辺
        left: Box<Expression>,
        /// 演算子文字列
        operator: String,
        /// 右辺
        right: Box<Expression>,
    },
    /// If式 (`if cond { ... } else { ... }`)
    If {
        /// 'if' トークン
        token: Token,
        /// 条件式
        condition: Box<Expression>,
        /// Thenブロック
        consequence: BlockStatement,
        /// Elseブロック (省略可)
        alternative: Option<BlockStatement>,
    },
    /// 関数呼び出し式
    Call {
        /// '(' トークン
        token: Token,
        /// 関数を表す式（通常はIdentifier）
        function: Box<Expression>,
        type_arguments: Option<CallTypeArguments>,
        /// 引数のリスト
        arguments: Vec<Expression>,
        /// 閉じ `)` の位置。式全体の範囲を作るために保持します。
        close: Span,
    },
    MethodCall {
        receiver: Box<Expression>,
        name: Identifier,
        arguments: Vec<Expression>,
        close: Span,
    },
    /// メンバアクセス式 (`point.x`)
    MemberAccess {
        /// '.' トークン
        token: Token,
        /// オブジェクト（左辺）
        object: Box<Expression>,
        /// メンバ名（右辺）
        member: Identifier,
    },
    /// 代入式 (`x = y`, `p.x = 1`)
    Assign {
        /// '=' トークン
        token: Token,
        /// 左辺 (変数名またはメンバアクセス)
        left: Box<Expression>,
        /// 右辺 (代入する値)
        value: Box<Expression>,
    },
    /// 複合代入式 (`x += 1`, `arr[i] <<= 2`)
    CompoundAssign {
        /// 演算子トークン（先頭演算子の位置を保持）
        token: Token,
        /// 複合代入演算子文字列 (`"+="`, `"-="`, `"<<="` 等)
        operator: String,
        /// 代入先の場所
        left: Box<Expression>,
        /// 右辺式
        right: Box<Expression>,
    },
    TupleLiteral {
        token: Token,
        elements: Vec<Expression>,
        close: Span,
    },
    /// 配列リテラル (`[1, 2, 3]`)
    ArrayLiteral {
        /// '[' トークン
        token: Token,
        /// 要素のリスト。`repeat` があるときは、繰り返す値だけを1つ持ちます。
        elements: Vec<Expression>,
        /// `[値; 長さ]` の長さ
        repeat: Option<ArrayLengthSyntax>,
        /// 閉じ `]` の位置。式全体の範囲を作るために保持します。
        close: Span,
    },
    /// 明示変換 (`x as i64`)
    Cast {
        /// `as` トークン
        token: Token,
        /// 変換されるオペランド
        operand: Box<Expression>,
        target: TypeSyntax,
    },
    /// 配列インデックスアクセス (`arr[0]`)
    IndexAccess {
        /// '[' トークン
        token: Token,
        /// 配列を表す式
        array: Box<Expression>,
        /// インデックスを表す式
        index: Box<Expression>,
        /// 閉じ `]` の位置。式全体の範囲を作るために保持します。
        close: Span,
    },
    SliceAccess {
        token: Token,
        array: Box<Expression>,
        start: Box<Expression>,
        range: Span,
        end: Box<Expression>,
        close: Span,
    },
    /// `match` 式
    Match {
        token: Token,
        scrutinee: Box<Expression>,
        arms: Vec<MatchArm<Box<Expression>>>,
        close: Span,
    },
}

impl Expression {
    pub(crate) fn prefix_chain(&self) -> impl Iterator<Item = &Self> {
        std::iter::successors(Some(self), |expression| match expression {
            Self::Prefix { right, .. } => Some(right.as_ref()),
            _ => None,
        })
    }

    /// 要素を並べた配列リテラルの要素。繰り返しリテラルとほかの式では `None` です。
    pub(crate) fn listed_elements(&self) -> Option<&[Self]> {
        match self {
            Self::ArrayLiteral {
                elements,
                repeat: None,
                ..
            } => Some(elements),
            _ => None,
        }
    }

    pub(crate) fn innermost_prefix_operand(&self) -> &Self {
        self.prefix_chain().last().expect("chain contains its root")
    }

    pub(crate) fn call_operands(&self) -> Option<impl Iterator<Item = &Self> + Clone> {
        let (receiver, arguments) = match self {
            Self::Call { arguments, .. } => (None, arguments),
            Self::MethodCall {
                receiver,
                arguments,
                ..
            } => (Some(receiver.as_ref()), arguments),
            _ => return None,
        };
        Some(receiver.into_iter().chain(arguments))
    }

    /// 部分式を含む式全体の範囲を返します。
    ///
    /// 型検査の診断は「初期値の位置」「オペランドの位置」「変換式全体の位置」のように
    /// 任意の式を指します。トークン 1 個の Span では式全体を覆えないため、
    /// 端の部分式から再帰的に合成します。
    pub fn span(&self) -> Span {
        match self {
            Expression::ValueIf { token, close, .. } => Span::new(token.span.start, close.end),
            Expression::LetIn { token, body, .. } => Span::new(token.span.start, body.span().end),
            Expression::Propagate { span, .. } => *span,
            Expression::FunctionLiteral { token, body, .. } => {
                Span::new(token.span.start, body.close.end)
            }
            Expression::Constructor {
                type_name, close, ..
            } => Span::new(type_name.span().start, close.end),
            Expression::Identifier(name) => name.token.span,
            Expression::UnitLiteral { token, close } => Span::new(token.span.start, close.span.end),
            Expression::IntegerLiteral { token, .. }
            | Expression::FloatLiteral { token, .. }
            | Expression::Boolean { token, .. }
            | Expression::StringLiteral { token, .. }
            | Expression::CharLiteral { token, .. } => token.span,
            Expression::StructLiteral {
                name,
                module,
                close,
                ..
            } => {
                let start = module.as_ref().unwrap_or(name).token.span.start;
                Span::new(start, close.end)
            }
            Expression::QualifiedName { module, name } => {
                Span::new(module.token.span.start, name.token.span.end)
            }
            Expression::TraitFunction { span, .. } => *span,
            Expression::AssociatedFunction {
                module,
                type_name,
                name,
                ..
            } => Span::new(
                module.as_ref().unwrap_or(type_name).token.span.start,
                name.token.span.end,
            ),
            Expression::Prefix { token, right, .. } => Span::new(token.span.start, right.end()),
            Expression::ReferenceArgument { token, place, .. } => {
                Span::new(token.span.start, place.span().end)
            }
            Expression::Infix { left, right, .. } => {
                let mut first = left.as_ref();
                while let Expression::Infix { left, .. } = first {
                    first = left;
                }
                let mut last = right.as_ref();
                while let Expression::Infix { right, .. } = last {
                    last = right;
                }
                Span::new(first.span().start, last.span().end)
            }
            Expression::Cast {
                operand, target, ..
            } => Span::new(operand.span().start, target.span().end),
            Expression::Assign { left, value, .. } => {
                Span::new(left.span().start, value.span().end)
            }
            Expression::CompoundAssign { left, right, .. } => {
                Span::new(left.span().start, right.span().end)
            }
            // 呼び出し・添字は後置なので、先頭は左の式、末尾は最後の要素になる。
            // 引数が無い呼び出しは `(` の位置しか手掛かりが無いので、そこで閉じる。
            Expression::Call {
                function, close, ..
            }
            | Expression::MethodCall {
                receiver: function,
                close,
                ..
            } => Span::new(function.span().start, close.end),
            Expression::IndexAccess { array, close, .. }
            | Expression::SliceAccess { array, close, .. } => {
                Span::new(array.span().start, close.end)
            }
            Expression::MemberAccess { object, member, .. } => {
                Self::member_access_span(object, member)
            }
            Expression::TupleLiteral { token, close, .. }
            | Expression::ArrayLiteral { token, close, .. } => {
                Span::new(token.span.start, close.end)
            }
            // 値位置の if を拒否する診断は式全体を指すため、分岐の終端まで含める。
            // else があればそちらが末尾になる。
            Expression::If {
                token,
                consequence,
                alternative,
                ..
            } => {
                let end = alternative
                    .as_ref()
                    .map(|block| block.close.end)
                    .unwrap_or(consequence.close.end);
                Span::new(token.span.start, end)
            }
            Expression::Match { token, close, .. } => Span::new(token.span.start, close.end),
        }
    }

    pub(crate) fn member_access_span(receiver: &Self, name: &Identifier) -> Span {
        Span::new(receiver.span().start, name.token.span.end)
    }
}

/// 識別子を表すASTノード
#[derive(Debug, PartialEq, Clone)]
pub struct Identifier {
    /// トークン
    pub token: Token,
    /// 識別子の名前
    pub value: String,
}

#[cfg(test)]
mod span_tests {
    use super::{Expression, Statement};
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    /// ソース全体を 1 つの式文として parse し、その式の Span を返します。
    fn span_of_only_expression(source: &str) -> (usize, usize) {
        let wrapped = format!("fn main() -> i32 {{ {source}; return 0; }}");
        let mut parser = Parser::new(Lexer::new(wrapped.clone()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let body = &program.functions[0].body.statements;
        let crate::ast::Statement::Expression { expression, .. } = &body[0] else {
            panic!("expected an expression statement");
        };
        let span = expression.span();
        let offset = wrapped.find(source).expect("source must appear once");
        (span.start - offset, span.end - offset)
    }

    #[test]
    fn an_expression_span_covers_the_whole_expression() {
        // 診断が「初期値の位置」「オペランドの位置」を指すには、部分式ではなく
        // 式全体を覆う Span が要る
        for source in [
            "1 + 2",
            "1 + 2 * 3",
            "-1",
            "!true",
            "a.b",
            "f(1, 2)",
            "arr[0]",
            "x = 1",
        ] {
            let (start, end) = span_of_only_expression(source);
            assert_eq!(start, 0, "{source}: start");
            assert_eq!(end, source.len(), "{source}: end");
        }
    }

    #[test]
    fn a_parenthesized_expression_reports_the_span_of_its_inner_expression() {
        // 構文解析は括弧を AST へ残さないので、`(1 + 2)` の式は `1 + 2` そのものになる。
        // 診断が指すのも内側の式で、これは意図した位置である
        let (start, end) = span_of_only_expression("(1 + 2)");
        assert_eq!((start, end), (1, 6));
    }

    #[test]
    fn an_if_expression_span_covers_its_branches() {
        // 値位置の if を拒否する診断は式全体を指す必要がある。条件式で切れると
        // then / else ブロックが範囲から外れる
        let (start, end) = span_of_only_expression("if true { 1; } else { 2; }");
        assert_eq!((start, end), (0, "if true { 1; } else { 2; }".len()));
    }

    #[test]
    fn an_if_expression_without_else_ends_at_its_block() {
        let (start, end) = span_of_only_expression("if true { 1; }");
        assert_eq!((start, end), (0, "if true { 1; }".len()));
    }

    #[test]
    fn a_nested_expression_span_still_covers_its_operands() {
        let (start, end) = span_of_only_expression("f(1) + arr[2] * 3");
        assert_eq!((start, end), (0, "f(1) + arr[2] * 3".len()));
    }

    #[test]
    fn a_prefix_span_follows_changes_to_its_nested_operand() {
        let mut parser = Parser::new(Lexer::new("fn f() { -~value; replacement; }".to_owned()));
        let mut program = parser.parse_program();
        assert!(parser.diagnostics.is_empty());
        let [
            Statement::Expression { expression, .. },
            Statement::Expression {
                expression: replacement,
                ..
            },
        ] = program.functions[0].body.statements.as_mut_slice()
        else {
            panic!("expected the prefix and replacement statements");
        };
        let original = expression.clone();
        let span_before = expression.span();
        assert_ne!(span_before.end, replacement.span().end);
        assert_eq!(*expression, original);
        let Expression::Prefix { right, .. } = expression else {
            panic!("expected a negation");
        };
        let Expression::Prefix { right, .. } = right.as_mut() else {
            panic!("expected a complement");
        };
        *right.as_mut() = replacement.clone();
        assert_eq!(expression.span().start, span_before.start);
        assert_eq!(expression.span().end, replacement.span().end);
    }
}
