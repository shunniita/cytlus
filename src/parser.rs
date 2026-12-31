use crate::ast::{
    BlockStatement, CallTypeArguments, CallbackData, ConstDef, ConstSyntax, DeferBody,
    DeferCondition, Expression, ExternFunctionDecl, ExternTypeDecl, ForEachBinding, ForEachSource,
    FunctionDef, FunctionOwner, Identifier, Import, LengthOf, ModuleId, Mutability, Parameter,
    Pattern, PrefixOperand, Program, RangeEnd, Statement, StructDef, StructField, TraitRef,
};
use crate::diagnostic::{Diagnostic, Span};
use crate::lexer::Lexer;
use crate::token::{LexErrorKind, Token, TokenType};
use crate::types::{ArrayLengthSyntax, TypeSyntax};

mod const_syntax;
mod generic_types;
pub(crate) mod iterator_for;
mod patterns;
mod tagged_unions;
mod traits;

#[cfg(test)]
mod array_literal_tests;
pub(crate) mod associated_paths;
mod borrow_text;
#[cfg(test)]
mod value_if_tests;

const UNSUPPORTED_LET_PATTERN: &str =
    "patterns are not supported in `let`; use a flat list of names";
pub(crate) const IMPLICIT_STD_MODULE: &str = "std";

/// パースを中断した理由。
///
/// 診断を「検出地点で生成し、回復境界で1回だけ保存する」ために、
/// 既に記録済みかどうかを型で区別します。字句として不正なトークンは
/// `Parser::next_token` が読み出し時に記録するため、そこに起因する中断は
/// `Reported` として返し、同じ位置に構文エラーを重ねて出しません。
#[derive(Debug)]
pub enum ParseAbort {
    /// この中断に対応する診断をまだ記録していない
    Unreported(Diagnostic),
    /// 字句チャネルが既に記録済みのトークンに起因する中断
    Reported,
}

/// パース結果。失敗は必ず診断済みか、診断を伴う。
pub type PResult<T> = Result<T, ParseAbort>;

#[derive(Clone, Copy, PartialEq)]
enum Attribute {
    Export,
    Callback,
    ReprC,
    Move,
}

