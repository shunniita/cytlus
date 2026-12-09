use cytlus::ast::{Expression, Program, Statement};
use cytlus::diagnostic::Span;
use cytlus::lexer::Lexer;
use cytlus::parser::Parser;
use cytlus::types::TypeSyntax;
use cytlus::{CompileInput, TargetProfile, compile_with_profile};

fn parse(source: &str) -> Program {
    let mut parser = Parser::new(Lexer::new(source.into()));
    let program = parser.parse_program();
    assert!(
        parser.diagnostics.is_empty(),
        "{source}: {:?}",
        parser.diagnostics
    );
    program
}

fn text(source: &str, span: Span) -> &str {
    &source[span.start..span.end]
}

#[test]
fn parser_accepts_function_types_and_literals_without_consuming_following_items() {
    let source = "fn use_it(f: fn(i32, bool) -> i32) -> i32 { return f(1, true); } fn main() -> i32 { let f = fn(x: i32, yes: bool) -> i32 { return x; }; use_it(fn(x: i32, yes: bool) -> i32 { return x; }); fn() -> Unit {}; return 0; } fn after() {}";
    let mut parser = Parser::new(Lexer::new(source.into()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    assert_eq!(program.functions.len(), 3);
    assert_eq!(program.functions[1].body.statements.len(), 4);
    assert_eq!(program.functions[2].name.value, "after");
}

#[test]
fn function_syntax_preserves_nested_types_and_literal_body_spans() {
    let source = "fn main(f: fn([i32; 2], (bool, str), fn() -> Unit) -> [bool; 3]) { let outer = fn(x: [i32; 2], y: bool) -> i32 { let inner = fn() -> Unit {}; return x[0]; }; }";
    let program = parse(source);
    let signature = &program.functions[0].params[0].param_type;
    let TypeSyntax::Function {
        parameters,
        return_type,
        ..
    } = signature
    else {
        panic!("{signature:?}")
    };
    assert_eq!(
        text(source, signature.span()),
        "fn([i32; 2], (bool, str), fn() -> Unit) -> [bool; 3]"
    );
    assert_eq!(
        parameters
            .iter()
            .map(|t| text(source, t.span()))
            .collect::<Vec<_>>(),
        ["[i32; 2]", "(bool, str)", "fn() -> Unit"]
    );
    assert_eq!(text(source, return_type.span()), "[bool; 3]");
    let Statement::Let { value, .. } = &program.functions[0].body.statements[0] else {
        panic!()
    };
    let Expression::FunctionLiteral {
        token,
        params,
        return_type,
        body,
    } = value
    else {
        panic!("{value:?}")
    };
    assert_eq!(text(source, token.span), "fn");
    assert_eq!(text(source, params[0].span()), "x");
    assert_eq!(text(source, params[0].param_type.span()), "[i32; 2]");
    assert_eq!(text(source, params[1].span()), "y");
    assert_eq!(text(source, params[1].param_type.span()), "bool");
    assert_eq!(text(source, return_type.span()), "i32");
    assert_eq!(text(source, body.token.span), "{");
    assert_eq!(text(source, body.close), "}");
    assert_eq!(
        text(source, value.span()),
        "fn(x: [i32; 2], y: bool) -> i32 { let inner = fn() -> Unit {}; return x[0]; }"
    );
    let Statement::Let { value: inner, .. } = &body.statements[0] else {
        panic!()
    };
    let Expression::FunctionLiteral {
        params,
        return_type,
        body,
        ..
    } = inner
    else {
        panic!()
    };
    assert!(params.is_empty());
    assert!(body.statements.is_empty());
    assert_eq!(text(source, return_type.span()), "Unit");
    assert_eq!(text(source, inner.span()), "fn() -> Unit {}");
}

#[test]
fn recursive_type_positions_and_expression_positions_share_function_syntax() {
    for source in [
        "struct Holder { f: [fn() -> Unit; 2] } fn main() {}",
        "enum Holder { Item(fn(i32) -> bool) } fn main() {}",
        "fn main() -> fn() -> Unit { return fn() -> Unit {}; }",
        "fn main() { let f: (fn() -> Unit, fn(bool) -> bool) = (fn() -> Unit {}, fn(x: bool) -> bool { return x; }); }",
        "fn main() { let xs = [fn() -> Unit {}, fn() -> Unit {}]; take::<fn() -> Unit>(fn() -> Unit {}); }",
        "fn main() { if true { fn() -> Unit {}; } while false { fn() -> Unit {}; } defer { fn() -> Unit {}; } }",
        "import check; fn main(f: fn(check.Item<i32>) -> bool) {}",
        "fn main() { let f = Holder::<fn() -> Unit> { value: fn() -> Unit {} }; }",
        "fn main() { let f = Choice::<fn() -> Unit>::Some(fn() -> Unit {}); }",
    ] {
        parse(source);
    }
}

#[test]
fn malformed_function_syntax_reports_the_missing_component_and_recovers() {
    for (fragment, message, found, suffix) in [
        (
            "fn bad(f: fn(i32) bool) {}",
            "expected `->` after the function parameter types, found `bool`",
            "bool",
            "bool) {}",
        ),
        (
            "fn bad(f: fn(i32,) -> bool) {}",
            "expected a function parameter type, found `)`",
            ")",
            ") -> bool) {}",
        ),
        (
            "fn bad(f: fn() -> ) {}",
            "expected a return type after `->`, found `)`",
            ")",
            ") {}",
        ),
        (
            "fn bad() { let f = fn(x:) -> i32 {}; }",
            "expected a parameter type, found `)`",
            ")",
            ") -> i32",
        ),
        (
            "fn bad() { let f = fn(x: i32) i32 {}; }",
            "expected `->` after the function literal parameters, found `i32`",
            "i32",
            "i32 {}; }",
        ),
        (
            "fn bad() { let f = fn() -> {}; }",
            "expected a return type after `->`, found `{`",
            "{",
            "{}; }",
        ),
    ] {
        let source = format!("{fragment} fn after() {{}}");
        let mut parser = Parser::new(Lexer::new(source.clone()));
        let program = parser.parse_program();
        assert_eq!(parser.diagnostics[0].message, message, "{source}");
        assert_eq!(text(&source, parser.diagnostics[0].span), found, "{source}");
        let start = source.find(suffix).unwrap();
        assert_eq!(
            parser.diagnostics[0].span,
            Span::new(start, start + found.len()),
            "{source}"
        );
        assert!(
            program.functions.iter().any(|f| f.name.value == "after"),
            "{source}: {program:?}"
        );
    }
}

#[test]
fn unclosed_literal_body_keeps_the_named_function_recovery_boundary() {
    let source = "fn bad() { let f = fn() -> Unit { let x = 1; fn after() {}";
    let mut parser = Parser::new(Lexer::new(source.into()));
    let program = parser.parse_program();
    assert_eq!(parser.diagnostics.len(), 1);
    assert_eq!(
        parser.diagnostics[0].message,
        "expected `}` to close the block, found `fn`"
    );
    assert_eq!(text(source, parser.diagnostics[0].span), "{");
    let start = source.find("{ let x").unwrap();
    assert_eq!(parser.diagnostics[0].span, Span::new(start, start + 1));
    assert_eq!(program.functions.len(), 1);
    assert_eq!(program.functions[0].name.value, "after");
}

#[test]
fn public_compilation_rejects_invalid_function_type_positions_in_unused_declarations() {
    for (source, expected) in [
        (
            "fn unused<T>(x: T) { let f: fn() -> Unit = 0; } fn main() {}",
            "function types are only allowed as ordinary named function parameter types",
        ),
        (
            "struct Holder<T> { value: fn() -> Unit } fn main() {}",
            "function types are only allowed as ordinary named function parameter types",
        ),
    ] {
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let failure = compile_with_profile(
                CompileInput {
                    source_name: "functions.cyt",
                    source,
                },
                profile,
            )
            .unwrap_err();
            assert_eq!(failure.diagnostics.len(), 1, "{source}: {failure:?}");
            assert_eq!(failure.diagnostics[0].message, expected, "{source}");
            assert!(text(source, failure.diagnostics[0].span).starts_with("fn"));
        }
    }
}

#[test]
fn valid_literals_do_not_hide_existing_type_errors() {
    for source in [
        "fn main() { let bad: bool = 1; let f = fn() -> Unit {}; }",
        "fn main() { let f = fn() -> Unit {}; let bad: bool = 1; }",
    ] {
        let failure = compile_with_profile(
            CompileInput {
                source_name: "functions.cyt",
                source,
            },
            TargetProfile::Hosted,
        )
        .unwrap_err();
        assert!(
            failure
                .diagnostics
                .iter()
                .any(|d| text(source, d.span) == "1" && !d.message.contains("not yet supported")),
            "{failure:?}"
        );
    }
}

#[test]
fn cli_reports_source_diagnostics_without_writing_c_in_both_profiles() {
    let path =
        std::env::temp_dir().join(format!("cytlus-closure-parser-{}.cyt", std::process::id()));
    for (source, expected, errors) in [
        (
            "fn main() { let x = 1; let f = fn() -> Unit { x = 2; }; }",
            "cannot assign",
            1,
        ),
        (
            "fn unused<T>(x: T) { let f = fn() -> Unit { x; }; } fn main() {}",
            "captured bindings must be initialized concrete copy values",
            1,
        ),
        (
            "extern \"C\" fn unused(f: fn(str) -> Unit); fn main() {}",
            "callback function types",
            1,
        ),
        (
            "fn main() { let f = fn() -> Unit {}; let n: bool = 7; }",
            "expected `bool`, found `i32`",
            1,
        ),
        (
            "fn main() { let n: bool = 7; let f = fn() -> Unit {}; }",
            "expected `bool`, found `i32`",
            1,
        ),
        (
            "fn main() { let f = fn() Unit {}; }",
            "expected `->` after the function literal parameters",
            1,
        ),
        (
            "fn main() { let f = fn(x: i32) -> i32 { return x; }; f(true); }",
            "expected `i32`, found `bool`",
            1,
        ),
        (
            "fn main() { let f = fn(x: i32) -> i32 { return x; }; f(); }",
            "takes 1 argument(s) but 0 were supplied",
            1,
        ),
        (
            "fn main() { let f = fn() -> bool { return 1; }; }",
            "expected `bool`, found `i32`",
            1,
        ),
        (
            "fn main() { let f = fn(b: bool) -> i32 { if b { return 1; } }; }",
            "function literal does not return a value on every path",
            1,
        ),
        (
            "fn take(f: fn(Unit) -> Unit) {} fn main() {}",
            "`Unit` holds no value, so it cannot be used here",
            1,
        ),
        (
            "#[move] struct Handle { n: i32 } fn unused(h: Handle) { let f = fn() -> i32 { return h.n; }; } fn main() {}",
            "captured bindings must be initialized concrete copy values",
            1,
        ),
        (
            "fn unused(x: &i32) { let f = fn() -> i32 { return x; }; } fn main() {}",
            "captured bindings must be initialized concrete copy values",
            1,
        ),
        (
            "fn main() { let mut xs: [i32; 2] = [3, 4]; let f = fn() -> i32 { xs[0] = 9; return xs[1]; }; }",
            "cannot assign to a field or element of immutable variable `xs`",
            1,
        ),
        (
            "struct Pair { a: i32 } fn change(x: &mut i32) {} fn main() { let mut p = Pair { a: 3 }; let f = fn() -> Unit { change(&mut p.a); }; }",
            "cannot create mutable reference to immutable place `p`",
            1,
        ),
        (
            "fn main() { let f = fn() -> Unit {}; let alias = f; }",
            "callable bindings are only allowed",
            1,
        ),
        (
            "fn main() { let mut f = fn() -> Unit {}; }",
            "function literals are only allowed",
            1,
        ),
        (
            "fn main() { let f = fn() -> Unit {}; let xs = [f]; }",
            "callable bindings are only allowed",
            1,
        ),
        (
            "fn main() { let f = fn() -> Unit {}; f == f; }",
            "callable bindings are only allowed",
            2,
        ),
        (
            "#[export] fn outside(f: fn() -> Unit) {} fn main() {}",
            "function types",
            1,
        ),
    ] {
        for freestanding in [false, true] {
            std::fs::write(&path, source).unwrap();
            let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_cytlusc"));
            if freestanding {
                command.arg("--freestanding");
            }
            let result = command.arg(&path).output().unwrap();
            std::fs::remove_file(&path).unwrap();
            let stderr = String::from_utf8(result.stderr).unwrap();
            assert_eq!(result.status.code(), Some(1), "{source}: {stderr}");
            assert!(result.stdout.is_empty(), "{source}: {:?}", result.stdout);
            assert!(stderr.contains(expected), "{source}: {stderr}");
            assert!(
                stderr
                    .lines()
                    .any(|line| line.starts_with(" --> ") && line.contains(".cyt:1:")),
                "{source}: {stderr}"
            );
            assert_eq!(
                stderr.matches("error:").count(),
                errors,
                "{source}: {stderr}"
            );
            assert!(!stderr.contains("panicked"), "{stderr}");
        }
    }
}

#[test]
fn public_callback_declarations_generate_c_and_preserve_real_errors() {
    for source in [
        "fn use_it(f: fn(i32) -> bool) {} fn main() {}",
        "fn take(f: fn() -> Unit) {} fn forward(f: fn() -> Unit) { take(f); } fn main() {}",
        "fn take<T>(f: fn() -> Unit, x: T) {} fn forward<T>(f: fn() -> Unit, x: T) { take::<T>(f, x); } fn main() {}",
        "fn take(f: fn() -> Unit) {} fn main() { let bad: bool = 7; }",
    ] {
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let result = compile_with_profile(
                CompileInput {
                    source_name: "callbacks.cyt",
                    source,
                },
                profile,
            );
            if source.contains("bad: bool") {
                let failure = result.unwrap_err();
                assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
                assert_eq!(
                    failure.diagnostics[0].message,
                    "expected `bool`, found `i32`"
                );
                assert_eq!(text(source, failure.diagnostics[0].span), "7");
            } else {
                let c = result.unwrap_or_else(|failure| panic!("{source}: {failure:?}"));
                assert!(!c.is_empty(), "{source}");
            }
        }
    }
}

