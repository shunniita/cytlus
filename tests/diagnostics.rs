//! 診断の内容・位置・件数・並び順を検証します。
//!
//! snapshot テストは正常入力に対する生成Cの不変性しか見ないため、
//! 誤った入力を成功扱いしないことはここで担保します。

use cytlus::diagnostic::{Diagnostic, render};
use cytlus::{CompileInput, compile};

fn diagnostics_of(source: &str) -> Vec<Diagnostic> {
    compile(CompileInput {
        source_name: "test.cyt",
        source,
    })
    .expect_err("expected the source to fail compilation")
    .diagnostics
}

fn line_of(source: &str, d: &Diagnostic) -> usize {
    source[..d.span.start].matches('\n').count() + 1
}

#[test]
fn unknown_character_is_reported_and_blocks_code_generation() {
    // 修正前は診断ゼロ・終了コード0で `i32 x = 5; 5; 3;` を出力していた
    let source = "fn main() -> i32 {\n    let x = 5 @ 3;\n    return x;\n}\n";
    let diagnostics = diagnostics_of(source);

    assert_eq!(diagnostics.len(), 1, "got {:?}", diagnostics);
    assert!(diagnostics[0].message.contains("unknown character `@`"));
    assert_eq!(line_of(source, &diagnostics[0]), 2);
}

#[test]
fn every_unknown_character_is_reported() {
    let source = "fn main() -> i32 {\n    let x = @;\n    let y = $;\n    return 0;\n}\n";
    let diagnostics = diagnostics_of(source);

    assert_eq!(diagnostics.len(), 2, "got {:?}", diagnostics);
    assert!(diagnostics[0].message.contains('@'));
    assert!(diagnostics[1].message.contains('$'));
}

#[test]
fn integer_literal_out_of_range_is_reported_and_never_substituted() {
    // 修正前は unwrap_or(0) により `i32 big = 0;` になっていた
    let source = "fn main() -> i32 {\n    let big = 99999999999999999999;\n    return big;\n}\n";
    let diagnostics = diagnostics_of(source);

    assert_eq!(diagnostics.len(), 1, "got {:?}", diagnostics);
    assert!(
        diagnostics[0].message.contains("out of range"),
        "unexpected message: {}",
        diagnostics[0].message
    );
}

#[test]
fn unterminated_block_comment_is_reported() {
    // 修正前は以降のファイル全体を飲み込み、return を持たない
    // `i32 main(void) { }` を終了コード0で出力していた
    let source = "fn main() -> i32 {\n    /* never closed\n    return 1;\n}\n";
    let diagnostics = diagnostics_of(source);

    assert!(
        diagnostics
            .iter()
            .any(|d| d.message.contains("unterminated block comment")),
        "got {:?}",
        diagnostics
    );
}

#[test]
fn a_single_syntax_error_produces_a_single_diagnostic() {
    // 同期処理が無いとトップレベルまで巻き戻り20行超のカスケードになる
    let source = "fn main() -> i32 {\n    let = 5;\n    return 0;\n}\n";
    let diagnostics = diagnostics_of(source);

    assert_eq!(diagnostics.len(), 1, "got {:?}", diagnostics);
    assert_eq!(line_of(source, &diagnostics[0]), 2);
}

#[test]
fn invalid_declaration_names_are_reported_once() {
    for (source, expected, offending) in [
        (
            "struct 1 { x: i32 }",
            "expected a struct name, found `1`",
            "1",
        ),
        ("fn 1() {}", "expected a function name, found `1`", "1"),
        (
            "struct { x: i32 }",
            "expected a struct name, found `{`",
            "{",
        ),
        ("fn () {}", "expected a function name, found `(`", "("),
        ("struct", "expected a struct name, found end of input", ""),
        ("fn", "expected a function name, found end of input", ""),
        ("struct @ { x: i32 }", "unknown character `@`", "@"),
        ("fn @() {}", "unknown character `@`", "@"),
    ] {
        let diagnostics = diagnostics_of(source);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        assert_eq!(diagnostics[0].message, expected, "{source}");
        let start = if offending.is_empty() {
            source.len()
        } else {
            source.find(offending).unwrap()
        };
        assert_eq!(
            diagnostics[0].span,
            cytlus::diagnostic::Span::new(start, start + offending.len()),
            "{source}"
        );
    }
}

#[test]
fn function_named_struct_is_reported_once() {
    assert_keyword_name_recovery("fn", "struct", "() {}", "a function name");
}

#[test]
fn function_named_extern_is_reported_once() {
    assert_keyword_name_recovery("fn", "extern", "() {}", "a function name");
}

