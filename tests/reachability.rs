use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

#[path = "test_support/internal_linkage.rs"]
mod internal_linkage;

#[derive(Debug, PartialEq)]
enum Json {
    Object(BTreeMap<String, Json>),
    Array(Vec<Json>),
    String(String),
    Integer(i64),
    Bool(bool),
    Null,
}

impl Json {
    fn field(&self, key: &str) -> &Self {
        let Self::Object(fields) = self else {
            panic!("expected JSON object: {self:?}");
        };
        fields
            .get(key)
            .unwrap_or_else(|| panic!("missing field: {key}"))
    }

    fn array(&self) -> &[Self] {
        let Self::Array(values) = self else {
            panic!("expected JSON array: {self:?}");
        };
        values
    }

    fn string(&self) -> &str {
        let Self::String(value) = self else {
            panic!("expected JSON string: {self:?}");
        };
        value
    }

    fn integer(&self) -> i64 {
        let Self::Integer(value) = self else {
            panic!("expected JSON integer: {self:?}");
        };
        *value
    }

    fn boolean(&self) -> bool {
        let Self::Bool(value) = self else {
            panic!("expected JSON boolean: {self:?}");
        };
        *value
    }
}

struct JsonReader<'a> {
    rest: &'a str,
}

impl JsonReader<'_> {
    fn parse(source: &str) -> Json {
        let mut reader = JsonReader { rest: source };
        let value = reader.value();
        reader.whitespace();
        assert!(reader.rest.is_empty(), "trailing JSON input");
        value
    }

    fn whitespace(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', '\t', '\r', '\n']);
    }

    fn take(&mut self, token: &str) -> bool {
        self.whitespace();
        if let Some(rest) = self.rest.strip_prefix(token) {
            self.rest = rest;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, token: &str) {
        assert!(self.take(token), "expected JSON token {token:?}");
    }

    fn next(&mut self) -> char {
        let ch = self.rest.chars().next().expect("truncated JSON input");
        self.rest = &self.rest[ch.len_utf8()..];
        ch
    }

    fn value(&mut self) -> Json {
        self.whitespace();
        match self.rest.chars().next().expect("missing JSON value") {
            '{' => self.object(),
            '[' => self.array(),
            '"' => Json::String(self.string()),
            '-' | '0'..='9' => self.integer(),
            't' => {
                self.expect("true");
                Json::Bool(true)
            }
            'f' => {
                self.expect("false");
                Json::Bool(false)
            }
            'n' => {
                self.expect("null");
                Json::Null
            }
            ch => panic!("unexpected JSON character: {ch:?}"),
        }
    }

    fn object(&mut self) -> Json {
        self.expect("{");
        let mut fields = BTreeMap::new();
        if !self.take("}") {
            loop {
                let key = self.string();
                self.expect(":");
                assert!(
                    fields.insert(key, self.value()).is_none(),
                    "duplicate JSON key"
                );
                if self.take("}") {
                    break;
                }
                self.expect(",");
            }
        }
        Json::Object(fields)
    }

    fn array(&mut self) -> Json {
        self.expect("[");
        let mut values = Vec::new();
        if !self.take("]") {
            loop {
                values.push(self.value());
                if self.take("]") {
                    break;
                }
                self.expect(",");
            }
        }
        Json::Array(values)
    }

    fn integer(&mut self) -> Json {
        // manifestの数値はversionと終了コードだけなので、整数以外は黙って丸めず拒否する。
        let source = self.rest;
        self.rest = self.rest.strip_prefix('-').unwrap_or(self.rest);
        let first = self.next();
        assert!(first.is_ascii_digit(), "expected JSON integer");
        if first != '0' {
            self.rest = self.rest.trim_start_matches(|ch: char| ch.is_ascii_digit());
        }
        Json::Integer(source[..source.len() - self.rest.len()].parse().unwrap())
    }

    fn hex_quad(&mut self) -> u32 {
        (0..4).fold(0, |value, _| {
            value * 16
                + self
                    .next()
                    .to_digit(16)
                    .expect("invalid JSON unicode escape")
        })
    }

    fn unicode_escape(&mut self) -> char {
        let mut code = self.hex_quad();
        if (0xd800..=0xdbff).contains(&code) {
            assert_eq!(self.next(), '\\', "missing low surrogate");
            assert_eq!(self.next(), 'u', "missing low surrogate");
            let low = self.hex_quad();
            assert!((0xdc00..=0xdfff).contains(&low), "invalid low surrogate");
            code = 0x10000 + ((code - 0xd800) << 10) + low - 0xdc00;
        }
        char::from_u32(code).expect("invalid JSON unicode scalar")
    }

    fn string(&mut self) -> String {
        self.expect("\"");
        let mut value = String::new();
        loop {
            match self.next() {
                '"' => return value,
                '\\' => {
                    let escaped = match self.next() {
                        '"' => '"',
                        '\\' => '\\',
                        '/' => '/',
                        'b' => '\u{0008}',
                        'f' => '\u{000c}',
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        'u' => self.unicode_escape(),
                        ch => panic!("invalid JSON escape: {ch:?}"),
                    };
                    value.push(escaped);
                }
                ch => {
                    assert!(ch >= '\u{0020}', "unescaped JSON control character");
                    value.push(ch);
                }
            }
        }
    }
}

