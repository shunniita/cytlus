use cytlus::ast::Program;
use cytlus::diagnostic::{Diagnostic, Span};
use cytlus::lexer::Lexer;
use cytlus::parser::Parser;
use cytlus::token::TokenType;
use cytlus::{CompileInput, compile};

fn parse(source: &str) -> (Program, Vec<Diagnostic>) {
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    (program, parser.diagnostics)
}

fn rejected(source: &str, span: Span, message: &str) {
    let failure = compile(CompileInput {
        source_name: "export.cyt",
        source,
    })
    .expect_err("invalid attribute syntax must suppress C output");
    assert!(
        failure
            .diagnostics
            .iter()
            .any(|d| d.span == span && d.message.contains(message)),
        "{source}: {:?}",
        failure.diagnostics
    );
}

#[test]
fn export_attribute_parses_a_normal_function_body() {
    let mut parser = Parser::new(Lexer::new(
        "#[export] fn public_value() -> i32 { return 7; }".to_string(),
    ));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    assert_eq!(program.functions.len(), 1);
    assert_eq!(program.functions[0].name.value, "public_value");
    assert_eq!(program.functions[0].body.statements.len(), 1);
    assert_eq!(program.functions[0].export, Some(Span::new(0, 9)));
    assert_eq!(program.functions[0].token.span, Span::new(10, 12));
    assert_eq!(program.functions[0].name.token.span, Span::new(13, 25));
}

#[test]
fn export_is_contextual_and_hash_is_a_positioned_token() {
    let mut lexer = Lexer::new(" # export".to_string());
    let hash = lexer.next_token();
    assert_eq!(hash.token_type, TokenType::Hash);
    assert_eq!(hash.literal, "#");
    assert_eq!(hash.span, Span::new(1, 2));
    assert_eq!(
        lexer.next_token().token_type,
        TokenType::Ident("export".into())
    );

    let source =
        "fn export(export: i32) -> i32 { return export; } fn caller() -> i32 { return export(7); }";
    let (program, diagnostics) = parse(source);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert!(program.functions.iter().all(|f| f.export.is_none()));
    assert!(
        compile(CompileInput {
            source_name: "identifier.cyt",
            source
        })
        .is_ok()
    );
}

#[test]
fn explicit_and_omitted_unit_exports_keep_normal_bodies() {
    let source = "/* prefix */ #[ /* name */ export /* end */ ] fn implicit() {}\n#[export] fn explicit() -> Unit { let value = 1; }\nfn ordinary() {}";
    let (program, diagnostics) = parse(source);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let start = source.find('#').unwrap();
    let end = source.find(']').unwrap() + 1;
    assert_eq!(program.functions[0].export, Some(Span::new(start, end)));
    assert!(program.functions[0].return_type.is_none());
    assert!(program.functions[1].return_type.is_some());
    assert_eq!(program.functions[1].body.statements.len(), 1);
    assert!(program.functions[2].export.is_none());
    assert!(
        compile(CompileInput {
            source_name: "unit.cyt",
            source
        })
        .is_ok()
    );
}

#[test]
fn malformed_attributes_report_the_offending_token_and_recover() {
    for (prefix, offending, message) in [
        ("# export", "export", "expected `[`"),
        ("#[]", "]", "an attribute name"),
        ("#[export() ]", "(", "expected `]`"),
        ("#[export(1)]", "(", "expected `]`"),
        ("#[export = 1]", "=", "expected `]`"),
        ("#[export,]", ",", "expected `]`"),
        ("#[export", "fn", "expected `]`"),
        ("#[", "fn", "an attribute name"),
        ("#", "fn", "expected `[`"),
        ("#[unknown]", "unknown", "unsupported attribute"),
        ("#[export] #[unknown]", "unknown", "unsupported attribute"),
        ("#[export] #[export(1)]", "(", "expected `]`"),
    ] {
        let source = format!(
            "{prefix}\nfn recovered() {{}}\nextern \"C\" fn external();\nstruct Later {{ value: i32 }}"
        );
        let start = source.find(offending).unwrap();
        rejected(&source, Span::new(start, start + offending.len()), message);
        let (program, _) = parse(&source);
        assert_eq!(program.functions.len(), 1, "{source}");
        assert_eq!(program.functions[0].name.value, "recovered");
        assert!(program.functions[0].export.is_none(), "{source}");
        assert_eq!(program.extern_functions.len(), 1, "{source}");
        assert_eq!(program.structs.len(), 1, "{source}");
    }
}

