use cytlus::diagnostic::{Diagnostic, Span};
use cytlus::{CompileInput, compile};
use cytlus::{lexer::Lexer, parser::Parser};

fn generate(source: &str) -> String {
    compile(CompileInput {
        source_name: "extern.cyt",
        source,
    })
    .unwrap_or_else(|failure| panic!("{source}: {failure:?}"))
}

fn diagnostics_of(source: &str) -> Vec<Diagnostic> {
    compile(CompileInput {
        source_name: "extern.cyt",
        source,
    })
    .expect_err("invalid external declarations and calls must block C output")
    .diagnostics
}

fn at(source: &str, needle: &str) -> Span {
    let start = source.find(needle).expect("fixture contains the location");
    Span::new(start, start + needle.len())
}

#[test]
fn external_call_uses_the_declared_symbol_and_typed_prototype() {
    let source = r#"
fn main() -> i32 { return c_sum(20, 22); }
extern "C" fn c_sum(x: i32, y: i32) -> i32;
"#;
    let generated = compile(CompileInput {
        source_name: "extern.cyt",
        source,
    })
    .expect("a declared external C function must compile");
    assert!(generated.contains("extern i32 c_sum(i32 x, i32 y);"));
    assert_eq!(generated.matches("c_sum(").count(), 2);
    assert!(!generated.contains("c_sum(i32 x, i32 y) {"));
}

#[test]
fn all_integer_boundaries_use_the_external_parameters_expected_type() {
    for (ty, minimum, maximum) in [
        ("i8", "-128", "127"),
        ("i16", "-32768", "32767"),
        ("i32", "-2147483648", "2147483647"),
        ("i64", "-9223372036854775808", "9223372036854775807"),
        ("u8", "0", "255"),
        ("u16", "0", "65535"),
        ("u32", "0", "4294967295"),
        ("u64", "0", "18446744073709551615"),
    ] {
        let source = format!(
            r#"
extern "C" fn c_identity(value: {ty}) -> {ty};
#[export] fn before() -> {ty} {{ return c_identity({minimum}); }}
#[export] fn after() -> {ty} {{ return c_identity({maximum}); }}
"#
        );
        let generated = generate(&source);
        assert!(generated.contains(&format!("extern {ty} c_identity({ty} value);")));
        assert_eq!(generated.matches("c_identity(").count(), 3);
    }
}