fn c_units(source: &str) -> Vec<&str> {
    let mut units = Vec::new();
    let mut start = None;
    let mut heading = None;
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        let text = line.trim_end_matches(['\r', '\n']);
        let end = offset + line.len();
        if start.is_some() {
            // 生成Cでは最外側の閉じ括弧だけが行頭に来る。文字列中の括弧は数えない。
            if text.starts_with('}') {
                assert!(text == "}" || text.ends_with(';'), "unknown end: {text}");
                units.push(&source[start.take().unwrap()..end]);
            }
        } else if text.starts_with("//") {
            assert!(heading.is_none(), "empty section: {heading:?}");
            heading = Some(text);
        } else if !text.is_empty() && !text.starts_with('#') {
            assert!(
                !text.starts_with(char::is_whitespace),
                "unknown unit: {text}"
            );
            heading = None;
            if text.ends_with(';') || text.ends_with('}') {
                units.push(&source[offset..end]);
            } else {
                assert!(text.ends_with('{'), "unknown unit: {text}");
                start = Some(offset);
            }
        }
        offset = end;
    }
    assert!(start.is_none(), "unterminated unit");
    assert!(heading.is_none(), "empty section: {heading:?}");
    units
}

fn assert_units_unchanged(expected: &[impl AsRef<str>], output: &str, context: &str) {
    let actual = c_units(output);
    assert!(!actual.is_empty(), "{context}: no C units");
    let mut remaining = expected;
    for unit in actual {
        let index = remaining
            .iter()
            .position(|candidate| candidate.as_ref() == unit)
            .unwrap_or_else(|| panic!("{context}: changed, added or reordered unit:\n{unit}"));
        remaining = &remaining[index + 1..];
    }
}

fn text<'a>(entry: &'a Json, key: &str) -> &'a str {
    entry.field(key).string()
}

fn expected_public_c(raw: &str, profile: cytlus::TargetProfile) -> String {
    if profile == cytlus::TargetProfile::Freestanding || !raw.contains("i32 main(void)") {
        return format!("{raw}\n");
    }
    assert_eq!(raw.matches("i32 main(void)").count(), 2);
    assert_eq!(raw.matches("#include <stdlib.h>\n").count(), 1);
    let body = raw
        .replace("i32 main(void)", "static i32 cytlus_entry_body(void)")
        .replace(
            "#include <stdlib.h>\n",
            "#include <stdlib.h>\n#include <limits.h>\n",
        );
    format!(
        "{body}\n{}\n\n",
        r#"int main(void) {
    i32 cytlus_entry_result = cytlus_entry_body();
#if INT_MIN > INT32_MIN
    if (cytlus_entry_result < INT_MIN) { return EXIT_FAILURE; }
#endif
#if INT_MAX < INT32_MAX
    if (cytlus_entry_result > INT_MAX) { return EXIT_FAILURE; }
#endif
    return (int)cytlus_entry_result;
}"#
    )
}