impl Attribute {
    fn spelling(self) -> &'static str {
        match self {
            Attribute::Export => "#[export]",
            Attribute::Callback => "#[callback]",
            Attribute::ReprC => "#[repr(C)]",
            Attribute::Move => "#[move]",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum ParameterAttributes {
    Extern,
    Export,
    Rejected,
}

struct FunctionHeader {
    name: Identifier,
    type_parameters: Vec<Identifier>,
    bounds: Vec<Vec<TraitRef>>,
    params: Vec<Parameter>,
    return_type: Option<TypeSyntax>,
}

/// 演算子の優先順位を定義する列挙型
#[derive(PartialEq, PartialOrd)]
enum Precedence {
    /// 最低順位
    Lowest,
    /// 代入演算 `=` (右結合)
    Assign, // =
    /// 論理和 `||`
    LogicalOr, // ||
    /// 論理積 `&&`
    LogicalAnd, // &&
    /// 等価演算 `==`
    Equals, // ==
    /// 比較演算 `>` or `<`
    LessGreater, // > or <
    /// ビット和 `|`
    BitOr, // |
    /// 排他的ビット和 `^`
    BitXor, // ^
    /// ビット積 `&`
    BitAnd, // &
    /// shift 演算 `<<` or `>>`
    Shift, // << or >>
    /// 加算・減算 `+`
    Sum, // +
    /// 乗算・除算 `*`
    Product, // *
    /// 明示変換 `X as T`
    ///
    /// `Product` の直上・`Prefix` の直下に置くと、Pratt の機構だけで「二項・代入より
    /// 強く、単項・後置より弱い」が成立します。
    Cast, // X as T
    /// 前置演算子 `-X` or `!X` or `~X`
    Prefix, // -X or !X or ~X
    /// 関数呼び出し `myFunction(X)`
    Call, // myFunction(X)
}

enum ExpressionFrame {
    Group {
        opening: Token,
        condition: bool,
    },
    Binary {
        token: Token,
        left: Box<Expression>,
    },
    Prefix(Vec<Token>),
    Call {
        opening: Token,
        function: Box<Expression>,
        arguments: Vec<Expression>,
        condition: bool,
    },
}

/// 構文解析器 (Parser)
/// 字句解析器 (Lexer) からトークンを受け取り、抽象構文木 (AST) を構築します。
#[derive(Clone)]
pub struct Parser {
    /// 字句解析器のインスタンス
    l: Lexer,
    /// 現在のトークン
    cur_token: Token,
    /// 次のトークン（1つ先読み）
    peek_token: Token,
    pending_token: Option<Token>,
    peek_question_diagnostic: Option<usize>,
    /// 蓄積された診断。後置演算として消費した疑問符の暫定診断だけを取り除く。
    /// 記録順は出現順を保証しない（1トークン先読みするため）。整列は `compile` の責務。
    pub diagnostics: Vec<Diagnostic>,
    /// 読み進めたトークン数。前進したかどうかの判定にのみ使う単調増加カウンタ。
    tokens_read: usize,
    /// このファイルの `import` 名。式の `a.b` を修飾付きの名前にするかの判定に使う。
    import_names: Vec<String>,
    /// `if`・`while`の条件を、括弧・添字・実引数・ブロックなどの内側に入らずに読んでいる間だけtrue。
    /// 条件の直後の`名前 {}`は空の本体と区別できないため、ここでは空のstructリテラルとして読まない。
    in_condition: bool,
    in_value_branch: bool,
    const_syntax: Option<ConstSyntax>,
    const_context: bool,
    const_depth: usize,
    in_trait: bool,
    self_type: Option<(TypeSyntax, Vec<Span>)>,
    pub(crate) associated_path_recovery: associated_paths::AssociatedPathRecovery,
    iterator_for: Option<iterator_for::Options>,
}

impl Parser {
    /// 指定された字句解析器を使用する新しい `Parser` インスタンスを生成します。
    pub fn new(l: Lexer) -> Self {
        Self::with_implicit_std(l, true)
    }

    pub(crate) fn new_without_implicit_std(l: Lexer) -> Self {
        Self::with_implicit_std(l, false)
    }

    fn with_implicit_std(l: Lexer, implicit_std: bool) -> Self {
        let dummy = || Token {
            token_type: TokenType::Eof,
            literal: "".to_string(),
            span: Span::new(0, 0),
        };
        let mut p = Self::with_tokens(l, dummy(), dummy(), None);
        if implicit_std {
            p.import_names.push(IMPLICIT_STD_MODULE.to_owned());
        }
        // Read two tokens to setup cur and peek
        p.next_token();
        p.next_token();
        p
    }

    fn with_tokens(
        l: Lexer,
        cur_token: Token,
        peek_token: Token,
        pending_token: Option<Token>,
    ) -> Self {
        Self {
            l,
            cur_token,
            peek_token,
            pending_token,
            peek_question_diagnostic: None,
            diagnostics: vec![],
            tokens_read: 0,
            import_names: vec![],
            in_condition: false,
            in_value_branch: false,
            const_syntax: None,
            const_context: false,
            const_depth: 0,
            in_trait: false,
            self_type: None,
            associated_path_recovery: Default::default(),
            iterator_for: None,
        }
    }

    /// `Lexer` から次のトークンを読み込み、`cur_token` と `peek_token` を更新します。
    ///
    /// 字句エラーの記録もここで行う（診断の字句チャネル）。Lexer から読み出した瞬間に
    /// 1回だけ記録するため、構文解析がそのトークンに到達するか否かに関わらず、
    /// また同期処理で読み飛ばされても、取りこぼしと二重記録の両方が起きない。
    fn next_token(&mut self) {
        self.peek_question_diagnostic = None;
        self.cur_token = self.peek_token.clone();
        self.tokens_read += 1;
        if let Some(token) = self.pending_token.take() {
            self.peek_token = token;
            return;
        }
        self.peek_token = self.l.next_token();

        if self.cur_token_is(&TokenType::Dot) && self.peek_token.is_tuple_index() {
            self.peek_token.token_type = TokenType::TupleIndex;
        }
        if let TokenType::Invalid(kind) = &self.peek_token.token_type {
            let diagnostic = Diagnostic::new(kind.message(), self.peek_token.span);
            if matches!(kind, LexErrorKind::UnknownCharacter('?')) {
                self.peek_question_diagnostic = Some(self.diagnostics.len());
            }
            self.diagnostics.push(diagnostic);
        }
    }

    /// プログラム全体を解析し、`Program` ASTノードを返します。
    ///
    /// トップレベル宣言が回復境界です。宣言の解析が失敗したら診断を1件だけ保存し、
    /// 次の属性・関数・struct・enum・import宣言まで読み飛ばして解析を続けます。
    pub fn parse_program(&mut self) -> Program {
        let mut program = Program {
            const_syntax: None,
            imports: vec![],
            functions: vec![],
            extern_functions: vec![],
            extern_types: vec![],
            structs: vec![],
            enums: vec![],
            traits: vec![],
            impls: vec![],
        };
        let mut seen_declaration = false;

        while !self.cur_token_is(&TokenType::Eof) {
            let tokens_read_before = self.tokens_read;
            let is_import = self.cur_token_is(&TokenType::Import);

            let result = match self.cur_token.token_type {
                TokenType::Import if seen_declaration => {
                    Err(ParseAbort::Unreported(Diagnostic::new(
                        "`import` must come before all other top-level declarations",
                        self.cur_token.span,
                    )))
                }
                TokenType::Import => self.parse_import().map(|i| program.imports.push(i)),
                TokenType::Function => self
                    .parse_function(false)
                    .map(|f| program.functions.push(f)),
                TokenType::Hash => self.parse_attributed_item(&mut program),
                TokenType::Ident(_) if self.is_trait_start() => {
                    self.parse_trait(None).map(|t| program.traits.push(t))
                }
                TokenType::Ident(_) if self.is_impl_start() => {
                    self.parse_impl(&mut program, self.cur_token.span.start)
                }
                // `pub` は予約語にせず、トップレベルの先頭でだけ字面を照合する。
                TokenType::Ident(_) if self.cur_token.literal == "pub" || self.is_const_start() => {
                    self.parse_attributed_item(&mut program)
                }
                TokenType::Extern => self.parse_extern_declaration(&mut program),
                TokenType::Struct => self
                    .parse_struct_definition()
                    .map(|s| program.structs.push(s)),
                TokenType::Enum => self.parse_enum_definition().map(|e| program.enums.push(e)),
                TokenType::Invalid(_) => Err(ParseAbort::Reported),
                _ => Err(ParseAbort::Unreported(Diagnostic::new(
                    format!(
                        "expected `fn`, `extern`, `struct` or an attribute at top level, found {}",
                        describe(&self.cur_token)
                    ),
                    self.cur_token.span,
                ))),
            };
            seen_declaration |= !is_import;

            match result {
                Ok(()) => {
                    if self.tokens_read == tokens_read_before {
                        // 1トークンも進まなかった場合のみ強制前進させ、無限ループを防ぐ
                        self.next_token();
                    }
                }
                Err(abort) => {
                    self.record(abort);
                    if self.tokens_read == tokens_read_before {
                        self.advance_failed_declaration_start();
                    }
                    if is_import {
                        self.synchronize_import();
                    } else {
                        self.synchronize();
                    }
                }
            }
        }

        program.const_syntax = self.const_syntax.take();
        program
    }

    /// 中断理由を診断一覧へ反映します。構文チャネルの保存点はここだけです。
    fn record(&mut self, abort: ParseAbort) {
        if let ParseAbort::Unreported(diagnostic) = abort {
            self.diagnostics.push(diagnostic);
        }
    }

    /// 宣言の先頭から進めなかった場合に、同期前の前進を保証します。
    /// prefixを消費済みの属性付き宣言・extern headerでも同じ回復規則を使います。
    fn advance_failed_declaration_start(&mut self) {
        if self.cur_token.literal == "pub" && self.at_trait_declaration_start() {
            self.next_token();
        }
        let is_import = self.cur_token_is(&TokenType::Import);
        let keyword_name = matches!(
            self.cur_token.token_type,
            TokenType::Function | TokenType::Struct | TokenType::Enum | TokenType::Import
        ) && matches!(
            self.peek_token.token_type,
            TokenType::Function
                | TokenType::Extern
                | TokenType::Struct
                | TokenType::Enum
                | TokenType::Import
        );
        // 失敗した宣言自身を同期点と誤認しないよう、同期前に進めます。
        self.next_token();
        if keyword_name
            && if is_import {
                self.peek_token_is(&TokenType::Semicolon)
            } else {
                matches!(
                    self.peek_token.token_type,
                    TokenType::LParen | TokenType::LBrace
                )
            }
        {
            // `fn fn()`・`struct fn {}`・`import fn;`等の名前を再解析しません。
            // `fn fn ok()`のようにkeywordから独立した宣言が続く場合は残します。
            self.next_token();
        }
    }

    /// 次のトップレベル宣言まで読み飛ばします。
    ///
    /// 1つの構文エラーから連鎖する二次エラーを抑えるための同期処理です。
    /// 呼び出された時点で既に属性・関数・struct・enum・import宣言の上にいる場合は、それ自体を
    /// 同期点として消費せずに返します。そうしないと、直前の解析がその宣言の
    /// 先頭で（0トークン先読みの位置で）失敗しただけの場合に、後続宣言ごと
    /// 読み飛ばしてしまいます。前進の保証はこの関数ではなく、トップレベル・
    /// 属性付き宣言・extern headerの各回復経路が `tokens_read` の変化で判定し、
    /// 必要なら `advance_failed_declaration_start` で同期前に進めます。
    fn synchronize(&mut self) {
        while !self.cur_token_is(&TokenType::Eof) && !self.at_declaration_start() {
            self.next_token();
        }
    }

    fn at_declaration_start(&self) -> bool {
        matches!(
            self.cur_token.token_type,
            TokenType::Hash
                | TokenType::Function
                | TokenType::Extern
                | TokenType::Struct
                | TokenType::Enum
                | TokenType::Import
        ) || self.is_const_start()
            || self.at_trait_declaration_start()
            || (matches!(self.cur_token.token_type, TokenType::Ident(_))
                && self.cur_token.literal == "pub"
                && (matches!(
                    self.peek_token.token_type,
                    TokenType::Function | TokenType::Struct | TokenType::Enum
                ) || self.peek_token.literal == "const"))
    }

    /// 不正なimportに含まれるkeywordを後続宣言の先頭と取り違えないようにします。
    fn synchronize_import(&mut self) {
        let mut after_path_separator = false;
        while !matches!(
            self.cur_token.token_type,
            TokenType::Eof | TokenType::Semicolon
        ) {
            let keyword_fragment = matches!(
                self.cur_token.token_type,
                TokenType::Function
                    | TokenType::Extern
                    | TokenType::Struct
                    | TokenType::Enum
                    | TokenType::Import
            ) && match self.peek_token.token_type {
                TokenType::Semicolon => true,
                TokenType::LParen | TokenType::LBrace => after_path_separator,
                _ => false,
            };
            if self.at_declaration_start() && !keyword_fragment {
                return;
            }
            after_path_separator = matches!(
                self.cur_token.token_type,
                TokenType::Dot | TokenType::ColonColon
            );
            self.next_token();
        }
        if self.cur_token_is(&TokenType::Semicolon) {
            self.next_token();
        }
    }

    /// `import <name>;` を解析します。成功時は `;` の次のトークンが cur になります。
    fn parse_import(&mut self) -> PResult<Import> {
        self.expect_peek(
            TokenType::Ident(String::new()),
            "a module name after `import`",
        )?;
        let name = Identifier {
            token: self.cur_token.clone(),
            value: self.cur_token.literal.clone(),
        };
        self.expect_peek(TokenType::Semicolon, "`;` after the import")?;
        self.next_token();
        self.import_names.push(name.value.clone());
        Ok(Import {
            name,
            module: ModuleId(0),
            target_module: ModuleId(0),
        })
    }

    /// 関数定義を解析します。
    ///
    /// # 構文
    /// `fn <name>(<params>) -> <return_type> { <body> }`
    fn parse_function(&mut self, is_export: bool) -> PResult<FunctionDef> {
        let token = self.cur_token.clone();
        let FunctionHeader {
            name,
            type_parameters,
            bounds,
            params,
            return_type,
        } = self.parse_function_header(
            true,
            !is_export,
            if is_export {
                ParameterAttributes::Export
            } else {
                ParameterAttributes::Rejected
            },
        )?;

        self.expect_peek(TokenType::LBrace, "`{` to start the function body")?;
        self.record_type_function_header(token.span, &name);
        let body = self.parse_block_statement()?;

        Ok(FunctionDef {
            token,
            export: None,
            callback: None,
            module: ModuleId(0),
            owner: FunctionOwner::TopLevel,
            public: None,
            name,
            type_parameters,
            bounds,
            params,
            export_parameters: None,
            return_type,
            body,
        })
    }

    /// `#[...]` の列を読み、後続の宣言の種類で対象を判定します。
    fn parse_attributed_item(&mut self, program: &mut Program) -> PResult<()> {
        let declaration_start = self.cur_token.span.start;
        let mut attributes: Vec<(Attribute, Span, Span)> = vec![];
        let mut duplicate = false;
        while self.cur_token_is(&TokenType::Hash) {
            let hash = self.cur_token.span;
            let (kind, span) = self.parse_attribute()?;
            if attributes.iter().any(|(seen, _, _)| *seen == kind) {
                self.diagnostics.push(Diagnostic::new(
                    format!("duplicate `{}` attribute", kind.spelling()),
                    hash,
                ));
                duplicate = true;
            }
            attributes.push((kind, span, hash));
        }
        if duplicate {
            return Err(ParseAbort::Reported);
        }

        let public = self.consume_pub()?;
        if self.is_trait_start() || self.is_impl_start() {
            for (_, _, hash) in attributes {
                if !self.diagnostics.iter().any(|d| d.span == hash) {
                    self.diagnostics.push(Diagnostic::new(
                        "attributes are not allowed on trait or impl declarations",
                        hash,
                    ));
                }
            }
            if self.is_trait_start() {
                return self.parse_trait(public).map(|t| program.traits.push(t));
            }
            if let Some(span) = public {
                self.diagnostics
                    .push(Diagnostic::new("`pub` is not allowed before `impl`", span));
            }
            return self.parse_impl(program, declaration_start);
        }
        let const_token = if self.is_const_start() {
            let token = self.cur_token.clone();
            self.next_token();
            Some(token)
        } else {
            None
        };
        let is_fn = self.cur_token_is(&TokenType::Function);
        let is_struct = self.cur_token_is(&TokenType::Struct);
        let is_enum = self.cur_token_is(&TokenType::Enum);
        // 内側の構文エラーで同期した属性列には、属性対象の派生診断を重ねない
        let recovering_move = attributes
            .iter()
            .any(|(kind, _, _)| *kind == Attribute::Move)
            && attributes
                .iter()
                .any(|(_, _, hash)| self.diagnostics.iter().any(|d| d.span == *hash));
        let misplaced = attributes.iter().find(|(kind, _, _)| match kind {
            Attribute::Export | Attribute::Callback => !is_fn,
            Attribute::ReprC => !is_struct,
            Attribute::Move => !is_struct && !is_enum,
        });
        if let Some((kind, _, hash)) = misplaced {
            if recovering_move {
                return Err(ParseAbort::Reported);
            }
            let target = match kind {
                Attribute::Export | Attribute::Callback => "function",
                Attribute::ReprC => "struct",
                Attribute::Move => "struct",
            };
            return Err(ParseAbort::Unreported(Diagnostic::new(
                format!(
                    "`{}` is only allowed before a top-level {target} definition",
                    kind.spelling()
                ),
                *hash,
            )));
        }

        if attributes
            .iter()
            .any(|(kind, _, _)| *kind == Attribute::Export)
            && attributes
                .iter()
                .any(|(kind, _, _)| *kind == Attribute::Callback)
        {
            return Err(ParseAbort::Unreported(Diagnostic::new(
                "`#[callback]` cannot be combined with `#[export]`",
                attributes[1].2,
            )));
        }

        let attribute_span = |wanted: Attribute| {
            attributes
                .iter()
                .find(|(kind, _, _)| *kind == wanted)
                .map(|(_, span, _)| *span)
        };
        // 属性が既にtokenを消費しているため、parse_program 側の前進保証は働かない。
        let body_start = self.tokens_read;
        let saved_context = self.const_context;
        self.const_context |= const_token.is_some();
        let item = if const_token.is_some() && !is_fn {
            self.parse_const_definition(const_token.clone().unwrap(), public)
                .map(|c| self.const_syntax.get_or_insert_default().constants.push(c))
        } else if is_fn {
            let is_export = attributes
                .iter()
                .any(|(kind, _, _)| *kind == Attribute::Export);
            self.parse_function(is_export).map(|mut function| {
                function.export = attribute_span(Attribute::Export);
                function.callback = attribute_span(Attribute::Callback);
                function.public = public;
                if let Some(token) = &const_token {
                    let span = function.name.token.span;
                    self.const_syntax
                        .get_or_insert_default()
                        .const_functions
                        .insert((span.start, span.end), token.span);
                }
                program.functions.push(function);
            })
        } else if is_enum {
            self.parse_enum_definition().map(|mut definition| {
                definition.move_span = attribute_span(Attribute::Move);
                definition.public = public;
                program.enums.push(definition);
            })
        } else {
            self.parse_struct_definition().map(|mut definition| {
                definition.repr_c = attribute_span(Attribute::ReprC);
                definition.move_span = attribute_span(Attribute::Move);
                definition.public = public;
                program.structs.push(definition);
            })
        };
        self.const_context = saved_context;
        if item.is_err() && self.tokens_read == body_start {
            self.advance_failed_declaration_start();
        }
        // 回復時に読んだstructの後も、失敗した外側宣言から次の独立宣言まで同期する
        if item.is_ok() && recovering_move {
            self.synchronize();
        }
        item
    }

    /// 属性列の後に `pub` があれば読み、位置を返します。`fn` / `struct` / `enum` 以外が続けば、
    /// `pub` の位置に1件だけ診断します（続くトークンは次の宣言として回復に任せる）。
    fn consume_pub(&mut self) -> PResult<Option<Span>> {
        if !(matches!(self.cur_token.token_type, TokenType::Ident(_))
            && self.cur_token.literal == "pub")
        {
            return Ok(None);
        }
        let span = self.cur_token.span;
        self.next_token();
        if self.cur_token_is(&TokenType::Function)
            || self.cur_token_is(&TokenType::Struct)
            || self.cur_token_is(&TokenType::Enum)
            || self.is_const_start()
            || self.is_trait_start()
            || self.is_impl_start()
        {
            return Ok(Some(span));
        }
        let (message, at) = match self.cur_token.token_type {
            TokenType::Hash => ("`pub` must come after the attributes", span),
            TokenType::Extern => ("`pub` is not allowed before `extern`", span),
            TokenType::Ident(_) if self.cur_token.literal == "pub" => {
                ("duplicate `pub`", self.cur_token.span)
            }
            _ => ("`pub` must be followed by `fn` or `struct`", span),
        };
        Err(ParseAbort::Unreported(Diagnostic::new(message, at)))
    }

    /// 1つの `#[...]` を読み、種類と `#` から `]` までの位置を返します。
    fn parse_attribute(&mut self) -> PResult<(Attribute, Span)> {
        let start = self.cur_token.span;
        self.expect_peek(TokenType::LBracket, "`[` after `#`")?;
        self.expect_peek(TokenType::Ident(String::new()), "an attribute name")?;
        let kind = match self.cur_token.literal.as_str() {
            "export" => Attribute::Export,
            "callback" => Attribute::Callback,
            "repr" => Attribute::ReprC,
            "move" => Attribute::Move,
            other => {
                return Err(ParseAbort::Unreported(Diagnostic::new(
                    format!("unsupported attribute `{other}`"),
                    self.cur_token.span,
                )));
            }
        };
        if kind == Attribute::ReprC {
            self.expect_peek(TokenType::LParen, "`(` after `repr`")?;
            // `C` は予約語にせず、この位置だけで字面を照合する。
            self.expect_peek(TokenType::Ident(String::new()), "`C` in `repr(C)`")?;
            if self.cur_token.literal != "C" {
                return Err(ParseAbort::Unreported(Diagnostic::new(
                    format!(
                        "expected `C` in `repr(C)`, found {}",
                        describe(&self.cur_token)
                    ),
                    self.cur_token.span,
                )));
            }
            self.expect_peek(TokenType::RParen, "`)` after `repr(C`")?;
        }
        self.expect_peek(
            TokenType::RBracket,
            match kind {
                Attribute::Export => "`]` after `export` (no arguments or value)",
                Attribute::Callback => "`]` after `callback` (no arguments or value)",
                Attribute::ReprC => "`]` after `repr(C)`",
                Attribute::Move => "`]` after `move` (no arguments or value)",
            },
        )?;
        let span = Span::new(start.start, self.cur_token.span.end);
        self.next_token();
        Ok((kind, span))
    }

    fn parse_extern_declaration(&mut self, program: &mut Program) -> PResult<()> {
        let token = self.cur_token.clone();
        if let Err(abort) = self.expect_peek(
            TokenType::String("C".to_string()),
            "the ABI string `\"C\"` after `extern`",
        ) {
            if matches!(self.peek_token.token_type, TokenType::String(_)) {
                self.next_token();
            }
            // 不正なextern自身のfnを、後続の独立した宣言と誤認しない。
            if self.peek_token_is(&TokenType::Function) {
                self.next_token();
                self.next_token();
            }
            return Err(abort);
        }
        if self.peek_token.literal == "type"
            && matches!(self.peek_token.token_type, TokenType::Ident(_))
        {
            self.next_token();
            self.expect_peek(TokenType::Ident(String::new()), "an external type name")?;
            let name = Identifier {
                token: self.cur_token.clone(),
                value: self.cur_token.literal.clone(),
            };
            self.expect_peek(
                TokenType::Semicolon,
                "`;` after an external type declaration",
            )?;
            let span = Span::new(token.span.start, self.cur_token.span.end);
            self.next_token();
            program.extern_types.push(ExternTypeDecl {
                token,
                module: ModuleId(0),
                name,
                span,
            });
            return Ok(());
        }
        self.parse_extern_function(token)
            .map(|f| program.extern_functions.push(f))
    }

    fn parse_extern_function(&mut self, token: Token) -> PResult<ExternFunctionDecl> {
        self.expect_peek(TokenType::Function, "`fn` after the external ABI")?;
        let header_start = self.tokens_read;
        let header = self.parse_function_header(false, false, ParameterAttributes::Extern);
        if header.is_err() && self.tokens_read == header_start {
            self.advance_failed_declaration_start();
        }
        let FunctionHeader {
            name,
            params,
            return_type,
            ..
        } = header?;
        self.expect_peek(
            TokenType::Semicolon,
            "`;` after an external function declaration (no body)",
        )?;
        self.next_token();
        Ok(ExternFunctionDecl {
            token,
            module: ModuleId(0),
            name,
            params,
            return_type,
        })
    }

    fn parse_function_header(
        &mut self,
        allow_type_parameters: bool,
        allow_patterns: bool,
        attributes: ParameterAttributes,
    ) -> PResult<FunctionHeader> {
        self.expect_peek(TokenType::Ident("".to_string()), "a function name")?;
        let name_token = self.cur_token.clone();
        let name = Identifier {
            token: name_token.clone(),
            value: name_token.literal,
        };

        if !allow_type_parameters && self.peek_token_is(&TokenType::Lt) {
            return Err(ParseAbort::Unreported(Diagnostic::new(
                "external functions cannot declare type parameters",
                self.peek_token.span,
            )));
        }
        let (type_parameters, bounds) = self.parse_type_parameters(true)?;
        self.expect_peek(TokenType::LParen, "`(` after the function name")?;

        let params = self.parse_function_params(allow_patterns, attributes)?;

        // Return type `-> type`
        let mut return_type = None;
        if self.peek_token_is(&TokenType::Arrow) {
            self.next_token(); // consume ->
            return_type = Some(self.parse_type_syntax("a return type after `->`")?);
        }

        Ok(FunctionHeader {
            name,
            type_parameters,
            bounds,
            params,
            return_type,
        })
    }

    /// 構造体定義を解析します。
    ///
    /// # 構文
    /// `struct <name> { <field>: <type>, ... }`
    fn parse_struct_definition(&mut self) -> PResult<StructDef> {
        let token = self.cur_token.clone();

        self.expect_peek(TokenType::Ident("".to_string()), "a struct name")?;
        let name_token = self.cur_token.clone();
        let name = Identifier {
            token: name_token.clone(),
            value: name_token.literal,
        };

        let (type_parameters, _) = self.parse_type_parameters(false)?;
        self.expect_peek(TokenType::LBrace, "`{` after the struct name")?;

        let mut fields = vec![];

        if !self.peek_token_is(&TokenType::RBrace) {
            self.expect_peek(TokenType::Ident("".to_string()), "a field name")?;

            loop {
                let field_name_tok = self.cur_token.clone();
                let field_name = Identifier {
                    token: field_name_tok.clone(),
                    value: field_name_tok.literal,
                };

                self.expect_peek(TokenType::Colon, "`:` after the field name")?;

                let field_type = self.parse_type_syntax("a field type")?;

                fields.push(StructField {
                    name: field_name,
                    field_type,
                });

                if self.peek_token_is(&TokenType::Comma) {
                    self.next_token();
                    if self.peek_token_is(&TokenType::RBrace) {
                        self.next_token(); // consume }
                        break;
                    }
                    self.expect_peek(TokenType::Ident("".to_string()), "a field name")?;
                } else {
                    self.expect_peek(TokenType::RBrace, "`,` or `}` after the field definition")?;
                    break;
                }
            }
        } else {
            self.next_token(); // consume empty braces
        }

        // Consume the RBrace and move to the next token
        if self.cur_token_is(&TokenType::RBrace) {
            self.next_token();
        }

        Ok(StructDef {
            token,
            repr_c: None,
            move_span: None,
            module: ModuleId(0),
            public: None,
            name,
            type_parameters,
            fields,
        })
    }

    fn expect_parameter_name(&mut self) -> PResult<()> {
        if self.peek_token_is(&TokenType::DotDot) {
            let start = self.peek_token.span.start;
            return Err(ParseAbort::Unreported(Diagnostic::new(
                "expected a parameter name, found `.`",
                Span::new(start, start + 1),
            )));
        }
        self.expect_binding_name(
            "a parameter name",
            "patterns are not supported in function parameters",
        )
    }

    fn parse_parameter_attribute(&mut self) -> PResult<(String, Option<Vec<Identifier>>, Span)> {
        let start = self.cur_token.span.start;
        self.expect_peek(TokenType::LBracket, "`[` after `#`")?;
        self.expect_peek(TokenType::Ident(String::new()), "an attribute name")?;
        let name = self.cur_token.literal.clone();
        let arguments = if self.peek_token_is(&TokenType::LParen) {
            self.next_token();
            let mut arguments = Vec::new();
            if !self.peek_token_is(&TokenType::RParen) {
                loop {
                    self.expect_peek(TokenType::Ident(String::new()), "a parameter name")?;
                    arguments.push(Identifier {
                        token: self.cur_token.clone(),
                        value: self.cur_token.literal.clone(),
                    });
                    if !self.peek_token_is(&TokenType::Comma) {
                        break;
                    }
                    self.next_token();
                }
            }
            self.expect_peek(
                TokenType::RParen,
                "`)` after the parameter attribute arguments",
            )?;
            Some(arguments)
        } else {
            None
        };
        self.expect_peek(TokenType::RBracket, "`]` after the parameter attribute")?;
        Ok((name, arguments, Span::new(start, self.cur_token.span.end)))
    }

    fn parse_parameter_attributes(
        &mut self,
        attributes: ParameterAttributes,
    ) -> PResult<(Option<LengthOf>, Option<CallbackData>)> {
        let mut length_of = None;
        let mut callback_data = None;
        let mut saw_length_of = false;
        let mut saw_callback_data = false;
        while self.peek_token_is(&TokenType::Hash) {
            self.next_token();
            let (name, arguments, span) = self.parse_parameter_attribute()?;
            let message = if attributes == ParameterAttributes::Rejected {
                "parameter attributes are only allowed in `extern \"C\"` function declarations, and `#[length_of]` also in `#[export]` functions"
                    .into()
            } else if attributes == ParameterAttributes::Export && name == "callback_data" {
                "`#[callback_data]` is only allowed in `extern \"C\"` function declarations".into()
            } else if name != "length_of" && name != "callback_data" {
                format!("unsupported parameter attribute `{name}`")
            } else if std::mem::replace(
                if name == "length_of" {
                    &mut saw_length_of
                } else {
                    &mut saw_callback_data
                },
                true,
            ) {
                format!("duplicate `#[{name}]` attribute")
            } else if saw_length_of && saw_callback_data {
                "`#[callback_data]` cannot be combined with `#[length_of]`".into()
            } else if let Some(mut names) = arguments
                && names.len() == 1
            {
                if name == "length_of" {
                    length_of = names.pop().map(|target| LengthOf { target, span });
                } else {
                    callback_data = names.pop().map(|target| CallbackData { target, span });
                }
                continue;
            } else {
                format!("`#[{name}]` takes exactly one parameter name")
            };
            self.diagnostics.push(Diagnostic::new(message, span));
        }
        Ok((length_of, callback_data))
    }

    /// 関数のパラメータリストを解析します。
    ///
    /// # 構文
    /// `([mut] x: i32, [mut] y: f64)`
    fn parse_function_params(
        &mut self,
        allow_patterns: bool,
        attributes: ParameterAttributes,
    ) -> PResult<Vec<Parameter>> {
        let mut params = vec![];

        if self.peek_token_is(&TokenType::RParen) {
            self.next_token();
            return Ok(params);
        }

        loop {
            let (length_of, callback_data) = self.parse_parameter_attributes(attributes)?;
            let mut_span = self.consume_optional_mut();
            let is_single_ident = if mut_span.is_some() || !allow_patterns {
                true
            } else if matches!(self.peek_token.token_type, TokenType::Ident(_)) {
                let next = self.lookahead_after_peek().next_token();
                !matches!(
                    next.token_type,
                    TokenType::LParen
                        | TokenType::ColonColon
                        | TokenType::LBrace
                        | TokenType::BitOr
                        | TokenType::Or
                        | TokenType::Dot
                )
            } else {
                !self.can_start_pattern(&self.peek_token.token_type)
            };

            let pattern = if is_single_ident {
                self.expect_parameter_name()?;
                let name_tok = self.cur_token.clone();
                let name = Identifier {
                    token: name_tok.clone(),
                    value: name_tok.literal,
                };
                Pattern::Binding(name)
            } else {
                self.next_token();
                self.parse_match_pattern()?
            };

            self.expect_peek(TokenType::Colon, "`:` after the parameter name")?;

            let param_type = self.parse_type_syntax("a parameter type")?;

            params.push(Parameter {
                mut_span,
                pattern,
                param_type,
                length_of,
                callback_data,
            });

            if self.peek_token_is(&TokenType::Comma) {
                self.next_token();
            } else {
                break;
            }
        }

        self.expect_peek(TokenType::RParen, "`)` after the parameter list")?;

        Ok(params)
    }

    /// ブロックステートメント `{ ... }` を解析します。
    ///
    /// `RBrace` でのみ正常終了する。`Eof` または次のトップレベル宣言の開始
    /// (属性・関数・struct・enum宣言) に達した場合は未閉鎖ブロックとして中断する。
    /// ブロックを読み、閉じ `}` の次まで進めます。
    ///
    /// 文の位置でブロックを読む呼び手のための入口です。ブロックで終わる文の直後に
    /// 次の文が続くので、ここで `}` を消費しておきます。
    fn parse_block_statement(&mut self) -> PResult<BlockStatement> {
        let block = self.parse_block()?;
        self.next_token();
        Ok(block)
    }

    /// ブロックを読み、閉じ `}` の上で止まります。
    fn parse_block(&mut self) -> PResult<BlockStatement> {
        self.with_const_depth(|parser| parser.parse_block_inner())
    }

    fn parse_block_inner(&mut self) -> PResult<BlockStatement> {
        let saved = std::mem::replace(&mut self.in_condition, false);
        let saved_branch = std::mem::replace(&mut self.in_value_branch, false);
        let block = self.parse_block_contents();
        self.in_value_branch = saved_branch;
        self.in_condition = saved;
        block
    }

    fn parse_condition(&mut self) -> PResult<Expression> {
        self.parse_expression_in(true)
    }

    fn parse_enclosed_expression(&mut self) -> PResult<Expression> {
        self.parse_expression_in(false)
    }

    fn parse_expression_in(&mut self, in_condition: bool) -> PResult<Expression> {
        let saved = std::mem::replace(&mut self.in_condition, in_condition);
        let expression = self.parse_expression(Precedence::Lowest);
        self.in_condition = saved;
        expression
    }

    fn parse_block_contents(&mut self) -> PResult<BlockStatement> {
        let token = self.cur_token.clone(); // {
        let mut statements = vec![];

        self.next_token(); // Move past {

        while !self.cur_token_is(&TokenType::RBrace)
            && !self.cur_token_is(&TokenType::Eof)
            && !self.cur_token_is(&TokenType::Hash)
            && !(self.cur_token_is(&TokenType::Function) && !self.peek_token_is(&TokenType::LParen))
            && !(self.is_const_start()
                && (self.peek_token_is(&TokenType::Function)
                    || self.peek_token_is(&TokenType::Ident(String::new()))))
            && !self.cur_token_is(&TokenType::Extern)
            && !self.cur_token_is(&TokenType::Struct)
            && !(self.cur_token_is(&TokenType::Enum)
                && self.peek_token_is(&TokenType::Ident(String::new())))
        {
            let tokens_read_before = self.tokens_read;

            statements.push(self.parse_statement()?);

            // ブロックで終わる文 (if/while/for) は parse_block_statement が既に RBrace を
            // 消費して前進しているため、セミコロンの場合だけ明示的に進める。
            if self.cur_token_is(&TokenType::Semicolon) {
                self.next_token();
            } else if self.tokens_read == tokens_read_before {
                // 1トークンも進まなかった場合のみ強制前進させ、無限ループを防ぐ。
                // トークン種の比較で判定すると、同種の文が連続したとき
                // (例: if 文の直後に if 文) に誤って次の文の先頭を捨ててしまう。
                self.next_token();
            }
        }

        if !self.cur_token_is(&TokenType::RBrace) {
            // Eof またはトップレベル宣言開始で抜けた。宣言開始トークンを消費すると
            // 呼び出し元の同期処理がそのトークンを再認識できなくなるため、ここでは進めない。
            return Err(ParseAbort::Unreported(Diagnostic::new(
                format!(
                    "expected `}}` to close the block, found {}",
                    describe(&self.cur_token)
                ),
                if self.cur_token_is(&TokenType::Hash) {
                    self.cur_token.span
                } else {
                    token.span
                },
            )));
        }

        // cur_token は `}` のまま返す。式としての `if` は前置構文解析の規約
        // （式の最後のトークンで止まる）に従う必要があり、ここで進めるとその規約が壊れる。
        // 文としてブロックを読む呼び手は `parse_block_statement` を使う。
        let close = self.cur_token.span;

        Ok(BlockStatement {
            token,
            statements,
            close,
        })
    }

    /// 文 (Statement) を解析します。
    fn parse_statement(&mut self) -> PResult<Statement> {
        self.with_const_depth(|parser| parser.parse_statement_inner())
    }

    fn parse_statement_inner(&mut self) -> PResult<Statement> {
        match self.cur_token.token_type {
            TokenType::Let => self.parse_statement_let(),
            TokenType::Return => self.parse_return_statement(),
            TokenType::Ident(ref name)
                if name == "break" && self.peek_token_is(&TokenType::Semicolon) =>
            {
                self.parse_break_statement()
            }
            TokenType::Ident(ref name)
                if name == "continue" && self.peek_token_is(&TokenType::Semicolon) =>
            {
                self.parse_continue_statement()
            }
            TokenType::While => self.parse_while_statement(),
            TokenType::For => self.parse_for_statement(),
            TokenType::If => self.parse_if_statement(),
            TokenType::Defer | TokenType::Errdefer => self.parse_defer_statement(),
            _ if self.is_statement_match_start() => self.parse_match_statement(),
            _ => self.parse_block_expression_statement(),
        }
    }

    fn parse_block_expression_statement(&mut self) -> PResult<Statement> {
        let statement = self.parse_expression_statement()?;
        match statement {
            Statement::Expression {
                token,
                expression:
                    Expression::Assign {
                        token: assign_token,
                        left,
                        value,
                    },
            } => match *left {
                Expression::TupleLiteral { elements, .. } => {
                    let names = elements
                        .into_iter()
                        .map(|element| match element {
                            Expression::Identifier(name) => Ok(name),
                            element => Err(ParseAbort::Unreported(Diagnostic::new(
                                "expected a variable name in tuple assignment",
                                element.span(),
                            ))),
                        })
                        .collect::<PResult<Vec<_>>>()?;
                    Ok(Statement::TupleAssign {
                        token,
                        names,
                        value: *value,
                    })
                }
                left => Ok(Statement::Expression {
                    token,
                    expression: Expression::Assign {
                        token: assign_token,
                        left: Box::new(left),
                        value,
                    },
                }),
            },
            statement => Ok(statement),
        }
    }

    fn parse_defer_statement(&mut self) -> PResult<Statement> {
        let token = self.cur_token.clone();
        let condition = if token.token_type == TokenType::Errdefer {
            DeferCondition::OnError
        } else {
            DeferCondition::Always
        };
        self.next_token();
        let body = match self.cur_token.token_type {
            TokenType::LBrace => DeferBody::Block(self.parse_block_statement()?),
            TokenType::If => DeferBody::Statement(Box::new(self.parse_if_statement()?)),
            _ if self.is_statement_match_start() => {
                DeferBody::Statement(Box::new(self.parse_match_statement()?))
            }
            TokenType::Ident(ref name)
                if name == "break" && self.peek_token_is(&TokenType::Semicolon) =>
            {
                DeferBody::Statement(Box::new(self.parse_break_statement()?))
            }
            TokenType::Ident(ref name)
                if name == "continue" && self.peek_token_is(&TokenType::Semicolon) =>
            {
                DeferBody::Statement(Box::new(self.parse_continue_statement()?))
            }
            TokenType::Let
            | TokenType::While
            | TokenType::For
            | TokenType::Return
            | TokenType::Defer
            | TokenType::Errdefer
            | TokenType::Semicolon
            | TokenType::RBrace
            | TokenType::Eof => {
                return Err(ParseAbort::Unreported(Diagnostic::new(
                    format!(
                        "expected an expression, `if`, or block after `{}`, found {}",
                        token.literal,
                        describe(&self.cur_token)
                    ),
                    self.cur_token.span,
                )));
            }
            _ => DeferBody::Statement(Box::new(self.parse_expression_statement()?)),
        };
        Ok(Statement::Defer {
            token,
            condition,
            body,
        })
    }

    /// `let` 文を決定論的ルール (Rule N4) に基づいて振り分けて解析します。
    fn parse_statement_let(&mut self) -> PResult<Statement> {
        if self.peek_token_is(&TokenType::Mut) {
            return self.parse_let_statement(true);
        }

        if matches!(self.peek_token.token_type, TokenType::Ident(_)) {
            let next = self.lookahead_after_peek().next_token();
            if !matches!(
                next.token_type,
                TokenType::LParen
                    | TokenType::ColonColon
                    | TokenType::LBrace
                    | TokenType::BitOr
                    | TokenType::Or
                    | TokenType::Dot
            ) {
                return self.parse_let_statement(true);
            }
        }

        if self.peek_token_is(&TokenType::LParen) && self.is_flat_tuple_let_lookahead() {
            return self.parse_tuple_let_statement();
        }

        if !self.can_start_pattern(&self.peek_token.token_type) {
            return self.parse_let_statement(true);
        }

        self.parse_pattern_let_statement()
    }

    fn can_start_pattern(&self, token_type: &TokenType) -> bool {
        matches!(
            token_type,
            TokenType::Ident(_)
                | TokenType::Enum
                | TokenType::LParen
                | TokenType::LBracket
                | TokenType::Int(_)
                | TokenType::Minus
                | TokenType::Float { .. }
                | TokenType::True
                | TokenType::False
                | TokenType::String(_)
                | TokenType::Char(_)
                | TokenType::BitAnd
                | TokenType::And
                | TokenType::BitOr
                | TokenType::Or
                | TokenType::DotDot
                | TokenType::DotDotEq
        )
    }

    fn is_flat_tuple_let_lookahead(&self) -> bool {
        let mut lookahead = self.lookahead_after_peek();
        let mut ident_count = 0;
        let mut last_token_type = None;
        let stopped_at;
        loop {
            let tok = lookahead.next_token();
            match tok.token_type {
                TokenType::RParen | TokenType::Assign | TokenType::Semicolon | TokenType::Eof => {
                    stopped_at = tok.token_type;
                    break;
                }
                TokenType::Ident(ref name) if name != "_" => {
                    ident_count += 1;
                    last_token_type = Some(tok.token_type);
                }
                TokenType::Comma => {
                    last_token_type = Some(tok.token_type);
                }
                _ => return false,
            }
        }

        if ident_count < 2 {
            return false;
        }

        match stopped_at {
            TokenType::RParen => {
                if matches!(last_token_type, Some(TokenType::Comma)) {
                    return false;
                }
                let after_rparen = lookahead.next_token();
                !matches!(after_rparen.token_type, TokenType::Colon | TokenType::BitOr)
            }
            TokenType::Assign | TokenType::Semicolon | TokenType::Eof => true,
            _ => false,
        }
    }

    fn parse_pattern_let_statement(&mut self) -> PResult<Statement> {
        let token = self.cur_token.clone();
        self.next_token();

        let pattern = self.parse_match_pattern()?;

        let mut value_type = None;
        if self.peek_token_is(&TokenType::Colon) {
            self.next_token(); // ':'
            value_type = Some(self.parse_type_syntax("a variable type")?);
        }

        self.expect_peek(TokenType::Assign, "`=` after the pattern")?;
        self.next_token();

        let value = self.parse_expression(Precedence::Lowest)?;

        if self.peek_token_is(&TokenType::Else) {
            if matches!(&pattern, Pattern::Tuple { elements, rest: None, .. }
                if elements.iter().all(|p| matches!(p, Pattern::Binding(_))))
            {
                self.reject_irrefutable_let_else()?;
            } else {
                self.next_token();
                let else_token = self.cur_token.clone();
                self.expect_peek(TokenType::LBrace, "`{` after `else`")?;
                let alternative = self.parse_block()?;
                self.expect_peek(TokenType::Semicolon, "`;` after the let statement")?;
                return Ok(Statement::LetElse {
                    token,
                    pattern,
                    value_type,
                    value,
                    else_token,
                    alternative,
                });
            }
        }

        self.expect_peek(TokenType::Semicolon, "`;` after the let statement")?;

        Ok(Statement::PatternLet {
            token,
            pattern,
            value_type,
            value,
        })
    }

    /// `let` 文を解析します。
    ///
    /// # 構文
    /// `let [mut] <ident> [: <type>] = <expr>;`
    fn parse_let_statement(&mut self, in_statement: bool) -> PResult<Statement> {
        let token = self.cur_token.clone();

        let mutability = if self.consume_optional_mut().is_some() {
            Mutability::Mutable
        } else {
            Mutability::Immutable
        };

        self.expect_binding_name("a variable name after `let`", UNSUPPORTED_LET_PATTERN)?;

        let name = Identifier {
            token: self.cur_token.clone(),
            value: self.cur_token.literal.clone(),
        };

        let mut value_type = None;
        if self.peek_token_is(&TokenType::Colon) {
            self.next_token(); // ':'
            value_type = Some(self.parse_type_syntax("a variable type")?);
        }

        self.expect_peek(TokenType::Assign, "`=` after the variable name")?;

        self.next_token();

        let value = self.parse_expression(Precedence::Lowest)?;

        if in_statement && self.peek_token_is(&TokenType::Else) {
            self.reject_irrefutable_let_else()?;
        }

        self.expect_peek(TokenType::Semicolon, "`;` after the let statement")?;

        Ok(Statement::Let {
            token,
            mutability,
            name,
            value,
            value_type,
        })
    }

    fn parse_tuple_let_statement(&mut self) -> PResult<Statement> {
        let token = self.cur_token.clone();
        self.next_token();
        let mut names = vec![];
        loop {
            self.expect_binding_name("a name in the tuple binding", UNSUPPORTED_LET_PATTERN)?;
            if self.cur_token.literal == "_" {
                return Err(ParseAbort::Unreported(Diagnostic::new(
                    "`_` is not allowed in a tuple binding",
                    self.cur_token.span,
                )));
            }
            names.push(Identifier {
                token: self.cur_token.clone(),
                value: self.cur_token.literal.clone(),
            });
            if names.len() >= 2 && self.peek_token_is(&TokenType::RParen) {
                self.next_token();
                break;
            }
            self.expect_peek(TokenType::Comma, "`,` between tuple binding names")?;
        }
        self.expect_peek(TokenType::Assign, "`=` after the tuple binding")?;
        self.next_token();
        let value = self.parse_expression(Precedence::Lowest)?;

        if self.peek_token_is(&TokenType::Else) {
            self.reject_irrefutable_let_else()?;
        }

        self.expect_peek(TokenType::Semicolon, "`;` after the let statement")?;
        Ok(Statement::TupleLet {
            token,
            names,
            value,
        })
    }

    fn reject_irrefutable_let_else(&mut self) -> PResult<()> {
        self.next_token();
        let else_span = self.cur_token.span;
        self.expect_peek(TokenType::LBrace, "`{` after `else`")?;
        self.diagnostics.push(Diagnostic::new(
            "`let`-`else` requires a refutable pattern",
            else_span,
        ));
        self.parse_block()?;
        Ok(())
    }

    fn parse_break_statement(&mut self) -> PResult<Statement> {
        let token = self.cur_token.clone();
        self.expect_peek(TokenType::Semicolon, "`;` after `break`")?;
        Ok(Statement::Break { token })
    }

    fn parse_continue_statement(&mut self) -> PResult<Statement> {
        let token = self.cur_token.clone();
        self.expect_peek(TokenType::Semicolon, "`;` after `continue`")?;
        Ok(Statement::Continue { token })
    }

    /// `return` 文を解析します。
    ///
    /// # 構文
    /// `return;` または `return <expr>;`
    fn parse_return_statement(&mut self) -> PResult<Statement> {
        let token = self.cur_token.clone();
        self.next_token();

        let return_value = if self.cur_token_is(&TokenType::Semicolon) {
            None
        } else {
            let value = self.parse_expression(Precedence::Lowest)?;
            self.expect_peek(TokenType::Semicolon, "`;` after the return value")?;
            Some(value)
        };

        Ok(Statement::Return {
            token,
            return_value,
        })
    }

    /// `while` 文を解析します。
    ///
    /// # 構文
    /// `while <condition> { <body> }`
    fn parse_while_statement(&mut self) -> PResult<Statement> {
        let token = self.cur_token.clone();
        self.next_token(); // consume 'while'

        let condition = self.parse_condition()?;

        self.expect_peek(TokenType::LBrace, "`{` after the while condition")?;

        let body = self.parse_block_statement()?;

        Ok(Statement::While {
            token,
            condition,
            body,
        })
    }

    fn parse_for_statement(&mut self) -> PResult<Statement> {
        if self.iterator_for.is_some()
            && let Some(statement) = self.parse_iterator_candidate()
        {
            return statement;
        }
        if self.peek_token_is(&TokenType::Ident(String::new())) {
            return self.parse_for_each_statement();
        }
        let token = self.cur_token.clone();
        self.expect_peek(TokenType::LParen, "`(` after `for`")?;
        self.next_token();
        let initializer = match self.cur_token.token_type {
            TokenType::Semicolon => None,
            TokenType::Let => Some(Box::new(self.parse_let_statement(false)?)),
            _ => Some(Box::new(self.parse_expression_statement()?)),
        };

        self.next_token();
        let condition = if self.cur_token_is(&TokenType::Semicolon) {
            None
        } else {
            let condition = self.parse_expression(Precedence::Lowest)?;
            self.expect_peek(TokenType::Semicolon, "`;` after the for condition")?;
            Some(condition)
        };

        self.next_token();
        let update = if self.cur_token_is(&TokenType::RParen) {
            None
        } else {
            let update = self.parse_expression(Precedence::Lowest)?;
            self.expect_peek(TokenType::RParen, "`)` after the for update")?;
            Some(Box::new(update))
        };
        self.expect_peek(TokenType::LBrace, "`{` after the for header")?;
        let body = self.parse_block_statement()?;
        Ok(Statement::For {
            token,
            initializer,
            condition,
            update,
            body,
        })
    }

    fn parse_for_each_statement(&mut self) -> PResult<Statement> {
        let token = self.cur_token.clone();
        self.next_token();
        let binding = Identifier {
            token: self.cur_token.clone(),
            value: self.cur_token.literal.clone(),
        };
        self.expect_peek(
            TokenType::Ident("in".to_string()),
            "`in` after the iteration binding",
        )?;
        if self.cur_token.literal != "in" {
            return Err(ParseAbort::Unreported(Diagnostic::new(
                "expected `in` after the iteration binding",
                self.cur_token.span,
            )));
        }
        self.next_token();
        let start = self.parse_condition()?;
        let source =
            if self.peek_token_is(&TokenType::DotDot) || self.peek_token_is(&TokenType::DotDotEq) {
                let endpoint = if self.peek_token_is(&TokenType::DotDotEq) {
                    RangeEnd::Inclusive
                } else {
                    RangeEnd::Exclusive
                };
                self.next_token();
                self.next_token();
                let end = self.parse_condition()?;
                let step = if self.peek_for_each_step() {
                    self.next_token();
                    self.next_token();
                    Some(Box::new(self.parse_condition()?))
                } else {
                    None
                };
                ForEachSource::Range {
                    start,
                    end: Box::new(end),
                    step,
                    endpoint,
                }
            } else {
                if self.peek_for_each_step() {
                    return Err(self.non_range_step_error());
                }
                ForEachSource::Array { expression: start }
            };
        let binding = self.replay_for_each_binding(&token, binding, &source);
        self.finish_for_each(token, binding, source)
    }

    fn peek_for_each_step(&self) -> bool {
        self.peek_token.literal == "step" && self.peek_token_is(&TokenType::Ident(String::new()))
    }

    fn non_range_step_error(&self) -> ParseAbort {
        ParseAbort::Unreported(Diagnostic::new(
            "`step` is only allowed after an integer range",
            self.peek_token.span,
        ))
    }

    fn finish_for_each(
        &mut self,
        token: Token,
        binding: ForEachBinding,
        source: ForEachSource,
    ) -> PResult<Statement> {
        let header = Span::new(token.span.start, self.cur_token.span.end);
        self.expect_peek(TokenType::LBrace, "`{` after the for-each header")?;
        let body = self.parse_block_statement()?;
        Ok(Statement::ForEach {
            token,
            header,
            binding,
            source: Box::new(source),
            body,
        })
    }

    /// `if` 文を解析します。
    fn parse_if_statement(&mut self) -> PResult<Statement> {
        if self.peek_token_is(&TokenType::Let) {
            return self.with_const_depth(|parser| parser.parse_borrow_text());
        }
        let if_expr = self.parse_if_expression()?;
        // 式としての `if` は末尾の `}` で止まる。文の位置では次の文へ進めておく
        let token = self.cur_token.clone();
        self.next_token();
        Ok(Statement::Expression {
            token,
            expression: if_expr,
        })
    }

    /// 式文（文としての式）を解析します。
    fn parse_expression_statement(&mut self) -> PResult<Statement> {
        let token = self.cur_token.clone();
        let expression = self.parse_expression(Precedence::Lowest)?;

        self.expect_peek(TokenType::Semicolon, "`;` after the expression statement")?;

        Ok(Statement::Expression { token, expression })
    }

    /// 式を解析します（Pratt Parser / Operator Precedence Parsing）。
    fn parse_expression(&mut self, precedence: Precedence) -> PResult<Expression> {
        if self.const_context {
            return self.with_const_depth(|parser| parser.parse_expression_inner(precedence));
        }
        let condition = self.in_condition;
        let result = self.parse_runtime_expression(precedence);
        self.in_condition = condition;
        result
    }

    fn parse_runtime_expression(&mut self, mut precedence: Precedence) -> PResult<Expression> {
        let mut frames = Vec::new();
        'operand: loop {
            let mut start = self.cur_token.span.start;
            loop {
                let (frame, operand_precedence) = if self.cur_token_is(&TokenType::LParen)
                    && !self.peek_token_is(&TokenType::RParen)
                {
                    let frame = ExpressionFrame::Group {
                        opening: self.cur_token.clone(),
                        condition: std::mem::replace(&mut self.in_condition, false),
                    };
                    self.next_token();
                    (frame, Precedence::Lowest)
                } else if matches!(
                    self.cur_token.token_type,
                    TokenType::Bang | TokenType::Minus | TokenType::BitNot
                ) {
                    let kind = self.cur_token.token_type.clone();
                    let mut operators = Vec::new();
                    while self.cur_token_is(&kind) {
                        operators.push(self.cur_token.clone());
                        self.next_token();
                    }
                    (ExpressionFrame::Prefix(operators), Precedence::Prefix)
                } else {
                    break;
                };
                frames.push((start, precedence, frame));
                start = self.cur_token.span.start;
                precedence = operand_precedence;
            }
            let mut expression = self.parse_prefix()?;
            loop {
                if self.enter_expression_suffix(&precedence)? {
                    if self.cur_token_is(&TokenType::LParen)
                        && !self.peek_token_is(&TokenType::RParen)
                    {
                        frames.push((
                            start,
                            precedence,
                            ExpressionFrame::Call {
                                opening: self.cur_token.clone(),
                                function: Box::new(expression),
                                arguments: Vec::new(),
                                condition: std::mem::replace(&mut self.in_condition, false),
                            },
                        ));
                        precedence = Precedence::Lowest;
                        self.next_token();
                        continue 'operand;
                    }
                    let binding = self.cur_precedence();
                    let compound = binding >= Precedence::BitOr && self.has_compound_suffix();
                    if binding >= Precedence::LogicalOr
                        && binding <= Precedence::Product
                        && !compound
                    {
                        frames.push((
                            start,
                            precedence,
                            ExpressionFrame::Binary {
                                token: self.cur_token.clone(),
                                left: Box::new(expression),
                            },
                        ));
                        precedence = binding;
                        self.next_token();
                        continue 'operand;
                    }
                    expression = self.finish_expression_suffix(expression, start)?;
                } else if let Some((parent_start, parent_precedence, frame)) = frames.pop() {
                    start = parent_start;
                    precedence = parent_precedence;
                    expression = match frame {
                        ExpressionFrame::Group { opening, condition } => {
                            let grouped =
                                self.finish_parenthesized_expression(opening, expression)?;
                            self.in_condition = condition;
                            grouped
                        }
                        ExpressionFrame::Binary { token, left } => Expression::Infix {
                            operator: token.literal.clone(),
                            token,
                            left,
                            right: Box::new(expression),
                        },
                        ExpressionFrame::Prefix(operators) => {
                            Self::finish_prefix(operators, expression)
                        }
                        ExpressionFrame::Call {
                            opening,
                            function,
                            mut arguments,
                            condition,
                        } => {
                            arguments.push(expression);
                            if self.peek_token_is(&TokenType::Comma) {
                                frames.push((
                                    start,
                                    precedence,
                                    ExpressionFrame::Call {
                                        opening,
                                        function,
                                        arguments,
                                        condition,
                                    },
                                ));
                                self.next_token();
                                self.next_token();
                                precedence = Precedence::Lowest;
                                continue 'operand;
                            }
                            self.expect_peek(TokenType::RParen, "`)` after the argument list")?;
                            self.in_condition = condition;
                            Expression::Call {
                                token: opening,
                                function,
                                type_arguments: None,
                                arguments,
                                close: self.cur_token.span,
                            }
                        }
                    };
                } else {
                    return Ok(expression);
                }
            }
        }
    }

    fn finish_prefix(mut operators: Vec<Token>, mut expression: Expression) -> Expression {
        let kind = operators[0].token_type.clone();
        let operand = loop {
            match expression {
                Expression::Prefix { token, right, .. } if token.token_type == kind => {
                    operators.push(token);
                    expression = right.into_inner();
                }
                operand => break operand,
            }
        };
        if operators.len() >= 4 {
            // 最外と最内の演算を残すと、式全体の範囲と符号付き最小値での停止を保てる
            let redundant = (operators.len() - 2) / 2 * 2;
            operators.drain(1..1 + redundant);
        }
        operators
            .into_iter()
            .rev()
            .fold(operand, |right, token| Expression::Prefix {
                operator: token.literal.clone(),
                token,
                right: PrefixOperand::new(right),
            })
    }

    fn parse_expression_inner(&mut self, precedence: Precedence) -> PResult<Expression> {
        let start = self.cur_token.span.start;
        let left_exp = self.parse_prefix()?;
        self.parse_expression_suffix(left_exp, start, precedence)
    }

    fn parse_expression_suffix(
        &mut self,
        mut left_exp: Expression,
        start: usize,
        precedence: Precedence,
    ) -> PResult<Expression> {
        self.check_const_height(&left_exp)?;

        while self.enter_expression_suffix(&precedence)? {
            left_exp = self.finish_expression_suffix(left_exp, start)?;
            self.check_const_height(&left_exp)?;
        }

        Ok(left_exp)
    }

    fn enter_expression_suffix(&mut self, precedence: &Precedence) -> PResult<bool> {
        if *precedence >= self.peek_precedence()
            || !self.has_infix_parse_fn(&self.peek_token.token_type)
        {
            return Ok(false);
        }
        if let Some(index) = self.peek_question_diagnostic.take() {
            self.diagnostics.remove(index);
            self.peek_token.token_type = TokenType::Question;
        }
        self.next_token();
        if self.in_value_branch && self.cur_precedence() == Precedence::Assign {
            return Err(ParseAbort::Unreported(Diagnostic::new(
                "assignment is not allowed in a value-if branch expression",
                self.cur_token.span,
            )));
        }
        Ok(true)
    }

    fn finish_expression_suffix(
        &mut self,
        expression: Expression,
        start: usize,
    ) -> PResult<Expression> {
        if self.cur_token_is(&TokenType::Question) {
            Ok(Expression::Propagate {
                token: self.cur_token.clone(),
                operand: Box::new(expression),
                span: Span::new(start, self.cur_token.span.end),
            })
        } else {
            self.parse_infix(expression)
        }
    }

    fn parse_prefix(&mut self) -> PResult<Expression> {
        match &self.cur_token.token_type {
            TokenType::Function => self.parse_function_literal(),
            TokenType::Ident(_) | TokenType::Enum => {
                if self.is_constructor_start() {
                    return self.parse_constructor();
                }
                if self.peek_token_is(&TokenType::Dot)
                    && self.import_names.contains(&self.cur_token.literal)
                {
                    return self.parse_qualified_name();
                }
                if self.is_match_start() {
                    return self.parse_match_expression();
                }
                if self.is_struct_literal_start() {
                    self.parse_struct_literal(None)
                } else {
                    Ok(Expression::Identifier(Identifier {
                        token: self.cur_token.clone(),
                        value: self.cur_token.literal.clone(),
                    }))
                }
            }
            TokenType::Int(parsed) => Ok(Expression::IntegerLiteral {
                token: self.cur_token.clone(),
                magnitude: parsed.magnitude,
            }),
            TokenType::Float { value, suffix } => Ok(Expression::FloatLiteral {
                token: self.cur_token.clone(),
                value: *value,
                suffix: *suffix,
            }),
            TokenType::True => Ok(Expression::Boolean {
                token: self.cur_token.clone(),
                value: true,
            }),
            TokenType::False => Ok(Expression::Boolean {
                token: self.cur_token.clone(),
                value: false,
            }),
            TokenType::String(value) => Ok(Expression::StringLiteral {
                token: self.cur_token.clone(),
                value: value.clone(),
            }),
            TokenType::Char(value) => Ok(Expression::CharLiteral {
                token: self.cur_token.clone(),
                value: *value,
            }),
            TokenType::BitAnd => {
                let token = self.cur_token.clone();
                let access = if self.peek_token_is(&TokenType::Mut) {
                    self.next_token();
                    crate::types::ReferenceAccess::Mutable
                } else {
                    crate::types::ReferenceAccess::Shared
                };
                self.next_token();
                let place = self.parse_expression(Precedence::Prefix)?;
                Ok(Expression::ReferenceArgument {
                    token,
                    access,
                    place: Box::new(place),
                })
            }
            TokenType::Bang | TokenType::Minus | TokenType::BitNot => {
                let token = self.cur_token.clone();
                let operator = self.cur_token.literal.clone();
                self.next_token();
                let right = self.parse_expression(Precedence::Prefix)?;
                Ok(Expression::Prefix {
                    token,
                    operator,
                    right: PrefixOperand::new(right),
                })
            }
            TokenType::LParen => self.parse_parenthesized_expression(),
            TokenType::If => self.parse_value_if_expression(),
            TokenType::Let if self.in_value_branch => self.parse_let_in_expression(),
            TokenType::LBracket => self.parse_array_literal(),
            // 字句として不正なトークンは既に字句チャネルが報告済みなので重ねない
            TokenType::Invalid(_) => Err(ParseAbort::Reported),
            _ => Err(ParseAbort::Unreported(Diagnostic::new(
                format!(
                    "expected an expression, found {}",
                    describe(&self.cur_token)
                ),
                self.cur_token.span,
            ))),
        }
    }

    fn parse_parenthesized_expression(&mut self) -> PResult<Expression> {
        let opening = self.cur_token.clone();
        self.next_token();
        if self.cur_token_is(&TokenType::RParen) {
            return Ok(Expression::UnitLiteral {
                token: opening,
                close: self.cur_token.clone(),
            });
        }
        let expression = self.parse_enclosed_expression()?;
        self.finish_parenthesized_expression(opening, expression)
    }

    fn finish_parenthesized_expression(
        &mut self,
        token: Token,
        expression: Expression,
    ) -> PResult<Expression> {
        if !self.peek_token_is(&TokenType::Comma) {
            self.expect_peek(
                TokenType::RParen,
                "`)` to close the parenthesized expression",
            )?;
            return Ok(expression);
        }
        let mut elements = vec![expression];
        while self.peek_token_is(&TokenType::Comma) {
            self.next_token();
            self.next_token();
            elements.push(self.parse_enclosed_expression()?);
        }
        self.expect_peek(TokenType::RParen, "`)` to close the tuple literal")?;
        Ok(Expression::TupleLiteral {
            token,
            elements,
            close: self.cur_token.span,
        })
    }

    fn parse_function_literal(&mut self) -> PResult<Expression> {
        let token = self.cur_token.clone();
        self.expect_peek(TokenType::LParen, "`(` after `fn`")?;
        let params = self.parse_function_params(false, ParameterAttributes::Rejected)?;
        self.expect_peek(
            TokenType::Arrow,
            "`->` after the function literal parameters",
        )?;
        let return_type = self.parse_type_syntax("a return type after `->`")?;
        self.expect_peek(TokenType::LBrace, "`{` before the function literal body")?;
        let body = self.parse_block()?;
        Ok(Expression::FunctionLiteral {
            token,
            params,
            return_type,
            body,
        })
    }

    fn parse_infix(&mut self, left: Expression) -> PResult<Expression> {
        match self.cur_token.token_type {
            TokenType::Assign => {
                // 代入式: 右結合のため、Lowest で右辺をパース
                let token = self.cur_token.clone();
                self.next_token();
                let value = self.parse_expression(Precedence::Lowest)?;
                Ok(Expression::Assign {
                    token,
                    left: Box::new(left),
                    value: Box::new(value),
                })
            }
            TokenType::As => {
                // 右辺は式ではなく型なので、infix ループの反復がそのまま左結合を与える
                let token = self.cur_token.clone();
                let target =
                    self.parse_type_syntax_with_arguments("a conversion target type", false)?;
                Ok(Expression::Cast {
                    token,
                    operand: Box::new(left),
                    target,
                })
            }
            TokenType::Plus
            | TokenType::Minus
            | TokenType::Asterisk
            | TokenType::Slash
            | TokenType::Percent
            | TokenType::Shl
            | TokenType::Shr
            | TokenType::BitAnd
            | TokenType::BitOr
            | TokenType::BitXor => {
                let token = self.cur_token.clone();
                let op_str = self.cur_token.literal.clone();

                if self.has_compound_suffix() {
                    if self.in_value_branch {
                        return Err(ParseAbort::Unreported(Diagnostic::new(
                            "assignment is not allowed in a value-if branch expression",
                            Span::new(token.span.start, self.peek_token.span.end),
                        )));
                    }
                    self.next_token();
                    let compound_op = format!("{op_str}=");
                    let compound_token = Token {
                        token_type: token.token_type.clone(),
                        literal: compound_op.clone(),
                        span: Span::new(token.span.start, self.cur_token.span.end),
                    };
                    self.next_token();
                    let right = self.parse_expression(Precedence::Lowest)?;
                    return Ok(Expression::CompoundAssign {
                        token: compound_token,
                        operator: compound_op,
                        left: Box::new(left),
                        right: Box::new(right),
                    });
                }

                let precedence = self.cur_precedence();
                self.next_token();
                let right = self.parse_expression(precedence)?;
                Ok(Expression::Infix {
                    token,
                    left: Box::new(left),
                    operator: op_str,
                    right: Box::new(right),
                })
            }
            TokenType::Eq
            | TokenType::NotEq
            | TokenType::Lt
            | TokenType::Gt
            | TokenType::LtEq
            | TokenType::GtEq
            | TokenType::And
            | TokenType::Or => {
                let token = self.cur_token.clone();
                let operator = self.cur_token.literal.clone();
                let precedence = self.cur_precedence();
                self.next_token();
                let right = self.parse_expression(precedence)?;
                Ok(Expression::Infix {
                    token,
                    left: Box::new(left),
                    operator,
                    right: Box::new(right),
                })
            }
            TokenType::LParen => self.parse_call(left, None),
            TokenType::Dot => {
                let token = self.cur_token.clone(); // Dot
                if self.peek_token.is_tuple_index() {
                    self.next_token();
                } else {
                    self.expect_peek(TokenType::Ident("".to_string()), "a member name after `.`")?;
                }
                let member = Identifier {
                    token: self.cur_token.clone(),
                    value: self.cur_token.literal.clone(),
                };
                let access = Expression::MemberAccess {
                    token,
                    object: Box::new(left),
                    member,
                };
                if self.cur_token_is(&TokenType::Ident(String::new()))
                    && self.peek_token_is(&TokenType::LParen)
                {
                    self.check_const_height(&access)?;
                    let Expression::MemberAccess { object, member, .. } = access else {
                        unreachable!()
                    };
                    self.next_token();
                    let arguments = self.parse_call_arguments()?;
                    return Ok(Expression::MethodCall {
                        receiver: object,
                        name: member,
                        arguments,
                        close: self.cur_token.span,
                    });
                }
                Ok(access)
            }
            TokenType::LBracket => self.parse_subscript(left),
            _ => Err(ParseAbort::Unreported(Diagnostic::new(
                format!(
                    "expected an infix operator, found {}",
                    describe(&self.cur_token)
                ),
                self.cur_token.span,
            ))),
        }
    }

    fn parse_subscript(&mut self, array: Expression) -> PResult<Expression> {
        let token = self.cur_token.clone();
        self.next_token();
        if matches!(
            self.cur_token.token_type,
            TokenType::DotDot | TokenType::DotDotEq
        ) {
            return Err(ParseAbort::Unreported(Diagnostic::new(
                "subslice ranges require a start expression before `..`",
                self.cur_token.span,
            )));
        }
        let start = self.parse_enclosed_expression()?;
        if self.peek_token_is(&TokenType::DotDotEq) {
            return Err(ParseAbort::Unreported(Diagnostic::new(
                "subslice ranges use `..`; inclusive `..=` is not supported",
                self.peek_token.span,
            )));
        }
        if !self.peek_token_is(&TokenType::DotDot) {
            self.expect_peek(TokenType::RBracket, "`]` to close the index expression")?;
            return Ok(Expression::IndexAccess {
                token,
                array: Box::new(array),
                index: Box::new(start),
                close: self.cur_token.span,
            });
        }
        self.next_token();
        let range = self.cur_token.span;
        self.next_token();
        if matches!(
            self.cur_token.token_type,
            TokenType::RBracket | TokenType::Eof
        ) {
            return Err(ParseAbort::Unreported(Diagnostic::new(
                "subslice ranges require an end expression after `..`",
                self.cur_token.span,
            )));
        }
        let end = self.parse_enclosed_expression()?;
        self.expect_peek(TokenType::RBracket, "`]` to close the subslice range")?;
        Ok(Expression::SliceAccess {
            token,
            array: Box::new(array),
            start: Box::new(start),
            range,
            end: Box::new(end),
            close: self.cur_token.span,
        })
    }

    fn parse_call(
        &mut self,
        function: Expression,
        type_arguments: Option<CallTypeArguments>,
    ) -> PResult<Expression> {
        let token = self.cur_token.clone();
        let arguments = self.parse_call_arguments()?;
        Ok(Expression::Call {
            token,
            function: Box::new(function),
            type_arguments,
            arguments,
            close: self.cur_token.span,
        })
    }

    /// 関数呼び出しの引数リストを解析します。
    fn parse_call_arguments(&mut self) -> PResult<Vec<Expression>> {
        let mut args = vec![];

        if self.peek_token_is(&TokenType::RParen) {
            self.next_token();
            return Ok(args);
        }

        self.next_token();
        args.push(self.parse_enclosed_expression()?);

        while self.peek_token_is(&TokenType::Comma) {
            self.next_token();
            self.next_token();
            args.push(self.parse_enclosed_expression()?);
        }

        self.expect_peek(TokenType::RParen, "`)` after the argument list")?;

        Ok(args)
    }

    fn peek_precedence(&self) -> Precedence {
        self.get_precedence(&self.peek_token.token_type)
    }

    fn has_compound_suffix(&self) -> bool {
        self.peek_token_is(&TokenType::Assign)
            && self.cur_token.span.end == self.peek_token.span.start
    }

    fn cur_precedence(&self) -> Precedence {
        self.get_precedence(&self.cur_token.token_type)
    }

    fn get_precedence(&self, t: &TokenType) -> Precedence {
        match t {
            TokenType::Assign => Precedence::Assign,
            TokenType::Eq | TokenType::NotEq => Precedence::Equals,
            TokenType::Lt | TokenType::Gt | TokenType::LtEq | TokenType::GtEq => {
                Precedence::LessGreater
            }
            TokenType::Shl | TokenType::Shr => Precedence::Shift,
            TokenType::BitAnd => Precedence::BitAnd,
            TokenType::BitXor => Precedence::BitXor,
            TokenType::BitOr => Precedence::BitOr,
            TokenType::Plus | TokenType::Minus => Precedence::Sum,
            TokenType::Asterisk | TokenType::Slash | TokenType::Percent => Precedence::Product,
            TokenType::As => Precedence::Cast,
            TokenType::Invalid(LexErrorKind::UnknownCharacter('?')) => Precedence::Call,
            TokenType::LParen => Precedence::Call,
            TokenType::Dot => Precedence::Call, // Very high binding for member access
            TokenType::LBracket => Precedence::Call, // arr[0] は関数呼び出しと同じ優先度
            TokenType::Or => Precedence::LogicalOr,
            TokenType::And => Precedence::LogicalAnd,
            _ => Precedence::Lowest,
        }
    }

    fn has_infix_parse_fn(&self, t: &TokenType) -> bool {
        matches!(
            t,
            TokenType::Invalid(LexErrorKind::UnknownCharacter('?'))
                | TokenType::Plus
                | TokenType::Minus
                | TokenType::Asterisk
                | TokenType::Slash
                | TokenType::Percent
                | TokenType::Eq
                | TokenType::NotEq
                | TokenType::Lt
                | TokenType::Gt
                | TokenType::LtEq
                | TokenType::GtEq
                | TokenType::Shl
                | TokenType::Shr
                | TokenType::And
                | TokenType::Or
                | TokenType::BitAnd
                | TokenType::BitOr
                | TokenType::BitXor
                | TokenType::Assign
                | TokenType::LParen
                | TokenType::LBracket
                | TokenType::Dot
                | TokenType::As
        )
    }

    fn is_struct_literal_start(&self) -> bool {
        if !self.peek_token_is(&TokenType::LBrace) {
            return false;
        }
        // Look ahead to resolve ambiguity with block.
        // Lexer は診断一覧を持たないため、この複製で診断が失われる心配はない。
        let mut l = self.lookahead_after_peek();

        // self.l in Parser is already advanced past peek_token (p.peek_token was read from it).
        // So l.next_token() here returns the token *after* the LBrace (e.g. the first field name).
        let t = l.next_token();

        match t.token_type {
            TokenType::RBrace => !self.in_condition,
            TokenType::Ident(_) | TokenType::Enum => {
                // If Ident, next must be Colon for struct literal
                let t2 = l.next_token();
                t2.token_type == TokenType::Colon
            }
            _ => false,
        }
    }

    fn parse_value_if_expression(&mut self) -> PResult<Expression> {
        self.with_const_depth(|parser| parser.parse_value_if_expression_inner())
    }

    fn parse_value_if_expression_inner(&mut self) -> PResult<Expression> {
        let token = self.cur_token.clone();
        self.next_token();
        let condition = self.parse_condition()?;
        self.expect_peek(TokenType::LBrace, "`{` after the if condition")?;
        let consequence = self.parse_value_if_branch()?;
        self.expect_peek(TokenType::Else, "`else` after the value-if branch")?;
        self.next_token();
        let alternative = match self.cur_token.token_type {
            TokenType::If => self.parse_value_if_expression()?,
            TokenType::LBrace => self.parse_value_if_branch()?,
            _ => {
                return Err(ParseAbort::Unreported(Diagnostic::new(
                    format!(
                        "expected `{{` or `if` after `else`, found {}",
                        describe(&self.cur_token)
                    ),
                    self.cur_token.span,
                )));
            }
        };
        Ok(Expression::ValueIf {
            token,
            condition: Box::new(condition),
            consequence: Box::new(consequence),
            alternative: Box::new(alternative),
            close: self.cur_token.span,
        })
    }

    fn parse_value_if_branch(&mut self) -> PResult<Expression> {
        self.next_token();
        let saved = std::mem::replace(&mut self.in_value_branch, true);
        let expression = self.parse_enclosed_expression();
        self.in_value_branch = saved;
        let expression = expression?;
        self.expect_peek(
            TokenType::RBrace,
            "`}` after the value-if branch expression",
        )?;
        Ok(expression)
    }

    fn parse_let_in_expression(&mut self) -> PResult<Expression> {
        let token = self.cur_token.clone();
        self.expect_peek(TokenType::Ident(String::new()), "a name after `let`")?;
        let name = Identifier {
            token: self.cur_token.clone(),
            value: self.cur_token.literal.clone(),
        };
        self.expect_peek(TokenType::Assign, "`=` after the local binding name")?;
        self.next_token();
        let value = self.parse_expression(Precedence::Lowest)?;
        if !matches!(&self.peek_token.token_type, TokenType::Ident(name) if name == "in") {
            return Err(ParseAbort::Unreported(Diagnostic::new(
                format!(
                    "expected `in` after the local binding initializer, found {}",
                    describe(&self.peek_token)
                ),
                self.peek_token.span,
            )));
        }
        self.next_token();
        let delimiter = self.cur_token.span;
        self.next_token();
        let body = self.parse_expression(Precedence::Lowest)?;
        Ok(Expression::LetIn {
            token,
            name,
            value: Box::new(value),
            delimiter,
            body: Box::new(body),
        })
    }

    fn parse_if_expression(&mut self) -> PResult<Expression> {
        self.with_const_depth(|parser| parser.parse_if_expression_inner())
    }

    fn parse_if_expression_inner(&mut self) -> PResult<Expression> {
        let token = self.cur_token.clone(); // If
        self.next_token(); // consume 'if'

        let condition = self.parse_condition()?;

        self.expect_peek(TokenType::LBrace, "`{` after the if condition")?;

        let consequence = self.parse_block()?;

        let mut alternative = None;

        if self.peek_token_is(&TokenType::Else) {
            self.next_token(); // Move from `}` to 'else'
            self.next_token(); // Move from 'else' to '{' or 'if'

            if self.cur_token_is(&TokenType::If) {
                // `else if` は入れ子のif式として持つ。AST に専用の分岐種を作らず
                // 「if式ひとつだけを含むブロック」に包むことで、alternative の形を保っている。
                let nested_token = self.cur_token.clone();
                let nested = self.parse_if_expression()?;
                // 合成したブロックには実体の `}` が無いので、包んだ if 式の終端を使う
                let close = nested.span();
                alternative = Some(BlockStatement {
                    token: nested_token.clone(),
                    statements: vec![Statement::Expression {
                        token: nested_token,
                        expression: nested,
                    }],
                    close,
                });
            } else {
                if !self.cur_token_is(&TokenType::LBrace) {
                    return Err(ParseAbort::Unreported(Diagnostic::new(
                        format!(
                            "expected `{{` or `if` after `else`, found {}",
                            describe(&self.cur_token)
                        ),
                        self.cur_token.span,
                    )));
                }
                alternative = Some(self.parse_block()?);
            }
        }

        Ok(Expression::If {
            token,
            condition: Box::new(condition),
            consequence,
            alternative,
        })
    }

    /// import名で始まる `module.name` を読み、`{` が続けば修飾付きのstructリテラルにします。
    fn parse_qualified_name(&mut self) -> PResult<Expression> {
        let module = Identifier {
            token: self.cur_token.clone(),
            value: self.cur_token.literal.clone(),
        };
        self.next_token(); // '.'
        self.expect_peek(TokenType::Ident(String::new()), "a name after `.`")?;
        if self.is_struct_literal_start() {
            return self.parse_struct_literal(Some(module));
        }
        Ok(Expression::QualifiedName {
            module,
            name: Identifier {
                token: self.cur_token.clone(),
                value: self.cur_token.literal.clone(),
            },
        })
    }

    fn parse_struct_literal(&mut self, module: Option<Identifier>) -> PResult<Expression> {
        let token = self.cur_token.clone(); // Ident (struct name)
        let name = Identifier {
            token: token.clone(),
            value: token.literal.clone(),
        };
        self.parse_struct_literal_body(name, module, Vec::new())
    }

    fn parse_struct_literal_body(
        &mut self,
        name: Identifier,
        module: Option<Identifier>,
        type_arguments: Vec<TypeSyntax>,
    ) -> PResult<Expression> {
        let token = name.token.clone();
        self.check_self_value_path(&name, module.as_ref());
        self.expect_peek(TokenType::LBrace, "`{` to start the struct literal")?;

        let mut fields = vec![];

        while !self.peek_token_is(&TokenType::RBrace) {
            self.expect_peek(TokenType::Ident("".to_string()), "a field name")?;
            let field_key = Identifier {
                token: self.cur_token.clone(),
                value: self.cur_token.literal.clone(),
            };

            self.expect_peek(TokenType::Colon, "`:` after the field name")?;
            self.next_token(); // consume :

            let field_val = self.parse_enclosed_expression()?;
            fields.push((field_key, field_val));

            if self.peek_token_is(&TokenType::Comma) {
                self.next_token();
            }
        }

        self.expect_peek(TokenType::RBrace, "`}` to close the struct literal")?;

        Ok(Expression::StructLiteral {
            token,
            name,
            module,
            type_arguments,
            fields,
            close: self.cur_token.span,
        })
    }

    /// 配列リテラル `[expr, expr, ...]` と `[expr; length]` を解析します。
    /// 並べた要素の最後には、カンマを1つ書けます。
    fn parse_array_literal(&mut self) -> PResult<Expression> {
        let token = self.cur_token.clone(); // '['

        let mut elements = Vec::new();

        // 空配列 []
        if self.peek_token_is(&TokenType::RBracket) {
            self.next_token();
            let close = self.cur_token.span;
            return Ok(Expression::ArrayLiteral {
                token,
                elements,
                repeat: None,
                close,
            });
        }

        self.next_token();
        elements.push(self.parse_enclosed_expression()?);

        if self.peek_token_is(&TokenType::Semicolon) {
            self.next_token();
            let repeat = Some(self.parse_array_length()?);
            self.expect_peek(TokenType::RBracket, "`]` to close the array literal")?;
            return Ok(Expression::ArrayLiteral {
                token,
                elements,
                repeat,
                close: self.cur_token.span,
            });
        }

        while self.peek_token_is(&TokenType::Comma) {
            self.next_token();
            if self.peek_token_is(&TokenType::RBracket) {
                break;
            }
            self.next_token();
            elements.push(self.parse_enclosed_expression()?);
        }

        self.expect_peek(TokenType::RBracket, "`]` to close the array literal")?;

        Ok(Expression::ArrayLiteral {
            token,
            elements,
            repeat: None,
            close: self.cur_token.span,
        })
    }

    /// 4つの型注釈位置が共有する、再帰的な型構文の入口です。
    ///
    /// 型は peek 位置から読み始め、成功時は型字面の最後のトークンが cur になります。
    ///
    fn parse_type_syntax(&mut self, what: &str) -> PResult<TypeSyntax> {
        self.parse_type_syntax_with_arguments(what, true)
    }

    fn parse_type_syntax_with_arguments(
        &mut self,
        what: &str,
        allow_arguments: bool,
    ) -> PResult<TypeSyntax> {
        self.parse_type_syntax_context(what, allow_arguments, false)
    }

    fn parse_type_syntax_context(
        &mut self,
        what: &str,
        allow_arguments: bool,
        allow_slice: bool,
    ) -> PResult<TypeSyntax> {
        self.with_const_depth(|parser| {
            parser.parse_type_syntax_context_inner(what, allow_arguments, allow_slice)
        })
    }

    fn parse_type_syntax_context_inner(
        &mut self,
        what: &str,
        allow_arguments: bool,
        allow_slice: bool,
    ) -> PResult<TypeSyntax> {
        if self.peek_token_is(&TokenType::Function) {
            return self.parse_function_type(allow_arguments);
        }
        if self.peek_token_is(&TokenType::BitAnd) || self.peek_token_is(&TokenType::And) {
            self.next_token();
            let amp_span = self.cur_token.span;
            let doubled = self.cur_token_is(&TokenType::And);
            let mut_span = if self.peek_token_is(&TokenType::Mut) {
                self.next_token();
                Some(self.cur_token.span)
            } else {
                None
            };
            let mut referent = self.parse_type_syntax_context(what, allow_arguments, true)?;
            let span = Span::new(amp_span.start, referent.span().end);
            if doubled {
                referent = TypeSyntax::Reference {
                    amp_span,
                    mut_span,
                    referent: Box::new(referent),
                    span,
                };
            }
            return Ok(TypeSyntax::Reference {
                amp_span,
                mut_span: if doubled { None } else { mut_span },
                referent: Box::new(referent),
                span,
            });
        }
        if self.peek_token_is(&TokenType::LParen) {
            self.next_token();
            let start = self.cur_token.span.start;
            let mut elements = vec![
                self.parse_type_syntax_with_arguments("a tuple element type", allow_arguments)?,
            ];
            self.expect_peek(TokenType::Comma, "`,` after the first tuple element type")?;
            loop {
                elements.push(
                    self.parse_type_syntax_with_arguments("a tuple element type", allow_arguments)?,
                );
                if !self.peek_token_is(&TokenType::Comma) {
                    break;
                }
                self.next_token();
            }
            self.expect_peek(TokenType::RParen, "`)` to close the tuple type")?;
            return Ok(TypeSyntax::Tuple {
                elements,
                span: Span::new(start, self.cur_token.span.end),
            });
        }
        if !self.peek_token_is(&TokenType::LBracket) {
            let mut name = self.expect_type_token(what)?;
            let start = self.cur_token.span.start;
            let mut module = None;
            if self.cur_token_is(&TokenType::Ident(String::new()))
                && self.peek_token_is(&TokenType::Dot)
            {
                self.next_token(); // '.'
                self.expect_peek(TokenType::Ident(String::new()), "a type name after `.`")?;
                module = Some(std::mem::replace(&mut name, self.cur_token.literal.clone()));
            }
            if name == "Self"
                && module.is_none()
                && let Some((ty, uses)) = &mut self.self_type
            {
                let mut ty = ty.clone();
                let span = match &mut ty {
                    TypeSyntax::Named { span, .. }
                    | TypeSyntax::Array { span, .. }
                    | TypeSyntax::Slice { span, .. }
                    | TypeSyntax::Tuple { span, .. }
                    | TypeSyntax::Reference { span, .. }
                    | TypeSyntax::Function { span, .. } => span,
                };
                // 型の使用箇所はspanで区別するため、内側の型はimplの見出しを指したままにする
                *span = self.cur_token.span;
                uses.push(*span);
                return Ok(ty);
            }
            let arguments = if allow_arguments {
                self.parse_type_arguments()?
            } else {
                Vec::new()
            };
            return Ok(TypeSyntax::Named {
                name,
                module,
                arguments,
                span: Span::new(start, self.cur_token.span.end),
            });
        }

        self.next_token(); // '['
        let start = self.cur_token.span.start;

        let element =
            self.parse_type_syntax_with_arguments("an array element type", allow_arguments)?;
        if allow_slice && self.peek_token_is(&TokenType::RBracket) {
            self.next_token();
            return Ok(TypeSyntax::Slice {
                element: Box::new(element),
                span: Span::new(start, self.cur_token.span.end),
            });
        }
        self.expect_peek(TokenType::Semicolon, "`;` after the array element type")?;

        let length = self.parse_array_length()?;

        self.expect_peek(TokenType::RBracket, "`]` to close the array type")?;

        Ok(TypeSyntax::Array {
            element: Box::new(element),
            length,
            span: Span::new(start, self.cur_token.span.end),
        })
    }

    fn parse_function_type(&mut self, allow_arguments: bool) -> PResult<TypeSyntax> {
        self.next_token();
        let start = self.cur_token.span.start;
        self.expect_peek(TokenType::LParen, "`(` after `fn`")?;
        let mut parameters = Vec::new();
        if !self.peek_token_is(&TokenType::RParen) {
            loop {
                parameters.push(self.parse_type_syntax_with_arguments(
                    "a function parameter type",
                    allow_arguments,
                )?);
                if !self.peek_token_is(&TokenType::Comma) {
                    break;
                }
                self.next_token();
            }
        }
        self.expect_peek(TokenType::RParen, "`)` after the function parameter types")?;
        self.expect_peek(TokenType::Arrow, "`->` after the function parameter types")?;
        let return_type = Box::new(
            self.parse_type_syntax_with_arguments("a return type after `->`", allow_arguments)?,
        );
        Ok(TypeSyntax::Function {
            span: Span::new(start, return_type.span().end),
            parameters,
            return_type,
        })
    }

    /// 次のトークンが型として開始可能（プリミティブ型キーワードまたは`Ident`）なら進めて
    /// そのリテラルを返します。そうでなければ中断理由を返します。
    ///
    /// 返すのは単一トークンの字面です。配列型のような複合的な型を読むのは
    /// `parse_type_syntax` の責務で、こちらはその名前部分だけを担います。
    ///
    /// 未知の型名かどうかの判定（`Ident`が実在の構造体を指すか等）は意味解析の責務であり、
    /// ここでは構文上の開始トークン種のみを検査する。
    fn expect_type_token(&mut self, what: &str) -> PResult<String> {
        if !self.token_starts_type(&self.peek_token.token_type)
            || self.peek_starts_const_declaration()
        {
            // 字句として不正なトークンは既に字句チャネルが報告済みなので重ねない
            if matches!(self.peek_token.token_type, TokenType::Invalid(_)) {
                return Err(ParseAbort::Reported);
            }

            return Err(ParseAbort::Unreported(Diagnostic::new(
                format!("expected {}, found {}", what, describe(&self.peek_token)),
                self.peek_token.span,
            )));
        }

        self.next_token();
        Ok(self.cur_token.literal.clone())
    }

    /// トークンが型の開始として構文上有効か（プリミティブ型キーワードまたは`Ident`）を判定します。
    fn token_starts_type(&self, t: &TokenType) -> bool {
        matches!(
            t,
            TokenType::Ident(_)
                | TokenType::Enum
                | TokenType::I8
                | TokenType::I16
                | TokenType::I32
                | TokenType::I64
                | TokenType::U8
                | TokenType::U16
                | TokenType::U32
                | TokenType::U64
                | TokenType::F32
                | TokenType::F64
                | TokenType::Bool
                | TokenType::Void
        )
    }

    fn expect_binding_name(&mut self, what: &str, unsupported: &str) -> PResult<()> {
        let span = self.peek_token.span;
        let starts_pattern = match self.peek_token.token_type {
            // C形式のfor初期化節では、平坦な分割宣言の書き出しに従来の診断を出す。
            TokenType::LParen => !self.cur_token_is(&TokenType::Let),
            TokenType::Int(_)
            | TokenType::Minus
            | TokenType::Float { .. }
            | TokenType::True
            | TokenType::False
            | TokenType::String(_)
            | TokenType::Char(_)
            | TokenType::LBracket
            | TokenType::BitAnd
            | TokenType::And => true,
            _ => false,
        };
        if !starts_pattern {
            self.expect_peek(TokenType::Ident(String::new()), what)?;
            if self.cur_token.literal == "_"
                || !matches!(
                    self.peek_token.token_type,
                    TokenType::ColonColon
                        | TokenType::Dot
                        | TokenType::LParen
                        | TokenType::BitOr
                        | TokenType::LBrace
                )
            {
                return Ok(());
            }
        }
        Err(ParseAbort::Unreported(Diagnostic::new(unsupported, span)))
    }

    /// 次のトークンが期待する種類なら進めます。そうでなければ中断理由を返します。
    ///
    /// `what` は期待したものの英語表現です（例: `` "`)` after the argument list" ``）。
    fn expect_peek(&mut self, t: TokenType, what: &str) -> PResult<()> {
        if self.token_matches_kind(&self.peek_token.token_type, &t) {
            self.next_token();
            return Ok(());
        }

        let abort = if matches!(self.peek_token.token_type, TokenType::Invalid(_)) {
            ParseAbort::Reported
        } else {
            ParseAbort::Unreported(Diagnostic::new(
                format!("expected {}, found {}", what, describe(&self.peek_token)),
                self.peek_token.span,
            ))
        };
        if self.consumed_const_identifier() {
            self.next_token();
        }
        Err(abort)
    }

    /// 次のトークンが指定された型かどうかをチェックします（トークンは進めません）。
    fn peek_token_is(&self, t: &TokenType) -> bool {
        self.token_matches_kind(&self.peek_token.token_type, t)
    }

    /// 次のトークンが `mut` なら読み進めてその位置を返します。
    ///
    /// 仮引数の `mut` もここで受理します。未対応として拒否するのは意味解析で、パースを
    /// 失敗させないので同じ関数内の他の誤りも続けて報告されます。
    fn consume_optional_mut(&mut self) -> Option<Span> {
        if self.peek_token_is(&TokenType::Mut) {
            self.next_token();
            Some(self.cur_token.span)
        } else {
            None
        }
    }

    /// 現在のトークンが指定された型かどうかをチェックします。
    fn cur_token_is(&self, t: &TokenType) -> bool {
        self.token_matches_kind(&self.cur_token.token_type, t)
    }

    /// トークン型の比較ヘルパー（enumの値を無視して型のみ比較など）。
    fn token_matches_kind(&self, t1: &TokenType, t2: &TokenType) -> bool {
        match (t1, t2) {
            (TokenType::Ident(_), TokenType::Ident(_)) => true,
            // `enum`を名前に使った場合も、C予約名の診断を意味解析に任せる
            (TokenType::Enum, TokenType::Ident(_)) => true,
            (TokenType::Int(_), TokenType::Int(_)) => true,
            (TokenType::Float { .. }, TokenType::Float { .. }) => true,
            (a, b) => a == b,
        }
    }
}

/// 診断メッセージ用にトークンを英語で表現します。
///
/// `{:?}` を使うと `Ident("x")` のような内部表現が利用者に見えてしまうため、
/// 字面を引用符で囲んだ形にします。
fn describe(token: &Token) -> String {
    if token.literal.is_empty() {
        "end of input".to_string()
    } else {
        format!("`{}`", token.literal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::ImplId;

    #[test]
    fn callback_function_definition_is_accepted() {
        let program = parse_ok("#[callback] fn handler(event: c_int) -> c_int { return event; }");
        assert_eq!(program.functions.len(), 1);
        assert_eq!(program.functions[0].name.value, "handler");
        assert_eq!(program.functions[0].callback, Some(Span::new(0, 11)));
        assert_eq!(program.functions[0].export, None);
        let source = "fn plain() {} #[callback] pub fn visible() {} #[export] fn exported() {}";
        let program = parse_ok(source);
        assert_eq!(program.functions[0].callback, None);
        assert_eq!(
            program.functions[1].callback,
            Some(source_span(source, "#[callback]"))
        );
        assert_eq!(
            program.functions[1].public,
            Some(source_span(source, "pub"))
        );
        assert_eq!(program.functions[2].callback, None);
        assert_eq!(
            program.functions[2].export,
            Some(source_span(source, "#[export]"))
        );
    }

    #[test]
    fn callback_attribute_diagnostics_keep_exact_spans_and_recover() {
        for (broken, marker, message) in [
            (
                "#[callback()] fn bad() {}",
                "(",
                "expected `]` after `callback` (no arguments or value), found `(`",
            ),
            (
                "#[callback(value)] fn bad() {}",
                "(",
                "expected `]` after `callback` (no arguments or value), found `(`",
            ),
            (
                "#[callback = value] fn bad() {}",
                "=",
                "expected `]` after `callback` (no arguments or value), found `=`",
            ),
            (
                "#[callback] #[callback] fn bad() {}",
                "#",
                "duplicate `#[callback]` attribute",
            ),
            (
                "#[export] #[callback] fn bad() {}",
                "#",
                "`#[callback]` cannot be combined with `#[export]`",
            ),
            (
                "#[callback] #[export] fn bad() {}",
                "#",
                "`#[callback]` cannot be combined with `#[export]`",
            ),
            (
                "#[callback] struct Bad {}",
                "#",
                "`#[callback]` is only allowed before a top-level function definition",
            ),
            (
                "#[callback] enum Bad { A }",
                "#",
                "`#[callback]` is only allowed before a top-level function definition",
            ),
            (
                "#[callback] extern \"C\" fn bad();",
                "#",
                "`#[callback]` is only allowed before a top-level function definition",
            ),
            (
                "#[callback] fn bad();",
                ";",
                "expected `{` to start the function body, found `;`",
            ),
            (
                "pub #[callback] fn bad() {}",
                "pub",
                "`pub` must come after the attributes",
            ),
            (
                "#[callback] trait Bad {}",
                "#",
                "attributes are not allowed on trait or impl declarations",
            ),
            (
                "#[callback] impl Bad {}",
                "#",
                "attributes are not allowed on trait or impl declarations",
            ),
            (
                "trait Bad { #[callback] fn bad(); }",
                "#",
                "attributes are not allowed on trait signatures",
            ),
            (
                "impl Bad { #[callback] fn bad() {} }",
                "#",
                "attributes are not allowed on impl functions",
            ),
        ] {
            let source = format!("{broken} fn after() {{}}");
            let (program, diagnostics) = parse_with_diagnostics(&source);
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert_eq!(diagnostics[0].message, message, "{source}");
            let start =
                if broken.starts_with("#[callback] #[") || broken.starts_with("#[export] #[") {
                    broken.rfind(marker).unwrap()
                } else {
                    broken.find(marker).unwrap()
                };
            assert_eq!(
                diagnostics[0].span,
                Span::new(start, start + marker.len()),
                "{source}"
            );
            assert_eq!(
                program.functions.last().unwrap().name.value,
                "after",
                "{source}"
            );
        }
    }

    #[test]
    fn callback_data_parameter_accepts_external_declaration() {
        let source = r#"extern "C" fn visit(#[callback_data(callback)] state: &mut State, callback: fn(i32, &mut State) -> Unit, kept: i32);"#;
        let program = parse_ok(source);
        let params = &program.extern_functions[0].params;
        assert_eq!(params.len(), 3);
        assert_eq!(params[0].binding_name().unwrap().value, "state");
        assert_eq!(params[1].binding_name().unwrap().value, "callback");
        assert_eq!(params[2].binding_name().unwrap().value, "kept");
        let attribute = params[0].callback_data.as_ref().unwrap();
        assert_eq!(attribute.target.value, "callback");
        let start = source.find("#[callback_data(callback)]").unwrap();
        assert_eq!(attribute.span, Span::new(start, start + 26));
        assert_eq!(
            attribute.target.token.span,
            Span::new(start + 16, start + 24)
        );
        assert!(params.iter().all(|parameter| parameter.length_of.is_none()));
        assert!(
            params[1..]
                .iter()
                .all(|parameter| parameter.callback_data.is_none())
        );
    }

    #[test]
    fn callback_data_parameter_errors_preserve_diagnostics_and_recovery() {
        let arity = "`#[callback_data]` takes exactly one parameter name";
        let duplicate = "duplicate `#[callback_data]` attribute";
        let conflict = "`#[callback_data]` cannot be combined with `#[length_of]`";
        for (attributes, errors, callback, length) in [
            (
                "#[callback_data]",
                vec![("#[callback_data]", arity)],
                None,
                None,
            ),
            (
                "#[callback_data()]",
                vec![("#[callback_data()]", arity)],
                None,
                None,
            ),
            (
                "#[callback_data(a, b)]",
                vec![("#[callback_data(a, b)]", arity)],
                None,
                None,
            ),
            (
                "#[callback_data(a)] #[callback_data(b)]",
                vec![("#[callback_data(b)]", duplicate)],
                Some("a"),
                None,
            ),
            (
                "#[callback_data()] #[callback_data(b)]",
                vec![
                    ("#[callback_data()]", arity),
                    ("#[callback_data(b)]", duplicate),
                ],
                None,
                None,
            ),
            (
                "#[callback_data(a)] #[length_of(b)]",
                vec![("#[length_of(b)]", conflict)],
                Some("a"),
                None,
            ),
            (
                "#[length_of(a)] #[callback_data(b)]",
                vec![("#[callback_data(b)]", conflict)],
                None,
                Some("a"),
            ),
            (
                "#[length_of()] #[length_of(b)]",
                vec![
                    (
                        "#[length_of()]",
                        "`#[length_of]` takes exactly one parameter name",
                    ),
                    ("#[length_of(b)]", "duplicate `#[length_of]` attribute"),
                ],
                None,
                None,
            ),
            (
                "#[callback_data(a)] #[length_of(b)] #[length_of(c)]",
                vec![
                    ("#[length_of(b)]", conflict),
                    ("#[length_of(c)]", "duplicate `#[length_of]` attribute"),
                ],
                Some("a"),
                None,
            ),
        ] {
            let source = format!(
                r#"extern "C" fn visit({attributes} state: &mut State, kept: i32); fn after() {{}}"#
            );
            let (program, diagnostics) = parse_with_diagnostics(&source);
            let expected: Vec<_> = errors
                .into_iter()
                .map(|(marker, message)| {
                    let start = source.find(marker).unwrap();
                    Diagnostic::new(message, Span::new(start, start + marker.len()))
                })
                .collect();
            assert_eq!(diagnostics, expected, "{source}");
            let params = &program.extern_functions[0].params;
            assert_eq!(params.len(), 2, "{source}");
            assert_eq!(
                params[0]
                    .callback_data
                    .as_ref()
                    .map(|a| a.target.value.as_str()),
                callback,
                "{source}"
            );
            assert_eq!(
                params[0]
                    .length_of
                    .as_ref()
                    .map(|a| a.target.value.as_str()),
                length,
                "{source}"
            );
            assert_eq!(params[1].binding_name().unwrap().value, "kept", "{source}");
            assert_eq!(program.functions[0].name.value, "after", "{source}");
        }
    }

    #[test]
    fn external_function_parameter_keeps_length_of_and_its_span() {
        let source = r#"extern "C" fn send(data: &[u8], #[length_of(data)] len: size_t);"#;
        let program = parse_ok(source);
        let params = &program.extern_functions[0].params;
        assert_eq!(params.len(), 2);
        assert!(params[0].length_of.is_none());
        let attribute = params[1].length_of.as_ref().unwrap();
        assert_eq!(attribute.target.value, "data");
        assert_eq!(params[1].binding_name().unwrap().value, "len");
        let span = source.find("#[length_of(data)]").unwrap();
        assert_eq!(
            attribute.span,
            Span::new(span, span + "#[length_of(data)]".len())
        );
        assert_eq!(attribute.target.token.span, Span::new(span + 12, span + 16));
    }

    #[test]
    fn invalid_external_parameter_attributes_allow_following_parameters_and_items() {
        for (attributes, marker, expected, kept) in [
            (
                "#[move]",
                "#[move]",
                "unsupported parameter attribute `move`",
                None,
            ),
            (
                "#[length_of]",
                "#[length_of]",
                "`#[length_of]` takes exactly one parameter name",
                None,
            ),
            (
                "#[length_of()]",
                "#[length_of()]",
                "`#[length_of]` takes exactly one parameter name",
                None,
            ),
            (
                "#[length_of(a, b)]",
                "#[length_of(a, b)]",
                "`#[length_of]` takes exactly one parameter name",
                None,
            ),
            (
                "#[length_of(a)] #[length_of(b)]",
                "#[length_of(b)]",
                "duplicate `#[length_of]` attribute",
                Some("a"),
            ),
        ] {
            let source = format!(
                r#"extern "C" fn send({attributes} len: size_t, kept: i32); fn after() {{}}"#
            );
            let mut parser = Parser::new(Lexer::new(source.clone()));
            let program = parser.parse_program();
            let span = source.find(marker).unwrap();
            assert_eq!(
                parser.diagnostics,
                vec![Diagnostic::new(
                    expected,
                    Span::new(span, span + marker.len())
                )],
                "{source}"
            );
            let params = &program.extern_functions[0].params;
            assert_eq!(params.len(), 2, "{source}");
            assert_eq!(
                params[0]
                    .length_of
                    .as_ref()
                    .map(|a| a.target.value.as_str()),
                kept
            );
            assert_eq!(params[1].binding_name().unwrap().value, "kept", "{source}");
            assert_eq!(program.functions[0].name.value, "after", "{source}");
        }
    }

    #[test]
    fn parameter_attributes_are_rejected_outside_external_function_headers() {
        for marker in ["#[length_of(other)]", "#[callback_data(other)]"] {
            let message = "parameter attributes are only allowed in `extern \"C\"` function declarations, and `#[length_of]` also in `#[export]` functions";
            for declaration in [
                format!("fn f({marker} len: i32, other: i32) {{}}"),
                format!("fn f<T>({marker} len: i32, other: T) {{}}"),
                format!("#[callback] fn f({marker} len: i32, other: i32) {{}}"),
                format!("trait T {{ fn f(self: Self, {marker} len: i32, other: i32); }}"),
                format!(
                    "struct S {{}} impl S {{ fn f(receiver: Self, {marker} len: i32, other: i32) {{}} }}"
                ),
                format!(
                    "fn f() {{ let _call = fn({marker} len: i32, other: i32) -> i32 {{ return other; }}; }}"
                ),
            ] {
                let source = format!("{declaration} fn after() {{}}");
                let mut parser = Parser::new(Lexer::new(source.clone()));
                let program = parser.parse_program();
                let span = source.find(marker).unwrap();
                assert_eq!(
                    parser.diagnostics,
                    vec![Diagnostic::new(
                        message,
                        Span::new(span, span + marker.len())
                    )],
                    "{source}"
                );
                assert_eq!(
                    program.functions.last().unwrap().name.value,
                    "after",
                    "{source}"
                );
            }
        }
    }

    #[test]
    fn exported_functions_accept_only_the_length_attribute() {
        let header = |attribute: &str| {
            format!("#[export] fn f({attribute} len: i32, other: i32) {{}} fn after() {{}}")
        };
        let mut parser = Parser::new(Lexer::new(header("#[length_of(other)]")));
        let program = parser.parse_program();
        assert_eq!(parser.diagnostics, []);
        let length = program.functions[0].params[0].length_of.as_ref().unwrap();
        assert_eq!(length.target.value, "other");
        for (attribute, message) in [
            (
                "#[callback_data(other)]",
                "`#[callback_data]` is only allowed in `extern \"C\"` function declarations",
            ),
            (
                "#[unknown(other)]",
                "unsupported parameter attribute `unknown`",
            ),
        ] {
            let source = header(attribute);
            let mut parser = Parser::new(Lexer::new(source.clone()));
            let program = parser.parse_program();
            let start = source.find(attribute).unwrap();
            let span = Span::new(start, start + attribute.len());
            assert_eq!(parser.diagnostics, [Diagnostic::new(message, span)]);
            assert_eq!(program.functions[1].name.value, "after");
        }
    }

    #[test]
    fn opaque_type_declaration_accepts_contextual_type_and_external_functions() {
        let program = parse_ok(
            "extern \"C\" type Handle; extern \"C\" fn type(type: i32); fn kept() { let type = 1; }",
        );
        assert_eq!(program.extern_functions.len(), 1);
        assert_eq!(program.extern_functions[0].name.value, "type");
        assert_eq!(program.extern_functions[0].params.len(), 1);
        assert_eq!(program.functions[0].name.value, "kept");
        let declaration = &program.extern_types[0];
        assert_eq!(program.extern_types.len(), 1);
        assert_eq!(declaration.name.value, "Handle");
        assert_eq!(declaration.module, ModuleId(0));
        assert_eq!(declaration.token.token_type, TokenType::Extern);
        assert_eq!(declaration.token.span, Span::new(0, 6));
        assert_eq!(declaration.name.token.span, Span::new(16, 22));
        assert_eq!(declaration.span, Span::new(0, 23));
        assert_eq!(
            parse_ok("extern \"C\" type type;").extern_types[0]
                .name
                .value,
            "type"
        );
    }

    #[test]
    fn opaque_type_declaration_errors_preserve_the_next_function() {
        for (header, site, message) in [
            (
                "extern \"Rust\" type Handle;",
                "\"Rust\"",
                "expected the ABI string `\"C\"` after `extern`, found `\"Rust\"`",
            ),
            (
                "extern type Handle;",
                "type",
                "expected the ABI string `\"C\"` after `extern`, found `type`",
            ),
            (
                "extern \"C\" type Handle",
                "fn",
                "expected `;` after an external type declaration, found `fn`",
            ),
            (
                "extern \"C\" type Handle {}",
                "{",
                "expected `;` after an external type declaration, found `{`",
            ),
            (
                "extern \"C\" type;",
                ";",
                "expected an external type name, found `;`",
            ),
        ] {
            let source = format!("{header} fn kept() {{}}");
            let mut parser = Parser::new(Lexer::new(source.clone()));
            let program = parser.parse_program();
            assert_eq!(
                parser.diagnostics,
                vec![Diagnostic::new(message, source_span(&source, site))],
                "{source}"
            );
            assert!(program.extern_types.is_empty());
            assert!(program.extern_functions.is_empty());
            assert_eq!(program.functions.len(), 1, "{source}");
            assert_eq!(program.functions[0].name.value, "kept");
        }
    }

    #[test]
    fn test_let_statements() {
        // Cytlusはトップレベル文を持たない（Cに合わせて宣言のみ）ため、関数本体で検証する
        let input = "
        fn main() -> i32 {
            let x = 5;
            let y: i32 = 10;
            let z = y;
            return z;
        }
        ";
        let program = parse_ok(input);

        let body = &program.functions[0].body.statements;
        assert_eq!(body.len(), 4);

        let expected = [("x", None), ("y", Some("i32")), ("z", None)];
        for (stmt, (want_name, want_type)) in body.iter().zip(expected) {
            match stmt {
                Statement::Let {
                    name, value_type, ..
                } => {
                    assert_eq!(name.value, want_name);
                    assert_eq!(value_type.as_ref().map(named_type_name), want_type);
                }
                other => panic!("Expected Let statement, got {:?}", other),
            }
        }
    }

    #[test]
    fn test_let_mutability() {
        let input = "
        fn main() -> i32 {
            let x = 5;
            let mut y = 10;
            let mut z: i32 = 20;
            return z;
        }
        ";
        let program = parse_ok(input);

        let body = &program.functions[0].body.statements;
        let expected = [
            ("x", Mutability::Immutable),
            ("y", Mutability::Mutable),
            ("z", Mutability::Mutable),
        ];
        for (stmt, (want_name, want_mutability)) in body.iter().zip(expected) {
            match stmt {
                Statement::Let {
                    name, mutability, ..
                } => {
                    assert_eq!(name.value, want_name);
                    assert_eq!(*mutability, want_mutability);
                }
                other => panic!("Expected Let statement, got {:?}", other),
            }
        }
    }

    #[test]
    fn test_parameter_mut_span() {
        let input = "fn f(mut a: i32, mut b: i32) -> i32 { return a; }";
        let mut_start = input.find("mut").expect("input contains `mut`");
        let program = parse_ok(input);

        let a = &program.functions[0].params[0];
        assert_eq!(a.binding_name().unwrap().value, "a");
        assert_eq!(
            a.mut_span,
            Some(Span {
                start: mut_start,
                end: mut_start + 3
            })
        );

        // 2番目のパラメータの `mut` も独立して読まれる（カンマ後の再パース分岐）
        let second_mut_start = input.rfind("mut").expect("input contains a second `mut`");
        let b = &program.functions[0].params[1];
        assert_eq!(b.binding_name().unwrap().value, "b");
        assert_eq!(
            b.mut_span,
            Some(Span {
                start: second_mut_start,
                end: second_mut_start + 3
            })
        );
    }

    #[test]
    fn test_parameter_without_mut_has_no_mut_span() {
        let input = "fn f(a: i32) -> i32 { return a; }";
        let program = parse_ok(input);

        let param = &program.functions[0].params[0];
        assert_eq!(param.mut_span, None);
    }

    #[test]
    fn test_mixed_mut_and_non_mut_parameters() {
        let input = "fn f(a: i32, mut b: i32) -> i32 { return a; }";
        let program = parse_ok(input);

        let params = &program.functions[0].params;
        assert_eq!(params[0].binding_name().unwrap().value, "a");
        assert_eq!(params[0].mut_span, None);
        assert_eq!(params[1].binding_name().unwrap().value, "b");
        assert!(params[1].mut_span.is_some());
    }

    #[test]
    fn test_function_parsing() {
        let input = "fn add(x: i32, y: i32) -> i32 { return x + y; }";
        let program = parse_ok(input);

        assert_eq!(program.functions.len(), 1);
        let func = &program.functions[0];
        assert_eq!(func.name.value, "add");
        assert_eq!(func.params.len(), 2);
        assert_eq!(func.params[0].binding_name().unwrap().value, "x");
        assert_eq!(named_type_name(&func.params[0].param_type), "i32");
        assert_eq!(func.return_type.as_ref().map(named_type_name), Some("i32"));
        assert_eq!(func.body.statements.len(), 1);

        match &func.body.statements[0] {
            Statement::Return {
                return_value: Some(val),
                ..
            } => match val {
                Expression::Infix {
                    left,
                    operator,
                    right,
                    ..
                } => {
                    assert_eq!(operator, "+");
                    assert_eq!(ident_name(left), "x");
                    assert_eq!(ident_name(right), "y");
                }
                _ => panic!("Expected infix expression"),
            },
            _ => panic!("Expected return statement"),
        }
    }

    #[test]
    fn test_operator_precedence() {
        let input = "fn main() {
            let a = 1 + 2 * 3;
            let b = 1 + 2 + 3;
            let c = 1 * 2 * 3;
        }";
        let program = parse_ok(input);
        let stmt = &program.functions[0].body.statements[0];

        if let Statement::Let { value, .. } = stmt {
            // 1 + 2 * 3 は 1 + (2 * 3) に結合すること
            match value {
                Expression::Infix {
                    left,
                    operator,
                    right,
                    ..
                } => {
                    assert_eq!(operator, "+");
                    assert_eq!(int_value(left), 1);
                    match &**right {
                        Expression::Infix {
                            left: l2,
                            operator: op2,
                            right: r2,
                            ..
                        } => {
                            assert_eq!(op2, "*");
                            assert_eq!(int_value(l2), 2);
                            assert_eq!(int_value(r2), 3);
                        }
                        _ => panic!("Expected right to be multiply"),
                    }
                }
                _ => panic!("Expected infix +"),
            }
        } else {
            panic!("Expected Let statement");
        }
    }

    /// `fn main() { let value = <source>; }` をパースし、各`(source, expected)`について
    /// 値の構文木の形(`expression_shape`)を比較します。優先順位・結合方向を固定する複数の
    /// テストが同じ手順を繰り返すため共通化します。
    fn assert_let_shapes(cases: &[(&str, &str)]) {
        for (source, expected) in cases {
            let program = parse_ok(&format!("fn main() {{ let value = {source}; }}"));
            let Statement::Let { value, .. } = &program.functions[0].body.statements[0] else {
                panic!("expected a let statement for {source}");
            };

            assert_eq!(&expression_shape(value), expected, "{source}");
        }
    }

    #[test]
    fn shift_precedence_is_between_comparison_and_sum_and_is_left_associative() {
        assert_let_shapes(&[
            ("1 + 2 << 3", "((1 + 2) << 3)"),
            ("1 << 2 + 3", "(1 << (2 + 3))"),
            ("a < b << c", "(a < (b << c))"),
            ("2 * 1 << 3", "((2 * 1) << 3)"),
            ("a << b << c", "((a << b) << c)"),
        ]);
    }

    #[test]
    fn bitwise_binary_precedence_relations() {
        // `&` > `^` > `|`、3つともshiftより弱く比較より強い（design.md BitwiseSyntax）。
        assert_let_shapes(&[
            // `&` は `^` より強い
            ("a & b ^ c", "((a & b) ^ c)"),
            ("a ^ b & c", "(a ^ (b & c))"),
            // `^` は `|` より強い
            ("a ^ b | c", "((a ^ b) | c)"),
            ("a | b ^ c", "(a | (b ^ c))"),
            // `&` は `|` より強い
            ("a & b | c", "((a & b) | c)"),
            ("a | b & c", "(a | (b & c))"),
            // 3つともshiftより弱い
            ("a << b & c", "((a << b) & c)"),
            ("a & b << c", "(a & (b << c))"),
            ("a << b ^ c", "((a << b) ^ c)"),
            ("a ^ b << c", "(a ^ (b << c))"),
            ("a << b | c", "((a << b) | c)"),
            ("a | b << c", "(a | (b << c))"),
            // 3つとも比較より強い
            ("a < b & c", "(a < (b & c))"),
            ("a & b < c", "((a & b) < c)"),
            ("a < b ^ c", "(a < (b ^ c))"),
            ("a ^ b < c", "((a ^ b) < c)"),
            ("a < b | c", "(a < (b | c))"),
            ("a | b < c", "((a | b) < c)"),
        ]);
    }

    #[test]
    fn bitwise_not_binds_at_the_same_precedence_as_other_prefix_operators() {
        // design.md BitwiseSyntax: `~`は既存の前置演算子`-`・`!`と同じ順位（Precedence::Prefix）。
        assert_let_shapes(&[
            ("-~a", "(-(~a))"),
            ("!~a", "(!(~a))"),
            ("~!a", "(~(!a))"),
            ("~a & b", "((~a) & b)"),
        ]);
    }

    #[test]
    fn bitwise_not_binds_tighter_than_a_cast() {
        // `~a as u8` は `(~a) as u8`
        let expr = only_expression("fn f() -> i32 { ~a as u8; return 0; }");

        let (operand, target) = cast_parts(&expr);
        assert!(matches!(operand, Expression::Prefix { operator, .. } if operator == "~"));
        assert_eq!(target_name(target), "u8");
    }

    #[test]
    fn bitwise_not_wraps_a_call_rather_than_binding_inside_it() {
        // `~f(x)` は `~(f(x))`。呼び出しの `()` は前置演算子より強い順位を持つ。
        let expr = only_expression("fn f() -> i32 { ~f(x); return 0; }");

        let Expression::Prefix {
            operator, right, ..
        } = &expr
        else {
            panic!("expected a prefix root, got {expr:?}");
        };
        assert_eq!(operator, "~");
        assert!(matches!(**right, Expression::Call { .. }));
    }

    #[test]
    fn bitwise_precedence_examples_from_requirements() {
        // requirements.md Requirement 2 criteria 5-14: 本仕様の読みを構文木で固定する。
        // 順位を入れ替えた読み（Cの規則や別の順位付け）では別の構文木になる。
        assert_let_shapes(&[
            ("2 & 3 == 2", "((2 & 3) == 2)"),
            ("6 ^ 3 == 5", "((6 ^ 3) == 5)"),
            ("4 | 2 == 6", "((4 | 2) == 6)"),
            ("1 & 3 < 2", "((1 & 3) < 2)"),
            ("6 & 3 | 8", "((6 & 3) | 8)"),
            ("6 & 3 ^ 1", "((6 & 3) ^ 1)"),
            ("1 ^ 1 | 1", "((1 ^ 1) | 1)"),
            ("1 + 1 & 1", "((1 + 1) & 1)"),
            ("1 << 2 & 3", "((1 << 2) & 3)"),
            ("~0i32 & 255", "((~0) & 255)"),
        ]);
    }

    #[test]
    fn bitwise_binary_operators_are_left_associative() {
        // criterion 15: `&`・`^`・`|` は結合的で値からは結合方向を観測できないため、
        // 構文木の形で左結合を固定する（design.md BitwiseSyntax）。
        assert_let_shapes(&[
            ("a & b & c", "((a & b) & c)"),
            ("a ^ b ^ c", "((a ^ b) ^ c)"),
            ("a | b | c", "((a | b) | c)"),
        ]);
    }

    #[test]
    fn parse_infix_rejects_an_unhandled_current_token_at_its_span() {
        let source = "left;";
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let left = parser.parse_prefix().expect("identifier must parse");
        parser.next_token();
        let unhandled_span = parser.cur_token.span;

        let result = parser.parse_infix(left);

        let Err(ParseAbort::Unreported(diagnostic)) = result else {
            panic!("an unhandled infix token must produce an unreported diagnostic");
        };
        assert_eq!(diagnostic.span, unhandled_span);
        assert_eq!(diagnostic.message, "expected an infix operator, found `;`");
    }

    #[test]
    fn test_phase2_parsing() {
        let input = "
        struct Point {
            x: i32,
            y: i32,
        }

        fn main() {
            let p = Point { x: 1, y: 2 };
            if (p.x > 0) {
                return 1;
            } else {
                return 0;
            }

            while (p.y < 10) {
                p.y = p.y + 1;
            }
        }
        ";
        let program = parse_ok(input);

        assert_eq!(program.structs.len(), 1);
        assert_eq!(program.structs[0].name.value, "Point");
        assert_eq!(program.structs[0].fields.len(), 2);

        assert_eq!(program.functions.len(), 1);
        let func = &program.functions[0];

        match &func.body.statements[0] {
            Statement::Let { value, .. } => match value {
                Expression::StructLiteral { name, fields, .. } => {
                    assert_eq!(name.value, "Point");
                    assert_eq!(fields.len(), 2);
                }
                _ => panic!("Expected StructLiteral"),
            },
            _ => panic!("Expected Let"),
        }

        match &func.body.statements[1] {
            Statement::Expression { expression, .. } => match expression {
                Expression::If { alternative, .. } => {
                    assert!(alternative.is_some());
                }
                _ => panic!("Expected If expression"),
            },
            _ => panic!("Expected Expression statement for If"),
        }

        match &func.body.statements[2] {
            Statement::While { .. } => {}
            _ => panic!("Expected While statement"),
        }
    }

    #[test]
    fn test_logical_operator_precedence() {
        // && は || より強く結合し、比較演算子は両者より強く結合すること
        let input = "fn main() { let a = 1 == 1 || 2 == 2 && 3 == 3; }";
        let program = parse_ok(input);

        let Statement::Let { value, .. } = &program.functions[0].body.statements[0] else {
            panic!("Expected Let statement");
        };

        match value {
            Expression::Infix {
                left,
                operator,
                right,
                ..
            } => {
                assert_eq!(operator, "||");
                match &**left {
                    Expression::Infix { operator: op2, .. } => assert_eq!(op2, "=="),
                    other => panic!("Expected == on the left of ||, got {:?}", other),
                }
                match &**right {
                    Expression::Infix { operator: op2, .. } => assert_eq!(op2, "&&"),
                    other => panic!("Expected && on the right of ||, got {:?}", other),
                }
            }
            other => panic!("Expected infix ||, got {:?}", other),
        }
    }

    #[test]
    fn test_else_if_chain() {
        let input = "fn main() {
            if (1 == 1) { let a = 1; }
            else if (2 == 2) { let b = 2; }
            else if (3 == 3) { let c = 3; }
            else { let d = 4; }
        }";
        let program = parse_ok(input);

        let body = &program.functions[0].body.statements;
        assert_eq!(body.len(), 1);

        // else if は「if式ひとつだけを含むブロック」として入れ子になる
        let mut alt = match &body[0] {
            Statement::Expression {
                expression: Expression::If { alternative, .. },
                ..
            } => alternative.as_ref().expect("expected an else branch"),
            other => panic!("Expected If statement, got {:?}", other),
        };

        let mut nested_ifs = 0;
        while let [
            Statement::Expression {
                expression: Expression::If { alternative, .. },
                ..
            },
        ] = alt.statements.as_slice()
        {
            nested_ifs += 1;
            alt = alternative.as_ref().expect("expected an else branch");
        }

        assert_eq!(nested_ifs, 2);
        // 最終的な else は if 式ではなく通常のブロック
        assert!(matches!(alt.statements.as_slice(), [Statement::Let { .. }]));
    }

    #[test]
    fn test_consecutive_block_statements() {
        // ブロックで終わる文が同種で連続しても、次の文の先頭トークンを捨てないこと
        let input = "fn main() {
            if (1 == 1) { let a = 1; }
            if (2 == 2) { let b = 2; }
            while (3 == 3) { let c = 3; }
            while (4 == 4) { let d = 4; }
        }";
        let program = parse_ok(input);

        let body = &program.functions[0].body.statements;
        assert_eq!(body.len(), 4);
        assert!(matches!(
            body[0],
            Statement::Expression {
                expression: Expression::If { .. },
                ..
            }
        ));
        assert!(matches!(
            body[1],
            Statement::Expression {
                expression: Expression::If { .. },
                ..
            }
        ));
        assert!(matches!(body[2], Statement::While { .. }));
        assert!(matches!(body[3], Statement::While { .. }));
    }

