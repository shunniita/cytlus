use cytlus::diagnostic::Span;
use cytlus::lexer::Lexer;
use cytlus::parser::Parser;
use cytlus::{CompileInput, compile};

fn emit(source: &str) -> String {
    compile(CompileInput {
        source_name: "string.cyt",
        source,
    })
    .unwrap_or_else(|failure| panic!("{source}: {:?}", failure.diagnostics))
}

/// 診断がちょうど1件で、`marker`中の`fragment`の位置を指すことを確かめます。
fn rejects(source: &str, message: &str, marker: &str, fragment: &str) {
    let failure = compile(CompileInput {
        source_name: "string.cyt",
        source,
    })
    .expect_err("an invalid string program must not generate C");
    assert_eq!(failure.diagnostics.len(), 1, "{source}: {failure:?}");
    let diagnostic = &failure.diagnostics[0];
    assert!(
        diagnostic.message.contains(message),
        "{source}: {diagnostic:?}"
    );
    let start = source.find(marker).unwrap() + marker.rfind(fragment).unwrap();
    assert_eq!(
        diagnostic.span,
        Span::new(start, start + fragment.len()),
        "{source}"
    );
}

fn literal_in(c: &str, text: &str, length: usize) {
    let expected = format!("(cytlus_str){{ (const unsigned char *)\"{text}\", {length} }}");
    assert!(c.contains(&expected), "missing {expected}\n{c}");
}

#[test]
fn escapes_and_raw_bytes_become_portable_c_literals() {
    let c = emit(
        r#"fn main() -> i32 {
            let a = "plain text~";
            let b = "\n\r\t\\\"\0";
            let c = "";
            let d = "é";
            let e = "??=";
            let f = "\01";
            let g = "$@`";
            return 0;
        }"#,
    );
    literal_in(&c, "plain text~", 11);
    literal_in(&c, r#"\n\r\t\\\"\000"#, 6);
    literal_in(&c, "", 0);
    literal_in(&c, r"\303\251", 2);
    literal_in(&c, r"\?\?=", 3);
    literal_in(&c, r"\0001", 2);
    literal_in(&c, r"\044\100\140", 3);
}

#[test]
fn a_string_index_can_stop_so_it_is_evaluated_before_a_later_operand() {
    // 範囲検査は停止しうるので、右の呼び出しより先に完成させなければならない。
    let c = emit(
        r#"fn g() -> u8 { return 1; }
        fn main() -> i32 {
            let at: i64 = 5;
            if "ab"[at] == g() { return 1; }
            return 0;
        }"#,
    );
    let line = c
        .lines()
        .find(|line| line.contains("== g()"))
        .unwrap_or_else(|| panic!("missing comparison\n{c}"));
    let (_, rest) = line.split_once("if (").unwrap();
    let (temp, rest) = rest.split_once(" = cytlus_str_at_i64(").unwrap();
    assert!(temp.starts_with("cytlus_temp"), "{line}");
    assert!(
        rest.ends_with(&format!(", at), {temp} == g()) {{")),
        "{line}"
    );
}

#[test]
fn call_results_are_stored_before_the_index_or_the_other_operand_is_evaluated() {
    let c = emit(
        r#"struct Named { name: str }
        fn get() -> str { return "abc"; }
        fn make() -> Named { return Named { name: get() }; }
        fn k() -> i64 { return 1; }
        fn main() -> i32 {
            let a = get()[k()];
            let b = make().name[k()];
            let c = get().len;
            let d = get() == get();
            return 0;
        }"#,
    );
    for (binding, call, tail) in [
        ("a", "get()", "cytlus_str_at_i64({temp}, k()))"),
        ("b", "make()", "cytlus_str_at_i64({temp}.name, k()))"),
        ("c", "get()", "{temp}.cytlus_len)"),
        ("d", "get()", "cytlus_str_eq({temp}, get()))"),
    ] {
        let line = c
            .lines()
            .find(|line| line.contains(&format!(" {binding} = (")))
            .unwrap_or_else(|| panic!("missing `{binding}`\n{c}"));
        let (_, rest) = line.split_once(" = (").unwrap();
        let (temp, rest) = rest.split_once(" = ").unwrap();
        assert!(temp.starts_with("cytlus_temp"), "{line}");
        assert!(rest.starts_with(&format!("{call}, ")), "{line}");
        assert!(
            rest.ends_with(&format!("{};", tail.replace("{temp}", temp))),
            "{line}"
        );
    }
}