#[test]
fn missing_attribute_parts_and_targets_use_exact_spans() {
    for (source, span, message) in [
        ("#", Span::new(1, 1), "expected `[`"),
        ("#[", Span::new(2, 2), "an attribute name"),
        ("#[export", Span::new(8, 8), "expected `]`"),
        ("#[export]", Span::new(0, 1), "only allowed before"),
        ("#[export fn later() {}", Span::new(9, 11), "expected `]`"),
    ] {
        rejected(source, span, message);
    }
}

#[test]
fn duplicate_attributes_are_rejected_at_each_extra_hash() {
    let source = "#[export] #[export] #[export] fn invalid() {}\n#[export] fn recovered() {}";
    let (program, diagnostics) = parse(source);
    assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    for (diagnostic, start) in diagnostics.iter().zip([10, 20]) {
        assert_eq!(diagnostic.span, Span::new(start, start + 1));
        assert!(diagnostic.message.contains("duplicate"));
        rejected(source, diagnostic.span, "duplicate");
    }
    assert_eq!(program.functions.len(), 2);
    assert!(program.functions[0].export.is_none());
    assert!(program.functions[1].export.is_some());
}

#[test]
fn invalid_attribute_targets_report_attribute_start_and_recover() {
    for prefix in [
        "#[export] extern \"C\" fn external();",
        "#[export] struct Record { value: i32 }",
        "#[export] let value = 1;",
        "#[export] return;",
        "#[export] 1;",
        "struct Record { #[export] value: i32 }",
        "struct Record { value: #[export] i32 }",
        "fn invalid(value: #[export] i32) {}",
        "fn invalid() { #[export] let value = 1; }",
        "fn invalid() { #[export] return; }",
        "fn invalid() { let value = #[export] 1; }",
        "fn invalid() { return #[export] 1; }",
        "fn invalid() { #[export] fn nested() {} }",
    ] {
        let source = format!("{prefix}\n#[export] fn recovered() {{}}");
        let start = source.find('#').unwrap();
        rejected(&source, Span::new(start, start + 1), "");
        let (program, _) = parse(&source);
        let recovered = program
            .functions
            .iter()
            .find(|f| f.name.value == "recovered")
            .expect(&source);
        assert!(recovered.export.is_some(), "{source}");
    }
}

#[test]
fn damaged_attributes_and_bodies_preserve_later_attributed_declarations() {
    for prefix in [
        "#[export",
        "#[",
        "#",
        "#[unknown]",
        "#[export] fn broken() { let value = 1;",
        "fn broken() { let value = 1;",
        "#[export] fn broken() { let = 1; }",
        "#[export] fn broken( {",
        "#[export] fn () {}",
        "#[export] fn broken() -> {",
        "# # #",
    ] {
        let source = format!(
            "{prefix}\n#[export] fn recovered() {{}}\nfn later() {{ let = 2; }}\nfn final_function() {{}}"
        );
        let (program, diagnostics) = parse(&source);
        assert!(!diagnostics.is_empty(), "{source}");
        let recovered = program
            .functions
            .iter()
            .find(|f| f.name.value == "recovered")
            .expect(&source);
        let start = source.find("#[export] fn recovered").unwrap();
        assert!(
            diagnostics.iter().any(|d| d.span.start <= start),
            "{source}: {diagnostics:?}"
        );
        assert_eq!(
            recovered.export,
            Some(Span::new(start, start + 9)),
            "{source}"
        );
        assert!(
            program
                .functions
                .iter()
                .any(|f| f.name.value == "final_function"),
            "{source}"
        );
        let later_error = source.rfind("= 2").unwrap();
        rejected(
            &source,
            Span::new(later_error, later_error + 1),
            "a variable name",
        );
    }
}

