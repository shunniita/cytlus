use cytlus::ast::Program;
use cytlus::diagnostic::{Diagnostic, Span};
use cytlus::lexer::Lexer;
use cytlus::parser::Parser;
use cytlus::{CompileInput, compile};

fn parse(source: &str) -> (Program, Vec<Diagnostic>) {
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    (program, parser.diagnostics)
}

#[test]
fn repr_c_struct_is_accepted_and_records_the_attribute_span() {
    let source = "#[repr(C)] struct P { x: i32 }";
    let (program, diagnostics) = parse(source);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(program.structs.len(), 1);
    assert_eq!(program.structs[0].repr_c, Some(Span::new(0, 10)));
    assert_eq!(program.structs[0].token.span, Span::new(11, 17));
    assert!(
        compile(CompileInput {
            source_name: "repr.cyt",
            source
        })
        .is_ok()
    );
}

fn assert_no_c_output(source: &str) {
    assert!(
        compile(CompileInput {
            source_name: "repr.cyt",
            source
        })
        .is_err(),
        "{source}"
    );
}

fn names<T>(items: &[T], name: impl Fn(&T) -> &str) -> Vec<String> {
    items.iter().map(|i| name(i).to_string()).collect()
}

#[test]
fn malformed_repr_arguments_report_the_offending_token_once_and_recover() {
    for (prefix, offending, message) in [
        ("#[repr]", "]", "expected `(`"),
        ("#[repr()]", ")", "expected `C`"),
        ("#[repr(D)]", "D", "expected `C`"),
        ("#[repr(C, packed)]", ",", "expected `)`"),
        ("#[repr(C,)]", ",", "expected `)`"),
        ("#[repr(\"C\")]", "\"C\"", "expected `C`"),
        ("#[repr = C]", "=", "expected `(`"),
        ("#[repr(C)", "fn", "expected `]`"),
        ("#[repr(C", "fn", "expected `)`"),
        ("#[repr(", "fn", "expected `C`"),
        ("#[repr", "fn", "expected `(`"),
        ("#[packed]", "packed", "unsupported attribute"),
        ("#[repr(C)] #[packed]", "packed", "unsupported attribute"),
    ] {
        let source = format!(
            "{prefix}\nfn recovered() {{}}\nextern \"C\" fn external();\nstruct Later {{ value: i32 }}"
        );
        let (program, diagnostics) = parse(&source);
        let start = source.find(offending).unwrap();
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        assert_eq!(
            diagnostics[0].span,
            Span::new(start, start + offending.len())
        );
        assert!(
            diagnostics[0].message.contains(message),
            "{source}: {diagnostics:?}"
        );
        assert_eq!(names(&program.functions, |f| &f.name.value), ["recovered"]);
        assert_eq!(program.extern_functions.len(), 1, "{source}");
        assert_eq!(names(&program.structs, |s| &s.name.value), ["Later"]);
        assert!(program.structs[0].repr_c.is_none(), "{source}");
        assert_no_c_output(&source);
    }
}

#[test]
fn repeated_repr_c_is_reported_at_each_extra_hash_without_a_target_check() {
    let source =
        "#[repr(C)] #[repr(C)] #[repr(C)] fn invalid() {}\n#[repr(C)] struct Recovered { x: i32 }";
    let (program, diagnostics) = parse(source);
    assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    for (diagnostic, start) in diagnostics.iter().zip([11, 22]) {
        assert_eq!(diagnostic.span, Span::new(start, start + 1));
        assert_eq!(diagnostic.message, "duplicate `#[repr(C)]` attribute");
    }
    assert_eq!(names(&program.functions, |f| &f.name.value), ["invalid"]);
    assert_eq!(program.structs.len(), 1);
    assert!(program.structs[0].repr_c.is_some());
    assert_no_c_output(source);
}

#[test]
fn a_broken_attributed_struct_name_is_reported_once() {
    let source = "#[repr(C)] struct 1 {}\nstruct Later { x: i32 }";
    let (program, diagnostics) = parse(source);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].span, Span::new(18, 19));
    assert_eq!(names(&program.structs, |s| &s.name.value), ["Later"]);
    assert!(program.structs[0].repr_c.is_none());
    assert_no_c_output(source);
}

