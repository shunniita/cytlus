use crate::diagnostic::Span;
use crate::numeric::{
    IntegerLiteralParseError, IntegerRadix, ParsedIntegerLiteral, parse_integer_literal,
    split_float_suffix, strip_integer_suffix,
};
use crate::token::{
    self, ByteLiteralProblem, CharLiteralProblem, LexErrorKind, Token, TokenType,
    UnicodeEscapeProblem,
};

/// ソースコードを入力として受け取り、トークン列に変換する字句解析器 (Lexer)
///
/// 診断の一覧を保持しません。Parser が先読みのため本構造体を `clone()` するため、
/// 内部に可変の診断一覧を持つと複製経路で診断が失われるか重複します。
/// 不正な入力は `TokenType::Invalid` として値で返します。
#[derive(Clone)]
pub struct Lexer {
    /// 入力となるソースコードの文字列（文字の配列）
    input: std::sync::Arc<[char]>,
    /// 入力における現在の位置（現在の文字を指す）
    position: usize, // Current position in input (points to current char)
    /// 入力における現在の読み込み位置（現在の文字の次を指す）
    read_position: usize, // Current reading position in input (after current char)
    /// 現在検査中の文字
    ch: char, // Current char under examination
    /// `position` に対応するソース先頭からのバイトオフセット。
    /// `input` は文字単位なので、`Span` を組むために別途持つ必要がある。
    byte_pos: usize,
    after_dot: bool,
}

impl Lexer {
    /// 指定されたソースコード文字列から新しい `Lexer` インスタンスを生成します。
    ///
    /// # 引数
    ///
    /// * `input` - 解析対象のソースコード
    ///
    /// # 戻り値
    ///
    /// 初期化された `Lexer` インスタンス
    pub fn new(input: String) -> Self {
        Self::with_base(input, 0)
    }

    /// 全tokenの `Span` へ `base` を加えて字句解析します。
    ///
    /// `byte_pos` は `Span` を組む以外に使わないため、開始値を `base` にするだけで
    /// EOFを含む全spanが通しoffsetになります。
    pub fn with_base(input: String, base: usize) -> Self {
        let mut l = Lexer {
            input: input.chars().collect(),
            position: 0,
            read_position: 0,
            ch: '\0',
            byte_pos: base,
            after_dot: false,
        };
        l.read_char();
        l
    }

    /// 次の文字を読み込み、位置を進めます。
    /// 入力の終端に達した場合は、`ch` に `\0` (ヌル文字) をセットします。
    fn read_char(&mut self) {
        // position が動く前に、離れる文字のバイト長を byte_pos へ加算する。
        // 初回呼び出しは read_position == position == 0 なので加算しない。
        if self.read_position > self.position && self.position < self.input.len() {
            self.byte_pos += self.input[self.position].len_utf8();
        }

        if self.read_position >= self.input.len() {
            self.ch = '\0';
        } else {
            self.ch = self.input[self.read_position];
        }
        self.position = self.read_position;
        self.read_position += 1;
    }

    /// 次の文字を覗き見ます（位置は進めません）。
    fn peek_char(&self) -> char {
        if self.read_position >= self.input.len() {
            '\0'
        } else {
            self.input[self.read_position]
        }
    }

    /// 入力の真の終端に達したかどうかを判定します。
    ///
    /// `ch` の値だけでは判定できません。`read_char()` は入力終端でも `ch` に
    /// `'\0'` をセットするため、実入力に含まれる本物の U+0000 と区別がつかない
    /// からです。終端は `position` と `input` の長さの比較でのみ判定します。
    fn at_eof(&self) -> bool {
        self.position >= self.input.len()
    }

    /// 次のトークンを読み込んで返します。
    /// 空白文字はスキップされます。
    ///
    /// # 戻り値
    ///
    /// 解析された `Token`
    pub fn next_token(&mut self) -> Token {
        let token = self.read_token();
        self.after_dot = token.token_type == TokenType::Dot;
        token
    }

    fn read_token(&mut self) -> Token {
        let start = loop {
            self.skip_whitespace();
            if self.ch != '/' || !matches!(self.peek_char(), '/' | '*') {
                break self.byte_pos;
            }
            if let Some(unterminated) = self.skip_comment(self.byte_pos) {
                return unterminated;
            }
        };

        if self.at_eof() {
            return Token {
                token_type: TokenType::Eof,
                literal: "".to_string(),
                span: Span::new(start, start),
            };
        }

        let (tok_type, literal) = match self.ch {
            '=' => self.operator(
                TokenType::Assign,
                [('=', TokenType::Eq), ('>', TokenType::FatArrow)],
            ),
            '+' => self.single(TokenType::Plus),
            '-' => self.operator(TokenType::Minus, [('>', TokenType::Arrow)]),
            '!' => self.operator(TokenType::Bang, [('=', TokenType::NotEq)]),
            '&' => self.operator(TokenType::BitAnd, [('&', TokenType::And)]),
            '|' => self.operator(TokenType::BitOr, [('|', TokenType::Or)]),
            '^' => self.single(TokenType::BitXor),
            '~' => self.single(TokenType::BitNot),
            '.' => self.dots(),
            '/' => self.single(TokenType::Slash),
            '*' => self.single(TokenType::Asterisk),
            '%' => self.single(TokenType::Percent),
            '<' => self.operator(
                TokenType::Lt,
                [('<', TokenType::Shl), ('=', TokenType::LtEq)],
            ),
            '>' => self.operator(
                TokenType::Gt,
                [('>', TokenType::Shr), ('=', TokenType::GtEq)],
            ),
            ';' => self.single(TokenType::Semicolon),
            ':' => self.operator(TokenType::Colon, [(':', TokenType::ColonColon)]),
            ',' => self.single(TokenType::Comma),
            '(' => self.single(TokenType::LParen),
            ')' => self.single(TokenType::RParen),
            '{' => self.single(TokenType::LBrace),
            '}' => self.single(TokenType::RBrace),
            '#' => self.single(TokenType::Hash),
            '[' => self.single(TokenType::LBracket),
            ']' => self.single(TokenType::RBracket),
            '"' => return self.read_string(start),
            'b' if self.peek_char() == '\'' => return self.read_byte_literal(start),
            '\'' => return self.read_char_literal(start),
            c if is_letter(c) => {
                let literal = self.read_identifier();
                return Token {
                    token_type: token::lookup_ident(&literal),
                    literal,
                    span: Span::new(start, self.byte_pos),
                };
            }
            c if c.is_ascii_digit() => {
                let literal = self.read_number();
                return Token {
                    token_type: number_token_type(&literal),
                    literal,
                    span: Span::new(start, self.byte_pos),
                };
            }
            _ => self.single(TokenType::Invalid(LexErrorKind::UnknownCharacter(self.ch))),
        };

        self.read_char();
        Token {
            token_type: tok_type,
            literal,
            span: Span::new(start, self.byte_pos),
        }
    }

    fn single(&self, token_type: TokenType) -> (TokenType, String) {
        (token_type, self.ch.to_string())
    }

    /// 2文字演算子の2文字目が続くならそれも読みます。最後の1文字は呼び出し側が読み進めます。
    fn operator<const N: usize>(
        &mut self,
        single: TokenType,
        doubles: [(char, TokenType); N],
    ) -> (TokenType, String) {
        let first = self.ch;
        let next = self.peek_char();
        for (second, token_type) in doubles {
            if second == next {
                self.read_char();
                return (token_type, format!("{first}{second}"));
            }
        }
        (single, first.to_string())
    }

    fn dots(&mut self) -> (TokenType, String) {
        if self.peek_char() != '.' {
            return self.single(TokenType::Dot);
        }
        self.read_char();
        if self.peek_char() == '=' {
            self.read_char();
            (TokenType::DotDotEq, "..=".to_string())
        } else {
            (TokenType::DotDot, "..".to_string())
        }
    }