#[test]
fn unsupported_attribute_names_are_reported_in_nested_positions() {
    for prefix in [
        "struct Record { #[unknown] value: i32 }",
        "struct Record { value: #[unknown] i32 }",
        "fn invalid(value: #[unknown] i32) {}",
        "fn invalid() { #[unknown] let value = 1; }",
        "fn invalid() { let value = #[unknown] 1; }",
        "fn invalid() { return #[unknown] 1; }",
    ] {
        let source = format!("{prefix}\nfn recovered() {{}}");
        let start = source.find("unknown").unwrap();
        rejected(
            &source,
            Span::new(start, start + 7),
            "unsupported attribute",
        );
        let (program, _) = parse(&source);
        assert!(
            program
                .functions
                .iter()
                .any(|f| f.name.value == "recovered"),
            "{source}"
        );
    }
}

#[test]
fn misplaced_parameter_attributes_report_the_whole_attribute_and_recover() {
    for attribute in ["#[export]", "#[move]", "#[repr(C)]", "#[unknown]"] {
        let source = format!(
            "fn invalid({attribute} value: i32, later: i32) {{}}\n#[export] fn recovered() {{}}"
        );
        let start = source.find(attribute).unwrap();
        let span = Span::new(start, start + attribute.len());
        let message = "parameter attributes are only allowed in `extern \"C\"` function declarations, and `#[length_of]` also in `#[export]` functions";
        rejected(&source, span, message);
        let (program, diagnostics) = parse(&source);
        assert_eq!(diagnostics, vec![Diagnostic::new(message, span)]);
        assert_eq!(program.functions[0].params.len(), 2);
        assert_eq!(program.functions[1].name.value, "recovered");
        assert!(program.functions[1].export.is_some());
    }
}

#[test]
fn lexical_errors_in_attributes_are_reported_once() {
    for prefix in ["#@", "#[@]", "#[export @]", "#[export] fn @() {}"] {
        let source = format!("{prefix}\n#[export] fn recovered() {{}}");
        let (program, diagnostics) = parse(&source);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        let start = source.find('@').unwrap();
        assert_eq!(diagnostics[0].span, Span::new(start, start + 1));
        assert!(diagnostics[0].message.contains("unknown character"));
        assert_eq!(program.functions.len(), 1, "{source}");
        assert_eq!(program.functions[0].name.value, "recovered");
        assert!(program.functions[0].export.is_some());
        rejected(&source, Span::new(start, start + 1), "unknown character");
    }
}

#[test]
fn an_attributed_function_header_error_is_reported_once() {
    for (prefix, offending) in [
        ("#[export] fn 1() {}", "1"),
        ("#[export] fn () {}", "("),
        ("#[export] fn", "fn recovered"),
    ] {
        let source = format!("{prefix}\nfn recovered() {{}}");
        let (program, diagnostics) = parse(&source);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        let start = source.find(offending).unwrap();
        let end = start + if offending == "fn recovered" { 2 } else { 1 };
        assert_eq!(diagnostics[0].span, Span::new(start, end));
        assert_eq!(program.functions.len(), 1, "{source}");
        assert_eq!(program.functions[0].name.value, "recovered");
        assert!(program.functions[0].export.is_none());
    }
}

#[test]
fn bare_hash_is_syntax_instead_of_an_unknown_character() {
    for source in ["#", "fn invalid() { #; }"] {
        let (_, diagnostics) = parse(source);
        assert!(!diagnostics.is_empty());
        assert!(
            diagnostics
                .iter()
                .all(|d| !d.message.contains("unknown character"))
        );
        assert!(
            compile(CompileInput {
                source_name: "hash.cyt",
                source
            })
            .is_err()
        );
    }
}

