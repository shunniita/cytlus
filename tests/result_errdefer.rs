use cytlus::ast::{DeferBody, DeferCondition, Statement};
use cytlus::diagnostic::{Diagnostic, Span};
use cytlus::lexer::Lexer;
use cytlus::modules::{InMemoryModuleSource, load_program};
use cytlus::parser::Parser;
use cytlus::validated::validate_program;
use cytlus::{TargetProfile, compile_program};

const RESULT_REQUIRED: &str = "`errdefer` requires a direct bundled `std.Result` return type";

#[test]
fn return_type_requires_the_bundled_result_declaration() {
    for parameters in ["", "<T>"] {
        for (declarations, ty, value) in [
            ("", "i32", "0"),
            ("", "std.Option<i32>", "std.Option::<i32>::None()"),
            (
                "enum Result { Ok(i32), Err(i32) }",
                "Result",
                "Result::Err(0)",
            ),
            (
                "struct Wrap { value: std.Result<i32, i32> }",
                "Wrap",
                "Wrap { value: std.Result::<i32, i32>::Err(0) }",
            ),
            (
                "",
                "(std.Result<i32, i32>, i32)",
                "(std.Result::<i32, i32>::Err(0), 0)",
            ),
        ] {
            let source = format!(
                "import std; {declarations} fn f{parameters}() -> {ty} {{ errdefer {{}} return {value}; }}"
            );
            rejects(&source, &[(RESULT_REQUIRED, "errdefer")]);
        }
    }
    for calls in [
        "",
        "fn main() { f::<std.Result<i32, i32>>(std.Result::<i32, i32>::Err(0)); }",
    ] {
        rejects(
            &format!("import std; fn f<T>(x: T) -> T {{ errdefer {{}} return x; }} {calls}"),
            &[(RESULT_REQUIRED, "errdefer")],
        );
    }
}

#[test]
fn byte_identical_local_std_has_no_bundled_provenance() {
    for generic in [false, true] {
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let source = source("errdefer record(1);", generic);
            let mut modules = InMemoryModuleSource::new();
            modules.add_file("main.cyt", &source);
            let loaded = load_program("main.cyt", &modules).unwrap();
            let standard = &loaded.sources.files()[1].source;
            modules.add_file("std.cyt", standard);
            let failure = compile_program("main.cyt", &modules, profile).unwrap_err();
            assert_eq!(failure.diagnostics.len(), 1, "{:?}", failure.diagnostics);
            let diagnostic = &failure.diagnostics[0];
            assert_eq!(
                diagnostic.message,
                "module name `std` is reserved and cannot be defined by local file `std.cyt`"
            );
            let (file, local) = failure.sources.locate(diagnostic.span);
            assert_eq!(file.display_path, "main.cyt");
            assert_eq!(&file.source[local.start..local.end], "std");

            let parameters = if generic { "<T>" } else { "" };
            let user_source = format!(
                "import fake; fn f{parameters}(c: bool) -> fake.Result<i32, i32> {{ errdefer {{}} return fake.Result::<i32, i32>::Err(0); }}"
            );
            let mut fake_modules = InMemoryModuleSource::new();
            fake_modules.add_file("main.cyt", &user_source);
            fake_modules.add_file("fake.cyt", standard);
            let fake_failure = compile_program("main.cyt", &fake_modules, profile).unwrap_err();
            assert_eq!(
                fake_failure.diagnostics.len(),
                1,
                "{:?}",
                fake_failure.diagnostics
            );
            assert_eq!(fake_failure.diagnostics[0].message, RESULT_REQUIRED);
            let (file, local) = fake_failure
                .sources
                .locate(fake_failure.diagnostics[0].span);
            assert_eq!(file.display_path, "main.cyt");
            assert_eq!(&file.source[local.start..local.end], "errdefer");
        }
    }
}

