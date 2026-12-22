use cytlus::ast::Program;
use cytlus::diagnostic::{Diagnostic, Span};
use cytlus::lexer::Lexer;
use cytlus::modules::{InMemoryModuleSource, load_program};
use cytlus::parser::Parser;
use cytlus::{CompileInput, compile};

fn parse(source: &str) -> (Program, Vec<Diagnostic>) {
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    (program, parser.diagnostics)
}

fn rejected(source: &str, span: Span, message: &str) -> Program {
    let (program, diagnostics) = parse(source);
    assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
    assert_eq!(diagnostics[0].span, span, "{source}");
    assert!(
        diagnostics[0].message.contains(message),
        "{source}: {diagnostics:?}"
    );
    let failure = compile(CompileInput {
        source_name: "move.cyt",
        source,
    })
    .expect_err("invalid move attributes must prevent C output");
    assert_eq!(failure.diagnostics, diagnostics, "{source}");
    assert!(
        program.functions.iter().any(|f| f.name.value == "later"),
        "{source}"
    );
    program
}

#[test]
fn move_attribute_accepts_empty_public_and_nonempty_structs() {
    for source in [
        "#[move] struct Empty {}",
        "#[move] pub struct Empty {}",
        "#[move] struct Handle { value: i32 }",
    ] {
        let (program, diagnostics) = parse(source);
        assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
        assert_eq!(program.structs.len(), 1);
        assert_eq!(program.structs[0].move_span, Some(Span::new(0, 7)));
        assert_eq!(program.structs[0].public.is_some(), source.contains("pub"));
    }
}

#[test]
fn move_and_repr_c_attributes_parse_in_either_order() {
    for source in [
        "#[move] #[repr(C)] pub struct Handle { value: i32 }",
        "#[repr(C)] #[move] pub struct Handle { value: i32 }",
    ] {
        let (program, diagnostics) = parse(source);
        assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
        assert_eq!(program.structs.len(), 1);
        let start = source.find("#[repr(C)]").unwrap();
        assert_eq!(
            program.structs[0].repr_c,
            Some(Span::new(start, start + 10))
        );
        let start = source.find("#[move]").unwrap();
        assert_eq!(
            program.structs[0].move_span,
            Some(Span::new(start, start + 7))
        );
    }
}

#[test]
fn malformed_move_attributes_report_one_token_and_preserve_later_declarations() {
    for (prefix, offending) in [
        ("#[move()]", "("),
        ("#[move(x)]", "("),
        ("#[move = true]", "="),
        ("#[move,]", ","),
        ("#[move", "fn"),
    ] {
        let source = format!("{prefix}\nfn later() {{}}\nstruct Later {{}}");
        let start = source.find(offending).unwrap();
        let program = rejected(
            &source,
            Span::new(start, start + offending.len()),
            "`]` after `move`",
        );
        assert_eq!(program.structs[0].name.value, "Later");
        assert!(program.structs[0].move_span.is_none());
    }
}

#[test]
fn duplicate_move_attributes_report_each_extra_hash_and_recover() {
    let source =
        "#[move] #[move] #[move] struct Invalid {}\nfn later() {}\n#[move] struct Later {}";
    let (program, diagnostics) = parse(source);
    assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    for (diagnostic, start) in diagnostics.iter().zip([8, 16]) {
        assert_eq!(diagnostic.message, "duplicate `#[move]` attribute");
        assert_eq!(diagnostic.span, Span::new(start, start + 1));
    }
    assert!(program.functions.iter().any(|f| f.name.value == "later"));
    assert!(program.structs.iter().any(|s| s.name.value == "Later"));
    assert!(
        compile(CompileInput {
            source_name: "move.cyt",
            source
        })
        .is_err()
    );
}

#[test]
fn misplaced_move_attributes_report_the_hash_and_recover() {
    for (prefix, message) in [
        (
            "#[move] fn invalid() {}",
            "`#[move]` is only allowed before a top-level struct definition",
        ),
        (
            "#[move] extern \"C\" fn external();",
            "`#[move]` is only allowed before a top-level struct definition",
        ),
        (
            "#[move] let value = 1;",
            "`#[move]` is only allowed before a top-level struct definition",
        ),
        (
            "struct Invalid { #[move] value: i32 }",
            "expected a field name, found `#`",
        ),
        (
            "struct Invalid { value: #[move] i32 }",
            "expected a field type, found `#`",
        ),
        (
            "fn invalid(value: #[move] i32) {}",
            "expected a parameter type, found `#`",
        ),
        (
            "fn invalid() -> #[move] i32 { return 0; }",
            "expected a return type after `->`, found `#`",
        ),
        (
            "fn invalid() { #[move] let value = 1; }",
            "expected `}` to close the block, found `#`",
        ),
        (
            "fn invalid() { let value = #[move] 1; }",
            "expected an expression, found `#`",
        ),
        (
            "fn invalid() { return #[move] 1; }",
            "expected an expression, found `#`",
        ),
        (
            "fn invalid() { #[move] struct Nested {} }",
            "expected `}` to close the block, found `#`",
        ),
    ] {
        let source = format!("{prefix}\nfn later() {{}}\n#[move] struct Later {{}}");
        let start = source.find('#').unwrap();
        let program = rejected(&source, Span::new(start, start + 1), message);
        assert!(
            program.structs.iter().any(|s| s.name.value == "Later"),
            "{source}"
        );
    }
}

#[test]
fn move_attribute_without_a_target_is_one_diagnostic() {
    let (_, diagnostics) = parse("#[move]");
    assert_eq!(
        diagnostics,
        [Diagnostic::new(
            "`#[move]` is only allowed before a top-level struct definition",
            Span::new(0, 1),
        )]
    );
}

#[test]
fn nested_move_structs_recover_through_all_enclosing_blocks_in_either_attribute_order() {
    for prefix in [
        "fn bad() { if true { #[move] struct Inner {} } }",
        "fn bad() { if true { while true { #[move] struct Inner {} } } }",
        "fn bad() { #[move] #[repr(C)] struct Inner { n: i32 } }",
        "fn bad() { #[repr(C)] #[move] struct Inner { n: i32 } }",
        "fn bad() { if true { #[repr(C)] #[move] struct Inner { n: i32 } } }",
    ] {
        let source = format!("{prefix}\n#[move] struct Later {{}}\nfn later() {{}}");
        let start = source.find('#').unwrap();
        let program = rejected(
            &source,
            Span::new(start, start + 1),
            "expected `}` to close the block, found `#`",
        );
        let later = program
            .structs
            .iter()
            .find(|s| s.name.value == "Later")
            .unwrap();
        let start = source.rfind("#[move]").unwrap();
        assert_eq!(later.move_span, Some(Span::new(start, start + 7)));
    }
}

#[test]
fn mixed_move_attribute_groups_on_fields_keep_one_diagnostic_in_either_order() {
    for prefix in [
        "struct Bad { #[move] #[repr(C)] field: i32 }",
        "struct Bad { #[repr(C)] #[move] field: i32 }",
    ] {
        let source = format!("{prefix}\n#[move] struct Later {{}}\nfn later() {{}}");
        let start = source.find('#').unwrap();
        let program = rejected(
            &source,
            Span::new(start, start + 1),
            "expected a field name, found `#`",
        );
        assert!(program.structs.iter().any(|s| s.name.value == "Later"));
    }
}

#[test]
fn pub_before_move_attribute_is_rejected_and_recovers() {
    rejected(
        "pub #[move] struct Invalid {}\nfn later() {}",
        Span::new(0, 3),
        "`pub` must come after the attributes",
    );
}

#[test]
fn move_recovery_keeps_independent_diagnostics_and_later_attributes() {
    for (prefix, message) in [
        (
            "struct Invalid { #[move] value: i32 }",
            "expected a field name, found `#`",
        ),
        (
            "struct Invalid { #[repr(C)] #[move] value: i32 }",
            "expected a field name, found `#`",
        ),
        (
            "fn bad() { if true { #[move] struct Inner {} } }",
            "expected `}` to close the block, found `#`",
        ),
        (
            "fn bad() { if true { #[repr(C)] #[move] struct Inner { n: i32 } } }",
            "expected `}` to close the block, found `#`",
        ),
    ] {
        let source = format!(
            "{prefix}\nfn broken() {{ let = 1; }}\nfn later() {{}}\n#[move] struct Later {{}}"
        );
        let (program, diagnostics) = parse(&source);
        let hash = source.find('#').unwrap();
        let equals = source.find('=').unwrap();
        assert_eq!(
            diagnostics,
            [
                Diagnostic::new(message, Span::new(hash, hash + 1)),
                Diagnostic::new(
                    "expected a variable name after `let`, found `=`",
                    Span::new(equals, equals + 1)
                ),
            ]
        );
        let later = program
            .structs
            .iter()
            .find(|s| s.name.value == "Later")
            .unwrap();
        let start = source.rfind("#[move]").unwrap();
        assert_eq!(later.move_span, Some(Span::new(start, start + 7)));
        assert!(program.functions.iter().any(|f| f.name.value == "later"));
        let failure = compile(CompileInput {
            source_name: "move.cyt",
            source: &source,
        })
        .unwrap_err();
        assert_eq!(failure.diagnostics, diagnostics);
    }
}