fn contract_rejected(source: &str, span: Span, message: &str) {
    let diagnostics = match compile(CompileInput {
        source_name: "export-contract.cyt",
        source,
    }) {
        Ok(_) => panic!("invalid public contract was accepted: {source}"),
        Err(failure) => failure.diagnostics,
    };
    assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
    assert_eq!(diagnostics[0].span, span, "{source}: {diagnostics:?}");
    assert!(
        diagnostics[0].message.contains(message),
        "{source}: {diagnostics:?}"
    );
}

fn contract_span(source: &str, text: &str) -> Span {
    let start = source.rfind(text).expect("fixture contains the location");
    Span::new(start, start + text.len())
}

#[test]
fn exported_signatures_accept_every_scalar_and_unit_return() {
    for ty in [
        "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "f32", "f64", "bool",
    ] {
        let source =
            format!("#[export] fn public_identity(value: {ty}) -> {ty} {{ return value; }}");
        assert!(
            compile(CompileInput {
                source_name: "scalar.cyt",
                source: &source
            })
            .is_ok(),
            "{source}"
        );
    }
    let source = "#[export] fn public_implicit() {} #[export] fn public_explicit() -> Unit {}";
    assert!(
        compile(CompileInput {
            source_name: "unit.cyt",
            source
        })
        .is_ok()
    );
}

#[test]
fn exported_signatures_reject_non_abi_types_at_the_annotation() {
    for ty in ["Unit", "str", "[i32; 2]", "Record"] {
        let source =
            format!("struct Record {{ value: i32 }} #[export] fn public_bad(value: {ty}) {{}}");
        contract_rejected(&source, contract_span(&source, ty), "");
    }
    for (ty, value) in [
        ("str", "\"text\""),
        ("[i32; 2]", "[1, 2]"),
        ("Record", "Record { value: 1 }"),
    ] {
        let source = format!(
            "struct Record {{ value: i32 }} #[export] fn public_bad() -> {ty} {{ return {value}; }}"
        );
        let start = source.find("-> ").unwrap() + 3;
        contract_rejected(
            &source,
            Span::new(start, start + ty.len()),
            "exported function types",
        );
    }
}

#[test]
fn exported_main_is_rejected_at_the_name() {
    let source = "#[export] fn main() -> i32 { return 0; }";
    contract_rejected(source, contract_span(source, "main"), "application entry");
}

#[test]
fn exported_contract_errors_preserve_later_independent_diagnostics() {
    let source = "#[export] fn main() {} fn later() { missing; } #[export] fn public_bad(value: str) {} fn final_function() {}";
    let failure = compile(CompileInput {
        source_name: "recovery.cyt",
        source,
    })
    .expect_err("invalid public contracts and later semantic errors must suppress C output");
    assert_eq!(failure.diagnostics.len(), 3, "{:?}", failure.diagnostics);
    let spans: Vec<_> = failure.diagnostics.iter().map(|d| d.span).collect();
    assert_eq!(
        spans,
        ["main", "missing", "str"].map(|text| contract_span(source, text))
    );
}

#[test]
fn exported_parameters_keep_mutable_variadic_and_duplicate_rejections() {
    for (source, location, message) in [
        (
            "#[export] fn public_bad(mut value: i32) {}",
            "mut",
            "mutable parameter",
        ),
        (
            "#[export] fn public_bad(value: i32, ...) {}",
            ".",
            "parameter name",
        ),
        (
            "#[export] fn public_bad(value: i32, value: i32) {}",
            "value",
            "duplicate parameter",
        ),
    ] {
        // Variadic syntax is rejected at the first dot by the existing parser.
        let span = if location == "." {
            let start = source.find('.').unwrap();
            Span::new(start, start + 1)
        } else {
            contract_span(source, location)
        };
        rejected(source, span, message);
    }
}

