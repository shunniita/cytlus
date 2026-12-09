use std::num::IntErrorKind;

/// 整数リテラルを解釈する基数です。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum IntegerRadix {
    Binary,
    Octal,
    Decimal,
    Hexadecimal,
}

impl IntegerRadix {
    const fn base(self) -> u32 {
        match self {
            Self::Binary => 2,
            Self::Octal => 8,
            Self::Decimal => 10,
            Self::Hexadecimal => 16,
        }
    }

    const fn prefix(self) -> Option<&'static str> {
        match self {
            Self::Binary => Some("0b"),
            Self::Octal => Some("0o"),
            Self::Decimal => None,
            Self::Hexadecimal => Some("0x"),
        }
    }
}

/// Cytlusの整数リテラルが表す非負の数学的な大きさです。
///
/// 内部値は非公開にし、字面の解析やバイト値の検査を経由して生成します。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct IntegerMagnitude(u64);

impl IntegerMagnitude {
    /// 検証済みの数学的な値を返します。
    pub const fn value(self) -> u64 {
        self.0
    }

    /// 従来の符号付き64-bit整数表現に収まるかを返します。
    pub const fn fits_legacy_signed_range(self) -> bool {
        self.0 <= 9_223_372_036_854_775_807_u64
    }
}

/// 基数と値を一度の解析で確定した整数リテラルです。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct ParsedIntegerLiteral {
    pub radix: IntegerRadix,
    pub magnitude: IntegerMagnitude,
    /// 字面に書かれていた接尾辞。値の解釈には使いません。
    ///
    /// `isize` / `usize` も綴りとしては読み切ります。Cytlus の型名でないことは
    /// 型付けの層が診断するので、字句の段で 2 トークンへ割ってしまうと
    /// 「接尾辞が型名でない」という診断そのものを出せなくなります。
    pub suffix: Option<IntegerSuffix>,
}

impl ParsedIntegerLiteral {
    pub(crate) fn from_byte(value: u8) -> Self {
        Self {
            radix: IntegerRadix::Decimal,
            magnitude: IntegerMagnitude(u64::from(value)),
            suffix: Some(IntegerSuffix::U8),
        }
    }
}

/// 数値リテラルに書ける整数型の接尾辞です。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum IntegerSuffix {
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    /// Cytlus の型名ではありませんが、字句としては 1 トークンで読み切ります。
    Isize,
    /// Cytlus の型名ではありませんが、字句としては 1 トークンで読み切ります。
    Usize,
}

/// 数値リテラルに書ける浮動小数型の接尾辞です。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum FloatSuffix {
    F32,
    F64,
}

/// 整数字面を値へ変換できなかった理由です。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum IntegerLiteralParseError {
    Malformed,
    OutOfRange,
}

/// 綴りと接尾辞の対応。長い綴りを先に置き、`i8` が `isize` の前に一致しないようにします。
const INTEGER_SUFFIXES: [(&str, IntegerSuffix); 10] = [
    ("isize", IntegerSuffix::Isize),
    ("usize", IntegerSuffix::Usize),
    ("i16", IntegerSuffix::I16),
    ("i32", IntegerSuffix::I32),
    ("i64", IntegerSuffix::I64),
    ("u16", IntegerSuffix::U16),
    ("u32", IntegerSuffix::U32),
    ("u64", IntegerSuffix::U64),
    ("i8", IntegerSuffix::I8),
    ("u8", IntegerSuffix::U8),
];

/// 浮動小数の接尾辞の綴り。
const FLOAT_SUFFIXES: [(&str, FloatSuffix); 2] =
    [("f32", FloatSuffix::F32), ("f64", FloatSuffix::F64)];

/// 浮動小数字面から接尾辞を切り出します。
pub(crate) fn split_float_suffix(literal: &str) -> (&str, Option<FloatSuffix>) {
    FLOAT_SUFFIXES
        .iter()
        .find_map(|(spelling, suffix)| {
            literal
                .strip_suffix(spelling)
                .map(|body| (body, Some(*suffix)))
        })
        .unwrap_or((literal, None))
}

/// 完全な整数リテラル字面を、期待型と独立した数学的な値へ変換します。
pub fn parse_integer_literal(
    literal: &str,
    radix: IntegerRadix,
) -> Result<ParsedIntegerLiteral, IntegerLiteralParseError> {
    let body = match radix.prefix() {
        Some(prefix) => literal
            .strip_prefix(prefix)
            .ok_or(IntegerLiteralParseError::Malformed)?,
        None => literal,
    };
    let (digits, suffix) = split_integer_suffix(body);
    let mut normalized = String::with_capacity(digits.len());

    for ch in digits.chars() {
        if ch == '_' {
            continue;
        }
        if ch.to_digit(radix.base()).is_none() {
            return Err(IntegerLiteralParseError::Malformed);
        }
        normalized.push(ch);
    }

    if normalized.is_empty() {
        return Err(IntegerLiteralParseError::Malformed);
    }

    match u64::from_str_radix(&normalized, radix.base()) {
        Ok(value) => Ok(ParsedIntegerLiteral {
            radix,
            magnitude: IntegerMagnitude(value),
            suffix,
        }),
        Err(error) => match error.kind() {
            IntErrorKind::PosOverflow | IntErrorKind::NegOverflow => {
                Err(IntegerLiteralParseError::OutOfRange)
            }
            _ => Err(IntegerLiteralParseError::Malformed),
        },
    }
}