#[test]
fn damaged_declarations_preserve_later_move_attribute_spans() {
    for prefix in [
        "#[move",
        "#[move] struct 1 {}",
        "fn broken() { let value = 1;",
        "struct Broken { value:",
        "#[move] #[export] fn invalid() {}",
        "#[export] #[move] struct Invalid {}",
    ] {
        let source = format!("{prefix}\n#[move] pub struct Later {{}}\nfn later() {{}}");
        let (program, diagnostics) = parse(&source);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        let later = program
            .structs
            .iter()
            .find(|s| s.name.value == "Later")
            .unwrap();
        let start = source.rfind("#[move]").unwrap();
        assert_eq!(
            later.move_span,
            Some(Span::new(start, start + 7)),
            "{source}"
        );
        assert!(later.public.is_some());
        assert!(program.functions.iter().any(|f| f.name.value == "later"));
        assert!(
            compile(CompileInput {
                source_name: "move.cyt",
                source: &source
            })
            .is_err()
        );
    }
}

#[test]
fn incomplete_and_lexically_invalid_move_attributes_do_not_cascade() {
    let (_, diagnostics) = parse("#[move");
    assert_eq!(
        diagnostics,
        [Diagnostic::new(
            "expected `]` after `move` (no arguments or value), found end of input",
            Span::new(6, 6),
        )]
    );
    let source = "#[move @]\nfn later() {}\n#[move] struct Later {}";
    let program = rejected(source, Span::new(7, 8), "unknown character");
    assert_eq!(program.structs[0].name.value, "Later");
    assert!(program.structs[0].move_span.is_some());
}

#[test]
fn move_stays_an_ordinary_identifier() {
    for source in [
        "struct move { move: i32 }\nfn main() -> i32 { let value = move { move: 1 }; return value.move; }",
        "fn move(move: i32) -> i32 { return move; }\nfn main() -> i32 { let result = move(1); let move = result; return move; }",
    ] {
        let (_, diagnostics) = parse(source);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let result = compile(CompileInput {
            source_name: "move.cyt",
            source,
        });
        assert!(result.is_ok(), "{source}: {result:?}");
    }
}

#[test]
fn module_loading_preserves_move_attribute_and_visibility() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", "import handles;\nstruct Local {}\n");
    sources.add_file("handles.cyt", "#[move] pub struct Handle { value: i32 }\n");
    let loaded =
        load_program("root.cyt", &sources).expect("move attribute must load from a module");
    let handle = loaded
        .program
        .structs
        .iter()
        .find(|s| s.name.value == "Handle")
        .unwrap();
    assert_ne!(handle.module.0, 0);
    assert!(handle.public.is_some());
    let (file, span) = loaded.sources.locate(handle.move_span.unwrap());
    assert_eq!(file.display_path, "handles.cyt");
    assert_eq!(span, Span::new(0, 7));
    let local = loaded
        .program
        .structs
        .iter()
        .find(|s| s.name.value == "Local")
        .unwrap();
    assert!(local.move_span.is_none());
}

fn semantic_rejection(source: &str, offending: &str, message: &str) {
    let failure = compile(CompileInput {
        source_name: "move.cyt",
        source,
    })
    .expect_err("invalid move declarations must prevent C output");
    assert_eq!(failure.diagnostics.len(), 1, "{source}: {failure:?}");
    let start = source.find(offending).unwrap();
    assert_eq!(
        failure.diagnostics[0].span,
        Span::new(start, start + offending.len()),
        "{source}"
    );
    assert_eq!(failure.diagnostics[0].message, message, "{source}");
}

const FLOW_PRELUDE: &str = "#[move] struct Handle { n: i32 }\nstruct Pair { item: Handle, n: i32 }\nfn make() -> Handle { return Handle { n: 1 }; }\nfn consume(x: Handle) {}\nfn count(x: Handle) -> i32 { return 1; }\nfn two(x: Handle, y: Handle) {}\nfn mix(n: i32, x: Handle) {}\nfn reversed(x: Handle, n: i32) {}\n";

fn flow_rejection(function: &str, offending: &str, message: &str) {
    let source = format!("{FLOW_PRELUDE}{function}");
    let failure = compile(CompileInput {
        source_name: "flow.cyt",
        source: &source,
    })
    .expect_err("ownership violations must prevent C output");
    assert_eq!(failure.diagnostics.len(), 1, "{source}: {failure:?}");
    let start = source.rfind(offending).unwrap();
    assert_eq!(
        failure.diagnostics[0].span,
        Span::new(start, start + offending.len()),
        "{source}"
    );
    assert_eq!(failure.diagnostics[0].message, message, "{source}");
}

#[test]
fn straight_line_consumption_sites_reject_the_next_use() {
    for statement in [
        "let y = x;",
        "let mut y = make(); y = x;",
        "consume(x);",
        "let p = Pair { item: x, n: 0 };",
        "x;",
    ] {
        flow_rejection(
            &format!("fn run(x: Handle) {{ {statement} consume(x); }}"),
            "x",
            "use of moved value",
        );
    }
    flow_rejection(
        "fn run(x: Handle) -> Handle { consume(x); return x; }",
        "x",
        "use of moved value",
    );
    flow_rejection(
        "fn run(x: Handle) { let y = x; consume(y); consume(x); }",
        "x",
        "use of moved value",
    );
}

#[test]
fn named_constants_do_not_disable_ownership_checks() {
    let prefix = "const K: i32 = 1; const FLAG: bool = true; #[move] struct Handle { n: i32 } \
        fn eat(h: Handle) {} fn read(h: &Handle, n: i32) {} ";
    let bodies = [
        ("let x = K; eat(h); $eat(h);", "x"),
        ("eat(h); $eat(h); defer record(K);", "K"),
        ("let mut x: i32 = 0; x = K; eat(h); $eat(h);", "x"),
        (
            "let mut a: [i32; 2] = [K, 2]; a[K] = K; a[0] += K; eat(h); $eat(h);",
            "a[K]",
        ),
        ("while FLAG { eat(h); $eat(h); break; }", "-K"),
        ("for i in 0..K { defer read(&h, K); $eat(h); }", "K + 1"),
        (
            "if FLAG { eat(h); } $eat(h);",
            "match (K) { 1 => K, _ => 0 }",
        ),
        (
            "let x = if FLAG { K } else { 0 }; eat(h); $eat(h);",
            "x as i32",
        ),
    ];
    for (body, result) in bodies {
        let body = format!("{body} return {result};");
        let clean = body
            .replacen("eat(h); $eat(h);", "eat(h);", 1)
            .replace("$eat(h);", "")
            .replace("if FLAG { eat(h); }", "eat(h);");
        for (open, close) in [
            ("fn run(h: Handle) -> i32 {", "} fn main() {}"),
            (
                "fn run<T>(h: Handle, value: T) -> i32 {",
                "} fn main() { run::<i32>(Handle { n: 1 }, 2); }",
            ),
            (
                "fn main() -> i32 { let f = fn() -> i32 { let h = Handle { n: 1 };",
                "}; return f(); }",
            ),
        ] {
            let record = "fn record(n: i32) {} ";
            let valid = format!("{prefix}{record}{open} {clean} {close}");
            compile(CompileInput {
                source_name: "move.cyt",
                source: &valid,
            })
            .unwrap_or_else(|failure| panic!("{valid}: {:?}", failure.diagnostics));

            let marked = format!("{prefix}{record}{open} {body} {close}");
            let start = marked.find('$').unwrap() + "eat(".len();
            let source = marked.replace('$', "");
            let failure = compile(CompileInput {
                source_name: "move.cyt",
                source: &source,
            })
            .expect_err(&source);
            assert_eq!(failure.diagnostics.len(), 1, "{source}: {failure:?}");
            assert_eq!(
                failure.diagnostics[0].span,
                Span::new(start, start + 1),
                "{source}"
            );
        }
    }
}

#[test]
fn moves_follow_argument_and_field_evaluation_order() {
    for function in [
        "fn run(x: Handle) { two(x, x); }",
        "fn run(x: Handle) { reversed(x, x.n); }",
        "fn run(x: Handle) { let p = Pair { item: x, n: x.n }; }",
        "fn run(x: Handle) { let n = count(x) + x.n; }",
        "fn run(x: Handle) { let n = wrapping_add(count(x), x.n); }",
        "fn run(x: Handle) { let a: [i32; 2] = [count(x), x.n]; }",
        "fn run(x: Handle) { let a = 1 + count(x); consume(x); }",
    ] {
        let offending = if function.contains("x.n") { "x.n" } else { "x" };
        flow_rejection(function, offending, "use of moved value");
    }
}

#[test]
fn mutable_whole_values_can_be_reinitialized_without_reading_the_old_value() {
    for function in [
        "fn run() { let mut x = make(); consume(x); x = make(); consume(x); }",
        "fn run() { let mut x = make(); x = x; consume(x); }",
        "fn run() { let mut x = make(); x = make(); consume(x); }",
        "fn run() { let mut x = make(); x.n = 2; let n = x.n; consume(x); }",
        "fn run(x: Handle) { mix(x.n, x); }",
        "fn run(x: Handle) { let p = Pair { n: x.n, item: x }; p; }",
        "fn run() -> Handle { return make(); }",
        "fn run(x: Handle) -> Handle { return x; }",
        "fn run() { consume(make()); make(); let x = make(); }",
    ] {
        let source = format!("{FLOW_PRELUDE}{function}");
        compile(CompileInput {
            source_name: "flow.cyt",
            source: &source,
        })
        .unwrap_or_else(|e| panic!("{source}: {e:?}"));
    }
    flow_rejection(
        "fn run() { let mut x = make(); consume(x); x = x; }",
        "x",
        "use of moved value",
    );
}