    /// `//` または `/*` のコメントを読み飛ばします。閉じられないブロックコメントならエラーのトークンを返します。
    fn skip_comment(&mut self, start: usize) -> Option<Token> {
        if self.peek_char() == '/' {
            while !self.at_eof() && self.ch != '\n' {
                self.read_char();
            }
            self.read_char(); // Consume the newline/end
            return None;
        }
        self.read_char(); // eat /
        self.read_char(); // eat *
        loop {
            if self.at_eof() {
                // 閉じられないままEOFに達した。以降の入力をすべて飲み込むため、
                // 診断を出さないと関数本体が消えたCコードが生成される。
                // 直すべき位置はコメント開始位置なので、そこを span にする。
                return Some(Token {
                    token_type: TokenType::Invalid(LexErrorKind::UnterminatedBlockComment),
                    literal: "/*".to_string(),
                    span: Span::new(start, start + 2),
                });
            }
            if self.ch == '*' && self.peek_char() == '/' {
                self.read_char(); // eat *
                self.read_char(); // eat /
                return None;
            }
            self.read_char();
        }
    }

    /// 空白文字（スペース、タブ、改行、復帰）を読み飛ばします。
    fn skip_whitespace(&mut self) {
        while self.ch == ' ' || self.ch == '\t' || self.ch == '\n' || self.ch == '\r' {
            self.read_char();
        }
    }

    /// 文字列リテラルを閉じの `"` まで読み、エスケープを復号した値を返します。
    ///
    /// 不正なエスケープを見つけても閉じまで読み進めます。途中で止めると残りの本文を
    /// 字句として読み、診断が連鎖するためです。
    fn read_string(&mut self, start: usize) -> Token {
        let position = self.position;
        let mut value = String::new();
        let mut first_error = None;
        self.read_char();
        loop {
            if self.at_eof() || self.ch == '\n' || self.ch == '\r' {
                return Token {
                    token_type: TokenType::Invalid(LexErrorKind::UnterminatedStringLiteral),
                    literal: self.input[position..self.position].iter().collect(),
                    span: Span::new(start, self.byte_pos),
                };
            }
            match self.ch {
                '"' => break,
                '\\' => {
                    let Some((decoded, span)) = self.read_escape('"') else {
                        continue;
                    };
                    match decoded {
                        Ok(ch) => value.push(ch),
                        Err(error) => {
                            first_error.get_or_insert((error, span));
                        }
                    }
                }
                other => value.push(other),
            }
            self.read_char();
        }
        self.read_char();

        let literal = self.input[position..self.position].iter().collect();
        match first_error {
            Some((error, span)) => Token {
                token_type: TokenType::Invalid(error.into_lex_error()),
                literal,
                span,
            },
            None => Token {
                token_type: TokenType::String(value),
                literal,
                span: Span::new(start, self.byte_pos),
            },
        }
    }

    /// `\` から1つのエスケープを解読し、`\` を含む範囲を返します。行末かEOFなら `None`。
    ///
    /// 読み進めるのはエスケープの最後の1文字の手前までです。最後の1文字は呼び出し側の
    /// ループ末尾の `read_char` が進めます。
    fn read_escape(&mut self, quote: char) -> Option<(Result<char, EscapeError>, Span)> {
        let escape_start = self.byte_pos;
        self.read_char();
        if self.at_eof() || matches!(self.ch, '\n' | '\r') {
            return None;
        }
        let (decoded, len) = decode_escape(&self.input[self.position..], quote);
        let end = self.byte_pos
            + self.input[self.position..self.position + len]
                .iter()
                .map(|c| c.len_utf8())
                .sum::<usize>();
        for _ in 1..len {
            self.read_char();
        }
        Some((decoded, Span::new(escape_start, end)))
    }

    fn read_byte_literal(&mut self, start: usize) -> Token {
        let position = self.position;
        self.read_char();
        self.read_char();
        let content = self.position;
        let mut escaped = false;
        let token_type = loop {
            if self.at_eof() || matches!(self.ch, '\n' | '\r') {
                break TokenType::Invalid(LexErrorKind::UnterminatedByteLiteral);
            }
            if self.ch == '\'' && !escaped {
                let value = if self.position == content && self.peek_char() == '\'' {
                    self.read_char();
                    Err(ByteLiteralProblem::UnescapedQuote)
                } else {
                    decode_byte_literal(&self.input[content..self.position])
                };
                self.read_char();
                break match value {
                    Ok(value) => TokenType::Int(ParsedIntegerLiteral::from_byte(value)),
                    Err(problem) => TokenType::Invalid(LexErrorKind::InvalidByteLiteral(problem)),
                };
            }
            escaped = self.ch == '\\' && !escaped;
            self.read_char();
        };

        Token {
            token_type,
            literal: self.input[position..self.position].iter().collect(),
            span: Span::new(start, self.byte_pos),
        }
    }

    /// 閉じの `'` か行末まで読み、誤りがあっても字句全体を1つの `Invalid` にします。
    /// 途中で止めると残りを字句として読み、診断が連鎖するためです。
    fn read_char_literal(&mut self, start: usize) -> Token {
        let position = self.position;
        self.read_char();
        let content = self.position;
        let mut value = None;
        let mut count = 0usize;
        // `\u{...}` の誤りだけは、リテラル全体ではなくエスケープを指す。
        let mut first_error: Option<(LexErrorKind, Option<Span>)> = None;
        let token_type = loop {
            if self.at_eof() || matches!(self.ch, '\n' | '\r') {
                first_error = None;
                break TokenType::Invalid(LexErrorKind::UnterminatedCharLiteral);
            }
            match self.ch {
                '\'' => {
                    if count == 0 && first_error.is_none() {
                        let problem = if self.position == content && self.peek_char() == '\'' {
                            self.read_char();
                            CharLiteralProblem::UnescapedQuote
                        } else {
                            CharLiteralProblem::Empty
                        };
                        first_error = Some((LexErrorKind::InvalidCharLiteral(problem), None));
                    } else if count > 1 {
                        first_error.get_or_insert((
                            LexErrorKind::InvalidCharLiteral(CharLiteralProblem::TooLong),
                            None,
                        ));
                    }
                    self.read_char();
                    break match (&first_error, value) {
                        (Some((error, _)), _) => TokenType::Invalid(error.clone()),
                        (None, Some(ch)) => TokenType::Char(ch),
                        (None, None) => unreachable!("an empty literal records an error"),
                    };
                }
                '\\' => {
                    let Some((decoded, span)) = self.read_escape('\'') else {
                        continue;
                    };
                    match decoded {
                        Ok(ch) => {
                            value = Some(ch);
                            count += 1;
                        }
                        Err(EscapeError::Unknown(ch)) => {
                            first_error.get_or_insert((
                                LexErrorKind::InvalidCharLiteral(
                                    CharLiteralProblem::UnknownEscape(ch),
                                ),
                                None,
                            ));
                        }
                        Err(error) => {
                            first_error.get_or_insert((error.into_lex_error(), Some(span)));
                        }
                    }
                }
                ch => {
                    if ch.is_ascii_control() {
                        first_error.get_or_insert((
                            LexErrorKind::InvalidCharLiteral(CharLiteralProblem::Control),
                            None,
                        ));
                    }
                    value = Some(ch);
                    count += 1;
                }
            }
            self.read_char();
        };

        let span = match &first_error {
            Some((_, Some(span))) => *span,
            _ => Span::new(start, self.byte_pos),
        };
        Token {
            token_type,
            literal: self.input[position..self.position].iter().collect(),
            span,
        }
    }

    /// 識別子を読み込みます。
    fn read_identifier(&mut self) -> String {
        let position = self.position;
        while is_letter(self.ch) || self.ch.is_ascii_digit() {
            self.read_char();
        }
        self.input[position..self.position].iter().collect()
    }