#[test]
fn repr_c_on_a_non_struct_target_reports_the_attribute_start() {
    for (prefix, hash) in [
        ("#[repr(C)] fn target() {}", 0),
        ("#[repr(C)] extern \"C\" fn external();", 0),
        ("struct R { #[repr(C)] x: i32 }", 11),
        ("struct R { x: #[repr(C)] i32 }", 14),
        ("fn f() { #[repr(C)] let x = 1; }", 9),
        ("fn f() { let x = #[repr(C)] 1; }", 17),
        ("fn f() { #[repr(C)] struct N {} }", 9),
    ] {
        let source = format!("{prefix}\n#[repr(C)] struct Recovered {{ x: i32 }}");
        let (program, diagnostics) = parse(&source);
        assert!(
            diagnostics
                .iter()
                .any(|d| d.span == Span::new(hash, hash + 1)),
            "{source}: {diagnostics:?}"
        );
        let recovered = program
            .structs
            .iter()
            .find(|s| s.name.value == "Recovered")
            .expect(&source);
        assert!(recovered.repr_c.is_some(), "{source}");
        assert_no_c_output(&source);
    }
    let (program, diagnostics) = parse("#[repr(C)]");
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].span, Span::new(0, 1));
    assert!(program.structs.is_empty());
    let (_, diagnostics) = parse("#[repr(C)] fn target() {}");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].message,
        "`#[repr(C)]` is only allowed before a top-level struct definition"
    );
    let (_, diagnostics) = parse("#[export] struct S { x: i32 }");
    assert_eq!(
        diagnostics[0].message,
        "`#[export]` is only allowed before a top-level function definition"
    );
}

#[test]
fn mixed_attributes_report_the_first_unfit_attribute_once() {
    for (source, hash, function) in [
        ("#[export] #[repr(C)] fn f() {}", 10, true),
        ("#[repr(C)] #[export] fn f() {}", 0, true),
        ("#[repr(C)] #[export] struct S { x: i32 }", 11, false),
        ("#[export] #[repr(C)] struct S { x: i32 }", 0, false),
    ] {
        let (program, diagnostics) = parse(source);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        assert_eq!(diagnostics[0].span, Span::new(hash, hash + 1), "{source}");
        assert_eq!(
            program.functions.len() + program.structs.len(),
            1,
            "{source}"
        );
        if function {
            assert!(program.functions[0].export.is_none());
        } else {
            assert!(program.structs[0].repr_c.is_none());
        }
        assert_no_c_output(source);
    }
}

#[test]
fn repr_and_c_outside_attributes_stay_ordinary_identifiers() {
    let source = "struct Box { repr: i32 }\nfn repr(C: i32) -> i32 { return C; }
fn main() -> i32 { return repr(1); }";
    let (program, diagnostics) = parse(source);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert!(program.structs[0].repr_c.is_none());
    assert!(
        compile(CompileInput {
            source_name: "ident.cyt",
            source
        })
        .is_ok()
    );
}

fn diagnostics_of(source: &str) -> Vec<Diagnostic> {
    match compile(CompileInput {
        source_name: "repr.cyt",
        source,
    }) {
        Ok(_) => Vec::new(),
        Err(failure) => failure.diagnostics,
    }
}

fn c_of(source: &str) -> String {
    compile(CompileInput {
        source_name: "repr.cyt",
        source,
    })
    .unwrap_or_else(|failure| panic!("{source}: {:?}", failure.diagnostics))
}

fn span_of(source: &str, needle: &str) -> Span {
    let start = source.find(needle).expect(needle);
    Span::new(start, start + needle.len())
}

/// ちょうど1件の診断を返し、位置が `needle` の最初の出現であることを確認する。
fn only_at(source: &str, needle: &str) -> Diagnostic {
    let mut diagnostics = diagnostics_of(source);
    assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
    let diagnostic = diagnostics.remove(0);
    assert_eq!(diagnostic.span, span_of(source, needle), "{source}");
    diagnostic
}

const FIELD_TYPE_MESSAGE: &str = "`#[repr(C)]` struct fields must be fixed-width integers, f32, f64, bool or `#[repr(C)]` structs";

fn in_order(c: &str, parts: &[&str]) {
    let mut from = 0;
    for part in parts {
        let found = c[from..]
            .find(part)
            .unwrap_or_else(|| panic!("`{part}` missing after {from} in:\n{c}"));
        from += found + part.len();
    }
}