#[test]
fn move_fields_cannot_be_taken_or_replaced_even_from_temporaries() {
    for function in [
        "fn run(p: Pair) { consume(p.item); }",
        "fn run(p: &Pair) { consume(p.item); }",
        "fn run(p: &mut Pair) { consume(p.item); }",
        "fn run() { let p = Pair { item: make(), n: 0 }; consume(p.item); }",
    ] {
        flow_rejection(function, "p.item", "cannot move a field out of a struct");
    }
    flow_rejection(
        "fn pair() -> Pair { return Pair { item: make(), n: 0 }; } fn run() { consume(pair().item); }",
        "pair().item",
        "cannot move a field out of a struct",
    );
    flow_rejection(
        "fn run() { consume(Pair { item: make(), n: 0 }.item); }",
        "Pair { item: make(), n: 0 }.item",
        "cannot move a field out of a struct",
    );
    for function in [
        "fn run() { let mut p = Pair { item: make(), n: 0 }; p.item = make(); }",
        "fn run(p: &mut Pair) { p.item = make(); }",
    ] {
        flow_rejection(function, "p.item", "cannot replace a move field");
    }
}

#[test]
fn moved_roots_reject_copy_field_reads_writes_and_borrowing() {
    for (function, site) in [
        ("fn run(x: Handle) { consume(x); x.n; }", "x.n"),
        (
            "fn run() { let mut x = make(); consume(x); x.n = 2; }",
            "x.n",
        ),
        ("fn run() { let mut x = make(); x.n = count(x); }", "x.n"),
        (
            "fn read(x: &Handle) {} fn run(x: Handle) { consume(x); read(&x); }",
            "x",
        ),
    ] {
        flow_rejection(function, site, "use of moved value");
    }
}

#[test]
fn move_reassignment_preserves_existing_mutability_diagnostics() {
    for (function, message) in [
        (
            "fn run() { let x = make(); consume(x); x = make(); }",
            "cannot assign to immutable variable `x`",
        ),
        (
            "fn run(x: Handle) { consume(x); x = make(); }",
            "cannot assign to parameter `x`; parameters are immutable",
        ),
        (
            "fn run(p: Pair) { p.item = make(); }",
            "cannot assign to a field or element of parameter `p`; parameters are immutable",
        ),
    ] {
        flow_rejection(
            function,
            if function.contains("p.item") {
                "p.item"
            } else {
                "x"
            },
            message,
        );
    }
}

#[test]
fn index_evaluation_cannot_consume_the_root_before_a_copy_field_access() {
    for statement in [
        "r.items[index(r)] = 1;",
        "let n = r.items[index(r)];",
        "r.items[0] = index(r) as i32;",
    ] {
        let source = format!(
            "#[move] struct Resource {{ items: [i32; 1] }} fn index(r: Resource) -> u32 {{ return 0; }} fn run() {{ let mut r = Resource {{ items: [1] }}; {statement} }}"
        );
        let site = if statement.contains("items[index") {
            "r.items[index(r)]"
        } else {
            "r.items[0]"
        };
        semantic_rejection(&source, site, "use of moved value");
    }
}

#[test]
fn invalid_typed_functions_do_not_hide_independent_ownership_diagnostics() {
    let source = "#[move] struct Handle {} struct Invalid { n: Missing } fn invalid(x: Invalid) { x; x; } fn broken(x: Handle) { x; x; undefined(); } fn independent(x: Handle) { x; x; }";
    let failure = compile(CompileInput {
        source_name: "flow.cyt",
        source,
    })
    .unwrap_err();
    assert_eq!(failure.diagnostics.len(), 3, "{failure:?}");
    assert!(failure.diagnostics[0].message.contains("undefined type"));
    assert!(
        failure.diagnostics[1]
            .message
            .contains("undefined function")
    );
    assert_eq!(failure.diagnostics[2].message, "use of moved value");
    let start = source.rfind("x;").unwrap();
    assert_eq!(failure.diagnostics[2].span, Span::new(start, start + 1));
}

#[test]
fn deferred_functions_keep_independent_ownership_diagnostics() {
    for body in [
        "x; x; defer {}",
        "x; x; if true { defer {} }",
        "x; x; while false { defer {} }",
        "x; x; for (; false; ) { if true { defer {} } }",
    ] {
        let source = format!(
            "#[move] struct Handle {{}} fn unfinished(x: Handle) {{ {body} }} fn checked(x: Handle) {{ x; x; }}"
        );
        let failure = compile(CompileInput {
            source_name: "flow.cyt",
            source: &source,
        })
        .unwrap_err();
        assert_eq!(failure.diagnostics.len(), 2, "{source}: {failure:?}");
        for (diagnostic, (start, _)) in failure
            .diagnostics
            .iter()
            .zip(source.match_indices("x; x;"))
        {
            assert_eq!(diagnostic.message, "use of moved value");
            assert_eq!(diagnostic.span, Span::new(start + 3, start + 4));
        }
    }
}

#[test]
fn defer_protects_owned_values_used_by_value_reference_or_copy_field() {
    for deferred in [
        "defer consume(x);",
        "defer read(&x);",
        "defer { let n = x.n; }",
        "defer x.n = 2;",
        "defer if b { read(&x); }",
    ] {
        flow_rejection(
            &format!(
                "{REFERENCE_PRELUDE}fn run(b: bool) {{ let mut x = make(); {deferred} consume(x); }}"
            ),
            "x",
            "cannot move a value protected by defer",
        );
    }
    flow_rejection(
        &format!("{REFERENCE_PRELUDE}fn run(x: Handle) -> Handle {{ defer read(&x); return x; }}"),
        "x",
        "cannot move a value protected by defer",
    );
}

#[test]
fn defer_registers_without_consuming_and_executes_in_reverse_order() {
    for function in [
        "fn run(x: Handle) { defer consume(x); read(&x); }",
        "fn run(x: Handle) { defer consume(x); defer read(&x); }",
        "fn run(x: Handle) -> i32 { defer consume(x); return x.n; }",
        "fn run(x: Handle, b: bool) -> i32 { defer consume(x); if b { defer read(&x); return x.n; } return x.n; }",
    ] {
        control_acceptance(function);
    }
    for function in [
        "fn run(x: Handle) { defer read(&x); defer consume(x); }",
        "fn run(x: Handle) { defer consume(x); defer consume(x); }",
        "fn run(x: Handle, b: bool) { defer read(&x); if b { defer consume(x); } }",
    ] {
        flow_rejection(
            &format!("{REFERENCE_PRELUDE}{function}"),
            "x",
            "cannot move a value protected by defer",
        );
    }
}

#[test]
fn defer_checks_capture_availability_at_registration_without_duplicate_execution_errors() {
    for function in [
        "fn run(x: Handle) { consume(x); defer read(&x); }",
        "fn run() { let mut x = make(); consume(x); defer { let n = x.n; } }",
        "fn run() { let mut x = make(); consume(x); defer { let n = x.n; } x = make(); }",
        "fn run() { let mut x = make(); consume(x); defer x.n = 2; }",
    ] {
        let offending = if function.contains("x.n") { "x.n" } else { "x" };
        flow_rejection(
            &format!("{REFERENCE_PRELUDE}{function}"),
            offending,
            "use of moved value",
        );
    }
}

#[test]
fn defer_internal_locals_and_shadowing_do_not_capture_outer_bindings() {
    for function in [
        "fn run() { defer { let y = make(); consume(y); } }",
        "fn run(x: Handle) { defer { let x = make(); consume(x); } consume(x); }",
        "fn run(x: Handle) { consume(x); defer { let x = make(); consume(x); } }",
        "fn run(x: Handle) -> Handle { defer { let y = make(); consume(y); } return x; }",
        "fn run(b: bool) { defer { if b { let x = make(); consume(x); } } }",
        "fn run(b: bool) { defer { while b { let x = make(); consume(x); } } }",
        "fn run(x: Handle) { defer { read(&x); if true { let x = make(); consume(x); } } }",
    ] {
        control_acceptance(function);
    }
    flow_rejection(
        "fn run() { defer { let x = make(); consume(x); consume(x); } }",
        "x",
        "use of moved value",
    );
}

#[test]
fn defer_whole_assignment_skips_the_old_value_but_rhs_usage_captures_it() {
    for function in [
        "fn run() { let mut x = make(); defer x = make(); consume(x); }",
        "fn run() { let mut x = make(); consume(x); defer x = make(); }",
        "fn run(b: bool) { let mut x = make(); if b { defer x = make(); consume(x); } consume(x); }",
        "fn run() -> Handle { let mut x = make(); defer x = make(); return x; }",
    ] {
        control_acceptance(function);
    }
    flow_rejection(
        "fn run() { let mut x = make(); defer x = x; consume(x); }",
        "x",
        "cannot move a value protected by defer",
    );
}

#[test]
fn protected_values_allow_reinitialization_and_copy_field_updates() {
    for function in [
        "fn run() { let mut x = make(); defer read(&x); x = make(); x.n = 3; }",
        "fn run() { let mut x = make(); defer consume(x); x = make(); x.n = 3; }",
        "fn run(x: &Handle) { defer read(&x); let n = x.n; }",
        "fn run(x: &mut Handle) { defer { x.n = 3; read(&x); } update(&mut x); }",
        "fn run(p: &mut Pair) { defer { p.item.n = 3; read(&p.item); } }",
    ] {
        control_acceptance(function);
    }
}

#[test]
fn defer_body_consumption_reaches_the_outer_continuation_and_branch_state_is_isolated() {
    for function in [
        "fn run(x: Handle, b: bool) { if b { defer consume(x); } consume(x); }",
        "fn run(x: Handle, b: bool) { if b {} else { defer consume(x); } consume(x); }",
    ] {
        flow_rejection(function, "x", "use of moved value");
    }
    control_acceptance(
        "fn run(x: Handle, b: bool) { if b { defer consume(x); } else { consume(x); } }",
    );
    flow_rejection(
        &format!(
            "{REFERENCE_PRELUDE}fn run(x: Handle, b: bool) -> i32 {{ defer read(&x); if b {{ return 0; }} consume(x); return 0; }}"
        ),
        "x",
        "cannot move a value protected by defer",
    );
}