#[test]
fn function_named_fn_is_reported_once() {
    assert_keyword_name_recovery("fn", "fn", "() {}", "a function name");
}

#[test]
fn struct_named_fn_is_reported_once() {
    assert_keyword_name_recovery("struct", "fn", " {}", "a struct name");
}

#[test]
fn struct_named_struct_is_reported_once() {
    assert_keyword_name_recovery("struct", "struct", " {}", "a struct name");
}

#[test]
fn function_named_import_is_reported_once() {
    assert_keyword_name_recovery("fn", "import", "() {}", "a function name");
}

fn assert_keyword_name_recovery(declaration: &str, keyword: &str, suffix: &str, expected: &str) {
    let source = format!("{declaration} {keyword}{suffix}\nfn later() {{}}\n");
    let mut parser = cytlus::parser::Parser::new(cytlus::lexer::Lexer::new(source.clone()));
    let program = parser.parse_program();
    let start = declaration.len() + 1;
    assert_eq!(
        parser.diagnostics,
        vec![Diagnostic::new(
            format!("expected {expected}, found `{keyword}`"),
            cytlus::diagnostic::Span::new(start, start + keyword.len()),
        )],
        "{source}"
    );
    let names: Vec<_> = program
        .functions
        .iter()
        .map(|function| function.name.value.as_str())
        .collect();
    assert_eq!(names, ["later"], "{source}");
    assert_eq!(diagnostics_of(&source), parser.diagnostics, "{source}");
}

// Requirement 3.1–3.4: prefix消費後でも名前keywordを再解析せず、後続宣言を残す。
#[test]
fn prefixed_keyword_names_are_reported_once_and_preserve_public_declarations() {
    for (prefix, suffix, expected) in [
        ("pub fn", "() {}", "a function name"),
        ("#[export] fn", "() {}", "a function name"),
        ("#[export] pub fn", "() {}", "a function name"),
        ("pub struct", " { x: i32 }", "a struct name"),
        ("#[repr(C)] struct", " { x: i32 }", "a struct name"),
        ("#[repr(C)] pub struct", " { x: i32 }", "a struct name"),
        ("extern \"C\" fn", "();", "a function name"),
    ] {
        for keyword in ["fn", "struct", "extern", "import"] {
            for following in [
                "pub fn later() {}",
                "pub struct Later { x: i32 }",
                "#[export] pub fn later() {}",
                "#[repr(C)] pub struct Later { x: i32 }",
            ] {
                let source = format!("{prefix} {keyword}{suffix}\n{following}\n");
                let mut parser =
                    cytlus::parser::Parser::new(cytlus::lexer::Lexer::new(source.clone()));
                let program = parser.parse_program();
                let start = prefix.len() + 1;
                assert_eq!(
                    parser.diagnostics,
                    vec![Diagnostic::new(
                        format!("expected {expected}, found `{keyword}`"),
                        cytlus::diagnostic::Span::new(start, start + keyword.len()),
                    )],
                    "{source}"
                );
                if following.contains("fn later") {
                    assert_eq!(program.functions.len(), 1, "{source}");
                    let function = &program.functions[0];
                    assert_eq!(function.name.value, "later", "{source}");
                    assert!(function.public.is_some(), "{source}");
                    assert_eq!(
                        function.export.is_some(),
                        following.starts_with('#'),
                        "{source}"
                    );
                } else {
                    assert_eq!(program.structs.len(), 1, "{source}");
                    let definition = &program.structs[0];
                    assert_eq!(definition.name.value, "Later", "{source}");
                    assert!(definition.public.is_some(), "{source}");
                    assert_eq!(
                        definition.repr_c.is_some(),
                        following.starts_with('#'),
                        "{source}"
                    );
                }
                assert_eq!(diagnostics_of(&source), parser.diagnostics, "{source}");
            }
        }
    }
}

#[test]
fn prefixed_keyword_recovery_reports_later_independent_errors() {
    for prefix in [
        "pub fn",
        "#[export] fn",
        "#[export] pub fn",
        "extern \"C\" fn",
    ] {
        let suffix = if prefix.starts_with("extern") {
            "();"
        } else {
            "() {}"
        };
        let source =
            format!("{prefix} fn{suffix}\npub fn broken() {{ let = 3; }}\npub fn later() {{}}\n");
        let mut parser = cytlus::parser::Parser::new(cytlus::lexer::Lexer::new(source.clone()));
        let program = parser.parse_program();
        assert_eq!(
            parser.diagnostics.len(),
            2,
            "{source}: {:?}",
            parser.diagnostics
        );
        assert_eq!(
            parser.diagnostics[0].span.start,
            prefix.len() + 1,
            "{source}"
        );
        assert_eq!(
            parser.diagnostics[1].span.start,
            source.find("= 3").unwrap(),
            "{source}"
        );
        assert_eq!(program.functions.len(), 1, "{source}");
        assert_eq!(program.functions[0].name.value, "later", "{source}");
        assert!(program.functions[0].public.is_some(), "{source}");
    }
}