#[test]
fn an_unknown_escape_is_reported_at_the_escape_and_the_next_function_survives() {
    for (escape, kept) in [(r"\q", "kept"), (r"\x41", "kept")] {
        let source = format!(
            "fn bad() -> i32 {{ let s = \"a{escape}b\"; return 0; }} fn {kept}() -> i32 {{ return 7; }}"
        );
        let start = source.find(escape).unwrap();
        let failure = compile(CompileInput {
            source_name: "string.cyt",
            source: &source,
        })
        .expect_err("an unknown escape must not generate C");
        assert_eq!(failure.diagnostics.len(), 1, "{source}: {failure:?}");
        let diagnostic = &failure.diagnostics[0];
        assert!(
            diagnostic.message.contains("unknown escape"),
            "{diagnostic:?}"
        );
        assert_eq!(diagnostic.span, Span::new(start, start + 2), "{source}");
        let mut parser = Parser::new(Lexer::new(source.clone()));
        let program = parser.parse_program();
        assert!(program.functions.iter().any(|f| f.name.value == kept));
    }
}

#[test]
fn an_unterminated_literal_is_reported_from_its_opening_quote() {
    for (source, unterminated) in [
        (
            "fn bad() -> i32 { let s = \"abc\n; return 0; }\nfn kept() -> i32 { return 7; }",
            "\"abc",
        ),
        (
            "fn bad() -> i32 { let s = \"abc\r\n; return 0; }\r\nfn kept() -> i32 { return 7; }",
            "\"abc",
        ),
        ("fn kept() -> i32 { return 7; } fn bad() { \"abc", "\"abc"),
        (
            "fn bad() -> i32 { let s = \"abc\\\n; return 0; }\nfn kept() -> i32 { return 7; }",
            "\"abc\\",
        ),
    ] {
        let failure = compile(CompileInput {
            source_name: "string.cyt",
            source,
        })
        .expect_err("an unterminated literal must not generate C");
        assert_eq!(failure.diagnostics.len(), 1, "{source}: {failure:?}");
        let diagnostic = &failure.diagnostics[0];
        assert!(
            diagnostic.message.contains("unterminated string literal"),
            "{source}: {failure:?}"
        );
        let start = source.find(unterminated).unwrap();
        assert_eq!(
            diagnostic.span,
            Span::new(start, start + unterminated.len()),
            "{source}"
        );
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(program.functions.iter().any(|f| f.name.value == "kept"));
    }
}

#[test]
fn str_is_accepted_in_every_annotation_position_and_inferred_from_its_value() {
    let c = emit(
        r#"struct Named { label: str, str: i32 }
        fn pick(first: str, second: str) -> str { return second; }
        fn main() -> i32 {
            let inferred = "a";
            let annotated: str = inferred;
            let list: [str; 2] = [annotated, "b"];
            let named = Named { label: pick(list[0], list[1]), str: 1 };
            let mut changing = named.label;
            changing = "c";
            return named.str;
        }"#,
    );
    assert!(c.contains("cytlus_str label;"), "{c}");
    assert!(
        c.contains("cytlus_str pick(cytlus_str first, cytlus_str second)"),
        "{c}"
    );
    assert!(c.contains("cytlus_array_str_2"), "{c}");
    assert!(c.contains("const cytlus_str inferred ="), "{c}");
    assert!(c.contains("changing = (cytlus_str){"), "{c}");
}

