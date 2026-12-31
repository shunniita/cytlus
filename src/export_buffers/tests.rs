use crate::ast::{Expression, Program, Statement};
use crate::diagnostic::{Diagnostic, Span};
use crate::lexer::Lexer;
use crate::modules::InMemoryModuleSource;
use crate::parser::Parser;
use crate::{CompileInput, TargetProfile, compile, compile_program};
use std::collections::HashSet;

/// 型引数付きの型を含むプログラムは、別の経路で署名を検査する。
const GENERIC: &str = "struct Box<T> { v: T } fn boxed() { let b = Box::<i32> { v: 1 }; } ";

const SLICE: &str = "slice parameters cannot be used at the external C boundary";
const LENGTH_TYPE: &str = "a length parameter must have a fixed-width integer or C integer type";

fn needs_length(name: &str) -> String {
    format!(
        "slice parameter `{name}` of an exported function needs a length parameter marked `#[length_of({name})]`"
    )
}

fn not_a_slice(name: &str) -> String {
    format!("`#[length_of({name})]` must name a slice parameter of the same declaration")
}

/// 単一ファイルの入口と、モジュールを読み込む入口は、別々に前処理を呼ぶ。
fn diagnostics(source: &str) -> Vec<Diagnostic> {
    let input = CompileInput {
        source_name: "main.cyt",
        source,
    };
    let single = compile(input).err().map(|failure| failure.diagnostics);
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    let loaded = compile_program("main.cyt", &sources, TargetProfile::Hosted)
        .err()
        .map(|failure| failure.diagnostics);
    assert_eq!(single, loaded, "{source}");
    single.unwrap_or_default()
}

fn expect(source: &str, expected: &[(&str, &str)]) {
    expect_after(&["", GENERIC], source, expected);
}

/// 診断の文言と、その位置に書かれたソースを、順序によらず比べます。
fn expect_after(prefixes: &[&str], source: &str, expected: &[(&str, &str)]) {
    for prefix in prefixes {
        let source = format!("{prefix}{source}");
        let found = diagnostics(&source);
        let mut found: Vec<_> = found
            .iter()
            .map(|d| (d.message.as_str(), &source[d.span.start..d.span.end]))
            .collect();
        let mut expected = expected.to_vec();
        found.sort_unstable();
        expected.sort_unstable();
        assert_eq!(found, expected, "{source}");
    }
}

fn rewritten(source: &str) -> Program {
    let mut program = Parser::new(Lexer::new(source.to_owned())).parse_program();
    super::bind_lengths(&mut program);
    program
}

#[test]
fn a_wrong_correspondence_is_rejected_once() {
    let slice = (SLICE, "&");
    for (parameters, expected) in [
        (
            "xs: &[i32]",
            vec![(needs_length("xs"), "&[i32]"), (SLICE.into(), "&")],
        ),
        (
            "xs: &mut [u8]",
            vec![(needs_length("xs"), "&mut [u8]"), (SLICE.into(), "&")],
        ),
        (
            "#[length_of(x)] n: i32, x: i32",
            vec![(not_a_slice("x"), "#[length_of(x)]")],
        ),
        (
            "#[length_of(n)] n: size_t",
            vec![(not_a_slice("n"), "#[length_of(n)]")],
        ),
        (
            "#[length_of(zs)] n: size_t, xs: &[i32], y: bool",
            vec![
                (not_a_slice("zs"), "#[length_of(zs)]"),
                (needs_length("xs"), "&[i32]"),
                (SLICE.into(), "&"),
            ],
        ),
        (
            "xs: &[i32], #[length_of(xs)] n: size_t, #[length_of(xs)] m: size_t",
            vec![
                (
                    "slice parameter `xs` already has a length parameter".into(),
                    "#[length_of(xs)]",
                ),
                (SLICE.into(), "&"),
            ],
        ),
        (
            "xs: &[i32], #[length_of(xs)] n: bool",
            vec![(LENGTH_TYPE.into(), "bool"), (SLICE.into(), "&")],
        ),
        (
            "xs: &[i32], #[length_of(xs)] n: Missing",
            vec![(LENGTH_TYPE.into(), "Missing"), (SLICE.into(), "&")],
        ),
        (
            "xs: &[i32], #[length_of(xs)] n: Plain",
            vec![(LENGTH_TYPE.into(), "Plain"), (SLICE.into(), "&")],
        ),
    ] {
        let expected: Vec<_> = expected.iter().map(|(m, at)| (m.as_str(), *at)).collect();
        // 長さの型の誤りから、本体での使用の診断が派生しないことも確かめる。
        let source = format!("struct Plain {{ x: i32 }} #[export] fn f({parameters}) {{ }}");
        expect(&source, &expected);
        if parameters.contains(" n: ") {
            expect(
                &source.replace("{ }", "{ let copy = n; let sum = copy + 1; }"),
                &expected,
            );
        }
    }
    let mutable = ("mutable parameter is unsupported", "mut");
    expect(
        "#[export] fn f(xs: &[i32], #[length_of(xs)] mut n: size_t) { n = 2; }",
        &[slice, mutable],
    );
}

