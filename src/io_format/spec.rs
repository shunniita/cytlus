use crate::diagnostic::{Diagnostic, Span};
use crate::lexer::decode_escape;
use crate::token::Token;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(crate) enum FormatKind {
    Print,
    Buffer,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct FormatPlan {
    pub(crate) kind: FormatKind,
    pub(crate) pieces: Vec<Piece>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Piece {
    Literal(Vec<u8>),
    Convert {
        argument: usize,
        spec: ConversionSpec,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ConversionSpec {
    pub(crate) conversion: Conversion,
    pub(crate) flags: Flags,
    pub(crate) width: Option<u16>,
    pub(crate) precision: Option<u16>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Conversion {
    Decimal,
    Integer,
    Unsigned,
    Hex,
    UpperHex,
    Octal,
    Str,
    Char,
    Fixed,
    UpperFixed,
    Exponent,
    UpperExponent,
    General,
    UpperGeneral,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Flags(u8);

impl Flags {
    pub(crate) fn bits(self) -> u8 {
        self.0
    }

    #[cfg(test)]
    pub(crate) fn contains(self, flag: Self) -> bool {
        self.0 & flag.0 != 0
    }

    pub(crate) const LEFT: Self = Self(1);
    pub(crate) const PLUS: Self = Self(2);
    pub(crate) const SPACE: Self = Self(4);
    pub(crate) const ALTERNATE: Self = Self(8);
    pub(crate) const ZERO: Self = Self(16);
}

pub(crate) fn parse(
    kind: FormatKind,
    value: &[u8],
    token: &Token,
) -> Result<FormatPlan, Diagnostic> {
    let mut parser = Parser { value, pos: 0 };
    let mut pieces = Vec::new();
    let mut literal = Vec::new();
    let mut argument = 0;
    while let Some(byte) = parser.peek() {
        parser.pos += 1;
        if byte != b'%' {
            literal.push(byte);
        } else if parser.peek() == Some(b'%') {
            parser.pos += 1;
            literal.push(b'%');
        } else {
            if !literal.is_empty() {
                pieces.push(Piece::Literal(std::mem::take(&mut literal)));
            }
            let spec = parser.spec().map_err(|error| source_error(error, token))?;
            pieces.push(Piece::Convert { argument, spec });
            argument += 1;
        }
    }
    if !literal.is_empty() {
        pieces.push(Piece::Literal(literal));
    }
    Ok(FormatPlan { kind, pieces })
}

fn source_error(error: Diagnostic, token: &Token) -> Diagnostic {
    // Only the first error needs a source position, so the raw token is re-decoded per lookup.
    let chars: Vec<char> = token.literal.chars().collect();
    let offset = |decoded: usize| {
        let (mut done, mut raw, mut index) = (0, 1, 1);
        while done < decoded {
            let (width, raw_bytes, consumed) = if chars[index] == '\\' {
                let (value, len) = decode_escape(&chars[index + 1..], '"');
                let bytes = chars[index..=index + len]
                    .iter()
                    .map(|c| c.len_utf8())
                    .sum();
                (value.map_or(1, char::len_utf8), bytes, 1 + len)
            } else {
                (chars[index].len_utf8(), chars[index].len_utf8(), 1)
            };
            // A decoded offset inside a multi-byte escape maps to the start of that escape.
            if done + width > decoded {
                break;
            }
            done += width;
            raw += raw_bytes;
            index += consumed;
        }
        token.span.start + raw
    };
    Diagnostic::new(
        error.message,
        Span::new(offset(error.span.start), offset(error.span.end)),
    )
}

struct Parser<'a> {
    value: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.value.get(self.pos).copied()
    }

    fn spec(&mut self) -> Result<ConversionSpec, Diagnostic> {
        let start = self.pos - 1;
        let mut flags = Flags::default();
        while let Some(flag) = self.peek().and_then(Flags::from_byte) {
            flags.0 |= flag.0;
            self.pos += 1;
        }
        let flag_end = self.pos;
        let width = self.number("width")?;
        let precision_start = self.pos;
        let precision = if self.peek() == Some(b'.') {
            self.pos += 1;
            Some(self.number("precision")?.unwrap_or(0))
        } else {
            None
        };
        let Some(byte) = self.peek() else {
            return Err(Diagnostic::new(
                "incomplete format conversion",
                Span::new(start, self.pos),
            ));
        };
        if byte == b'%' {
            return Err(Diagnostic::new(
                "`%%` does not accept flags, width or precision",
                Span::new(start + 1, self.pos),
            ));
        }
        let conversion =
            Conversion::from_byte(byte).ok_or_else(|| self.invalid_conversion(byte))?;
        if let Some(index) = (start + 1..flag_end).find(|&i| !conversion.accepts(self.value[i])) {
            let flag = char::from(self.value[index]);
            return Err(Diagnostic::new(
                format!("flag `{flag}` is not allowed with `%{}`", char::from(byte)),
                Span::new(index, index + 1),
            ));
        }
        if conversion == Conversion::Char && precision.is_some() {
            return Err(Diagnostic::new(
                "precision is not allowed with `%c`",
                Span::new(precision_start, self.pos),
            ));
        }
        self.pos += 1;
        Ok(ConversionSpec {
            conversion,
            flags,
            width,
            precision,
        })
    }

    fn number(&mut self, field: &str) -> Result<Option<u16>, Diagnostic> {
        let start = self.pos;
        if self.peek() == Some(b'*') {
            return Err(Diagnostic::new(
                format!("dynamic format {field} is not supported"),
                Span::new(start, start + 1),
            ));
        }
        let mut n = 0u16;
        while let Some(digit @ b'0'..=b'9') = self.peek() {
            n = n.saturating_mul(10).saturating_add(u16::from(digit - b'0'));
            self.pos += 1;
        }
        if n > 4095 {
            return Err(Diagnostic::new(
                format!("format {field} exceeds 4095"),
                Span::new(start, self.pos),
            ));
        }
        Ok((self.pos != start).then_some(n))
    }

    fn invalid_conversion(&self, byte: u8) -> Diagnostic {
        let start = self.pos;
        let span = Span::new(start, start + 1);
        match byte {
            b'h' | b'l' | b'j' | b'z' | b't' | b'L' => {
                let doubled =
                    matches!(byte, b'h' | b'l') && self.value.get(start + 1) == Some(&byte);
                Diagnostic::new(
                    "format length modifiers are not supported",
                    Span::new(start, start + 1 + usize::from(doubled)),
                )
            }
            b'p' | b'n' | b'a' | b'A' => Diagnostic::new(
                format!("unsupported format conversion `%{}`", char::from(byte)),
                span,
            ),
            _ => {
                let ch = String::from_utf8_lossy(&self.value[start..])
                    .chars()
                    .next()
                    .unwrap();
                Diagnostic::new(
                    format!("unknown format conversion `{}`", ch.escape_debug()),
                    Span::new(start, start + ch.len_utf8()),
                )
            }
        }
    }
}

impl Flags {
    fn from_byte(byte: u8) -> Option<Self> {
        match byte {
            b'-' => Some(Self::LEFT),
            b'+' => Some(Self::PLUS),
            b' ' => Some(Self::SPACE),
            b'#' => Some(Self::ALTERNATE),
            b'0' => Some(Self::ZERO),
            _ => None,
        }
    }
}

impl Conversion {
    pub(crate) fn symbol(self) -> char {
        match self {
            Self::Decimal => 'd',
            Self::Integer => 'i',
            Self::Unsigned => 'u',
            Self::Hex => 'x',
            Self::UpperHex => 'X',
            Self::Octal => 'o',
            Self::Str => 's',
            Self::Char => 'c',
            Self::Fixed => 'f',
            Self::UpperFixed => 'F',
            Self::Exponent => 'e',
            Self::UpperExponent => 'E',
            Self::General => 'g',
            Self::UpperGeneral => 'G',
        }
    }

    fn accepts(self, flag: u8) -> bool {
        use Conversion::*;
        match flag {
            b'#' => !matches!(self, Decimal | Integer | Unsigned | Str | Char),
            b'0' => !matches!(self, Str | Char),
            b'+' | b' ' => !matches!(self, Unsigned | Hex | UpperHex | Octal | Str | Char),
            _ => true,
        }
    }

    fn from_byte(byte: u8) -> Option<Self> {
        match byte {
            b'd' => Some(Self::Decimal),
            b'i' => Some(Self::Integer),
            b'u' => Some(Self::Unsigned),
            b'x' => Some(Self::Hex),
            b'X' => Some(Self::UpperHex),
            b'o' => Some(Self::Octal),
            b's' => Some(Self::Str),
            b'c' => Some(Self::Char),
            b'f' => Some(Self::Fixed),
            b'F' => Some(Self::UpperFixed),
            b'e' => Some(Self::Exponent),
            b'E' => Some(Self::UpperExponent),
            b'g' => Some(Self::General),
            b'G' => Some(Self::UpperGeneral),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::token::TokenType;

    fn plan(kind: FormatKind, spelling: &str) -> Result<FormatPlan, Diagnostic> {
        let token = Lexer::new(format!("\"{spelling}\"")).next_token();
        let TokenType::String(value) = &token.token_type else {
            panic!("invalid test literal: {token:?}");
        };
        parse(kind, value.as_bytes(), &token)
    }

    fn single(spelling: &str) -> ConversionSpec {
        let plan = plan(FormatKind::Print, spelling).unwrap();
        let [Piece::Convert { argument: 0, spec }] = plan.pieces.as_slice() else {
            panic!("unexpected plan for {spelling}: {plan:?}");
        };
        *spec
    }

    #[test]
    fn parses_every_allowed_flag_set_in_either_order_with_duplicates() {
        use Conversion::*;
        let conversions = [
            ('d', Decimal, "-+ 0"),
            ('i', Integer, "-+ 0"),
            ('u', Unsigned, "-0"),
            ('x', Hex, "-#0"),
            ('X', UpperHex, "-#0"),
            ('o', Octal, "-#0"),
            ('s', Str, "-"),
            ('f', Fixed, "-+ #0"),
            ('F', UpperFixed, "-+ #0"),
            ('e', Exponent, "-+ #0"),
            ('E', UpperExponent, "-+ #0"),
            ('g', General, "-+ #0"),
            ('G', UpperGeneral, "-+ #0"),
        ];
        let flags = [
            ('-', Flags::LEFT),
            ('+', Flags::PLUS),
            (' ', Flags::SPACE),
            ('#', Flags::ALTERNATE),
            ('0', Flags::ZERO),
        ];
        for (letter, conversion, allowed) in conversions {
            for mask in 0..32 {
                let selected: String = flags
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| mask & (1 << i) != 0)
                    .map(|(_, (ch, _))| ch)
                    .collect();
                if !selected.chars().all(|ch| allowed.contains(ch)) {
                    continue;
                }
                let reversed: String = selected.chars().rev().collect();
                let spelling = format!("%{reversed}{selected}12.03{letter}");
                let spec = single(&spelling);
                assert_eq!(spec.conversion, conversion, "{spelling}");
                assert_eq!(spec.width, Some(12));
                assert_eq!(spec.precision, Some(3));
                for (ch, flag) in flags {
                    assert_eq!(
                        spec.flags.contains(flag),
                        selected.contains(ch),
                        "{spelling}"
                    );
                }
            }
        }
    }

    #[test]
    fn distinguishes_omitted_fields_from_zero() {
        assert_eq!(single("%d").width, None);
        assert_eq!(single("%d").precision, None);
        assert_eq!(single("%000.d").width, None);
        assert_eq!(single("%000.d").flags, Flags::ZERO);
        assert_eq!(single("%000.d").precision, Some(0));
        assert_eq!(single("%.0g").precision, Some(0));
    }

    #[test]
    fn merges_percent_and_literal_bytes_and_numbers_only_values() {
        for kind in [FormatKind::Print, FormatKind::Buffer] {
            assert!(plan(kind, "").unwrap().pieces.is_empty());
            let result = plan(kind, r"文\0%%%%b%s%d%%x%%%.f\n").unwrap();
            assert_eq!(result.kind, kind);
            assert_eq!(
                result.pieces,
                [
                    Piece::Literal("文\0%%b".as_bytes().to_vec()),
                    Piece::Convert {
                        argument: 0,
                        spec: single("%s")
                    },
                    Piece::Convert {
                        argument: 1,
                        spec: single("%d")
                    },
                    Piece::Literal(b"%x%".to_vec()),
                    Piece::Convert {
                        argument: 2,
                        spec: single("%.f")
                    },
                    Piece::Literal(vec![b'\n']),
                ]
            );
        }
    }

    fn check_error(spelling: &str, message: &str, start: usize, end: usize) {
        let error = plan(FormatKind::Print, spelling).unwrap_err();
        assert_eq!(
            error,
            Diagnostic::new(message, Span::new(start, end)),
            "{spelling}"
        );
    }

    #[test]
    fn rejects_unknown_unsupported_and_incomplete_conversions() {
        check_error("%q", "unknown format conversion `q`", 2, 3);
        check_error("x%", "incomplete format conversion", 2, 3);
        check_error("%-12.", "incomplete format conversion", 1, 6);
        for c in "pnaA".chars() {
            check_error(
                &format!("%{c}"),
                &format!("unsupported format conversion `%{c}`"),
                2,
                3,
            );
        }
    }

    #[test]
    fn char_accepts_only_the_left_flag_and_a_width() {
        let spec = single("%-5c");
        assert_eq!(spec.conversion, Conversion::Char);
        assert_eq!(spec.flags, Flags::LEFT);
        assert_eq!(spec.width, Some(5));
        assert_eq!(spec.precision, None);
        for (flag, at) in [('+', 1), (' ', 1), ('#', 1), ('0', 1)] {
            check_error(
                &format!("%{flag}c"),
                &format!("flag `{flag}` is not allowed with `%c`"),
                at + 1,
                at + 2,
            );
        }
        check_error("%.1c", "precision is not allowed with `%c`", 2, 4);
        check_error("%5.c", "precision is not allowed with `%c`", 3, 4);
    }

    #[test]
    fn rejects_length_modifiers_and_dynamic_fields() {
        for modifier in ["h", "hh", "l", "ll", "j", "z", "t", "L"] {
            check_error(
                &format!("%{modifier}d"),
                "format length modifiers are not supported",
                2,
                2 + modifier.len(),
            );
        }
        check_error("%*d", "dynamic format width is not supported", 2, 3);
        check_error("%8.*f", "dynamic format precision is not supported", 4, 5);
    }

    #[test]
    fn rejects_incompatible_flags_at_the_first_offending_flag() {
        for (flag, conversions) in [('#', "dius"), ('0', "s"), ('+', "uxXos"), (' ', "uxXos")] {
            for c in conversions.chars() {
                check_error(
                    &format!("%-{flag}{flag}8.2{c}"),
                    &format!("flag `{flag}` is not allowed with `%{c}`"),
                    3,
                    4,
                );
            }
        }
        check_error("%-0+#s", "flag `0` is not allowed with `%s`", 3, 4);
    }

    #[test]
    fn rejects_decorated_percent() {
        for s in [
            "%-%", "%+%", "% %", "%#%", "%0%", "%8%", "%.%", "%.2%", "%-4.2%",
        ] {
            check_error(
                s,
                "`%%` does not accept flags, width or precision",
                2,
                s.len(),
            );
        }
    }

    #[test]
    fn bounds_width_and_precision_without_wrapping() {
        let spec = single("%04095.0004095f");
        assert_eq!(spec.width, Some(4095));
        assert_eq!(spec.precision, Some(4095));
        for digits in [
            "4096",
            "65536",
            "99999999999999999999999999999999999999999999999",
        ] {
            check_error(
                &format!("%{digits}d"),
                "format width exceeds 4095",
                2,
                2 + digits.len(),
            );
            check_error(
                &format!("%.{digits}g"),
                "format precision exceeds 4095",
                3,
                3 + digits.len(),
            );
        }
    }

    #[test]
    fn reports_the_original_column_after_escapes_and_utf8() {
        let source = "  \"日\\n\\r\\t\\\\\\\"\\0%d%q\"";
        let token = Lexer::with_base(source.to_owned(), 100).next_token();
        let TokenType::String(value) = &token.token_type else {
            panic!()
        };
        let error = parse(FormatKind::Print, value.as_bytes(), &token).unwrap_err();
        let offset = source.find('q').unwrap();
        assert_eq!(error.span, Span::new(100 + offset, 101 + offset));
        let local = Span::new(error.span.start - 100, error.span.end - 100);
        assert_eq!(
            crate::diagnostic::source_position(source, "case.cyt", local),
            "case.cyt:1:20"
        );
        check_error(r"\n%#u", "flag `#` is not allowed with `%u`", 4, 5);
        check_error(r"\0%4096d", "format width exceeds 4095", 4, 8);
        check_error(r"\t%界", "unknown format conversion `界`", 4, 7);
        check_error(r"%\n", r"unknown format conversion `\n`", 2, 4);
    }

    #[test]
    fn reports_the_source_column_after_unicode_escapes() {
        for (source, needle) in [
            ("  \"\\u{3042}%q\"", "q"),
            ("\"\\u{1F600}\\u{41}é%d%q\"", "q"),
            ("\"\\u{0}%q\"", "q"),
        ] {
            let token = Lexer::with_base(source.to_owned(), 100).next_token();
            let TokenType::String(value) = &token.token_type else {
                panic!("{token:?}")
            };
            let error = parse(FormatKind::Print, value.as_bytes(), &token).unwrap_err();
            let offset = source.find(needle).unwrap();
            assert_eq!(
                error.span,
                Span::new(100 + offset, 101 + offset),
                "{source}"
            );
        }
    }

    #[test]
    fn an_offset_inside_a_decoded_escape_maps_to_the_escape_start() {
        let source = r#""\u{3042}""#;
        let token = Lexer::new(source.to_owned()).next_token();
        let error = source_error(Diagnostic::new("m", Span::new(1, 2)), &token);
        assert_eq!(error.span, Span::new(1, 1));
        let error = source_error(Diagnostic::new("m", Span::new(0, 3)), &token);
        assert_eq!(error.span, Span::new(1, 9));
    }
}
