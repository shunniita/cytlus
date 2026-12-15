use cytlus::ast::{DeferBody, Expression, ModuleId, Pattern, Program, Statement};
use cytlus::diagnostic::{Diagnostic, Span};
use cytlus::lexer::Lexer;
use cytlus::modules::{InMemoryModuleSource, load_program};
use cytlus::parser::Parser;
use cytlus::token::TokenType;
use cytlus::types::TypeSyntax;
use cytlus::{CompileInput, TargetProfile, compile, compile_program};

fn parse(source: &str) -> (Program, Vec<Diagnostic>) {
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    (program, parser.diagnostics)
}

fn parse_ok(source: &str) -> Program {
    let (program, diagnostics) = parse(source);
    assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
    program
}

#[test]
fn enum_declaration_and_constructor_parse_without_diagnostics() {
    let source = "#[move] pub enum Read { End, Item(i32, bool,), } fn main() { Read::End(); }";
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    assert_eq!(program.functions.len(), 1);
}

#[test]
fn undefined_enum_payload_is_diagnosed_before_the_compilation_guard() {
    let source = "enum Choice { Value(Missing) }";
    let failure = compile(CompileInput {
        source_name: "unknown-payload.cyt",
        source,
    })
    .unwrap_err();
    assert_eq!(
        failure.diagnostics,
        vec![Diagnostic::new(
            "undefined type name `Missing`",
            Span::new(20, 27),
        )],
    );
}

#[test]
fn move_enum_payload_arrays_are_rejected_before_the_compilation_guard() {
    let source = "#[move] enum Handle { Empty } enum E { Values([Handle; 1]) }";
    let failure = compile(CompileInput {
        source_name: "move-array.cyt",
        source,
    })
    .unwrap_err();
    assert_eq!(failure.diagnostics.len(), 1);
    assert_eq!(
        failure.diagnostics[0].message,
        "array element types cannot contain move types"
    );
}

#[test]
fn enum_c_boundaries_report_once_at_the_original_invalid_type() {
    for attribute in ["", "#[move] "] {
        for (declaration, offending) in [
            ("extern \"C\" fn take(value: E);", "E"),
            ("extern \"C\" fn make() -> E;", "E"),
            ("#[export] fn take(value: E) {}", "E"),
            ("#[export] fn make() -> E { return make(); }", "E"),
            (
                "#[repr(C)] struct Inner { value: E } #[repr(C)] struct Outer { value: Inner } extern \"C\" fn take(value: Outer);",
                "E",
            ),
            (
                "struct Inner { value: E } #[repr(C)] struct Outer { value: Inner }",
                "Inner }",
            ),
            (
                "struct Inner { value: E } extern \"C\" fn take(value: Inner);",
                "Inner);",
            ),
            ("extern \"C\" fn take(value: [E; 1]);", "[E; 1]"),
            ("#[repr(C)] struct Inner { values: [E; 1] }", "[E; 1]"),
        ] {
            let source = format!("{declaration} {attribute}enum E {{ Empty }}");
            let failure = compile(CompileInput {
                source_name: "enum-abi.cyt",
                source: &source,
            })
            .unwrap_err();
            assert_eq!(failure.diagnostics.len(), 1, "{source}: {failure:?}");
            assert!(
                !failure.diagnostics[0].message.contains("not yet supported"),
                "{source}"
            );
            let start = source.find(offending).unwrap();
            assert_eq!(
                failure.diagnostics[0].span.start, start,
                "{source}: {failure:?}"
            );
        }
    }
}

#[test]
fn enum_move_arrays_are_rejected_at_schema_and_signature_positions() {
    for declaration in [
        "struct Bad { values: [E; 1] }",
        "enum Bad { Empty, Values([[E; 1]; 2]) }",
        "fn take(value: &[E; 1]) {}",
        "fn make() -> [E; 1] { return make(); }",
    ] {
        let source =
            format!("{declaration} enum E {{ Empty, Value(Handle) }} #[move] struct Handle {{}}");
        let failure = compile(CompileInput {
            source_name: "enum-array.cyt",
            source: &source,
        })
        .unwrap_err();
        assert_eq!(failure.diagnostics.len(), 1, "{source}: {failure:?}");
        assert_eq!(
            failure.diagnostics[0].message,
            "array element types cannot contain move types"
        );
        let start = source.find("[E; 1]").unwrap();
        assert_eq!(failure.diagnostics[0].span, Span::new(start, start + 6));
    }
}

#[test]
fn declaration_payload_order_attributes_and_byte_spans_are_preserved() {
    let source = "/*日本語*/ #[move] pub enum Read { End, Item(i32, lib.Data, [bool; 2],), }";
    let program = parse_ok(source);
    let declaration = &program.enums[0];
    assert_eq!(declaration.module, ModuleId(0));
    assert_eq!(
        &source[declaration.token.span.start..declaration.token.span.end],
        "enum"
    );
    assert_eq!(
        &source[declaration.public.unwrap().start..declaration.public.unwrap().end],
        "pub"
    );
    assert_eq!(
        &source[declaration.move_span.unwrap().start..declaration.move_span.unwrap().end],
        "#[move]"
    );
    assert_eq!(declaration.name.value, "Read");
    assert_eq!(declaration.variants[0].name.value, "End");
    assert!(declaration.variants[0].payload.is_empty());
    let variant = &declaration.variants[1];
    assert_eq!(
        &source[variant.span.start..variant.span.end],
        "Item(i32, lib.Data, [bool; 2],)"
    );
    let payload: Vec<_> = variant
        .payload
        .iter()
        .map(|ty| &source[ty.span().start..ty.span().end])
        .collect();
    assert_eq!(payload, ["i32", "lib.Data", "[bool; 2]"]);
    assert_eq!(declaration.close, Span::new(source.len() - 1, source.len()));
}

#[test]
fn constructors_have_distinct_ast_and_qualified_type_positions() {
    let source = "fn main() { Read::End(); lib.Read::Item(1, Read::End(),); normal(); }";
    let program = parse_ok(source);
    let statements = &program.functions[0].body.statements;
    let expression = |index| match &statements[index] {
        Statement::Expression { expression, .. } => expression,
        other => panic!("{other:?}"),
    };
    let Expression::Constructor { arguments, .. } = expression(0) else {
        panic!("expected constructor")
    };
    assert!(arguments.is_empty());
    let Expression::Constructor {
        type_name,
        variant,
        arguments,
        open,
        close,
        ..
    } = expression(1)
    else {
        panic!("expected constructor")
    };
    let TypeSyntax::Named {
        name, module, span, ..
    } = type_name
    else {
        panic!("expected named type")
    };
    assert_eq!(name, "Read");
    assert_eq!(module.as_deref(), Some("lib"));
    assert_eq!(&source[span.start..span.end], "lib.Read");
    assert_eq!(variant.value, "Item");
    assert_eq!(&source[open.start..open.end], "(");
    assert_eq!(&source[close.start..close.end], ")");
    assert_eq!(arguments.len(), 2);
    assert!(matches!(arguments[1], Expression::Constructor { .. }));
    assert_eq!(
        &source[expression(1).span().start..expression(1).span().end],
        "lib.Read::Item(1, Read::End(),)"
    );
    assert!(matches!(expression(2), Expression::Call { .. }));
}