/// 既知の整数接尾辞を落とした本体を返します。
///
/// 接尾辞の集合はこの1箇所だけが持ちます。字句解析器が自前で持つと、どこまでが値で
/// どこからが接尾辞かの判断が2箇所に分かれ、互いにずれます。
pub(crate) fn strip_integer_suffix(literal_body: &str) -> &str {
    split_integer_suffix(literal_body).0
}

/// 既知の整数接尾辞を、残りの本体と切り離して返します。
pub(crate) fn split_integer_suffix(literal_body: &str) -> (&str, Option<IntegerSuffix>) {
    INTEGER_SUFFIXES
        .iter()
        .find_map(|(spelling, suffix)| {
            literal_body
                .strip_suffix(spelling)
                .map(|body| (body, Some(*suffix)))
        })
        .unwrap_or((literal_body, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_each_radix_without_changing_the_mathematical_value() {
        let cases = [
            ("0b1010", IntegerRadix::Binary, 10),
            ("0o755", IntegerRadix::Octal, 493),
            ("485", IntegerRadix::Decimal, 485),
            ("0x1e5", IntegerRadix::Hexadecimal, 485),
            ("0x1E5", IntegerRadix::Hexadecimal, 485),
        ];

        for (literal, radix, expected) in cases {
            let parsed = parse_integer_literal(literal, radix).unwrap();

            assert_eq!(parsed.radix, radix, "{literal}");
            assert_eq!(parsed.magnitude.value(), expected, "{literal}");
        }
    }

    #[test]
    fn accepts_existing_underscore_and_integer_suffix_forms() {
        let underscore_cases = [
            ("0b1010_0101", IntegerRadix::Binary, 0b1010_0101),
            ("0o7_5_5", IntegerRadix::Octal, 0o755),
            ("123_456", IntegerRadix::Decimal, 123_456),
            ("0x_FF", IntegerRadix::Hexadecimal, 0xff),
            ("10_u8", IntegerRadix::Decimal, 10),
        ];

        for (literal, radix, expected) in underscore_cases {
            assert_eq!(
                parse_integer_literal(literal, radix)
                    .unwrap()
                    .magnitude
                    .value(),
                expected,
                "{literal}"
            );
        }

        for suffix in [
            "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "isize", "usize",
        ] {
            let literal = format!("42{suffix}");
            assert_eq!(
                parse_integer_literal(&literal, IntegerRadix::Decimal)
                    .unwrap()
                    .magnitude
                    .value(),
                42,
                "{literal}"
            );
        }

        let prefixed_suffix_cases = [
            ("0b10u8", IntegerRadix::Binary, 2),
            ("0o10i16", IntegerRadix::Octal, 8),
            ("0xFFusize", IntegerRadix::Hexadecimal, 255),
        ];

        for (literal, radix, expected) in prefixed_suffix_cases {
            assert_eq!(
                parse_integer_literal(literal, radix)
                    .unwrap()
                    .magnitude
                    .value(),
                expected,
                "{literal}"
            );
        }
    }

    #[test]
    fn keeps_hexadecimal_f_digits_out_of_suffix_parsing() {
        assert_eq!(
            parse_integer_literal("0xfff32", IntegerRadix::Hexadecimal)
                .unwrap()
                .magnitude
                .value(),
            0x000f_ff32
        );
    }

    #[test]
    fn rejects_missing_digits_invalid_digits_mismatched_prefixes_and_tails() {
        let malformed = [
            ("", IntegerRadix::Decimal),
            ("0b", IntegerRadix::Binary),
            ("0b_", IntegerRadix::Binary),
            ("0o", IntegerRadix::Octal),
            ("0x", IntegerRadix::Hexadecimal),
            ("0b102", IntegerRadix::Binary),
            ("0o8", IntegerRadix::Octal),
            ("0xg", IntegerRadix::Hexadecimal),
            ("12abc", IntegerRadix::Decimal),
            ("12u128", IntegerRadix::Decimal),
            ("12u8tail", IntegerRadix::Decimal),
            ("101", IntegerRadix::Binary),
            ("0x10", IntegerRadix::Decimal),
            ("0b10", IntegerRadix::Hexadecimal),
        ];

        for (literal, radix) in malformed {
            assert_eq!(
                parse_integer_literal(literal, radix),
                Err(IntegerLiteralParseError::Malformed),
                "{literal} as {radix:?}"
            );
        }
    }

    #[test]
    fn parses_u64_boundaries_in_every_radix_and_rejects_the_next_value() {
        let maximums = [
            (
                "0b1111111111111111111111111111111111111111111111111111111111111111",
                IntegerRadix::Binary,
            ),
            ("0o1777777777777777777777", IntegerRadix::Octal),
            ("18446744073709551615u64", IntegerRadix::Decimal),
            ("0xffffffffffffffff", IntegerRadix::Hexadecimal),
        ];

        for (literal, radix) in maximums {
            assert_eq!(
                parse_integer_literal(literal, radix)
                    .unwrap()
                    .magnitude
                    .value(),
                u64::MAX,
                "{literal}"
            );
        }

        let overflows = [
            (
                "0b10000000000000000000000000000000000000000000000000000000000000000",
                IntegerRadix::Binary,
            ),
            ("0o2000000000000000000000", IntegerRadix::Octal),
            ("18446744073709551616", IntegerRadix::Decimal),
            ("0x10000000000000000", IntegerRadix::Hexadecimal),
        ];

        for (literal, radix) in overflows {
            assert_eq!(
                parse_integer_literal(literal, radix),
                Err(IntegerLiteralParseError::OutOfRange),
                "{literal}"
            );
        }
    }

    #[test]
    fn malformed_tail_takes_precedence_over_overflow_in_every_radix() {
        let malformed_overflows = [
            (
                "0b100000000000000000000000000000000000000000000000000000000000000002",
                IntegerRadix::Binary,
            ),
            ("0o20000000000000000000008", IntegerRadix::Octal),
            ("18446744073709551616z", IntegerRadix::Decimal),
            ("18446744073709551616u128", IntegerRadix::Decimal),
            ("0x10000000000000000g", IntegerRadix::Hexadecimal),
        ];

        for (literal, radix) in malformed_overflows {
            assert_eq!(
                parse_integer_literal(literal, radix),
                Err(IntegerLiteralParseError::Malformed),
                "{literal}"
            );
        }
    }

    #[test]
    fn reports_the_shared_legacy_signed_boundary() {
        let maximum = parse_integer_literal("9223372036854775807", IntegerRadix::Decimal)
            .unwrap()
            .magnitude;
        let first_wide = parse_integer_literal("9223372036854775808", IntegerRadix::Decimal)
            .unwrap()
            .magnitude;
        let unsigned_maximum = parse_integer_literal("18446744073709551615", IntegerRadix::Decimal)
            .unwrap()
            .magnitude;

        assert!(maximum.fits_legacy_signed_range());
        assert!(!first_wide.fits_legacy_signed_range());
        assert!(!unsigned_maximum.fits_legacy_signed_range());
    }

    #[test]
    fn a_parsed_integer_literal_keeps_the_suffix_that_was_written() {
        let cases = [
            ("42u8", IntegerRadix::Decimal, Some(IntegerSuffix::U8)),
            ("42i64", IntegerRadix::Decimal, Some(IntegerSuffix::I64)),
            ("42usize", IntegerRadix::Decimal, Some(IntegerSuffix::Usize)),
            ("42isize", IntegerRadix::Decimal, Some(IntegerSuffix::Isize)),
            ("42", IntegerRadix::Decimal, None),
            ("0xFFu8", IntegerRadix::Hexadecimal, Some(IntegerSuffix::U8)),
            ("0xFF", IntegerRadix::Hexadecimal, None),
        ];

        for (literal, radix, expected) in cases {
            let parsed = parse_integer_literal(literal, radix).expect("must parse");
            assert_eq!(parsed.suffix, expected, "{literal}");
        }
    }

    #[test]
    fn keeping_the_suffix_does_not_change_the_mathematical_value() {
        // 接尾辞を型情報として運ぶようになっても、値の解釈は変わらない
        let cases = [
            ("42u8", IntegerRadix::Decimal, 42),
            ("42usize", IntegerRadix::Decimal, 42),
            ("0xFFusize", IntegerRadix::Hexadecimal, 255),
            ("0xFFf32", IntegerRadix::Hexadecimal, 0xFFF32),
        ];

        for (literal, radix, value) in cases {
            let parsed = parse_integer_literal(literal, radix).expect("must parse");
            assert_eq!(parsed.magnitude.value(), value, "{literal}");
        }
    }

    #[test]
    fn isize_and_usize_are_read_as_suffixes_even_though_they_are_not_cytlus_types() {
        // 字句としては1トークンで読み切り、型でないことの診断は型付けの層が出す
        for literal in ["1usize", "1isize"] {
            let parsed = parse_integer_literal(literal, IntegerRadix::Decimal).expect("must parse");
            assert!(parsed.suffix.is_some(), "{literal}");
        }
    }
}