#[test]
fn all_scalar_fields_and_nested_repr_c_structs_are_accepted_in_order() {
    let source = "#[repr(C)] struct Outer { a: i8, b: i16, c: i32, d: i64, e: u8, f: u16, g: u32, h: u64, narrow: f32, wide: f64, flag: bool, inner: Inner }
#[repr(C)] struct Inner { z: u8 }
fn main() -> i32 { return 0; }";
    let c = c_of(source);
    in_order(&c, &["struct Inner", "} Inner;", "struct Outer"]);
    in_order(
        &c,
        &[
            "struct Outer",
            " a;",
            " b;",
            " c;",
            " d;",
            " e;",
            " f;",
            " g;",
            " h;",
            "f32 narrow;",
            "f64 wide;",
            " flag;",
            " inner;",
            "} Outer;",
        ],
    );
}

#[test]
fn a_function_like_macro_name_is_a_valid_field_name() {
    c_of("#[repr(C)] struct Math { log: i32 }\nfn main() -> i32 { return 0; }");
}

#[test]
fn unsupported_field_types_are_reported_at_the_type_annotation() {
    for ty in ["str", "[i32; 2]", "Normal"] {
        let source = format!(
            "struct Normal {{ x: i32 }}\n#[repr(C)] struct P {{ ok: i32, bad: {ty}, ok2: u8 }}"
        );
        let diagnostics = diagnostics_of(&source);
        let start = source.find(&format!("{ty}, ok2")).unwrap();
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        assert_eq!(diagnostics[0].span, Span::new(start, start + ty.len()));
        assert_eq!(diagnostics[0].message, FIELD_TYPE_MESSAGE, "{ty}");
    }
}

#[test]
fn unit_storage_is_not_a_c_compatible_field() {
    for ty in ["Unit", "[Unit; 2]"] {
        let source = format!("#[repr(C)] struct P {{ x: {ty} }}");
        assert_eq!(only_at(&source, ty).message, FIELD_TYPE_MESSAGE);
    }
}

#[test]
fn an_empty_repr_c_struct_is_reported_at_the_name() {
    let source = "#[repr(C)] struct Empty {}";
    let diagnostic = only_at(source, "Empty");
    assert!(
        diagnostic.message.contains("at least one field"),
        "{diagnostic:?}"
    );
}

#[test]
fn containment_cycles_are_left_to_the_struct_graph() {
    for source in [
        "#[repr(C)] struct A { a: A }",
        "#[repr(C)] struct A { b: B }\n#[repr(C)] struct B { a: A }",
    ] {
        let diagnostics = diagnostics_of(source);
        assert!(!diagnostics.is_empty(), "{source}");
        assert!(
            diagnostics.iter().all(|d| d.message != FIELD_TYPE_MESSAGE),
            "{source}: {diagnostics:?}"
        );
    }
}

#[test]
fn struct_name_length_boundary_is_31_characters() {
    let ok = "a".repeat(31);
    let long = "a".repeat(32);
    c_of(&format!(
        "#[repr(C)] struct {ok} {{ x: i32 }}\nfn main() -> i32 {{ return 0; }}"
    ));
    let source = format!("#[repr(C)] struct {long} {{ x: i32 }}");
    only_at(&source, &long);
}

#[test]
fn field_name_length_boundary_is_31_characters() {
    let ok = "b".repeat(31);
    let long = "b".repeat(32);
    c_of(&format!(
        "#[repr(C)] struct P {{ {ok}: i32 }}\nfn main() -> i32 {{ return 0; }}"
    ));
    let source = format!("#[repr(C)] struct P {{ {long}: i32 }}");
    only_at(&source, &long);
}

#[test]
fn non_ascii_and_underscore_leading_struct_names_are_rejected() {
    for name in ["Pé", "日本", "_P"] {
        let source = format!("#[repr(C)] struct {name} {{ x: i32 }}");
        only_at(&source, name);
    }
}

#[test]
fn non_ascii_field_names_are_rejected() {
    for name in ["é", "日本"] {
        let source = format!("#[repr(C)] struct P {{ {name}: i32 }}");
        only_at(&source, name);
    }
}

#[test]
fn renamed_and_reserved_struct_names_are_rejected_once() {
    for name in ["FILE", "int", "size_t"] {
        let source = format!("#[repr(C)] struct {name} {{ x: i32 }}");
        only_at(&source, name);
    }
}

#[test]
fn standard_macro_names_and_prefixes_are_rejected_for_struct_and_field_names() {
    for name in [
        "EDOM", "I", "INT_MAX", "errno", "EINVAL", "SIGFOO", "LC_FOO",
    ] {
        let source = format!("#[repr(C)] struct {name} {{ x: i32 }}");
        only_at(&source, name);
        let source = format!("#[repr(C)] struct P {{ {name}: i32 }}");
        only_at(&source, name);
    }
}