#[test]
fn only_adjacent_qualified_and_arm_symbols_form_one_token() {
    let source = "enum :: : : :/*x*/: => = > =/*x*/> :";
    let expected = [
        TokenType::Enum,
        TokenType::ColonColon,
        TokenType::Colon,
        TokenType::Colon,
        TokenType::Colon,
        TokenType::Colon,
        TokenType::FatArrow,
        TokenType::Assign,
        TokenType::Gt,
        TokenType::Assign,
        TokenType::Gt,
        TokenType::Colon,
    ];
    let mut lexer = Lexer::new(source.to_string());
    for kind in expected {
        let token = lexer.next_token();
        assert_eq!(token.token_type, kind);
        assert_eq!(&source[token.span.start..token.span.end], token.literal);
    }
    assert_eq!(lexer.next_token().token_type, TokenType::Eof);
}

#[test]
fn syntax_and_lexical_errors_are_single_and_recover_independent_declarations() {
    for invalid in [
        "enum Read {}",
        "enum Read { End() }",
        "enum Read { End Item(i32) }",
        "enum Read { Item(i32 }",
        "enum Read { pub End }",
        "enum Read { End = 1 }",
        "enum Read { Item(value: i32) }",
        "enum Read { Item(@) }",
        "#[repr(C)] enum Read { End }",
        "#[export] enum Read { End }",
        "#[move(1)] enum Read { End }",
        "#[move = 1] enum Read { End }",
        "#[move] #[move] enum Read { End }",
        "enum Read { #[move] End }",
        "enum Read { #[repr(C)] End }",
        "enum Read { #[unknown] End }",
        "fn broken() { Read::End; }",
        "fn broken() { Read::End(,); }",
        "fn broken() { Read: :End(); }",
        "fn broken() { Read:/*split*/:End(); }",
        "enum Read { End",
        "fn broken() { Read::End();",
    ] {
        let source =
            format!("{invalid}\npub enum Later {{ End }} fn after() {{}} struct Keep {{}}");
        let (program, diagnostics) = parse(&source);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        assert!(
            program
                .enums
                .iter()
                .any(|e| e.name.value == "Later" && e.public.is_some()),
            "{source}"
        );
        assert!(
            program.functions.iter().any(|f| f.name.value == "after"),
            "{source}"
        );
        assert_eq!(program.structs[0].name.value, "Keep", "{source}");
        let failure = compile(CompileInput {
            source_name: "invalid.cyt",
            source: &source,
        })
        .unwrap_err();
        assert_eq!(failure.diagnostics, diagnostics, "{source}");
    }
}

#[test]
fn syntax_diagnostics_point_at_the_offending_token() {
    for (source, offending) in [
        ("enum E {}", "}"),
        ("enum E { A() }", ")"),
        ("enum E { A B }", "B"),
        ("fn main() { E::A; }", ";"),
        ("enum E { A(@) }", "@"),
    ] {
        let (_, diagnostics) = parse(source);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        let start = source.find(offending).unwrap();
        assert_eq!(
            diagnostics[0].span,
            Span::new(start, start + offending.len()),
            "{source}"
        );
    }
}

#[test]
fn unconnected_syntax_cannot_cross_the_validated_boundary() {
    for source in [
        "enum E { A } fn main() { E::A(); }",
        "enum E { A } fn main() { defer { E::A(); } }",
        "enum E { A } fn main() { for (let x = E::A(); true; E::A()) {} }",
        "enum E { A } fn make() -> E { if true { return E::A(); } return E::A(); }",
        "enum E { A } fn sink(items: [E; 1]) {} fn main() { sink([E::A()]); }",
    ] {
        let program = parse_ok(source);
        cytlus::validated::validate_program(&program)
            .unwrap_or_else(|diagnostics| panic!("{source}: {diagnostics:?}"));
        let generated = compile(CompileInput {
            source_name: "constructor_positions.cyt",
            source,
        })
        .unwrap_or_else(|failure| panic!("{source}: {failure:?}"));
        assert!(generated.contains("cytlus_enum_E"), "{source}: {generated}");
    }
}

#[test]
fn imported_enum_is_retained_when_reachable_and_pruned_when_unused() {
    let mut unused_sources = InMemoryModuleSource::new();
    unused_sources.add_file("root.cyt", "import lib; fn main() {}");
    unused_sources.add_file(
        "lib.cyt",
        "pub struct DeadPayload { value: i32 }\npub enum Unused { A, B(DeadPayload) }\n",
    );
    let loaded = load_program("root.cyt", &unused_sources).unwrap();
    assert_eq!(loaded.program.enums.len(), 1);
    let definition = &loaded.program.enums[0];
    assert_ne!(definition.module, ModuleId(0));
    let unused_c = compile_program("root.cyt", &unused_sources, TargetProfile::Hosted).unwrap();
    assert!(!unused_c.contains("cytlus_enum_Unused"), "{unused_c}");
    assert!(!unused_c.contains("DeadPayload"), "{unused_c}");

    let mut used_sources = InMemoryModuleSource::new();
    used_sources.add_file(
        "root.cyt",
        "import lib; struct Holder { item: lib.E } fn main() {}",
    );
    used_sources.add_file(
        "lib.cyt",
        "pub struct Leaf { value: i32 }\npub enum E { A, B(Leaf) }\n",
    );
    let used_c = compile_program("root.cyt", &used_sources, TargetProfile::Hosted).unwrap();
    let leaf_pos = used_c.find("} Leaf;").expect("Leaf must be emitted");
    let enum_pos = used_c
        .find("} cytlus_enum_E;")
        .expect("cytlus_enum_E must be emitted");
    let holder_pos = used_c.find("} Holder;").expect("Holder must be emitted");
    assert!(leaf_pos < enum_pos && enum_pos < holder_pos, "{used_c}");
}