    #[test]
    fn reports_exactly_one_diagnostic_for_a_single_syntax_error() {
        // 同期処理が無いとトップレベルまで巻き戻り、二次エラーが大量に出る
        let input = "fn main() -> i32 {\n    let = 5;\n    return 0;\n}\n";
        let mut p = Parser::new(Lexer::new(input.to_string()));
        p.parse_program();

        assert_eq!(
            p.diagnostics.len(),
            1,
            "expected exactly one diagnostic, got {:?}",
            p.diagnostics
        );
        assert!(
            p.diagnostics[0]
                .message
                .contains("a variable name after `let`"),
            "unexpected message: {}",
            p.diagnostics[0].message
        );
    }

    #[test]
    fn binding_patterns_report_once_at_the_first_token_and_recover() {
        let let_pattern = "patterns are not supported in `let`; use a flat list of names";
        let param_pattern = "patterns are not supported in function parameters";
        for (broken, form, token_len, message) in [
            (
                "fn f() { let &x = e; }",
                "&",
                1,
                "`mut`, `ref`, and reference patterns are not supported",
            ),
            ("fn f() { let mut (a, b) = e; }", "(a, b)", 1, let_pattern),
            ("fn f() { let mut -1 = e; }", "-1", 1, let_pattern),
            (
                "fn f() { let (a, field.x) = e; }",
                ".x",
                1,
                "constant patterns are not supported",
            ),
            (
                "fn f() { let Left(x) = e; }",
                "Left",
                4,
                "a variant pattern must be written as `Type::Variant(...)`",
            ),
            (
                "fn f(mut (a, b): (i32, i32)) {}",
                "(a, b)",
                1,
                param_pattern,
            ),
            (
                "fn f(a: i32, mut false: bool) {}",
                "false",
                5,
                param_pattern,
            ),
        ] {
            let source = format!("{broken}\nfn kept() {{}}");
            let mut parser = Parser::new(Lexer::new(source.clone()));
            let program = parser.parse_program();

            assert_eq!(
                parser.diagnostics.len(),
                1,
                "{source}: {:?}",
                parser.diagnostics
            );
            assert_eq!(parser.diagnostics[0].message, message, "{source}");
            let start = source.find(form).unwrap();
            assert_eq!(
                parser.diagnostics[0].span,
                Span::new(start, start + token_len),
                "{source}"
            );
            assert_eq!(program.functions.len(), 1, "{source}");
            assert_eq!(program.functions[0].name.value, "kept", "{source}");
        }
    }

