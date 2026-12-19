use crate::diagnostic::{NUMERIC_LITERAL_OUT_OF_RANGE_MESSAGE, Span};
use crate::numeric::{FloatSuffix, ParsedIntegerLiteral};

/// 字句解析が検出した誤りの種別です。
///
/// メッセージ文面をこの型に集めるのは、Parser 側で組み立てると種別ごとの
/// 文面が散らばるためです。ただし範囲外の文面だけは、文脈検証側の診断とも
/// 共有するため `diagnostic` の定数を参照します。
#[derive(Debug, PartialEq, Clone)]
pub enum LexErrorKind {
    /// Cytlusの語彙として解釈できない文字
    UnknownCharacter(char),
    /// 値を保持できない数値リテラル（整数の範囲外、または非有限になる浮動小数）
    NumericLiteralOutOfRange,
    /// 数値として解釈できないリテラル (`0x` のように桁が無い、不正な基数桁を含む等)
    MalformedNumericLiteral,
    /// 閉じられないままEOFに達したブロックコメント
    UnterminatedBlockComment,
    /// 閉じの `"` より前に改行かEOFへ達した文字列リテラル
    UnterminatedStringLiteral,
    /// 文字列リテラル中の未知のエスケープ。逆斜線の次の文字を持つ。
    UnknownStringEscape(char),
    InvalidByteLiteral(ByteLiteralProblem),
    UnterminatedByteLiteral,
    InvalidCharLiteral(CharLiteralProblem),
    UnterminatedCharLiteral,
    /// 文字列リテラル中の不正な `\u{...}`。
    InvalidUnicodeEscape(UnicodeEscapeProblem),
}

#[derive(Debug, PartialEq, Clone)]
pub enum UnicodeEscapeProblem {
    MissingOpenBrace,
    Empty,
    TooManyDigits,
    NotHex,
    MissingCloseBrace,
    /// 診断文へ書かれた値をそのまま示すため、値を持つ。
    Surrogate(u32),
    TooLarge(u32),
}

impl UnicodeEscapeProblem {
    fn message(&self) -> String {
        let reason = match self {
            Self::MissingOpenBrace => "expected `{` after `\\u`",
            Self::Empty => "expected 1 to 6 hex digits between `{` and `}`",
            Self::TooManyDigits => "more than 6 hex digits",
            Self::NotHex => "contains a character that is not a hex digit",
            Self::MissingCloseBrace => "expected a closing `}`",
            Self::Surrogate(value) => {
                return format!(
                    "invalid unicode escape `\\u{{{value:X}}}`: surrogate code points are not characters"
                );
            }
            Self::TooLarge(value) => {
                return format!(
                    "invalid unicode escape `\\u{{{value:X}}}`: the maximum code point is U+10FFFF"
                );
            }
        };
        format!("invalid unicode escape: {reason}")
    }
}

#[derive(Debug, PartialEq, Clone)]
pub enum ByteLiteralProblem {
    Empty,
    TooLong,
    NotPrintable,
    NotAscii,
    UnescapedQuote,
    UnknownEscape(char),
}

impl ByteLiteralProblem {
    fn message(&self) -> String {
        match self {
            Self::Empty => "empty byte literal".into(),
            Self::TooLong => "more than one character".into(),
            Self::NotPrintable => "non-printable ASCII character".into(),
            Self::NotAscii => "non-ASCII character".into(),
            Self::UnescapedQuote => "unescaped single quote".into(),
            Self::UnknownEscape(ch) => format!("unknown escape `\\{}`", ch.escape_default()),
        }
    }
}

#[derive(Debug, PartialEq, Clone)]
pub enum CharLiteralProblem {
    Empty,
    /// 2つ以上のスカラー値。結合文字を後ろに付けた `é` も含む。
    TooLong,
    /// U+0000〜U+001F と U+007F をそのまま書いた。
    Control,
    UnescapedQuote,
    UnknownEscape(char),
}

impl CharLiteralProblem {
    fn message(&self) -> String {
        match self {
            Self::Empty => "empty character literal".into(),
            Self::TooLong => "more than one character".into(),
            Self::Control => "control character must be escaped".into(),
            Self::UnescapedQuote => "unescaped single quote".into(),
            Self::UnknownEscape(ch) => format!("unknown escape `\\{}`", ch.escape_default()),
        }
    }
}