#[test]
fn enum_c_type_representation_omits_empty_union_and_orders_dependencies() {
    let source = concat!(
        "struct Outer { packet: Packet }\n",
        "enum Packet { Empty, Leaf([Color; 2]), Pair(Inner, [i32; 2]) }\n",
        "struct Inner { flag: bool }\n",
        "enum Color { Red, Green, Blue }\n",
        "enum PairOnly { Both(i32, bool) }\n",
        "fn main() {}\n",
    );
    let generated = compile(CompileInput {
        source_name: "enum_layout.cyt",
        source,
    })
    .expect("enum declarations must compile to C99 types");

    let expected_color = "typedef struct {\n    u64 cytlus_tag;\n} cytlus_enum_Color;\n";
    assert!(generated.contains(expected_color), "{generated}");

    let expected_pair_only = concat!(
        "typedef struct {\n",
        "    u64 cytlus_tag;\n",
        "    union {\n",
        "        struct {\n",
        "            i32 cytlus_field_0;\n",
        "            bool cytlus_field_1;\n",
        "        } cytlus_variant_0;\n",
        "    } cytlus_payload;\n",
        "} cytlus_enum_PairOnly;\n",
    );
    assert!(generated.contains(expected_pair_only), "{generated}");

    let expected_packet = concat!(
        "typedef struct {\n",
        "    u64 cytlus_tag;\n",
        "    union {\n",
        "        unsigned char cytlus_empty;\n",
        "        struct {\n",
        "            cytlus_array_Color_2 cytlus_field_0;\n",
        "        } cytlus_variant_1;\n",
        "        struct {\n",
        "            Inner cytlus_field_0;\n",
        "            cytlus_array_i32_2 cytlus_field_1;\n",
        "        } cytlus_variant_2;\n",
        "    } cytlus_payload;\n",
        "} cytlus_enum_Packet;\n",
    );
    assert!(generated.contains(expected_packet), "{generated}");

    let color_pos = generated.find("} cytlus_enum_Color;").unwrap();
    let color_array_pos = generated.find("} cytlus_array_Color_2;").unwrap();
    let inner_pos = generated.find("} Inner;").unwrap();
    let i32_array_pos = generated.find("} cytlus_array_i32_2;").unwrap();
    let packet_pos = generated.find("} cytlus_enum_Packet;").unwrap();
    let outer_pos = generated.find("} Outer;").unwrap();
    assert!(color_pos < color_array_pos, "{generated}");
    assert!(color_array_pos < packet_pos, "{generated}");
    assert!(inner_pos < packet_pos, "{generated}");
    assert!(i32_array_pos < packet_pos, "{generated}");
    assert!(packet_pos < outer_pos, "{generated}");
}