#[test]
fn prefixed_keyword_recovery_preserves_keyword_chains_and_independent_declarations() {
    for prefix in [
        "pub fn",
        "#[export] fn",
        "#[repr(C)] struct",
        "extern \"C\" fn",
    ] {
        for following in [
            "fn later() {}",
            "struct Later { x: i32 }",
            "extern \"C\" fn later();",
        ] {
            let source = format!("{prefix} fn {following}\n");
            let mut parser = cytlus::parser::Parser::new(cytlus::lexer::Lexer::new(source.clone()));
            let program = parser.parse_program();
            assert_eq!(
                parser.diagnostics.len(),
                2,
                "{source}: {:?}",
                parser.diagnostics
            );
            assert_eq!(
                parser.diagnostics[0].span.start,
                prefix.len() + 1,
                "{source}"
            );
            assert_eq!(
                parser.diagnostics[1].span.start,
                prefix.len() + 4,
                "{source}"
            );
            let names: Vec<_> = program
                .functions
                .iter()
                .map(|f| f.name.value.as_str())
                .chain(program.structs.iter().map(|s| s.name.value.as_str()))
                .chain(
                    program
                        .extern_functions
                        .iter()
                        .map(|f| f.name.value.as_str()),
                )
                .collect();
            assert_eq!(names.len(), 1, "{source}");
            assert!(names[0] == "later" || names[0] == "Later", "{source}");
        }
    }
}

#[test]
fn declaration_recovery_preserves_public_items_without_reparsing_stray_pub() {
    for broken in [
        "fn fn() {}",
        "struct struct { x: i32 }",
        "pub fn fn() {}",
        "extern \"C\" fn fn();",
    ] {
        for stray in ["", "pub;", "pub", "pub pub;", "pub()"] {
            for following in ["pub fn later() {}", "pub struct Later { x: i32 }"] {
                let source = format!("{broken}\n{stray}\n{following}\n");
                let mut parser =
                    cytlus::parser::Parser::new(cytlus::lexer::Lexer::new(source.clone()));
                let program = parser.parse_program();
                assert_eq!(
                    parser.diagnostics.len(),
                    1,
                    "{source}: {:?}",
                    parser.diagnostics
                );
                assert_eq!(
                    program.functions.len() + program.structs.len(),
                    1,
                    "{source}"
                );
                assert!(
                    program.functions.iter().all(|f| f.public.is_some()),
                    "{source}"
                );
                assert!(
                    program.structs.iter().all(|s| s.public.is_some()),
                    "{source}"
                );
            }
        }
    }
}

#[test]
fn invalid_declaration_name_recovery_reports_later_independent_errors() {
    let source = "struct 1 { x: i32 }\nfn 2() {}\nfn later() { let = 3; }\n";
    let diagnostics = diagnostics_of(source);

    assert_eq!(diagnostics.len(), 3, "{diagnostics:?}");
    for (diagnostic, offending) in diagnostics.iter().zip(["1 {", "2()", "= 3"]) {
        let start = source.find(offending).unwrap();
        assert_eq!(
            diagnostic.span,
            cytlus::diagnostic::Span::new(start, start + 1)
        );
    }
}

#[test]
fn invalid_declaration_name_recovery_keeps_lexical_errors_in_skipped_tokens() {
    let source = "struct 1 { x: @ }\nfn ok() {}\n";
    let diagnostics = diagnostics_of(source);

    assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    assert_eq!(diagnostics[0].message, "expected a struct name, found `1`");
    assert_eq!(diagnostics[1].message, "unknown character `@`");
    assert_eq!(diagnostics[1].span.start, source.find('@').unwrap());
}

#[test]
fn each_broken_declaration_is_reported_once() {
    let source = "fn a() -> i32 {\n    let = 1;\n}\n\nfn b() -> i32 {\n    let = 2;\n}\n";
    let diagnostics = diagnostics_of(source);

    assert_eq!(diagnostics.len(), 2, "got {:?}", diagnostics);
    assert_eq!(line_of(source, &diagnostics[0]), 2);
    assert_eq!(line_of(source, &diagnostics[1]), 6);
}