    #[test]
    fn pattern_let_syntax_is_accepted_by_parser() {
        for broken in [
            "fn f() { let (a, (b, c)) = e; }",
            "fn f() { let E::V(x) = e; }",
            "fn f() { let 0 = x; }",
            "fn f() { let [x] = xs; }",
            "fn f() { let (a, true) = e; }",
            "fn f() { let left | right = e; }",
            "fn f() { let ((a, b), c) = ((1, 2), 3); }",
            "fn f() { let (a, b): (i32, i32) = (1, 2); }",
            "fn f() { let (_, b) = (1, 2); }",
            "fn f() { let (a, _) = (1, 2); }",
        ] {
            let source = format!("{broken}\nfn kept() {{}}");
            let mut parser = Parser::new(Lexer::new(source.clone()));
            let program = parser.parse_program();

            assert_eq!(
                parser.diagnostics.len(),
                0,
                "{source}: {:?}",
                parser.diagnostics
            );
            assert_eq!(program.functions.len(), 2, "{source}");
            assert_eq!(program.functions[0].name.value, "f", "{source}");
            assert!(matches!(
                program.functions[0].body.statements[0],
                Statement::PatternLet { .. }
            ));
            assert_eq!(program.functions[1].name.value, "kept", "{source}");
        }
    }

