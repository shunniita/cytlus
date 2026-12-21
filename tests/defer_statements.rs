use cytlus::diagnostic::{Diagnostic, Span};
use cytlus::lexer::Lexer;
use cytlus::modules::InMemoryModuleSource;
use cytlus::parser::Parser;
use cytlus::validated::validate_program;
use cytlus::{CompileInput, TargetProfile, compile, compile_program};

fn at(source: &str, needle: &str) -> Span {
    let start = source.find(needle).unwrap();
    Span::new(start, start + needle.len())
}

fn rejects(source: &str) -> Vec<Diagnostic> {
    compile(CompileInput {
        source_name: "defer.cyt",
        source,
    })
    .expect_err("invalid defer must not produce C")
    .diagnostics
}

fn accepts(source: &str) {
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    validate_program(&program).expect("defer must pass semantic analysis");
}

fn rejects_at(source: &str, span: Span, message: &str) {
    let diagnostics = rejects(source);
    assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:?}");
    assert_eq!(diagnostics[0].span, span, "{diagnostics:?}");
    assert!(diagnostics[0].message.contains(message), "{diagnostics:?}");
}

#[test]
fn accepts_expression_if_and_block_bodies() {
    for body in [
        "defer record(x);",
        "defer if (c) { record(x); } else { record(0); }",
        "defer if (c) { record(x); }",
        "defer { let y = x; if (c) { record(y); } while (false) { record(y); } for (let i = 0; false;) { record(i); } }",
        "defer x = 2;",
    ] {
        accepts(&format!(
            "fn record(x: i32) {{}} fn f(c: bool) {{ let mut x = 1; {body} record(x); }}"
        ));
    }
}

#[test]
fn invalid_bodies_are_reported_at_the_token_after_defer() {
    for (body, token) in [
        ("defer;", ";"),
        ("defer let x = 1;", "let"),
        ("defer while (true) {}", "while"),
        ("defer for (;;) {}", "for"),
        ("defer return 1;", "return"),
        ("defer defer f();", "defer f"),
        ("defer", "}"),
    ] {
        let source = format!("fn f() {{ {body} }}");
        let mut span = at(&source, token);
        if token == "defer f" {
            span.end = span.start + "defer".len();
        }
        rejects_at(&source, span, "after `defer`");
    }
    let source = "fn f() { defer";
    rejects_at(
        source,
        Span::new(source.len(), source.len()),
        "after `defer`",
    );
}

#[test]
fn defer_is_reserved_in_all_five_declaration_positions() {
    for (source, expected) in [
        ("fn defer() {}", "a function name"),
        ("struct defer { x: i32 }", "a struct name"),
        ("struct S { defer: i32 }", "a field name"),
        ("fn f(defer: i32) {}", "a parameter name"),
        ("fn f() { let defer = 1; }", "a variable name"),
    ] {
        rejects_at(source, at(source, "defer"), expected);
        assert!(rejects(source)[0].message.contains("found `defer`"));
    }
}

#[test]
fn deferred_returns_have_only_the_prohibition_diagnostic() {
    for source in [
        "fn f() -> i32 { defer { return 1; } return 0; }",
        "fn f() { defer { return 1; } }",
        "fn f(c: bool) { defer if (c) { return 1; } }",
        "fn f() { defer { while (true) { return 1; } } }",
        "fn f() { defer { for (;;) { return 1; } } }",
    ] {
        rejects_at(
            source,
            at(source, "return"),
            "`return` is not allowed inside `defer`",
        );
    }
}

#[test]
fn every_nested_defer_and_return_is_reported_once() {
    for body in ["defer f();", "defer { return 1; }"] {
        let source = format!("fn f() {{ defer {{ {body} }} }}");
        let diagnostics = rejects(&source);
        assert_eq!(
            diagnostics.len(),
            if body.contains("return") { 2 } else { 1 },
            "{diagnostics:?}"
        );
        let start = source.rfind("defer").unwrap();
        assert_eq!(diagnostics[0].span, Span::new(start, start + 5));
        assert_eq!(
            diagnostics[0].message,
            "`defer` is not allowed inside `defer`"
        );
        if body.contains("return") {
            assert_eq!(diagnostics[1].span, at(&source, "return"));
            assert_eq!(
                diagnostics[1].message,
                "`return` is not allowed inside `defer`"
            );
        }
    }
    let source =
        "fn f() { defer { return 1; if (true) { return 2; } defer { defer f(); return 3; } } }";
    let diagnostics = rejects(source);
    let expected: Vec<_> = source
        .match_indices("return")
        .map(|(i, _)| Span::new(i, i + 6))
        .chain(
            source
                .match_indices("defer")
                .skip(1)
                .map(|(i, _)| Span::new(i, i + 5)),
        )
        .collect();
    assert_eq!(diagnostics.len(), expected.len(), "{diagnostics:?}");
    for span in expected {
        assert_eq!(diagnostics.iter().filter(|d| d.span == span).count(), 1);
    }
}