#[test]
fn str_is_a_reserved_type_name_for_functions_structs_parameters_and_locals() {
    for (source, marker) in [
        ("fn str() {}", "str"),
        ("struct str { x: i32 }", "str {"),
        ("fn f(str: i32) {}", "str"),
        ("fn f() { let str = 1; }", "str"),
    ] {
        rejects(source, "reserved type name `str`", marker, "str");
    }
}

#[test]
fn str_never_converts_to_or_from_other_types() {
    rejects(
        r#"fn f() -> i32 { let n: i32 = "x"; return n; }"#,
        "expected `i32`, found `str`",
        r#""x""#,
        r#""x""#,
    );
    rejects(
        r#"fn f() -> str { return 1; }"#,
        "expected `str`, found `i32`",
        "1",
        "1",
    );
    rejects(
        r#"fn f() -> i32 { return "x" as i32; }"#,
        "a conversion from `str` to `i32` is unsupported",
        r#""x" as i32"#,
        r#""x" as i32"#,
    );
    rejects(
        "fn f() -> i32 { let s = 1 as str; return 0; }",
        "a conversion from `i32` to `str` is unsupported",
        "1 as str",
        "1 as str",
    );
    rejects(
        r#"fn f() -> bool { return "x" == 1; }"#,
        "expected `str`, found `i32`",
        "==",
        "==",
    );
}

#[test]
fn non_comparison_operators_do_not_accept_str() {
    for operator in ["+", "-", "*", "/", "%", "<<", ">>", "&", "|", "^"] {
        rejects(
            &format!("fn f(s: str) -> bool {{ let r = s {operator} 1; return true; }}"),
            &format!("`{operator}` does not accept `str`"),
            "s ",
            "s",
        );
    }
    for operator in ["&&", "||"] {
        rejects(
            &format!("fn f(s: str) -> bool {{ return s {operator} true; }}"),
            &format!("`{operator}` does not accept `str`"),
            "s ",
            "s",
        );
    }
    rejects(
        "fn f(s: str) -> bool { return !s; }",
        "`!` does not accept `str`",
        "!s",
        "s",
    );
    rejects(
        "fn f(s: str) -> i32 { let r = -s; return 0; }",
        "unary `-` does not accept `str`",
        "-s",
        "s",
    );
    rejects(
        "fn f(s: str) -> i32 { let r = ~s; return 0; }",
        "`~` does not accept `str`",
        "~s",
        "s",
    );
}

#[test]
fn only_len_and_integer_indices_read_a_str() {
    emit("fn f(s: str) -> u8 { let n: i64 = s.len; return s[0u64]; }");
    rejects(
        "fn f(s: str) -> i64 { return s.size; }",
        "`str` has no member `size`",
        "size",
        "size",
    );
    rejects(
        "fn f(s: str) -> u8 { return s[true]; }",
        "an array index does not accept `bool`",
        "true",
        "true",
    );
    rejects(
        r#"fn f(s: str) -> u8 { return s["0"]; }"#,
        "an array index does not accept `str`",
        r#""0""#,
        r#""0""#,
    );
    rejects(
        "fn f(s: str) -> i32 { return s.len; }",
        "expected `i32`, found `i64`",
        "s.len",
        "s.len",
    );
}

#[test]
fn the_bytes_and_length_of_a_str_cannot_be_assigned() {
    // 不変の束縛でも、可変性の診断を重ねずに内容の不変だけを報告する。
    for binding in ["let mut", "let"] {
        for (place, statement) in [("s[0]", "s[0] = 1;"), ("s.len", "s.len = 1;")] {
            rejects(
                &format!("fn f() {{ {binding} s = \"ab\"; {statement} }}"),
                "the bytes and length of a `str` cannot be assigned",
                statement,
                place,
            );
        }
    }
    rejects(
        r#"fn f() { let s = "ab"; s = "cd"; }"#,
        "cannot assign to immutable variable `s`",
        r#"s = "cd""#,
        "s",
    );
}

#[test]
fn programs_without_strings_have_no_string_support() {
    let c = emit("fn main() -> i32 { let xs: [i32; 2] = [1, 2]; return xs[0]; }");
    assert!(!c.contains("cytlus_str"), "{c}");
    assert!(!c.contains("String Support"), "{c}");
}

