use cytlus::ast::Statement;
use cytlus::lexer::Lexer;
use cytlus::modules::InMemoryModuleSource;
use cytlus::parser::Parser;
use cytlus::{CompileInput, TargetProfile, compile, compile_program, compile_with_profile};
use std::{fs, process::Command};

fn rejected(source: &str, expected: &[(&str, &str)]) {
    let diagnostics = compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .unwrap_err()
    .diagnostics;
    assert_eq!(
        diagnostics.len(),
        expected.len(),
        "{source}\n{diagnostics:?}"
    );
    for (message, site) in expected {
        assert!(
            diagnostics
                .iter()
                .any(|d| d.message.contains(message) && &source[d.span.start..d.span.end] == *site),
            "{source}\n{diagnostics:?}"
        );
    }
}

fn execute(source: &str, stem: &str, support: &str, code: i32, stdout: &str) {
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let c = compile_with_profile(
            CompileInput {
                source_name: "main.cyt",
                source,
            },
            profile,
        )
        .unwrap_or_else(|d| panic!("{source}\n{d:?}"));
        execute_c(&c, profile, stem, support, code, stdout);
    }
}

fn execute_c(c: &str, profile: TargetProfile, stem: &str, support: &str, code: i32, stdout: &str) {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("tuple_let_{stem}_{profile:?}.c"));
    fs::write(
        &path,
        format!(
            "{c}\n#include <stdlib.h>\nvoid cytlus_trap_handler(void) {{ exit(43); }}\n{support}\n"
        ),
    )
    .unwrap();
    for compiler in ["gcc", "clang"] {
        let binary = path.with_extension(format!("{compiler}.exe"));
        let build = Command::new(compiler)
            .args(["-std=c99", "-pedantic-errors"])
            .arg(&path)
            .arg("-o")
            .arg(&binary)
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "{compiler}: {}\n{c}",
            String::from_utf8_lossy(&build.stderr)
        );
        let run = Command::new(binary).output().unwrap();
        assert_eq!(run.status.code(), Some(code), "{stem}: {run:?}");
        assert_eq!(String::from_utf8_lossy(&run.stdout), stdout, "{stem}");
    }
}

#[test]
fn reading_result_and_multiple_bindings_preserve_types_order_and_names() {
    execute(
        "fn reading() -> (i32, bool) { return (42, true); } fn main() -> i32 { let cytlus_temp0 = 2; let (value, valid) = reading(); let (first, ok, last) = (1u8, true, 30); if valid && ok { return value + (first as i32) + last + cytlus_temp0 - 33; } return 0; }",
        "reading",
        "",
        42,
        "",
    );
}

#[test]
fn named_copy_elements_and_arrays_keep_their_complete_types() {
    execute(
        "struct Item { n: i32 } fn main() -> i32 { let rows: [i32; 2] = [10, 20]; let item = Item { n: 12 }; let (a, b) = (rows, item); return a[0] + a[1] + b.n; }",
        "copy",
        "",
        42,
        "",
    );
}

#[test]
fn generic_function_path_keeps_the_tuple_storage_type() {
    execute(
        "fn id<T>(x: T) -> T { let (tag, ok) = (1, true); if ok && tag == 1 { return x; } return x; } fn main() -> i32 { let (value, ok) = (id::<i32>(41), true); let (extra, valid) = (id::<u8>(1u8), true); if ok && valid { return value + (extra as i32); } return 0; }",
        "generic",
        "",
        42,
        "",
    );
}

#[test]
fn rhs_is_executed_once_and_values_are_observed_independently() {
    execute(
        "extern \"C\" fn mark() -> i32; fn reading() -> (i32, bool) { return (mark(), true); } fn main() -> i32 { let (value, ok) = reading(); if ok { return value + value; } return 0; }",
        "once",
        "#include <stdio.h>\nint32_t mark(void) { putchar('R'); return 21; }",
        42,
        "R",
    );
}

#[test]
fn rhs_stop_prevents_remaining_operands_and_following_statements() {
    execute(
        "extern \"C\" fn mark() -> i32; extern \"C\" fn zero() -> i32; fn main() -> i32 { let (value, ok) = (1 / zero(), mark()); mark(); return value + ok; }",
        "stop",
        "#include <stdio.h>\n#include <signal.h>\nstatic void stopped(int signal_number) { (void)signal_number; exit(43); }\nint32_t mark(void) { putchar('X'); return 1; }\nint32_t zero(void) { signal(SIGABRT, stopped); return 0; }\n",
        43,
        "",
    );
}

#[test]
fn non_tuple_arity_and_rhs_errors_do_not_leave_uninitialized_bindings() {
    rejected("fn main() { let (a, b) = 42; a; b; }", &[("tuple", "42")]);
    rejected(
        "fn main() { let (a, b) = (1, 2, 3); a; b; }",
        &[("2", "(1, 2, 3)")],
    );
    rejected(
        "fn main() { let (a, b, c) = (1, 2); a; b; c; }",
        &[("3", "(1, 2)")],
    );
    rejected(
        "fn main() { let (a, b) = missing; a; b; }",
        &[("undefined variable", "missing")],
    );
    rejected(
        "fn main() { let (a, b) = (missing, true); a; b; }",
        &[("undefined variable", "missing")],
    );
    rejected(
        "fn main() { let rows: [i32; 2] = [1, 2]; let (a, b) = (rows[2], true); }",
        &[("out of range", "2")],
    );
}