#[test]
fn later_declarations_cannot_change_deferred_bindings() {
    for source in [
        "fn record(x: i32) {} fn f() { let x = 1; defer record(x); let x = 2; }",
        "fn record(x: i32) {} fn f(x: i32) { defer record(x); if (true) { let x = 2; } }",
        "fn record(x: i32) {} fn f() { let x = 1; defer record(x); if (true) { if (true) { let x = 2; } } }",
        "fn record(x: i32) {} fn f(x: i32) { defer record(x); for (let x = 2; false;) {} }",
        "fn record(x: i32) {} fn f() { defer record(1); let record = 2; }",
        "fn record(x: i32) {} fn f() { defer record(1); if (true) { let record = 2; } }",
        "fn f() { let mut x = 1; defer x = 3; if (true) { let x = 2; } }",
    ] {
        let declaration = source.rfind("let ").unwrap() + 4;
        let name = source[declaration..].split_whitespace().next().unwrap();
        rejects_at(
            source,
            Span::new(declaration, declaration + name.len()),
            "is used by an earlier `defer`",
        );
    }
}

#[test]
fn deferred_local_names_and_expired_frames_do_not_block_declarations() {
    for source in [
        "fn record(x: i32) {} fn f() { defer { let x = 1; record(x); } let x = 2; }",
        "fn record(x: i32) {} fn f(x: i32) { defer { let x = 1; record(x); } if (true) { let x = 2; } }",
        "fn record(x: i32) {} fn f(x: i32) { if (true) { defer record(x); } if (true) { let x = 2; } }",
        "fn record(x: i32) {} fn f() { defer { for (let x = 1; false;) { record(x); } } let x = 2; }",
        "fn record(x: i32) {} fn f() { defer if (true) { let x = 1; record(x); } let x = 2; }",
        "fn record(x: i32) {} fn f() { let x = 1; defer record(x); defer { let x = 2; record(x); } }",
    ] {
        accepts(source);
    }
}

#[test]
fn qualified_calls_in_defer_do_not_reserve_the_bare_name() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import util; fn main() -> i32 { defer util.cleanup(); let cleanup: i32 = 1; return cleanup; }",
    );
    sources.add_file("util.cyt", "pub fn cleanup() {}");
    compile_program("root.cyt", &sources, TargetProfile::Hosted)
        .expect("a qualified call cannot be shadowed by a local");
}

#[test]
fn deferred_array_return_has_only_the_prohibition_diagnostic() {
    let source = "fn f() -> [i32; 2] { defer { return [1, 2]; } return [3, 4]; }";
    rejects_at(
        source,
        at(source, "return"),
        "`return` is not allowed inside `defer`",
    );
}

#[test]
fn deferred_code_keeps_existing_type_name_and_mutability_checks() {
    for (source, token, message) in [
        ("fn f() { defer unknown(); }", "unknown", "undefined"),
        (
            "fn record(x: i32) {} fn f() { defer record(x); let x = 1; }",
            "x);",
            "undefined",
        ),
        ("fn f() { let x = 1; defer x = 2; }", "x = 2", "immutable"),
        (
            "fn record(x: i32) {} fn f() { defer record(true); }",
            "true",
            "expected `i32`",
        ),
    ] {
        let mut span = at(source, token);
        if token.starts_with('x') {
            span.end = span.start + 1;
        }
        rejects_at(source, span, message);
    }
}

#[test]
fn deferred_return_does_not_satisfy_the_function_return_requirement() {
    let source = "fn f() -> i32 { defer { return 1; } }";
    let diagnostics = rejects(source);
    assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    assert!(
        diagnostics
            .iter()
            .any(|d| d.span == at(source, "return") && d.message.contains("not allowed"))
    );
    assert!(
        diagnostics
            .iter()
            .any(|d| d.span == Span::new(3, 4) && d.message.contains("every path"))
    );
}

fn generated(source: &str) -> String {
    compile(CompileInput {
        source_name: "defer.cyt",
        source,
    })
    .expect("valid defer must produce C")
}

fn function_body<'a>(c: &'a str, signature: &str) -> &'a str {
    c.split_once(&format!("{signature} {{\n"))
        .expect("function definition")
        .1
        .split_once("\n}")
        .expect("function end")
        .0
}