#[test]
fn loop_body_defers_run_before_update_and_frames_do_not_accumulate() {
    for function in [
        "fn run(b: bool) { let mut x = make(); for (; b; x = make()) { defer consume(x); } consume(x); }",
        "fn run(b: bool) { let mut x = make(); while b { defer read(&x); x = make(); } consume(x); }",
        "fn run(b: bool) { while b { let x = make(); defer consume(x); } }",
        "fn run(b: bool) { for (; b; ) { let x = make(); defer consume(x); } }",
        "fn run(x: Handle, b: bool) -> i32 { while b { defer consume(x); return 0; } consume(x); return 0; }",
        "fn run(x: Handle, b: bool) -> i32 { defer consume(x); while b { return 0; } return 0; }",
    ] {
        control_acceptance(function);
    }
    flow_rejection(
        "fn run(x: Handle, b: bool) { while b { defer consume(x); } }",
        "x",
        "use of moved value",
    );
    flow_rejection(
        "fn run(x: Handle, b: bool) { for (; b; ) { defer consume(x); } }",
        "x",
        "use of moved value",
    );
}

#[test]
fn unreachable_execution_does_not_run_pending_or_remaining_defers() {
    for function in [
        "fn run(x: Handle) { defer { consume(x); consume(x); } while true {} }",
        "fn run(x: Handle) { defer { consume(x); consume(x); } defer { while true {} } }",
        "fn run(x: Handle) -> i32 { defer { consume(x); consume(x); } defer { while true {} } return 0; }",
        "fn run(x: Handle) -> i32 { return 0; defer { consume(x); consume(x); } }",
        "fn run(x: Handle, b: bool) { if b { defer { while true {} } consume(x); } consume(x); }",
    ] {
        control_acceptance(function);
    }
    flow_rejection(
        "fn hangs() -> i32 { while true {} return 0; } fn run(x: Handle) { defer consume(x); hangs(); consume(x); }",
        "x",
        "cannot move a value protected by defer",
    );
}

#[test]
fn defer_keeps_existing_nested_defer_return_and_shadowing_restrictions() {
    for (function, message) in [
        (
            "fn run(x: Handle) -> i32 { defer { return 0; } return 0; }",
            "`return` is not allowed inside `defer`",
        ),
        (
            "fn run(x: Handle) { defer { defer consume(x); } }",
            "`defer` is not allowed inside `defer`",
        ),
    ] {
        let source = format!(
            "{FLOW_PRELUDE}{function} fn independent(y: Handle) {{ consume(y); consume(y); }}"
        );
        let failure = compile(CompileInput {
            source_name: "defer.cyt",
            source: &source,
        })
        .unwrap_err();
        assert_eq!(failure.diagnostics.len(), 2, "{failure:?}");
        assert_eq!(failure.diagnostics[0].message, message);
        assert_eq!(failure.diagnostics[1].message, "use of moved value");
    }
    let source = format!(
        "{FLOW_PRELUDE}{REFERENCE_PRELUDE}fn run(x: Handle, b: bool) {{ defer read(&x); if b {{ let x = make(); consume(x); }} }}"
    );
    let failure = compile(CompileInput {
        source_name: "defer.cyt",
        source: &source,
    })
    .unwrap_err();
    assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
    assert_eq!(
        failure.diagnostics[0].message,
        "`x` is used by an earlier `defer` in this block and cannot be declared again"
    );
    let start = source.rfind("let x").unwrap() + 4;
    assert_eq!(failure.diagnostics[0].span, Span::new(start, start + 1));
}

#[test]
fn capture_scanning_includes_reference_indices_and_temporary_value_inputs() {
    flow_rejection(
        "fn passthrough(x: Handle) -> Handle { return x; } fn run(x: Handle) { defer { let n = passthrough(x).n; } consume(x); }",
        "x",
        "cannot move a value protected by defer",
    );
    flow_rejection(
        "#[move] struct Items { values: [i32; 1] } fn index(x: Handle) -> u32 { return 0; } fn see(n: &i32) {} fn run(x: Handle, r: Items) { defer see(&r.values[index(x)]); consume(x); }",
        "x",
        "cannot move a value protected by defer",
    );
}

fn control_acceptance(function: &str) {
    let source = format!("{FLOW_PRELUDE}{REFERENCE_PRELUDE}{function}");
    compile(CompileInput {
        source_name: "control.cyt",
        source: &source,
    })
    .unwrap_or_else(|e| panic!("{source}: {e:?}"));
}

#[test]
fn if_joins_reject_a_value_consumed_on_any_reaching_path() {
    for function in [
        "fn run(x: Handle, b: bool) { if b { consume(x); } consume(x); }",
        "fn run(x: Handle, b: bool) { if b {} else { consume(x); } consume(x); }",
        "fn run(x: Handle) { if false { consume(x); } consume(x); }",
        "fn run(x: Handle) { if true {} else { consume(x); } consume(x); }",
        "fn run(x: Handle, b: bool) { if b { consume(x); } if !b { consume(x); } }",
        "fn run(x: Handle, b: bool) { if b { if b { consume(x); } } consume(x); }",
    ] {
        flow_rejection(function, "x", "use of moved value");
    }
}

#[test]
fn if_branches_start_from_the_same_state_and_join_reinitialization() {
    for function in [
        "fn run(x: Handle, b: bool) { if b { consume(x); } else { consume(x); } }",
        "fn run(b: bool) { let mut x = make(); consume(x); if b { x = make(); } else { x = make(); } consume(x); }",
        "fn run(b: bool) { let mut x = make(); if b { consume(x); x = make(); } consume(x); }",
        "fn run(x: Handle) { if flag(x) { let y = make(); consume(y); } }",
    ] {
        control_acceptance(function);
    }
    for function in [
        "fn run(b: bool) { let mut x = make(); consume(x); if b { x = make(); } consume(x); }",
        "fn run(b: bool) { let mut x = make(); consume(x); if b {} else { x = make(); } consume(x); }",
        "fn run(x: Handle) { if flag(x) {} consume(x); }",
    ] {
        flow_rejection(
            &format!("{REFERENCE_PRELUDE}{function}"),
            "x",
            "use of moved value",
        );
    }
}

#[test]
fn returning_branches_do_not_reach_the_join() {
    for function in [
        "fn run(x: Handle, b: bool) -> i32 { if b { consume(x); return 0; } consume(x); return 0; }",
        "fn run(x: Handle, b: bool) -> i32 { if b {} else { consume(x); return 0; } consume(x); return 0; }",
        "fn run(x: Handle, b: bool) -> Handle { if b { return x; } return x; }",
        "fn run(x: Handle, b: bool) -> i32 { if b { consume(x); return 0; } else { consume(x); return 0; } consume(x); consume(x); }",
        "fn run(x: Handle) -> i32 { return 0; consume(x); consume(x); }",
        "fn run(x: Handle, b: bool) -> i32 { if b { return 0; consume(x); consume(x); } consume(x); return 0; }",
    ] {
        control_acceptance(function);
    }
}

#[test]
fn short_circuit_moves_and_reinitialization_join_inside_branches() {
    for operator in ["&&", "||"] {
        flow_rejection(
            &format!(
                "{REFERENCE_PRELUDE}fn run(x: Handle, b: bool) {{ if b {{ true {operator} flag(x); }} consume(x); }}"
            ),
            "x",
            "use of moved value",
        );
        control_acceptance(&format!(
            "fn run(b: bool) {{ let mut x = make(); if b {{ true {operator} flag(x); x = make(); }} consume(x); }}"
        ));
    }
}

#[test]
fn while_checks_the_second_iteration_and_the_zero_iteration_exit() {
    for function in [
        "fn run(x: Handle, b: bool) { while b { consume(x); } }",
        "fn run(x: Handle) { while true { consume(x); } }",
        "fn run(x: Handle, b: bool) { while b { if b { consume(x); } } }",
        "fn run(b: bool) { let mut x = make(); consume(x); while b { x = make(); } consume(x); }",
    ] {
        flow_rejection(function, "x", "use of moved value");
    }
    let source = format!(
        "{FLOW_PRELUDE}fn run(x: Handle, b: bool) {{ while b {{ let n = x.n; consume(x); }} }}"
    );
    let failure = compile(CompileInput {
        source_name: "control.cyt",
        source: &source,
    })
    .unwrap_err();
    assert_eq!(failure.diagnostics.len(), 2, "{failure:?}");
    assert!(
        failure
            .diagnostics
            .iter()
            .all(|d| d.message == "use of moved value")
    );
}

#[test]
fn loops_allow_reinitialized_values_return_paths_and_iteration_locals() {
    for function in [
        "fn run(b: bool) { let mut x = make(); while b { consume(x); x = make(); } consume(x); }",
        "fn run(x: Handle, b: bool) -> i32 { while b { consume(x); return 0; } consume(x); return 0; }",
        "fn run(x: Handle, b: bool) -> i32 { while b { if b { consume(x); return 0; } } consume(x); return 0; }",
        "fn run(x: Handle, b: bool) { while b { let x = make(); consume(x); } consume(x); }",
        "fn run(b: bool) { while b { let x = make(); consume(x); } }",
        "fn run(b: bool) { let mut x = make(); while b { while b { consume(x); x = make(); } } consume(x); }",
        "fn run(b: bool) { for (let mut x = make(); b; x = make()) { consume(x); } }",
        "fn run(x: Handle, b: bool) { for (let mut y = x; b; y = make()) { consume(y); } }",
        "fn run(b: bool) { let mut x = make(); for (; b; x = make()) { consume(x); } consume(x); }",
    ] {
        control_acceptance(function);
    }
}