#[test]
fn exported_names_reject_reserved_non_ascii_and_overlong_symbols() {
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
        "aé",
        "abcdefghijklmnopqrstuvwxyzabcdef",
    ] {
        let source = format!("#[export] fn {name}() {{}}");
        contract_rejected(&source, contract_span(&source, name), "");
    }
    for name in [
        "C",
        "c_1",
        "abcdefghijklmnopqrstuvwxyzabcde",
        "cytlus_checked_add_i32",
    ] {
        let source = format!("#[export] fn {name}() {{}}");
        let generated = compile(CompileInput {
            source_name: "symbol.cyt",
            source: &source,
        })
        .unwrap();
        assert!(
            generated.contains(&format!("void {name}(void)")),
            "{generated}"
        );
    }
}

#[test]
fn exports_keep_the_existing_global_declaration_namespace() {
    for source in [
        "#[export] fn same() {} #[export] fn same() {}",
        "#[export] fn same() {} fn same() {}",
        "fn same() {} #[export] fn same() {}",
        "#[export] fn same() {} extern \"C\" fn same();",
        "extern \"C\" fn same(); #[export] fn same() {}",
        "#[export] fn same() {} struct same {}",
        "struct same {} #[export] fn same() {}",
    ] {
        let start = if source.contains("extern") {
            source.find("extern").unwrap() + "extern \"C\" fn ".len()
        } else if source.contains("struct") {
            source.find("fn same").unwrap() + 3
        } else {
            source.rfind("same").unwrap()
        };
        let message = if source.contains("struct") {
            "conflicts with struct"
        } else {
            "duplicate function"
        };
        contract_rejected(source, Span::new(start, start + 4), message);
    }
}

#[test]
fn exported_significant_name_collisions_are_order_independent() {
    let name = "abcdefghijklmnopqrstuvwxyzabcde";
    for exported_first in [false, true] {
        let exported = format!("#[export] fn {name}() {{}}");
        let ordinary = format!("fn {name}_more() {{}}");
        let source = if exported_first {
            format!("{exported}\n{ordinary}")
        } else {
            format!("{ordinary}\n{exported}")
        };
        let start = source.find("#[export] fn ").unwrap() + "#[export] fn ".len();
        contract_rejected(&source, Span::new(start, start + 31), "exported function");
    }
}

#[test]
fn fixed_import_and_export_names_coexist_with_short_prefixes() {
    for declarations in [
        "#[export] fn c_short() {} extern \"C\" fn c_short_more(); fn c_short_more_again() {}",
        "extern \"C\" fn c_short(); #[export] fn c_short_more() {} fn c_short_more_again() {}",
        "#[export] fn abcdefghijklmnopqrstuvwxyzabcde() {} fn abcdefghijklmnopqrstuvwxyzabcdZ_more() {}",
    ] {
        let generated = compile(CompileInput {
            source_name: "names.cyt",
            source: declarations,
        })
        .unwrap();
        assert!(
            generated.contains("void c_short(void)")
                || generated.contains("void abcdefghijklmnopqrstuvwxyzabcde(void)")
        );
    }
    let name = "abcdefghijklmnopqrstuvwxyzabcde";
    let ordinary = format!("fn {name}_more() {{}}");
    for (declaration, other) in [
        (
            format!("#[export] fn {name}() {{}}"),
            "extern \"C\" fn c_other();",
        ),
        (
            format!("extern \"C\" fn {name}();"),
            "#[export] fn c_other() {}",
        ),
    ] {
        for source in [
            format!("{declaration}\n{ordinary}\n{other}"),
            format!("{ordinary}\n{declaration}\n{other}"),
        ] {
            let start = source.find(&declaration).unwrap() + declaration.find(name).unwrap();
            contract_rejected(&source, Span::new(start, start + 31), "first 31 characters");
        }
    }
}