impl LexErrorKind {
    pub fn message(&self) -> String {
        match self {
            LexErrorKind::UnknownCharacter(ch) => {
                // 制御文字を生のまま埋め込むと端末上で不可視になるため、リテラル形式へエスケープする。
                format!("unknown character `{}`", ch.escape_default())
            }
            LexErrorKind::NumericLiteralOutOfRange => {
                NUMERIC_LITERAL_OUT_OF_RANGE_MESSAGE.to_string()
            }
            LexErrorKind::MalformedNumericLiteral => "malformed numeric literal".to_string(),
            LexErrorKind::UnterminatedBlockComment => {
                "unterminated block comment: expected `*/` before end of input".to_string()
            }
            LexErrorKind::UnterminatedStringLiteral => {
                "unterminated string literal: expected a closing `\"` on the same line".to_string()
            }
            LexErrorKind::UnknownStringEscape(ch) => {
                format!(
                    "unknown escape `\\{}` in string literal",
                    ch.escape_default()
                )
            }
            LexErrorKind::InvalidByteLiteral(problem) => format!(
                r"invalid byte literal: {}; write one printable ASCII character or one of \n \r \t \\ \' \0",
                problem.message()
            ),
            LexErrorKind::UnterminatedByteLiteral => {
                "unterminated byte literal: expected a closing `'` on the same line".into()
            }
            LexErrorKind::InvalidCharLiteral(problem) => format!(
                r#"invalid character literal: {}; write one character or one of \n \r \t \\ \' \" \0 \u{{...}}"#,
                problem.message()
            ),
            LexErrorKind::UnterminatedCharLiteral => {
                "unterminated character literal: expected a closing `'` on the same line".into()
            }
            LexErrorKind::InvalidUnicodeEscape(problem) => problem.message(),
        }
    }
}

/// ソースコード内のトークンの種類を表します。
#[derive(Debug, PartialEq, Clone)]
pub enum TokenType {
    // Special
    /// 字句として解釈できなかった入力。理由を伴う。
    Invalid(LexErrorKind),
    /// ファイルの終端 (End Of File)
    Eof,

    // Identifiers + Literals
    /// 識別子 (変数名、関数名など)
    Ident(String),
    /// 整数リテラル
    Int(ParsedIntegerLiteral),
    /// 位置番号の上限は整数型ではなく、タプルの要素数で決まる
    TupleIndex,
    /// 浮動小数点リテラル
    /// 浮動小数リテラル。`suffix` は字面に書かれていた型の指定です。
    Float {
        value: f64,
        suffix: Option<FloatSuffix>,
    },
    /// 文字列リテラル
    String(String),
    /// 文字リテラル
    Char(char),

    // Operators
    Question,
    /// 代入演算子 `=`
    Assign,
    /// 加算演算子 `+`
    Plus,
    /// 減算演算子 `-`
    Minus,
    /// ビックリマーク `!` (論理否定など)
    Bang,
    /// 乗算演算子 `*`
    Asterisk,
    /// 除算演算子 `/`
    Slash,
    /// 剰余演算子 `%`
    Percent,

    /// 左shift演算子 `<<`
    Shl,
    /// 右shift演算子 `>>`
    Shr,

    /// 小なり `<`
    Lt,
    /// 大なり `>`
    Gt,
    /// 等価 `==`
    Eq,
    /// 不等価 `!=`
    NotEq,
    /// 小なりイコール `<=`
    LtEq,
    /// 大なりイコール `>=`
    GtEq,
    /// 論理積 `&&`
    And,
    /// 論理和 `||`
    Or,
    /// ビット積 `&`
    BitAnd,
    /// ビット和 `|`
    BitOr,
    /// 排他的ビット和 `^`
    BitXor,
    /// ビット反転（前置） `~`
    BitNot,
    /// ドット `.` (メソッド呼び出し、フィールドアクセス)
    Dot,
    DotDot,
    DotDotEq,

    // Delimiters
    /// 属性開始 `#`
    Hash,
    /// カンマ `,`
    Comma,
    /// セミコロン `;`
    Semicolon,
    /// コロン `:`
    Colon,
    ColonColon,
    FatArrow,
    /// アロー `->` (関数の戻り値の型指定など)
    Arrow,

    /// 左丸括弧 `(`
    LParen,
    /// 右丸括弧 `)`
    RParen,
    /// 左波括弧 `{`
    LBrace,
    /// 右波括弧 `}`
    RBrace,
    /// 左角括弧 `[`
    LBracket,
    /// 右角括弧 `]`
    RBracket,

    // Keywords
    /// 関数定義キーワード `fn`
    Function,
    /// 変数宣言キーワード `let`
    Let,
    /// 可変性指定キーワード `mut`
    Mut,
    /// 真偽値 `true`
    True,
    /// 真偽値 `false`
    False,
    /// 条文分岐 `if`
    If,
    /// 条件分岐 `else`
    Else,
    /// 繰り返し `while`
    While,
    /// 3節の繰り返し `for`
    For,
    /// リターン `return`
    Return,
    Defer,
    Errdefer,
    /// 構造体定義 `struct`
    Struct,
    Enum,
    /// 外部関数宣言 `extern`
    Extern,
    /// インポート `import`
    Import,
    /// 明示変換 `as`
    As,