#[test]
fn helpers_appear_only_for_the_operations_a_program_uses() {
    let declared_only =
        emit("fn keep(s: str) -> str { return s; } fn main() -> i32 { keep(\"x\"); return 0; }");
    assert!(
        declared_only.contains("// String Support"),
        "{declared_only}"
    );
    assert!(
        declared_only.contains("typedef struct cytlus_str {"),
        "{declared_only}"
    );
    assert!(!declared_only.contains("cytlus_str_eq"), "{declared_only}");
    assert!(!declared_only.contains("cytlus_str_at_"), "{declared_only}");
    assert!(!declared_only.contains("cytlus_trap"), "{declared_only}");

    let compared = emit(
        r#"fn same(s: str) -> bool { return s != "x"; } fn main() -> i32 { same("y"); return 0; }"#,
    );
    assert!(
        compared.contains("static bool cytlus_str_eq("),
        "{compared}"
    );
    assert!(
        compared.contains("return !cytlus_str_eq(s, (cytlus_str){"),
        "{compared}"
    );
    assert!(!compared.contains("cytlus_str_at_"), "{compared}");

    let signed = emit(
        "fn at(s: str, i: i8) -> u8 { return s[i]; } fn main() -> i32 { at(\"y\", 0); return 0; }",
    );
    assert!(signed.contains("static u8 cytlus_str_at_i64("), "{signed}");
    assert!(!signed.contains("cytlus_str_at_u64"), "{signed}");
    assert!(
        signed.contains("return cytlus_str_at_i64(s, i);"),
        "{signed}"
    );
    assert!(signed.contains("cytlus_trap();"), "{signed}");

    let unsigned = emit(
        "fn at(s: str, i: u16) -> u8 { return s[i]; } fn main() -> i32 { at(\"y\", 0); return 0; }",
    );
    assert!(
        unsigned.contains("static u8 cytlus_str_at_u64("),
        "{unsigned}"
    );
    assert!(!unsigned.contains("cytlus_str_at_i64"), "{unsigned}");

    let length = emit(
        "fn size(s: str) -> i64 { return s.len; } fn main() -> i32 { size(\"y\"); return 0; }",
    );
    assert!(length.contains("return s.cytlus_len;"), "{length}");
}

#[test]
fn compiler_string_names_avoid_user_names() {
    let c = emit(
        r#"fn cytlus_str(cytlus_len: i32) -> i32 { return cytlus_len; }
        fn cytlus_str_eq(cytlus_bytes: i32) -> i32 { return cytlus_bytes; }
        fn main() -> i32 {
            let s = "ab";
            if s == "ab" { return cytlus_str(s[1] as i32) + cytlus_str_eq(0); }
            return 1;
        }"#,
    );
    assert!(c.contains("typedef struct cytlus_str_0 {"), "{c}");
    assert!(c.contains("static bool cytlus_str_eq_0("), "{c}");
    assert!(c.contains("i32 cytlus_str(i32 cytlus_len)"), "{c}");
    assert!(c.contains("i32 cytlus_str_eq(i32 cytlus_bytes)"), "{c}");
}

#[test]
fn a_unicode_escape_is_emitted_as_utf8_bytes_and_a_bad_one_is_reported_at_the_escape() {
    let c = emit("#[export] fn n() -> i32 { let s = \"\\u{3042}\\u{0}\"; return 0; }");
    literal_in(&c, r"\343\201\202\000", 4);
    rejects(
        "fn bad() -> i32 { let s = \"a\\u{D800}b\"; return 0; }",
        "surrogate code points are not characters",
        "\\u{D800}",
        "\\u{D800}",
    );
}

#[test]
fn ordering_requires_matching_string_operands() {
    for operator in ["<", "<=", ">", ">="] {
        rejects(
            &format!("fn f(s: str) -> bool {{ return s {operator} 1; }}"),
            "expected `str`, found `i32`",
            &format!("s {operator} 1"),
            operator,
        );
    }
}