#[test]
fn exported_abi_restrictions_do_not_reach_body_local_types() {
    let source = r#"
struct Record { value: f32 }
#[export] fn public_locals(value: i32) -> i32 {
    let float_value: f32 = 1.5;
    let double_value: f64 = 2.5;
    let text: str = "local";
    let array: [i32; 2] = [1, 2];
    let record: Record = Record { value: float_value };
    return value;
}
"#;
    compile(CompileInput {
        source_name: "locals.cyt",
        source,
    })
    .expect("public ABI restrictions apply only to signatures");
}

/// Removes the `static` that internal linkage adds to the named functions, so a function that
/// is exported in one source and merely called from a root in the other emits identically.
fn without_linkage_of(c: &str, names: &[&str]) -> String {
    c.split('\n')
        .map(|line| match line.strip_prefix("static ") {
            Some(rest) if names.iter().any(|name| rest.contains(&format!(" {name}("))) => rest,
            _ => line,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn fixed_names_bound_export_only_and_mixed_programs() {
    for external in ["", "extern \"C\" fn c_other();"] {
        let source = format!(
            r#"
#[export] fn cytlus___abcdefghijklmnopqrst_0() {{}}
{external}
fn cytlus___abcdefghijklmnopqrst_1_more() {{}}
fn main() -> i32 {{
    cytlus___abcdefghijklmnopqrst_1_more();
    let value: i64 = 1;
    let narrowed = value as i8;
    let __abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz = 1;
    return __abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz + narrowed as i32;
}}
"#
        );
        let generated = compile(CompileInput {
            source_name: "fixed-names.cyt",
            source: &source,
        })
        .unwrap();
        assert!(generated.contains("void cytlus___abcdefghijklmnopqrst_0(void)"));
        assert!(generated.contains("void cytlus___abcdefghijklmnopqrst_1_more(void)"));
        for name in generated
            .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
            .filter(|name| name.starts_with("cytlus_"))
        {
            if name != "cytlus___abcdefghijklmnopqrst_1_more" {
                assert!(name.len() <= 31, "{name}:\n{generated}");
            }
        }
        assert!(
            generated.contains("i32 cytlus___abcdefghijklmnopqrst_2 = 1;"),
            "{generated}"
        );
    }
}

#[test]
fn fixed_names_exports_reserve_helper_remap_and_temp_symbols() {
    let generated = compile(CompileInput {
        source_name: "fixed-names.cyt",
        source: r#"
#[export] fn cytlus_checked_add_i32(value: i32) -> i32 { return value; }
#[export] fn cytlus_abs(value: i32) -> i32 { return value; }
#[export] fn cytlus_temp0() {}
fn abs(value: i32) -> i32 { return value + 1; }
fn main() -> i32 { return cytlus_abs(abs(cytlus_checked_add_i32(1))); }
"#,
    })
    .unwrap();
    for text in [
        "i32 cytlus_checked_add_i32(i32 value)",
        "i32 cytlus_abs(i32 value)",
        "void cytlus_temp0(void)",
        "i32 cytlus_abs_0(i32 value)",
        "cytlus_checked_add_i32_0(",
        "i32 cytlus_temp0_0;",
    ] {
        assert!(generated.contains(text), "missing {text}:\n{generated}");
    }
}

#[test]
fn fixed_names_plain_programs_keep_legacy_internal_aliases() {
    let generated = compile(CompileInput {
        source_name: "legacy-names.cyt",
        source: r#"
fn cytlus___abcdefghijklmnopqrst_1_more() {}
fn main() -> i32 {
    cytlus___abcdefghijklmnopqrst_1_more();
    let __abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz = 1;
    return __abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz;
}
"#,
    })
    .unwrap();
    assert!(generated.contains("void cytlus___abcdefghijklmnopqrst_1_more(void)"));
    assert!(
        generated
            .contains("i32 cytlus___abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz = 1;"),
        "{generated}"
    );
}

#[test]
fn exported_c_signatures_keep_scalar_abi_prototypes_and_definitions_without_a_main() {
    let mut source = String::new();
    for ty in ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "bool"] {
        source.push_str(&format!(
            "#[export] fn public_{ty}(value: {ty}) -> {ty} {{ return value; }}\n"
        ));
    }
    source.push_str(
        "#[export] fn explicit_unit() -> Unit {}\n\
         #[export] fn implicit_unit() {}\n\
         #[export] fn zero_args() -> i32 { return 7; }\n\
         fn unused_ordinary() -> i32 { return 9; }",
    );
    let generated = compile(CompileInput {
        source_name: "abi-emission.cyt",
        source: &source,
    })
    .expect("C generation needs neither a Cytlus main nor a C caller");

    for (ty, c_type) in [
        ("i8", "int8_t"),
        ("i16", "int16_t"),
        ("i32", "int32_t"),
        ("i64", "int64_t"),
        ("u8", "uint8_t"),
        ("u16", "uint16_t"),
        ("u32", "uint32_t"),
        ("u64", "uint64_t"),
    ] {
        assert!(generated.contains(&format!("typedef {c_type} {ty};")));
    }
    assert!(generated.contains("#include <stdbool.h>"));
    for signature in [
        "i8 public_i8(i8 value)",
        "i16 public_i16(i16 value)",
        "i32 public_i32(i32 value)",
        "i64 public_i64(i64 value)",
        "u8 public_u8(u8 value)",
        "u16 public_u16(u16 value)",
        "u32 public_u32(u32 value)",
        "u64 public_u64(u64 value)",
        "bool public_bool(bool value)",
        "void explicit_unit(void)",
        "void implicit_unit(void)",
        "i32 zero_args(void)",
    ] {
        assert!(
            generated
                .lines()
                .any(|line| line == format!("{signature};")),
            "missing external prototype {signature}:\n{generated}"
        );
        assert!(
            generated
                .lines()
                .any(|line| line == format!("{signature} {{")),
            "missing external definition {signature}:\n{generated}"
        );
    }
    // Not exported, not `main` and not called from either: no longer part of the output.
    assert!(!generated.contains("unused_ordinary"), "{generated}");
}

#[test]
fn exports_share_normal_forward_recursive_and_extern_call_emission() {
    let source = r#"
extern "C" fn c_value(value: i32) -> i32;
fn before() -> i32 { return public_entry(255); }
#[export] fn public_entry(value: u8) -> i32 {
    let mut result: i32 = ordinary(value);
    if true { let mut result: i32 = 1; result = result + 1; }
    result = result + direct(2);
    if even(4) { result = c_value(result); }
    return result;
}
fn ordinary(value: u8) -> i32 { return public_leaf(value as i32); }
#[export] fn public_leaf(value: i32) -> i32 { return value; }
#[export] fn direct(value: i32) -> i32 {
    if value == 0 { return 0; }
    return direct(value - 1);
}
#[export] fn even(value: i32) -> bool {
    if value == 0 { return true; }
    return odd(value - 1);
}
fn odd(value: i32) -> bool {
    if value == 0 { return false; }
    return even(value - 1);
}
fn after() -> i32 { return public_entry(255); }
"#;
    let root = "#[export] fn root() -> i32 { return before() + after(); }";
    let public_c = compile(CompileInput {
        source_name: "calls.cyt",
        source: &format!("{source}{root}"),
    })
    .expect("public calls use normal expected literals, forward lookup and recursion");
    // Only `root` is a root once the attributes are gone, so the rest becomes static.
    let ordinary_c = compile(CompileInput {
        source_name: "calls.cyt",
        source: &format!("{}{root}", source.replace("#[export] ", "")),
    })
    .unwrap();
    assert_eq!(
        public_c,
        without_linkage_of(
            &ordinary_c,
            &["public_entry", "public_leaf", "direct", "even"]
        )
    );
    assert!(public_c.contains("extern i32 c_value(i32 value);"));
}