#[test]
fn three_defers_are_emitted_in_reverse_order_at_block_end() {
    let c = generated(
        "extern \"C\" fn record(x: i32); #[export] fn f() { defer record(1); defer record(2); defer record(3); record(0); }",
    );
    assert_eq!(
        function_body(&c, "void f(void)"),
        "    record(0);\n    record(3);\n    record(2);\n    record(1);"
    );
}

#[test]
fn return_saves_the_value_and_unwinds_inner_frames_first() {
    let c = generated(
        "extern \"C\" fn record(x: i32); #[export] fn f(c: bool) -> i32 { defer record(1); if (c) { defer record(2); defer record(3); return 7; } return 9; }",
    );
    let body = function_body(&c, "i32 f(bool c)");
    assert!(body.contains(
        "        {\n            i32 cytlus_return = 7;\n            record(3);\n            record(2);\n            record(1);\n            return cytlus_return;\n        }"
    ), "{c}");
    assert!(body.contains(
        "    {\n        i32 cytlus_return = 9;\n        record(1);\n        return cytlus_return;\n    }"
    ), "{c}");
    assert!(
        body.ends_with("        return cytlus_return;\n    }"),
        "the unreachable end after the last return gets no copy: {c}"
    );
}

#[test]
fn flattened_else_if_branches_flush_only_their_own_defers() {
    let c = generated(
        "extern \"C\" fn record(x: i32); #[export] fn f(a: bool, b: bool) { if (a) { defer record(1); record(10); } else if (b) { defer record(2); record(20); } else { defer record(3); record(30); } record(40); }",
    );
    assert_eq!(
        function_body(&c, "void f(bool a, bool b)"),
        concat!(
            "    if (a) {\n        record(10);\n        record(1);\n",
            "    } else if (b) {\n        record(20);\n        record(2);\n",
            "    } else {\n        record(30);\n        record(3);\n",
            "    }\n    record(40);"
        )
    );
}

#[test]
fn loop_defers_flush_at_body_end_before_the_for_update() {
    let c = generated(
        "extern \"C\" fn record(x: i32); #[export] fn f(c: bool) { while (c) { defer record(1); record(2); } for (let mut i = 0; i < 2; i = 2) { defer record(3); record(4); } }",
    );
    let body = function_body(&c, "void f(bool c)");
    assert!(
        body.contains("        record(2);\n        record(1);\n    }"),
        "{c}"
    );
    assert!(body.contains(
        "                record(4);\n                record(3);\n            }\n            i = 2;"
    ), "{c}");
}

#[test]
fn deferred_blocks_and_ifs_keep_relative_indentation() {
    let c = generated(
        "extern \"C\" fn record(x: i32); #[export] fn f(c: bool) { defer { let x = 1; record(x); } defer if (c) { record(2); } else { record(3); } }",
    );
    assert_eq!(
        function_body(&c, "void f(bool c)"),
        concat!(
            "    if (c) {\n        record(2);\n    } else {\n        record(3);\n    }\n",
            "    {\n        const i32 x = 1;\n        record(x);\n    }"
        )
    );
}

#[test]
fn planned_defer_is_rendered_once_and_pasted_at_multiple_returns() {
    let c = generated(
        "extern \"C\" fn record2(a: i32, b: i32); fn one() -> i32 { return 1; } #[export] fn f(c: bool) -> i32 { defer record2(one(), one()); if (c) { return 2; } return 3; }",
    );
    let body = function_body(&c, "i32 f(bool c)");
    assert_eq!(body.matches("record2(").count(), 2, "{c}");
    assert_eq!(body.matches("one()").count(), 4, "{c}");
}

fn compile_c(case: &str, c: &str, harness: Option<&str>) {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/defer-task12/generated")
        .join(case);
    std::fs::create_dir_all(&directory).unwrap();
    let source = directory.join("generated.c");
    std::fs::write(&source, format!("{c}\n{}", harness.unwrap_or_default())).unwrap();
    let mut command = std::process::Command::new("gcc");
    command.args(["-std=c11", "-Wall", "-Wextra", "-Werror"]);
    let output = if harness.is_some() {
        directory.join("check.exe")
    } else {
        command.arg("-c");
        directory.join("check.o")
    };
    let result = command
        .arg(&source)
        .arg("-o")
        .arg(&output)
        .output()
        .unwrap();
    std::fs::write(source.with_extension("stdout.log"), &result.stdout).unwrap();
    std::fs::write(source.with_extension("stderr.log"), &result.stderr).unwrap();
    assert!(
        result.status.success(),
        "{case}: {}\n{}\n{c}",
        result.status,
        String::from_utf8_lossy(&result.stderr)
    );
    if harness.is_some() {
        let result = std::process::Command::new(output).output().unwrap();
        assert!(result.status.success(), "{case}: {result:?}");
    }
}