#[test]
fn literal_only_programs_generate_c_including_unused_generic_bodies() {
    for source in [
        "fn main() { let f = fn() -> Unit {}; }",
        "fn main() { let f = fn() -> i32 { return 1; }; }",
        "fn main() -> i32 { let f = fn() -> i32 { return 1; }; return f(); }",
        "fn main() { let x = 2; let f = fn() -> i32 { return x; }; }",
        "fn main() { let mut x = 2; let f = fn() -> i32 { return x; }; x = 3; f(); }",
        "fn main() { let f = fn(x: i32) -> i32 { return x; }; f(1); }",
        "fn main() { let f = fn(x: bool) -> bool { return x; }; f(true); }",
        "fn main() { let f = fn() -> [i32; 2] { return [1, 2]; }; f()[0]; }",
        "fn main() { let f = fn() -> (i32, bool) { return (1, true); }; f().0; }",
        "struct Point { x: i32 } fn main() { let f = fn() -> Point { return Point { x: 1 }; }; f().x; }",
        "fn main() { let f = fn() -> i32 { let g = fn() -> i32 { return 1; }; return g(); }; }",
        "fn unused<T>(x: T) { let f = fn() -> Unit {}; } fn main() {}",
        "fn make<T>(x: T) { let f = fn() -> Unit {}; } fn main() { make::<i32>(1); make::<bool>(true); }",
        "struct Tag<T> { value: i32 } fn main() { let f = fn(x: Tag<i32>) -> i32 { return x.value; }; }",
    ] {
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let c = compile_with_profile(
                CompileInput {
                    source_name: "literal-only.cyt",
                    source,
                },
                profile,
            )
            .unwrap_or_else(|failure| panic!("{source}: {failure:?}"));
            assert!(!c.is_empty(), "{source}");
        }
    }
}