#[test]
fn exported_calls_can_initialize_inferred_unit_bindings() {
    let source = "fn target() {} fn caller() { let value = target(); }";
    for input in [source, &source.replace("fn ", "#[export] fn ")] {
        compile(CompileInput {
            source_name: "unit-binding.cyt",
            source: input,
        })
        .unwrap();
    }
}

#[test]
fn exported_bodies_and_calls_keep_normal_diagnostics_and_locations() {
    for (source, expected_message) in [
        (
            "fn target() -> i32 { return missing; }",
            "undefined variable",
        ),
        (
            "fn target() -> i32 { return true; }",
            "expected `i32`, found `bool`",
        ),
        ("fn target() { return 1; }", "expected `Unit`, found `i32`"),
        (
            "fn target(value: bool) -> i32 { if value { return 1; } }",
            "does not return a value on every path",
        ),
        (
            "fn target() { let value = 1; value = 2; }",
            "immutable variable",
        ),
        (
            "fn target(value: i32) { value = 2; }",
            "parameters are immutable",
        ),
        (
            "fn target(value: i32) -> i32 { return value; } fn caller() -> i32 { return target(); }",
            "argument",
        ),
        (
            "fn target(value: i32) -> i32 { return value; } fn caller() -> i32 { return target(true); }",
            "expected `i32`, found `bool`",
        ),
        (
            "fn target(value: u8) -> u8 { return value; } fn caller() -> u8 { return target(256); }",
            "does not fit in `u8`",
        ),
        (
            "fn target() -> i32 { return 1; } fn caller() -> bool { return target(); }",
            "expected `bool`, found `i32`",
        ),
        (
            "fn target() {} fn caller() { let value: i32 = target(); }",
            "expected `i32`, found `Unit`",
        ),
        (
            "fn target() -> i32 { return 1; } fn caller() -> i32 { let target = 1; return target(); }",
            "not a function",
        ),
        (
            "fn target() -> i32 { return 1; } fn caller(target: i32) -> i32 { return target(); }",
            "not a function",
        ),
    ] {
        let public = source.replace("fn ", "#[export] fn ");
        let diagnostics = |input: &str| {
            compile(CompileInput {
                source_name: "same-errors.cyt",
                source: input,
            })
            .expect_err("invalid bodies and calls must suppress C output")
            .diagnostics
            .into_iter()
            .map(|d| (d.message, input[d.span.start..d.span.end].to_string()))
            .collect::<Vec<_>>()
        };
        let ordinary_errors = diagnostics(source);
        assert!(
            ordinary_errors
                .iter()
                .any(|(message, _)| message.contains(expected_message)),
            "{source}: {ordinary_errors:?}"
        );
        assert_eq!(diagnostics(&public), ordinary_errors, "{source}");
    }
}