#[test]
fn loop_conditions_and_updates_consume_in_runtime_order() {
    for function in [
        "fn run(x: Handle) { while flag(x) {} }",
        "fn run(x: Handle, b: bool) { for (; b; consume(x)) {} }",
        "fn run(x: Handle) { for (; flag(x); ) {} }",
        "fn run(x: Handle) { for (; false && flag(x); ) {} }",
    ] {
        flow_rejection(
            &format!("{REFERENCE_PRELUDE}{function}"),
            "x",
            "use of moved value",
        );
    }
    control_acceptance("fn run() { let mut x = make(); while flag(x) { x = make(); } }");
    control_acceptance("fn run() { let mut x = make(); for (; flag(x); x = make()) {} }");
    control_acceptance(
        "fn run(x: Handle, b: bool) -> i32 { for (; b; consume(x)) { return 0; } consume(x); return 0; }",
    );
    flow_rejection(
        &format!(
            "{REFERENCE_PRELUDE}fn run() {{ let mut x = make(); for (; flag(x); x = make()) {{ let n = x.n; }} }}"
        ),
        "x.n",
        "use of moved value",
    );
    flow_rejection(
        "fn run() { let mut x = make(); for (; false; x = make()) { consume(x); } consume(x); consume(x); }",
        "x",
        "use of moved value",
    );
}

#[test]
fn loop_update_consumption_reaches_the_next_body_without_duplicate_diagnostics() {
    let source = format!(
        "{FLOW_PRELUDE}fn run(x: Handle, b: bool) {{ for (; b; consume(x)) {{ let n = x.n; }} }}"
    );
    let failure = compile(CompileInput {
        source_name: "control.cyt",
        source: &source,
    })
    .unwrap_err();
    assert_eq!(failure.diagnostics.len(), 2, "{failure:?}");
    let update = source.find("x))").unwrap();
    let body = source.rfind("x.n").unwrap();
    for (diagnostic, span) in failure
        .diagnostics
        .iter()
        .zip([Span::new(update, update + 1), Span::new(body, body + 3)])
    {
        assert_eq!(diagnostic.message, "use of moved value");
        assert_eq!(diagnostic.span, span);
    }
}

#[test]
fn loop_condition_consumption_reaches_the_exit_and_return_does_not_hide_it() {
    for function in [
        "fn run(x: Handle) -> i32 { while flag(x) { return 0; } consume(x); return 0; }",
        "fn run(x: Handle) -> i32 { for (; flag(x); ) { return 0; } consume(x); return 0; }",
        "fn run(x: Handle) { for (let y = x; false; ) {} consume(x); }",
    ] {
        flow_rejection(
            &format!("{REFERENCE_PRELUDE}{function}"),
            "x",
            "use of moved value",
        );
    }
}

#[test]
fn for_scopes_remove_body_locals_before_update_and_initializer_locals_after_exit() {
    control_acceptance(
        "fn run(b: bool) { let mut x = make(); for (; b; x = make()) { let x = make(); consume(x); } consume(x); }",
    );
    control_acceptance(
        "fn run(x: Handle, b: bool) { for (let mut x = make(); b; x = make()) { consume(x); } consume(x); }",
    );
    control_acceptance(
        "fn run(b: bool) { for (let mut x = make(); b; x = make()) { let x = make(); consume(x); } }",
    );
    let source = format!(
        "{FLOW_PRELUDE}fn run(x: Handle, b: bool) {{ for (; b; consume(x)) {{ let x = make(); consume(x); }} }}"
    );
    let failure = compile(CompileInput {
        source_name: "control.cyt",
        source: &source,
    })
    .unwrap_err();
    assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
    assert_eq!(failure.diagnostics[0].message, "use of moved value");
    let start = source.find("x))").unwrap();
    assert_eq!(failure.diagnostics[0].span, Span::new(start, start + 1));
}

#[test]
fn only_literal_true_or_an_absent_for_condition_has_no_false_exit() {
    for looping in ["while true {}", "for (;;) {}", "for (; true; ) {}"] {
        control_acceptance(&format!(
            "fn run(x: Handle, b: bool) {{ if b {{ consume(x); {looping} }} consume(x); }}"
        ));
        control_acceptance(&format!(
            "fn run(x: Handle) {{ {looping} consume(x); consume(x); }}"
        ));
    }
    for looping in ["while !false {}", "for (; !false; ) {}", "while false {}"] {
        flow_rejection(
            &format!(
                "fn run(x: Handle, b: bool) {{ if b {{ consume(x); {looping} }} consume(x); }}"
            ),
            "x",
            "use of moved value",
        );
    }
}

#[test]
fn unreachable_control_flow_keeps_existing_name_type_and_return_validation() {
    for tail in ["undefined();", "let n: i32 = true;"] {
        let source = format!(
            "{FLOW_PRELUDE}fn run(x: Handle) {{ while true {{}} consume(x); consume(x); {tail} }}"
        );
        let failure = compile(CompileInput {
            source_name: "control.cyt",
            source: &source,
        })
        .unwrap_err();
        assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
        assert_ne!(failure.diagnostics[0].message, "use of moved value");
    }
    let source = format!("{FLOW_PRELUDE}fn run(x: Handle) -> Handle {{ while true {{}} }}");
    let failure = compile(CompileInput {
        source_name: "control.cyt",
        source: &source,
    })
    .unwrap_err();
    assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
    assert!(
        failure.diagnostics[0].message.contains("return"),
        "{failure:?}"
    );
}

#[test]
fn control_flow_keeps_call_conflicts_and_if_argument_type_rejection() {
    for body in [
        "if b { inspect(&x, count(x)); }",
        "while b { inspect(&x, count(x)); return 0; }",
    ] {
        flow_rejection(
            &format!("{REFERENCE_PRELUDE}fn run(x: Handle, b: bool) -> i32 {{ {body} return 0; }}"),
            "&x",
            "reference argument overlaps a move in another argument of the same call",
        );
    }
    let source = format!(
        "{FLOW_PRELUDE}{REFERENCE_PRELUDE}fn run(x: Handle, b: bool) -> i32 {{ inspect(&x, if b {{ consume(x); return 0; }}); return 0; }}"
    );
    let failure = compile(CompileInput {
        source_name: "control.cyt",
        source: &source,
    })
    .unwrap_err();
    assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
    assert_eq!(
        failure.diagnostics[0].message,
        "expected `}` after the value-if branch expression, found `;`"
    );
}

const REFERENCE_PRELUDE: &str = "fn read(x: &Handle) -> i32 { return x.n; }\nfn update(x: &mut Handle) { x.n = 2; }\nfn inspect(x: &Handle, n: i32) {}\nfn inspect_mut(x: &mut Handle, n: i32) {}\nfn inspect_last(n: i32, x: &Handle) {}\nfn inspect_mut_last(n: i32, x: &mut Handle) {}\nfn flag(x: Handle) -> bool { return true; }\nfn boolean(x: &Handle, n: bool) {}\nfn boolean_last(n: bool, x: &Handle) {}\nfn number(a: i32, b: i32) {}\n";

#[test]
fn move_references_borrow_without_consuming_and_allow_copy_fields_and_reborrowing() {
    for function in [
        "fn run(x: Handle) { read(&x); read(&x); consume(x); }",
        "fn run() { let mut x = make(); update(&mut x); read(&x); consume(x); }",
        "fn run(p: Pair) { read(&p.item); let n = p.n; p; }",
        "fn run(x: &Handle) -> i32 { read(&x); return x.n; }",
        "fn run(x: &mut Handle) { update(&mut x); read(&x); x.n = 3; }",
        "fn run(p: &mut Pair) { update(&mut p.item); read(&p.item); p.n = 4; p.item.n = 5; }",
    ] {
        let source = format!("{FLOW_PRELUDE}{REFERENCE_PRELUDE}{function}");
        compile(CompileInput {
            source_name: "references.cyt",
            source: &source,
        })
        .unwrap_or_else(|e| panic!("{source}: {e:?}"));
    }
}

#[test]
fn move_references_cannot_move_or_replace_the_borrowed_whole_value() {
    for function in [
        "fn run(x: &Handle) { consume(x); }",
        "fn run(x: &mut Handle) { let y = x; }",
        "fn run(x: &Handle) -> Handle { return x; }",
        "fn run(x: &mut Handle) { x; }",
    ] {
        flow_rejection(
            function,
            "x",
            "cannot move a value through a reference parameter",
        );
    }
    flow_rejection(
        "fn run(x: &mut Handle) { x = make(); }",
        "x",
        "cannot replace a move value through a reference parameter",
    );
}

#[test]
fn move_references_reject_move_field_replacement_through_a_reference() {
    flow_rejection(
        "fn run(p: &mut Pair) { p.item = make(); }",
        "p.item",
        "cannot replace a move field",
    );
    flow_rejection(
        "fn run(p: &Pair) { consume(p.item); }",
        "p.item",
        "cannot move a field out of a struct",
    );
}

