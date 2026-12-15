use cytlus::ast::{Expression, Program, Statement};
use cytlus::lexer::Lexer;
use cytlus::parser::Parser;
use cytlus::validated::validate_program;
use cytlus::{CompileInput, TargetProfile, compile, compile_program, compile_with_profile};
use std::{fs, process::Command};

fn program(source: &str) -> Program {
    let mut parser = Parser::new(Lexer::new(source.into()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    program
}

fn execute(source: &str, stem: &str, support: &str, code: i32, stdout: &str) {
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let c = compile_with_profile(
            CompileInput {
                source_name: "tuple_assignment.cyt",
                source,
            },
            profile,
        )
        .unwrap_or_else(|d| panic!("{d:?}"));
        execute_c(&c, profile, stem, support, code, stdout);
    }
}

fn execute_c(c: &str, profile: TargetProfile, stem: &str, support: &str, code: i32, stdout: &str) {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("tuple_assignment_{stem}_{profile:?}.c"));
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
fn tuple_array_snapshot_supplies_inclusive_bounds_and_assignment_values() {
    let source = r#"
        extern "C" fn observe(previous: i32, current: i32);
        fn main() -> i32 {
            let mut windows: [(i32, i32, i32); 2] = [(1, 3, 1), (3, 1, -1)];
            let mut previous = 0;
            let mut current = 1;
            for p in windows {
                windows[1] = (9, 9, 1);
                for i in p.0..=p.1 step p.2 {
                    (previous, current) = (current, previous + i);
                    observe(previous, current);
                }
            }
            let (lo, hi, stride) = windows[1];
            return lo + hi + stride;
        }
    "#;
    execute(
        source,
        "inclusive_tuple_windows",
        "#include <stdio.h>\nvoid observe(int32_t p, int32_t c) { printf(\"%d/%d,\", (int)p, (int)c); }",
        19,
        "1/1,1/3,3/4,4/6,6/6,6/7,",
    );
}

#[test]
fn swap_snapshots_rhs_before_writing_existing_variables() {
    execute(
        "fn main() -> i32 { let mut a = 2; let mut b = 4; (a, b) = (b, a); return 10 * a + b; }",
        "swap",
        "",
        42,
        "",
    );
}

fn rejected(source: &str, expected: &[(&str, &str)]) {
    let diagnostics = compile(CompileInput {
        source_name: "tuple_assignment.cyt",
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

#[test]
fn three_destinations_rotate_without_sequential_aliasing() {
    execute(
        "fn main() -> i32 { let mut a = 1; let mut b = 2; let mut c = 3; (a, b, c) = (b, c, a); return 100 * a + 10 * b + c; }",
        "rotate",
        "",
        231,
        "",
    );
}

#[test]
fn contextual_element_types_and_tuple_variables_and_calls_are_supported() {
    execute(
        "fn reading() -> (u8, bool) { return (42, true); } fn main() -> i32 { let mut a: u8 = 0; let mut ok = false; (a, ok) = (42, true); let snapshot = (a, ok); (a, ok) = (1, false); (a, ok) = snapshot; if ok { (a, ok) = reading(); } if ok { return a as i32; } return 0; }",
        "context",
        "",
        42,
        "",
    );
}

#[test]
fn copy_aggregates_use_existing_destination_storage() {
    execute(
        "struct Item { n: i32 } fn main() -> i32 { let mut rows: [i32; 2] = [0, 0]; let mut item = Item { n: 0 }; (rows, item) = ([10, 20], Item { n: 12 }); return rows[0] + rows[1] + item.n; }",
        "aggregates",
        "",
        42,
        "",
    );
}

#[test]
fn rhs_function_runs_exactly_once() {
    execute(
        "extern \"C\" fn mark() -> i32; fn reading() -> (i32, i32) { return (mark(), 2); } fn main() -> i32 { let mut a = 0; let mut b = 0; (a, b) = reading(); return a * b; }",
        "once",
        "#include <stdio.h>\nint32_t mark(void) { putchar('R'); return 21; }",
        42,
        "R",
    );
}

#[test]
fn rhs_mutable_reference_updates_precede_tuple_writeback() {
    execute(
        "fn update(a: &mut i32) -> (i32, i32) { a = 7; return (3, a); } fn main() -> i32 { let mut a = 2; let mut b = 4; (a, b) = update(&mut a); return 10 * a + b; }",
        "mutation",
        "",
        37,
        "",
    );
    execute(
        "fn update(a: &mut i32) -> i32 { a = 4; return a; } fn main() -> i32 { let mut a = 2; let mut b = 0; (a, b) = (update(&mut a), a); return 10 * a + b; }",
        "tuple_phases",
        "",
        44,
        "",
    );
}

#[test]
fn stopping_rhs_observes_original_destinations_and_skips_all_writeback() {
    execute(
        "extern \"C\" fn report(n: i32); extern \"C\" fn zero() -> i32; fn stop(a: &i32, b: &i32) -> i32 { report(a); report(b); return 1 / zero(); } fn main() -> i32 { let mut a = 2; let mut b = 4; (a, b) = (b, stop(&a, &b)); report(9); return 0; }",
        "stop",
        "#include <stdio.h>\n#include <signal.h>\nstatic void stopped(int n) { (void)n; exit(43); }\nvoid report(int32_t n) { putchar('0' + n); }\nint32_t zero(void) { signal(SIGABRT, stopped); return 0; }",
        43,
        "24",
    );
}

#[test]
fn shadowing_underscore_and_multiple_temporaries_preserve_binding_identity() {
    execute(
        "fn main() -> i32 { let mut a = 1; let mut b = 2; let mut _ = 3; let cytlus_tuple0 = 4; if true { let mut a = 20; (a, b, _) = (b, a, 10); (a, b) = (b, a); } (a, b) = (b, a); return 10 * a + b + _ + cytlus_tuple0 + 7; }",
        "names",
        "",
        42,
        "",
    );
    let source = "fn main() { let mut a = 1; let mut b = 2; (a, b) = (b, a); }";
    let program = program(source);
    let validated = validate_program(&program).unwrap();
    let Statement::TupleAssign { names, .. } = &program.functions[0].body.statements[2] else {
        panic!()
    };
    for name in names {
        let declaration = validated.binding_declaration_at(name.token.span).unwrap();
        assert_eq!(
            declaration.start,
            source.find(&format!("{} =", name.value)).unwrap()
        );
    }
}

#[test]
fn defer_blocks_apply_assignment_and_protect_destination_names() {
    execute(
        "extern \"C\" fn report(n: i32); fn main() -> i32 { let mut a = 2; let mut b = 4; defer { (a, b) = (b, a); report(a); report(b); } return 0; }",
        "defer",
        "#include <stdio.h>\nvoid report(int32_t n) { putchar('0' + n); }",
        0,
        "42",
    );
    rejected(
        "fn main() { let mut a = 1; let mut b = 2; defer { (a, b) = (3, 4); } let a = 5; }",
        &[("earlier `defer`", "a")],
    );
}

#[test]
fn repeated_destinations_report_each_later_name_at_its_own_position() {
    let source = "fn main() { let mut a = 0; (a, a, a) = (1, 2, 3); }";
    let diagnostics = compile(CompileInput {
        source_name: "tuple_assignment.cyt",
        source,
    })
    .unwrap_err()
    .diagnostics;
    assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    let start = source.find("(a, a, a)").unwrap();
    for (diagnostic, offset) in diagnostics.iter().zip([4, 7]) {
        assert!(
            diagnostic
                .message
                .contains("duplicate tuple assignment destination")
        );
        assert_eq!(diagnostic.span.start, start + offset);
        assert_eq!(&source[diagnostic.span.start..diagnostic.span.end], "a");
    }
}

#[test]
fn only_existing_mutable_locals_are_destinations() {
    rejected(
        "fn main() { let a = 0; let mut b = 0; (a, b) = (1, 2); }",
        &[("immutable", "a")],
    );
    rejected(
        "fn main() { let mut b = 0; (missing, b) = (1, 2); }",
        &[("undefined variable", "missing")],
    );
    rejected(
        "fn main() { let mut b = 0; (_, b) = (1, 2); }",
        &[("undefined variable", "_")],
    );
    for parameter in ["i32", "&i32", "&mut i32"] {
        rejected(
            &format!(
                "fn update(a: {parameter}) {{ let mut b = 0; (a, b) = (1, 2); }} fn main() {{}}"
            ),
            &[("parameter", "a")],
        );
    }
}

#[test]
fn invalid_destinations_do_not_hide_independent_rhs_errors_or_cascade() {
    rejected(
        "fn main() { let mut b = 0; (missing, b) = (rhs_missing, 2); }",
        &[
            ("undefined variable", "missing"),
            ("undefined variable", "rhs_missing"),
        ],
    );
    rejected(
        "fn main() { let mut a = missing; let mut b = 0; (a, a, b) = (1, 2, 3); }",
        &[("undefined variable", "missing")],
    );
}

#[test]
fn rhs_requires_exact_tuple_arity_and_element_types() {
    for (rhs, message, site) in [
        ("42", "expected", "42"),
        ("(1, 2, 3)", "expected 2 elements", "(1, 2, 3)"),
        ("(1, true)", "expected `i32`", "true"),
    ] {
        rejected(
            &format!("fn main() {{ let mut a = 0; let mut b = 0; (a, b) = {rhs}; }}"),
            &[(message, site)],
        );
    }
    rejected(
        "fn main() { let mut a = 0; let mut b = 0; let mut c = 0; (a, b, c) = (1, 2); }",
        &[("expected 3 elements", "(1, 2)")],
    );
    rejected(
        "fn main() { let mut a: u8 = 0; let mut ok = false; (a, ok) = (42i32, true); }",
        &[("expected `u8`", "42i32")],
    );
}

#[test]
fn rhs_reference_overlap_and_move_consumption_use_full_expression_rules() {
    rejected(
        "fn update(a: &mut i32) -> i32 { a = 1; return a; } fn main() { let mut a = 0; let mut b = 0; (a, b) = (update(&mut a) + a, 0); }",
        &[("overlap", "a")],
    );
    rejected(
        "#[move] struct Owned { n: i32 } fn take(x: Owned) -> i32 { return x.n; } fn main() { let owned = Owned { n: 42 }; let mut a = 0; let mut b = 0; (a, b) = (take(owned), 1); take(owned); }",
        &[("moved", "owned")],
    );
    rejected(
        "#[move] struct Owned { n: i32 } fn main() { let mut a = Owned { n: 1 }; let mut b = Owned { n: 2 }; (a, b) = (Owned { n: 3 }, Owned { n: 4 }); }",
        &[("cannot contain move", "(Owned { n: 3 }, Owned { n: 4 })")],
    );
}

#[test]
fn unsupported_destinations_report_the_invalid_element() {
    for (lhs, rhs, site) in [
        ("(a.n, b)", "(1, 2)", "a.n"),
        ("(rows[0], b)", "(1, 2)", "rows[0]"),
        ("(pair.0, b)", "(1, 2)", "pair.0"),
        ("((b, c), a)", "((1, 2), a)", "(b, c)"),
        ("(&b, c)", "(1, 2)", "&b"),
    ] {
        rejected(
            &format!(
                "struct Item {{ n: i32 }} fn main() {{ let mut a = Item {{ n: 0 }}; let mut b = 0; let mut c = 0; let mut rows: [i32; 1] = [0]; let pair = (1, 2); {lhs} = {rhs}; }}"
            ),
            &[("expected a variable name in tuple assignment", site)],
        );
    }
}

#[test]
fn public_ast_rejects_fewer_than_two_destinations() {
    for count in [0, 1] {
        let mut program = program("fn main() { let mut a = 0; let mut b = 0; (a, b); }");
        let statement = &mut program.functions[0].body.statements[2];
        let Statement::Expression {
            token,
            expression: Expression::TupleLiteral { elements, .. },
        } = statement
        else {
            panic!()
        };
        let names = elements
            .iter()
            .take(count)
            .map(|element| {
                let Expression::Identifier(name) = element else {
                    panic!()
                };
                name.clone()
            })
            .collect();
        *statement = Statement::TupleAssign {
            token: token.clone(),
            names,
            value: elements[0].clone(),
        };
        let diagnostics = validate_program(&program).unwrap_err();
        assert!(
            diagnostics
                .iter()
                .any(|d| d.message.contains("at least two destinations"))
        );
    }
}

#[test]
fn generic_calls_in_rhs_remain_reachable() {
    execute(
        "fn id<T>(x: T) -> T { let mut a = 0; let mut b = 0; (a, b) = (1, 2); return x; } fn main() -> i32 { let mut a = 0; let mut b = 0; (a, b) = (id::<i32>(40), 2); return a + b; }",
        "generic",
        "",
        42,
        "",
    );
}

#[test]
fn module_and_generic_paths_preserve_rhs_dependencies_and_copy_types() {
    for generic in [false, true] {
        let mut sources = cytlus::modules::InMemoryModuleSource::new();
        sources.add_file(
            "main.cyt",
            "import lib; fn main() -> i32 { return lib.run(); }",
        );
        let declaration = if generic {
            "fn id<T>(x: T) -> T { return x; }"
        } else {
            ""
        };
        let value = if generic { "id::<i32>(12)" } else { "12" };
        sources.add_file("lib.cyt", format!("{declaration} struct Item {{ n: i32 }} fn reading() -> ([i32; 2], Item) {{ return ([10, 20], Item {{ n: {value} }}); }} pub fn run() -> i32 {{ let mut rows: [i32; 2] = [0, 0]; let mut item = Item {{ n: 0 }}; (rows, item) = reading(); return rows[0] + rows[1] + item.n; }}"));
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let c =
                compile_program("main.cyt", &sources, profile).unwrap_or_else(|d| panic!("{d:?}"));
            execute_c(
                &c,
                profile,
                if generic { "module_generic" } else { "module" },
                "",
                42,
                "",
            );
        }
    }
}

#[test]
fn generic_pipeline_reports_invalid_rhs_without_secondary_failures() {
    for (rhs, message, site) in [
        ("42", "expected", "42"),
        ("(1, 2, 3)", "expected 2 elements", "(1, 2, 3)"),
        ("(missing, 2)", "undefined variable", "missing"),
    ] {
        rejected(
            &format!(
                "fn id<T>(x: T) -> T {{ return x; }} fn main() {{ id::<i32>(0); let mut a = 0; let mut b = 0; (a, b) = {rhs}; }}"
            ),
            &[(message, site)],
        );
    }
}

#[test]
fn grouped_names_single_assignments_and_tuple_expressions_keep_their_meaning() {
    execute(
        "fn main() -> i32 { let mut a = 2; let mut b = 4; ((a), ((b))) = (b, a); (a) = 40; (a, b); let (x, y) = (a, b); return x + y; }",
        "grouped",
        "",
        42,
        "",
    );
    let source =
        "fn main() { let mut a = 1; let mut b = 2; ((a), ((b))) = (b, a); (a) = 3; (a, b); }";
    let program = program(source);
    let statements = &program.functions[0].body.statements;
    let Statement::TupleAssign { token, names, .. } = &statements[2] else {
        panic!()
    };
    assert_eq!(token.span.start, source.find("((a),").unwrap());
    let start = source.find("((a), ((b)))").unwrap();
    for (name, offset) in names.iter().zip([2, 8]) {
        assert_eq!(name.token.span.start, start + offset);
        assert_eq!(
            &source[name.token.span.start..name.token.span.end],
            name.value
        );
    }
    assert!(matches!(
        statements[3],
        Statement::Expression {
            expression: Expression::Assign { .. },
            ..
        }
    ));
    assert!(matches!(
        statements[4],
        Statement::Expression {
            expression: Expression::TupleLiteral { .. },
            ..
        }
    ));
}

#[test]
fn generic_instances_keep_assignments_inside_defer_blocks() {
    execute(
        "extern \"C\" fn report(n: i32); fn id<T>(x: T) -> T { let mut a = 2; let mut b = 4; defer { (a, b) = (b, a); report(a); report(b); } return x; } fn main() -> i32 { return id::<i32>(42); }",
        "generic_defer",
        "#include <stdio.h>\nvoid report(int32_t n) { putchar('0' + n); }",
        42,
        "42",
    );
}

#[test]
fn tuple_assignments_stay_excluded_from_for_defer_single_and_value_expressions() {
    for statement in [
        "for ((a, b) = (1, 2); false; a = a + 1) {}",
        "for (; false; (a, b) = (1, 2)) {}",
        "defer (a, b) = (1, 2);",
    ] {
        rejected(
            &format!("fn main() {{ let mut a = 0; let mut b = 0; {statement} }}"),
            &[("invalid left-hand side", "(a, b)")],
        );
    }
    rejected(
        "fn main() { let mut a = 0; let mut b = 0; let pair = ((a, b) = (1, 2)); }",
        &[
            ("invalid left-hand side", "(a, b)"),
            ("assignment does not produce a value", "(a, b) = (1, 2)"),
        ],
    );
    rejected(
        "fn main() { let mut a = 0; let mut b = 0; for (; ((a, b) = (1, 2)) == (1, 2); a = a + 1) {} }",
        &[
            ("invalid left-hand side", "(a, b)"),
            ("assignment does not produce a value", "(a, b) = (1, 2)"),
        ],
    );
}

#[test]
fn unit_literal_is_not_an_assignment_destination() {
    rejected(
        "fn main() { () = (1, 2); }",
        &[("invalid left-hand side of assignment", "()")],
    );
}

#[test]
fn singleton_and_trailing_comma_destinations_remain_syntax_errors() {
    for lhs in ["(a,)", "(a, b,)"] {
        rejected(
            &format!("fn main() {{ let mut a = 0; let mut b = 0; {lhs} = (1, 2); }}"),
            &[("expected an expression, found `)`", ")")],
        );
    }
}