    /// 数値リテラル（整数、浮動小数点数）を読み込みます。
    /// 16進数、2進数、8進数、サフィックスにも対応しています。
    fn read_number(&mut self) -> String {
        let position = self.position;

        // Check for 0x, 0b, 0o
        if self.ch == '0' {
            let peek = self.peek_char();
            if peek == 'x' {
                self.read_char(); // 0
                self.read_char(); // x
                self.read_hex_digits();
                self.read_suffix();
                self.read_literal_tail();
                return self.input[position..self.position].iter().collect();
            } else if peek == 'b' {
                self.read_char(); // 0
                self.read_char(); // b
                self.read_binary_digits();
                self.read_suffix();
                self.read_literal_tail();
                return self.input[position..self.position].iter().collect();
            } else if peek == 'o' {
                self.read_char(); // 0
                self.read_char(); // o
                self.read_octal_digits();
                self.read_suffix();
                self.read_literal_tail();
                return self.input[position..self.position].iter().collect();
            }
        }

        // Decimal
        self.read_decimal_digits();

        // Fraction
        if self.ch == '.' && !self.after_dot && self.peek_char().is_ascii_digit() {
            self.read_char();
            self.read_decimal_digits();
        }

        // Exponent
        if self.ch == 'e' || self.ch == 'E' {
            self.read_char();
            if self.ch == '+' || self.ch == '-' {
                self.read_char();
            }
            self.read_decimal_digits();
        }

        self.read_suffix();
        self.read_literal_tail();

        self.input[position..self.position].iter().collect()
    }

    /// 10進数の数字を読み込みます。
    fn read_decimal_digits(&mut self) {
        while self.ch.is_ascii_digit() || self.ch == '_' {
            self.read_char();
        }
    }

    /// 16進数の数字を読み込みます。
    fn read_hex_digits(&mut self) {
        while self.ch.is_ascii_hexdigit() || self.ch == '_' {
            self.read_char();
        }
    }

    /// 2進数の数字を読み込みます。
    fn read_binary_digits(&mut self) {
        while self.ch == '0' || self.ch == '1' || self.ch == '_' {
            self.read_char();
        }
    }

    /// 8進数の数字を読み込みます。
    fn read_octal_digits(&mut self) {
        while (self.ch >= '0' && self.ch <= '7') || self.ch == '_' {
            self.read_char();
        }
    }

    /// 数値リテラルのサフィックス (u8, f64など) を読み込みます。
    fn read_suffix(&mut self) {
        // Suffixes: i8..i64, u8..u64, f32, f64, isize, usize
        if self.ch == 'i' || self.ch == 'u' || self.ch == 'f' {
            // Check if it looks like a suffix
            // e.g. self.ch is 'u', peek is '8' -> OK
            // self.ch is 'u', peek is 's' (usize) -> OK
            // We'll just strictly consume standard suffixes if they match?
            // Or loosely consume alphanumeric and validate later?
            // Loose consumption is safer for parsing, validation happens in Semantic Analysis or conversion.
            // But here we want to include it in the token literal.

            // Just consume all alphanumeric characters for the suffix
            // This means "10u8" becomes one token with literal "10u8".
            // Parser will strip suffix.

            let _start_pos = self.position;
            self.read_char(); // consume i/u/f

            while is_letter(self.ch) || self.ch.is_ascii_digit() {
                self.read_char();
            }
        }
    }

    /// 基数桁・サフィックスの読み取りが止まった直後に、なお英数字または
    /// アンダースコアが続く場合はそれも同じ数値リテラル候補の一部として読み切ります。
    ///
    /// 基数ごとの桁読み取りは自身にとって不正な文字（例: 2進数における `2`）に
    /// 出会うと止まる。ここで読み切らないと、その不正な文字から新しいトークンの
    /// 走査が始まってしまい、`0b102` のような1つの誤った字面が `0b10` と `2` の
    /// 2トークンへ分割される（最大字面の原則に反する）。
    fn read_literal_tail(&mut self) {
        while self.ch.is_ascii_alphanumeric() || self.ch == '_' {
            self.read_char();
        }
    }
}

/// 接頭辞を持たない字面が浮動小数の形をしているかを判定します。
///
/// 指数表記を探す前に整数接尾辞を落とします。`usize` と `isize` は末尾に `e` を持つため、
/// 字面全体を見ると `42usize` が指数付きの浮動小数として扱われ、`42u8` とは別の経路へ
/// 回ってしまいます。接尾辞は値の一部ではないので、分類の判断材料からも外します。
fn is_float_shaped(literal: &str) -> bool {
    let body = strip_integer_suffix(literal);
    body.contains('.') || body.contains('e') || body.contains('E')
}

fn integer_radix_from_prefix(literal: &str) -> Option<IntegerRadix> {
    if literal.starts_with("0x") {
        Some(IntegerRadix::Hexadecimal)
    } else if literal.starts_with("0b") {
        Some(IntegerRadix::Binary)
    } else if literal.starts_with("0o") {
        Some(IntegerRadix::Octal)
    } else {
        None
    }
}

fn integer_token_type(literal: &str, radix: IntegerRadix) -> TokenType {
    match parse_integer_literal(literal, radix) {
        Ok(parsed) => TokenType::Int(parsed),
        Err(IntegerLiteralParseError::Malformed) => {
            TokenType::Invalid(LexErrorKind::MalformedNumericLiteral)
        }
        Err(IntegerLiteralParseError::OutOfRange) => {
            TokenType::Invalid(LexErrorKind::NumericLiteralOutOfRange)
        }
    }
}

/// 文字がアルファベットまたはアンダースコアかどうかを判定します。
fn is_letter(ch: char) -> bool {
    ch.is_alphabetic() || ch == '_'
}

/// `\` の後ろの文字列 `rest` から1つのエスケープを解読し、値と読んだ文字数を返します。
///
/// `quote` は囲む引用符です。`\'` は `'` で囲むときだけ受け付けます。
/// 誤りでも読んだ文字数を返すのは、診断の範囲と読み進める位置をここで決めるためです。
pub(crate) fn decode_escape(rest: &[char], quote: char) -> (Result<char, EscapeError>, usize) {
    let first = rest.first().copied().unwrap_or('\0');
    let simple = match first {
        'n' => '\n',
        'r' => '\r',
        't' => '\t',
        '\\' => '\\',
        '"' => '"',
        '0' => '\0',
        '\'' if quote == '\'' => '\'',
        'u' => {
            let (decoded, len) = decode_unicode_escape(&rest[1..], quote);
            return (decoded, len + 1);
        }
        other => return (Err(EscapeError::Unknown(other)), 1),
    };
    (Ok(simple), 1)
}

/// `\u` の直後から `{...}` を解読します。
fn decode_unicode_escape(rest: &[char], quote: char) -> (Result<char, EscapeError>, usize) {
    let fail = |problem| Err(EscapeError::Unicode(problem));
    if rest.first() != Some(&'{') {
        return (fail(UnicodeEscapeProblem::MissingOpenBrace), 0);
    }
    let body = &rest[1..];
    let inner_len = body
        .iter()
        .take_while(|&&c| !matches!(c, '}' | '\\' | '\n' | '\r') && c != quote)
        .count();
    if body.get(inner_len) != Some(&'}') {
        return (fail(UnicodeEscapeProblem::MissingCloseBrace), 1 + inner_len);
    }
    let len = inner_len + 2;
    let inner = &body[..inner_len];
    if inner.is_empty() {
        return (fail(UnicodeEscapeProblem::Empty), len);
    }
    if !inner.iter().all(char::is_ascii_hexdigit) {
        return (fail(UnicodeEscapeProblem::NotHex), len);
    }
    if inner.len() > 6 {
        return (fail(UnicodeEscapeProblem::TooManyDigits), len);
    }
    let value = u32::from_str_radix(&inner.iter().collect::<String>(), 16)
        .expect("1 to 6 hex digits fit in u32");
    let problem = if (0xD800..=0xDFFF).contains(&value) {
        UnicodeEscapeProblem::Surrogate(value)
    } else {
        UnicodeEscapeProblem::TooLarge(value)
    };
    (
        char::from_u32(value).ok_or(EscapeError::Unicode(problem)),
        len,
    )
}

#[derive(Debug, PartialEq)]
pub(crate) enum EscapeError {
    Unknown(char),
    Unicode(UnicodeEscapeProblem),
}

impl EscapeError {
    fn into_lex_error(self) -> LexErrorKind {
        match self {
            Self::Unknown(ch) => LexErrorKind::UnknownStringEscape(ch),
            Self::Unicode(problem) => LexErrorKind::InvalidUnicodeEscape(problem),
        }
    }
}