#[test]
fn move_references_reject_call_borrow_consumption_overlap_in_both_orders() {
    for (call, borrow) in [
        ("inspect(&x, count(x));", "&x"),
        ("inspect_last(count(x), &x);", "&x"),
        ("inspect_mut(&mut x, count(x));", "&mut x"),
        ("inspect_mut_last(count(x), &mut x);", "&mut x"),
        ("inspect(&x, wrapping_add(0, count(x)));", "&x"),
        ("inspect_last(wrapping_add(count(x), 0), &x);", "&x"),
        ("direct(&x, x);", "&x"),
        ("direct_last(x, &x);", "&x"),
        ("direct_mut(&mut x, x);", "&mut x"),
        ("direct_mut_last(x, &mut x);", "&mut x"),
    ] {
        let source = format!(
            "{FLOW_PRELUDE}{REFERENCE_PRELUDE}fn direct(a: &Handle, b: Handle) {{}} fn direct_last(a: Handle, b: &Handle) {{}} fn direct_mut(a: &mut Handle, b: Handle) {{}} fn direct_mut_last(a: Handle, b: &mut Handle) {{}} fn run() {{ let mut x = make(); {call} }}"
        );
        semantic_rejection(
            &source,
            borrow,
            "reference argument overlaps a move in another argument of the same call",
        );
    }
}

#[test]
fn move_references_overlap_a_borrowed_copy_field_with_whole_root_consumption() {
    for call in ["borrow(&x.n, count(x));", "borrow_last(count(x), &x.n);"] {
        let source = format!(
            "{FLOW_PRELUDE}fn borrow(n: &i32, v: i32) {{}} fn borrow_last(v: i32, n: &i32) {{}} fn run(x: Handle) {{ {call} }}"
        );
        semantic_rejection(
            &source,
            "&x.n",
            "reference argument overlaps a move in another argument of the same call",
        );
    }
}

#[test]
fn move_references_include_consumption_in_short_circuit_arguments() {
    for (call, borrow) in [
        ("boolean(&x, false && flag(x));", "&x"),
        ("boolean_last(true || flag(x), &x);", "&x"),
        ("boolean(&x, flag(x) && true);", "&x"),
        ("boolean_last(false || (true && flag(x)), &x);", "&x"),
    ] {
        let source = format!("{FLOW_PRELUDE}{REFERENCE_PRELUDE}fn run(x: Handle) {{ {call} }}");
        semantic_rejection(
            &source,
            borrow,
            "reference argument overlaps a move in another argument of the same call",
        );
    }
}

#[test]
fn move_references_do_not_extend_a_completed_inner_borrow_to_the_outer_call() {
    for function in [
        "fn run(x: Handle) { number(read(&x), count(x)); }",
        "fn run(x: Handle, y: Handle) { inspect(&x, count(y)); consume(x); }",
        "fn run(x: Handle) { inspect(&x, x.n); consume(x); }",
        "fn run() { let mut x = make(); inspect_mut(&mut x, x.n); consume(x); }",
    ] {
        let source = format!("{FLOW_PRELUDE}{REFERENCE_PRELUDE}{function}");
        compile(CompileInput {
            source_name: "references.cyt",
            source: &source,
        })
        .unwrap_or_else(|e| panic!("{source}: {e:?}"));
    }
}

#[test]
fn completed_inner_mutable_borrow_keeps_the_existing_full_expression_restriction() {
    let source = format!(
        "{FLOW_PRELUDE}{REFERENCE_PRELUDE}fn read_mut(x: &mut Handle) -> i32 {{ return x.n; }} fn run() {{ let mut x = make(); number(read_mut(&mut x), count(x)); }}"
    );
    let failure = compile(CompileInput {
        source_name: "references.cyt",
        source: &source,
    })
    .unwrap_err();
    assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
    assert_eq!(
        failure.diagnostics[0].message,
        "place overlaps a mutable reference call in the same full expression"
    );
    let start = source.rfind("x));").unwrap();
    assert_eq!(failure.diagnostics[0].span, Span::new(start, start + 1));
}

#[test]
fn short_circuit_moves_join_both_paths_and_check_the_right_from_the_left_state() {
    for body in [
        "false && flag(x); consume(x);",
        "true || flag(x); consume(x);",
        "flag(x) && flag(x);",
        "flag(x) || flag(x);",
        "consume(x); true && set(&mut x); consume(x);",
        "consume(x); false || set(&mut x); consume(x);",
        "consume(x); true && true; consume(x);",
    ] {
        let source = format!(
            "{FLOW_PRELUDE}{REFERENCE_PRELUDE}fn set(x: &mut Handle) -> bool {{ return true; }} fn run() {{ let mut x = make(); {body} }}"
        );
        let failure = compile(CompileInput {
            source_name: "short.cyt",
            source: &source,
        })
        .unwrap_err();
        let expected = if body.contains("set(") { 2 } else { 1 };
        assert_eq!(failure.diagnostics.len(), expected, "{source}: {failure:?}");
        assert!(
            failure
                .diagnostics
                .iter()
                .all(|d| d.message == "use of moved value"),
            "{failure:?}"
        );
    }
}

#[test]
fn move_reference_conflict_suppression_preserves_independent_diagnostics() {
    let source = format!(
        "{FLOW_PRELUDE}{REFERENCE_PRELUDE}fn run(x: Handle) {{ inspect_last(count(x), &x); consume(x); }} fn independent(y: Handle) {{ consume(y); consume(y); }}"
    );
    let failure = compile(CompileInput {
        source_name: "references.cyt",
        source: &source,
    })
    .unwrap_err();
    assert_eq!(failure.diagnostics.len(), 3, "{failure:?}");
    assert_eq!(
        failure.diagnostics[0].message,
        "reference argument overlaps a move in another argument of the same call"
    );
    assert_eq!(failure.diagnostics[1].message, "use of moved value");
    assert_eq!(failure.diagnostics[2].message, "use of moved value");
}

#[test]
fn move_reference_conflicts_are_deduplicated_per_root_and_call() {
    for (body, expected) in [
        ("several(&x, &x, count(x));", 1),
        ("inspect(&x, nested(&x, count(x)));", 1),
        ("inspect(&x, count(x)); inspect(&y, count(y));", 2),
        ("inspect(&x, count(x) + count(y) + count(y));", 2),
    ] {
        let source = format!(
            "{FLOW_PRELUDE}{REFERENCE_PRELUDE}fn several(a: &Handle, b: &Handle, n: i32) {{}} fn nested(a: &Handle, n: i32) -> i32 {{ return n; }} fn run(x: Handle, y: Handle) {{ {body} }}"
        );
        let failure = compile(CompileInput {
            source_name: "references.cyt",
            source: &source,
        })
        .unwrap_err();
        assert_eq!(failure.diagnostics.len(), expected, "{source}: {failure:?}");
        assert_eq!(
            failure.diagnostics[0].message,
            "reference argument overlaps a move in another argument of the same call"
        );
        if body.contains("count(y) + count(y)") {
            assert_eq!(failure.diagnostics[1].message, "use of moved value");
        }
    }
}

#[test]
fn move_arrays_are_rejected_at_every_declaration_type_position() {
    for declaration in [
        "struct Container { values: [Handle; 1] }",
        "fn take(values: [Handle; 1]) {}",
        "fn make(value: Handle) -> [Handle; 1] { return [value]; }",
        "fn local(value: Handle) { let values: [Handle; 1] = [value]; }",
        "fn borrow(values: &[Handle; 1]) {}",
        "fn borrow(values: &mut [Handle; 1]) {}",
        "fn later(value: Handle) { defer { let values: [Handle; 1] = [value]; } }",
        "fn later(value: Handle) { for (let values: [Handle; 1] = [value]; false; ) {} }",
        "fn later(value: Handle) { if true { let values: [Handle; 1] = [value]; } }",
        "fn later(value: Handle) { while false { let values: [Handle; 1] = [value]; } }",
        "fn cast() { 0 as [Handle; 1]; }",
    ] {
        let source =
            format!("{declaration}\n#[move] struct Handle {{ value: i32 }}\nfn independent() {{}}");
        semantic_rejection(
            &source,
            "[Handle; 1]",
            "array element types cannot contain move types",
        );
    }
}

#[test]
fn nested_move_arrays_report_only_the_innermost_forbidden_array() {
    semantic_rejection(
        "#[move] struct Handle {}\nstruct Bad { values: [[[Handle; 1]; 2]; 3] }",
        "[Handle; 1]",
        "array element types cannot contain move types",
    );
}

#[test]
fn repr_c_move_array_field_does_not_repeat_the_array_violation() {
    semantic_rejection(
        "#[repr(C)] struct Bad { values: [Handle; 1] }\n#[move] struct Handle {}",
        "[Handle; 1]",
        "array element types cannot contain move types",
    );
    let source = "#[move] #[repr(C)] struct Bad { values: [Handle; 1] }\n#[move] struct Handle {}";
    let failure = compile(CompileInput {
        source_name: "move.cyt",
        source,
    })
    .unwrap_err();
    assert_eq!(failure.diagnostics.len(), 2, "{failure:?}");
    assert_eq!(failure.diagnostics[0].span, Span::new(8, 18));
    assert_eq!(
        failure.diagnostics[0].message,
        "`#[repr(C)]` structs cannot be or contain move types"
    );
    assert_eq!(
        failure.diagnostics[1].message,
        "array element types cannot contain move types"
    );
}

#[test]
fn move_classification_propagates_transitively_in_both_declaration_orders() {
    let declarations = [
        "struct Outer { inner: Inner }",
        "struct Inner { handle: Handle }",
        "#[move] struct Handle {}",
    ];
    for declarations in [
        declarations.join("\n"),
        declarations
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n"),
    ] {
        let source = format!("struct Bad {{ values: [Outer; 1] }}\n{declarations}");
        semantic_rejection(
            &source,
            "[Outer; 1]",
            "array element types cannot contain move types",
        );
    }
}

