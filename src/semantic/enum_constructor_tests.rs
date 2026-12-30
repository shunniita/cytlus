use crate::modules::InMemoryModuleSource;
use crate::{TargetProfile, compile_program};

/// 診断を「文言」と「`main.cyt` での位置のソース」の組で返します。受理なら空です。
fn diagnostics(source: &str) -> Vec<(String, String)> {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    match compile_program("main.cyt", &sources, TargetProfile::Hosted) {
        Ok(_) => Vec::new(),
        Err(failure) => failure
            .diagnostics
            .iter()
            .map(|diagnostic| {
                let span = diagnostic.span;
                (
                    diagnostic.message.clone(),
                    source[span.start..span.end].to_owned(),
                )
            })
            .collect(),
    }
}

fn expect(source: &str, expected: &[(&str, &str)]) {
    let found = diagnostics(source);
    let found: Vec<_> = found
        .iter()
        .map(|(message, at)| (message.as_str(), at.as_str()))
        .collect();
    assert_eq!(found, expected, "{source}");
}

const MISSING: (&str, &str) = ("undefined type name `Missing`", "Missing");

#[test]
fn an_unresolved_annotation_keeps_the_independent_errors_of_the_value() {
    let mismatch = |at| ("expected `i32`, found `bool`", at);
    for (value, at) in [
        (
            "if true { if true { 1 } else { 2 } } else { false }",
            "false",
        ),
        (
            "if true { match (1) { 1 => 1, _ => 2 } } else { false }",
            "false",
        ),
        (
            "match (1) { 1 => match (2) { 2 => 1, _ => 2 }, _ => false }",
            "false",
        ),
        (
            "if true { let k = 1 in if true { k } else { 2 } } else { false }",
            "false",
        ),
    ] {
        let source = format!("fn main() {{ let x: Missing = {value}; }}");
        expect(&source, &[MISSING, mismatch(at)]);
    }
    // 要素の枝が決めた型も、配列リテラルとタプルの検査へ届く。
    for literal in ["[@]", "(@, 1)"] {
        let element = "if true { 1 as c_int } else { 2 as c_int }";
        let source = format!(
            "fn main() {{ let x: Missing = {}; }}",
            literal.replace('@', element)
        );
        let found = diagnostics(&source);
        assert_eq!(found.len(), 2, "{source}: {found:?}");
        assert!(found[1].0.contains("`c_int`"), "{source}: {found:?}");
    }
    expect(
        "fn f(g: fn(i32) -> i32) { let x: Missing = [g(true)]; } fn main() {}",
        &[MISSING, mismatch("true")],
    );
}