#[test]
fn enum_c_names_avoid_collisions_across_modules_members_and_shadowing_parameters() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        concat!(
            "import alpha;\n",
            "import beta;\n",
            "enum E { cytlus_tag, cytlus_payload(i32) }\n",
            "struct Holder {\n",
            "    cytlus_tag: alpha.Packet,\n",
            "    cytlus_payload: beta.Packet,\n",
            "}\n",
            "fn pass(E: E) -> E { return E; }\n",
            "fn main() -> i32 { return 0; }\n",
        ),
    );
    sources.add_file(
        "alpha.cyt",
        "pub enum Packet { Empty, Value(i32), Text(str) }\n",
    );
    sources.add_file("beta.cyt", "pub enum Packet { Done, Pair(i32, i64) }\n");

    let generated = compile_program("root.cyt", &sources, TargetProfile::Hosted)
        .expect("cross-module enums and shadowing parameter must compile");
    assert!(generated.contains("} cytlus_enum_Packet;"), "{generated}");
    assert!(generated.contains("} cytlus_enum_Packet_0;"), "{generated}");
    assert!(generated.contains("} cytlus_enum_E;"), "{generated}");

    for compiler in ["gcc", "clang"] {
        let mut child = Command::new(compiler)
            .args([
                "-std=c99",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-pedantic-errors",
                "-fsyntax-only",
                "-x",
                "c",
                "-",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|error| panic!("failed to spawn {compiler}: {error}"));
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(generated.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "{compiler} rejected generated C:\n{}\n---\n{generated}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn imported_constructors_are_checked_and_valid_ones_stop_at_the_compilation_guard() {
    let mut invalid_sources = InMemoryModuleSource::new();
    invalid_sources.add_file("root.cyt", "import lib; fn main() {}");
    invalid_sources.add_file("lib.cyt", "fn unused() { defer E::Outer(1); }");
    let invalid_failure =
        compile_program("root.cyt", &invalid_sources, TargetProfile::Freestanding).unwrap_err();
    assert_eq!(invalid_failure.diagnostics.len(), 1);
    assert_eq!(
        invalid_failure.diagnostics[0].message,
        "undefined type name `E`"
    );

    let mut valid_sources = InMemoryModuleSource::new();
    valid_sources.add_file("root.cyt", "import lib; fn main() {}");
    valid_sources.add_file(
        "lib.cyt",
        "enum E { Inner, Outer(i32) }\nfn unused() { defer E::Outer(1); }",
    );
    let generated = compile_program("root.cyt", &valid_sources, TargetProfile::Freestanding)
        .expect("valid unreachable imported constructor must compile and be pruned");
    assert!(!generated.contains("cytlus_enum_E"), "{generated}");

    let mut reachable_sources = InMemoryModuleSource::new();
    reachable_sources.add_file("root.cyt", "import lib; fn main() { lib.E::Outer(1); }");
    reachable_sources.add_file("lib.cyt", "pub enum E { Inner, Outer(i32) }");
    let reachable_c = compile_program("root.cyt", &reachable_sources, TargetProfile::Freestanding)
        .expect("reachable imported constructor must compile");
    assert!(reachable_c.contains("cytlus_enum_E"), "{reachable_c}");
}

#[test]
fn constructor_resolution_distinguishes_types_variants_modules_and_arity() {
    for (source, expected_message, offending) in [
        (
            "fn main() { Missing::A(); }",
            "undefined type name `Missing`",
            "Missing",
        ),
        (
            "struct S { x: i32 } fn main() { S::A(); }",
            "`S` is a struct, not an enum",
            "S::A",
        ),
        ("fn main() { str::A(); }", "`str` is not an enum", "str::A"),
        (
            "fn main() { i32::A(); }",
            "expected an expression, found `i32`",
            "i32::A",
        ),
        (
            "fn main() { unknown.E::A(); }",
            "unknown module `unknown`",
            "unknown",
        ),
        (
            "enum E { A, B(i32) } fn main() { E::Missing(); }",
            "enum `E` has no variant `Missing`",
            "Missing",
        ),
        (
            "enum E { A, B(i32, bool) } fn main() { E::A(1); }",
            "`E::A` takes 0 argument(s) but 1 were supplied",
            "A(1)",
        ),
        (
            "enum E { A, B(i32, bool) } fn main() { E::B(true); }",
            "`E::B` takes 2 argument(s) but 1 were supplied",
            "B(true)",
        ),
        (
            "enum E { B(i32, bool) } fn main() { E::B(1, 2); }",
            "expected `bool`, found `i32`",
            "2);",
        ),
        (
            "enum E { B(u8) } fn main() { E::B(300); }",
            "`300` does not fit in `u8`",
            "300",
        ),
        (
            "enum E { B(i32) } fn noop() {} fn main() { E::B(noop()); }",
            "expected `i32`, found `Unit`",
            "noop())",
        ),
        (
            "enum E { B(i32) } fn main() { let x = 1; E::B(&x); }",
            "references are only allowed as call arguments",
            "&x",
        ),
        (
            "enum E { A } fn main() { let x = A; }",
            "undefined variable `A`",
            "A;",
        ),
        (
            "enum E { B(i32) } fn main() { B(1); }",
            "undefined function `B`",
            "B(1)",
        ),
        (
            "struct S {} enum E { B(S) } fn main() { E::B(S); }",
            "undefined variable `S`",
            "S);",
        ),
        (
            "enum E { B(i32) } fn main() { E::B(i32); }",
            "expected an expression, found `i32`",
            "i32);",
        ),
    ] {
        let failure = compile(CompileInput {
            source_name: "constructor_check.cyt",
            source,
        })
        .unwrap_err();
        assert_eq!(failure.diagnostics.len(), 1, "{source}: {failure:?}");
        assert_eq!(
            failure.diagnostics[0].message, expected_message,
            "{source}: {failure:?}"
        );
        let start = source.find(offending).unwrap();
        assert_eq!(
            failure.diagnostics[0].span.start, start,
            "{source}: {failure:?}"
        );
    }

    let mut private_sources = InMemoryModuleSource::new();
    private_sources.add_file("root.cyt", "import lib; fn main() { lib.Hidden::A(); }");
    private_sources.add_file("lib.cyt", "enum Hidden { A }");
    let private_failure =
        compile_program("root.cyt", &private_sources, TargetProfile::Hosted).unwrap_err();
    assert_eq!(private_failure.diagnostics.len(), 1, "{private_failure:?}");
    assert_eq!(
        private_failure.diagnostics[0].message,
        "enum `Hidden` is not public in module `lib`"
    );

    let mut shadow_sources = InMemoryModuleSource::new();
    shadow_sources.add_file(
        "root.cyt",
        concat!(
            "import lib;\n",
            "enum Local { Empty, Pair(u8, [i64; 2]) }\n",
            "fn check(Local: u8, Pair: i64) -> lib.Remote {\n",
            "    let Empty = Local::Empty();\n",
            "    let built = Local::Pair(Local, [Pair, 2]);\n",
            "    let Remote = built;\n",
            "    return lib.Remote::Item(Local, [true, false]);\n",
            "}\n",
            "fn main() { check(7, 9); }\n",
        ),
    );
    shadow_sources.add_file("lib.cyt", "pub enum Remote { Item(u8, [bool; 2]) }\n");
    let shadow_c = compile_program("root.cyt", &shadow_sources, TargetProfile::Hosted)
        .expect("shadowed local and imported enum constructors must compile");
    assert!(shadow_c.contains("cytlus_enum_Local"), "{shadow_c}");
    assert!(shadow_c.contains("cytlus_enum_Remote"), "{shadow_c}");
}

#[test]
fn distinct_enums_and_prohibited_enum_operations_are_rejected_with_single_diagnostics() {
    for (source, expected_message, offending) in [
        (
            "enum Left { A, B(i32) } enum Right { A, B(i32) } fn main() { let x: Right = Left::B(1); }",
            "expected `Right`, found `Left`",
            "Left::B(1)",
        ),
        (
            "enum Left { A } enum Right { A } fn take(v: Right) {} fn main() { take(Left::A()); }",
            "expected `Right`, found `Left`",
            "Left::A()",
        ),
        (
            "enum Left { A } enum Right { A } fn make() -> Right { return Left::A(); } fn main() {}",
            "expected `Right`, found `Left`",
            "Left::A()",
        ),
        (
            "enum E { V(i32) } fn run(e: E) -> i32 { return e.V; } fn main() {}",
            "member access does not accept `E`",
            "e.V",
        ),
        (
            "enum E { V(i32) } fn run(e: E) -> i32 { return e.cytlus_tag; } fn main() {}",
            "member access does not accept `E`",
            "e.cytlus_tag",
        ),
        (
            "enum E { A } fn run(e: E) -> bool { return e == 1; } fn main() {}",
            "`==` does not accept `E`",
            "e == 1",
        ),
        (
            "enum E { A } fn run(e: E) -> i32 { return e + 1; } fn main() {}",
            "`+` does not accept `E`",
            "e + 1",
        ),
        (
            "enum E { A } fn run(e: E) { if e {} } fn main() {}",
            "expected `bool`, found `E`",
            "e {}",
        ),
        (
            "enum E { A } fn run(e: E) -> u64 { return e as u64; } fn main() {}",
            "a conversion from `E` to `u64` is unsupported",
            "e as u64",
        ),
        (
            "enum E { A } fn run() -> E { return 0u64 as E; } fn main() {}",
            "a conversion from `u64` to `E` is unsupported",
            "0u64 as E",
        ),
    ] {
        let failure = compile(CompileInput {
            source_name: "enum_ops.cyt",
            source,
        })
        .unwrap_err();
        assert_eq!(failure.diagnostics.len(), 1, "{source}: {failure:?}");
        assert_eq!(
            failure.diagnostics[0].message, expected_message,
            "{source}: {failure:?}"
        );
        let start = source.find(offending).unwrap();
        assert_eq!(
            failure.diagnostics[0].span.start, start,
            "{source}: {failure:?}"
        );
    }

    for (root, expected_message) in [
        (
            "import lib; fn main() { let x = lib.PubEnum; }",
            "`PubEnum` is an enum, not a value",
        ),
        (
            "import lib; fn main() { let x = lib.PrivEnum; }",
            "enum `PrivEnum` is not public in module `lib`",
        ),
    ] {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("root.cyt", root);
        sources.add_file("lib.cyt", "pub enum PubEnum { A } enum PrivEnum { A }");
        let failure = compile_program("root.cyt", &sources, TargetProfile::Hosted).unwrap_err();
        assert_eq!(failure.diagnostics.len(), 1, "{root}: {failure:?}");
        assert_eq!(
            failure.diagnostics[0].message, expected_message,
            "{root}: {failure:?}"
        );
    }
}

#[test]
fn constructor_arguments_enforce_left_to_right_moves_and_reference_overlap() {
    for (source, expected_message, offending) in [
        (
            "#[move] struct H {} enum E { Pair(H, H) } fn main() { let h = H {}; E::Pair(h, h); }",
            "use of moved value",
            "h);",
        ),
        (
            "#[move] struct H {} enum Inner { One(H) } enum Outer { Nested(Inner, H) } fn main() { let h = H {}; Outer::Nested(Inner::One(h), h); }",
            "use of moved value",
            "h);",
        ),
        (
            "#[move] struct H {} enum E { One(H) } fn main() { let h = H {}; let e = E::One(h); h; }",
            "use of moved value",
            "h; }",
        ),
        (
            "#[move] struct H {} enum E { One(H) } fn both(r: &H, v: E) {} fn main() { let h = H {}; both(&h, E::One(h)); }",
            "reference argument overlaps a move in another argument of the same call",
            "&h",
        ),
        (
            "#[move] struct H {} enum E { One(H) } fn both(v: E, r: &H) {} fn main() { let h = H {}; both(E::One(h), &h); }",
            "reference argument overlaps a move in another argument of the same call",
            "&h",
        ),
        (
            "enum E { Pair(i32, i32) } fn bump(x: &mut i32) -> i32 { return x; } fn main() { let mut x = 1; E::Pair(bump(&mut x), x); }",
            "place overlaps a mutable reference call in the same full expression",
            "x);",
        ),
        (
            "#[move] struct H {} enum E { One(H) } fn sink(p: &H) {} fn main() { let h = H {}; defer sink(&h); E::One(h ); }",
            "cannot move a value protected by defer",
            "h );",
        ),
    ] {
        let failure = compile(CompileInput {
            source_name: "constructor_moves.cyt",
            source,
        })
        .unwrap_err();
        assert_eq!(failure.diagnostics.len(), 1, "{source}: {failure:?}");
        assert_eq!(
            failure.diagnostics[0].message, expected_message,
            "{source}: {failure:?}"
        );
        let start = source.find(offending).unwrap();
        assert_eq!(
            failure.diagnostics[0].span.start, start,
            "{source}: {failure:?}"
        );
    }
}

#[test]
fn recovery_preserves_attributes_on_the_following_independent_enum() {
    let source = "enum Broken { A B } #[move] pub enum Later { End }";
    let (program, diagnostics) = parse(source);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(program.enums.len(), 1);
    assert_eq!(program.enums[0].name.value, "Later");
    assert!(program.enums[0].public.is_some());
    assert!(program.enums[0].move_span.is_some());
}

#[test]
fn forbidden_attribute_on_pub_variant_is_one_error_and_preserves_following_function() {
    for variant in ["pub", "pub, Other", "pub(i32)"] {
        let source = format!("enum E {{ #[move] {variant} }} fn after() {{}}");
        let (program, diagnostics) = parse(&source);
        assert_eq!(
            diagnostics,
            vec![Diagnostic::new(
                "attributes are not allowed on enum variants",
                Span::new(9, 10),
            )],
            "{source}"
        );
        assert_eq!(program.functions.len(), 1, "{source}");
        assert_eq!(program.functions[0].name.value, "after", "{source}");
    }
    assert_eq!(
        parse_ok("enum E { pub }").enums[0].variants[0].name.value,
        "pub"
    );
}

#[test]
fn variant_attribute_recovery_preserves_following_attributed_pub_declarations() {
    for declaration in [
        "#[move] pub enum Later { End }",
        "#[move] pub struct Later {}",
        "#[export] pub fn later() {}",
    ] {
        let source = format!("enum Broken {{ {declaration} fn after() {{}}");
        let (program, diagnostics) = parse(&source);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        if let Some(definition) = program.enums.first() {
            assert_eq!(definition.name.value, "Later");
            assert!(definition.public.is_some() && definition.move_span.is_some());
        } else if let Some(definition) = program.structs.first() {
            assert_eq!(definition.name.value, "Later");
            assert!(definition.public.is_some() && definition.move_span.is_some());
        } else {
            let definition = &program.functions[0];
            assert_eq!(definition.name.value, "later");
            assert!(definition.public.is_some() && definition.export.is_some());
        }
        assert_eq!(program.functions.last().unwrap().name.value, "after");
    }
}

#[test]
fn enum_reserved_name_and_single_colon_diagnostics_stay_compatible() {
    let failure = compile(CompileInput {
        source_name: "reserved.cyt",
        source: "fn enum() {}",
    })
    .unwrap_err();
    assert_eq!(
        failure.diagnostics,
        vec![Diagnostic::new(
            "`enum` is a C keyword and cannot be used as a function name",
            Span::new(3, 7)
        )]
    );
    assert!(
        compile(CompileInput {
            source_name: "colon.cyt",
            source: "fn main() -> i32 { let x: i32 = 1; return x; }"
        })
        .is_ok()
    );
}

#[test]
fn keyword_recovery_preserves_the_following_enum_after_main_integration() {
    for invalid in ["fn fn() {}", "enum fn {}", "import fn;", "import x fn;"] {
        for declaration in ["enum Later { End }", "pub enum Later { End }"] {
            let source = format!("{invalid} {declaration}");
            let (program, diagnostics) = parse(&source);
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert_eq!(program.enums.len(), 1, "{source}");
            assert_eq!(program.enums[0].name.value, "Later", "{source}");
        }
    }
}

#[test]
fn constructor_evaluation_planning_and_c99_rendering_preserve_tag_payload_and_order() {
    use std::process::{Command, Stdio};

    let source = concat!(
        "enum Color { Red, Green, Blue }\n",
        "#[move] struct Token { code: i32 }\n",
        "enum Inner { Empty, Leaf(i32) }\n",
        "enum MoveBox { Empty, Hold(Token) }\n",
        "enum Packet {\n",
        "    None,\n",
        "    Single(i32),\n",
        "    Pair(i32, [i32; 2]),\n",
        "    Wrapped(Color, Inner),\n",
        "}\n",
        "fn step(slot: &mut i32, digit: i32) -> i32 {\n",
        "    slot = slot * 10 + digit;\n",
        "    return slot;\n",
        "}\n",
        "fn make_token(slot: &mut i32, digit: i32) -> Token {\n",
        "    let code = step(&mut slot, digit);\n",
        "    return Token { code: code };\n",
        "}\n",
        "fn only_from_constructor() -> i32 {\n",
        "    return 5;\n",
        "}\n",
        "fn consume(colors: &mut [Color; 1], packets: &mut [Packet; 5], moved: MoveBox) {\n",
        "    colors[0] = colors[0];\n",
        "    packets[0] = packets[1];\n",
        "    moved;\n",
        "}\n",
        "fn main() -> i32 {\n",
        "    let mut t1 = 0;\n",
        "    let mut t2 = 0;\n",
        "    let mut t3 = 0;\n",
        "    let mut t4 = 0;\n",
        "    let mut t5 = 0;\n",
        "    let mut t6 = 0;\n",
        "    Color::Red();\n",
        "    let c0 = Color::Red();\n",
        "    let c2 = Color::Blue();\n",
        "    let p_none = Packet::None();\n",
        "    let p_single = Packet::Single(only_from_constructor());\n",
        "    let p_ordered = Packet::Pair(\n",
        "        step(&mut t1, 1),\n",
        "        [step(&mut t2, 2), step(&mut t3, 3)],\n",
        "    );\n",
        "    let p_direct_array = Packet::Pair(\n",
        "        step(&mut t4, 4),\n",
        "        [step(&mut t5, 5), 60],\n",
        "    );\n",
        "    let tok = make_token(&mut t6, 6);\n",
        "    let p_wrapped = Packet::Wrapped(c2, Inner::Leaf(9));\n",
        "    let moved_box = MoveBox::Hold(tok);\n",
        "    let mut colors: [Color; 1] = [c0];\n",
        "    let mut packets: [Packet; 5] = [p_none, p_single, p_ordered, p_direct_array, p_wrapped];\n",
        "    consume(&mut colors, &mut packets, moved_box);\n",
        "    return (t1 * 100000 + t2 * 10000 + t3 * 1000 + t4 * 100 + t5 * 10 + t6) - 123456;\n",
        "}\n",
    );

    let program = parse_ok(source);
    let validated = cytlus::validated::validate_program(&program)
        .expect("valid constructors must pass semantic validation");
    let ordered_site_offset = source.find("Packet::Pair(").unwrap();
    let ordered_plans = validated.evaluation_plans_at(Span::new(
        ordered_site_offset,
        ordered_site_offset
            + "Packet::Pair(\n        step(&mut t1, 1),\n        [step(&mut t2, 2), step(&mut t3, 3)],\n    )"
                .len(),
    ));
    assert!(
        ordered_plans.iter().any(|plan| matches!(
            plan,
            cytlus::types::EvaluationPlan::OrderedAggregate {
                ty: cytlus::types::ResolvedType::Enum(_),
                ..
            }
        )),
        "{ordered_plans:?}"
    );

    let generated = compile(CompileInput {
        source_name: "constructor_eval.cyt",
        source,
    })
    .expect("constructors must compile to C99");

    assert!(
        generated.contains("(cytlus_enum_Color){ .cytlus_tag = UINT64_C(0) }"),
        "{generated}"
    );
    assert!(
        generated.contains("(cytlus_enum_Color){ .cytlus_tag = UINT64_C(2) }"),
        "{generated}"
    );
    assert!(
        generated.contains(
            "(cytlus_enum_Packet){ .cytlus_tag = UINT64_C(0), .cytlus_payload = { .cytlus_empty = 0 } }"
        ),
        "{generated}"
    );
    assert!(
        generated.contains("only_from_constructor"),
        "call inside constructor argument must be retained by reachability:\n{generated}"
    );
    let direct_f0_pos = generated
        .rfind(".cytlus_payload.cytlus_variant_2.cytlus_field_0 =")
        .expect("ordered constructor must assign field 0 first");
    let direct_f1_pos = generated[direct_f0_pos..]
        .find(".cytlus_payload.cytlus_variant_2.cytlus_field_1.cytlus_items[0] =")
        .map(|offset| direct_f0_pos + offset)
        .expect("ordered constructor must assign array payload elements into field 1");
    let direct_tag_pos = generated[direct_f1_pos..]
        .find(".cytlus_tag = UINT64_C(2)")
        .map(|offset| direct_f1_pos + offset)
        .expect("ordered constructor must assign tag after all payload fields");
    assert!(
        direct_f0_pos < direct_f1_pos && direct_f1_pos < direct_tag_pos,
        "{generated}"
    );

    let c_path = std::env::temp_dir().join("cytlus_task_3_3_constructor_eval.c");
    std::fs::write(&c_path, &generated).unwrap();
    for (index, compiler) in ["gcc", "clang"].into_iter().enumerate() {
        let exe_path =
            std::env::temp_dir().join(format!("cytlus_task_3_3_constructor_eval_{index}.exe"));
        let compile_out = Command::new(compiler)
            .args([
                "-std=c99",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-pedantic-errors",
            ])
            .arg(&c_path)
            .arg("-o")
            .arg(&exe_path)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .unwrap_or_else(|error| panic!("failed to spawn {compiler}: {error}"));
        assert!(
            compile_out.status.success(),
            "{compiler} rejected generated C:\n{}\n---\n{generated}",
            String::from_utf8_lossy(&compile_out.stderr)
        );
        let run_out = Command::new(&exe_path).output().unwrap();
        let _ = std::fs::remove_file(&exe_path);
        assert_eq!(
            run_out.status.code(),
            Some(0),
            "{compiler} binary exited with {:?} (expected 0 for trace == 1234)",
            run_out.status.code()
        );
    }
    let _ = std::fs::remove_file(&c_path);
}

#[test]
fn contextual_match_preserves_existing_identifiers_calls_and_blocks() {
    let source = concat!(
        "struct match { field: i32 }\n",
        "enum MatchEnum { Only(i32) }\n",
        "fn match(x: i32) -> i32 { return x; }\n",
        "fn cond(x: i32) -> bool { return x > 0; }\n",
        "fn helper(m: match, match: i32) -> i32 {\n",
        "    let item: match = match { field: match };\n",
        "    if cond(item.field) {}\n",
        "    while cond(0) {}\n",
        "    for (let mut i: i32 = 0; cond(i); i = i + 1) {}\n",
        "    if match(1) == 1 {}\n",
        "    let wrapped: MatchEnum = MatchEnum::Only(item.field);\n",
        "    return item.field + match(1);\n",
        "}\n",
        "fn legacy_truthy_condition_blocks() {\n",
        "    if match(1) {}\n",
        "    while match(1) {}\n",
        "    if match(1) { let a: i32 = 1; }\n",
        "    for (; match(1); ) {}\n",
        "}\n",
        "enum match { Variant(i32) }\n",
        "fn match_enum_ctor() -> match { return match::Variant(1); }\n",
    );
    let program = parse_ok(source);
    assert_eq!(program.structs[0].name.value, "match");
    assert_eq!(program.enums[1].name.value, "match");
    let stmts = &program.functions[3].body.statements;
    assert!(matches!(
        &stmts[0],
        Statement::Expression {
            expression: Expression::If { condition, consequence, .. },
            ..
        } if matches!(&**condition, Expression::Call { .. }) && consequence.statements.is_empty()
    ));
    assert!(matches!(
        &stmts[1],
        Statement::While { condition: Expression::Call { .. }, body, .. } if body.statements.is_empty()
    ));
    assert!(matches!(
        &stmts[3],
        Statement::For { condition: Some(Expression::Call { .. }), body, .. } if body.statements.is_empty()
    ));

    let mut sources = InMemoryModuleSource::new();
    sources.add_file("match.cyt", "pub fn value() -> i32 { return 7; }");
    sources.add_file("lib.cyt", "pub fn match(v: i32) -> bool { return v != 0; }");
    sources.add_file(
        "main.cyt",
        concat!(
            "import match;\n",
            "import lib;\n",
            "fn main() -> i32 {\n",
            "    if lib.match(1) {}\n",
            "    while lib.match(0) {}\n",
            "    return match.value();\n",
            "}\n",
        ),
    );
    let loaded = load_program("main.cyt", &sources).expect("import/module match must load cleanly");
    assert_eq!(loaded.program.functions.len(), 3);
}

#[test]
fn expression_statement_condition_and_defer_match_parse_into_distinct_ast_nodes() {
    let source = concat!(
        "fn main(x: Opt, y: mod_a.Pair, flag: bool) -> i32 {\n",
        "    let a: i32 = match (x) {\n",
        "        Opt::Some(v) => v + 1,\n",
        "        Opt::None() => 0,\n",
        "    };\n",
        "    let b: i32 = match (y) {\n",
        "        mod_a.Pair::Two(first, _, last) => first + last,\n",
        "        _ => 0\n",
        "    };\n",
        "    if match (flag) { _ => true } {}\n",
        "    while match (flag) { _ => false } {}\n",
        "    for (; match (flag) { _ => true }; ) {}\n",
        "    match (x) {\n",
        "        Opt::Some(v) => { ping(v); },\n",
        "        Opt::None() => { pong(); },\n",
        "    }\n",
        "    match (x) { _ => ping(1), };\n",
        "    defer match (x) {\n",
        "        Opt::Some(_) => { cleanup(); },\n",
        "        _ => {},\n",
        "    }\n",
        "    defer match (x) { _ => cleanup(), };\n",
        "    return a + b;\n",
        "}\n",
    );
    let program = parse_ok(source);
    let stmts = &program.functions[0].body.statements;

    let Statement::Let { value: expr_a, .. } = &stmts[0] else {
        panic!("expected let statement");
    };
    let Expression::Match { arms, .. } = expr_a else {
        panic!("expected expression match: {expr_a:?}");
    };
    assert_eq!(arms.len(), 2);
    assert!(matches!(
        &arms[0].pattern,
        Pattern::Variant { variant, payload, .. }
            if variant.value == "Some" && matches!(payload.as_slice(), [Pattern::Binding(id)] if id.value == "v")
    ));
    let span_a = expr_a.span();
    assert!(&source[span_a.start..span_a.end].starts_with("match (x)"));
    assert!(&source[span_a.start..span_a.end].ends_with('}'));

    let Statement::Let {
        value: Expression::Match { arms: arms_b, .. },
        ..
    } = &stmts[1]
    else {
        panic!("expected expression match in second let");
    };
    assert!(matches!(
        &arms_b[0].pattern,
        Pattern::Variant {
            type_name: TypeSyntax::Named { module: Some(m), name, .. },
            variant,
            payload,
            ..
        } if m == "mod_a" && name == "Pair" && variant.value == "Two"
            && matches!(payload.as_slice(), [Pattern::Binding(_), Pattern::Wildcard(_), Pattern::Binding(_)])
    ));
    assert!(matches!(arms_b[1].pattern, Pattern::Wildcard(_)));

    assert!(matches!(
        &stmts[2],
        Statement::Expression {
            expression: Expression::If { condition, .. },
            ..
        } if matches!(&**condition, Expression::Match { .. })
    ));
    assert!(matches!(
        &stmts[3],
        Statement::While {
            condition: Expression::Match { .. },
            ..
        }
    ));
    assert!(matches!(
        &stmts[4],
        Statement::For {
            condition: Some(Expression::Match { .. }),
            ..
        }
    ));
    assert!(matches!(
        &stmts[5],
        Statement::Match { arms, .. } if arms.len() == 2
    ));
    assert!(matches!(
        &stmts[6],
        Statement::Expression {
            expression: Expression::Match { .. },
            ..
        }
    ));
    assert!(matches!(
        &stmts[7],
        Statement::Defer {
            body: DeferBody::Statement(inner),
            ..
        } if matches!(&**inner, Statement::Match { .. })
    ));
    assert!(matches!(
        &stmts[8],
        Statement::Defer {
            body: DeferBody::Statement(inner),
            ..
        } if matches!(&**inner, Statement::Expression { expression: Expression::Match { .. }, .. })
    ));
}

#[test]
fn empty_mixed_and_malformed_match_arms_are_rejected_and_recover() {
    for source in [
        "fn f() { match (1) {} }",
        "fn f() { let x: i32 = match (1) {}; }",
        "fn f() { if (match (1) {}) {} }",
        "fn f(x: i32) { match (x) { _ => 1, _ => { 2; }, }; }",
        "fn f(x: i32) { match (x) { _ => { 1; }, _ => 2, } }",
        "fn f(x: i32) { let y: i32 = match (x) { _ => { 1; }, }; }",
        "fn f(x: i32) { match (x) { _ => { 1; } _ => { 2; } } }",
        "fn f(x: i32) -> i32 { return match (x) { Opt::Some => 1 }; }",
        "fn f(x: i32) -> i32 { return match (x) { _ 1 }; }",
    ] {
        let (_, diagnostics) = parse(source);
        assert!(
            !diagnostics.is_empty(),
            "expected parser diagnostic for: {source}"
        );
        let failure = compile(CompileInput {
            source_name: "invalid-match.cyt",
            source,
        })
        .unwrap_err();
        assert!(!failure.diagnostics.is_empty(), "{source}");
    }

    let recovery_source = "fn broken() { let a: i32 = match (1) {}; } enum After { Zero } fn ok() -> i32 { return 0; }";
    let (program, diagnostics) = parse(recovery_source);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(program.enums.len(), 1);
    assert_eq!(program.enums[0].name.value, "After");
    assert_eq!(program.functions.len(), 1);
    assert_eq!(program.functions[0].name.value, "ok");
}

#[test]
fn parsed_match_compiles_for_expression_statement_and_defer_positions() {
    for source in [
        "enum Flag { On, Off } fn f(flag: Flag) -> i32 { return match (flag) { _ => 1 }; }",
        "enum Flag { On, Off } fn f(flag: Flag) { match (flag) { _ => { let y: i32 = 1; }, } }",
        "enum Flag { On, Off } fn f(flag: Flag) { defer match (flag) { _ => {}, }; }",
        "enum E { V(i32) } fn f(e: E) -> i32 { return match (e) { E::V(ref) => ref }; }",
    ] {
        let _ = parse_ok(source);
        let c = compile(CompileInput {
            source_name: "match-compiled.cyt",
            source,
        })
        .unwrap_or_else(|failure| panic!("{source}: {failure:?}"));
        assert!(!c.is_empty(), "{source}");
    }
}

#[test]
fn literal_pattern_on_integer_scrutinee_reports_a_missing_value() {
    let failure = compile(CompileInput {
        source_name: "match-integer-scrutinee.cyt",
        source: "fn f(x: i32) -> i32 { return match (x) { 1 => 1 }; }",
    })
    .unwrap_err();
    assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
    assert_eq!(
        failure.diagnostics[0].message,
        "non-exhaustive `match`: `0` is not covered"
    );
}

#[test]
fn general_match_patterns_report_missing_values_and_unreachable_alternatives() {
    for (source, expected) in [
        (
            "enum Inner { Item(i32) } enum E { V(Inner), Empty } fn f(e: E) -> i32 { return match (e) { E::V(Inner::Item(x)) => x }; }",
            &[
                "non-exhaustive `match` on enum `E`: missing variant(s): Empty; `E::Empty()` is not covered",
            ][..],
        ),
        (
            "enum E { V(i32) } fn f(e: E) -> E { match (e) { _ => { return E::V(0); }, x | x => { return x; } } }",
            &["unreachable pattern", "unreachable pattern"][..],
        ),
    ] {
        let failure = compile(CompileInput {
            source_name: "match-general-pattern.cyt",
            source,
        })
        .unwrap_err();
        let messages: Vec<_> = failure
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        assert_eq!(messages, expected, "{source}");
    }
}

#[test]
fn a_whole_enum_can_be_bound_in_a_match_arm() {
    compile(CompileInput {
        source_name: "match-whole-enum.cyt",
        source: "enum E { V(i32) } fn f(e: E) -> E { return match (e) { x => x }; }",
    })
    .unwrap();
}

#[test]
fn general_match_patterns_report_invalid_patterns() {
    let failure = compile(CompileInput {
        source_name: "match-invalid-patterns.cyt",
        source: "enum E { V(i32) } fn f(e: E) -> i32 { return match (e) { E::Missing(x) => x, _ => 0, (x, _) => x }; }",
    })
    .unwrap_err();
    let messages: Vec<_> = failure
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "enum `E` has no variant `Missing`",
            "a tuple pattern cannot match `E`"
        ]
    );
}