#[test]
fn diagnostics_are_ordered_by_source_position() {
    // 構文エラーが先、字句エラーが後に現れる入力。
    // パーサは1トークン先読みするため、記録順は出現順にならない
    let source = "fn a() -> i32 {\n    let = 1;\n}\n\nfn b() -> i32 {\n    return @;\n}\n";
    let diagnostics = diagnostics_of(source);

    assert!(diagnostics.len() >= 2, "got {:?}", diagnostics);
    let starts: Vec<usize> = diagnostics.iter().map(|d| d.span.start).collect();
    let mut sorted = starts.clone();
    sorted.sort_unstable();
    assert_eq!(starts, sorted, "diagnostics are not in source order");
}

#[test]
fn a_broken_declaration_does_not_stop_later_declarations() {
    let source = "fn broken( {\n}\n\nfn ok() -> i32 {\n    return 7;\n}\n";
    let diagnostics = diagnostics_of(source);

    // 壊れた宣言の診断は出るが、後続宣言の解析まで巻き込んで
    // 二次エラーを量産しないこと
    assert!(
        diagnostics.len() <= 2,
        "unexpected cascade: {:?}",
        diagnostics
    );
}

#[test]
fn unclosed_block_is_reported_and_does_not_synthesize_a_closing_brace() {
    // adversarial-review-2026-08-13.md Critical 1:
    // 修正前は診断0件・終了コード0で、閉じ `}` を補った不正なCコードを出力していた
    let source = "fn main() -> i32 { return 1;\n";
    let diagnostics = diagnostics_of(source);

    let brace_pos = source.find('{').unwrap();
    assert!(
        diagnostics
            .iter()
            .any(|d| d.span.start == brace_pos || d.span.start == source.len()),
        "expected the unclosed-block diagnostic to be anchored at `{{` or end of input, got {:?}",
        diagnostics
    );
}

#[test]
fn non_finite_float_literal_is_reported() {
    // adversarial-review-2026-08-13.md Critical 2:
    // 修正前は診断0件・終了コード0で `return inf;` を出力し、生成CはgccでUnable
    // to compile (`'inf' undeclared`) となっていた
    let source = "fn main() -> f64 { return 1e309; }\n";
    let diagnostics = diagnostics_of(source);

    let lit_pos = source.find("1e309").unwrap();
    assert_eq!(diagnostics.len(), 1, "got {:?}", diagnostics);
    assert_eq!(
        diagnostics[0].span,
        cytlus::diagnostic::Span::new(lit_pos, lit_pos + "1e309".len())
    );
    assert!(
        diagnostics[0].message.contains("out of range"),
        "unexpected message: {}",
        diagnostics[0].message
    );
}

#[test]
fn embedded_nul_byte_is_reported_and_scanning_continues_past_it() {
    // adversarial-review-2026-08-13.md Critical 3:
    // 修正前は実入力のU+0000をLexer内部のEOF番兵と誤認し、以降を無言で捨てて
    // 先頭宣言 (`a`) だけを終了コード0で出力していた
    let source = "fn a() -> i32 { return 1; }\0fn b() -> i32 { return 2; }\n";
    let diagnostics = diagnostics_of(source);

    let nul_pos = source.find('\0').unwrap();
    assert!(
        diagnostics.iter().any(|d| d.span.start == nul_pos),
        "expected a diagnostic anchored at the embedded NUL, got {:?}",
        diagnostics
    );
}

#[test]
fn synchronization_preserves_the_next_declarations_own_error() {
    // adversarial-review-2026-08-13.md Important 1:
    // 修正前は同期処理が同期点の `fn` を無条件に1トークン読み飛ばすため、
    // 後続の `later` 宣言が一切解析されず、その内部の独立した誤り (`let = 2;`) が
    // 報告されないまま診断1件で終わっていた
    let source = "fn broken() -> i32 { return 1;\nfn later() -> i32 {\n    let = 2;\n}\n";
    let diagnostics = diagnostics_of(source);

    let later_start = source.find("fn later").unwrap();
    assert_eq!(
        diagnostics.len(),
        2,
        "expected one diagnostic for the unclosed `broken` block and one for \
         `later`'s own error, got {:?}",
        diagnostics
    );
    assert!(
        diagnostics.iter().any(|d| d.span.start < later_start),
        "expected a diagnostic for the unclosed `broken` block, got {:?}",
        diagnostics
    );
    assert!(
        diagnostics.iter().any(|d| d.span.start >= later_start),
        "expected `later`'s own error to be reported, not swallowed by \
         synchronization skipping over it, got {:?}",
        diagnostics
    );
}