#[test]
fn invalid_literal_programs_report_type_and_capture_errors() {
    for (source, message) in [
        (
            "fn main() { let f = fn() -> bool { return 1; }; }",
            "expected `bool`, found `i32`",
        ),
        (
            "fn main() { let f = fn(x: i32) -> i32 { return x; }; f(true); }",
            "expected `i32`, found `bool`",
        ),
        (
            "fn main() { let f = fn(x: i32) -> i32 { return x; }; f(); }",
            "takes 1 argument(s) but 0 were supplied",
        ),
        (
            "fn main(x: &i32) { let f = fn() -> i32 { return x; }; }",
            "captured bindings must",
        ),
        (
            "fn unused<T>(x: T) { let f = fn() -> Unit { x; }; } fn main() {}",
            "captured bindings must",
        ),
        (
            "fn main() { let f = fn() -> i32 { return f(); }; }",
            "used before it is initialized",
        ),
        (
            "fn main(f: fn() -> Unit) { let alias = f; }",
            "callable bindings are only allowed",
        ),
        (
            "fn main() { let mut f = fn() -> Unit {}; }",
            "function literals are only allowed",
        ),
    ] {
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let failure = compile_with_profile(
                CompileInput {
                    source_name: "invalid-literal.cyt",
                    source,
                },
                profile,
            )
            .unwrap_err();
            assert!(
                failure
                    .diagnostics
                    .iter()
                    .any(|diagnostic| diagnostic.message.contains(message)),
                "{source}: {failure:?}"
            );
            assert!(
                failure
                    .diagnostics
                    .iter()
                    .all(|diagnostic| !diagnostic.message.contains("not yet supported")),
                "{source}: {failure:?}"
            );
        }
    }
}