#[test]
fn general_match_patterns_preserve_arm_body_diagnostics() {
    let failure = compile(CompileInput {
        source_name: "match-invalid-arm-body.cyt",
        source: "enum E { V } fn f(e: E) -> i32 { return match (e) { x => true }; }",
    })
    .unwrap_err();
    assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
    assert_eq!(
        failure.diagnostics[0].message,
        "expected `i32`, found `bool`"
    );
}

#[test]
fn invalid_match_semantics_fail_without_compilation_guard_noise() {
    let source = "enum Choice { Value(i32), Empty } fn f(c: Choice) -> i32 { return match (c) { Choice::Value(x) => 1 }; }";
    let failure = compile(CompileInput {
        source_name: "match-non-exhaustive.cyt",
        source,
    })
    .unwrap_err();
    assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
    assert!(
        failure.diagnostics[0].message.contains("Empty"),
        "{:?}",
        failure.diagnostics
    );
    assert!(
        !failure.diagnostics[0].message.contains("not yet supported"),
        "{:?}",
        failure.diagnostics
    );
}

#[test]
fn nonexhaustive_match_still_reports_use_of_consumed_subject() {
    for source in [
        "#[move] enum Flag { On, Off } fn eat(flag: Flag) {} fn f(flag: Flag) { match (flag) { Flag::On() => {} } eat(flag); }",
        "#[move] enum Flag { On, Off } fn eat(flag: Flag) {} fn noop() {} fn f(flag: Flag) { let result = match (flag) { Flag::On() => noop() }; eat(flag); }",
        "struct Wrap<T> { value: T } #[move] enum Flag { On, Off } fn eat(flag: Flag) {} fn f(flag: Flag, wrapper: Wrap<i32>) { match (flag) { Flag::On() => {} } eat(flag); }",
        "#[move] enum Flag { On, Off } fn eat(flag: Flag) {} fn f<T>(flag: Flag, value: T) { match (flag) { Flag::On() => {} } eat(flag); }",
    ] {
        let failure = compile(CompileInput {
            source_name: "match-non-exhaustive-move.cyt",
            source,
        })
        .unwrap_err();
        let messages: Vec<_> = failure
            .diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .collect();
        assert_eq!(
            messages,
            [
                "non-exhaustive `match` on enum `Flag`: missing variant(s): Off; `Flag::Off()` is not covered",
                "use of moved value",
            ]
        );
    }
}