    #[test]
    fn pattern_parameter_syntax_is_accepted_by_parser() {
        for broken in [
            "fn f((a, b): (i32, i32)) {}",
            "fn f(E::V(x): E) {}",
            "fn f((a, (b, c)): (i32, (i32, i32))) {}",
            "fn f([a, b]: [i32; 2]) {}",
        ] {
            let source = format!("{broken}\nfn kept() {{}}");
            let mut parser = Parser::new(Lexer::new(source.clone()));
            let program = parser.parse_program();

            assert_eq!(
                parser.diagnostics.len(),
                0,
                "{source}: {:?}",
                parser.diagnostics
            );
            assert_eq!(program.functions.len(), 2, "{source}");
            assert_eq!(program.functions[0].name.value, "f", "{source}");
            assert_eq!(program.functions[1].name.value, "kept", "{source}");
        }
    }

    #[test]
    fn export_and_extern_reject_parameter_patterns() {
        let param_pattern = "patterns are not supported in function parameters";
        for (source, form, len) in [
            (
                "#[export] fn f((a, b): (i32, i32)) {}\nfn kept() {}",
                "(a, b)",
                1,
            ),
            (
                "extern \"C\" fn f((a, b): (i32, i32));\nfn kept() {}",
                "(a, b)",
                1,
            ),
        ] {
            let mut parser = Parser::new(Lexer::new(source.to_string()));
            let program = parser.parse_program();
            assert_eq!(parser.diagnostics.len(), 1, "{source}");
            assert_eq!(parser.diagnostics[0].message, param_pattern, "{source}");
            let start = source.find(form).unwrap();
            assert_eq!(
                parser.diagnostics[0].span,
                Span::new(start, start + len),
                "{source}"
            );
            assert_eq!(program.functions.len(), 1, "{source}");
            assert_eq!(program.functions[0].name.value, "kept", "{source}");
        }
    }