fn decode_byte_literal(content: &[char]) -> Result<u8, ByteLiteralProblem> {
    match content {
        [] => Err(ByteLiteralProblem::Empty),
        ['\\', escape] => match escape {
            'n' => Ok(b'\n'),
            'r' => Ok(b'\r'),
            't' => Ok(b'\t'),
            '\\' => Ok(b'\\'),
            '\'' => Ok(b'\''),
            '0' => Ok(b'\0'),
            other => Err(ByteLiteralProblem::UnknownEscape(*other)),
        },
        [ch @ ' '..='~'] => Ok(*ch as u8),
        [ch] if !ch.is_ascii() => Err(ByteLiteralProblem::NotAscii),
        [_] => Err(ByteLiteralProblem::NotPrintable),
        _ => Err(ByteLiteralProblem::TooLong),
    }
}

// Tests
/// 数値リテラルの完全な字面からトークン種別を決めます。
fn number_token_type(literal: &str) -> TokenType {
    // 基数prefixは字面中の`.`/e/Eより強い分類authorityを持つ。
    // 16進のe/Eを10進指数として扱わず、完全字面を整数modelへ1回だけ渡す。
    if let Some(radix) = integer_radix_from_prefix(literal) {
        return integer_token_type(literal, radix);
    }
    if !is_float_shaped(literal) {
        return integer_token_type(literal, IntegerRadix::Decimal);
    }
    // 接尾辞は値の一部ではないので、値を読む前に切り離す。綴りの集合は
    // numeric 層が単独で持ち、字句解析器は自前の判定を持たない。
    let without_separators = literal.replace('_', "");
    let (digits, suffix) = split_float_suffix(&without_separators);
    // unwrap_or は使わない。書かれた値と異なる値へ黙って差し替わるため。
    // parse は構文上妥当な巨大指数（例: `1e309`）を Ok(inf) として返すため、
    // 構文成功だけでなく is_finite() も見ないと `inf` が値としてCへ漏れる。
    match digits.parse::<f64>() {
        Ok(val) if val.is_finite() => TokenType::Float { value: val, suffix },
        Ok(_) => TokenType::Invalid(LexErrorKind::NumericLiteralOutOfRange),
        Err(_) => TokenType::Invalid(LexErrorKind::MalformedNumericLiteral),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::numeric::{FloatSuffix, IntegerRadix, parse_integer_literal};
    use crate::token::TokenType;

    #[test]
    fn byte_literals_keep_their_spelling_and_typed_integer_value() {
        let printable: Vec<_> = (b' '..=b'~')
            .filter(|&byte| !matches!(byte, b'\'' | b'\\'))
            .map(|byte| (format!("b'{}'", char::from(byte)), byte))
            .collect();
        assert_eq!(printable.len(), 93);
        let escapes = [
            (r"b'\n'", b'\n'),
            (r"b'\r'", b'\r'),
            (r"b'\t'", b'\t'),
            (r"b'\\'", b'\\'),
            (r"b'\''", b'\''),
            (r"b'\0'", 0),
        ];
        for (source, expected) in printable
            .into_iter()
            .chain(escapes.map(|(text, byte)| (text.to_owned(), byte)))
        {
            let mut lexer = Lexer::new(source.clone());
            let token = lexer.next_token();
            let TokenType::Int(parsed) = token.token_type else {
                panic!("{source}: {token:?}");
            };
            assert_eq!(parsed.radix, IntegerRadix::Decimal, "{source}");
            assert_eq!(
                parsed.suffix,
                Some(crate::numeric::IntegerSuffix::U8),
                "{source}"
            );
            assert_eq!(parsed.magnitude.value(), u64::from(expected), "{source}");
            assert_eq!(token.literal, source);
            assert_eq!(token.span, Span::new(0, source.len()));
            assert_eq!(lexer.next_token().token_type, TokenType::Eof);
        }
    }

    #[test]
    fn invalid_byte_literal_reports_its_whole_token_and_recovers() {
        for (literal, problem) in [
            ("b''", ByteLiteralProblem::Empty),
            ("b'ab'", ByteLiteralProblem::TooLong),
            ("b'\t'", ByteLiteralProblem::NotPrintable),
            ("b'\0'", ByteLiteralProblem::NotPrintable),
            ("b'é'", ByteLiteralProblem::NotAscii),
            ("b'''", ByteLiteralProblem::UnescapedQuote),
            (r"b'\q'", ByteLiteralProblem::UnknownEscape('q')),
        ] {
            let mut lexer = Lexer::new(format!("{literal};"));
            let token = lexer.next_token();
            assert_eq!(token.literal, literal);
            assert_eq!(token.span, Span::new(0, literal.len()));
            assert_eq!(
                token.token_type,
                TokenType::Invalid(LexErrorKind::InvalidByteLiteral(problem))
            );
            assert_eq!(lexer.next_token().token_type, TokenType::Semicolon);
        }
    }

    #[test]
    fn byte_literal_ends_at_line_break_or_eof_and_requires_an_adjacent_quote() {
        for (literal, rest) in [("b'A", "\n;"), (r"b'\", "\r\n;"), ("b'A", "")] {
            let mut lexer = Lexer::new(format!("{literal}{rest}"));
            let token = lexer.next_token();
            assert_eq!(token.literal, literal);
            assert_eq!(token.span, Span::new(0, literal.len()));
            assert_eq!(
                token.token_type,
                TokenType::Invalid(LexErrorKind::UnterminatedByteLiteral)
            );
            let next = if rest.is_empty() {
                TokenType::Eof
            } else {
                TokenType::Semicolon
            };
            assert_eq!(lexer.next_token().token_type, next);
        }
        let mut lexer = Lexer::new("b b2 ab b '".into());
        for word in ["b", "b2", "ab", "b"] {
            assert_eq!(lexer.next_token().token_type, TokenType::Ident(word.into()));
        }
        assert_eq!(
            lexer.next_token().token_type,
            TokenType::Invalid(LexErrorKind::UnterminatedCharLiteral)
        );
    }

    fn lex_one(source: &str) -> (Token, Lexer) {
        let mut lexer = Lexer::new(source.to_string());
        (lexer.next_token(), lexer)
    }

    #[test]
    fn char_literals_hold_one_scalar_value() {
        let cases = [
            ("'a'", 'a'),
            ("'あ'", 'あ'),
            ("'😀'", '😀'),
            (r"'\n'", '\n'),
            (r"'\r'", '\r'),
            (r"'\t'", '\t'),
            (r"'\\'", '\\'),
            (r"'\''", '\''),
            (r#"'\"'"#, '"'),
            (r"'\0'", '\0'),
            (r"'\u{41}'", 'A'),
            (r"'\u{1F600}'", '😀'),
            ("'\"'", '"'),
        ];
        for (source, expected) in cases {
            let (token, mut lexer) = lex_one(source);
            assert_eq!(token.token_type, TokenType::Char(expected), "{source}");
            assert_eq!(token.literal, source);
            assert_eq!(token.span, Span::new(0, source.len()));
            assert_eq!(lexer.next_token().token_type, TokenType::Eof);
        }
    }

    #[test]
    fn char_literal_errors_cover_the_whole_literal_and_recover() {
        let cases = [
            ("''", CharLiteralProblem::Empty, "empty character literal"),
            (
                "'ab'",
                CharLiteralProblem::TooLong,
                "more than one character",
            ),
            (
                "'e\u{301}'",
                CharLiteralProblem::TooLong,
                "more than one character",
            ),
            (
                "'\0'",
                CharLiteralProblem::Control,
                "control character must be escaped",
            ),
            (
                "'\t'",
                CharLiteralProblem::Control,
                "control character must be escaped",
            ),
            (
                "'\u{7f}'",
                CharLiteralProblem::Control,
                "control character must be escaped",
            ),
            (
                "'''",
                CharLiteralProblem::UnescapedQuote,
                "unescaped single quote",
            ),
            (
                r"'\q'",
                CharLiteralProblem::UnknownEscape('q'),
                r"unknown escape `\q`",
            ),
        ];
        for (literal, problem, reason) in cases {
            let (token, mut lexer) = lex_one(&format!("{literal};"));
            assert_eq!(token.literal, literal);
            assert_eq!(token.span, Span::new(0, literal.len()), "{literal}");
            let TokenType::Invalid(kind) = token.token_type else {
                panic!("{literal}");
            };
            assert_eq!(kind, LexErrorKind::InvalidCharLiteral(problem), "{literal}");
            assert!(
                kind.message()
                    .starts_with(&format!("invalid character literal: {reason}; ")),
                "{}",
                kind.message()
            );
            assert_eq!(lexer.next_token().token_type, TokenType::Semicolon);
        }
        assert_eq!(
            LexErrorKind::InvalidCharLiteral(CharLiteralProblem::TooLong).message(),
            r#"invalid character literal: more than one character; write one character or one of \n \r \t \\ \' \" \0 \u{...}"#
        );
    }

    #[test]
    fn char_literal_unicode_escape_errors_point_at_the_escape() {
        let cases = [
            (r"'\u41'", UnicodeEscapeProblem::MissingOpenBrace, (1, 3)),
            (r"'\u{}'", UnicodeEscapeProblem::Empty, (1, 5)),
            (
                r"'\u{1234567}'",
                UnicodeEscapeProblem::TooManyDigits,
                (1, 12),
            ),
            (r"'\u{12G}'", UnicodeEscapeProblem::NotHex, (1, 8)),
            (r"'\u{41'", UnicodeEscapeProblem::MissingCloseBrace, (1, 6)),
            (
                r"'\u{D800}'",
                UnicodeEscapeProblem::Surrogate(0xD800),
                (1, 9),
            ),
            (
                r"'\u{110000}'",
                UnicodeEscapeProblem::TooLarge(0x110000),
                (1, 11),
            ),
        ];
        for (literal, problem, (from, to)) in cases {
            let (token, mut lexer) = lex_one(&format!("{literal};"));
            assert_eq!(token.literal, literal);
            assert_eq!(token.span, Span::new(from, to), "{literal}");
            assert_eq!(
                token.token_type,
                TokenType::Invalid(LexErrorKind::InvalidUnicodeEscape(problem)),
                "{literal}"
            );
            assert_eq!(lexer.next_token().token_type, TokenType::Semicolon);
        }
    }

    #[test]
    fn unterminated_char_literal_ends_at_line_break_or_eof() {
        for (literal, rest) in [("'a", "\n;"), (r"'\", "\r\n;"), ("'", ""), ("'ab", "")] {
            let (token, mut lexer) = lex_one(&format!("{literal}{rest}"));
            assert_eq!(token.literal, literal);
            assert_eq!(token.span, Span::new(0, literal.len()));
            assert_eq!(
                token.token_type,
                TokenType::Invalid(LexErrorKind::UnterminatedCharLiteral)
            );
            let next = if rest.is_empty() {
                TokenType::Eof
            } else {
                TokenType::Semicolon
            };
            assert_eq!(lexer.next_token().token_type, next);
        }
        assert_eq!(
            LexErrorKind::UnterminatedCharLiteral.message(),
            "unterminated character literal: expected a closing `'` on the same line"
        );
    }

    #[test]
    fn byte_and_char_literals_are_told_apart() {
        let mut lexer = Lexer::new("b'b' 'b' ab'b'".into());
        assert!(matches!(lexer.next_token().token_type, TokenType::Int(_)));
        assert_eq!(lexer.next_token().token_type, TokenType::Char('b'));
        assert_eq!(lexer.next_token().token_type, TokenType::Ident("ab".into()));
        assert_eq!(lexer.next_token().token_type, TokenType::Char('b'));
    }

    fn lex_types_and_literals(source: &str) -> Vec<(TokenType, String)> {
        let mut lexer = Lexer::new(source.to_string());
        let mut tokens = Vec::new();

        loop {
            let token = lexer.next_token();
            let at_eof = token.token_type == TokenType::Eof;
            tokens.push((token.token_type, token.literal));
            if at_eof {
                return tokens;
            }
        }
    }

    #[test]
    fn shift_tokens_preserve_operator_boundaries_and_literals() {
        let cases = [
            (
                "a<<b",
                vec![
                    (TokenType::Ident("a".to_string()), "a".to_string()),
                    (TokenType::Shl, "<<".to_string()),
                    (TokenType::Ident("b".to_string()), "b".to_string()),
                    (TokenType::Eof, "".to_string()),
                ],
            ),
            (
                "a>>b",
                vec![
                    (TokenType::Ident("a".to_string()), "a".to_string()),
                    (TokenType::Shr, ">>".to_string()),
                    (TokenType::Ident("b".to_string()), "b".to_string()),
                    (TokenType::Eof, "".to_string()),
                ],
            ),
            (
                "a<<=b",
                vec![
                    (TokenType::Ident("a".to_string()), "a".to_string()),
                    (TokenType::Shl, "<<".to_string()),
                    (TokenType::Assign, "=".to_string()),
                    (TokenType::Ident("b".to_string()), "b".to_string()),
                    (TokenType::Eof, "".to_string()),
                ],
            ),
            (
                "a>>=b",
                vec![
                    (TokenType::Ident("a".to_string()), "a".to_string()),
                    (TokenType::Shr, ">>".to_string()),
                    (TokenType::Assign, "=".to_string()),
                    (TokenType::Ident("b".to_string()), "b".to_string()),
                    (TokenType::Eof, "".to_string()),
                ],
            ),
            (
                "a< <b",
                vec![
                    (TokenType::Ident("a".to_string()), "a".to_string()),
                    (TokenType::Lt, "<".to_string()),
                    (TokenType::Lt, "<".to_string()),
                    (TokenType::Ident("b".to_string()), "b".to_string()),
                    (TokenType::Eof, "".to_string()),
                ],
            ),
            (
                "a<=b",
                vec![
                    (TokenType::Ident("a".to_string()), "a".to_string()),
                    (TokenType::LtEq, "<=".to_string()),
                    (TokenType::Ident("b".to_string()), "b".to_string()),
                    (TokenType::Eof, "".to_string()),
                ],
            ),
            (
                "a>=b",
                vec![
                    (TokenType::Ident("a".to_string()), "a".to_string()),
                    (TokenType::GtEq, ">=".to_string()),
                    (TokenType::Ident("b".to_string()), "b".to_string()),
                    (TokenType::Eof, "".to_string()),
                ],
            ),
        ];

        for (source, expected) in cases {
            assert_eq!(lex_types_and_literals(source), expected, "{source}");
        }
    }

    #[test]
    fn bitwise_tokens_are_distinct_from_logical_and_or() {
        let cases = [
            (
                "a&&b",
                vec![
                    (TokenType::Ident("a".to_string()), "a".to_string()),
                    (TokenType::And, "&&".to_string()),
                    (TokenType::Ident("b".to_string()), "b".to_string()),
                    (TokenType::Eof, "".to_string()),
                ],
            ),
            (
                "a & &b",
                vec![
                    (TokenType::Ident("a".to_string()), "a".to_string()),
                    (TokenType::BitAnd, "&".to_string()),
                    (TokenType::BitAnd, "&".to_string()),
                    (TokenType::Ident("b".to_string()), "b".to_string()),
                    (TokenType::Eof, "".to_string()),
                ],
            ),
            (
                "a&b",
                vec![
                    (TokenType::Ident("a".to_string()), "a".to_string()),
                    (TokenType::BitAnd, "&".to_string()),
                    (TokenType::Ident("b".to_string()), "b".to_string()),
                    (TokenType::Eof, "".to_string()),
                ],
            ),
            (
                "&&&",
                vec![
                    (TokenType::And, "&&".to_string()),
                    (TokenType::BitAnd, "&".to_string()),
                    (TokenType::Eof, "".to_string()),
                ],
            ),
            (
                "&=b",
                vec![
                    (TokenType::BitAnd, "&".to_string()),
                    (TokenType::Assign, "=".to_string()),
                    (TokenType::Ident("b".to_string()), "b".to_string()),
                    (TokenType::Eof, "".to_string()),
                ],
            ),
            (
                "a||b",
                vec![
                    (TokenType::Ident("a".to_string()), "a".to_string()),
                    (TokenType::Or, "||".to_string()),
                    (TokenType::Ident("b".to_string()), "b".to_string()),
                    (TokenType::Eof, "".to_string()),
                ],
            ),
            (
                "a | |b",
                vec![
                    (TokenType::Ident("a".to_string()), "a".to_string()),
                    (TokenType::BitOr, "|".to_string()),
                    (TokenType::BitOr, "|".to_string()),
                    (TokenType::Ident("b".to_string()), "b".to_string()),
                    (TokenType::Eof, "".to_string()),
                ],
            ),
            (
                "a|b",
                vec![
                    (TokenType::Ident("a".to_string()), "a".to_string()),
                    (TokenType::BitOr, "|".to_string()),
                    (TokenType::Ident("b".to_string()), "b".to_string()),
                    (TokenType::Eof, "".to_string()),
                ],
            ),
            (
                "|||",
                vec![
                    (TokenType::Or, "||".to_string()),
                    (TokenType::BitOr, "|".to_string()),
                    (TokenType::Eof, "".to_string()),
                ],
            ),
            (
                "|=b",
                vec![
                    (TokenType::BitOr, "|".to_string()),
                    (TokenType::Assign, "=".to_string()),
                    (TokenType::Ident("b".to_string()), "b".to_string()),
                    (TokenType::Eof, "".to_string()),
                ],
            ),
            (
                "a^b",
                vec![
                    (TokenType::Ident("a".to_string()), "a".to_string()),
                    (TokenType::BitXor, "^".to_string()),
                    (TokenType::Ident("b".to_string()), "b".to_string()),
                    (TokenType::Eof, "".to_string()),
                ],
            ),
            (
                "^=b",
                vec![
                    (TokenType::BitXor, "^".to_string()),
                    (TokenType::Assign, "=".to_string()),
                    (TokenType::Ident("b".to_string()), "b".to_string()),
                    (TokenType::Eof, "".to_string()),
                ],
            ),
            (
                "~a",
                vec![
                    (TokenType::BitNot, "~".to_string()),
                    (TokenType::Ident("a".to_string()), "a".to_string()),
                    (TokenType::Eof, "".to_string()),
                ],
            ),
        ];

        for (source, expected) in cases {
            assert_eq!(lex_types_and_literals(source), expected, "{source}");
        }
    }

    fn decimal_int(value: u64) -> TokenType {
        let parsed = parse_integer_literal(&value.to_string(), IntegerRadix::Decimal).unwrap();
        TokenType::Int(parsed)
    }

    fn assert_integer_token(
        token: Token,
        radix: IntegerRadix,
        value: u64,
        literal: &str,
        start: usize,
    ) {
        let TokenType::Int(parsed) = token.token_type else {
            panic!(
                "expected integer token for {literal}, got {:?}",
                token.token_type
            );
        };
        assert_eq!(parsed.radix, radix, "{literal}");
        assert_eq!(parsed.magnitude.value(), value, "{literal}");
        assert_eq!(token.literal, literal);
        assert_eq!(token.span, Span::new(start, start + literal.len()));
    }

    #[test]
    fn integer_tokens_preserve_radix_value_and_u64_boundaries() {
        let cases = [
            ("0b1010", IntegerRadix::Binary, 10),
            ("0o755", IntegerRadix::Octal, 493),
            ("485", IntegerRadix::Decimal, 485),
            ("0x1e5", IntegerRadix::Hexadecimal, 485),
            ("0x1E5", IntegerRadix::Hexadecimal, 485),
            ("18446744073709551615", IntegerRadix::Decimal, u64::MAX),
        ];

        for (literal, radix, value) in cases {
            assert_integer_token(
                Lexer::new(literal.to_string()).next_token(),
                radix,
                value,
                literal,
                0,
            );
        }
    }

    #[test]
    fn decimal_exponents_and_finite_decimal_fractions_remain_floats() {
        let cases = [("1e5", 100_000.0), ("1.25e2", 125.0), ("3.25", 3.25)];

        for (literal, expected) in cases {
            let token = Lexer::new(literal.to_string()).next_token();
            let TokenType::Float { value: actual, .. } = token.token_type else {
                panic!(
                    "expected float token for {literal}, got {:?}",
                    token.token_type
                );
            };
            assert_eq!(actual, expected, "{literal}");
            assert_eq!(token.literal, literal);
            assert_eq!(token.span, Span::new(0, literal.len()));
        }
    }

    #[test]
    fn integer_parse_failures_keep_the_complete_candidate_span_and_error_kind() {
        let cases = [
            ("0x", LexErrorKind::MalformedNumericLiteral),
            ("0b102", LexErrorKind::MalformedNumericLiteral),
            ("0o8", LexErrorKind::MalformedNumericLiteral),
            ("0x1g", LexErrorKind::MalformedNumericLiteral),
            ("12u8tail", LexErrorKind::MalformedNumericLiteral),
            (
                "18446744073709551616",
                LexErrorKind::NumericLiteralOutOfRange,
            ),
        ];

        for (literal, expected_error) in cases {
            let token = Lexer::new(literal.to_string()).next_token();
            assert_eq!(
                token.token_type,
                TokenType::Invalid(expected_error),
                "{literal}"
            );
            assert_eq!(token.literal, literal);
            assert_eq!(token.span, Span::new(0, literal.len()));
        }
    }

    #[test]
    fn test_next_token() {
        let input = "let five = 5;
        let ten = 10;
        let add = fn(x, y) {
        x + y;
        };
        let result = add(five, ten);
        !- / * 5;
        5 < 10 > 5;
        if (5 < 10) {
            return true;
        } else {
            return false;
        }
        10 == 10;
        10 != 9;
        ";

        let tests = vec![
            (TokenType::Let, "let"),
            (TokenType::Ident("five".to_string()), "five"),
            (TokenType::Assign, "="),
            (decimal_int(5), "5"),
            (TokenType::Semicolon, ";"),
            (TokenType::Let, "let"),
            (TokenType::Ident("ten".to_string()), "ten"),
            (TokenType::Assign, "="),
            (decimal_int(10), "10"),
            (TokenType::Semicolon, ";"),
            (TokenType::Let, "let"),
            (TokenType::Ident("add".to_string()), "add"),
            (TokenType::Assign, "="),
            (TokenType::Function, "fn"),
            (TokenType::LParen, "("),
            (TokenType::Ident("x".to_string()), "x"),
            (TokenType::Comma, ","),
            (TokenType::Ident("y".to_string()), "y"),
            (TokenType::RParen, ")"),
            (TokenType::LBrace, "{"),
            (TokenType::Ident("x".to_string()), "x"),
            (TokenType::Plus, "+"),
            (TokenType::Ident("y".to_string()), "y"),
            (TokenType::Semicolon, ";"),
            (TokenType::RBrace, "}"),
            (TokenType::Semicolon, ";"),
            (TokenType::Let, "let"),
            (TokenType::Ident("result".to_string()), "result"),
            (TokenType::Assign, "="),
            (TokenType::Ident("add".to_string()), "add"),
            (TokenType::LParen, "("),
            (TokenType::Ident("five".to_string()), "five"),
            (TokenType::Comma, ","),
            (TokenType::Ident("ten".to_string()), "ten"),
            (TokenType::RParen, ")"),
            (TokenType::Semicolon, ";"),
            (TokenType::Bang, "!"),
            (TokenType::Minus, "-"),
            (TokenType::Slash, "/"),
            (TokenType::Asterisk, "*"),
            (decimal_int(5), "5"),
            (TokenType::Semicolon, ";"),
            (decimal_int(5), "5"),
            (TokenType::Lt, "<"),
            (decimal_int(10), "10"),
            (TokenType::Gt, ">"),
            (decimal_int(5), "5"),
            (TokenType::Semicolon, ";"),
            (TokenType::If, "if"),
            (TokenType::LParen, "("),
            (decimal_int(5), "5"),
            (TokenType::Lt, "<"),
            (decimal_int(10), "10"),
            (TokenType::RParen, ")"),
            (TokenType::LBrace, "{"),
            (TokenType::Return, "return"),
            (TokenType::True, "true"),
            (TokenType::Semicolon, ";"),
            (TokenType::RBrace, "}"),
            (TokenType::Else, "else"),
            (TokenType::LBrace, "{"),
            (TokenType::Return, "return"),
            (TokenType::False, "false"),
            (TokenType::Semicolon, ";"),
            (TokenType::RBrace, "}"),
            (decimal_int(10), "10"),
            (TokenType::Eq, "=="),
            (decimal_int(10), "10"),
            (TokenType::Semicolon, ";"),
            (decimal_int(10), "10"),
            (TokenType::NotEq, "!="),
            (decimal_int(9), "9"),
            (TokenType::Semicolon, ";"),
            (TokenType::Eof, ""),
        ];

        let mut l = Lexer::new(input.to_string());

        for (i, (expected_type, expected_literal)) in tests.iter().enumerate() {
            let tok = l.next_token();
            assert_eq!(
                tok.token_type, *expected_type,
                "Test [{i}] - token type wrong. expected={:?}, got={:?}",
                expected_type, tok.token_type
            );
            assert_eq!(
                tok.literal, *expected_literal,
                "Test [{i}] - literal wrong. expected={:?}, got={:?}",
                expected_literal, tok.literal
            );
        }
    }

    #[test]
    fn test_literals() {
        // 小数部の値は 3.14 だと clippy::approx_constant (PIの近似) に当たるため 3.25 を使う
        let input = "123 123_456 0xFF 0b10 10u8 3.25 1.0e-10";
        let mut l = Lexer::new(input.to_string());

        let t1 = l.next_token();
        assert_eq!(t1.token_type, decimal_int(123));

        let t2 = l.next_token();
        assert_eq!(t2.token_type, decimal_int(123456));

        let t3 = l.next_token();
        assert_integer_token(t3, IntegerRadix::Hexadecimal, 255, "0xFF", 12);

        let t4 = l.next_token();
        assert_integer_token(t4, IntegerRadix::Binary, 2, "0b10", 17);

        let t5 = l.next_token();
        assert_integer_token(t5, IntegerRadix::Decimal, 10, "10u8", 22);

        let t6 = l.next_token();
        if let TokenType::Float { value: v, .. } = t6.token_type {
            assert!((v - 3.25).abs() < f64::EPSILON);
        } else {
            panic!("Expected Float, got {:?}", t6.token_type);
        }

        let t7 = l.next_token();
        if let TokenType::Float { value: v, .. } = t7.token_type {
            assert!((v - 1.0e-10).abs() < f64::EPSILON);
        } else {
            panic!("Expected Float, got {:?}", t7.token_type);
        }
    }

    #[test]
    fn valid_radix_literals_preserve_their_integer_values() {
        let cases = [("0b1010", 10), ("0o755", 493), ("0xABCD", 43_981)];

        for (literal, expected) in cases {
            let token = Lexer::new(literal.to_string()).next_token();

            let radix = if literal.starts_with("0b") {
                IntegerRadix::Binary
            } else if literal.starts_with("0o") {
                IntegerRadix::Octal
            } else {
                IntegerRadix::Hexadecimal
            };
            assert_integer_token(token, radix, expected, literal, 0);
        }
    }

    #[test]
    fn hex_e_digits_are_classified_as_integer_485() {
        for literal in ["0x1e5", "0x1E5"] {
            let token = Lexer::new(literal.to_string()).next_token();

            assert_integer_token(token, IntegerRadix::Hexadecimal, 485, literal, 0);
        }
    }

    #[test]
    fn consecutive_comments_preserve_tuple_positions_and_byte_spans() {
        let comments = "/* 位置 */ // position\r\n".repeat(4096);
        let mut lexer = Lexer::new(format!("p.{comments}0.1 /*"));
        let first_position = 2 + comments.len();
        for (kind, start, end) in [
            (TokenType::Ident("p".to_string()), 0, 1),
            (TokenType::Dot, 1, 2),
            (decimal_int(0), first_position, first_position + 1),
            (TokenType::Dot, first_position + 1, first_position + 2),
            (decimal_int(1), first_position + 2, first_position + 3),
            (
                TokenType::Invalid(LexErrorKind::UnterminatedBlockComment),
                first_position + 4,
                first_position + 6,
            ),
            (TokenType::Eof, first_position + 6, first_position + 6),
        ] {
            let token = lexer.next_token();
            assert_eq!(token.token_type, kind);
            assert_eq!(token.span, Span::new(start, end));
        }
    }

    #[test]
    fn test_comments_and_logic() {
        let input = "
        // This is a line comment
        let x = 10;
        /* This is a
           block comment */
        let y = 20;
        if (x > 5 && y < 30) {
            return true;
        }

        // Logical OR
        if (x < 0 || y > 100) {
            return false;
        }

        struct Point {
            x: i32,
            y: i32,
        }

        let p = Point { x: 1, y: 2 };
        p.x = 3;
        ";

        let tests = vec![
            (TokenType::Let, "let"),
            (TokenType::Ident("x".to_string()), "x"),
            (TokenType::Assign, "="),
            (decimal_int(10), "10"),
            (TokenType::Semicolon, ";"),
            (TokenType::Let, "let"),
            (TokenType::Ident("y".to_string()), "y"),
            (TokenType::Assign, "="),
            (decimal_int(20), "20"),
            (TokenType::Semicolon, ";"),
            (TokenType::If, "if"),
            (TokenType::LParen, "("),
            (TokenType::Ident("x".to_string()), "x"),
            (TokenType::Gt, ">"),
            (decimal_int(5), "5"),
            (TokenType::And, "&&"),
            (TokenType::Ident("y".to_string()), "y"),
            (TokenType::Lt, "<"),
            (decimal_int(30), "30"),
            (TokenType::RParen, ")"),
            (TokenType::LBrace, "{"),
            (TokenType::Return, "return"),
            (TokenType::True, "true"),
            (TokenType::Semicolon, ";"),
            (TokenType::RBrace, "}"),
            (TokenType::If, "if"),
            (TokenType::LParen, "("),
            (TokenType::Ident("x".to_string()), "x"),
            (TokenType::Lt, "<"),
            (decimal_int(0), "0"),
            (TokenType::Or, "||"),
            (TokenType::Ident("y".to_string()), "y"),
            (TokenType::Gt, ">"),
            (decimal_int(100), "100"),
            (TokenType::RParen, ")"),
            (TokenType::LBrace, "{"),
            (TokenType::Return, "return"),
            (TokenType::False, "false"),
            (TokenType::Semicolon, ";"),
            (TokenType::RBrace, "}"),
            (TokenType::Struct, "struct"),
            (TokenType::Ident("Point".to_string()), "Point"),
            (TokenType::LBrace, "{"),
            (TokenType::Ident("x".to_string()), "x"),
            (TokenType::Colon, ":"),
            (TokenType::I32, "i32"),
            (TokenType::Comma, ","),
            (TokenType::Ident("y".to_string()), "y"),
            (TokenType::Colon, ":"),
            (TokenType::I32, "i32"),
            (TokenType::Comma, ","),
            (TokenType::RBrace, "}"),
            (TokenType::Let, "let"),
            (TokenType::Ident("p".to_string()), "p"),
            (TokenType::Assign, "="),
            (TokenType::Ident("Point".to_string()), "Point"),
            (TokenType::LBrace, "{"),
            (TokenType::Ident("x".to_string()), "x"),
            (TokenType::Colon, ":"),
            (decimal_int(1), "1"),
            (TokenType::Comma, ","),
            (TokenType::Ident("y".to_string()), "y"),
            (TokenType::Colon, ":"),
            (decimal_int(2), "2"),
            (TokenType::RBrace, "}"),
            (TokenType::Semicolon, ";"),
            (TokenType::Ident("p".to_string()), "p"),
            (TokenType::Dot, "."),
            (TokenType::Ident("x".to_string()), "x"),
            (TokenType::Assign, "="),
            (decimal_int(3), "3"),
            (TokenType::Semicolon, ";"),
            (TokenType::Eof, ""),
        ];

        let mut l = Lexer::new(input.to_string());

        for (i, (expected_type, expected_literal)) in tests.iter().enumerate() {
            let tok = l.next_token();
            assert_eq!(
                tok.token_type, *expected_type,
                "Test [{i}] - token type wrong. expected={:?}, got={:?} literal={}",
                expected_type, tok.token_type, tok.literal
            );
            assert_eq!(
                tok.literal, *expected_literal,
                "Test [{i}] - literal wrong. expected={:?}, got={:?}",
                expected_literal, tok.literal
            );
        }
    }

    #[test]
    fn a_decimal_integer_suffix_does_not_change_how_the_literal_is_classified() {
        // `usize` と `isize` は末尾に `e` を持つ。字面全体で指数表記を探すと、この2つだけが
        // float へ回されて他の接尾辞と挙動が食い違う。
        for (source, literal) in [
            ("42u8", "42u8"),
            ("42i64", "42i64"),
            ("42usize", "42usize"),
            ("42isize", "42isize"),
        ] {
            let mut lexer = Lexer::new(source.to_string());
            assert_integer_token(lexer.next_token(), IntegerRadix::Decimal, 42, literal, 0);
        }
    }

    #[test]
    fn a_prefixed_and_a_decimal_literal_agree_on_the_same_suffix() {
        // 基数prefixの有無で接尾辞の扱いが変わってはいけない。
        let mut decimal = Lexer::new("255usize".to_string());
        assert_integer_token(
            decimal.next_token(),
            IntegerRadix::Decimal,
            255,
            "255usize",
            0,
        );

        let mut hexadecimal = Lexer::new("0xFFusize".to_string());
        assert_integer_token(
            hexadecimal.next_token(),
            IntegerRadix::Hexadecimal,
            255,
            "0xFFusize",
            0,
        );
    }

    #[test]
    fn exponent_notation_is_still_a_float_when_no_suffix_hides_it() {
        for source in ["1e5", "1E5", "1.5", "1.5f32", "1e-3"] {
            let mut lexer = Lexer::new(source.to_string());
            let token = lexer.next_token();
            assert!(
                matches!(token.token_type, TokenType::Float { .. }),
                "{source}: got {:?}",
                token.token_type
            );
        }
    }

    #[test]
    fn a_suffix_that_is_not_an_integer_suffix_is_still_rejected() {
        for source in ["42f32", "42hello", "42e"] {
            let mut lexer = Lexer::new(source.to_string());
            let token = lexer.next_token();
            assert!(
                matches!(token.token_type, TokenType::Invalid(_)),
                "{source}: got {:?}",
                token.token_type
            );
        }
    }

    #[test]
    fn a_float_token_keeps_the_suffix_that_was_written() {
        let cases = [
            ("1.5f32", Some(FloatSuffix::F32)),
            ("1.5f64", Some(FloatSuffix::F64)),
            ("1e2f32", Some(FloatSuffix::F32)),
            ("1.5", None),
            ("1e2", None),
        ];

        for (source, expected) in cases {
            let mut lexer = Lexer::new(source.to_string());
            let token = lexer.next_token();
            let TokenType::Float { suffix, .. } = token.token_type else {
                panic!(
                    "expected a float token for {source}, got {:?}",
                    token.token_type
                );
            };
            assert_eq!(suffix, expected, "{source}");
        }
    }

    #[test]
    fn a_float_token_keeps_the_value_it_had_before_suffix_capture() {
        for (source, value) in [("1.5f32", 1.5), ("1e2f32", 100.0), ("1.25", 1.25)] {
            let mut lexer = Lexer::new(source.to_string());
            let TokenType::Float { value: actual, .. } = lexer.next_token().token_type else {
                panic!("expected a float token for {source}");
            };
            assert_eq!(actual, value, "{source}");
        }
    }

    #[test]
    fn unicode_escapes_in_strings_decode_to_utf8_and_keep_embedded_nul() {
        for (source, expected) in [
            (r#""\u{41}""#, "A"),
            (r#""\u{3042}""#, "あ"),
            (r#""\u{1F600}""#, "😀"),
            (r#""\u{1f600}x""#, "😀x"),
            (r#""\u{10FFFF}""#, "\u{10FFFF}"),
            (r#""\u{000041}""#, "A"),
            (r#""a\u{0}b""#, "a\0b"),
        ] {
            let mut lexer = Lexer::new(source.to_owned());
            let token = lexer.next_token();
            assert_eq!(
                token.token_type,
                TokenType::String(expected.to_owned()),
                "{source}"
            );
            assert_eq!(token.literal, source);
            assert_eq!(token.span, Span::new(0, source.len()));
            assert_eq!(lexer.next_token().token_type, TokenType::Eof);
        }
        assert_eq!(
            Lexer::new(r#""\u{0}""#.to_owned()).next_token().token_type,
            TokenType::String("\0".to_owned())
        );
    }

    #[test]
    fn invalid_unicode_escapes_report_the_designed_range_and_recover() {
        use UnicodeEscapeProblem::*;
        // MissingCloseBrace は直後の `b` も読んだ所に含める。
        // (escape, problem, 診断の範囲 (escape 内のバイト範囲), message)
        for (escape, problem, range, message) in [
            (
                r"\u41",
                MissingOpenBrace,
                (0, 2),
                "invalid unicode escape: expected `{` after `\\u`",
            ),
            (
                r"\u{}",
                Empty,
                (0, 4),
                "invalid unicode escape: expected 1 to 6 hex digits between `{` and `}`",
            ),
            (
                r"\u{1234567}",
                TooManyDigits,
                (0, 11),
                "invalid unicode escape: more than 6 hex digits",
            ),
            (
                r"\u{12G}",
                NotHex,
                (0, 7),
                "invalid unicode escape: contains a character that is not a hex digit",
            ),
            (
                r"\u{41",
                MissingCloseBrace,
                (0, 6),
                "invalid unicode escape: expected a closing `}`",
            ),
            (
                r"\u{D800}",
                Surrogate(0xD800),
                (0, 8),
                "invalid unicode escape `\\u{D800}`: surrogate code points are not characters",
            ),
            (
                r"\u{110000}",
                TooLarge(0x11_0000),
                (0, 10),
                "invalid unicode escape `\\u{110000}`: the maximum code point is U+10FFFF",
            ),
        ] {
            let source = format!("\"a{escape}b\" ;");
            let mut lexer = Lexer::new(source.clone());
            let token = lexer.next_token();
            assert_eq!(
                token.token_type,
                TokenType::Invalid(LexErrorKind::InvalidUnicodeEscape(problem)),
                "{escape}"
            );
            assert_eq!(token.span, Span::new(2 + range.0, 2 + range.1), "{escape}");
            let TokenType::Invalid(kind) = token.token_type else {
                unreachable!()
            };
            assert_eq!(kind.message(), message);
            assert_eq!(token.literal, &source[..source.len() - 2], "{escape}");
            assert_eq!(
                lexer.next_token().token_type,
                TokenType::Semicolon,
                "{escape}"
            );
        }
    }

    #[test]
    fn a_missing_close_brace_stops_before_the_closing_quote() {
        let mut lexer = Lexer::new(r#""\u{41" ;"#.to_owned());
        let token = lexer.next_token();
        assert_eq!(token.span, Span::new(1, 6));
        assert_eq!(
            token.token_type,
            TokenType::Invalid(LexErrorKind::InvalidUnicodeEscape(
                UnicodeEscapeProblem::MissingCloseBrace
            ))
        );
        assert_eq!(lexer.next_token().token_type, TokenType::Semicolon);
    }

    #[test]
    fn byte_literals_keep_their_diagnostics_for_unicode_escapes() {
        let mut lexer = Lexer::new(r"b'\u{41}';".to_owned());
        let token = lexer.next_token();
        assert_eq!(
            token.token_type,
            TokenType::Invalid(LexErrorKind::InvalidByteLiteral(
                ByteLiteralProblem::TooLong
            ))
        );
        assert_eq!(token.span, Span::new(0, 9));
        assert_eq!(lexer.next_token().token_type, TokenType::Semicolon);
        let token = Lexer::new(String::from("b'\\u'")).next_token();
        assert_eq!(
            token.token_type,
            TokenType::Invalid(LexErrorKind::InvalidByteLiteral(
                ByteLiteralProblem::UnknownEscape('u')
            ))
        );
    }
}