#[test]
fn exports_can_use_non_abi_ordinary_signatures_and_local_values() {
    let source = r#"
struct Record { value: i32 }
fn make_record(value: i32) -> Record { return Record { value: value }; }
fn make_array(value: i32) -> [i32; 2] { return [value, value]; }
fn float_identity(value: f32) -> f32 { return value; }
fn double_identity(value: f64) -> f64 { return value; }
fn text_identity(value: str) -> str { return value; }
#[export] fn public_locals(value: i32) -> i32 {
    let record = make_record(value);
    let array = make_array(record.value);
    let float_value: f32 = float_identity(1.5);
    let double_value: f64 = double_identity(2.5);
    let text: str = text_identity("local");
    return array[0];
}
"#;
    let root = "#[export] fn root() -> i32 { return public_locals(1); }";
    let public_c = compile(CompileInput {
        source_name: "ordinary-types.cyt",
        source: &format!("{source}{root}"),
    })
    .expect("public ABI restrictions do not constrain ordinary callees or local values");
    let ordinary_c = compile(CompileInput {
        source_name: "ordinary-types.cyt",
        source: &format!("{}{root}", source.replace("#[export] ", "")),
    })
    .unwrap();
    assert_eq!(
        public_c,
        without_linkage_of(&ordinary_c, &["public_locals"])
    );
}