#[test]
fn public_validation_does_not_infer_provenance_from_loaded_ast() {
    for generic in [false, true] {
        let source = source("errdefer record(1);", generic);
        let mut modules = InMemoryModuleSource::new();
        modules.add_file("main.cyt", &source);
        let loaded = load_program("main.cyt", &modules).unwrap();
        let diagnostics = validate_program(&loaded.program).unwrap_err();
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].message, RESULT_REQUIRED);
        let (file, local) = loaded.sources.locate(diagnostics[0].span);
        assert_eq!(&file.source[local.start..local.end], "errdefer");
        let mut modules = InMemoryModuleSource::new();
        modules.add_file("main.cyt", source.replace("errdefer", "defer"));
        let loaded = load_program("main.cyt", &modules).unwrap();
        validate_program(&loaded.program).unwrap();
    }
}

#[test]
fn bundled_result_allows_ordinary_payload_types() {
    for parameters in ["", "<T>"] {
        for (ty, value) in [
            ("bool", "false"),
            ("str", "\"error\""),
            ("[i32; 2]", "[1, 2]"),
            ("Owned", "Owned { value: 1 }"),
        ] {
            let source = format!(
                "import std; #[move] struct Owned {{ value: i32 }} fn f{parameters}() -> std.Result<{ty}, {ty}> {{ errdefer {{}} return std.Result::<{ty}, {ty}>::Err({value}); }}"
            );
            accepts(&source);
        }
    }
}

fn source(body: &str, generic: bool) -> String {
    let parameters = if generic { "<T>" } else { "" };
    format!(
        "import std; fn record(x: i32) {{}} fn f{parameters}(c: bool) -> std.Result<i32, i32> {{ {body} return std.Result::<i32, i32>::Err(0); }}"
    )
}

fn accepts(source: &str) {
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let mut modules = InMemoryModuleSource::new();
        modules.add_file("main.cyt", source);
        compile_program("main.cyt", &modules, profile).unwrap();
    }
}

fn rejects(source: &str, expected: &[(&str, &str)]) {
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let mut modules = InMemoryModuleSource::new();
        modules.add_file("main.cyt", source);
        let diagnostics = compile_program("main.cyt", &modules, profile)
            .expect_err("invalid errdefer must stop before generating C")
            .diagnostics;
        assert_eq!(
            diagnostics.len(),
            expected.len(),
            "{source}\n{diagnostics:?}"
        );
        for (message, needle) in expected {
            let start = if *needle == "return" {
                source.find(needle)
            } else {
                source.rfind(needle)
            }
            .unwrap();
            let span = Span::new(start, start + needle.len());
            assert!(
                diagnostics
                    .iter()
                    .any(|d: &Diagnostic| d.span == span && d.message.contains(message)),
                "expected {message:?} at {span:?}: {source}\n{diagnostics:?}"
            );
        }
    }
}

#[test]
fn ownership_checked_returns_generate_c() {
    for (parameters, calls) in [
        ("", ""),
        ("<T>", ""),
        (
            "<T>",
            "fn main() { f::<i32>(Handle {}); f::<bool>(Handle {}); }",
        ),
    ] {
        let source = format!(
            "import std; #[move] struct Handle {{}} fn consume(h: Handle) {{}}
            fn f{parameters}(h: Handle) -> std.Result<Handle, i32> {{
                errdefer consume(h); return ((std.Result::<Handle, i32>::Ok((h))));
            }} {calls}"
        );
        accepts(&source);
    }
    accepts(
        "import std; #[move] struct Handle {} fn inspect(h: &Handle) {} fn consume(h: Handle) {}
        fn choose() -> std.Result<i32, i32> { return std.Result::<i32, i32>::Err(0); }
        fn f(h: Handle) -> std.Result<i32, i32> {
            errdefer inspect(&h); defer consume(h); return std.Result::<i32, i32>::Ok(1);
        }",
    );
}