#[test]
fn rhs_errors_in_the_generic_pipeline_do_not_cascade_or_panic() {
    for (rhs, message) in [
        ("(missing, true)", "undefined variable"),
        ("(1, true, 3)", "requires 2 elements"),
        ("42", "requires a tuple"),
    ] {
        let source = format!(
            "fn id<T>(x: T) -> T {{ return x; }} fn main() {{ id::<i32>(0); let (a, b) = {rhs}; a; b; }}"
        );
        let site = if rhs.contains("missing") {
            "missing"
        } else {
            rhs
        };
        rejected(&source, &[(message, site)]);
    }
}

#[test]
fn bindings_follow_ordinary_immutable_scope_and_name_rules() {
    rejected(
        "fn main() { let (a, b) = (1, true); a = 2; b = false; }",
        &[("immutable", "a"), ("immutable", "b")],
    );
    rejected(
        "fn main() { let (a, a) = (1, 2); }",
        &[("duplicate variable declaration", "a")],
    );
    rejected(
        "fn main() { let a = 0; let (a, b) = (1, 2); }",
        &[("duplicate variable declaration", "a")],
    );
    rejected(
        "fn main() { let (Unit, ok) = (1, true); }",
        &[("reserved type name", "Unit")],
    );
    rejected(
        "fn main() { let a = 0; if true { let (a, b) = (a, true); } }",
        &[("before it is initialized", "a")],
    );
    rejected(
        "fn main() { let (a, b) = (b, true); }",
        &[("before it is initialized", "b")],
    );
    rejected(
        "fn main() { if true { let (a, b) = (1, true); } a; }",
        &[("undefined variable", "a")],
    );
    rejected(
        "fn main() { let x = 1; defer x; let (x, y) = (1, 2); }",
        &[("earlier `defer`", "x")],
    );
    execute(
        "fn main() -> i32 { let (a, b) = (1, true); if b { let (a, b) = (42, true); if b { return a; } } return a; }",
        "scopes",
        "",
        42,
        "",
    );
}

#[test]
fn imported_function_and_generic_path_keep_rhs_calls_and_tuple_dependencies() {
    for generic in [false, true] {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("main.cyt", "import lib; fn main() -> i32 { let (value, ok) = lib.reading(); if ok { return lib.run() + value; } return 0; }");
        let declaration = if generic {
            "fn id<T>(x: T) -> T { return x; }"
        } else {
            ""
        };
        let value = if generic { "id::<i32>(12)" } else { "12" };
        sources.add_file("lib.cyt", format!("{declaration} pub struct Item {{ n: i32 }} pub fn reading() -> (i32, bool) {{ return (0, true); }} pub fn run() -> i32 {{ let rows: [i32; 2] = [10, 20]; let item = Item {{ n: {value} }}; let (a, b) = (rows, item); return a[0] + a[1] + b.n; }} fn unused() -> (u8, bool) {{ return (1u8, false); }}"));
        let stem = if generic { "import_generic" } else { "import" };
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let c = compile_program("main.cyt", &sources, profile).unwrap();
            execute_c(&c, profile, stem, "", 42, "");
        }
    }
}

#[test]
fn rhs_move_consumption_and_reference_overlap_follow_existing_rules() {
    rejected(
        "#[move] struct Owned { n: i32 } fn take(x: Owned) -> i32 { return x.n; } fn main() { let owned = Owned { n: 42 }; let (value, ok) = (take(owned), true); take(owned); }",
        &[("moved", "owned")],
    );
    rejected(
        "fn pair(a: &mut i32, b: &i32) -> (i32, bool) { return (a, true); } fn main() { let mut value = 42; let (n, ok) = pair(&mut value, &value); }",
        &[("overlap", "&value")],
    );
}

#[test]
fn tuple_rhs_preserves_runtime_array_bounds_checks() {
    for (index, code) in [(1, 42), (2, 43)] {
        let source = "extern \"C\" fn selected() -> i32; fn read(index: i32) -> i32 { let rows: [i32; 2] = [1, 42]; let (value, ok) = (rows[index], true); if ok { return value; } return 0; } fn main() -> i32 { return read(selected()); }";
        let support = format!(
            "#include <signal.h>\nstatic void stopped(int signal_number) {{ (void)signal_number; exit(43); }}\nint32_t selected(void) {{ signal(SIGABRT, stopped); return {index}; }}\n"
        );
        execute(source, &format!("bounds_{index}"), &support, code, "");
    }
}