    #[test]
    fn recovers_and_reports_each_broken_declaration() {
        let input = "fn a() -> i32 {\n    let = 1;\n}\n\nfn b() -> i32 {\n    let = 2;\n}\n";
        let mut p = Parser::new(Lexer::new(input.to_string()));
        p.parse_program();

        assert_eq!(
            p.diagnostics.len(),
            2,
            "expected one diagnostic per declaration, got {:?}",
            p.diagnostics
        );
    }

    #[test]
    fn keeps_parsing_declarations_after_a_broken_one() {
        let input = "fn broken( {\n}\n\nfn ok() -> i32 {\n    return 7;\n}\n";
        let mut p = Parser::new(Lexer::new(input.to_string()));
        let program = p.parse_program();

        assert!(!p.diagnostics.is_empty());
        assert!(
            program.functions.iter().any(|f| f.name.value == "ok"),
            "the declaration after the broken one should still be parsed"
        );
    }

    #[test]
    fn invalid_declaration_name_recovery_preserves_later_declarations() {
        for broken in [
            "struct 1 { x: i32 }",
            "fn 1() {}",
            "struct @ { x: i32 }",
            "fn @() {}",
            "struct",
            "fn",
        ] {
            let input =
                format!("{broken}\nstruct Kept {{ x: i32 }}\nfn kept() -> i32 {{ return 7; }}\n");
            let mut parser = Parser::new(Lexer::new(input));
            let program = parser.parse_program();

            assert_eq!(
                parser.diagnostics.len(),
                1,
                "{broken}: {:?}",
                parser.diagnostics
            );
            assert_eq!(program.structs.len(), 1, "{broken}");
            assert_eq!(program.structs[0].name.value, "Kept", "{broken}");
            assert_eq!(program.functions.len(), 1, "{broken}");
            assert_eq!(program.functions[0].name.value, "kept", "{broken}");
        }
    }

    #[test]
    fn does_not_stack_a_syntax_error_on_an_invalid_token() {
        // `@` は字句チャネルが1件報告する。構文側で重ねない
        let input = "fn main() -> i32 {\n    let x = 5 @ 3;\n    return x;\n}\n";
        let mut p = Parser::new(Lexer::new(input.to_string()));
        p.parse_program();

        assert_eq!(
            p.diagnostics.len(),
            1,
            "expected only the lexical diagnostic, got {:?}",
            p.diagnostics
        );
        assert!(
            p.diagnostics[0].message.contains("unknown character `@`"),
            "unexpected message: {}",
            p.diagnostics[0].message
        );
    }

    #[test]
    fn array_size_preserves_i64_max_in_type_syntax() {
        let valid_literal = "9223372036854775807";
        let valid_input =
            format!("fn main() -> i32 {{ let values: [i32; {valid_literal}] = []; return 0; }}");
        let program = parse_ok(&valid_input);

        match &program.functions[0].body.statements[0] {
            Statement::Let {
                value_type:
                    Some(TypeSyntax::Array {
                        element,
                        length,
                        span,
                    }),
                ..
            } => {
                assert_eq!(named_type_name(element), "i32");
                assert_eq!(length.literal_magnitude().unwrap().value(), i64::MAX as u64);
                let type_start = valid_input.find('[').unwrap();
                let type_end = valid_input[type_start..].find(']').unwrap() + type_start + 1;
                assert_eq!(*span, Span::new(type_start, type_end));
            }
            other => panic!("expected the array declaration, got {other:?}"),
        }
    }

    #[test]
    fn array_size_above_i64_max_is_one_full_span_diagnostic_and_no_program() {
        let invalid_literal = "9223372036854775808";
        let invalid_input =
            format!("fn main() -> i32 {{ let values: [i32; {invalid_literal}] = []; return 0; }}");
        let literal_start = invalid_input.find(invalid_literal).unwrap();
        let mut parser = Parser::new(Lexer::new(invalid_input));
        let program = parser.parse_program();

        assert!(
            program.functions.is_empty(),
            "a function with an invalid array-size type must not enter the Program"
        );
        assert_eq!(parser.diagnostics.len(), 1, "got {:?}", parser.diagnostics);
        assert_eq!(
            parser.diagnostics[0].span,
            crate::diagnostic::Span::new(literal_start, literal_start + invalid_literal.len())
        );
        assert!(parser.diagnostics[0].message.contains("out of range"));
    }

    #[test]
    fn integer_expression_preserves_the_token_magnitude_without_narrowing() {
        let literal = "18446744073709551615";
        let mut parser = Parser::new(Lexer::new(literal.to_string()));
        let token = parser.cur_token.clone();
        let TokenType::Int(parsed) = &token.token_type else {
            panic!("expected an integer token, got {:?}", token.token_type);
        };

        let expression = parser
            .parse_expression(Precedence::Lowest)
            .expect("u64::MAX must remain observable in the expression AST");

        match expression {
            Expression::IntegerLiteral {
                token: ast_token,
                magnitude,
            } => {
                assert_eq!(magnitude, parsed.magnitude);
                assert_eq!(magnitude.value(), u64::MAX);
                assert_eq!(ast_token.span, token.span);
            }
            other => panic!("expected an integer literal, got {other:?}"),
        }
    }

    #[test]
    fn consecutive_parentheses_preserve_outer_operators_and_tuple_elements() {
        let shallow = "fn main() -> i32 { let x = ((20 + 1) * 2, 9); return x.0; }";
        let deep = format!(
            "fn main() -> i32 {{ let x = {}((20 + 1) * 2, 9){}; return x.0; }}",
            "(".repeat(512),
            ")".repeat(512)
        );
        let compile = |source: &str| {
            crate::compile(crate::CompileInput {
                source_name: "main.cyt",
                source,
            })
            .unwrap()
        };
        assert_eq!(compile(shallow), compile(&deep));
    }

    #[test]
    fn transparent_parentheses_preserve_the_integer_root_and_source_span() {
        let literal = "9223372036854775807";
        let input = format!("(({literal}))");
        let literal_start = input.find(literal).unwrap();
        let mut parser = Parser::new(Lexer::new(input));

        let expression = parser
            .parse_expression(Precedence::Lowest)
            .expect("parenthesized integer expression must parse");

        match expression {
            Expression::IntegerLiteral { token, magnitude } => {
                assert_eq!(magnitude.value(), i64::MAX as u64);
                assert_eq!(
                    token.span,
                    Span::new(literal_start, literal_start + literal.len())
                );
            }
            other => panic!("expected transparent integer root, got {other:?}"),
        }
    }

    fn parse_ok(input: &str) -> Program {
        let mut p = Parser::new(Lexer::new(input.to_string()));
        let program = p.parse_program();
        assert!(
            p.diagnostics.is_empty(),
            "unexpected diagnostics: {:?}",
            p.diagnostics
        );
        program
    }

    fn source_span(source: &str, needle: &str) -> Span {
        let start = source.find(needle).unwrap();
        Span::new(start, start + needle.len())
    }

    #[test]
    fn trait_and_impl_declarations_keep_signatures_and_function_owners() {
        let source = "trait Empty {} pub trait Score {
            fn score(value: &mut Self) -> Self;
            fn reset();
        }
        impl tools.Score for Box<i32> {
            fn score(value: &mut Self) -> Self {}
            fn reset() {}
        }
        impl Empty for [i32; 2] { fn extra() {} }
        fn ordinary() {}";
        let program = parse_ok(source);
        let [empty, score] = program.traits.as_slice() else {
            panic!("expected two traits");
        };
        assert_eq!(empty.name.value, "Empty");
        assert!(empty.signatures.is_empty());
        assert_eq!(empty.public, None);
        assert_eq!(score.name.value, "Score");
        assert_eq!(score.module, ModuleId(0));
        assert_eq!(score.public, Some(source_span(source, "pub")));
        let [signature, reset] = score.signatures.as_slice() else {
            panic!("expected two signatures");
        };
        assert_eq!(signature.name.value, "score");
        assert!(matches!(
            &signature.params[0].param_type,
            TypeSyntax::Reference { mut_span: Some(_), referent, .. }
                if matches!(referent.as_ref(), TypeSyntax::Named { name, .. } if name == "Self")
        ));
        assert!(matches!(&signature.return_type,
            Some(TypeSyntax::Named { name, module: None, arguments, .. })
                if name == "Self" && arguments.is_empty()));
        assert_eq!(reset.name.value, "reset");
        assert_eq!(reset.return_type, None);