#[test]
fn repr_c_rejects_explicit_and_contained_moves_without_generic_field_errors() {
    for source in [
        "#[move] #[repr(C)] struct Bad { value: i32 }",
        "#[repr(C)] #[move] struct Bad { value: i32 }",
        "#[repr(C)] struct Bad { value: Inner }\nstruct Inner { handle: Handle }\n#[move] struct Handle {}",
        "#[move] #[repr(C)] struct Bad {}",
    ] {
        semantic_rejection(
            source,
            "#[repr(C)]",
            "`#[repr(C)]` structs cannot be or contain move types",
        );
    }
}

#[test]
fn c_boundary_move_values_have_one_specific_diagnostic_per_type_position() {
    for (declaration, offending, message) in [
        (
            "extern \"C\" fn take(value: Outer);",
            "Outer",
            "move types cannot be used in external function types at the external C boundary",
        ),
        (
            "extern \"C\" fn make() -> Outer;",
            "Outer",
            "move types cannot be used in external function types at the external C boundary",
        ),
        (
            "#[export] fn take(value: Outer) {}",
            "Outer",
            "move types cannot be used in exported function types at the external C boundary",
        ),
        (
            "#[export] fn make(value: i32) -> Outer { return Outer { handle: Handle { value: value } }; }",
            "Outer",
            "move types cannot be used in exported function types at the external C boundary",
        ),
    ] {
        let source = format!(
            "{declaration}\nstruct Outer {{ handle: Handle }}\n#[move] struct Handle {{ value: i32 }}"
        );
        semantic_rejection(&source, offending, message);
    }
}

#[test]
fn c_boundary_move_arrays_have_one_specific_array_diagnostic() {
    for declaration in [
        "extern \"C\" fn take(values: [Handle; 1]);",
        "extern \"C\" fn make() -> [Handle; 1];",
        "#[export] fn take(values: [Handle; 1]) {}",
        "#[export] fn make() -> [Handle; 1] { return [Handle {}]; }",
    ] {
        let source = format!("{declaration}\n#[move] struct Handle {{}}");
        semantic_rejection(
            &source,
            "[Handle; 1]",
            "array element types cannot contain move types",
        );
    }
}

#[test]
fn move_classification_crosses_modules_and_keeps_diagnostic_source_locations() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import containers;\nstruct Bad { values: [containers.Outer; 1] }",
    );
    sources.add_file("containers.cyt", "import handles;\npub struct Outer { inner: Inner }\npub struct Inner { handle: handles.Handle }");
    sources.add_file("handles.cyt", "#[move] pub struct Handle {}");
    let failure =
        cytlus::compile_program("root.cyt", &sources, cytlus::TargetProfile::Hosted).unwrap_err();
    assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
    let diagnostic = &failure.diagnostics[0];
    assert_eq!(
        diagnostic.message,
        "array element types cannot contain move types"
    );
    let (file, span) = failure.sources.locate(diagnostic.span);
    assert_eq!(file.display_path, "root.cyt");
    assert_eq!(&file.source[span.start..span.end], "[containers.Outer; 1]");
}

#[test]
fn move_declarations_keep_normal_struct_c_representation_and_copy_types() {
    let source = "struct Handle { value: i32 }\nstruct Outer { handle: Handle }\nfn make() -> Outer { return Outer { handle: Handle { value: 4 } }; }\nfn copies() -> i32 { let a: [i32; 1] = [1]; let b = a; let s = \"copy\"; let t = s; let f: f64 = 1.0; let g = f; let p = true; let q = p; return b[0]; }";
    let plain = compile(CompileInput {
        source_name: "copy.cyt",
        source,
    })
    .unwrap();
    let moved_source = format!("#[move] {source}");
    let moved = compile(CompileInput {
        source_name: "move.cyt",
        source: &moved_source,
    })
    .unwrap();
    assert_eq!(plain, moved);
    for source in ["#[move] struct Empty {}", "#[move] pub struct Empty {}"] {
        assert!(
            compile(CompileInput {
                source_name: "move.cyt",
                source
            })
            .is_ok()
        );
    }
}

#[test]
fn invalid_and_cyclic_move_declarations_preserve_existing_type_diagnostics() {
    for (source, messages) in [
        (
            "#[move] struct Bad { value: Missing }\nstruct Outer { value: Bad }\nfn take(value: Outer) {}",
            vec!["undefined type name `Missing`"],
        ),
        (
            "#[move] struct First { second: Second }\nstruct Second { first: First }",
            vec!["recursive value containment gives this structure an infinite size"],
        ),
        (
            "#[move] struct Bad { value: i32, value: i32 }",
            vec!["duplicate field declaration `value`"],
        ),
    ] {
        let failure = compile(CompileInput {
            source_name: "invalid.cyt",
            source,
        })
        .unwrap_err();
        assert_eq!(failure.diagnostics.len(), messages.len(), "{failure:?}");
        for (diagnostic, message) in failure.diagnostics.iter().zip(messages) {
            assert_eq!(diagnostic.message, message);
        }
    }
}

const MOVE_DISCARD_SOURCE: &str = "#[move] struct Handle { n: i32 }\nextern \"C\" fn observe(n: i32) -> i32;\nfn make(n: i32) -> Handle { return Handle { n: observe(n) }; }\n#[export] fn exercise() -> i32 { let x = make(1); x; make(2); Handle { n: observe(3) }; for (let mut n = 0; n < 2; make(4)) { n = n + 1; } defer { make(5); } return observe(6); x; Handle { n: 7 }; for (; false; Handle { n: 8 }) {} }\n";

#[test]
fn discarded_move_values_compile_as_strict_c99_and_preserve_effect_order_in_both_profiles() {
    let harness = "#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\nextern int32_t exercise(void);\nstatic int values[16];\nstatic int count;\nint32_t observe(int32_t n) { values[count++] = n; return n; }\nvoid cytlus_trap_handler(void) { abort(); }\nint main(void) { const int expected[] = {1,2,3,4,4,6,5}; int32_t result = exercise(); if (result != 6 || count != 7) return 1; for (int i = 0; i < 7; ++i) { if (values[i] != expected[i]) return 2; } puts(\"result=6 trace=1,2,3,4,4,6,5\"); return 0; }\n";
    for (profile, name) in [
        (cytlus::TargetProfile::Hosted, "hosted"),
        (cytlus::TargetProfile::Freestanding, "freestanding"),
    ] {
        let c = cytlus::compile_with_profile(
            CompileInput {
                source_name: "discard.cyt",
                source: MOVE_DISCARD_SOURCE,
            },
            profile,
        )
        .unwrap();
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/move-types/task-4/runtime")
            .join(name);
        std::fs::create_dir_all(&directory).unwrap();
        let source = directory.join("generated.c");
        let harness_path = directory.join("harness.c");
        let object = directory.join("generated.o");
        let executable = directory.join("exercise.exe");
        std::fs::write(&source, c).unwrap();
        std::fs::write(&harness_path, harness).unwrap();
        let flags = [
            "-std=c99",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-pedantic-errors",
            "-Werror=implicit-function-declaration",
            "-Werror=unused-function",
            "-O0",
        ];
        let mut compile = std::process::Command::new("gcc");
        compile.args(flags);
        if name == "freestanding" {
            compile.args(["-ffreestanding", "-fno-builtin"]);
        }
        compile.arg("-c").arg(&source).arg("-o").arg(&object);
        let mut link = std::process::Command::new("gcc");
        link.args(flags)
            .arg(&object)
            .arg(&harness_path)
            .arg("-o")
            .arg(&executable);
        for (phase, mut command) in [("compile", compile), ("link", link)] {
            let result = command.output().unwrap();
            std::fs::write(
                directory.join(format!("{phase}-command.txt")),
                format!("{command:?}\nexit={:?}\n", result.status.code()),
            )
            .unwrap();
            std::fs::write(directory.join(format!("{phase}.stdout")), &result.stdout).unwrap();
            std::fs::write(directory.join(format!("{phase}.stderr")), &result.stderr).unwrap();
            assert!(
                result.status.success(),
                "{name} {phase}: {}",
                String::from_utf8_lossy(&result.stderr)
            );
        }
        let result = std::process::Command::new(&executable).output().unwrap();
        std::fs::write(
            directory.join("run-command.txt"),
            format!("{executable:?}\nexit={:?}\n", result.status.code()),
        )
        .unwrap();
        std::fs::write(directory.join("run.stdout"), &result.stdout).unwrap();
        std::fs::write(directory.join("run.stderr"), &result.stderr).unwrap();
        assert!(result.status.success(), "{name}: {result:?}");
        assert_eq!(
            String::from_utf8_lossy(&result.stdout).trim(),
            "result=6 trace=1,2,3,4,4,6,5"
        );
        assert!(result.stderr.is_empty(), "{name}: {result:?}");
    }
}