#[test]
fn manifest_preserves_acceptance_diagnostics_and_c_units() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = JsonReader::parse(
        &fs::read_to_string(root.join("tests/reachability/baseline/manifest.json")).unwrap(),
    );
    assert_eq!(manifest.field("schema_version").integer(), 1);
    let entries = manifest.field("entries").array();
    assert!(!entries.is_empty(), "empty baseline manifest");
    for case in [
        "unreachable_type_error",
        "unused_missing_module",
        "unused_fixed_name_collision",
    ] {
        for profile in ["hosted", "freestanding"] {
            assert!(
                entries.iter().any(|entry| {
                    text(entry, "case") == case
                        && text(entry, "profile") == profile
                        && !entry.field("accepted").boolean()
                }),
                "missing rejection input class: {case}.{profile}"
            );
        }
    }

    for entry in entries {
        let context = format!("{}.{}", text(entry, "case"), text(entry, "profile"));
        let arguments: Vec<_> = entry
            .field("arguments")
            .array()
            .iter()
            .map(Json::string)
            .collect();
        // 基準と同じcwdと引数を使い、診断の表示パスや末尾の改行もそのまま比べる。
        let output = Command::new(env!("CARGO_BIN_EXE_cytlusc"))
            .current_dir(root.join(text(entry, "working_directory")))
            .args(&arguments)
            .output()
            .unwrap_or_else(|error| panic!("{context}: cannot run cytlusc: {error}"));
        let accepted = entry.field("accepted").boolean();
        assert_eq!(output.status.success(), accepted, "{context}: acceptance");
        assert_eq!(
            output.status.code().map(i64::from),
            Some(entry.field("exit_code").integer()),
            "{context}: exit code"
        );
        assert_eq!(
            output.stderr,
            text(entry, "stderr").as_bytes(),
            "{context}: diagnostics"
        );
        let baseline = fs::read(root.join(text(entry, "stdout_path"))).unwrap();
        if accepted {
            let profile = match text(entry, "profile") {
                "hosted" => cytlus::TargetProfile::Hosted,
                "freestanding" => cytlus::TargetProfile::Freestanding,
                profile => panic!("unknown profile: {profile}"),
            };
            let loaded = cytlus::modules::load_program(
                root.join(text(entry, "root")).to_str().unwrap(),
                &cytlus::modules::FsModuleSource,
            )
            .unwrap();
            let validated = cytlus::validated::validate_program(&loaded.program).unwrap();
            let raw = cytlus::codegen::CodeGenerator::with_profile(&validated, profile)
                .with_keep_set(cytlus::reachability::KeepSet::compute(&validated))
                .generate();
            // The frozen baseline predates internal linkage: non-public functions get `static`
            // and the functions the new rules drop are listed per case.
            let baseline = std::str::from_utf8(&baseline).unwrap();
            let expected = internal_linkage::with_internal_linkage(
                &c_units(baseline),
                &internal_linkage::linkage_of(text(entry, "case")),
                profile == cytlus::TargetProfile::Freestanding,
            );
            assert_units_unchanged(&expected, &raw, &context);
            assert_eq!(
                output.stdout,
                expected_public_c(&raw, profile).as_bytes(),
                "{context}"
            );
        } else {
            assert!(
                baseline.is_empty(),
                "{context}: rejected baseline emitted C"
            );
            assert!(
                output.stdout.is_empty(),
                "{context}: rejected input emitted C"
            );
        }
        println!("{context}: acceptance, diagnostics and C output matched");
    }
    println!("checked {} manifest entries", entries.len());
}

#[test]
fn extractor_keeps_complete_units_and_bytes() {
    let declaration = "typedef struct Pair {\n    int values[2];\n} Pair;\n";
    let prototype = "int kept(void);\n";
    let helper = "static void trap(void) { abort(); }\n";
    let definition = concat!(
        "int kept(void) {\n",
        "    // 関数内の注釈を節の見出しと混同しないための入力。\n",
        "    if (1) {\n",
        "        puts(\"} {\");\n",
        "    }\n\n",
        "    return 0;\n",
        "}\n",
    );
    let source = format!(
        "#include <stdio.h>\n\n// Types\n{declaration}\n// Prototypes\n{prototype}\n// Helpers\n{helper}\n{definition}"
    );
    assert_eq!(
        c_units(&source),
        [declaration, prototype, helper, definition]
    );
    assert_units_unchanged(
        &c_units(&source),
        &format!("// Prototypes\n{prototype}\n{definition}"),
        "whole-unit removal",
    );
}