#[test]
fn unreachable_match_arm_still_reports_ownership_errors() {
    let source = "#[move] enum Flag { On, Off } fn eat(flag: Flag) {} fn f(flag: Flag) { match (flag) { _ => {}, Flag::On() => { eat(flag); } } }";
    let failure = compile(CompileInput {
        source_name: "match-unreachable-move.cyt",
        source,
    })
    .unwrap_err();
    let messages: Vec<_> = failure
        .diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(messages, ["unreachable `match` arm", "use of moved value"]);
}

#[test]
fn nonexhaustive_unit_match_reports_only_missing_coverage() {
    let source = "#[move] enum Flag { On, Off } fn noop() {} fn f(flag: Flag) { let result = match (flag) { Flag::On() => noop() }; }";
    let failure = compile(CompileInput {
        source_name: "match-non-exhaustive-unit.cyt",
        source,
    })
    .unwrap_err();
    let [coverage] = failure.diagnostics.as_slice() else {
        panic!("expected one diagnostic: {:?}", failure.diagnostics);
    };
    assert_eq!(
        coverage.message,
        "non-exhaustive `match` on enum `Flag`: missing variant(s): Off; `Flag::Off()` is not covered"
    );
    assert_eq!(
        &source[coverage.span.start..coverage.span.end],
        "match (flag) { Flag::On() => noop() }"
    );
}