#[test]
fn unreachable_planned_defer_still_uses_its_temporaries_in_c() {
    let c = generated(
        "extern \"C\" fn record2(a: i32, b: i32); fn one() -> i32 { return 1; } #[export] fn f() -> i32 { return 0; defer record2(one(), one()); }",
    );
    let body = function_body(&c, "i32 f(void)");
    assert!(
        body.find("return 0;").unwrap() < body.find("record2(").unwrap(),
        "{c}"
    );
    compile_c("unreachable", &c, None);
}

#[test]
fn deferred_array_return_compiles_as_c11() {
    let c = generated(
        "extern \"C\" fn record(x: i32); fn f() -> [i32; 2] { defer record(1); return [1, 2]; } fn main() -> i32 { f(); return 0; }",
    );
    assert!(c.contains("cytlus_array_i32_2 cytlus_return = ("), "{c}");
    compile_c("array_return", &c, None);
}

#[test]
fn deferred_checked_return_groups_the_comma_initializer() {
    let c = generated(
        "extern \"C\" fn record(x: i32); #[export] fn f(x: i32) -> i32 { defer record(1); return x + 1; }",
    );
    assert!(c.contains("i32 cytlus_return = ("), "{c}");
    assert!(!c.contains("const i32 cytlus_return"), "{c}");
    compile_c("checked_return", &c, None);
}

#[test]
fn return_storage_avoids_user_names_and_other_functions() {
    let c = generated(
        "extern \"C\" fn record(x: i32); #[export] fn f(cytlus_return: i32) -> i32 { defer record(cytlus_return); return cytlus_return; } #[export] fn g(cytlus_return_0: i32) -> i32 { defer record(cytlus_return_0); return cytlus_return_0; }",
    );
    assert!(c.contains("i32 cytlus_return_1 = cytlus_return;"), "{c}");
    assert!(c.contains("i32 cytlus_return_2 = cytlus_return_0;"), "{c}");
    compile_c("return_names", &c, None);
}

#[test]
fn functions_called_only_from_defer_are_kept_in_imported_modules() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "root.cyt",
        "import util; fn main() -> i32 { defer util.cleanup(); return 0; }",
    );
    sources.add_file("util.cyt", "extern \"C\" fn record(x: i32); pub fn cleanup() { record(42); } pub fn unused() { record(99); }");
    let c = compile_program("root.cyt", &sources, TargetProfile::Hosted).unwrap();
    assert!(c.contains("record(42);"), "{c}");
    assert!(!c.contains("record(99);"), "{c}");
    let call = c
        .lines()
        .find(|line| line.trim_end().ends_with("cleanup();"))
        .expect("deferred module call");
    let name = call.trim().trim_end_matches("();");
    assert!(c.contains(&format!("void {name}(void) {{")), "{c}");
}

#[test]
fn execution_preserves_return_values_lifo_and_iteration_order() {
    let c = generated(concat!(
        "extern \"C\" fn record(x: i32);",
        "#[export] fn f() -> i32 { let mut x = 7; defer { record(x); x = 9; } defer record(2); x = 8; return x; }",
        "#[export] fn nested(c: bool) -> i32 { defer record(1); if (c) { defer record(2); return 3; } return 4; }",
        "#[export] fn loops() { let mut n = 0; while (n < 2) { defer record(n); n = n + 1; } for (let mut i = 0; i < 2; i = i + 1) { defer record(i); record(9); } }",
        "fn unreachable() -> i32 { return 0; defer record(99); }",
        "#[export] fn run_unreachable() -> i32 { return unreachable(); }"
    ));
    compile_c(
        "execution",
        &c,
        Some(concat!(
            "static i32 events[16]; static int count;\n",
            "void record(i32 x) { events[count++] = x; }\n",
            "int main(void) {\n",
            "    if (f() != 8 || nested(true) != 3 || nested(false) != 4 || run_unreachable() != 0) return 1;\n",
            "    loops();\n",
            "    const i32 expected[] = {2, 8, 2, 1, 1, 1, 2, 9, 0, 9, 1};\n",
            "    if (count != (int)(sizeof expected / sizeof *expected)) return 2;\n",
            "    for (int i = 0; i < count; ++i) if (events[i] != expected[i]) return 3;\n",
            "    return 0;\n}"
        )),
    );
}
