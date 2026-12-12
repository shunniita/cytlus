use crate::source_map::SourceMap;
use std::ops::Range;

/// 数値リテラルの範囲外診断で共有する正規メッセージです。
///
/// Lexer由来と文脈検証由来の診断が同じ利用者向け契約を保つため、
/// Tokenやvalidatorではなく診断境界で一元管理します。
pub(crate) const NUMERIC_LITERAL_OUT_OF_RANGE_MESSAGE: &str =
    "numeric literal is out of range for its type";

/// ソース上の範囲を表します。
///
/// 位置の正本はソース先頭からの**バイトオフセット**の半開区間 `[start, end)` です。
/// 行番号・列番号を保持しないのは、正本を1つに固定して
/// バイト位置・文字数・表示幅の食い違いを型の外に出さないためです。
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        debug_assert!(start <= end, "span start must not exceed end");
        Span { start, end }
    }

    pub fn len(&self) -> usize {
        self.end - self.start
    }

    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }
}

/// コンパイルエラー1件を表す値です。
///
/// 重大度とエラーコードは持ちません。字句由来か構文由来かも型では区別せず、
/// 違いはメッセージ文面にのみ現れます。
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Diagnostic {
    pub message: String,
    pub span: Span,
}

impl Diagnostic {
    pub fn new(message: impl Into<String>, span: Span) -> Self {
        Diagnostic {
            message: message.into(),
            span,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct DiagnosticRule {
    location: &'static std::panic::Location<'static>,
    subject: usize,
}

#[derive(Debug, Clone)]
pub(crate) struct SemanticDiagnostic {
    pub(crate) diagnostic: Diagnostic,
    rule: DiagnosticRule,
}

impl SemanticDiagnostic {
    #[track_caller]
    pub(crate) fn new(message: impl Into<String>, span: Span) -> Self {
        Self {
            diagnostic: Diagnostic::new(message, span),
            rule: DiagnosticRule {
                location: std::panic::Location::caller(),
                subject: 0,
            },
        }
    }

    pub(crate) fn with_subject(mut self, subject: usize) -> Self {
        self.rule.subject = subject;
        self
    }

    pub(crate) fn key(&self) -> (Span, DiagnosticRule) {
        (self.span, self.rule)
    }
}

impl std::ops::Deref for SemanticDiagnostic {
    type Target = Diagnostic;

    fn deref(&self) -> &Diagnostic {
        &self.diagnostic
    }
}

impl PartialEq for SemanticDiagnostic {
    fn eq(&self, other: &Self) -> bool {
        self.diagnostic == other.diagnostic
    }
}

pub(crate) fn source_position(source: &str, name: &str, span: Span) -> String {
    let location = SourceLocation::resolve(source, span);
    format!("{name}:{}:{}", location.line, location.column)
}

/// 診断とソースから、人が読む提示テキストを生成します。
///
/// 副作用を持たない純関数です。標準エラー出力への書き込みは呼び出し側の責務です。
/// 戻り値は末尾に改行を含みません。
///
/// ヘッダの行・列は**元ソース**のUnicode scalar数で数えます。キャレットの位置と幅は
/// ヘッダの列ではなく、制御文字を可視化した**投影後**のscalar数から導きます。
/// 両者を分けないと、制御文字のエスケープで行が伸びたときにキャレットがずれます。
pub fn render(diagnostic: &Diagnostic, source: &str, source_name: &str) -> String {
    let location = SourceLocation::resolve(source, diagnostic.span);
    let projection = project_source_line(location.line_text, location.relative_span.clone());

    let line_number = location.line.to_string();
    let gutter = " ".repeat(line_number.len());
    let bar_indent = " ".repeat(line_number.len() + 1);

    format!(
        "error: {message}\n\
         {gutter}--> {source_name}:{line}:{column}\n\
         {bar_indent}|\n\
         {line_number} | {line_text}\n\
         {bar_indent}| {caret_pad}{carets}",
        message = diagnostic.message,
        gutter = gutter,
        source_name = source_name,
        line = location.line,
        column = location.column,
        bar_indent = bar_indent,
        line_number = line_number,
        line_text = projection.text,
        caret_pad = " ".repeat(projection.caret_offset),
        carets = "^".repeat(projection.caret_width),
    )
}

/// 通しoffsetの診断を、属するファイルの局所位置へ戻して `render` で提示します。
pub fn render_in(map: &SourceMap, diagnostic: &Diagnostic) -> String {
    let (file, span) = map.locate(diagnostic.span);
    let local = Diagnostic::new(diagnostic.message.clone(), span);
    render(&local, &file.source, &file.display_path)
}

/// バイトSpanから解決した、元ソース上の位置と行内の相対範囲。
///
/// 行・列は診断ヘッダだけが使う権威です。キャレットの座標には使いません。
struct SourceLocation<'a> {
    line: usize,
    column: usize,
    line_text: &'a str,
    /// `line_text` の先頭を0とするバイト範囲。文字境界へ丸め済み。
    relative_span: Range<usize>,
}

impl<'a> SourceLocation<'a> {
    fn resolve(source: &'a str, span: Span) -> Self {
        // span がソース長を超える場合も落ちないよう、末尾へ丸める
        let start = clamp_to_char_boundary(source, span.start.min(source.len()));

        let line_start = source[..start].rfind('\n').map(|i| i + 1).unwrap_or(0);
        // LF を行区切りとする。行末が LF なら、その直前の CR だけが CRLF の一部として
        // 区切りに属する。行中や EOF 直前の CR はソースの内容なので行テキストに残す。
        let line_end_with_delimiter = source[start..]
            .find('\n')
            .map(|offset| start + offset)
            .unwrap_or(source.len());
        let line_end = if line_end_with_delimiter > line_start
            && line_end_with_delimiter < source.len()
            && source.as_bytes()[line_end_with_delimiter - 1] == b'\r'
        {
            line_end_with_delimiter - 1
        } else {
            line_end_with_delimiter
        };

        let line = source[..start].matches('\n').count() + 1;
        let column = source[line_start..start].chars().count() + 1;
        let line_text = &source[line_start..line_end];

        // 範囲が行末を越える場合は行末までに切り詰める。
        let span_start = start.max(line_start).min(line_end);
        let span_end = clamp_to_char_boundary(source, span.end.min(line_end)).max(span_start);

        SourceLocation {
            line,
            column,
            line_text,
            relative_span: (span_start - line_start)..(span_end - line_start),
        }
    }
}

/// 行テキストを表示安全な形へ投影した結果。
///
/// `caret_offset` と `caret_width` は投影後の `text` に対するUnicode scalar数です。
struct DisplayProjection {
    text: String,
    caret_offset: usize,
    caret_width: usize,
}

/// 行テキストと行内の相対範囲を、表示安全なテキストとキャレット座標へ同時に投影します。
///
/// C0 (`U+0000..=U+001F`) と DEL/C1 (`U+007F..=U+009F`) だけを可視化します。
/// `char::escape_default` を無条件に使わないのは、非ASCIIの通常文字まで
/// `\u{3042}` のように展開してしまい、既存の列計算と食い違うためです。
fn project_source_line(line_text: &str, relative_span_bytes: Range<usize>) -> DisplayProjection {
    let mut text = String::with_capacity(line_text.len());
    let mut caret_offset = 0;
    let mut caret_width = 0;

    for (offset, character) in line_text.char_indices() {
        let projected_len = if is_display_control(character) {
            let escaped: String = character.escape_default().collect();
            let len = escaped.chars().count();
            text.push_str(&escaped);
            len
        } else {
            text.push(character);
            1
        };

        if offset < relative_span_bytes.start {
            caret_offset += projected_len;
        } else if offset < relative_span_bytes.end {
            caret_width += projected_len;
        }
    }

    DisplayProjection {
        text,
        // 空範囲やEOF位置でも位置が見えるよう、最小幅を1にする
        caret_width: caret_width.max(1),
        caret_offset,
    }
}

/// 表示時に可視化する制御文字かどうかを判定します。
///
/// タブや CR もここに含まれます。端末のセル幅を推定するのではなく、
/// 明示的なエスケープ表記として扱う方針です。
fn is_display_control(character: char) -> bool {
    matches!(character, '\u{0}'..='\u{1f}' | '\u{7f}'..='\u{9f}')
}

/// 与えられたバイト位置を、それ以下で最も近い文字境界へ丸めます。
fn clamp_to_char_boundary(source: &str, mut index: usize) -> usize {
    while index > 0 && !source.is_char_boundary(index) {
        index -= 1;
    }
    index
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_rendered_projection(
        source: &str,
        span: Span,
        expected_line: usize,
        expected_column: usize,
        expected_safe_text: &str,
        expected_caret_offset: usize,
        expected_caret_width: usize,
    ) {
        let diagnostic = Diagnostic::new("projection test", span);
        let rendered = render(&diagnostic, source, "a.cyt");
        let line_number = expected_line.to_string();
        let gutter = " ".repeat(line_number.len());
        let bar_indent = " ".repeat(line_number.len() + 1);
        let expected = format!(
            "error: projection test\n\
             {gutter}--> a.cyt:{expected_line}:{expected_column}\n\
             {bar_indent}|\n\
             {line_number} | {expected_safe_text}\n\
             {bar_indent}| {caret_pad}{carets}",
            caret_pad = " ".repeat(expected_caret_offset),
            carets = "^".repeat(expected_caret_width),
        );

        assert_eq!(rendered, expected);
    }

    #[test]
    fn renders_message_source_line_and_caret() {
        let source = "fn main() -> i32 {\n    let x = 5 @ 3;\n}\n";
        let at = source.find('@').unwrap();
        let d = Diagnostic::new("unknown character `@`", Span::new(at, at + 1));

        let expected = "\
error: unknown character `@`
 --> examples/hello.cyt:2:15
  |
2 |     let x = 5 @ 3;
  |               ^";

        assert_eq!(render(&d, source, "examples/hello.cyt"), expected);
    }

    #[test]
    fn caret_spans_the_whole_range() {
        let source = "let big = 99999999999999999999;\n";
        let start = source.find('9').unwrap();
        let end = source.find(';').unwrap();
        let d = Diagnostic::new("integer literal out of range", Span::new(start, end));

        let rendered = render(&d, source, "a.cyt");
        let caret_line = rendered.lines().last().unwrap();

        assert_eq!(
            caret_line,
            format!("  | {}{}", " ".repeat(10), "^".repeat(20))
        );
    }

    #[test]
    fn column_counts_characters_not_bytes() {
        // 非ASCII識別子が字句として通るため、列はバイト数ではなく文字数で数える
        let source = "let 変数 = @;\n";
        let at = source.find('@').unwrap();

        // `@` は10文字目だが、全角2文字を含むためバイト位置は13
        assert_eq!(at, 13, "byte offset differs from character column");
        assert_rendered_projection(source, Span::new(at, at + 1), 1, 10, "let 変数 = @;", 9, 1);
    }

    #[test]
    fn lf_delimits_source_lines_without_entering_the_projection() {
        let source = "zero\nab@\nnext";
        let at = source.find('@').unwrap();

        assert_rendered_projection(source, Span::new(at, at + 1), 2, 3, "ab@", 2, 1);
    }

    #[test]
    fn crlf_delimits_source_lines_without_entering_the_projection() {
        let source = "zero\r\nab@\r\nnext";
        let at = source.find('@').unwrap();

        assert_rendered_projection(source, Span::new(at, at + 1), 2, 3, "ab@", 2, 1);
    }

    #[test]
    fn empty_span_keeps_a_minimum_caret_width() {
        let source = "abc";

        assert_rendered_projection(source, Span::new(1, 1), 1, 2, "abc", 1, 1);
    }

    #[test]
    fn source_outside_span_is_clipped_without_panicking() {
        let source = "abc";

        assert_rendered_projection(source, Span::new(99, 100), 1, 4, "abc", 3, 1);
    }

    #[test]
    fn source_line_projection_escapes_controls_before_span() {
        let source = "\0\u{7f}\u{85}@";
        let at = source.find('@').unwrap();

        assert_rendered_projection(
            source,
            Span::new(at, at + 1),
            1,
            4,
            r"\u{0}\u{7f}\u{85}@",
            17,
            1,
        );
    }

    #[test]
    fn source_line_projection_escapes_controls_inside_span() {
        let source = "x\0\u{7f}\u{85}y";
        let start = "x".len();
        let end = source.find('y').unwrap();

        assert_rendered_projection(
            source,
            Span::new(start, end),
            1,
            2,
            r"x\u{0}\u{7f}\u{85}y",
            1,
            17,
        );
    }

    #[test]
    fn source_line_projection_escapes_controls_after_span() {
        let source = "@\0\u{7f}\u{85}";

        assert_rendered_projection(source, Span::new(0, 1), 1, 1, r"@\u{0}\u{7f}\u{85}", 0, 1);
    }

    #[test]
    fn source_line_projection_treats_content_cr_as_source() {
        let source = "ab\r@cd\n";
        let at = source.find('@').unwrap();

        assert_rendered_projection(source, Span::new(at, at + 1), 1, 4, r"ab\r@cd", 4, 1);
    }

    #[test]
    fn source_line_projection_preserves_eof_adjacent_cr() {
        let source = "ab@\r";
        let at = source.find('@').unwrap();

        assert_rendered_projection(source, Span::new(at, at + 1), 1, 3, r"ab@\r", 2, 1);
    }

    #[test]
    fn gutter_widens_for_multi_digit_line_numbers() {
        let source = format!("{}let x = @;\n", "\n".repeat(9));
        let at = source.find('@').unwrap();
        let d = Diagnostic::new("unknown character `@`", Span::new(at, at + 1));

        let rendered = render(&d, &source, "a.cyt");
        let lines: Vec<&str> = rendered.lines().collect();

        assert_eq!(lines[1], "  --> a.cyt:10:9");
        assert_eq!(lines[2], "   |");
        assert_eq!(lines[3], "10 | let x = @;");
        assert_eq!(lines[4], "   |         ^");
    }

    #[test]
    fn resolves_span_at_end_of_input() {
        let source = "fn main() {";
        let eof = source.len();
        let d = Diagnostic::new("unexpected end of input", Span::new(eof, eof));

        let rendered = render(&d, source, "a.cyt");

        assert!(rendered.contains("--> a.cyt:1:12"), "got:\n{}", rendered);
        // 空範囲でもキャレットを1つ出す
        assert_eq!(rendered.lines().last().unwrap(), "  |            ^");
    }
}
