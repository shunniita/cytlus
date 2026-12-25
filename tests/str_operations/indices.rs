use cytlus::diagnostic::{Diagnostic, Span, render_in};
use cytlus::modules::InMemoryModuleSource;
use cytlus::{
    CompileInput, TargetProfile, compile_program, compile_program_with_header, compile_with_profile,
};
use std::{fs, path::PathBuf, process::Command};

const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];
const TYPES: [&str; 3] = ["str", "strview", "&string.String"];

fn directory(label: &str) -> PathBuf {
    let root = std::env::var_os("CYTLUS_UNIT_TEST_OUTPUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-output"))
        .join(format!("string-indices-{label}-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    root
}

fn check_public(source: &str, expected: &[Diagnostic], label: &str) {
    let root = directory(label);
    fs::write(root.join("main.cyt"), source).unwrap();
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    for profile in PROFILES {
        let plain = compile_program("main.cyt", &files, profile);
        let header = compile_program_with_header("main.cyt", &files, profile);
        let single = compile_with_profile(
            CompileInput {
                source_name: "main.cyt",
                source,
            },
            profile,
        );
        let (c, h, stderr) = if expected.is_empty() {
            let header = header.unwrap();
            assert_eq!(plain.unwrap(), header.c);
            assert_eq!(single.unwrap(), header.c);
            (Some(header.c), Some(header.header), String::new())
        } else {
            let failure = plain.unwrap_err();
            assert_eq!(failure.diagnostics, expected, "{label}: {source}");
            assert_eq!(header.unwrap_err().diagnostics, expected);
            assert_eq!(single.unwrap_err().diagnostics, expected);
            let rendered = expected
                .iter()
                .map(|d| format!("{}\n\n", render_in(&failure.sources, d)))
                .collect::<String>();
            (None, None, rendered)
        };
        for emit_header in [false, true] {
            let header_path = root.join("out.h");
            if header_path.exists() {
                fs::remove_file(&header_path).unwrap();
            }
            let mut command = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
            command.current_dir(&root);
            if profile == TargetProfile::Freestanding {
                command.arg("--freestanding");
            }
            command.arg("main.cyt");
            if emit_header {
                command.args(["--emit-header", "out.h"]);
            }
            let output = command.output().unwrap();
            assert_eq!(
                output.status.code(),
                Some(if c.is_some() { 0 } else { 1 }),
                "{label}"
            );
            assert_eq!(output.stderr, stderr.as_bytes(), "{label}");
            assert_eq!(
                output.stdout,
                c.as_ref()
                    .map(|c| format!("{c}\n").into_bytes())
                    .unwrap_or_default(),
                "{label}"
            );
            assert_eq!(header_path.exists(), emit_header && h.is_some(), "{label}");
            if emit_header && let Some(h) = &h {
                assert_eq!(fs::read_to_string(header_path).unwrap(), *h);
            }
            assert!(!root.join("main.c").exists());
        }
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn negative_literal_indices_match_across_public_entrypoints() {
    // The parser drops parentheses; unary spans end at the literal token.
    let cases = [
        ("-1", "-1"),
        ("-(1)", "-(1"),
        ("(-1)", "-1"),
        ("-1i8", "-1i8"),
        ("-1i16", "-1i16"),
        ("-1i32", "-1i32"),
        ("-1i64", "-1i64"),
        ("- - -1", "- - -1"),
        ("-(-(-1))", "-(-(-1"),
    ];
    for (kind, ty) in TYPES.iter().enumerate() {
        let mut source = String::from("import string;\n");
        let mut expected = Vec::new();
        for (n, (index, span_text)) in cases.iter().enumerate() {
            let prefix = format!("fn read{n}(s: {ty}) -> u8 {{ return s[");
            let start = source.len() + prefix.len() + index.find(span_text).unwrap();
            source.push_str(&format!("{prefix}{index}]; }}\n"));
            expected.push(Diagnostic::new(
                "string index `-1` cannot be negative",
                Span::new(start, start + span_text.len()),
            ));
        }
        source.push_str("fn main() {}\n");
        check_public(&source, &expected, &format!("negative-{kind}"));
    }
}

#[test]
fn nonnegative_and_dynamic_indices_remain_accepted() {
    let cases = [
        "0",
        "-0",
        "(-0i64)",
        "- -1",
        "-(-1)",
        "- -1i8",
        "- -1i16",
        "- -1i32",
        "- -1i64",
        "1u8",
        "1u16",
        "1u32",
        "1u64",
        "i",
        "0 - 1",
        "18446744073709551615u64",
    ];
    for (kind, ty) in TYPES.iter().enumerate() {
        let mut source = String::from("import string;\n");
        for (n, index) in cases.iter().enumerate() {
            source.push_str(&format!(
                "fn read{n}(s: {ty}, i: i64) -> u8 {{ return s[{index}]; }}\n"
            ));
        }
        source.push_str("fn main() {}\n");
        check_public(&source, &[], &format!("accepted-{kind}"));
    }
}

#[test]
fn index_type_errors_precede_negative_value_checks() {
    for (kind, ty) in TYPES.iter().enumerate() {
        let source =
            format!("import string; fn read(s: {ty}) -> u8 {{ return s[true]; }} fn main() {{}}");
        let start = source.find("true").unwrap();
        check_public(
            &source,
            &[Diagnostic::new(
                "an array index does not accept `bool`",
                Span::new(start, start + 4),
            )],
            &format!("type-{kind}"),
        );
        let source =
            format!("import string; fn read(s: {ty}) -> u8 {{ return s[-1u8]; }} fn main() {{}}");
        let start = source.find("-1u8").unwrap();
        check_public(
            &source,
            &[Diagnostic::new(
                "unary `-` does not accept `u8`",
                Span::new(start + 1, start + 4),
            )],
            &format!("unsigned-{kind}"),
        );
    }
    let source = "import string; fn make(s: string.String) -> string.String { return s; } fn read(s: string.String) -> u8 { return make(s)[-1]; } fn main() {}";
    let start = source.find("make(s)[").unwrap();
    check_public(
        source,
        &[Diagnostic::new(
            "bind the `string.String` to a variable before reading its byte",
            Span::new(start, start + 7),
        )],
        "temporary",
    );
}

#[test]
fn index_and_range_diagnostics_keep_adjacent_contracts() {
    for (kind, ty) in TYPES.iter().enumerate() {
        for range in ["-1..0", "0..-1"] {
            let source = format!(
                "import string; fn bytes(b: &[u8]) {{}} fn read(s: {ty}) {{ bytes(&s.bytes[{range}]); }} fn main() {{}}"
            );
            let start = source.find("-1").unwrap();
            let mut expected = Vec::new();
            if range == "0..-1" {
                let dots = source.find("..").unwrap();
                expected.push(Diagnostic::new(
                    "subslice start `0` exceeds end `-1`",
                    Span::new(dots, dots + 2),
                ));
            }
            expected.push(Diagnostic::new(
                "subslice endpoint `-1` cannot be negative",
                Span::new(start, start + 2),
            ));
            check_public(&source, &expected, &format!("range-{kind}-{start}"));
        }
    }
    for (ty, message) in [
        (
            "&[u8; 2]",
            "array index `-1` is out of range for array of length 2",
        ),
        ("&[u8]", "slice index `-1` cannot be negative"),
        ("&alloc.Block", "block index `-1` cannot be negative"),
    ] {
        let source =
            format!("import alloc; fn read(s: {ty}) -> u8 {{ return s[-1]; }} fn main() {{}}");
        let start = source.find("-1").unwrap();
        check_public(
            &source,
            &[Diagnostic::new(message, Span::new(start, start + 2))],
            &format!("adjacent-{start}"),
        );
    }
    let source = "import string; fn make(s: string.String) -> string.String { return s; } fn read(s: string.String) -> u8 { return make(s)[true]; } fn main() {}";
    let base = source.find("make(s)[").unwrap();
    let index = source.find("true").unwrap();
    check_public(
        source,
        &[
            Diagnostic::new(
                "bind the `string.String` to a variable before reading its byte",
                Span::new(base, base + 7),
            ),
            Diagnostic::new(
                "an array index does not accept `bool`",
                Span::new(index, index + 4),
            ),
        ],
        "temporary-type-order",
    );
}