#[test]
fn adjacent_expression_without_semicolon_is_reported() {
    // adversarial-review-2026-08-13.md Important 2:
    // 修正前は診断0件で、文終端契約が無いため `return 1 2;` を
    // `return 1; 1; 2;` という別の意味のCコードへ無言で再解釈していた
    let source = "fn main() -> i32 { return 1 2; }\n";
    let diagnostics = diagnostics_of(source);

    let adjacency_pos = source.find("1 2").unwrap();
    assert!(
        diagnostics.iter().any(|d| d.span.start >= adjacency_pos),
        "expected a diagnostic anchored at or after the adjacent expression, got {:?}",
        diagnostics
    );
}

#[test]
fn invalid_radix_digits_are_reported_as_one_full_span_malformed_literal() {
    // adversarial-review-2026-08-13.md Important 3:
    // 修正前は基数ごとの有効桁だけを読み、`0b102` を `0b10` と `2` の
    // 別々のトークンへ分割し、診断0件で別の値を持つCコードを生成していた
    for literal in ["0b102", "0o758", "0xFG"] {
        let source = format!("fn main() -> i32 {{ let x = {literal}; return x; }}\n");
        let diagnostics = diagnostics_of(&source);
        let lit_pos = source.find(literal).unwrap();

        assert_eq!(diagnostics.len(), 1, "{literal}: got {:?}", diagnostics);
        assert_eq!(
            diagnostics[0].span,
            cytlus::diagnostic::Span::new(lit_pos, lit_pos + literal.len()),
            "{literal}"
        );
        assert!(
            diagnostics[0].message.contains("malformed numeric literal"),
            "{literal}: unexpected message: {}",
            diagnostics[0].message
        );
    }
}

#[test]
fn non_identifier_in_parameter_name_position_is_reported() {
    // adversarial-review-2026-08-13.md Important 4:
    // 修正前は関数パラメータ名の位置でトークン種を検査せず、数値リテラルを
    // そのまま識別子として受理し、C識別子位置に数値を置いた不正なCコードを生成していた
    let source = "fn f(1: i32) -> i32 { return 1; }\n";
    let diagnostics = diagnostics_of(source);

    let param_pos = source.find("(1:").unwrap() + 1;
    assert!(
        diagnostics.iter().any(|d| d.span.start == param_pos),
        "expected the diagnostic to be anchored at the non-identifier parameter, got {:?}",
        diagnostics
    );
}

#[test]
fn radix_prefixes_without_digits_are_reported_as_one_full_span_literal() {
    // design.md の Revalidation Trigger「数値字句規則の変更」が挙げる代表回帰の一つ。
    // `0x` は基数接頭辞のみで桁を持たない不正な数値リテラル
    for literal in ["0b", "0o", "0x"] {
        let source = format!("fn main() -> i32 {{ let x = {literal}; return x; }}\n");
        let diagnostics = diagnostics_of(&source);
        let lit_pos = source.find(literal).unwrap();

        assert_eq!(diagnostics.len(), 1, "{literal}: got {:?}", diagnostics);
        assert_eq!(
            diagnostics[0].span,
            cytlus::diagnostic::Span::new(lit_pos, lit_pos + literal.len()),
            "{literal}"
        );
        assert!(
            diagnostics[0].message.contains("malformed numeric literal"),
            "{literal}: unexpected message: {}",
            diagnostics[0].message
        );
    }
}

#[test]
fn above_u64_max_is_one_full_span_diagnostic_and_suppresses_codegen() {
    let literal = "18446744073709551616";
    let source =
        format!("fn wide() -> u64 {{ let too_wide: u64 = {literal}; return too_wide; }}\n");
    // `diagnostics_of` requires `compile` to return `Err`, so this also proves that no C output
    // is returned for the out-of-range literal.
    let diagnostics = diagnostics_of(&source);
    let lit_pos = source.find(literal).unwrap();

    assert_eq!(diagnostics.len(), 1, "got {:?}", diagnostics);
    assert_eq!(
        diagnostics[0].span,
        cytlus::diagnostic::Span::new(lit_pos, lit_pos + literal.len())
    );
    assert!(
        diagnostics[0].message.contains("out of range"),
        "unexpected message: {}",
        diagnostics[0].message
    );
}

fn assert_one_full_span_out_of_range(source: &str, literal: &str, context: &str) {
    // `diagnostics_of` が `compile` の Err を要求するため、診断時にC生成結果を
    // 返さないcompile gateも同時に観測する。
    let diagnostics = diagnostics_of(source);
    let lit_pos = source
        .find(literal)
        .unwrap_or_else(|| panic!("{context}: literal not found in fixture"));

    assert_eq!(diagnostics.len(), 1, "{context}: got {:?}", diagnostics);
    assert_eq!(
        diagnostics[0].span,
        cytlus::diagnostic::Span::new(lit_pos, lit_pos + literal.len()),
        "{context}"
    );
    assert!(
        diagnostics[0].message.contains("out of range"),
        "{context}: unexpected message: {}",
        diagnostics[0].message
    );
}