    // Type Keywords (primitives)
    /// 8ビット符号付き整数型 `i8`
    I8,
    /// 16ビット符号付き整数型 `i16`
    I16,
    /// 32ビット符号付き整数型 `i32`
    I32,
    /// 64ビット符号付き整数型 `i64`
    I64,
    /// 8ビット符号なし整数型 `u8`
    U8,
    /// 16ビット符号なし整数型 `u16`
    U16,
    /// 32ビット符号なし整数型 `u32`
    U32,
    /// 64ビット符号なし整数型 `u64`
    U64,
    /// 32ビット浮動小数点型 `f32`
    F32,
    /// 64ビット浮動小数点型 `f64`
    F64,
    /// 論理値型 `bool`
    Bool,
    /// 戻り値なし `void` (またはユニット型)
    Void,
}

/// 字句解析器が生成するトークンを表す構造体
#[derive(Debug, PartialEq, Clone)]
pub struct Token {
    /// トークンの種類
    pub token_type: TokenType,
    /// トークンのリテラル表現（元の文字列）
    pub literal: String, // Keep original text for debugging/errors
    /// トークンがソース上で占めるバイト範囲。
    /// 行・列を持たないのは、`literal` と位置の整合を二重に保たずに済ませるため。
    pub span: Span,
}

impl Token {
    pub(crate) fn is_tuple_index(&self) -> bool {
        !self.literal.is_empty() && self.literal.bytes().all(|byte| byte.is_ascii_digit())
    }
}

/// 識別子の文字列から適切な `TokenType` を判定して返します。
/// キーワードであれば対応する `TokenType` を、そうでなければ `TokenType::Ident` を返します。
///
/// # 引数
///
/// * `ident` - 判定する識別子の文字列スライス
///
/// # 戻り値
///
/// 対応する `TokenType`
pub fn lookup_ident(ident: &str) -> TokenType {
    match ident {
        "fn" => TokenType::Function,
        "let" => TokenType::Let,
        "mut" => TokenType::Mut,
        "true" => TokenType::True,
        "false" => TokenType::False,
        "if" => TokenType::If,
        "else" => TokenType::Else,
        "while" => TokenType::While,
        "for" => TokenType::For,
        "return" => TokenType::Return,
        "defer" => TokenType::Defer,
        "errdefer" => TokenType::Errdefer,
        "struct" => TokenType::Struct,
        "enum" => TokenType::Enum,
        "extern" => TokenType::Extern,
        "import" => TokenType::Import,
        "as" => TokenType::As,

        "i8" => TokenType::I8,
        "i16" => TokenType::I16,
        "i32" => TokenType::I32,
        "i64" => TokenType::I64,
        "u8" => TokenType::U8,
        "u16" => TokenType::U16,
        "u32" => TokenType::U32,
        "u64" => TokenType::U64,
        "f32" => TokenType::F32,
        "f64" => TokenType::F64,
        "bool" => TokenType::Bool,
        "void" => TokenType::Void,

        _ => TokenType::Ident(ident.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::numeric::{IntegerRadix, parse_integer_literal};

    #[test]
    fn integer_token_payload_carries_the_parsed_radix_and_magnitude() {
        let parsed = parse_integer_literal("0x1e5", IntegerRadix::Hexadecimal).unwrap();
        let token_type = TokenType::Int(parsed);

        let TokenType::Int(actual) = token_type else {
            panic!("expected integer token");
        };
        assert_eq!(actual.radix, IntegerRadix::Hexadecimal);
        assert_eq!(actual.magnitude.value(), 485);
    }

    #[test]
    fn unknown_character_message_escapes_embedded_nul() {
        assert_eq!(
            LexErrorKind::UnknownCharacter('\0').message(),
            "unknown character `\\u{0}`"
        );
    }

    #[test]
    fn unknown_character_message_escapes_other_control_characters() {
        assert_eq!(
            LexErrorKind::UnknownCharacter('\x07').message(),
            "unknown character `\\u{7}`"
        );
        assert_eq!(
            LexErrorKind::UnknownCharacter('\x1b').message(),
            "unknown character `\\u{1b}`"
        );
    }

    #[test]
    fn unknown_character_message_leaves_printable_characters_unescaped() {
        assert_eq!(
            LexErrorKind::UnknownCharacter('@').message(),
            "unknown character `@`"
        );
        assert_eq!(
            LexErrorKind::UnknownCharacter('#').message(),
            "unknown character `#`"
        );
    }
}