#[test]
fn ownership_violations_report_the_move() {
    for (result, body, keyword) in [
        (
            "Handle, i32",
            "errdefer consume(h); return std.Result::<Handle, i32>::Ok(helper(h));",
            "errdefer",
        ),
        (
            "i32, Handle",
            "errdefer consume(h); return std.Result::<i32, Handle>::Err(h);",
            "errdefer",
        ),
        (
            "Handle, i32",
            "errdefer consume(h); defer inspect(&h); return std.Result::<Handle, i32>::Ok(h);",
            "defer",
        ),
        (
            "i32, i32",
            "errdefer inspect(&h); defer consume(h); return choose(flag);",
            "errdefer",
        ),
        (
            "i32, i32",
            "defer inspect(&h); defer consume(h); errdefer { while true {} } return choose(flag);",
            "defer",
        ),
    ] {
        for parameters in ["", "<T>"] {
            let source = format!(
                "import std; #[move] struct Handle {{}} fn inspect(h: &Handle) {{}}
                fn consume(h: Handle) {{}} fn helper(h: Handle) -> Handle {{ return h; }}
                fn choose(flag: bool) -> std.Result<i32, i32> {{
                    if flag {{ return std.Result::<i32, i32>::Ok(1); }}
                    return std.Result::<i32, i32>::Err(0);
                }}
                fn f{parameters}(h: Handle, flag: bool) -> std.Result<{result}> {{ {body} }}"
            );
            for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
                let mut modules = InMemoryModuleSource::new();
                modules.add_file("main.cyt", &source);
                let failure = compile_program("main.cyt", &modules, profile).unwrap_err();
                assert_eq!(
                    failure.diagnostics.len(),
                    1,
                    "{source}\n{:?}",
                    failure.diagnostics
                );
                let diagnostic = &failure.diagnostics[0];
                assert_eq!(
                    diagnostic.message,
                    format!("cannot move a value protected by {keyword}")
                );
                let (file, local) = failure.sources.locate(diagnostic.span);
                assert_eq!(file.display_path, "main.cyt");
                assert_eq!(&file.source[local.start..local.end], "h");
                let start = source.rfind("(h)").unwrap() + 1;
                assert_eq!(diagnostic.span, Span::new(start, start + 1));
            }
        }
    }
}

#[test]
fn valid_bodies_parse_and_generate_c() {
    for body in [
        "errdefer record(1);",
        "errdefer if (c) { record(1); } else if (false) { record(2); }",
        "errdefer match(c) { true => { record(1); }, false => { record(2); } }",
        "errdefer { let x = 1; record(x); }",
        "let mut x = 1; errdefer x = 2;",
        "errdefer { let x = 1; record(x); } let x = 2;",
    ] {
        for generic in [false, true] {
            let source = source(body, generic);
            let mut parser = Parser::new(Lexer::new(source.clone()));
            parser.parse_program();
            assert!(
                parser.diagnostics.is_empty(),
                "{source}\n{:?}",
                parser.diagnostics
            );
            accepts(&source);
        }
    }
}

#[test]
fn both_keywords_keep_their_condition_and_share_the_body_ast() {
    let source = "fn f() { defer f(); errdefer f(); }";
    let mut parser = Parser::new(Lexer::new(source.to_owned()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty());
    for (statement, expected) in program.functions[0]
        .body
        .statements
        .iter()
        .zip([DeferCondition::Always, DeferCondition::OnError])
    {
        let Statement::Defer {
            token,
            condition,
            body: DeferBody::Statement(_),
        } = statement
        else {
            panic!("expected deferred expression statement: {statement:?}");
        };
        assert_eq!(*condition, expected);
        assert_eq!(
            token.literal,
            if expected == DeferCondition::Always {
                "defer"
            } else {
                "errdefer"
            }
        );
    }
    let diagnostics = validate_program(&program).unwrap_err();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].message, RESULT_REQUIRED);
}

#[test]
fn generic_instances_and_imported_unused_bodies_cannot_bypass_validation() {
    let template = "import std; fn record(x: i32) {} fn f<T>(x: T) -> std.Result<T, i32> { BODY return std.Result::<T, i32>::Err(0); } fn main() { f::<i32>(1); f::<bool>(false); }";
    accepts(&template.replace("BODY", "errdefer record(1);"));
    rejects(
        &template.replace("BODY", "errdefer unknown();"),
        &[("undefined", "unknown")],
    );
    for generic in [false, true] {
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let mut modules = InMemoryModuleSource::new();
            modules.add_file("main.cyt", "import unused; fn main() {}");
            modules.add_file("unused.cyt", source("errdefer unknown();", generic));
            let failure = compile_program("main.cyt", &modules, profile).unwrap_err();
            assert_eq!(failure.diagnostics.len(), 1, "{:?}", failure.diagnostics);
            assert!(failure.diagnostics[0].message.contains("undefined"));
        }
    }
}