#[test]
fn a_wide_literal_is_rejected_where_the_context_cannot_hold_it() {
    let literal = "18446744073709551615";
    let cases = [
        (
            "unannotated initializer",
            format!("fn main() -> i32 {{ let value = {literal}; return 0; }}\n"),
            format!("`{literal}` does not fit in `i32` and needs a type annotation"),
        ),
        (
            "signed annotation",
            format!("fn wide() -> i64 {{ let value: i64 = {literal}; return value; }}\n"),
            format!("`{literal}` does not fit in `i64`"),
        ),
    ];

    for (context, source, expected) in &cases {
        let diagnostics = diagnostics_of(source);
        let at = source
            .find(literal)
            .unwrap_or_else(|| panic!("{context}: literal not found in fixture"));

        assert_eq!(diagnostics.len(), 1, "{context}: got {diagnostics:?}");
        assert_eq!(
            diagnostics[0].span,
            cytlus::diagnostic::Span::new(at, at + literal.len()),
            "{context}"
        );
        assert_eq!(&diagnostics[0].message, expected, "{context}");
    }
}

#[test]
fn a_wide_literal_is_accepted_wherever_the_context_asks_for_u64() {
    // 文脈が u64 を要求していれば、宣言の初期値に限らず通る。以前は「直接の u64 注釈付き
    // 初期値」という形だけが通っていたが、型検査は形ではなく期待型で判断する
    let literal = "18446744073709551615";
    let cases = [
        (
            "return expression",
            format!("#[export] fn wide() -> u64 {{ return {literal}; }}\n"),
        ),
        (
            "infix operand",
            format!(
                "#[export] fn wide() -> u64 {{ let value: u64 = {literal} + 0; return value; }}\n"
            ),
        ),
        (
            "call argument",
            format!(
                "fn identity(value: u64) -> u64 {{ return value; }} #[export] fn wide() -> u64 {{ return identity({literal}); }}\n"
            ),
        ),
        (
            "array element",
            format!(
                "#[export] fn wide() -> u64 {{ let values: [u64; 1] = [{literal}]; return values[0]; }}\n"
            ),
        ),
        (
            "struct field",
            format!(
                "struct Holder {{ value: u64 }} #[export] fn wide() -> u64 {{ let holder: Holder = Holder {{ value: {literal} }}; return holder.value; }}\n"
            ),
        ),
    ];

    for (context, source) in &cases {
        let c_code = compile(CompileInput {
            source_name: "test.cyt",
            source,
        })
        .unwrap_or_else(|failure| panic!("{context}: {:?}", failure.diagnostics));

        // 移植可能な符号なし64ビット定数として出る
        assert!(
            c_code.contains(&format!("UINT64_C({literal})")),
            "{context}: {c_code}"
        );
    }
}

#[test]
fn each_unsupported_wide_literal_is_reported_once_in_source_order() {
    let literal = "18446744073709551615";
    let source = format!(
        "fn wide() -> i64 {{\n    let first: i64 = {literal};\n    let second: i64 = {literal};\n    return first;\n}}\n"
    );
    let diagnostics = diagnostics_of(&source);
    let first_pos = source.find(literal).expect("first literal");
    let second_pos = source.rfind(literal).expect("second literal");

    assert_eq!(diagnostics.len(), 2, "got {:?}", diagnostics);
    assert_eq!(
        diagnostics[0].span,
        cytlus::diagnostic::Span::new(first_pos, first_pos + literal.len())
    );
    assert_eq!(
        diagnostics[1].span,
        cytlus::diagnostic::Span::new(second_pos, second_pos + literal.len())
    );
    assert_eq!(line_of(&source, &diagnostics[0]), 2);
    assert_eq!(line_of(&source, &diagnostics[1]), 3);
}

#[test]
fn u64_max_is_accepted_where_the_next_integer_is_rejected() {
    let accepted =
        "#[export] fn wide() -> u64 { let edge: u64 = 18446744073709551615; return edge; }\n";
    let rejected = "fn wide() -> u64 { let edge: u64 = 18446744073709551616; return edge; }\n";

    let c_code = compile(CompileInput {
        source_name: "test.cyt",
        source: accepted,
    })
    .expect("u64::MAX is inside the representable range");
    assert!(
        c_code.contains("UINT64_C(18446744073709551615)"),
        "{c_code}"
    );

    assert_one_full_span_out_of_range(rejected, "18446744073709551616", "u64::MAX + 1");
}