        let [implementation, other] = program.impls.as_slice() else {
            panic!("expected two impls");
        };
        assert_eq!(implementation.module, ModuleId(0));
        let trait_ref = implementation.trait_ref.as_ref().unwrap();
        assert_eq!(trait_ref.module.as_ref().unwrap().value, "tools");
        assert_eq!(trait_ref.name.value, "Score");
        assert_eq!(trait_ref.span, source_span(source, "tools.Score"));
        assert_eq!(
            implementation.header_span,
            source_span(source, "impl tools.Score for Box<i32>")
        );
        assert!(matches!(other.self_type, TypeSyntax::Array { .. }));
        assert_eq!(
            program
                .functions
                .iter()
                .map(|f| (f.name.value.as_str(), f.owner))
                .collect::<Vec<_>>(),
            [
                ("score", FunctionOwner::Impl(ImplId(0))),
                ("reset", FunctionOwner::Impl(ImplId(0))),
                ("extra", FunctionOwner::Impl(ImplId(1))),
                ("ordinary", FunctionOwner::TopLevel),
            ]
        );
    }

    #[test]
    fn impl_self_substitution_changes_only_the_outer_span() {
        let source = "struct Self {} impl A for Box<[i32; 2]> {
            fn method(input: &Self) -> Wrap<Self> { let value: Self = input; }
        } fn outside(x: Self) {}";
        let program = parse_ok(source);
        let TypeSyntax::Named {
            arguments: header_arguments,
            ..
        } = &program.impls[0].self_type
        else {
            panic!("expected Box in the impl header");
        };
        let method = &program.functions[0];
        let TypeSyntax::Reference { referent, .. } = &method.params[0].param_type else {
            panic!("expected a reference parameter");
        };
        let Some(TypeSyntax::Named {
            arguments: result_arguments,
            ..
        }) = &method.return_type
        else {
            panic!("expected Wrap as return type");
        };
        let Statement::Let {
            value_type: Some(local),
            ..
        } = &method.body.statements[0]
        else {
            panic!("expected an annotated local");
        };
        for (ty, spelling, offset) in [
            (referent.as_ref(), "&Self", 1),
            (&result_arguments[0], "Wrap<Self>", 5),
            (local, "value: Self", 7),
        ] {
            let start = source.find(spelling).unwrap() + offset;
            assert!(matches!(ty, TypeSyntax::Named { name, arguments, span, .. }
                if name == "Box" && arguments == header_arguments && *span == Span::new(start, start + 4)));
        }
        assert!(matches!(&program.functions[1].params[0].param_type,
            TypeSyntax::Named { name, .. } if name == "Self"));
    }

    #[test]
    fn function_bounds_follow_type_parameter_order() {
        let source = "fn f<T: A + tools.B, U, V: C>() {} fn g<X>() {}";
        let program = parse_ok(source);
        let f = &program.functions[0];
        assert_eq!(
            f.type_parameters
                .iter()
                .map(|p| p.value.as_str())
                .collect::<Vec<_>>(),
            ["T", "U", "V"]
        );
        let [t, u, v] = f.bounds.as_slice() else {
            panic!("expected one bounds list per parameter");
        };
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].name.value, "A");
        assert!(t[0].module.is_none());
        assert_eq!(t[1].module.as_ref().unwrap().value, "tools");
        assert_eq!(t[1].name.value, "B");
        assert_eq!(t[1].span, source_span(source, "tools.B"));
        assert!(u.is_empty());
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].name.value, "C");
        assert_eq!(program.functions[1].bounds, [vec![]]);

        for decl in ["struct Box<T: A> {}", "enum Box<T: A> { V }"] {
            let mut parser = Parser::new(Lexer::new(decl.to_string()));
            parser.parse_program();
            assert_eq!(parser.diagnostics.len(), 1);
            assert_eq!(
                parser.diagnostics[0].message,
                "expected `>` after the type arguments, found `:`"
            );
            assert_eq!(parser.diagnostics[0].span, source_span(decl, ":"));
        }
    }

    #[test]
    fn trait_member_diagnostics_recover_at_the_next_signature() {
        for (member, marker, message) in [
            (
                "fn bad() { if true {} }",
                "{ if",
                "trait signatures cannot have a body",
            ),
            (
                "fn bad<T>(x: [i32; 2]);",
                "<",
                "trait signatures cannot declare type parameters",
            ),
            (
                "#[unknown] fn bad();",
                "#",
                "attributes are not allowed on trait signatures",
            ),
            (
                "struct Bad {}",
                "struct",
                "expected a function signature in the trait",
            ),
            (
                "trait Nested {}",
                "trait Nested",
                "expected a function signature in the trait",
            ),
        ] {
            let source = format!("trait A {{ {member} fn kept(); }} fn after() {{}}");
            let mut parser = Parser::new(Lexer::new(source.clone()));
            let program = parser.parse_program();
            assert_eq!(
                parser.diagnostics.len(),
                1,
                "{member}: {:?}",
                parser.diagnostics
            );
            assert_eq!(parser.diagnostics[0].message, message);
            assert_eq!(
                parser.diagnostics[0].span.start,
                source.find(marker).unwrap()
            );
            assert_eq!(program.traits.len(), 1);
            assert_eq!(program.traits[0].signatures.len(), 1);
            assert_eq!(program.traits[0].signatures[0].name.value, "kept");
            assert_eq!(program.functions[0].name.value, "after");
        }

        let source = "trait Bad<T: Box<i32>> { fn kept(); } trait After {}";
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert_eq!(parser.diagnostics.len(), 1);
        assert_eq!(
            parser.diagnostics[0].message,
            "traits cannot declare type parameters"
        );
        assert_eq!(parser.diagnostics[0].span, source_span(source, "<"));
        assert_eq!(program.traits[0].signatures[0].name.value, "kept");
        assert_eq!(program.traits[1].name.value, "After");
    }

    #[test]
    fn impl_member_diagnostics_recover_at_the_next_function() {
        for (member, marker, message) in [
            (
                "pub fn bad() {}",
                "pub",
                "`pub` is not allowed on impl functions",
            ),
            (
                "const fn bad() {}",
                "const",
                "`const` is not allowed on impl functions",
            ),
            (
                "#[export] fn bad() {}",
                "#",
                "attributes are not allowed on impl functions",
            ),
            (
                "extern \"C\" fn bad();",
                "extern",
                "`extern` is not allowed on impl functions",
            ),
            (
                "fn bad<T>() {}",
                "<",
                "impl functions cannot declare type parameters",
            ),
        ] {
            let source = format!("impl A for i32 {{ {member} fn kept() {{}} }} fn after() {{}}");
            let mut parser = Parser::new(Lexer::new(source.clone()));
            let program = parser.parse_program();
            assert_eq!(
                parser.diagnostics.len(),
                1,
                "{member}: {:?}",
                parser.diagnostics
            );
            assert_eq!(parser.diagnostics[0].message, message);
            assert_eq!(parser.diagnostics[0].span, source_span(&source, marker));
            assert_eq!(program.functions.len(), 2);
            assert_eq!(program.functions[0].name.value, "kept");
            assert_eq!(program.functions[1].name.value, "after");
        }
    }

    #[test]
    fn trait_declaration_prefixes_and_missing_for_recover() {
        for (declaration, marker, message, traits, impls) in [
            (
                "#[export] trait A {}",
                "#",
                "attributes are not allowed on trait or impl declarations",
                1,
                0,
            ),
            (
                "#[move] impl A for i32 {}",
                "#",
                "attributes are not allowed on trait or impl declarations",
                0,
                1,
            ),
            (
                "pub impl A for i32 {}",
                "pub",
                "`pub` is not allowed before `impl`",
                0,
                1,
            ),
        ] {
            let source = format!("{declaration} fn after() {{}}");
            let mut parser = Parser::new(Lexer::new(source.clone()));
            let program = parser.parse_program();
            assert_eq!(
                parser.diagnostics.len(),
                1,
                "{declaration}: {:?}",
                parser.diagnostics
            );
            assert_eq!(parser.diagnostics[0].message, message);
            assert_eq!(parser.diagnostics[0].span, source_span(&source, marker));
            assert_eq!(program.traits.len(), traits);
            assert_eq!(program.impls.len(), impls);
            assert_eq!(program.functions.len(), 1);
            assert_eq!(program.functions[0].name.value, "after");
        }
    }

    #[test]
    fn trait_and_impl_are_contextual_in_parsing_and_recovery() {
        let program = parse_ok(
            "import impl; struct Self { trait: i32 } fn trait(impl: Self) { let Self = impl.trait; }",
        );
        assert!(program.traits.is_empty());
        assert!(program.impls.is_empty());
        assert_eq!(program.functions[0].name.value, "trait");

        for source in [
            "fn broken( trait(1); impl(2); trait Kept {} impl Kept for i32 {} fn after() {}",
            "enum Broken { #[move] pub trait Kept {} impl Kept for i32 {} fn after() {}",
        ] {
            let mut parser = Parser::new(Lexer::new(source.to_string()));
            let program = parser.parse_program();
            assert_eq!(
                parser.diagnostics.len(),
                1,
                "{source}: {:?}",
                parser.diagnostics
            );
            assert_eq!(program.traits[0].name.value, "Kept");
            assert_eq!(
                program.impls[0].trait_ref.as_ref().unwrap().name.value,
                "Kept"
            );
            assert_eq!(program.functions[0].name.value, "after");
        }
    }

    fn parse_with_diagnostics(source: &str) -> (Program, Vec<Diagnostic>) {
        let mut parser = Parser::new(Lexer::new(source.to_owned()));
        let program = parser.parse_program();
        (program, parser.diagnostics)
    }

    #[test]
    fn type_impl_headers_preserve_the_full_type() {
        let source = "struct Point {} enum State { Ready } struct Box<T> { value: T }
            impl Point {} impl State {} impl support.Point {} impl Box<i32> {}
            impl [i32; N + 1] {} impl (i32, bool) {}";
        let (program, diagnostics) = parse_with_diagnostics(source);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert!(program.functions.is_empty());
        assert_eq!(program.impls.len(), 6);
        for (implementation, written) in program.impls.iter().zip([
            "Point",
            "State",
            "support.Point",
            "Box<i32>",
            "[i32; N + 1]",
            "(i32, bool)",
        ]) {
            assert!(implementation.trait_ref.is_none());
            let header = format!("impl {written}");
            let span = source_span(source, &header);
            assert_eq!(implementation.header_span, span);
            assert_eq!(
                implementation.self_type.span(),
                Span::new(span.start + 5, span.end)
            );
        }
        let lengths = &program.const_syntax.unwrap().array_length_expressions;
        let length = source_span(source, "N + 1");
        assert_eq!(
            lengths.keys().copied().collect::<Vec<_>>(),
            [(length.start, length.end)]
        );

        let program = parse_ok("impl Box<i32> { fn kept(p: Self) {} } fn after() {}");
        assert!(program.impls[0].trait_ref.is_none());
        assert_eq!(
            program.functions[0].owner,
            crate::ast::FunctionOwner::Impl(crate::ast::ImplId(0))
        );
        assert_eq!(program.functions[1].name.value, "after");
    }

    #[test]
    fn type_impl_members_reuse_self_substitution_and_keep_public_spans() {
        let source = "struct Point {} enum State { Ready }
            impl Point { pub fn show(p: &Self) -> Self { return Self {}; } }
            impl State { fn take(s: Self) {} }";
        let (program, diagnostics) = parse_with_diagnostics(source);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "`Self` can only be used as a type here"
        );
        let [point, state] = program.functions.as_slice() else {
            panic!("expected two functions");
        };
        assert_eq!(point.owner, FunctionOwner::Impl(ImplId(0)));
        assert_eq!(point.public, Some(source_span(source, "pub")));
        assert_eq!(point.export, None);
        let TypeSyntax::Reference { referent, .. } = &point.params[0].param_type else {
            panic!("expected a reference receiver");
        };
        for (ty, expected) in [
            (referent.as_ref(), "Point"),
            (point.return_type.as_ref().unwrap(), "Point"),
            (&state.params[0].param_type, "State"),
        ] {
            assert!(matches!(ty, TypeSyntax::Named { name, .. } if name == expected));
            assert_eq!(&source[ty.span().start..ty.span().end], "Self");
        }
        assert_eq!(state.owner, FunctionOwner::Impl(ImplId(1)));
        assert_eq!(state.public, None);
        let value = diagnostics[0].span;
        assert_eq!(&source[value.start..value.end], "Self");
        assert_eq!(
            value.start,
            source.find("return Self").unwrap() + "return ".len()
        );
    }

    #[test]
    fn type_impl_rejects_forbidden_members_and_recovers_at_public_functions() {
        for (member, marker, message) in [
            (
                "pub const fn bad() {}",
                "const",
                "`const` is not allowed on impl functions",
            ),
            (
                "#[export] pub fn bad() {}",
                "#",
                "attributes are not allowed on impl functions",
            ),
            (
                "pub fn bad<T>() {}",
                "<",
                "impl functions cannot declare type parameters",
            ),
            (
                "pub extern \"C\" fn bad();",
                "extern",
                "`extern` is not allowed on impl functions",
            ),
            (
                "fn bad(",
                "fn kept",
                "expected `:` after the parameter name, found `fn`",
            ),
            (
                "#[export",
                "#",
                "attributes are not allowed on impl functions",
            ),
        ] {
            let source =
                format!("impl Point {{ {member}\npub fn kept(p: Self) {{}} }} fn after() {{}}");
            let (program, diagnostics) = parse_with_diagnostics(&source);
            assert_eq!(diagnostics.len(), 1, "{member}: {diagnostics:?}");
            assert_eq!(diagnostics[0].message, message);
            assert_eq!(diagnostics[0].span.start, source.find(marker).unwrap());
            let [kept, after] = program.functions.as_slice() else {
                panic!("{member}: {:?}", program.functions);
            };
            assert_eq!(kept.name.value, "kept");
            let start = source.find("pub fn kept").unwrap();
            assert_eq!(kept.public, Some(Span::new(start, start + 3)));
            assert_eq!(kept.owner, FunctionOwner::Impl(ImplId(0)));
            assert_eq!(after.name.value, "after");
        }
    }

    #[test]
    fn type_impl_headers_recover_after_broken_declarations() {
        for (prefix, ty) in [
            ("fn broken( impl(2); impl(i32, bool);", "[i32; N]"),
            ("fn broken( impl(2);", "(i32, bool)"),
            ("enum Broken { #[move]", "[i32; N]"),
            ("enum Broken { #[move] impl(i32, bool);", "(i32, bool)"),
        ] {
            let source = format!("{prefix} impl {ty} {{}} fn kept() {{}}");
            let (program, diagnostics) = parse_with_diagnostics(&source);
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            let [implementation] = program.impls.as_slice() else {
                panic!("{source}: {:?}", program.impls);
            };
            assert!(implementation.trait_ref.is_none());
            let span = implementation.self_type.span();
            assert_eq!(&source[span.start..span.end], ty);
            assert_eq!(program.functions[0].name.value, "kept");
        }
    }

    #[test]
    fn trait_impl_parsing_recovers_after_a_public_member() {
        let source = "trait A {} impl A for i32 {}
                      impl support.B for bool { pub fn bad() {} fn kept(v: Self) {} }";
        let (program, diagnostics) = parse_with_diagnostics(source);
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span, source_span(source, "pub"));
        assert_eq!(program.functions[0].name.value, "kept");
        assert!(
            program
                .impls
                .iter()
                .all(|implementation| implementation.trait_ref.is_some())
        );
    }

    fn expression_statement(statement: &Statement) -> &Expression {
        let Statement::Expression { expression, .. } = statement else {
            panic!("expected an expression statement");
        };
        expression
    }

    #[test]
    fn bare_return_stops_at_the_semicolon_and_preserves_the_keyword() {
        let source = "fn f() { return; return (); }";
        let program = parse_ok(source);
        let [
            Statement::Return {
                token,
                return_value: None,
            },
            Statement::Return {
                return_value: Some(Expression::UnitLiteral { .. }),
                ..
            },
        ] = program.functions[0].body.statements.as_slice()
        else {
            panic!("expected a bare return followed by a Unit value return");
        };
        let start = source.find("return").unwrap();
        assert_eq!(token.span, Span::new(start, start + "return".len()));
    }

    #[test]
    fn unit_literals_preserve_inner_spans_and_call_arity() {
        let source = "fn g() { (); (()); (x); f(); f(()); return (); }";
        let program = parse_ok(source);
        let [plain, grouped, name, empty, one, ret] =
            program.functions[0].body.statements.as_slice()
        else {
            panic!("expected five expressions and a return");
        };
        let check_unit = |expr: &Expression, start| {
            let Expression::UnitLiteral { token, close } = expr else {
                panic!("expected a unit literal: {expr:?}");
            };
            assert_eq!(token.span, Span::new(start, start + 1));
            assert_eq!(close.span, Span::new(start + 1, start + 2));
            assert_eq!(expr.span(), Span::new(start, start + 2));
        };
        check_unit(expression_statement(plain), source.find("();").unwrap());
        check_unit(
            expression_statement(grouped),
            source.find("(())").unwrap() + 1,
        );
        let x = source.find('x').unwrap();
        assert_eq!(expression_statement(name).span(), Span::new(x, x + 1));
        for (statement, text, count) in [(empty, "f()", 0), (one, "f(())", 1)] {
            let expr = expression_statement(statement);
            let Expression::Call { arguments, .. } = expr else {
                panic!("expected a call");
            };
            let start = source.find(text).unwrap();
            assert_eq!(expr.span(), Span::new(start, start + text.len()));
            assert_eq!(arguments.len(), count);
            if let [argument] = arguments.as_slice() {
                check_unit(argument, start + 2);
            }
        }
        let Statement::Return {
            return_value: Some(value),
            ..
        } = ret
        else {
            panic!("expected a return with a value");
        };
        check_unit(value, source.rfind("()").unwrap());
    }

    #[test]
    fn method_calls_preserve_postfix_binding_and_spans() {
        let source = "fn f() { a.b.c(1); xs[i].f(); -x.f(); &x.f(); x.f()?; x.f().g(); }";
        let (program, diagnostics) = parse_with_diagnostics(source);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let [member, index, negated, borrowed, propagated, chained] =
            program.functions[0].body.statements.as_slice()
        else {
            panic!("expected six expression statements");
        };
        let method = |expression: &Expression, text, receiver_text, method_name, arg_count| {
            let Expression::MethodCall {
                receiver,
                name,
                arguments,
                close,
            } = expression
            else {
                panic!("expected a method call: {expression:?}");
            };
            let span = expression.span();
            let receiver = receiver.span();
            assert_eq!(&source[span.start..span.end], text);
            assert_eq!(&source[receiver.start..receiver.end], receiver_text);
            assert_eq!(&source[close.start..close.end], ")");
            assert_eq!(name.value, method_name);
            assert_eq!(arguments.len(), arg_count);
        };
        let member = expression_statement(member);
        method(member, "a.b.c(1)", "a.b", "c", 1);
        assert!(
            matches!(member, Expression::MethodCall { receiver, arguments, .. }
            if matches!(receiver.as_ref(), Expression::MemberAccess { .. })
                && matches!(arguments[0], Expression::IntegerLiteral { .. }))
        );
        let index = expression_statement(index);
        method(index, "xs[i].f()", "xs[i]", "f", 0);
        assert!(matches!(index, Expression::MethodCall { receiver, .. }
            if matches!(receiver.as_ref(), Expression::IndexAccess { .. })));
        let Expression::Prefix {
            operator, right, ..
        } = expression_statement(negated)
        else {
            panic!("expected a prefix expression");
        };
        assert_eq!(operator, "-");
        method(right, "x.f()", "x", "f", 0);
        let Expression::ReferenceArgument { place, .. } = expression_statement(borrowed) else {
            panic!("expected a reference argument");
        };
        method(place, "x.f()", "x", "f", 0);
        let Expression::Propagate { operand, .. } = expression_statement(propagated) else {
            panic!("expected a propagation expression");
        };
        method(operand, "x.f()", "x", "f", 0);
        let chained = expression_statement(chained);
        method(chained, "x.f().g()", "x.f()", "g", 0);
        let Expression::MethodCall { receiver, .. } = chained else {
            unreachable!()
        };
        method(receiver, "x.f()", "x", "f", 0);
    }

    #[test]
    fn only_immediate_named_member_calls_use_the_method_ast() {
        let parsed =
            parse_ok("import support; fn f() { support.f(x); p.0; p.0(x); p.f; f(x); (p.f)(x); }");
        let expressions: Vec<_> = parsed.functions[0]
            .body
            .statements
            .iter()
            .map(expression_statement)
            .collect();
        let [
            qualified,
            tuple_index,
            tuple_call,
            member,
            bound,
            parenthesized,
        ] = expressions.as_slice()
        else {
            panic!("{expressions:?}");
        };
        assert!(matches!(qualified, Expression::Call { function, .. }
            if matches!(function.as_ref(), Expression::QualifiedName { module, name }
                if module.value == "support" && name.value == "f")));
        for (expression, index) in [(tuple_index, "0"), (member, "f")] {
            assert!(matches!(expression, Expression::MemberAccess { member, .. }
                if member.value == index));
        }
        for (expression, name) in [(tuple_call, "0"), (parenthesized, "f")] {
            assert!(matches!(expression, Expression::Call { function, .. }
                if matches!(function.as_ref(), Expression::MemberAccess { member, .. }
                    if member.value == name)));
        }
        assert!(matches!(bound, Expression::Call { function, .. }
            if matches!(function.as_ref(), Expression::Identifier(name) if name.value == "f")));

        let parsed = parse_ok("fn f() { p.f::<i32>(x); }");
        let call = expression_statement(&parsed.functions[0].body.statements[0]);
        assert!(
            matches!(
                call,
                Expression::Call { function, type_arguments: Some(_), .. }
                    if matches!(function.as_ref(), Expression::QualifiedName { module, name }
                        if module.value == "p" && name.value == "f")
            ),
            "{call:?}"
        );
    }

    #[test]
    fn type_impls_and_method_calls_parse_together() {
        let source = "impl Point {} fn f() { p.f(x); }";
        let program = parse_ok(source);
        assert_eq!(program.impls.len(), 1);
        assert!(program.impls[0].trait_ref.is_none());
        assert!(matches!(
            expression_statement(&program.functions[0].body.statements[0]),
            Expression::MethodCall { name, .. } if name.value == "f"
        ));
    }

    #[test]
    fn method_call_height_keeps_legacy_member_and_closing_delimiter_diagnostics() {
        use const_syntax::CONST_EXPRESSION_MAX_HEIGHT as LIMIT;

        let source = format!(
            "struct Table {{ x: [i32; p{}.f(a{})] }}",
            ".p".repeat(LIMIT - 3),
            ".a".repeat(LIMIT - 2)
        );
        let (program, diagnostics) = parse_with_diagnostics(&source);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let lengths = &program.const_syntax.unwrap().array_length_expressions;
        assert!(matches!(
            lengths.values().next(),
            Some(Expression::MethodCall { .. })
        ));

        for (expression, at_name) in [
            (format!("p{}.f(,)", ".p".repeat(LIMIT - 1)), true),
            (format!("p{}.f()", ".p".repeat(LIMIT - 2)), false),
            (format!("p.f(a{})", ".a".repeat(LIMIT - 1)), false),
        ] {
            let source = format!("struct Table {{ x: [i32; {expression}] }}");
            let (_, diagnostics) = parse_with_diagnostics(&source);
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            let offset = if at_name {
                source.rfind(".f").unwrap() + 1
            } else {
                source.rfind(')').unwrap()
            };
            assert_eq!(diagnostics[0].span, Span::new(offset, offset + 1));
            assert_eq!(
                diagnostics[0].message,
                format!("constant syntax exceeds the depth limit of {LIMIT}")
            );
        }
    }

    #[test]
    fn parenthesized_type_paths_keep_constructor_spans_and_postfix_syntax() {
        let source = "import model; fn f() { model /* a */ . E :: V (42,).x; }";
        let program = parse_ok(source);
        let Statement::Expression {
            expression: Expression::MemberAccess { object, member, .. },
            ..
        } = &program.functions[0].body.statements[0]
        else {
            panic!("expected member access");
        };
        let Expression::Constructor {
            type_name,
            name_span,
            type_arguments_span,
            variant,
            open,
            arguments,
            close,
        } = object.as_ref()
        else {
            panic!("expected legacy constructor");
        };
        assert_eq!(
            object.span(),
            source_span(source, "model /* a */ . E :: V (42,)")
        );
        assert_eq!(type_name.span(), source_span(source, "model /* a */ . E"));
        assert_eq!(*name_span, source_span(source, "E"));
        assert_eq!(*type_arguments_span, None);
        assert_eq!(variant.token.span, source_span(source, "V"));
        assert_eq!(member.value, "x");
        assert_eq!(open.start, source.find("(42").unwrap());
        let close_start = source.find(").x").unwrap();
        assert_eq!(*close, Span::new(close_start, close_start + 1));
        assert_eq!(arguments.len(), 1);
        assert_eq!(arguments[0].span(), source_span(source, "42"));
    }

    #[test]
    fn constructor_arguments_keep_the_constant_syntax_height_limit() {
        const LIMIT: usize = const_syntax::CONST_EXPRESSION_MAX_HEIGHT;
        let valid = format!(
            "struct Table {{ x: [i32; E::V(a{})] }}",
            ".a".repeat(LIMIT - 2)
        );
        parse_ok(&valid);
        let invalid = format!(
            "struct Table {{ x: [i32; E::V(a{})] }}",
            ".a".repeat(LIMIT - 1)
        );
        let (_, diagnostics) = parse_with_diagnostics(&invalid);
        let [diagnostic] = diagnostics.as_slice() else {
            panic!("{diagnostics:?}");
        };
        assert_eq!(
            diagnostic.message,
            format!("constant syntax exceeds the depth limit of {LIMIT}")
        );
        let close = invalid.rfind(')').unwrap();
        assert_eq!(diagnostic.span, Span::new(close, close + 1));
    }

    #[test]
    fn contextual_identifiers_do_not_interrupt_return_error_recovery() {
        for keyword in ["trait", "impl"] {
            let source = format!(
                "fn next() {{}}\nfn f({keyword}: i32) -> i32 {{ return {keyword} next(); }}"
            );
            let mut parser = Parser::new(Lexer::new(source.clone()));
            let program = parser.parse_program();
            let [diagnostic] = parser.diagnostics.as_slice() else {
                panic!("{source}: {:?}", parser.diagnostics);
            };
            assert_eq!(
                diagnostic.message,
                "expected `;` after the return value, found `next`"
            );
            let start = source.rfind("next").unwrap();
            assert_eq!(diagnostic.span, Span::new(start, start + "next".len()));
            assert!(program.traits.is_empty());
            assert!(program.impls.is_empty());
        }
    }

    #[test]
    fn impl_rejects_self_in_value_and_pattern_paths() {
        for body in [
            "let x = Self { field: 0 };",
            "let x = Self::V();",
            "let x = match (0) { Self::V() => 1, _ => 0 };",
        ] {
            let source = format!("impl A for i32 {{ fn bad() {{ {body} }} fn kept() {{}} }}");
            let mut parser = Parser::new(Lexer::new(source.clone()));
            let program = parser.parse_program();
            assert_eq!(
                parser.diagnostics.len(),
                1,
                "{body}: {:?}",
                parser.diagnostics
            );
            assert_eq!(
                parser.diagnostics[0].message,
                "`Self` can only be used as a type here"
            );
            assert_eq!(parser.diagnostics[0].span, source_span(&source, "Self"));
            assert_eq!(program.functions.last().unwrap().name.value, "kept");
        }
        parse_ok("impl A for i32 { fn Self() {} fn other() { Self(); let Self = 0; } }");
    }

    #[test]
    fn function_type_parameters_keep_order_and_source_locations() {
        use crate::modules::{InMemoryModuleSource, load_program};

        let root = "import tools;\nfn pair<Left, Right>(left: Left, right: Right) -> Left { return left; }";
        let tools =
            "pub fn swap<First, Second>(first: First, second: Second) -> Second { return second; }";
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("main.cyt", root);
        sources.add_file("tools.cyt", tools);
        let loaded = load_program("main.cyt", &sources).unwrap();
        for (name, path, source, expected) in [
            ("pair", "main.cyt", root, ["Left", "Right"]),
            ("swap", "tools.cyt", tools, ["First", "Second"]),
        ] {
            let function = loaded
                .program
                .functions
                .iter()
                .find(|f| f.name.value == name)
                .unwrap();
            assert_eq!(function.type_parameters.len(), expected.len());
            for (parameter, name) in function.type_parameters.iter().zip(expected) {
                let (file, span) = loaded.sources.locate(parameter.token.span);
                assert!(file.display_path.ends_with(path));
                assert_eq!(parameter.value, name);
                assert_eq!(span, source_span(source, name));
            }
        }
    }

    #[test]
    fn malformed_function_type_parameters_recover_at_the_next_declaration() {
        for (header, site) in [
            ("fn bad<>() {}", ">"),
            ("fn bad<T,>() {}", ">"),
            ("fn bad<T: Bound +>() {}", ">"),
            ("fn bad<T = i32>() {}", "="),
            ("fn bad<T, const N: i32>() {}", "const"),
            ("extern \"C\" fn bad<T>();", "<"),
        ] {
            let source = format!("{header} fn good() {{}}");
            let mut parser = Parser::new(Lexer::new(source.clone()));
            let program = parser.parse_program();
            assert_eq!(
                parser.diagnostics.len(),
                1,
                "{source}: {:?}",
                parser.diagnostics
            );
            assert_eq!(
                parser.diagnostics[0].span,
                source_span(&source, site),
                "{source}"
            );
            assert_eq!(program.functions.len(), 1);
            assert_eq!(program.functions[0].name.value, "good");
            assert!(program.functions[0].type_parameters.is_empty());
            assert!(program.extern_functions.is_empty());
        }
    }

    #[test]
    fn explicit_calls_keep_qualified_callees_and_nested_type_argument_spans() {
        let source =
            "import tools; fn main() { tools.pick::<i32, Box<Box<bool>>>(1, pick::<bool>(true)); }";
        let program = parse_ok(source);
        let [
            Statement::Expression {
                expression:
                    Expression::Call {
                        function,
                        type_arguments: Some(types),
                        arguments,
                        close,
                        ..
                    },
                ..
            },
        ] = program.functions[0].body.statements.as_slice()
        else {
            panic!("expected a direct call");
        };
        assert!(
            matches!(function.as_ref(), Expression::QualifiedName { module, name }
            if module.value == "tools" && name.value == "pick")
        );
        assert_eq!(types.span, source_span(source, "<i32, Box<Box<bool>>>"));
        let [
            first,
            TypeSyntax::Named {
                arguments: inner, ..
            },
        ] = types.arguments.as_slice()
        else {
            panic!("expected two ordered type arguments");
        };
        assert_eq!(named_type_name(first), "i32");
        let [
            TypeSyntax::Named {
                arguments: leaf, ..
            },
        ] = inner.as_slice()
        else {
            panic!("expected a nested Box");
        };
        assert_eq!(named_type_name(&leaf[0]), "bool");
        assert_eq!(leaf[0].span(), source_span(source, "bool"));
        let [
            Expression::IntegerLiteral { .. },
            Expression::Call {
                function,
                type_arguments: Some(types),
                ..
            },
        ] = arguments.as_slice()
        else {
            panic!("expected two ordered value arguments");
        };
        assert!(matches!(function.as_ref(), Expression::Identifier(name) if name.value == "pick"));
        let start = source.find("<bool>(true)").unwrap();
        assert_eq!(types.span, Span::new(start, start + "<bool>".len()));
        let end = source.find(");").unwrap();
        assert_eq!(*close, Span::new(end, end + 1));
    }

    #[test]
    fn generic_function_syntax_preserves_comparisons_and_constructors() {
        assert_eq!(
            expression_shape(&only_expression("fn main() { f<A>(x); }")),
            "((f < A) > x)"
        );
        assert_eq!(
            expression_shape(&only_expression("fn main() { a >> b; }")),
            "(a >> b)"
        );
        assert!(matches!(
            only_expression("fn main() { Wrap::<i32> { value: 1 }; }"),
            Expression::StructLiteral { .. }
        ));
        assert!(matches!(
            only_expression("fn main() { Choice::<i32>::Value(1); }"),
            Expression::Constructor { .. }
        ));
        assert!(matches!(
            only_expression("fn main() { match(value) { Choice::Value(x) => x }; }"),
            Expression::Match { .. }
        ));
    }

    #[test]
    fn malformed_explicit_calls_report_the_offending_type_argument() {
        for (expression, site) in [
            ("f::<>()", ">"),
            ("f::<i32,>()", ">"),
            ("f::<_>()", "_"),
            ("f::<Box<[_; 1]>>()", "_"),
            ("f::<i32>", "<i32>"),
        ] {
            let source = format!("fn main() {{ let value = {expression}; }}");
            let mut parser = Parser::new(Lexer::new(source.clone()));
            parser.parse_program();
            assert_eq!(parser.diagnostics.len(), 1, "{source}");
            assert_eq!(
                parser.diagnostics[0].span,
                source_span(&source, site),
                "{source}"
            );
        }
    }

    fn named_type_name(ty: &TypeSyntax) -> &str {
        match ty {
            TypeSyntax::Named { name, .. } => name,
            other => panic!("expected a named type, got {other:?}"),
        }
    }

    #[test]
    fn all_annotation_positions_accept_the_same_named_type_set() {
        let type_names = [
            "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "f32", "f64", "bool", "Point",
        ];

        for type_name in type_names {
            let source = format!(
                "struct Point {{ value: i32 }}\n\
                 struct Holder {{ field: {type_name} }}\n\
                 fn use_type(param: {type_name}) -> {type_name} {{\n\
                     let local: {type_name} = 0;\n\
                     return local;\n\
                 }}"
            );
            let program = parse_ok(&source);
            let function = &program.functions[0];
            let holder = program
                .structs
                .iter()
                .find(|definition| definition.name.value == "Holder")
                .expect("Holder must be parsed");
            let Statement::Let {
                value_type: Some(local_type),
                ..
            } = &function.body.statements[0]
            else {
                panic!("local annotation must be preserved");
            };

            assert_eq!(named_type_name(local_type), type_name, "let position");
            assert_eq!(
                named_type_name(&function.params[0].param_type),
                type_name,
                "parameter position"
            );
            assert_eq!(
                named_type_name(&holder.fields[0].field_type),
                type_name,
                "field position"
            );
            assert_eq!(
                function.return_type.as_ref().map(named_type_name),
                Some(type_name),
                "return position"
            );
        }
    }

    #[test]
    fn parameter_and_return_positions_accept_array_type_syntax() {
        let program = parse_ok("fn arrays(param: [[i32; 3]; 2]) -> [bool; 4] { return param; }");
        let function = &program.functions[0];

        assert!(matches!(
            function.params[0].param_type,
            TypeSyntax::Array { .. }
        ));
        assert!(matches!(
            function.return_type,
            Some(TypeSyntax::Array { .. })
        ));
    }

    #[test]
    fn omitted_return_type_is_preserved_as_absence() {
        let program = parse_ok("fn no_return_type() { return 0; }");

        assert_eq!(program.functions[0].return_type, None);
    }

    #[test]
    fn non_type_token_in_each_annotation_position_reports_one_diagnostic() {
        let cases = [
            "fn bad() { let value: 123 = 0; }",
            "fn bad(param: 123) { return 0; }",
            "struct Bad { field: 123 }",
            "fn bad() -> 123 { return 0; }",
        ];

        for source in cases {
            let invalid_start = source.find("123").expect("case must contain the token");
            let mut parser = Parser::new(Lexer::new(source.to_string()));
            parser.parse_program();

            assert_eq!(
                parser.diagnostics.len(),
                1,
                "expected one diagnostic for {source:?}, got {:?}",
                parser.diagnostics
            );
            assert_eq!(
                parser.diagnostics[0].span,
                Span::new(invalid_start, invalid_start + 3),
                "diagnostic must point to the non-type token in {source:?}"
            );
        }
    }

    fn ident_name(expr: &Expression) -> &str {
        match expr {
            Expression::Identifier(ident) => &ident.value,
            other => panic!("Expected identifier, got {:?}", other),
        }
    }

    fn int_value(expr: &Expression) -> u64 {
        match expr {
            Expression::IntegerLiteral { magnitude, .. } => magnitude.value(),
            other => panic!("Expected integer literal, got {:?}", other),
        }
    }

    fn expression_shape(expr: &Expression) -> String {
        match expr {
            Expression::Identifier(identifier) => identifier.value.clone(),
            Expression::IntegerLiteral { magnitude, .. } => magnitude.value().to_string(),
            Expression::Infix {
                left,
                operator,
                right,
                ..
            } => format!(
                "({} {operator} {})",
                expression_shape(left),
                expression_shape(right)
            ),
            Expression::Prefix {
                operator, right, ..
            } => format!("({operator}{})", expression_shape(right)),
            other => panic!(
                "expected an identifier, integer, prefix, or infix expression, got {other:?}"
            ),
        }
    }

    // --- 4位置が共有する再帰的な型構文の入口 ---
    //
    // 4位置の統合テストに加え、入口自身の再帰契約とSpanを直接検証する。

    /// 型注釈の直前に `:` を置き、型を peek 位置から読み始めます。
    /// 型字面は常にバイト位置 1 から始まります。
    fn type_parser(source: &str) -> Parser {
        Parser::new(Lexer::new(format!(":{source}")))
    }

    fn parse_type(source: &str) -> PResult<TypeSyntax> {
        type_parser(source).parse_type_syntax("a type")
    }

    fn named_type(name: &str, start: usize, end: usize) -> TypeSyntax {
        TypeSyntax::Named {
            name: name.to_string(),
            module: None,
            arguments: Vec::new(),
            span: Span::new(start, end),
        }
    }

    #[test]
    fn type_syntax_entry_reads_a_named_type_with_its_span() {
        assert_eq!(parse_type("i32").unwrap(), named_type("i32", 1, 4));
        assert_eq!(parse_type("bool").unwrap(), named_type("bool", 1, 5));
        // 構造体名も字句としては同じ扱いで、実在するかは意味解析が判定する
        assert_eq!(parse_type("Point").unwrap(), named_type("Point", 1, 6));
    }

    #[test]
    fn type_syntax_entry_spans_the_whole_array_literal() {
        let ty = parse_type("[i32; 3]").unwrap();

        let TypeSyntax::Array {
            element,
            length,
            span,
        } = &ty
        else {
            panic!("expected an array type, got {ty:?}");
        };
        assert_eq!(*span, Span::new(1, 9));
        assert_eq!(**element, named_type("i32", 2, 5));
        assert_eq!(length.literal_magnitude().unwrap().value(), 3);
        assert_eq!(length.span(), Span::new(7, 8));
    }

    #[test]
    fn type_syntax_entry_reads_nested_arrays_outside_in() {
        let ty = parse_type("[[i32; 3]; 2]").unwrap();

        let TypeSyntax::Array {
            element,
            length,
            span,
        } = &ty
        else {
            panic!("expected an outer array, got {ty:?}");
        };
        assert_eq!(*span, Span::new(1, 14));
        assert_eq!(length.literal_magnitude().unwrap().value(), 2);
        assert_eq!(length.span(), Span::new(12, 13));

        let TypeSyntax::Array {
            element,
            length,
            span,
        } = &**element
        else {
            panic!("expected an inner array, got {element:?}");
        };
        assert_eq!(*span, Span::new(2, 10));
        assert_eq!(length.literal_magnitude().unwrap().value(), 3);
        assert_eq!(length.span(), Span::new(8, 9));
        assert_eq!(**element, named_type("i32", 3, 6));
    }

    #[test]
    fn type_syntax_entry_reports_a_non_type_token_at_its_own_position() {
        let Err(ParseAbort::Unreported(diagnostic)) = parse_type("123") else {
            panic!("a non-type token must produce an unreported diagnostic");
        };

        assert_eq!(diagnostic.span, Span::new(1, 4));
    }

    #[test]
    fn type_syntax_entry_reports_a_non_type_array_element_at_its_own_position() {
        let Err(ParseAbort::Unreported(diagnostic)) = parse_type("[123; 3]") else {
            panic!("a non-type element must produce an unreported diagnostic");
        };

        assert_eq!(diagnostic.span, Span::new(2, 5));
    }

    #[test]
    fn type_syntax_entry_does_not_stack_a_diagnostic_on_a_lexically_invalid_token() {
        // 字句チャネルが既に記録した位置へ構文エラーを重ねない契約を、新しい入口でも守る
        let mut parser = type_parser("1foo");

        let result = parser.parse_type_syntax("a type");

        assert!(
            matches!(result, Err(ParseAbort::Reported)),
            "got {result:?}"
        );
        assert_eq!(parser.diagnostics.len(), 1);
    }

    /// 型字面のうち、指定した部分文字列が占める位置を返します。
    /// 先頭の `:` の分だけずれるため、位置は常に元のソースから引き当てます。
    fn span_of(source: &str, needle: &str) -> Span {
        let prefixed = format!(":{source}");
        let start = prefixed
            .find(needle)
            .expect("needle must appear in the source");
        Span::new(start, start + needle.len())
    }

    const LEGACY_MAX: &str = "9223372036854775807";
    const ABOVE_LEGACY_MAX: &str = "9223372036854775808";

    #[test]
    fn type_syntax_entry_accepts_an_array_length_at_the_upper_bound() {
        let source = format!("[i32; {LEGACY_MAX}]");

        let ty = parse_type(&source).unwrap();

        let TypeSyntax::Array { length, .. } = &ty else {
            panic!("expected an array type, got {ty:?}");
        };
        assert_eq!(length.literal_magnitude().unwrap().value(), i64::MAX as u64);
        assert_eq!(length.span(), span_of(&source, LEGACY_MAX));
    }

    #[test]
    fn type_syntax_entry_rejects_an_array_length_just_above_the_upper_bound() {
        let source = format!("[i32; {ABOVE_LEGACY_MAX}]");
        let mut parser = type_parser(&source);

        let result = parser.parse_type_syntax("a type");

        let Err(ParseAbort::Unreported(diagnostic)) = result else {
            panic!("a length above the bound must produce an unreported diagnostic");
        };
        assert_eq!(diagnostic.span, span_of(&source, ABOVE_LEGACY_MAX));
        assert_eq!(
            diagnostic.message,
            LexErrorKind::NumericLiteralOutOfRange.message()
        );
        // 中断は呼び出し側が回復境界で1回だけ記録するため、この時点では未記録である
        assert!(parser.diagnostics.is_empty());
    }

    #[test]
    fn type_syntax_entry_applies_the_upper_bound_to_the_inner_dimension() {
        // 再帰する各次元が同じヘルパを通ることを、内側だけが超過するケースで確かめる
        let source = format!("[[i32; {ABOVE_LEGACY_MAX}]; 2]");
        let mut parser = type_parser(&source);

        let result = parser.parse_type_syntax("a type");

        let Err(ParseAbort::Unreported(diagnostic)) = result else {
            panic!("an inner length above the bound must be rejected");
        };
        assert_eq!(diagnostic.span, span_of(&source, ABOVE_LEGACY_MAX));
        assert!(parser.diagnostics.is_empty());
    }

    #[test]
    fn type_syntax_entry_applies_the_upper_bound_to_the_outer_dimension() {
        // 外側だけが超過する場合は、超過した次元の字面だけを指す
        let source = format!("[[i32; 3]; {ABOVE_LEGACY_MAX}]");
        let mut parser = type_parser(&source);

        let result = parser.parse_type_syntax("a type");

        let Err(ParseAbort::Unreported(diagnostic)) = result else {
            panic!("an outer length above the bound must be rejected");
        };
        assert_eq!(diagnostic.span, span_of(&source, ABOVE_LEGACY_MAX));
        assert!(parser.diagnostics.is_empty());
    }

    #[test]
    fn type_syntax_entry_accepts_every_dimension_at_the_upper_bound() {
        let source = format!("[[i32; {LEGACY_MAX}]; {LEGACY_MAX}]");

        let ty = parse_type(&source).unwrap();

        let TypeSyntax::Array {
            element, length, ..
        } = &ty
        else {
            panic!("expected an outer array, got {ty:?}");
        };
        assert_eq!(length.literal_magnitude().unwrap().value(), i64::MAX as u64);

        let TypeSyntax::Array { length, .. } = &**element else {
            panic!("expected an inner array, got {element:?}");
        };
        assert_eq!(length.literal_magnitude().unwrap().value(), i64::MAX as u64);
    }

    #[test]
    fn type_syntax_entry_requires_the_separator_and_the_closing_bracket() {
        assert!(matches!(
            parse_type("[i32 3]"),
            Err(ParseAbort::Unreported(_))
        ));
        assert!(matches!(
            parse_type("[i32; 3"),
            Err(ParseAbort::Unreported(_))
        ));
    }

    // --- 明示変換 `as` の構文（Task 4.1） ---

    /// 関数の中の最初の式文の式を返します。
    fn only_expression(source: &str) -> Expression {
        let program = parse_ok(source);
        match &program.functions[0].body.statements[0] {
            Statement::Expression { expression, .. } => expression.clone(),
            other => panic!("expected an expression statement, got {other:?}"),
        }
    }

    fn cast_parts(expr: &Expression) -> (&Expression, &TypeSyntax) {
        match expr {
            Expression::Cast {
                operand, target, ..
            } => (operand, target),
            other => panic!("expected a cast, got {other:?}"),
        }
    }

    fn target_name(target: &TypeSyntax) -> &str {
        match target {
            TypeSyntax::Named { name, .. } => name,
            other => panic!("expected a named type, got {other:?}"),
        }
    }

    #[test]
    fn a_cast_binds_tighter_than_a_binary_operator() {
        // `a + b as i64` は `a + (b as i64)`
        let expr = only_expression("fn f() -> i32 { a + b as i64; return 0; }");

        let Expression::Infix { left, right, .. } = &expr else {
            panic!("expected an infix root, got {expr:?}");
        };
        assert!(matches!(**left, Expression::Identifier(_)));
        let (operand, target) = cast_parts(right);
        assert!(matches!(operand, Expression::Identifier(_)));
        assert_eq!(target_name(target), "i64");
    }

    #[test]
    fn a_cast_binds_tighter_than_an_assignment() {
        // `x = y as i64` は `x = (y as i64)`
        let expr = only_expression("fn f() -> i32 { x = y as i64; return 0; }");

        let Expression::Assign { value, .. } = &expr else {
            panic!("expected an assignment root, got {expr:?}");
        };
        assert_eq!(target_name(cast_parts(value).1), "i64");
    }

    #[test]
    fn a_unary_operator_binds_tighter_than_a_cast() {
        // `-1 as u8` は `(-1) as u8`
        let expr = only_expression("fn f() -> i32 { -1 as u8; return 0; }");

        let (operand, target) = cast_parts(&expr);
        assert!(matches!(operand, Expression::Prefix { .. }));
        assert_eq!(target_name(target), "u8");
    }

    #[test]
    fn consecutive_casts_group_from_the_left() {
        // `x as i64 as u8` は `(x as i64) as u8`
        let expr = only_expression("fn f() -> i32 { x as i64 as u8; return 0; }");

        let (outer_operand, outer_target) = cast_parts(&expr);
        assert_eq!(target_name(outer_target), "u8");
        assert_eq!(target_name(cast_parts(outer_operand).1), "i64");
    }

    #[test]
    fn postfix_forms_bind_tighter_than_a_cast() {
        for (source, expected) in [
            ("fn f() -> i32 { g() as i32; return 0; }", "call"),
            ("fn f() -> i32 { p.x as i32; return 0; }", "member"),
            ("fn f() -> i32 { a[0] as i32; return 0; }", "index"),
        ] {
            let expr = only_expression(source);
            let (operand, target) = cast_parts(&expr);

            assert_eq!(target_name(target), "i32", "{source}");
            let shape = match operand {
                Expression::Call { .. } => "call",
                Expression::MemberAccess { .. } => "member",
                Expression::IndexAccess { .. } => "index",
                other => panic!("{source}: unexpected operand {other:?}"),
            };
            assert_eq!(shape, expected, "{source}");
        }
    }

    #[test]
    fn a_cast_target_uses_the_same_type_syntax_as_an_annotation() {
        let expr = only_expression("fn f() -> i32 { x as [i32; 3]; return 0; }");

        let (_, target) = cast_parts(&expr);
        assert!(matches!(target, TypeSyntax::Array { .. }), "{target:?}");
    }

    #[test]
    fn a_cast_spans_from_its_operand_to_its_target() {
        let source = "fn f() -> i32 { x as i64; return 0; }";
        let expr = only_expression(source);

        let start = source.find("x as i64").expect("the cast must occur");
        assert_eq!(expr.span(), Span::new(start, start + "x as i64".len()));
    }

    #[test]
    fn as_is_reserved_and_cannot_be_a_declaration_name() {
        for source in [
            "fn main() -> i32 { let as: i32 = 1; return 0; }",
            "fn as() -> i32 { return 0; }",
            "fn f(as: i32) -> i32 { return 0; }",
            "struct as { x: i32 }",
            "struct S { as: i32 }",
        ] {
            let mut parser = Parser::new(Lexer::new(source.to_string()));
            parser.parse_program();

            assert!(!parser.diagnostics.is_empty(), "{source}");
        }
    }

    #[test]
    fn an_if_in_a_value_position_parses_as_a_cast_free_expression() {
        for source in [
            "fn main() -> i32 { let x: i32 = if true { 1 } else { 2 }; return 0; }",
            "fn main() -> i32 { return if true { 1 } else { 2 }; }",
            "fn f(a: i32) -> i32 { return a; }\nfn main() -> i32 { return f(if true { 1 } else { 2 }); }",
            "fn main() -> i32 { let y: i32 = 0; y = if true { 1 } else { 2 }; return y; }",
        ] {
            let mut parser = Parser::new(Lexer::new(source.to_string()));
            parser.parse_program();

            assert!(
                parser.diagnostics.is_empty(),
                "{source}: {:?}",
                parser.diagnostics
            );
        }
    }

    #[test]
    fn an_if_statement_still_parses_without_a_trailing_semicolon() {
        for source in [
            "fn main() -> i32 { if true { return 1; } return 0; }",
            "fn main() -> i32 { if true { return 1; } else { return 2; } }",
            "fn main() -> i32 { if true { return 1; } else if false { return 2; } else { return 3; } }",
            "fn main() -> i32 { if true { return 1; } if false { return 2; } return 0; }",
            "fn main() -> i32 { while true { if true { return 1; } } return 0; }",
        ] {
            let mut parser = Parser::new(Lexer::new(source.to_string()));
            let program = parser.parse_program();

            assert!(
                parser.diagnostics.is_empty(),
                "{source}: {:?}",
                parser.diagnostics
            );
            assert_eq!(program.functions.len(), 1, "{source}");
        }
    }

    #[test]
    fn break_and_continue_parse_as_statements_when_followed_by_semicolon() {
        for (source, is_break) in [
            ("fn main() { break; }", true),
            ("fn main() { continue; }", false),
            ("fn main() { while true { break; } }", true),
            ("fn main() { while true { continue; } }", false),
            ("fn main() { defer break; }", true),
            ("fn main() { defer continue; }", false),
        ] {
            let mut parser = Parser::new(Lexer::new(source.to_string()));
            let program = parser.parse_program();

            assert!(
                parser.diagnostics.is_empty(),
                "{source}: {:?}",
                parser.diagnostics
            );
            assert_eq!(program.functions.len(), 1, "{source}");
            let stmt = if source.contains("defer") {
                match &program.functions[0].body.statements[0] {
                    Statement::Defer {
                        body: DeferBody::Statement(inner),
                        ..
                    } => inner.as_ref(),
                    other => panic!("expected Defer with Statement, got {other:?}"),
                }
            } else if source.contains("while") {
                match &program.functions[0].body.statements[0] {
                    Statement::While { body, .. } => &body.statements[0],
                    other => panic!("expected While, got {other:?}"),
                }
            } else {
                &program.functions[0].body.statements[0]
            };
            if is_break {
                assert!(matches!(stmt, Statement::Break { .. }));
            } else {
                assert!(matches!(stmt, Statement::Continue { .. }));
            }
        }
    }

    #[test]
    fn compound_assignment_parses_all_ten_operators() {
        let operators = ["+=", "-=", "*=", "/=", "%=", "<<=", ">>=", "&=", "|=", "^="];
        for op in operators {
            let source = format!("fn main() {{ x {op} 1; }}");
            let mut parser = Parser::new(Lexer::new(source.clone()));
            let program = parser.parse_program();
            assert!(
                parser.diagnostics.is_empty(),
                "{source}: {:?}",
                parser.diagnostics
            );
            assert_eq!(program.functions.len(), 1, "{source}");
            let stmt = &program.functions[0].body.statements[0];
            match stmt {
                Statement::Expression {
                    expression:
                        Expression::CompoundAssign {
                            operator,
                            left,
                            right,
                            ..
                        },
                    ..
                } => {
                    assert_eq!(operator, op);
                    assert!(matches!(**left, Expression::Identifier(_)));
                    assert!(matches!(**right, Expression::IntegerLiteral { .. }));
                }
                other => panic!("expected CompoundAssign for {source}, got {other:?}"),
            }
        }
    }

    #[test]
    fn compound_assignment_precedence_and_grouping() {
        // a + b *= c parses as a + (b *= c)
        let source1 = "fn main() { a + b *= c; }";
        let mut parser1 = Parser::new(Lexer::new(source1.to_string()));
        let prog1 = parser1.parse_program();
        assert!(parser1.diagnostics.is_empty());
        match &prog1.functions[0].body.statements[0] {
            Statement::Expression {
                expression:
                    Expression::Infix {
                        left,
                        operator,
                        right,
                        ..
                    },
                ..
            } => {
                assert_eq!(operator, "+");
                assert!(matches!(**left, Expression::Identifier(_)));
                assert!(matches!(**right, Expression::CompoundAssign { .. }));
            }
            other => panic!("expected Infix, got {other:?}"),
        }

        // a * b += c parses as (a * b) += c
        let source2 = "fn main() { a * b += c; }";
        let mut parser2 = Parser::new(Lexer::new(source2.to_string()));
        let prog2 = parser2.parse_program();
        assert!(parser2.diagnostics.is_empty());
        match &prog2.functions[0].body.statements[0] {
            Statement::Expression {
                expression:
                    Expression::CompoundAssign {
                        left,
                        operator,
                        right,
                        ..
                    },
                ..
            } => {
                assert_eq!(operator, "+=");
                assert!(matches!(**left, Expression::Infix { .. }));
                assert!(matches!(**right, Expression::Identifier(_)));
            }
            other => panic!("expected CompoundAssign, got {other:?}"),
        }

        // (x) += 1 unwraps to Identifier on left
        let source3 = "fn main() { (x) += 1; }";
        let mut parser3 = Parser::new(Lexer::new(source3.to_string()));
        let prog3 = parser3.parse_program();
        assert!(parser3.diagnostics.is_empty());
        match &prog3.functions[0].body.statements[0] {
            Statement::Expression {
                expression: Expression::CompoundAssign { left, .. },
                ..
            } => {
                assert!(matches!(**left, Expression::Identifier(_)));
            }
            other => panic!("expected CompoundAssign, got {other:?}"),
        }

        // (1 + 2) += 1 stays Infix on left
        let source4 = "fn main() { (1 + 2) += 1; }";
        let mut parser4 = Parser::new(Lexer::new(source4.to_string()));
        let prog4 = parser4.parse_program();
        assert!(parser4.diagnostics.is_empty());
        match &prog4.functions[0].body.statements[0] {
            Statement::Expression {
                expression: Expression::CompoundAssign { left, .. },
                ..
            } => {
                assert!(matches!(**left, Expression::Infix { .. }));
            }
            other => panic!("expected CompoundAssign, got {other:?}"),
        }

        // C-style for update clause parses CompoundAssign
        let source5 = "fn main() { for (let mut i: i32 = 0; i < 3; i += 1) {} }";
        let mut parser5 = Parser::new(Lexer::new(source5.to_string()));
        let prog5 = parser5.parse_program();
        assert!(parser5.diagnostics.is_empty());
        match &prog5.functions[0].body.statements[0] {
            Statement::For {
                update: Some(u), ..
            } => {
                assert!(matches!(**u, Expression::CompoundAssign { .. }));
            }
            other => panic!("expected For with update, got {other:?}"),
        }

        // Space between operator and '=' is rejected as expression expected
        let source6 = "fn main() { x + = 1; }";
        let mut parser6 = Parser::new(Lexer::new(source6.to_string()));
        let _ = parser6.parse_program();
        assert_eq!(parser6.diagnostics.len(), 1);
        assert!(
            parser6.diagnostics[0]
                .message
                .contains("expected an expression, found `=`")
        );
    }

    #[test]
    fn let_else_ast_shape() {
        let source = "fn main() { let Option::Some(x) = o else { return 0; }; }";
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let [
            Statement::LetElse {
                token,
                pattern,
                value_type,
                value,
                else_token,
                alternative,
            },
        ] = program.functions[0].body.statements.as_slice()
        else {
            panic!("{:?}", program.functions[0].body.statements);
        };
        assert_eq!(token.literal, "let");
        assert!(matches!(pattern, Pattern::Variant { .. }));
        assert!(value_type.is_none());
        assert!(matches!(value, Expression::Identifier(_)));
        assert_eq!(else_token.literal, "else");
        assert_eq!(alternative.statements.len(), 1);
        assert!(matches!(
            alternative.statements[0],
            Statement::Return { .. }
        ));

        let source_annotated =
            "fn main() { let Option::Some(x): Option<i32> = o else { return 0; }; }";
        let mut parser2 = Parser::new(Lexer::new(source_annotated.to_string()));
        let program2 = parser2.parse_program();
        assert!(parser2.diagnostics.is_empty(), "{:?}", parser2.diagnostics);
        let [Statement::LetElse { value_type, .. }] =
            program2.functions[0].body.statements.as_slice()
        else {
            panic!("{:?}", program2.functions[0].body.statements);
        };
        assert!(value_type.is_some());
    }

    #[test]
    fn let_else_else_if_diagnostic() {
        let source = "fn main() { let Option::Some(x) = o else if true { return 0; }; }";
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let _ = parser.parse_program();
        assert_eq!(parser.diagnostics.len(), 1, "{:?}", parser.diagnostics);
        assert_eq!(
            parser.diagnostics[0].message,
            "expected `{` after `else`, found `if`"
        );
        let if_idx = source.find("if true").unwrap();
        assert_eq!(parser.diagnostics[0].span, Span::new(if_idx, if_idx + 2));
    }

    #[test]
    fn let_else_missing_semicolon() {
        let source = "fn main() { let Option::Some(x) = o else { return 0; } }";
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let _ = parser.parse_program();
        assert_eq!(parser.diagnostics.len(), 1, "{:?}", parser.diagnostics);
        assert!(
            parser.diagnostics[0]
                .message
                .contains("expected `;` after the let statement"),
            "{:?}",
            parser.diagnostics[0].message
        );
    }

    #[test]
    fn let_else_requires_refutable_pattern_diagnostics() {
        // Plain let
        let source_plain = "fn main() { let x = o else { return 0; }; let next = 1; }";
        let mut parser = Parser::new(Lexer::new(source_plain.to_string()));
        let program = parser.parse_program();
        assert_eq!(parser.diagnostics.len(), 1, "{:?}", parser.diagnostics);
        assert_eq!(
            parser.diagnostics[0].message,
            "`let`-`else` requires a refutable pattern"
        );
        let else_idx = source_plain.find("else").unwrap();
        assert_eq!(
            parser.diagnostics[0].span,
            Span::new(else_idx, else_idx + 4)
        );
        assert_eq!(program.functions[0].body.statements.len(), 2);
        assert!(matches!(
            program.functions[0].body.statements[0],
            Statement::Let { .. }
        ));
        assert!(matches!(
            program.functions[0].body.statements[1],
            Statement::Let { .. }
        ));

        // Let mut
        let source_mut = "fn main() { let mut x = o else { return 0; }; let next = 1; }";
        let mut parser_mut = Parser::new(Lexer::new(source_mut.to_string()));
        let program_mut = parser_mut.parse_program();
        assert_eq!(
            parser_mut.diagnostics.len(),
            1,
            "{:?}",
            parser_mut.diagnostics
        );
        assert_eq!(
            parser_mut.diagnostics[0].message,
            "`let`-`else` requires a refutable pattern"
        );
        let else_idx_mut = source_mut.find("else").unwrap();
        assert_eq!(
            parser_mut.diagnostics[0].span,
            Span::new(else_idx_mut, else_idx_mut + 4)
        );
        assert_eq!(program_mut.functions[0].body.statements.len(), 2);
        assert!(matches!(
            program_mut.functions[0].body.statements[0],
            Statement::Let { .. }
        ));
        assert!(matches!(
            program_mut.functions[0].body.statements[1],
            Statement::Let { .. }
        ));

        // Tuple let
        let source_tuple = "fn main() { let (a, b) = o else { return 0; }; let next = 1; }";
        let mut parser_tuple = Parser::new(Lexer::new(source_tuple.to_string()));
        let program_tuple = parser_tuple.parse_program();
        assert_eq!(
            parser_tuple.diagnostics.len(),
            1,
            "{:?}",
            parser_tuple.diagnostics
        );
        assert_eq!(
            parser_tuple.diagnostics[0].message,
            "`let`-`else` requires a refutable pattern"
        );
        let else_idx_tuple = source_tuple.find("else").unwrap();
        assert_eq!(
            parser_tuple.diagnostics[0].span,
            Span::new(else_idx_tuple, else_idx_tuple + 4)
        );
        assert_eq!(program_tuple.functions[0].body.statements.len(), 2);
        assert!(matches!(
            program_tuple.functions[0].body.statements[0],
            Statement::TupleLet { .. }
        ));
        assert!(matches!(
            program_tuple.functions[0].body.statements[1],
            Statement::Let { .. }
        ));
    }

    #[test]
    fn let_else_in_c_for_initializer_rejected() {
        let source = "fn main() { for (let x = o else { return 0; }; true; x = x + 1) {} }";
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let _ = parser.parse_program();
        assert_eq!(parser.diagnostics.len(), 1, "{:?}", parser.diagnostics);
        assert_eq!(
            parser.diagnostics[0].message,
            "expected `;` after the let statement, found `else`"
        );
    }

    #[test]
    fn let_else_with_if_expression_rhs() {
        let source =
            "fn main() { let Option::Some(x) = if c { a } else { b } else { return 0; }; }";
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let [
            Statement::LetElse {
                value, alternative, ..
            },
        ] = program.functions[0].body.statements.as_slice()
        else {
            panic!("{:?}", program.functions[0].body.statements);
        };
        assert!(matches!(value, Expression::ValueIf { .. }));
        assert_eq!(alternative.statements.len(), 1);
        assert!(matches!(
            alternative.statements[0],
            Statement::Return { .. }
        ));
    }
}

#[cfg(test)]
mod const_syntax_tests;

#[cfg(test)]
mod borrow_text_tests;