#[test]
fn nested_registration_is_rejected_at_the_keyword() {
    for body in [
        "if (c) { errdefer record(1); }",
        "if (c) {} else if (false) { errdefer record(1); }",
        "while (c) { errdefer record(1); }",
        "for (;;) { errdefer record(1); }",
        "for i in 0..2 { errdefer record(i); }",
        "let items: [i32; 2] = [1, 2]; for x in items { errdefer record(x); }",
        "let std.Option::Some(x) = std.Option::<i32>::Some(1) else { errdefer record(1); return std.Result::<i32, i32>::Err(0); };",
        "match(c) { true => { errdefer record(1); }, false => {} }",
    ] {
        for generic in [false, true] {
            rejects(
                &source(body, generic),
                &[("only allowed directly in a function body", "errdefer")],
            );
        }
    }
}

#[test]
fn deferred_bodies_reject_each_nested_registration_and_escape() {
    for outer in ["defer", "errdefer"] {
        for (inner, keyword) in [
            ("defer record(1);", "defer"),
            ("errdefer record(1);", "errdefer"),
            ("return std.Result::<i32, i32>::Err(1);", "return"),
            ("while (c) { break; }", "break"),
            ("while (c) { continue; }", "continue"),
        ] {
            for generic in [false, true] {
                let body = format!("{outer} {{ {inner} }}");
                rejects(
                    &source(&body, generic),
                    &[(
                        &format!("`{keyword}` is not allowed inside `{outer}`"),
                        keyword,
                    )],
                );
            }
        }
    }
}

#[test]
fn nested_deferred_match_let_else_and_escapes_are_rejected() {
    for generic in [false, true] {
        rejects(
            &source(
                "errdefer match(c) { true => { defer record(1); }, false => {} }",
                generic,
            ),
            &[("`defer` is not allowed inside `errdefer`", "defer")],
        );
        rejects(
            &source(
                "errdefer { let std.Option::Some(x) = std.Option::<i32>::Some(1) else { return std.Result::<i32, i32>::Err(1); }; }",
                generic,
            ),
            &[("`return` is not allowed inside `errdefer`", "return")],
        );
        rejects(
            &source(
                "errdefer { defer { return std.Result::<i32, i32>::Err(1); } }",
                generic,
            ),
            &[
                ("`defer` is not allowed inside `errdefer`", "defer"),
                ("`return` is not allowed inside `defer`", "return"),
            ],
        );
    }
    for (body, keyword) in [
        ("errdefer break;", "break"),
        ("errdefer continue;", "continue"),
    ] {
        rejects(
            &source(body, false),
            &[
                (
                    &format!("`{keyword}` is not allowed inside `errdefer`"),
                    keyword,
                ),
                (&format!("`{keyword}` outside of a loop"), keyword),
            ],
        );
    }
}

#[test]
fn deferred_name_type_mutability_and_shadow_errors_are_rejected() {
    for (body, message, needle) in [
        ("errdefer unknown();", "undefined", "unknown"),
        ("errdefer record(x); let x = 1;", "undefined", "x);"),
        ("errdefer record(true);", "expected `i32`", "true"),
        ("let x = 1; errdefer x = 2;", "immutable", "x = 2"),
        (
            "let x = 1; errdefer record(x); let x = 2;",
            "used by an earlier `errdefer`",
            "x = 2",
        ),
        (
            "let x = 1; errdefer record(x); if (c) { let x = 2; }",
            "used by an earlier `errdefer`",
            "x = 2",
        ),
        (
            "let x = 1; errdefer record(x); for x in 0..2 {}",
            "used by an earlier `errdefer`",
            "x in",
        ),
        (
            "let x = 1; errdefer record(x); let (x, y) = (2, 3);",
            "used by an earlier `errdefer`",
            "x, y",
        ),
        (
            "let x = 1; errdefer record(x); let std.Option::Some(x) = std.Option::<i32>::Some(2) else { return std.Result::<i32, i32>::Err(0); };",
            "used by an earlier `errdefer`",
            "x) =",
        ),
    ] {
        for generic in [false, true] {
            let source = source(body, generic);
            for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
                let mut modules = InMemoryModuleSource::new();
                modules.add_file("main.cyt", &source);
                let diagnostics = compile_program("main.cyt", &modules, profile)
                    .unwrap_err()
                    .diagnostics;
                assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:?}");
                assert!(diagnostics[0].message.contains(message), "{diagnostics:?}");
                let start = source.rfind(needle).unwrap();
                let end = if needle == "true" || needle == "unknown" {
                    start + needle.len()
                } else {
                    start + 1
                };
                assert_eq!(
                    diagnostics[0].span,
                    Span::new(start, end),
                    "{diagnostics:?}"
                );
            }
        }
    }
}