#[test]
fn array_size_above_i64_max_is_one_full_span_diagnostic_and_suppresses_codegen() {
    let literal = "9223372036854775808";
    let source = format!("fn main() -> i32 {{ let values: [i32; {literal}] = []; return 0; }}\n");

    assert_one_full_span_out_of_range(&source, literal, "array size");
}

#[test]
fn float_literal_with_dangling_exponent_marker_is_reported() {
    // design.md の Revalidation Trigger「数値字句規則の変更」が挙げる代表回帰の一つ。
    // `1.0e` は指数マーカーの後に桁を持たない不正な数値リテラル
    let source = "fn main() -> i32 { let f: f64 = 1.0e; return 0; }\n";
    let diagnostics = diagnostics_of(source);

    let lit_pos = source.find("1.0e").unwrap();
    assert!(
        diagnostics.iter().any(|d| d.span.start == lit_pos),
        "expected the malformed literal `1.0e` to be reported, got {:?}",
        diagnostics
    );
}

#[test]
fn no_progress_input_finishes_without_repeating_a_diagnostic_position() {
    // Requirement 3.4: 前進不能に陥っても解析は有限時間で完了し、同一位置に対する
    // 診断を繰り返さない。解析全体を即時中止はしない（3.2/3.3を優先するため、
    // requirements.md「前進不能時の方針」参照）。
    //
    // `fn` の直後が `fn` だと parse_function の expect_peek が1トークンも
    // 消費せずに失敗するため、強制前進が無いと同じ位置を再試行し続ける。
    let source = "fn fn fn fn ok() -> i32 { return 1; }\n";
    let diagnostics = diagnostics_of(source);

    // 同一位置の診断が重複していないこと
    let mut starts: Vec<usize> = diagnostics.iter().map(|d| d.span.start).collect();
    let before_dedup = starts.len();
    starts.sort_unstable();
    starts.dedup();
    assert_eq!(
        starts.len(),
        before_dedup,
        "diagnostics repeat a position: {:?}",
        diagnostics
    );

    // 誤った `fn` それぞれが報告されること（即時中止していれば1件に減る）
    assert_eq!(
        diagnostics.len(),
        3,
        "expected one diagnostic per stray `fn`, got {:?}",
        diagnostics
    );
}

#[test]
fn parsing_continues_past_a_no_progress_point() {
    // Requirement 3.2/3.3 を 3.4 より優先する方針の観測可能な帰結:
    // 前進不能地点の後ろにある独立した誤りも報告される。
    let source = "fn fn ok() -> i32 { return 1; }\n\nfn later() -> i32 {\n    let = 2;\n}\n";
    let diagnostics = diagnostics_of(source);

    let later_start = source.find("fn later").unwrap();
    assert!(
        diagnostics.iter().any(|d| d.span.start >= later_start),
        "expected the error inside `later` to be reported after the no-progress point, got {:?}",
        diagnostics
    );
}

#[test]
fn rendered_diagnostic_points_at_the_offending_source_line() {
    let source = "fn main() -> i32 {\n    let x = 5 @ 3;\n    return x;\n}\n";
    let diagnostics = diagnostics_of(source);

    let rendered = render(&diagnostics[0], source, "examples/hello.cyt");

    let expected = "\
error: unknown character `@`
 --> examples/hello.cyt:2:15
  |
2 |     let x = 5 @ 3;
  |               ^";
    assert_eq!(rendered, expected);
}

#[test]
fn numeric_and_semantic_diagnostics_are_both_reported_in_source_order() {
    // 片方の診断を理由にもう片方の検証を省略しない。両者は独立した誤りである。
    // 字句を通り、整数リテラル文脈検証だけが拒否する値を使う。u64::MAX 超は字句段階で
    // 弾かれ、構文診断として早期に返るため意味解析まで到達しない。
    let source = "fn main() -> i32 { let wide: i32 = 9223372036854775808; return absent; }\n";

    let diagnostics = diagnostics_of(source);

    assert_eq!(diagnostics.len(), 2, "got {:?}", diagnostics);
    let range_at = source.find("9223372036854775808").expect("literal");
    let absent_at = source.find("absent").expect("reference");
    assert_eq!(diagnostics[0].span.start, range_at);
    assert_eq!(diagnostics[1].span.start, absent_at);
}

#[test]
fn a_semantic_mistake_alone_blocks_code_generation() {
    let source = "fn main() -> i32 { return absent; }\n";

    let diagnostics = diagnostics_of(source);

    assert_eq!(diagnostics.len(), 1, "got {:?}", diagnostics);
    assert!(
        diagnostics[0].message.contains("absent"),
        "got {:?}",
        diagnostics
    );
}