#[test]
fn the_length_keeps_the_rules_of_parameter_names() {
    let slice = (SLICE, "&");
    for (source, expected) in [
        (
            "#[export] fn f(n: i32, xs: &[i32], #[length_of(xs)] n: size_t) {}",
            ("duplicate parameter declaration `n`", "n"),
        ),
        (
            "struct T { x: i32 } #[export] fn f(xs: &[i32], #[length_of(xs)] T: size_t) { let k = T; }",
            ("parameter name `T` conflicts with struct name `T`", "T"),
        ),
        (
            "#[export] fn f(xs: &[i32], #[length_of(xs)] restrict: size_t) {}",
            (
                "`restrict` is a C keyword and cannot be used as a parameter name",
                "restrict",
            ),
        ),
        (
            "#[export] fn f(xs: &[i32], #[length_of(xs)] std: size_t) {}",
            (
                "parameter name `std` conflicts with imported module `std`",
                "std",
            ),
        ),
        (
            "#[export] fn f(n: size_t) { let n = 1; }",
            ("duplicate variable declaration `n`", "n"),
        ),
    ] {
        let refused = source.contains('&').then_some(slice);
        expect(
            source,
            &refused.into_iter().chain([expected]).collect::<Vec<_>>(),
        );
    }
}

#[test]
fn the_length_cannot_be_declared_again() {
    // 署名に誤りがあると、型引数付きの型を含むプログラムの本体は検査されない。
    expect_after(
        &[""],
        "#[export] fn f(#[length_of(xs)] n: size_t, xs: &[i32]) { let n = 1; }",
        &[(SLICE, "&"), ("duplicate variable declaration `n`", "n")],
    );
}

#[test]
fn a_generic_export_only_reports_that_it_cannot_be_exported() {
    for parameters in [
        "xs: &[T]",
        "xs: &[T], #[length_of(xs)] n: size_t",
        "#[length_of(x)] n: Missing, x: T",
    ] {
        let source = format!("#[export] fn generic<T>({parameters}) {{}}");
        expect(
            &source,
            &[("generic functions cannot be exported", "generic")],
        );
    }
}

#[test]
fn lengths_become_leading_variables_with_distinct_positions() {
    let source = "#[export] fn f(#[length_of(b)] m: u8, a: &[i32], x: i32, b: &mut [u8], #[length_of(a)] n: size_t) { x; }";
    let function = &rewritten(source).functions[0];
    let names = |parameters: &[crate::ast::Parameter]| {
        let names = parameters
            .iter()
            .map(|p| p.binding_name().unwrap().value.clone());
        names.collect::<Vec<_>>()
    };
    assert_eq!(names(&function.params), ["a", "x", "b"]);
    assert_eq!(
        names(function.declared_parameters()),
        ["m", "a", "x", "b", "n"]
    );
    assert_eq!(function.length_bindings(), 2);
    assert_eq!(function.body.statements.len(), 3);

    let mut spans = HashSet::new();
    let mut bound = Vec::new();
    for statement in &function.body.statements[..2] {
        let Statement::Let {
            name,
            value,
            value_type: None,
            ..
        } = statement
        else {
            panic!("{statement:?}");
        };
        let Expression::Cast {
            operand, target, ..
        } = value
        else {
            panic!("{value:?}");
        };
        let Expression::MemberAccess { object, member, .. } = operand.as_ref() else {
            panic!("{operand:?}");
        };
        let at = |Span { start, end }| source[start..end].to_owned();
        bound.push(
            [
                &name.value,
                &at(object.span()),
                &member.value,
                &at(target.span()),
            ]
            .map(String::clone),
        );
        spans.extend([
            object.span(),
            operand.span(),
            value.span(),
            target.span(),
            name.token.span,
        ]);
    }
    assert_eq!(
        bound,
        [["m", "b", "len", "u8"], ["n", "a", "len", "size_t"]]
    );
    assert_eq!(spans.len(), 10);
}

#[test]
fn only_valid_exports_are_rewritten() {
    for source in [
        "extern \"C\" fn f(xs: &[i32], #[length_of(xs)] n: size_t);",
        "#[export] fn f(xs: &[i32]) {}",
        "#[export] fn f(xs: &[i32], #[length_of(xs)] mut n: size_t) {}",
        "#[export] fn f(a: &[i32], #[length_of(a)] n: size_t, b: &[i32], #[length_of(c)] m: size_t) {}",
        "#[export] fn f<T>(xs: &[T], #[length_of(xs)] n: size_t) {}",
        "#[export] fn f(n: size_t) {}",
    ] {
        let before = Parser::new(Lexer::new(source.to_owned())).parse_program();
        assert_eq!(rewritten(source), before, "{source}");
    }
}
