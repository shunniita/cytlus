//! 生成 C の命名に関する契約を検証します。
//!
//! 実バイナリを要する拒否と複合違反は `tests/cli.rs` が持ちます。
//! ここはライブラリ境界で見える改名と診断の対応を扱います。

use cytlus::diagnostic::{Diagnostic, Span};
use cytlus::{CompileInput, compile};

fn diagnostics_of(source: &str) -> Vec<Diagnostic> {
    compile(CompileInput {
        source_name: "test.cyt",
        source,
    })
    .expect_err("fixture must fail before code generation")
    .diagnostics
}

/// 生成 C に現れる識別子らしい字面をすべて拾います。
///
/// 「二重下線で始まる識別子が無い」は部分文字列では言えません。改名結果の
/// `cytlus___Point` が二重下線を含むため、識別子の先頭で見る必要があります。
fn identifiers(generated: &str) -> Vec<&str> {
    generated
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|word| !word.is_empty())
        .collect()
}

fn at_last(source: &str, needle: &str) -> Span {
    let start = source.rfind(needle).expect("needle must occur");
    Span::new(start, start + needle.len())
}

#[test]
fn diagnostics_keep_source_spellings_when_the_program_contains_a_remapped_function() {
    let cases = [
        (
            concat!(
                "fn abs(value: i32) -> i32 { return value; }\n",
                "fn main() -> i32 { return missing; }\n",
            ),
            "missing",
            "undefined variable `missing`",
        ),
        (
            concat!(
                "fn abs(value: i32) -> i32 { return value; }\n",
                "fn main() -> i32 { return abs(); }\n",
            ),
            "abs",
            "`abs` takes 1 argument(s) but 0 were supplied",
        ),
        (
            concat!(
                "fn abs(value: i32) -> i32 { return value; }\n",
                "fn main() -> i32 { return abs(true); }\n",
            ),
            "true",
            "expected `i32`, found `bool`",
        ),
    ];

    for (source, location, message) in cases {
        let diagnostics = diagnostics_of(source);

        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        assert_eq!(diagnostics[0].span, at_last(source, location), "{source}");
        assert_eq!(diagnostics[0].message, message, "{source}");
    }
}

/// 字面をそのまま出す経路が 1 つも残っていないことを、1 つの fixture で見ます。
///
/// 5 つの宣言位置すべてに二重下線名があり、ファイルスコープに改名対象の関数名が
/// 並び、変換ヘルパの仮引数の候補名と同じ字面がローカルにあります。写像を
/// 通らない出力地点が 1 つでも残れば、その位置の名前が字面のまま現れて落ちます。
#[test]
fn no_identifier_reaches_the_generated_c_without_going_through_the_map() {
    let source = include_str!("e2e/cases/24_name_migration.cyt");
    let generated = compile(CompileInput {
        source_name: "24_name_migration.cyt",
        source,
    })
    .expect("the migration fixture must compile");

    let identifiers = identifiers(&generated);
    for name in [
        "cytlus___Point",
        "cytlus___x",
        "cytlus___sum",
        "cytlus___a",
        "cytlus___total",
        "cytlus_remove",
        "cytlus_size_t",
        "cytlus_value_0",
    ] {
        assert!(
            identifiers.contains(&name),
            "{name} is missing:\n{generated}"
        );
    }
    assert!(
        identifiers.contains(&"cytlus_value"),
        "local cytlus_value changed"
    );

    let leaked: Vec<&str> = identifiers
        .iter()
        .copied()
        .filter(|name| name.starts_with("__") || *name == "remove" || *name == "size_t")
        .collect();
    assert!(leaked.is_empty(), "{leaked:?} in:\n{generated}");
}