#[test]
fn a_syntax_error_adds_no_semantic_diagnostics() {
    // 構文の誤りがある入力では意味解析を実行しない。名前解決の派生診断が積み重なるため。
    let source = "fn main() -> i32 {\n    let x = 5 @ 3;\n    return undefined_name;\n}\n";

    let diagnostics = diagnostics_of(source);

    assert_eq!(diagnostics.len(), 1, "got {:?}", diagnostics);
    assert!(diagnostics[0].message.contains("unknown character"));
}

// --- 意味解析由来の診断の表示契約とカスケード抑止 ---

#[test]
fn semantic_and_numeric_diagnostics_share_one_source_ordered_sequence() {
    // 片方のvalidatorの診断を理由に他方を省くと、この3件は同じ実行で揃わない。
    let source = concat!(
        "struct Holder { field: Missing }\n",
        "fn main() -> i32 {\n",
        "    let wide = 9223372036854775808;\n",
        "    return absent;\n",
        "}\n"
    );
    let diagnostics = diagnostics_of(source);

    assert_eq!(diagnostics.len(), 3, "got {:?}", diagnostics);
    assert_eq!(line_of(source, &diagnostics[0]), 1);
    assert_eq!(line_of(source, &diagnostics[1]), 3);
    assert_eq!(line_of(source, &diagnostics[2]), 4);
}

#[test]
fn an_unknown_field_and_a_missing_field_are_reported_independently() {
    // 一方を他方の原因とみなして片方だけ出すと、書き手は2回コンパイルすることになる。
    let source = concat!(
        "struct Point { x: i32, y: i32 }\n",
        "fn main() -> i32 {\n",
        "    let p: Point = Point { x: 1, z: 3 };\n",
        "    return 0;\n",
        "}\n"
    );
    let diagnostics = diagnostics_of(source);

    assert_eq!(diagnostics.len(), 2, "got {:?}", diagnostics);
    assert!(
        diagnostics[0].message.contains("missing field(s) `y`"),
        "got {:?}",
        diagnostics
    );
    assert!(
        diagnostics[1].message.contains("has no field `z`"),
        "got {:?}",
        diagnostics
    );
}

#[test]
fn an_unresolved_name_adds_no_diagnostic_where_it_is_later_used() {
    // `a` は宣言時に既に無効。参照のたびに報告すると、1つの誤りが行数だけ増える。
    let source = concat!(
        "fn main() -> i32 {\n",
        "    let a = absent;\n",
        "    return a + a;\n",
        "}\n"
    );
    let diagnostics = diagnostics_of(source);

    assert_eq!(diagnostics.len(), 1, "got {:?}", diagnostics);
    assert!(
        diagnostics[0]
            .message
            .contains("undefined variable `absent`")
    );
    assert_eq!(line_of(source, &diagnostics[0]), 2);
}

#[test]
fn each_occurrence_of_an_undefined_name_is_still_reported_once() {
    // 抑止するのは派生であって、書き手が実際に書いた誤りそのものではない。
    let source = "fn main() -> i32 { return absent + absent; }\n";
    let diagnostics = diagnostics_of(source);

    assert_eq!(diagnostics.len(), 2, "got {:?}", diagnostics);
}

#[test]
fn a_syntax_error_adds_no_semantic_diagnostic() {
    // 構文が壊れた入力から作ったASTは意味解析の前提を満たさない。
    let source = "fn broken( {\n}\nfn main() -> i32 { return absent; }\n";
    let diagnostics = diagnostics_of(source);

    assert_eq!(diagnostics.len(), 1, "got {:?}", diagnostics);
    assert!(
        diagnostics[0].message.contains("expected a parameter name"),
        "got {:?}",
        diagnostics
    );
}

#[test]
fn calling_a_name_whose_declaration_already_failed_adds_no_diagnostic() {
    // 宣言時に無効になった束縛と、型が決まらなかっただけの束縛は、呼び出し位置でだけ
    // 挙動が分かれる。無効な束縛を「変数であって関数ではない」と報告すると、
    // 1つの誤りに2件目が付く。
    let source = "fn main() -> i32 { let a = absent; return a(); }\n";
    let diagnostics = diagnostics_of(source);

    assert_eq!(diagnostics.len(), 1, "got {:?}", diagnostics);
    assert!(
        diagnostics[0]
            .message
            .contains("undefined variable `absent`")
    );
}

#[test]
fn a_stray_top_level_token_lists_attributes_among_the_expected_starts() {
    let diagnostics = diagnostics_of("let x = 1;");
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(
        diagnostics[0].message,
        "expected `fn`, `extern`, `struct` or an attribute at top level, found `let`"
    );
}