#[test]
fn a_member_name_the_existing_rules_reject_is_not_reported_twice() {
    // `int` は既存のfield名規則が拒否する。repr(C)の検査が重ねて報告しない。
    only_at("#[repr(C)] struct P { int: i32 }", "int");
}

#[test]
fn a_repr_c_struct_named_main_needs_a_free_name() {
    let source = "#[repr(C)] struct main { x: i32 }";
    let diagnostic = only_at(source, "main");
    assert!(
        diagnostic.message.contains("C `main` function"),
        "{diagnostic:?}"
    );

    for source in [
        "#[repr(C)] struct main { x: i32 }\nfn main() -> i32 { return 0; }",
        "fn main() -> i32 { return 0; }\n#[repr(C)] struct main { x: i32 }",
    ] {
        let diagnostics = diagnostics_of(source);
        assert!(!diagnostics.is_empty(), "{source}");
        assert!(
            diagnostics
                .iter()
                .all(|d| !d.message.contains("C `main` function")),
            "{source}: {diagnostics:?}"
        );
    }
}

#[test]
fn thirty_one_character_collisions_do_not_depend_on_declaration_order() {
    let base = "c".repeat(31);
    let longer = format!("{base}xyz");
    let repr = format!("#[repr(C)] struct {base} {{ x: i32 }}\n");
    for other in [
        format!("fn {longer}() {{}}\n"),
        format!("#[export] fn {longer}() {{}}\n"),
        format!("extern \"C\" fn {longer}();\n"),
        format!("struct {longer} {{ y: i32 }}\n"),
    ] {
        for source in [format!("{repr}{other}"), format!("{other}{repr}")] {
            let diagnostics = diagnostics_of(&source);
            let name = span_of(&source, &format!("{base} {{ x: i32 }}"));
            let name = Span::new(name.start, name.start + base.len());
            // export・externの名前は31文字以内の規則でも拒否されるので、その1件だけは別に許す。
            let collisions: Vec<_> = diagnostics
                .iter()
                .filter(|d| d.message.contains("first 31 characters"))
                .collect();
            assert_eq!(collisions.len(), 1, "{source}: {diagnostics:?}");
            assert_eq!(collisions[0].span, name, "{source}");
            let expected_total = if source.contains("#[export]") || source.contains("extern") {
                2
            } else {
                1
            };
            assert_eq!(
                diagnostics.len(),
                expected_total,
                "{source}: {diagnostics:?}"
            );
        }
    }
}

#[test]
fn a_shorter_name_that_is_only_a_prefix_is_not_a_collision() {
    let base = "d".repeat(31);
    let source = format!(
        "#[repr(C)] struct {base} {{ x: i32 }}\nfn {}() {{}}\nfn main() -> i32 {{ return 0; }}",
        &base[..10]
    );
    c_of(&source);
}

#[test]
fn identical_names_are_left_to_the_duplicate_rules() {
    let source = "#[repr(C)] struct P { x: i32 }\n#[repr(C)] struct P { y: i32 }";
    let diagnostics = diagnostics_of(source);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert!(diagnostics[0].message.contains("duplicate"));
}

#[test]
fn a_repr_c_struct_keeps_its_spelling_when_a_renamed_normal_struct_would_take_it() {
    let source = "struct FILE { x: i32 }
#[repr(C)] struct cytlus_FILE { y: i32 }
fn main() -> i32 { return 0; }";
    let c = c_of(source);
    assert_eq!(c.matches("struct cytlus_FILE {").count(), 1, "{c}");
    assert_eq!(c.matches("} cytlus_FILE;").count(), 1, "{c}");
    assert!(c.contains(" y;"), "{c}");
}

#[test]
fn normal_struct_behavior_is_unchanged() {
    let c = c_of("struct FILE { x: i32 }\nfn main() -> i32 { return 0; }");
    assert!(c.contains("} cytlus_FILE;"), "{c}");

    let compare = |attr: &str| {
        diagnostics_of(&format!(
            "{attr}struct Q {{ x: i32 }}\nfn main() -> i32 {{ let a: Q = Q {{ x: 1 }}; let b: Q = a; if (a == b) {{ return 1; }} return 0; }}"
        ))
        .len()
    };
    assert!(compare("") > 0);
    assert_eq!(compare("#[repr(C)] "), compare(""));

    let copy = |attr: &str| {
        diagnostics_of(&format!(
            "{attr}struct Q {{ x: i32 }}\nfn main() -> i32 {{ let a: Q = Q {{ x: 1 }}; let b: Q = a; return b.x; }}"
        ))
    };
    assert!(copy("").is_empty());
    assert!(copy("#[repr(C)] ").is_empty());
}