#[test]
fn baseline_functions_gain_static_unless_public_and_dropped_ones_are_removed() {
    let baseline = [
        "i32 main(void);\n",
        "i32 helper(void);\n",
        "i32 gone(void);\n",
        "static void cytlus_trap(void) { abort(); }\n",
        "i32 helper(void) {\n    return 1;\n}\n",
        "i32 gone(void) {\n    return 2;\n}\n",
        "extern i32 outside(void);\n",
        "typedef struct S {\n    i32 x;\n} S;\n",
    ];
    let linkage = internal_linkage::Linkage {
        public: &["main"],
        dropped: &["gone"],
        dropped_freestanding: &[],
    };
    assert_eq!(
        internal_linkage::with_internal_linkage(&baseline, &linkage, false),
        [
            baseline[0],
            "static i32 helper(void);\n",
            baseline[3],
            "static i32 helper(void) {\n    return 1;\n}\n",
            baseline[6],
            baseline[7],
        ]
    );
}

#[test]
#[should_panic(expected = "the baseline has no unit named missing")]
fn a_dropped_function_must_exist_in_the_baseline() {
    let linkage = internal_linkage::Linkage {
        public: &[],
        dropped: &["missing"],
        dropped_freestanding: &[],
    };
    internal_linkage::with_internal_linkage(&["i32 a(void);\n"], &linkage, false);
}

#[test]
#[should_panic(expected = "changed, added or reordered unit")]
fn comparison_rejects_a_changed_function_body() {
    assert_units_unchanged(
        &c_units("int kept(void) {\n    return 1;\n}\n"),
        "int kept(void) {\n    return 2;\n}\n",
        "body change",
    );
}

#[test]
#[should_panic(expected = "changed, added or reordered unit")]
fn comparison_rejects_reordered_units() {
    assert_units_unchanged(
        &c_units("int a(void);\nint b(void);\n"),
        "int b(void);\nint a(void);\n",
        "order",
    );
}

#[test]
#[should_panic(expected = "changed, added or reordered unit")]
fn comparison_rejects_duplicate_units() {
    assert_units_unchanged(
        &c_units("int a(void);\n"),
        "int a(void);\nint a(void);\n",
        "duplicate",
    );
}

#[test]
#[should_panic(expected = "empty section")]
fn extractor_rejects_an_empty_section_before_another_heading() {
    c_units("// Helpers\n\n// Prototypes\nint main(void);\n");
}

#[test]
#[should_panic(expected = "empty section")]
fn extractor_rejects_a_trailing_empty_section() {
    c_units("int main(void);\n// Helpers\n\n");
}

#[test]
fn json_reader_preserves_nested_values_and_string_escapes() {
    let value = JsonReader::parse(
        r#" {
            "values": [true, false, null, -12, 0, 42, {}, []],
            "diagnostic": "日本語\n\r\t\b\f\"\\\/\u65e5\uD83D\uDE00"
        } "#,
    );
    assert_eq!(
        value.field("values").array(),
        [
            Json::Bool(true),
            Json::Bool(false),
            Json::Null,
            Json::Integer(-12),
            Json::Integer(0),
            Json::Integer(42),
            Json::Object(BTreeMap::new()),
            Json::Array(Vec::new()),
        ]
    );
    assert_eq!(
        text(&value, "diagnostic"),
        "日本語\n\r\t\u{0008}\u{000c}\"\\/日😀"
    );
}

#[test]
fn json_reader_rejects_malformed_or_unsupported_input() {
    for source in [
        "",
        "null false",
        "[1,]",
        "[1 2]",
        "{\"a\":1,}",
        "{\"a\":1,\"a\":2}",
        "{\"a\" 1}",
        "[",
        "\"unfinished",
        "\"line\nbreak\"",
        r#""\x""#,
        r#""\uZZZZ""#,
        r#""\uD800""#,
        r#""\uDC00""#,
        r#""\uD800\u0041""#,
        "01",
        "-",
        "+1",
        "1.5",
        "1e2",
        "9223372036854775808",
    ] {
        assert!(
            std::panic::catch_unwind(|| JsonReader::parse(source)).is_err(),
            "unexpectedly accepted JSON: {source:?}"
        );
    }
}

// manifestだけを列挙すると、基準を作り忘れたmodule caseが黙って対象外になる。
#[test]
fn every_module_case_has_a_baseline() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for entry in std::fs::read_dir(root.join("tests/modules/cases")).unwrap() {
        let case = entry.unwrap().file_name().into_string().unwrap();
        for profile in ["hosted", "freestanding"] {
            let baseline = root.join(format!("tests/reachability/baseline/{case}.{profile}.c"));
            assert!(
                baseline.is_file(),
                "missing baseline {}",
                baseline.display()
            );
        }
    }
}
