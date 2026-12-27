use crate::diagnostic::Span;

/// 読み込んだ1ファイル。`base` はこのファイルの先頭を指す、SourceMap 全体での通しoffsetです。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    pub display_path: String,
    pub source: String,
    pub base: usize,
}

/// 読み込み順のファイル集合。`Span` をファイルと局所位置へ戻します。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SourceMap {
    files: Vec<SourceFile>,
    pub(crate) bundled_io_module: Option<crate::ast::ModuleId>,
    pub(crate) bundled_alloc_module: Option<crate::ast::ModuleId>,
    pub(crate) bundled_string_module: Option<crate::ast::ModuleId>,
    pub(crate) bundled_array_module: Option<crate::ast::ModuleId>,
}

impl SourceMap {
    pub fn new() -> Self {
        Self::default()
    }

    /// ファイルを末尾へ加え、割り当てた `base` を返します。
    ///
    /// 前のファイルの終端(EOF位置)の次を base にし、1バイトの空きを置きます。
    /// 空きがないと、前のファイルのEOF位置と次のファイルの先頭が同じoffsetになり、
    /// `locate` が区別できません。
    pub fn push(&mut self, display_path: impl Into<String>, source: impl Into<String>) -> usize {
        let source = source.into();
        let base = self.files.last().map_or(0, |f| f.base + f.source.len() + 1);
        self.files.push(SourceFile {
            display_path: display_path.into(),
            source,
            base,
        });
        base
    }

    pub fn files(&self) -> &[SourceFile] {
        &self.files
    }

    /// 通しoffsetの `span` が属するファイルと、そのファイル内の局所 `Span` を返します。
    ///
    /// ファイルの範囲は `base..=base+長さ` で、EOF tokenの位置を含みます。
    /// 最後のファイルのEOFより後の位置は、spanの計算の誤りを示します。
    ///
    /// # Panics
    ///
    /// ファイルが1つもない場合。
    pub fn locate(&self, span: Span) -> (&SourceFile, Span) {
        let file = self
            .files
            .iter()
            .rfind(|f| f.base <= span.start)
            .expect("SourceMap::locate requires at least one file");
        debug_assert!(
            span.start <= file.base + file.source.len(),
            "span {span:?} lies past the end of {}",
            file.display_path
        );
        let start = span.start.saturating_sub(file.base);
        let end = span.end.saturating_sub(file.base).max(start);
        (file, Span::new(start, end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostic::Diagnostic;
    use crate::lexer::Lexer;
    use crate::token::TokenType;

    const SOURCES: [&str; 3] = ["fn a() {}", "変数 = 1;", "x"];

    fn map() -> SourceMap {
        let mut map = SourceMap::new();
        for (i, s) in SOURCES.iter().enumerate() {
            map.push(format!("f{i}.cyt"), *s);
        }
        map
    }

    fn all_tokens(mut lexer: Lexer) -> Vec<(TokenType, String, Span)> {
        let mut out = Vec::new();
        loop {
            let t = lexer.next_token();
            let eof = t.token_type == TokenType::Eof;
            out.push((t.token_type, t.literal, t.span));
            if eof {
                return out;
            }
        }
    }

    #[test]
    fn base_is_previous_base_plus_len_plus_one() {
        let bases: Vec<usize> = map().files().iter().map(|f| f.base).collect();
        assert_eq!(bases, vec![0, 10, 10 + "変数 = 1;".len() + 1]);
    }

    #[test]
    fn lexer_with_base_zero_matches_new() {
        for s in SOURCES {
            assert_eq!(
                all_tokens(Lexer::with_base(s.to_string(), 0)),
                all_tokens(Lexer::new(s.to_string()))
            );
        }
    }

    #[test]
    fn lexer_with_base_shifts_every_span_including_eof() {
        for s in SOURCES {
            let plain = all_tokens(Lexer::new(s.to_string()));
            let shifted = all_tokens(Lexer::with_base(s.to_string(), 37));
            assert_eq!(plain.len(), shifted.len());
            for (p, q) in plain.iter().zip(&shifted) {
                assert_eq!((&p.0, &p.1), (&q.0, &q.1));
                assert_eq!(Span::new(p.2.start + 37, p.2.end + 37), q.2);
            }
        }
    }

    #[test]
    fn locate_returns_file_and_local_span_at_start_middle_and_eof() {
        let map = map();
        for (i, file) in map.files().iter().enumerate() {
            let len = file.source.len();
            for local in [Span::new(0, 0), Span::new(1, 2), Span::new(len, len)] {
                let global = Span::new(file.base + local.start, file.base + local.end);
                let (found, back) = map.locate(global);
                assert_eq!(found.display_path, format!("f{i}.cyt"));
                assert_eq!(back, local);
            }
        }
    }

    #[test]
    fn render_in_matches_render_on_the_second_file() {
        let map = map();
        let file = &map.files()[1];
        let at = file.source.find('=').unwrap();
        let local = Diagnostic::new("boom", Span::new(at, at + 1));
        let global = Diagnostic::new("boom", Span::new(file.base + at, file.base + at + 1));
        assert_eq!(
            crate::diagnostic::render_in(&map, &global),
            crate::diagnostic::render(&local, &file.source, &file.display_path)
        );
    }
}