#[test]
fn move_ownership_crosses_modules_and_retains_diagnostic_path_and_reachability() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", "import handles; fn main() -> i32 { let x = handles.make(); let n = handles.read(&x); return handles.consume(x) + n; }");
    let library = "#[move] pub struct Handle { n: i32 }\nfn private_make() -> Handle { return Handle { n: 7 }; }\npub fn make() -> Handle { return private_make(); }\npub fn read(x: &Handle) -> i32 { return x.n; }\npub fn consume(x: Handle) -> i32 { return x.n; }\nfn unused() -> i32 { return 9; }";
    sources.add_file("handles.cyt", library);
    let c = cytlus::compile_program("root.cyt", &sources, cytlus::TargetProfile::Hosted).unwrap();
    assert!(c.contains("private_make"), "{c}");
    assert!(!c.contains("unused"), "{c}");
    sources.add_file("root.cyt", "import handles; fn main() -> i32 { let x = handles.make(); handles.consume(x); return handles.read(&x); }");
    let failure =
        cytlus::compile_program("root.cyt", &sources, cytlus::TargetProfile::Hosted).unwrap_err();
    assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
    let diagnostic = &failure.diagnostics[0];
    assert_eq!(diagnostic.message, "use of moved value");
    let (file, span) = failure.sources.locate(diagnostic.span);
    assert_eq!(file.display_path, "root.cyt");
    assert_eq!(&file.source[span.start..span.end], "x");
    sources.add_file("root.cyt", "import handles; fn main() -> i32 { return 0; }");
    sources.add_file(
        "handles.cyt",
        format!("{library}\nfn broken(x: Handle) {{ x; x; }}"),
    );
    let failure =
        cytlus::compile_program("root.cyt", &sources, cytlus::TargetProfile::Hosted).unwrap_err();
    assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
    assert_eq!(failure.diagnostics[0].message, "use of moved value");
    let (file, span) = failure.sources.locate(failure.diagnostics[0].span);
    assert_eq!(file.display_path, "handles.cyt");
    assert_eq!(&file.source[span.start..span.end], "x");
}

#[test]
fn valid_callee_signatures_keep_caller_ownership_checks_despite_body_errors() {
    let source = format!(
        "{FLOW_PRELUDE}fn broken(x: Handle) -> i32 {{ missing(); return 0; }} fn caller(x: Handle) {{ broken(x); consume(x); }}"
    );
    let failure = compile(CompileInput {
        source_name: "recovery.cyt",
        source: &source,
    })
    .unwrap_err();
    assert_eq!(failure.diagnostics.len(), 2, "{failure:?}");
    assert!(
        failure.diagnostics[0]
            .message
            .contains("undefined function")
    );
    assert_eq!(failure.diagnostics[1].message, "use of moved value");
}

#[test]
fn move_self_assignments_compile_as_strict_clang_c99_in_both_profiles() {
    let root = r#"import handles;
extern "C" fn observe(n: i32) -> i32;
#[move] struct Handle { n: i32 }
struct Wrapped { handle: Handle }
#[export] fn exercise(v: i32) -> i32 {
    let mut x = Handle { n: observe(v) };
    (x) = x;
    x = (x);
    (x) = (x);
    let mut i = 0;
    for (x = x; i < 1; x = x) { i = i + 1; }
    let mut wrapped = Wrapped { handle: Handle { n: observe(v + 1) } };
    wrapped = wrapped;
    let mut packet = handles.make(v + 2);
    packet = packet;
    if true {
        let mut x = Handle { n: observe(v + 3) };
        x = x;
        observe(x.n);
    }
    defer { x = x; observe(x.n + 10); }
    return x.n + wrapped.handle.n + packet.handle.n;
    x = x;
}
"#;
    let library = r#"extern "C" fn observe(n: i32) -> i32;
#[move] pub struct Handle { n: i32 }
pub struct Packet { handle: Handle }
pub fn make(v: i32) -> Packet { return Packet { handle: Handle { n: observe(v) } }; }
"#;
    let harness = r#"#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
int32_t exercise(int32_t v);
static int trace[6];
static int count;
int32_t observe(int32_t n) { if (count >= 6) abort(); trace[count++] = n; return n; }
void cytlus_trap_handler(void) { abort(); }
int main(void) {
    const int inputs[] = {-17, 0, 23};
    for (int i = 0; i < 3; ++i) {
        int v = inputs[i];
        const int expected[] = {v, v + 1, v + 2, v + 3, v + 3, v + 10};
        count = 0;
        if (exercise(v) != 3 * v + 3 || count != 6) return 1;
        for (int j = 0; j < 6; ++j) if (trace[j] != expected[j]) return 2;
    }
    puts("self-assignment values and trace preserved");
    return 0;
}
"#;
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", root);
    sources.add_file("handles.cyt", library);
    for (profile, name) in [
        (cytlus::TargetProfile::Hosted, "hosted"),
        (cytlus::TargetProfile::Freestanding, "freestanding"),
    ] {
        let c = cytlus::compile_program("root.cyt", &sources, profile).unwrap();
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/move-types/self-assignment-fix/runtime")
            .join(name);
        std::fs::create_dir_all(&directory).unwrap();
        let source = directory.join("generated.c");
        let harness_path = directory.join("harness.c");
        let executable = directory.join("exercise.exe");
        std::fs::write(&source, c).unwrap();
        std::fs::write(&harness_path, harness).unwrap();
        let mut compile = std::process::Command::new("clang");
        compile.args([
            "-std=c99",
            "-O0",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-pedantic-errors",
        ]);
        if name == "freestanding" {
            compile.args(["-ffreestanding", "-fno-builtin"]);
        }
        compile
            .arg(&source)
            .arg(&harness_path)
            .arg("-o")
            .arg(&executable);
        for (phase, mut command) in [
            ("compile", compile),
            ("run", std::process::Command::new(&executable)),
        ] {
            let result = command.output().unwrap();
            std::fs::write(
                directory.join(format!("{phase}-command.txt")),
                format!("{command:?}\nexit={:?}\n", result.status.code()),
            )
            .unwrap();
            std::fs::write(directory.join(format!("{phase}.stdout")), &result.stdout).unwrap();
            std::fs::write(directory.join(format!("{phase}.stderr")), &result.stderr).unwrap();
            assert!(result.status.success(), "{name} {phase}: {result:?}");
            assert!(result.stderr.is_empty(), "{name} {phase}: {result:?}");
            if phase == "run" {
                assert_eq!(
                    String::from_utf8_lossy(&result.stdout).trim(),
                    "self-assignment values and trace preserved"
                );
            }
        }
    }
}

#[test]
fn copy_self_assignments_keep_their_c_even_with_a_shadowing_move_local() {
    for prefix in ["", "#[move] struct Handle { n: i32 }"] {
        let source = format!(
            "{prefix} struct Copy {{ n: i32 }} #[export] fn run() -> i32 {{ let mut x = Copy {{ n: 1 }}; x = x; return x.n; }}"
        );
        let c = compile(CompileInput {
            source_name: "copy.cyt",
            source: &source,
        })
        .unwrap();
        assert!(c.contains("    x = x;\n"), "{c}");
    }
    let c = compile(CompileInput {
        source_name: "shadow.cyt",
        source: "#[move] struct Handle { n: i32 } struct Copy { n: i32 } #[export] fn run() -> i32 { let mut x = Copy { n: 1 }; x = x; if true { let mut x = Handle { n: 2 }; x = x; x; } x = x; return x.n; }",
    })
    .unwrap();
    assert_eq!(c.matches("x = x;").count(), 2, "{c}");
}

#[test]
fn invalid_globals_do_not_panic_or_hide_independent_ownership_diagnostics() {
    for prefix in [
        "struct Bad { n: Missing } fn affected(x: Bad) { x; x; }",
        "#[move] struct A { b: B } struct B { a: A } fn affected(x: A) { x; x; }",
        "#[move] struct Bad { n: i32, n: i32 } fn affected(x: Bad) { x; x; }",
        "fn duplicate() {} fn duplicate() {}",
        "fn affected() { missing(); }",
    ] {
        let source =
            format!("{prefix} #[move] struct Handle {{}} fn independent(x: Handle) {{ x; x; }}");
        let failure = compile(CompileInput {
            source_name: "recovery.cyt",
            source: &source,
        })
        .unwrap_err();
        assert_eq!(failure.diagnostics.len(), 2, "{source}: {failure:?}");
        assert_ne!(failure.diagnostics[0].message, "use of moved value");
        assert_eq!(failure.diagnostics[1].message, "use of moved value");
        let start = source.rfind("x;").unwrap();
        assert_eq!(failure.diagnostics[1].span, Span::new(start, start + 1));
    }
}

#[test]
fn loop_update_restores_outer_defer_frames_after_return() {
    for body in [
        "if b { continue; } return;",
        "if b { return; }",
        "if b { continue; } if c { return; }",
    ] {
        let source = format!(
            "{FLOW_PRELUDE}{REFERENCE_PRELUDE}fn run(x: Handle, b: bool, c: bool) {{ defer read(&x); for (; c; consume(x)) {{ {body} }} }}"
        );
        let failure = compile(CompileInput {
            source_name: "update.cyt",
            source: &source,
        })
        .expect_err("outer defer must protect update consumption");
        assert_eq!(failure.diagnostics.len(), 1, "{source}: {failure:?}");
        let start = source.find("x))").unwrap();
        assert_eq!(failure.diagnostics[0].span, Span::new(start, start + 1));
        assert_eq!(
            failure.diagnostics[0].message,
            "cannot move a value protected by defer"
        );
    }
}

#[test]
fn loop_update_preserves_path_ownership_and_allows_valid_updates() {
    for body in ["if b { continue; } return;", "if b { return; }"] {
        control_acceptance(&format!(
            "fn run(b: bool, c: bool) {{ let mut x = make(); defer consume(x); for (; c; x = make()) {{ {body} }} }}"
        ));
        let source = format!(
            "{FLOW_PRELUDE}{REFERENCE_PRELUDE}fn run(x: Handle, b: bool, c: bool) {{ for (; c; read(&x)) {{ consume(x); {body} }} }}"
        );
        let failure = compile(CompileInput {
            source_name: "update.cyt",
            source: &source,
        })
        .unwrap_err();
        assert_eq!(failure.diagnostics.len(), 2, "{failure:?}");
        for (diagnostic, start) in failure
            .diagnostics
            .iter()
            .zip([source.find("x))").unwrap(), source.rfind("x);").unwrap()])
        {
            assert_eq!(diagnostic.message, "use of moved value");
            assert_eq!(diagnostic.span, Span::new(start, start + 1));
        }
    }
}