#[test]
fn parser_preserves_each_binding_position_and_the_single_rhs() {
    let source = "fn main() {\n    let (last_name, first_name, ok) = (1u8, 30, true);\n}";
    let mut parser = Parser::new(Lexer::new(source.into()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    let [
        Statement::TupleLet {
            token,
            names,
            value,
        },
    ] = program.functions[0].body.statements.as_slice()
    else {
        panic!("{program:?}");
    };
    assert_eq!(token.span.start, source.find("let").unwrap());
    assert_eq!(&source[token.span.start..token.span.end], "let");
    assert_eq!(names.len(), 3);
    for (name, expected) in names.iter().zip(["last_name", "first_name", "ok"]) {
        assert_eq!(name.value, expected);
        assert_eq!(name.token.span.start, source.find(expected).unwrap());
        assert_eq!(
            &source[name.token.span.start..name.token.span.end],
            expected
        );
    }
    let span = value.span();
    assert_eq!(&source[span.start..span.end], "(1u8, 30, true)");
}

#[test]
fn invalid_binding_syntax_is_rejected_at_the_offending_token() {
    let unsupported_pattern = "patterns are not supported in `let`; use a flat list of names";
    for (statement, message, site) in [
        (
            "let () = (1, 2);",
            "a tuple pattern needs at least two elements",
            "()",
        ),
        (
            "let (a) = (1, 2);",
            "a tuple pattern needs at least two elements",
            "(a)",
        ),
        (
            "let (a,) = (1, 2);",
            "a tuple pattern cannot end with `,`",
            ",",
        ),
        (
            "let (a, b,) = (1, 2);",
            "a tuple pattern cannot end with `,`",
            ",",
        ),
        (
            "let (a: i32, b) = (1, 2);",
            "expected `)` after the tuple pattern, found `:`",
            ":",
        ),
        ("let mut (a, b) = (1, 2);", unsupported_pattern, "("),
        (
            "let (mut a, b) = (1, 2);",
            "`mut`, `ref`, and reference patterns are not supported",
            "mut",
        ),
        (
            "let (a, mut b) = (1, 2);",
            "`mut`, `ref`, and reference patterns are not supported",
            "mut",
        ),
        (
            "let (a b) = (1, 2);",
            "`,` between tuple binding names",
            "b",
        ),
        (
            "let (a, b = (1, 2);",
            "`,` between tuple binding names",
            "=",
        ),
        ("let (a, b) (1, 2);", "`=` after the tuple binding", "("),
        ("let (a, b) = ;", "an expression", ";"),
        ("let (a, b) = (1, 2) }", "`;` after the let statement", "}"),
    ] {
        let source = format!("fn main() {{ {statement} }}");
        rejected(&source, &[(message, site)]);
    }
}

#[test]
fn nested_and_annotated_let_patterns_parse_and_reach_semantic_analysis() {
    for statement in [
        "let ((a, b), c) = ((1, 2), 3);",
        "let (a, (b, c)) = (1, (2, 3));",
        "let (a, b): (i32, i32) = (1, 2);",
        "let (_, b) = (1, 2);",
        "let (a, _) = (1, 2);",
    ] {
        let source = format!("fn main() {{ {statement} }}");
        let mut parser = Parser::new(Lexer::new(source.clone()));
        let program = parser.parse_program();
        assert_eq!(
            parser.diagnostics.len(),
            0,
            "{source}: {:?}",
            parser.diagnostics
        );
        assert_eq!(program.functions.len(), 1, "{source}");
        assert!(matches!(
            program.functions[0].body.statements[0],
            Statement::PatternLet { .. }
        ));

        assert!(
            compile(CompileInput {
                source_name: "main.cyt",
                source: &source,
            })
            .is_ok(),
            "{source}"
        );
    }
}

#[test]
fn ordinary_names_and_c_for_initializers_keep_their_behavior() {
    execute(
        "fn main() -> i32 { let _ = 1; let a__b: i32 = 2; let mut sum = 0; for (let mut i = 0; i < 2; i = i + 1) { let (n, ok) = (19, true); if ok { sum = sum + n; } } return sum + a__b + _ + 1; }",
        "ordinary_for",
        "",
        42,
        "",
    );
    rejected(
        "fn main() { for (let (a, b) = (1, 2); true; a = 1) {} }",
        &[("a variable name after `let`", "(")],
    );
    rejected("fn main() { let a: i32 = ; }", &[("an expression", ";")]);
    rejected(
        "fn main() { let a 42; }",
        &[("`=` after the variable name", "42")],
    );
}

#[test]
fn malformed_tuple_binding_recovers_at_the_next_function() {
    for invalid in ["let (a,) = (1, 2); }", "let (a, b) = (1, 2);", "let (a, b"] {
        let source = format!("fn broken() {{ {invalid}\nfn next() -> i32 {{ return 42; }}");
        let mut parser = Parser::new(Lexer::new(source.clone()));
        let program = parser.parse_program();
        assert_eq!(
            parser.diagnostics.len(),
            1,
            "{source}: {:?}",
            parser.diagnostics
        );
        assert_eq!(program.functions.len(), 1, "{program:?}");
        assert_eq!(program.functions[0].name.value, "next");
        assert!(
            compile(CompileInput {
                source_name: "main.cyt",
                source: &source
            })
            .is_err()
        );
    }
}