fn generate(source: &str) -> String {
    compile(CompileInput {
        source_name: "repr.cyt",
        source,
    })
    .unwrap_or_else(|failure| panic!("{source}: {failure:?}"))
}

#[test]
fn abi_functions_accept_repr_c_structs_by_value() {
    let source = "#[repr(C)] struct P { x: i32 }\nextern \"C\" fn f(p: P) -> P;\n#[export] fn g(p: P) -> P { return p; }";
    let c = generate(source);
    let definition = c.find("struct P {").expect("definition emitted");
    let prototype = c.find("extern P f(P p);").expect("extern prototype");
    assert!(definition < prototype, "{c}");
    assert!(c.contains("P g(P p) {"), "{c}");
}

#[test]
fn nested_repr_c_struct_passes_by_value_and_calls_compile() {
    let source = "#[repr(C)] struct In { a: u8 }\n#[repr(C)] struct Out { i: In, b: i64 }\nextern \"C\" fn f(o: Out) -> Out;\nfn main() -> i32 {\n let r: Out = f(Out { i: In { a: 1 }, b: 2 });\n return 0;\n}";
    let c = generate(source);
    assert!(c.contains("extern Out f(Out o);"), "{c}");
}

#[test]
fn abi_functions_reject_normal_structs_once_at_the_annotation() {
    for (kind, source) in [
        (
            "external",
            "struct N { x: i32 }
extern \"C\" fn f(p: N);",
        ),
        (
            "exported",
            "struct N { x: i32 }
#[export] fn f(p: N) {}",
        ),
        (
            "external",
            "struct N { x: i32 }
extern \"C\" fn f() -> N;",
        ),
        (
            "exported",
            "struct N { x: i32 }
#[export] fn f() -> N { return N { x: 1 }; }",
        ),
    ] {
        let diagnostics = diagnostics_of(source);
        let start = source.find("p: N").or(source.find("-> N")).unwrap() + 3;
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        assert_eq!(diagnostics[0].span, Span::new(start, start + 1), "{source}");
        assert_eq!(
            diagnostics[0].message,
            format!(
                "struct `N` must be declared with `#[repr(C)]` to be used in {kind} function types"
            ),
        );
    }
}

#[test]
fn external_functions_reject_fixed_arrays_by_value() {
    let source = "extern \"C\" fn f(v: [i32; 2]);";
    let diagnostics = diagnostics_of(source);
    assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
    assert_eq!(
        diagnostics[0].message,
        "external function types must be fixed-width integers, C integer types, f32, f64, bool or `#[repr(C)]` structs (Unit is allowed only as a return type)"
    );
}

#[test]
fn two_repr_c_structs_of_31_and_32_characters_report_the_collision_on_the_short_one() {
    let short = "g".repeat(31);
    let long = format!("{short}h");
    let source = format!(
        "#[repr(C)] struct {short} {{ x: i32 }}
#[repr(C)] struct {long} {{ y: i32 }}"
    );
    let diagnostics = diagnostics_of(&source);
    // 32文字側は長さの規則で拒否され、衝突の診断は31文字側にだけ出る。
    assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    assert_eq!(diagnostics[0].span, span_of(&source, &short));
    assert!(diagnostics[0].message.contains("first 31 characters"));
    assert_eq!(diagnostics[1].span, span_of(&source, &long));
    assert!(diagnostics[1].message.contains("at most 31 characters"));
}

#[test]
fn a_renamed_opponent_does_not_collide_with_a_repr_c_name() {
    // `int…_t` はファイルスコープで改名され、生成Cでは `cytlus_…_t` になる。
    let tail = "c".repeat(28);
    let repr_name = format!("int{tail}");
    let function = format!("{repr_name}_t");
    assert_eq!(repr_name.len(), 31);
    let repr = format!(
        "#[repr(C)] struct {repr_name} {{ x: i32 }}
"
    );
    let func = format!(
        "fn {function}() {{}}
"
    );
    let main = format!("fn main() -> i32 {{ {function}(); return 0; }}");
    for source in [format!("{repr}{func}{main}"), format!("{func}{repr}{main}")] {
        let c = c_of(&source);
        assert!(c.contains(&format!("struct {repr_name} {{")), "{c}");
        assert!(c.contains(&format!("}} {repr_name};")), "{c}");
        assert!(c.contains(&format!("cytlus_{function}(")), "{c}");
        assert!(!c.contains(&format!(" {function}(")), "{c}");
    }
}