#[test]
fn malformed_bodies_report_the_actual_keyword_and_position() {
    for (body, needle) in [
        ("errdefer;", ";"),
        ("errdefer let x = 1;", "let"),
        ("errdefer while (true) {}", "while"),
        ("errdefer for (;;) {}", "for"),
        ("errdefer return;", "return"),
        ("errdefer defer record(1);", "defer record"),
        ("errdefer errdefer record(1);", "errdefer record"),
    ] {
        let source = format!("fn record(x: i32) {{}} fn f() {{ {body} }}");
        let mut parser = Parser::new(Lexer::new(source.clone()));
        parser.parse_program();
        let diagnostic = parser.diagnostics.first().unwrap();
        assert!(
            diagnostic.message.contains("after `errdefer`"),
            "{source}\n{diagnostic:?}"
        );
        let start = source.rfind(needle).unwrap();
        let len = needle.split_whitespace().next().unwrap().len();
        assert_eq!(diagnostic.span, Span::new(start, start + len));
        let mut modules = InMemoryModuleSource::new();
        modules.add_file("main.cyt", &source);
        assert_eq!(
            compile_program("main.cyt", &modules, TargetProfile::Hosted)
                .unwrap_err()
                .diagnostics,
            parser.diagnostics
        );
    }
    for source in ["fn f() { errdefer", "fn f() { errdefer }"] {
        let mut parser = Parser::new(Lexer::new(source.to_owned()));
        parser.parse_program();
        assert_eq!(parser.diagnostics.len(), 1);
        let diagnostic = &parser.diagnostics[0];
        assert!(diagnostic.message.contains("after `errdefer`"));
        let start = source.find('}').unwrap_or(source.len());
        assert_eq!(diagnostic.span, Span::new(start, source.len()));
    }
}

#[test]
fn errdefer_is_reserved_in_declarations_and_type_parameters() {
    for (source, message) in [
        ("fn errdefer() {}", "a function name"),
        ("struct errdefer { x: i32 }", "a struct name"),
        ("enum errdefer { A }", "an enum name"),
        ("struct S { errdefer: i32 }", "a field name"),
        ("fn f(errdefer: i32) {}", "a parameter name"),
        ("fn f() { let errdefer = 1; }", "a variable name"),
        ("fn f<errdefer>() {}", "type parameter"),
    ] {
        rejects(source, &[(message, "errdefer")]);
    }
}

#[test]
fn nested_literals_check_their_own_cleanup_and_loop_context() {
    rejects(
        "import std; fn f() -> std.Result<i32, i32> {
            let g = fn() -> i32 { errdefer {} return 1; };
            return std.Result::<i32, i32>::Ok(g());
        }",
        &[(RESULT_REQUIRED, "errdefer")],
    );
    rejects(
        "import std; fn main() {
            let f = fn() -> i32 { defer {
                let std.Option::Some(v) = std.Option::<i32>::None() else { return 1; };
            } return 0; };
        }",
        &[("`return` is not allowed inside `defer`", "return")],
    );
    for keyword in ["break", "continue"] {
        rejects(
            &format!("fn main() {{ while true {{ let f = fn() -> Unit {{ {keyword}; }}; }} }}"),
            &[(&format!("`{keyword}` outside of a loop"), keyword)],
        );
    }
}
