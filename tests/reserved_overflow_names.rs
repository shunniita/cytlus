//! 明示的なoverflow演算用に予約した接頭辞を、Cの予約名と独立して検証します。

use cytlus::diagnostic::Span;
use cytlus::{CompileInput, compile};

const PREFIXES: [&str; 3] = ["wrapping_", "checked_", "saturating_"];

fn declarations(name: &str) -> [(&'static str, String); 5] {
    [
        ("function", format!("fn {name}() -> i32 {{ return 0; }}")),
        ("struct", format!("struct {name} {{ value: i32 }}")),
        (
            "parameter",
            format!("fn take({name}: i32) -> i32 {{ return {name}; }}"),
        ),
        (
            "variable",
            format!("fn take() -> i32 {{ let {name} = 1; return {name}; }}"),
        ),
        (
            "field",
            format!(
                "struct Value {{ {name}: i32 }}\nfn take(value: Value) -> i32 {{ return value.{name}; }}"
            ),
        ),
    ]
}

fn diagnostics_of(source: &str) -> Vec<cytlus::diagnostic::Diagnostic> {
    compile(CompileInput {
        source_name: "reserved-overflow.cyt",
        source,
    })
    .expect_err("reserved declaration must prevent C generation")
    .diagnostics
}

#[test]
fn overflow_prefixes_are_reserved_at_all_five_declaration_positions() {
    for prefix in PREFIXES {
        for suffix in ["", "add", "custom"] {
            let name = format!("{prefix}{suffix}");
            for (kind, source) in declarations(&name) {
                let diagnostics = diagnostics_of(&source);
                assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
                assert_eq!(
                    diagnostics[0].message,
                    format!(
                        "`{name}` is reserved for an explicit overflow operation and cannot be used as a {kind} name"
                    ),
                    "{source}"
                );
                let start = source.find(&name).unwrap();
                assert_eq!(diagnostics[0].span, Span::new(start, start + name.len()));
            }
        }
    }
}

#[test]
fn overflow_prefix_matching_does_not_reject_nearby_names() {
    for name in [
        "wrapping",
        "checked",
        "saturating",
        "wrappingAdd",
        "checkedAdd",
        "saturatingAdd",
        "Wrapping_add",
        "Checked_add",
        "Saturating_add",
        "my_wrapping_add",
        "my_checked_add",
        "my_saturating_add",
    ] {
        for (_, source) in declarations(name) {
            compile(CompileInput {
                source_name: "allowed-name.cyt",
                source: &source,
            })
            .unwrap_or_else(|failure| panic!("{source}: {:?}", failure.diagnostics));
        }
    }
}

#[test]
fn overflow_reserved_names_do_not_add_diagnostics_in_expression_uses() {
    for prefix in PREFIXES {
        let name = format!("{prefix}add");
        for source in [
            format!(
                "fn {name}(value: i32) -> i32 {{ return value; }}\nfn main() -> i32 {{ return {name}(); }}"
            ),
            format!(
                "struct {name} {{ value: i32 }}\nfn main() -> i32 {{ let value = {name} {{ value: 1 }}; return value.value; }}"
            ),
            // boolの束縛をi32の戻り値に使い、Invalid登録の抜けを検出する。
            format!("fn main({name}: bool) -> i32 {{ return {name}; }}"),
            format!("fn main() -> i32 {{ let {name} = true; return {name}; }}"),
        ] {
            let diagnostics = diagnostics_of(&source);
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert!(
                diagnostics[0]
                    .message
                    .contains("reserved for an explicit overflow operation")
            );
        }
    }
}

#[test]
fn duplicate_overflow_names_keep_one_reason_per_declaration() {
    for prefix in PREFIXES {
        let name = format!("{prefix}add");
        for source in [
            format!("fn {name}() {{}}\nfn {name}() {{}}"),
            format!("struct {name} {{ value: i32 }}\nstruct {name} {{ value: i32 }}"),
            format!("fn take({name}: i32, {name}: i32) -> i32 {{ return {name}; }}"),
            format!("fn take() -> i32 {{ let {name} = 1; let {name} = 2; return {name}; }}"),
            format!("struct Value {{ {name}: i32, {name}: i32 }}"),
        ] {
            let diagnostics = diagnostics_of(&source);
            assert_eq!(diagnostics.len(), 2, "{source}: {diagnostics:?}");
            assert!(
                diagnostics[0]
                    .message
                    .contains("reserved for an explicit overflow operation")
            );
            assert!(diagnostics[1].message.starts_with("duplicate "));
        }
    }
}

#[test]
fn overflow_name_rejection_does_not_hide_an_independent_body_error() {
    for prefix in PREFIXES {
        let source = format!("fn {prefix}add() -> i32 {{ return missing; }}");
        let diagnostics = diagnostics_of(&source);
        assert_eq!(diagnostics.len(), 2, "{source}: {diagnostics:?}");
        assert!(
            diagnostics[0]
                .message
                .contains("reserved for an explicit overflow operation")
        );
        assert_eq!(diagnostics[1].message, "undefined variable `missing`");
    }
}

#[test]
fn overflow_reserved_name_cli_failure_has_no_generated_c() {
    for prefix in PREFIXES {
        let name = format!("{prefix}add");
        let path =
            std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("reserved-{name}.cyt"));
        std::fs::write(&path, format!("fn {name}() {{}}\n")).unwrap();
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_cytlusc"))
            .arg(path)
            .output()
            .unwrap();

        assert!(!output.status.success(), "{name}: expected failure");
        assert!(output.stdout.is_empty(), "{name}: generated C was written");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(stderr.matches("error:").count(), 1, "{stderr}");
        assert!(stderr.contains(&format!(
            "`{name}` is reserved for an explicit overflow operation"
        )));
        assert!(stderr.contains(":1:4"), "{stderr}");
    }
}