#[test]
fn float_boolean_unit_omitted_return_and_zero_parameters_emit_only_prototypes() {
    let generated = generate(
        r#"
extern "C" fn c_flip(value: bool) -> bool;
extern "C" fn c_float(value: f32) -> f32;
extern "C" fn c_double(value: f64) -> f64;
extern "C" fn c_ping();
extern "C" fn c_pong() -> Unit;
fn main() -> i32 { c_ping(); c_pong(); if c_flip(true) { return 1; } return 0; }
"#,
    );
    for prototype in [
        "extern bool c_flip(bool value);",
        "extern f32 c_float(f32 value);",
        "extern f64 c_double(f64 value);",
        "extern void c_ping(void);",
        "extern void c_pong(void);",
    ] {
        assert!(generated.contains(prototype), "{generated}");
    }
    assert!(!generated.contains("c_ping(void) {"));
    assert!(!generated.contains("c_pong(void) {"));
    let unused = generate(r#"extern "C" fn c_unused();"#);
    assert!(unused.contains("extern void c_unused(void);"));
    assert!(!unused.contains("c_unused(void) {"));
}

#[test]
fn invalid_syntax_is_positioned_and_recovers_to_independent_declarations() {
    for (invalid, location) in [
        (r#"extern "Rust" fn bad();"#, "\"Rust\""),
        ("extern fn bad();", "fn"),
        (r#"extern "C" fn bad() {}"#, "{"),
        (r#"extern "C" fn bad()"#, "extern"),
    ] {
        let source = format!(
            "{invalid}\nextern \"C\" fn c_good();\nfn main() {{}}\nstruct Good {{ value: i32 }}"
        );
        let diagnostics = diagnostics_of(&source);
        let expected = if invalid.ends_with(')') {
            let start = source.find("extern \"C\" fn c_good").unwrap();
            Span::new(start, start + "extern".len())
        } else {
            at(&source, location)
        };
        assert_eq!(diagnostics[0].span, expected, "{source}: {diagnostics:?}");
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        let mut parser = Parser::new(Lexer::new(source));
        let program = parser.parse_program();
        assert_eq!(
            program
                .extern_functions
                .iter()
                .map(|f| f.name.value.as_str())
                .collect::<Vec<_>>(),
            ["c_good"]
        );
        assert_eq!(
            program
                .functions
                .iter()
                .map(|f| f.name.value.as_str())
                .collect::<Vec<_>>(),
            ["main"]
        );
        assert_eq!(program.structs[0].name.value, "Good");
    }
}

#[test]
fn unterminated_normal_body_recovers_at_an_external_declaration() {
    let source = "fn bad() {\nextern \"C\" fn c_good();\nfn main() {}";
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    assert_eq!(parser.diagnostics.len(), 1);
    assert_eq!(parser.diagnostics[0].span, at(source, "{"));
    assert_eq!(program.extern_functions[0].name.value, "c_good");
    assert_eq!(program.functions[0].name.value, "main");
    assert!(!diagnostics_of(source).is_empty());
}

#[test]
fn extern_is_reserved_at_declaration_positions() {
    for source in [
        "fn extern() {}",
        "struct extern {}",
        "fn main() { let extern = 1; }",
        r#"extern "C" fn extern();"#,
    ] {
        let diagnostics = diagnostics_of(source);
        let start = source.rfind("extern").unwrap();
        assert_eq!(
            diagnostics[0].span,
            Span::new(start, start + "extern".len()),
            "{source}: {diagnostics:?}"
        );
    }
}

#[test]
fn external_signature_rejects_non_abi_types_at_the_annotation() {
    for ty in ["Unit", "[i32; 2]", "Record"] {
        let source = format!("struct Record {{ value: i32 }}\nextern \"C\" fn c_bad(value: {ty});");
        let diagnostics = diagnostics_of(&source);
        let start = source.rfind(ty).unwrap();
        assert_eq!(
            diagnostics[0].span,
            Span::new(start, start + ty.len()),
            "{source}: {diagnostics:?}"
        );
    }
    for ty in ["str", "[i32; 2]", "Record"] {
        let source = format!("struct Record {{ value: i32 }}\nextern \"C\" fn c_bad() -> {ty};");
        let diagnostics = diagnostics_of(&source);
        let start = source.rfind(ty).unwrap();
        assert_eq!(
            diagnostics[0].span,
            Span::new(start, start + ty.len()),
            "{source}: {diagnostics:?}"
        );
    }
}

#[test]
fn mutable_variadic_and_duplicate_parameters_are_rejected() {
    for (source, location, message) in [
        (
            r#"extern "C" fn c_bad(mut value: i32);"#,
            "mut",
            "mutable parameter",
        ),
        (
            r#"extern "C" fn c_bad(value: i32, ...);"#,
            ".",
            "parameter name",
        ),
        (
            r#"extern "C" fn c_bad(value: i32, value: i32);"#,
            "value: i32);",
            "duplicate parameter",
        ),
    ] {
        let diagnostics = diagnostics_of(source);
        assert!(diagnostics[0].message.contains(message), "{diagnostics:?}");
        let start = source.find(location).unwrap();
        assert_eq!(diagnostics[0].span.start, start, "{diagnostics:?}");
    }
}

#[test]
fn external_and_normal_functions_share_the_declaration_namespace() {
    for source in [
        "extern \"C\" fn c_same();\nextern \"C\" fn c_same();",
        "fn c_same() {}\nextern \"C\" fn c_same();",
        "extern \"C\" fn c_same();\nfn c_same() {}",
        "extern \"C\" fn c_same();\nstruct c_same {}",
    ] {
        let diagnostics = diagnostics_of(source);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        let start = source
            .find("extern")
            .and_then(|_| source.rfind("extern"))
            .unwrap();
        let name_start = start + source[start..].find("c_same").unwrap();
        assert_eq!(
            diagnostics[0].span,
            Span::new(name_start, name_start + "c_same".len()),
            "{source}"
        );
        assert!(
            diagnostics[0].message.contains("duplicate function")
                || diagnostics[0].message.contains("conflicts with struct")
        );
    }
}

#[test]
fn external_names_are_validated_instead_of_renamed() {
    for name in [
        "auto",
        "NULL",
        "i32",
        "Unit",
        "printf",
        "abort",
        "size_t",
        "_private",
        "__private",
        "élan",
        "abcdefghijklmnopqrstuvwxyzabcdef",
    ] {
        let source = format!("extern \"C\" fn {name}();");
        let diagnostics = diagnostics_of(&source);
        assert_eq!(
            diagnostics[0].span,
            at(&source, name),
            "{source}: {diagnostics:?}"
        );
    }
    for name in ["C", "c_1", "abcdefghijklmnopqrstuvwxyzabcde"] {
        let generated = generate(&format!("extern \"C\" fn {name}();"));
        assert!(
            generated.contains(&format!("extern void {name}(void);")),
            "{generated}"
        );
    }
}

#[test]
fn significant_external_name_collisions_are_reported_at_the_external_declaration() {
    let name = "abcdefghijklmnopqrstuvwxyzabcde";
    for external_first in [false, true] {
        let external = format!("extern \"C\" fn {name}();");
        let normal = format!("fn {name}_more() {{}}");
        let source = if external_first {
            format!("{external}\n{normal}")
        } else {
            format!("{normal}\n{external}")
        };
        let diagnostics = diagnostics_of(&source);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        let start = source.find("extern").unwrap() + "extern \"C\" fn ".len();
        assert_eq!(diagnostics[0].span, Span::new(start, start + 31));
        assert!(diagnostics[0].message.contains("first 31 characters"));
    }
    generate(r#"extern "C" fn c_short(); fn c_short_more() {}"#);
    generate(&format!(
        "extern \"C\" fn {name}(); fn abcdefghijklmnopqrstuvwxyzabcdZ_more() {{}}"
    ));
}

#[test]
fn external_calls_keep_normal_arity_type_literal_and_unit_rules() {
    for (body, location, message) in [
        ("return c_identity();", "c_identity()", "takes 1 argument"),
        (
            "return c_identity(true);",
            "true",
            "expected `i8`, found `bool`",
        ),
        ("return c_identity(128);", "128", "does not fit"),
        ("let value: i32 = c_ping(); return 0;", "c_ping()", "Unit"),
    ] {
        let source = format!(
            "extern \"C\" fn c_identity(value: i8) -> i8; extern \"C\" fn c_ping(); fn main() -> i8 {{ {body} }}"
        );
        let diagnostics = diagnostics_of(&source);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        assert!(diagnostics[0].message.contains(message), "{diagnostics:?}");
        let start = source.rfind(location).unwrap();
        assert_eq!(
            diagnostics[0].span.start, start,
            "{source}: {diagnostics:?}"
        );
    }
}

#[test]
fn locals_and_parameters_shadow_external_function_names() {
    for body in [
        "fn main() { let c_ping = 0; c_ping(); }",
        "fn main(c_ping: i32) { c_ping(); }",
    ] {
        let source = format!("extern \"C\" fn c_ping(); {body}");
        let diagnostics = diagnostics_of(&source);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        let start = source.rfind("c_ping()").unwrap();
        assert_eq!(
            diagnostics[0].span,
            Span::new(start, start + "c_ping".len())
        );
        assert!(
            diagnostics[0]
                .message
                .contains("is a variable, not a function"),
            "{diagnostics:?}"
        );
    }
}

#[test]
fn generated_and_remapped_names_avoid_fixed_external_symbols() {
    let generated = generate(
        r#"
extern "C" fn cytlus_checked_add_i32(value: i32) -> i32;
extern "C" fn cytlus_abs(value: i32) -> i32;
extern "C" fn c_reserved_param(__value: i32);
fn abs(value: i32) -> i32 { return value + 1; }
fn main() -> i32 { c_reserved_param(0); return cytlus_abs(abs(cytlus_checked_add_i32(1))); }
"#,
    );
    for text in [
        "extern i32 cytlus_checked_add_i32(i32 value);",
        "extern i32 cytlus_abs(i32 value);",
        "i32 cytlus_abs_0(i32 value)",
        "cytlus_checked_add_i32_0(",
        "extern void c_reserved_param(i32 cytlus___value);",
    ] {
        assert!(generated.contains(text), "missing {text}:\n{generated}");
    }
}

#[test]
fn external_programs_bound_new_names_and_reserve_long_source_prefixes() {
    let significant = "cytlus___abcdefghijklmnopqrst_0";
    let prefix = "cytlus___abcdefghijklmnopqrst_1";
    let source = format!(
        r#"
extern "C" fn {significant}();
fn {prefix}_more() {{}}
fn main() -> i32 {{
    let value: i64 = 1;
    let narrowed = value as i8;
    let __abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz = 1;
    return __abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz + narrowed as i32;
}}
"#
    );
    let generated = generate(&source);
    let names: Vec<_> = generated
        .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
        .filter(|name| name.starts_with("cytlus_"))
        .collect();
    for name in names {
        if name == "cytlus___abcdefghijklmnopqrst_1_more" {
            continue;
        }
        assert!(name.len() <= 31, "{name}");
    }
    assert!(
        generated.contains("i32 cytlus___abcdefghijklmnopqrst_2 = 1;"),
        "{generated}"
    );
}
