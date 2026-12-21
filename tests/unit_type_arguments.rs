use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use cytlus::modules::InMemoryModuleSource;
use cytlus::{
    CompileInput, ProgramWithHeader, TargetProfile, compile, compile_program_with_header,
};

#[path = "iterator_for/run_c.rs"]
mod c_execution;

const NON_VALUE: &str = "assignment does not produce a value";
const POSITION: &str = "`Unit` is not allowed in this type position";

fn rejects(source: &str, expected: &[(&str, &str)]) {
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
    for (diagnostic, &(fragment, message)) in diagnostics.iter().zip(expected) {
        let start = source.rfind(fragment).unwrap();
        assert_eq!(diagnostic.message, message, "{source}");
        assert_eq!(diagnostic.span.start, start, "{source}");
        assert_eq!(diagnostic.span.end, start + fragment.len(), "{source}");
    }
}

#[test]
fn assignments_in_value_positions_highlight_only_the_assignment() {
    for assignment in ["x=1", "x+=1"] {
        for body in [
            "let a = @;",
            "let a = (@);",
            "let a: i32 = @;",
            "-(@);",
            "1 + (@);",
            "y += (@);",
            "wrapping_add(@, 2);",
            "checked_add(1, @);",
            "f(f(f(@)));",
            "for i in (@)..3 {}",
            "for i in 0..(@) {}",
            "take(@);",
            "see(@);",
            "see::<i32>(@);",
            "id(@);",
            "id::<i32>(@);",
            "id::<[i32;1]>([@]);",
        ] {
            let body = body.replace('@', assignment);
            let source = format!(
                "import std;
                 extern \"C\" fn take(cb: fn() -> Unit);
                 fn f(a: i32) -> i32 {{ return a; }}
                 fn see<T>(a: &T) {{}}
                 fn id<T>(a: T) -> T {{ return a; }}
                 fn main() {{ let mut x = 0; let mut y = 0; {body} }}"
            );
            rejects(&source, &[(assignment, NON_VALUE)]);
        }
        rejects(
            &format!("fn g() -> i32 {{ let mut x = 0; return {assignment}; }}"),
            &[(assignment, NON_VALUE)],
        );
    }
}

#[test]
fn deferred_arrays_reject_assignments_with_or_without_a_signature() {
    for assignment in ["x=1", "x+=1"] {
        for call in [
            "id([@])",
            "id(match (true) { true => [@], false => [1] })",
            "id::<[i32;1]>(match (true) { true => [@], false => [1] })",
            "see([@])",
            "see::<[i32;1]>([@])",
            "row([@], 1u8)",
            "row::<u8>([@], 1u8)",
            "id([id(@)])",
        ] {
            let call = call.replace('@', assignment);
            let source = format!(
                "fn id<T>(a:T) -> T {{ return a; }}
                 fn see<T>(a:&T) {{}}
                 fn row<T>(a:[T;1], b:T) {{}}
                 fn main() {{ let mut x = 0; {call}; }}"
            );
            rejects(&source, &[(assignment, NON_VALUE)]);
        }
    }
}

#[test]
fn another_argument_supplies_the_array_element_type_despite_an_assignment() {
    for callee in ["row", "row::<u8>"] {
        let source = format!(
            "fn row<T>(a:[T;2], b:T) {{}} fn main() {{ let mut x = 0; {callee}([x=1,256], 1u8); }}"
        );
        rejects(
            &source,
            &[("x=1", NON_VALUE), ("256", "`256` does not fit in `u8`")],
        );
    }
}

#[test]
fn deferred_value_if_arrays_keep_the_first_parse_error() {
    for callee in ["id", "id::<[i32;1]>"] {
        for (branch, operator) in [("[x=1]", "="), ("let n = 2 in [x+=n]", "+=")] {
            let source = format!(
                "fn id<T>(a:T) {{}} fn main() {{ let mut x = 0;
                 {callee}(if true {{ {branch} }} else {{ [1] }}); }}"
            );
            rejects(
                &source,
                &[(
                    operator,
                    "assignment is not allowed in a value-if branch expression",
                )],
            );
        }
    }
}

#[test]
fn deferred_errors_suppress_only_related_missing_parameters() {
    rejects(
        "fn pair<T,U>(a:T,b:[U;1]) {} fn main() { let mut x = 0; pair([x=1],[1]); }",
        &[
            (
                "pair",
                "cannot infer type argument `U` of `pair`; write them explicitly as `pair::<...>`",
            ),
            ("x=1", NON_VALUE),
        ],
    );
    rejects(
        "fn f<T,U>(a:[T;1],b:U,c:U) {} fn main() { let mut x = 0; f([x+=1],1u8,true); }",
        &[
            ("x+=1", NON_VALUE),
            (
                "true",
                "conflicting types for type parameter `U` of `f`: `u8` from argument 2, `bool` from argument 3",
            ),
        ],
    );
}

#[test]
fn deferred_array_recovery_respects_bindings_and_closure_statements() {
    for arg in [
        "[1]",
        "[fn() -> i32 { let mut x = 0; x+=1; return x; }]",
        "if true { let f = fn() -> i32 { let mut x = 0; x=1; return x; } in [f()] } else { [1] }",
    ] {
        rejects(
            &format!("fn id<T>(a:T) {{}} fn main() {{ id({arg}); }}"),
            &[(
                "id",
                "cannot infer type argument `T` of `id`; write them explicitly as `id::<...>`",
            )],
        );
    }
    rejects(
        "fn id<T>(a:T) {} fn main() { let mut x = 0; id(match (2) { n => [x=n] }); }",
        &[("x=n", NON_VALUE)],
    );
}

#[test]
fn propagation_and_match_require_values_even_in_statements() {
    for assignment in ["x=1", "x+=1"] {
        for body in [
            "(@)?;",
            "match (@) { _ => 1 };",
            "(match (true) { true if (@) => 1, _ => 2 });",
            "(if (@) { 1 } else { 2 });",
            "(match (true) { _ => @ })?;",
            "match (match (true) { _ => @ }) { _ => 1 };",
        ] {
            let body = body.replace('@', assignment);
            let source = format!("fn main() {{ let mut x = 0; {body} }}");
            rejects(&source, &[(assignment, NON_VALUE)]);
        }
    }
}

#[test]
fn nested_unit_branches_leave_the_diagnostic_to_the_consumer() {
    let inner = "if true { u() } else { u() }";
    let outer = format!("if true {{ {inner} }} else {{ u() }}");
    compile(CompileInput {
        source_name: "main.cyt",
        source: &format!("fn u() {{}} fn main() {{ let x = {outer}; x; }}"),
    })
    .unwrap();
    for input in ["u()", inner, "if true { let n = 1 in u() } else { u() }"] {
        rejects(
            &format!("fn u() {{}} fn main() {{ ({input})?; }}"),
            &[(
                "?",
                "postfix `?` requires a bundled std.Result or std.Option operand",
            )],
        );
        rejects(
            &format!("fn u() {{}} fn main() {{ match ({input}) {{ _ => 0 }}; }}"),
            &[(
                input,
                "`match` scrutinee must be an enum, a struct, a tuple, an array, an integer, `char`, `bool`, `str`, `f32`, or `f64`, found `Unit`",
            )],
        );
    }
    rejects(
        "fn u() {} fn main() { let mut x = 0; let a = match (true) { true => match (true) { _ => u() }, false => x=1 }; }",
        &[("x=1", NON_VALUE)],
    );
}

#[test]
fn failed_match_arms_do_not_supply_a_result_type() {
    for binding in ["let a", "let a: i32"] {
        for arms in [
            "true => x=1, false => y+=2",
            "true => match (false) { true => x=1, false => 0 }, false => y+=2",
        ] {
            let source = format!(
                "fn main() {{ let mut x = 0; let mut y = 0; {binding} = match (true) {{ {arms} }}; }}"
            );
            rejects(&source, &[("x=1", NON_VALUE), ("y+=2", NON_VALUE)]);
        }
    }
    rejects(
        "fn u() {} fn main() { let mut x = 0; let a = match (true) { true => u(), false => x=1 }; }",
        &[("x=1", NON_VALUE)],
    );
}

#[test]
fn value_if_branch_assignments_still_fail_at_the_operator() {
    for (branch, operator) in [
        ("x=1", "="),
        ("let n = 1 in x+=n", "+="),
        ("match (true) { _ => x+=1 }", "+="),
    ] {
        let source =
            format!("fn main() {{ let mut x = 0; let a = if true {{ {branch} }} else {{ 0 }}; }}");
        rejects(
            &source,
            &[(
                operator,
                "assignment is not allowed in a value-if branch expression",
            )],
        );
    }
}

#[test]
fn recovery_checks_assignments_inside_invalid_places_and_unknown_types() {
    for assignment in ["x=1", "x+=1"] {
        let missing = ("Missing", "undefined type name `Missing`");
        for (source, error) in [
            (
                "fn main() { let mut x = 0; let a: Missing = (@); }",
                missing,
            ),
            (
                "fn see(a: &Missing) {} fn main() { let mut x = 0; see(&(@)); }",
                missing,
            ),
            (
                "fn see(a: &i32) {} fn main() { let mut x = 0; see(&(@)); }",
                ("&", "reference argument requires a place"),
            ),
            (
                "fn main() { let mut x = 0; match (&mut (@)) { _ => 1 }; }",
                (
                    "&",
                    "mutable reference cannot be used as an observed `match` subject; use `&place`",
                ),
            ),
            (
                "fn main() { let mut x = 0; (@) += 2; }",
                (assignment, "invalid left-hand side of assignment"),
            ),
        ] {
            rejects(
                &source.replace('@', assignment),
                &[error, (assignment, NON_VALUE)],
            );
        }
    }
}

#[test]
fn assignment_failures_preserve_independent_diagnostics() {
    rejects(
        "fn main() { let mut x = 0; let mut y = 0; (x=1)==(y=2); }",
        &[("x=1", NON_VALUE), ("y=2", NON_VALUE)],
    );
    rejects(
        "fn main() { let mut x = 0; let a = (x += true); }",
        &[("true", "`+` does not accept `bool`")],
    );
    rejects(
        "fn pair<T,U>(a:T,b:[U;1]) {} fn main() { let mut x = 0; pair(x=1,[1]); }",
        &[
            (
                "pair",
                "cannot infer type argument `U` of `pair`; write them explicitly as `pair::<...>`",
            ),
            ("x=1", NON_VALUE),
        ],
    );
    for operator in ["=", "+="] {
        rejects(
            &format!("fn main() {{ let a = missing {operator} other; }}"),
            &[
                ("missing", "undefined variable `missing`"),
                ("other", "undefined variable `other`"),
            ],
        );
    }
}

#[test]
fn assignments_are_allowed_in_statements_and_for_clauses() {
    for assignment in ["x=1", "x+=1"] {
        let source = format!(
            "fn main() {{ let mut x = 0; {assignment}; for ({assignment}; false; {assignment}) {{}} }}"
        );
        compile(CompileInput {
            source_name: "main.cyt",
            source: &source,
        })
        .unwrap();
    }
}

fn check_command(dir: &Path, step: &str, command: &mut Command, exit: i32, stdout: &[u8]) {
    let output = command.current_dir(dir).output().unwrap();
    let record = format!("{command:?}\n{output:?}\n");
    fs::write(dir.join(format!("{step}.log")), &record).unwrap();
    assert_eq!(
        (
            output.status.code(),
            output.stdout.as_slice(),
            output.stderr.as_slice()
        ),
        (Some(exit), stdout, &[][..]),
        "{}\n{record}",
        dir.display()
    );
}

fn run_c_configuration(dir: &Path, cc: &str, standard: &str, opt: &str, exit: i32, stdout: &[u8]) {
    let dir = dir.join(format!("{cc}-{standard}-{opt}"));
    fs::create_dir_all(&dir).unwrap();
    let compiler = || {
        let mut command = Command::new(cc);
        command.arg(format!("-std={standard}")).arg(opt).args([
            "-Wall",
            "-Wextra",
            "-Werror",
            "-pedantic-errors",
        ]);
        command
    };
    check_command(
        &dir,
        "compile",
        compiler().args(["-c", "../generated.c", "-o", "generated.o"]),
        0,
        b"",
    );
    check_command(
        &dir,
        "link",
        compiler().args(["../driver.c", "generated.o", "-o", "run.exe"]),
        0,
        b"",
    );
    check_command(
        &dir,
        "run",
        &mut Command::new(dir.join("run.exe")),
        exit,
        stdout,
    );
}

fn unit_test_output() -> PathBuf {
    std::env::var_os("CYTLUS_UNIT_TEST_OUTPUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("unit_type_arguments"))
}

fn run_c_matrix(
    case: &str,
    source: &str,
    profile: TargetProfile,
    driver: &str,
    exit: i32,
    stdout: &[u8],
) -> ProgramWithHeader {
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    let program = compile_program_with_header("main.cyt", &files, profile).unwrap();
    let dir = std::path::absolute(unit_test_output())
        .unwrap()
        .join(case)
        .join(format!("{profile:?}"));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.cyt"), source).unwrap();
    fs::write(dir.join("generated.c"), &program.c).unwrap();
    fs::write(dir.join("exports.h"), &program.header).unwrap();
    let handler = include_str!("traits/matrix/handler.c");
    fs::write(
        dir.join("driver.c"),
        format!("#include \"exports.h\"\n{driver}\n{handler}"),
    )
    .unwrap();
    run_configurations(&dir, exit, stdout);
    program
}

fn run_configurations(dir: &Path, exit: i32, stdout: &[u8]) {
    for cc in ["gcc", "clang"] {
        for standard in ["c99", "c11", "c17", "c23"] {
            for opt in ["-O0", "-O2"] {
                run_c_configuration(dir, cc, standard, opt, exit, stdout);
            }
        }
    }
}

#[test]
fn discarded_unit_match_tails_do_not_materialize_call_results() {
    let source = r#"
fn log(n: i32) {}
fn r() -> std.Result<i32, i32> { return std.Result::<i32, i32>::Ok(1); }
fn run(c: bool) -> std.Result<i32, i32> {
    (if c { match (true) { _ => log(r()?) } } else { log(0) });
    (if c { let b = c in match (b) { true => log(r()?), false => log(2) } } else { log(0) });
    (if c { match (c) { true => log(3), false => log(4) } } else { log(0) });
    return r();
}
fn main() -> i32 { run(true); return 0; }
"#;
    let c = compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .unwrap();
    assert_eq!(c.matches("(void)(cytlus_log(cytlus_temp").count(), 2, "{c}");
    assert!(
        c.contains("? (void)(cytlus_log(3)) : (void)(cytlus_log(4))"),
        "{c}"
    );
    assert!(!c.contains("((unsigned char)0)"), "{c}");
}

#[test]
fn discarded_unit_matches_run_only_the_selected_arm_once() {
    let source = r#"
extern "C" fn mark(n: i32);
fn read_value(fail: bool) -> std.Result<i32, i32> {
    mark(2);
    if fail { return std.Result::<i32, i32>::Err(7); }
    return std.Result::<i32, i32>::Ok(3);
}
fn run(fail: bool) -> std.Result<i32, i32> {
    let mut x = 0;
    (match (true) { true => x = std.Result::<i32,i32>::Ok(1)?, false => x = 2 });
    mark(x);
    (if x == 1 { match (true) { _ => mark(read_value(fail)?) } } else { mark(9) });
    match (x) {
        _ => {
            (match (false) { true => x = 8, false => if true { let n = x in mark(n) } else { mark(9) } });
            for (; x == 1; match (x) { 4 => mark(read_value(false)?), _ => mark(9) }) {
                x = 4;
            }
        }
    }
    return std.Result::<i32,i32>::Ok(x);
}
#[export] fn exercise(fail: bool) -> i32 {
    return match (run(fail)) { std.Result::Ok(n) => n, std.Result::Err(e) => e };
}
"#;
    let driver = r#"
#include <stdio.h>
void mark(int32_t n) { putchar('0' + n); }
int main(void) { return exercise(false) != 4 || exercise(true) != 7; }
"#;
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let program = run_c_matrix("discard_match", source, profile, driver, 0, b"12312312");
        assert!(
            !program.c.contains("unsigned char cytlus_temp"),
            "{}",
            program.c
        );
        assert!(!program.c.contains("((unsigned char)0)"), "{}", program.c);
    }
}

#[test]
fn scalar_chains_ending_in_unit_spill_only_above_64_calls() {
    let nested = |depth: usize| {
        format!(
            "accept({}42{})",
            "relay(".repeat(depth - 1),
            ")".repeat(depth - 1)
        )
    };
    let source = format!(
        r#"
extern "C" fn mark();
fn relay(x: i32) -> i32 {{ return x; }}
fn accept(x: i32) {{ if x == 42 {{ mark(); }} }}
#[export] fn run_chains() {{ {}; {}; }}
"#,
        nested(64),
        nested(65),
    );
    let driver = r#"
static int calls;
void mark(void) { ++calls; }
int main(void) { run_chains(); return calls != 2; }
"#;
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let program = run_c_matrix("scalar_chains", &source, profile, driver, 0, b"");
        let c = program.c;
        assert!(c.contains(&format!("{};", nested(64))), "{c}");
        assert!(c.contains("i64 cytlus_prefix_spills_i64[1];"), "{c}");
        assert_eq!(
            c.matches("cytlus_prefix_spills_i64[0] = relay((i32)cytlus_prefix_spills_i64[0])")
                .count(),
            64,
            "{c}"
        );
        assert!(
            c.contains("accept((i32)cytlus_prefix_spills_i64[0]));"),
            "{c}"
        );
    }
}

#[test]
fn unit_returns_preserve_the_c_abi_and_call_the_callback_through_a_closure() {
    let driver = r#"
#include <stdio.h>
static int calls;
void signal_event(void) { ++calls; putchar('T'); }
void dispatch(void (*cb)(void), const char *text) { putchar(text[0]); cb(); }
int main(void) { fire(); return calls != 1 || version() != 7; }
"#;
    for (case, result) in [("omitted", ""), ("explicit", " -> Unit")] {
        let source = format!(
            r#"
extern "C" fn signal_event(){result};
extern "C" fn dispatch(cb: fn() -> Unit, text: str){result};
#[callback] fn tick(){result} {{ signal_event(); }}
fn relay<T>(){result} {{ dispatch(tick, "A"); }}
fn consume(x: Unit) {{ x; }}
fn invoke(f: fn() -> Unit){result} {{ consume(f()); }}
#[export] fn fire(){result} {{
    let enabled = true;
    invoke(fn() -> Unit {{ if enabled {{ relay::<i32>(); }} }});
}}
#[export] fn version() -> i32 {{ return 7; }}
"#
        );
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let ProgramWithHeader { c, header } =
                run_c_matrix(case, &source, profile, driver, 0, b"AT");
            check_cli_unit_abi(case, profile, &c, &header, driver);
            assert!(
                !header.contains("cytlus_") && !header.contains("unsigned char"),
                "{header}"
            );
            assert!(c.contains("void consume(unsigned char x) {"), "{c}");
            assert!(header.contains("void fire(void);"), "{header}");
            assert!(header.contains("int32_t version(void);"), "{header}");
            for declaration in [
                "void fire(void);",
                "void fire(void) {",
                "extern void signal_event(void);",
                "extern void dispatch(void (*cb)(void), const char *text);",
                "static inline void cytlus_extern_dispatch(void (*cb)(void),",
                "static void cytlus_callback_0(void) {\n    tick();\n}",
                "void (*cytlus_call)(const void *);",
                "static void cytlus_closure_0(const void *cytlus_environment);",
                "static void cytlus_closure_0(const void *cytlus_environment) {",
            ] {
                assert!(c.contains(declaration), "{declaration}\n{c}");
            }
            assert_eq!(
                c.matches("static void cytlus_generic_fn_").count(),
                2,
                "{c}"
            );
            let handwritten = "void fire(void);\nvoid signal_event(void);\nvoid dispatch(void (*cb)(void), const char *text);";
            c_execution::run_c(&format!("{handwritten}\n{c}\n{driver}"), 0);
        }
    }
}

#[test]
fn unit_mismatches_point_to_the_conflicting_expression() {
    for body in ["let n: i32 = u();", "take(u());", "let mut n = 0; n = u();"] {
        rejects(
            &format!("fn u() {{}} fn take(n:i32) {{}} fn main() {{ {body} }}"),
            &[("u()", "expected `i32`, found `Unit`")],
        );
    }
    rejects(
        "fn u() {} fn f() -> i32 { return u(); }",
        &[("u()", "expected `i32`, found `Unit`")],
    );
    for expr in [
        "match (true) { true => u(), false => 1 }",
        "if true { u() } else { 1 }",
    ] {
        rejects(
            &format!("fn u() {{}} fn main() {{ let x = {expr}; }}"),
            &[("1", "expected `Unit`, found `i32`")],
        );
    }
}

#[test]
fn unit_reads_and_discarded_branches_do_not_produce_unused_values() {
    let c = compile(CompileInput {
        source_name: "main.cyt",
        source: "fn u() {} fn v() -> Unit {} fn main() {
            let x = u(); x; let p = (x, true); p.0;
            (if true { let n = 1 in v() } else { v() });
        }",
    })
    .unwrap();
    assert!(c.contains("(void)(x);"), "{c}");
    assert!(c.contains("(void)(p.cytlus_element_0);"), "{c}");
    assert_eq!(c.matches("(void)(v());").count(), 2, "{c}");
    assert_eq!(c.matches("((unsigned char)0)").count(), 1, "{c}");
}

#[test]
fn bare_returns_require_a_known_unit_body_and_an_allowed_exit() {
    for source in [
        "fn f() -> i32 { return; }",
        "fn f<T>() -> T { return; }",
        "fn f<T>() -> T { return; } fn main() { f::<Unit>(); }",
        "fn main() { let f = fn() -> i32 { return; }; f(); }",
    ] {
        rejects(
            source,
            &[("return", "bare return requires a `Unit` return type")],
        );
    }
    rejects(
        "fn f() -> Missing { return; }",
        &[("Missing", "undefined type name `Missing`")],
    );
    rejects(
        "fn test() -> i32 { defer { return; } }",
        &[
            ("test", "`test` does not return a value on every path"),
            ("return", "`return` is not allowed inside `defer`"),
        ],
    );
    rejects(
        "fn test() -> std.Result<i32, i32> { errdefer { return; } }",
        &[
            ("test", "`test` does not return a value on every path"),
            ("return", "`return` is not allowed inside `errdefer`"),
        ],
    );
    rejects(
        "fn f() { return }",
        &[("}", "expected an expression, found `}`")],
    );
    rejects(
        "fn f() { return",
        &[("", "expected an expression, found end of input")],
    );
}

#[test]
fn bare_returns_and_fallthrough_run_cleanup_once_in_each_unit_body() {
    let source = r#"
extern "C" fn mark(n: i32);
fn implicit(stop: bool) { defer mark(1); if stop { return; } mark(2); }
#[export] fn explicit(stop: bool) -> Unit { defer mark(3); if stop { return; } mark(4); }
#[export] fn exercise() -> i32 {
    let early = fn() -> Unit { defer mark(5); return; mark(6); };
    let end = fn() -> Unit { defer mark(7); mark(8); };
    let a: Unit = implicit(true);
    implicit(false);
    let b: Unit = early();
    end();
    a; b;
    return 9;
}
"#;
    let driver = r#"
#include <stdio.h>
void mark(int32_t n) { putchar('0' + n); }
int main(void) { explicit(1); explicit(0); return exercise() != 9; }
"#;
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        run_c_matrix("bare_return", source, profile, driver, 0, b"343121587");
    }
}

#[test]
fn unit_return_expressions_require_values_even_in_deferred_blocks() {
    for assignment in ["x = 1", "x += 1"] {
        let body = format!("let mut x = 0; return {assignment};");
        rejects(&format!("fn f() {{ {body} }}"), &[(assignment, NON_VALUE)]);
        rejects(
            &format!("fn f() -> Unit {{ defer {{ {body} }} }}"),
            &[
                ("return", "`return` is not allowed inside `defer`"),
                (assignment, NON_VALUE),
            ],
        );
    }
}

fn rejects_return(source: &str, expected: &[(&str, &str)]) {
    rejects_with_cli("return", source, expected);
}

fn rejects_with_cli(case: &str, source: &str, expected: &[(&str, &str)]) {
    rejects(source, expected);
    let expected: Vec<_> = expected
        .iter()
        .map(|&(fragment, message)| (source.rfind(fragment).unwrap(), fragment, message))
        .collect();
    rejects_at_cli(case, source, &expected);
}

fn rejects_at_cli(case: &str, source: &str, expected: &[(usize, &str, &str)]) {
    let dir = unit_test_output().join(format!("{case}_diagnostics"));
    let file = format!("unit_{case}.cyt");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(&file), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_cytlusc"))
        .current_dir(dir)
        .arg(&file)
        .output()
        .unwrap();
    let mut stderr = String::new();
    for &(start, fragment, message) in expected {
        stderr.push_str(&format!(
            "error: {message}\n --> {file}:1:{}\n  |\n1 | {source}\n  | {}{}\n\n",
            start + 1,
            " ".repeat(start),
            "^".repeat(fragment.len()),
        ));
    }
    assert_eq!(output.status.code(), Some(1), "{source}");
    assert!(output.stdout.is_empty(), "{source}");
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        stderr,
        "{source}"
    );
}

#[test]
fn return_diagnostics_preserve_independent_errors_at_the_cli() {
    rejects_return(
        "fn u() {} fn main() { let f = fn() -> i32 { return u(); }; }",
        &[("u()", "expected `i32`, found `Unit`")],
    );
    for source in [
        "fn f() { return 1; }",
        "fn f() -> Unit { return 1; }",
        "fn main() { let f = fn() -> Unit { return 1; }; }",
    ] {
        rejects_return(source, &[("1", "expected `Unit`, found `i32`")]);
    }
    for source in [
        "fn f<T>() -> T { return (); }",
        "fn main() { f::<Unit>(); } fn f<T>() -> T { return (); }",
    ] {
        rejects_return(source, &[("()", "expected `T`, found `Unit`")]);
    }
    rejects_return(
        "fn main() { let f = fn() -> Missing { return; }; }",
        &[("Missing", "undefined type name `Missing`")],
    );
    let undefined = ("missing", "undefined function `missing`");
    rejects_return(
        "fn f() -> Missing { return missing(); }",
        &[("Missing", "undefined type name `Missing`"), undefined],
    );
    rejects_return(
        "fn f() -> Unit { defer { return missing(); } }",
        &[
            ("return", "`return` is not allowed inside `defer`"),
            undefined,
        ],
    );
    for assignment in ["x = 1", "x += 1"] {
        rejects_return(
            &format!(
                "fn main() {{ let f = fn() -> Unit {{ let mut x = 0; return {assignment}; }}; }}"
            ),
            &[(assignment, NON_VALUE)],
        );
    }
}

#[test]
fn unit_return_expressions_run_once_before_cleanup_in_each_body() {
    let source = r#"
extern "C" fn mark(n: i32);
fn u() { mark(1); }
fn implicit(literal: bool) {
    defer mark(2);
    if literal { return (); }
    return u();
    mark(9);
}
fn explicit(literal: bool) -> Unit {
    defer mark(3);
    if literal { return (); }
    return u();
    mark(9);
}
fn traced<T>(x: T) -> T { mark(5); return x; }
fn id<T>(x: T) -> T {
    defer mark(7);
    defer mark(6);
    return traced(x);
    mark(9);
}
#[export] fn exercise() -> i32 {
    let literal = fn() -> Unit { defer mark(4); return (); mark(9); };
    let call = fn() -> Unit { defer mark(4); return u(); mark(9); };
    implicit(true);
    implicit(false);
    explicit(true);
    explicit(false);
    literal();
    call();
    let a: Unit = id::<Unit>(u());
    mark(8);
    let b: Unit = id(u());
    a; b;
    return 8;
}
"#;
    let driver = r#"
#include <stdio.h>
void mark(int32_t n) { putchar('0' + n); }
int main(void) { return exercise() != 8; }
"#;
    let trace = concat!("212", "313", "414", "1567", "8", "1567");
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        run_c_matrix("unit_return", source, profile, driver, 0, trace.as_bytes());
    }
}

#[test]
fn hosted_startup_returns_zero_after_the_return_expression_and_cleanup() {
    let source = r#"
extern "C" fn mark(n: i32);
fn u() { mark(1); }
fn main() -> Unit {
    defer mark(3);
    defer mark(2);
    return u();
    mark(9);
}
"#;
    let driver = r#"
#include <stdint.h>
#include <stdio.h>
void mark(int32_t n) { putchar('0' + n); }
"#;
    run_c_matrix(
        "unit_startup",
        source,
        TargetProfile::Hosted,
        driver,
        0,
        b"123",
    );
}

#[test]
fn unit_calls_in_tuples_and_nested_branches_run_once_in_order() {
    let source = r#"
extern "C" fn mark(n: i32);
fn u() { mark(1); }
fn v() -> Unit { mark(2); }
fn read() -> std.Result<i32,i32> { mark(3); return std.Result::<i32,i32>::Ok(4); }
fn run(c: bool) -> std.Result<i32,i32> {
    let p = (u(), v());
    p.0;
    let x = match (c) {
        true => if c { let a = read()? in mark(a) } else { mark(9) },
        false => v()
    };
    x;
    (match (c) {
        true => if c { let b = read()? in mark(b) } else { mark(9) },
        false => v()
    });
    return std.Result::<i32,i32>::Ok(5);
}
#[export] fn exercise(c: bool) -> i32 {
    return match (run(c)) { std.Result::Ok(n) => n, std.Result::Err(e) => e };
}
"#;
    let driver = r#"
#include <stdio.h>
void mark(int32_t n) { putchar('0' + n); }
int main(void) { return exercise(true) != 5 || exercise(false) != 5; }
"#;
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let program = run_c_matrix("unit_values", source, profile, driver, 0, b"1234341222");
        let c = &program.c;
        assert_eq!(c.matches("unsigned char cytlus_temp").count(), 1, "{c}");
        for line in c.lines() {
            if let Some((left, right)) = line.trim().split_once(" = ") {
                assert_ne!(left, right.trim_end_matches(';'), "{c}");
            }
        }
    }
}

#[test]
fn explicit_unit_storage_and_specializations_preserve_values_and_effects() {
    let source = r#"
extern "C" fn mark(n: i32);
fn u() { mark(1); }
fn id<T>(x: T) -> T { return x; }
fn relay<T: Copy>(x: T) -> T { return id::<T>(x); }
struct Box<T> { value: T }
enum Wrapped<A, B> { Pair(Box<A>, B) }
struct Row { x: Unit, cells: [Unit; 2] }
fn inspect<T: Copy>(cells: &[T; 2]) -> T { mark(2); return cells[0]; }
fn use_unit(x: Unit) { x; mark(3); }
fn unpack(b: Box<Unit>, n: i32) -> i32 { use_unit(b.value); return n; }
#[export] fn exercise() -> i32 {
    let x: Unit = id::<Unit>(u());
    let pair: (Unit, bool) = (relay::<Unit>(x), true);
    let cells: [Unit; 2] = [pair.0, x];
    let row = Row { x: x, cells: cells };
    inspect::<Unit>(&row.cells);
    let w = Wrapped::<Unit, i32>::Pair(Box::<Unit> { value: row.cells[0] }, relay::<i32>(7));
    let n = match (w) { Wrapped::Pair(b, k) => unpack(b, k) };
    let some = std.Option::<Unit>::Some(u());
    let v = match (some) { std.Option::Some(a) => a, std.Option::None() => u() };
    use_unit(v);
    return match (some) { std.Option::Some(_) => n, std.Option::None() => 0 };
}
"#;
    let driver = r#"
#include <stdio.h>
void mark(int32_t n) { putchar('0' + n); }
int main(void) { return exercise() != 7; }
"#;
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        run_c_matrix("unit_storage", source, profile, driver, 0, b"12313");
    }
}

#[test]
fn bundled_unit_variants_count_payloads_at_the_constructor() {
    for (name, expression, variant, message) in [
        (
            "missing_ok",
            "std.Result::<Unit,i32>::Ok()",
            "Ok",
            "`Result::Ok` takes 1 argument(s) but 0 were supplied",
        ),
        (
            "missing_some",
            "std.Option::<Unit>::Some()",
            "Some",
            "`Option::Some` takes 1 argument(s) but 0 were supplied",
        ),
        (
            "extra_none",
            "std.Option::<Unit>::None(())",
            "None",
            "`Option::None` takes 0 argument(s) but 1 were supplied",
        ),
    ] {
        let source = format!("fn f() {{ {expression}; }}");
        rejects_with_cli(name, &source, &[(variant, message)]);
    }
}

#[test]
fn bundled_unit_propagation_checks_the_operand_and_destination() {
    let mixed = "postfix `?` cannot propagate between bundled std.Option and std.Result";
    let result = "std.Result<Unit,i32>";
    let option = "std.Option<Unit>";
    for (case, input, output, message) in [
        (
            "error_type",
            result,
            "std.Result<Unit,Unit>",
            "postfix `?` cannot propagate error type `i32` into `Unit`",
        ),
        ("result_to_option", result, option, mixed),
        ("option_to_result", option, result, mixed),
        (
            "result_to_scalar",
            result,
            "i32",
            "postfix `?` requires the current function to return bundled std.Result",
        ),
        (
            "option_to_scalar",
            option,
            "i32",
            "postfix `?` requires the current function to return bundled std.Option",
        ),
    ] {
        let source = format!("fn f(x: {input}, y: {output}) -> {output} {{ x?; return y; }}");
        rejects_with_cli(case, &source, &[("?", message)]);
    }
    for (case, operand) in [("unit_call", "u()"), ("unit_literal", "()")] {
        let source =
            format!("fn u() {{}} fn f(r: {result}) -> {result} {{ {operand}?; return r; }}");
        rejects_with_cli(
            case,
            &source,
            &[(
                "?",
                "postfix `?` requires a bundled std.Result or std.Option operand",
            )],
        );
    }
}

#[test]
fn bundled_unit_statements_save_only_the_input_before_testing_the_tag() {
    for (input, output, arguments) in [
        (
            "std.Result<Unit,i32>",
            "std.Result<i32,i32>",
            "std.Result::<Unit, i32>::Err(1), std.Result::<i32, i32>::Ok(2)",
        ),
        (
            "std.Option<Unit>",
            "std.Option<i32>",
            "std.Option::<Unit>::None(), std.Option::<i32>::Some(3)",
        ),
    ] {
        let source = format!(
            "extern \"C\" fn mark(n: i32);
             fn write(x: {input}) -> {input} {{ return x; }}
             fn run(x: {input}, y: {output}) -> {output} {{
                 defer mark(8);
                 write(x)?;
                 mark(4);
                 return y;
             }}
             fn main() -> i32 {{ run({arguments}); return 0; }}"
        );
        let c = compile(CompileInput {
            source_name: "main.cyt",
            source: &source,
        })
        .unwrap();
        assert_eq!(c.matches(" = write(x);").count(), 1, "{c}");
        assert!(!c.contains("unsigned char cytlus_temp"), "{c}");
        let (_, failure) = c.split_once(".cytlus_tag == ").unwrap();
        let (failure, _) = failure.split_once("mark(4);").unwrap();
        let (prepared, cleanup) = failure.split_once("mark(8);").unwrap();
        let (_, initializer) = prepared.split_once("cytlus_return_").unwrap();
        assert!(
            initializer.contains(" = ") && initializer.contains(".cytlus_tag = "),
            "{c}"
        );
        assert!(cleanup.contains("return cytlus_return_"), "{c}");
    }
}

#[test]
fn bundled_unit_propagation_matches_explicit_returns_and_stops_at_traps() {
    let source = r#"
extern "C" fn mark(n: i32);
fn id<T>(v: T) -> T { mark(2); return v; }
fn take(v: Unit) { v; mark(3); }
fn write(x: i32) -> std.Result<Unit,i32> {
    mark(1);
    if x <= 0 { return std.Result::<Unit,i32>::Err(x); }
    if x > 1 {
        let cells: [Unit; 1] = [()];
        return std.Result::<Unit,i32>::Ok(cells[x]);
    }
    return std.Result::<Unit,i32>::Ok(());
}
fn maybe_write(x: i32) -> std.Option<Unit> {
    mark(1);
    if x <= 0 { return std.Option::<Unit>::None(); }
    return std.Option::<Unit>::Some(());
}
fn unit_write(x: i32) -> std.Result<Unit,Unit> {
    mark(1);
    if x <= 0 { return std.Result::<Unit,Unit>::Err(()); }
    return std.Result::<Unit,Unit>::Ok(());
}
fn via_result(x: i32, mode: i32) -> std.Result<Unit,i32> {
    defer mark(8);
    errdefer mark(7);
    defer mark(6);
    if mode == 2 { return write(x); }
    if mode == 1 { take(id(write(x)?)); } else { write(x)?; }
    mark(4);
    return std.Result::<Unit,i32>::Ok(());
}
fn via_option(x: i32, mode: i32) -> std.Option<Unit> {
    defer mark(8);
    defer mark(6);
    if mode == 2 { return maybe_write(x); }
    if mode == 1 { take(id(maybe_write(x)?)); } else { maybe_write(x)?; }
    mark(4);
    return std.Option::<Unit>::Some(());
}
fn via_unit_error(x: i32, mode: i32) -> std.Result<Unit,Unit> {
    defer mark(8);
    errdefer mark(7);
    defer mark(6);
    if mode == 2 { return unit_write(x); }
    if mode == 1 { take(id(unit_write(x)?)); } else { unit_write(x)?; }
    mark(4);
    return std.Result::<Unit,Unit>::Ok(());
}
fn has_value<T>(v: std.Option<T>) -> bool {
    return match (v) { std.Option::Some(_) => true, std.Option::None() => false };
}
fn checked(v: Unit, selected: bool) -> i32 { v; return if selected { 5 } else { 9 }; }
#[export] fn result_case(x: i32, mode: i32) -> i32 {
    let r = via_result(x, mode);
    let ok = match (r) { std.Result::Ok(_) => true, std.Result::Err(_) => false };
    return match (r) { std.Result::Ok(v) => checked(v, ok), std.Result::Err(e) => e };
}
#[export] fn option_case(x: i32, mode: i32) -> i32 {
    let o = via_option(x, mode);
    let some = has_value(o);
    return match (o) { std.Option::Some(v) => checked(v, some), std.Option::None() => -1 };
}
#[export] fn unit_error_case(x: i32, mode: i32) -> i32 {
    let r = via_unit_error(x, mode);
    let payload = match (r) { std.Result::Ok(v) => v, std.Result::Err(e) => e };
    let ok = match (r) { std.Result::Ok(_) => true, std.Result::Err(_) => false };
    return checked(payload, ok);
}
"#;
    let driver = r#"
#include <stdio.h>
void mark(int32_t n) { putchar('0' + n); }
int main(void) {
    for (int mode = 0; mode < 3; ++mode) {
        if (result_case(1, mode) != 5 || option_case(1, mode) != 5 ||
            unit_error_case(1, mode) != 5) return 1;
        putchar('|');
        if (result_case(-17, mode) != -17 || result_case(0, mode) != 0 ||
            option_case(0, mode) != -1 || unit_error_case(0, mode) != 9) return 2;
        putchar('|');
    }
    return 0;
}
"#;
    // 文、値、明示返却の順。失敗時はどの経路でも入力の直後に後始末に入る。
    let trace = concat!(
        "146814681468|167816781681678|",
        "123468123468123468|167816781681678|",
        "168168168|167816781681678|",
    );
    let hosted = run_c_matrix(
        "unit_propagation",
        source,
        TargetProfile::Hosted,
        driver,
        0,
        trace.as_bytes(),
    );
    let freestanding = run_c_matrix(
        "unit_propagation",
        source,
        TargetProfile::Freestanding,
        &driver.replace("return 0;", "result_case(2, 1); return 3;"),
        43,
        format!("{trace}1").as_bytes(),
    );
    // 実行結果だけでは、中身を渡す場合と定数の0を補う場合を区別できない。
    for program in [hosted, freestanding] {
        let payload_calls = program.c.lines().filter(|line| {
            line.contains("cytlus_generic_fn_")
                && line.contains("(cytlus_temp")
                && line.contains(".cytlus_payload.")
        });
        assert_eq!(payload_calls.count(), 3, "{}", program.c);
    }
}

#[test]
fn unit_literal_errors_point_to_the_relevant_syntax() {
    rejects(
        "fn f(x: Unit) {} fn main() { f(); }",
        &[("f", "`f` takes 1 argument(s) but 0 were supplied")],
    );
    rejects(
        "fn f() {} fn main() { f(()); }",
        &[("f", "`f` takes 0 argument(s) but 1 were supplied")],
    );
    rejects(
        "fn main() { let p = (x,); }",
        &[(")", "expected an expression, found `)`")],
    );
    rejects(
        "fn f() -> () {}",
        &[(")", "expected a tuple element type, found `)`")],
    );
    rejects(
        "fn main() { match (true) { () => 0 }; }",
        &[("()", "a tuple pattern needs at least two elements")],
    );
    rejects_with_cli(
        "unit_scrutinee",
        "fn main() { match (()) { _ => 0 }; }",
        &[(
            "()",
            "`match` scrutinee must be an enum, a struct, a tuple, an array, an integer, `char`, `bool`, `str`, `f32`, or `f64`, found `Unit`",
        )],
    );
    rejects(
        "const X: i32 = ();",
        &[("()", "expression is not allowed in a constant context")],
    );
    for source in [
        "fn f() -> i32 { return (); }",
        "fn main() { let f = fn() -> i32 { return (); }; }",
    ] {
        rejects(source, &[("()", "expected `i32`, found `Unit`")]);
    }
}

#[test]
fn unit_literals_are_initialized_and_returned_in_functions_and_closures() {
    let source = r#"
extern "C" fn mark(n: i32);
fn u() { mark(1); return (); mark(9); }
fn id<T>(x: T) -> T { return x; }
fn take(x: Unit) -> Unit { x; mark(2); return (); }
#[export] fn exercise() -> i32 {
    ();
    let p = (());
    take(p);
    let f = fn() -> Unit { mark(3); return (); mark(9); };
    f();
    id(());
    id(u());
    id::<Unit>(());
    let some = std.Option::<Unit>::Some(());
    let none = std.Option::<Unit>::None();
    let ok = std.Result::<Unit, i32>::Ok(());
    match (some) { std.Option::Some(v) => take(v), std.Option::None() => mark(9) };
    match (none) { std.Option::Some(_) => mark(9), std.Option::None() => mark(4) };
    return match (ok) { std.Result::Ok(_) => 7, std.Result::Err(_) => 0 };
}
"#;
    let driver = r#"
#include <stdio.h>
void mark(int32_t n) { putchar('0' + n); }
int main(void) { return exercise() != 7; }
"#;
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let program = run_c_matrix("unit_literal", source, profile, driver, 0, b"23124");
        assert!(
            program
                .c
                .contains("const unsigned char p = ((unsigned char)0);")
        );
        assert!(program.c.contains("(void)(((unsigned char)0));"));
        assert_eq!(
            program
                .c
                .matches("static void cytlus_generic_fn_1(unsigned char x) {")
                .count(),
            1
        );
        assert_eq!(program.c.matches("cytlus_generic_fn_1(").count(), 5);
    }
}

#[test]
fn inferred_unit_calls_share_explicit_specializations() {
    for source in [
        "fn unit() {} fn id<T>(x: T) -> T { return x; } fn main() { id(unit()); }",
        "fn u() {} fn id<T>(x: T) -> T { return x; } fn main() { id(()); id(u()); }",
        "fn u() -> Unit {}
         fn id<T: Copy>(x: T) -> T { return x; }
         fn take<T>(x: std.Option<T>) {}
         fn main() {
             let x = id(u());
             id::<Unit>(x);
             let some = std.Option::<Unit>::Some(x);
             take(some);
             take::<Unit>(some);
         }",
    ] {
        let explicit = source
            .replace("id(", "id::<Unit>(")
            .replace("take(", "take::<Unit>(");
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let generate = |source: &str| {
                let mut files = InMemoryModuleSource::new();
                files.add_file("main.cyt", source);
                compile_program_with_header("main.cyt", &files, profile).unwrap()
            };
            let inferred = generate(source);
            let specified = generate(&explicit);
            assert_eq!(inferred.c, specified.c);
            assert_eq!(inferred.header, specified.header);
        }
    }
}

#[test]
fn inferred_unit_keeps_independent_errors_and_checks_literals_and_bounds() {
    rejects(
        "fn make<T>() -> T { return make::<T>(); } fn g() { let x: Unit = make(); }",
        &[(
            "make",
            "cannot infer type argument `T` of `make`; write them explicitly as `make::<...>`",
        )],
    );
    rejects(
        "fn u() {} fn f<T,U,V>(a:T,b:U,c:U,d:[V;1]) {}
         fn g() { let mut x = 0; f(x=1,u(),2u8,[1]); }",
        &[
            (
                "f",
                "cannot infer type argument `V` of `f`; write them explicitly as `f::<...>`",
            ),
            ("x=1", NON_VALUE),
            (
                "2u8",
                "conflicting types for type parameter `U` of `f`: `Unit` from argument 2, `u8` from argument 3",
            ),
        ],
    );
    rejects(
        "fn u() {} fn pair<T>(a:T,b:T) {} fn g() { pair(u(),0); }",
        &[("0", "expected `Unit`, found `i32`")],
    );
    rejects(
        "fn u() {} fn ord<T: Ord>(a:T) {} fn g() { ord(u()); }",
        &[("ord", "`Unit` does not satisfy built-in bound `Ord`")],
    );
}

#[test]
fn repeated_unit_reference_errors_point_to_each_call_once() {
    let source = concat!(
        "import std; fn make() {} fn see<T>(a: &T) {} ",
        "fn main() { let u = make(); let mut a = make(); let mut b = make(); ",
        "see(&u); see(&u); see::<Unit>(&u); see::<Unit>(&u); ",
        "std.swap(&mut a, &mut b); std.swap(&mut a, &mut b); }"
    );
    let mut expected = Vec::new();
    for (call, fragment) in [
        ("see(&u)", "see"),
        ("<Unit>", "<Unit>"),
        ("std.swap", "std.swap"),
    ] {
        let sites: Vec<_> = source.match_indices(call).collect();
        assert_eq!(sites.len(), 2);
        for (start, _) in sites {
            expected.push((start, fragment, POSITION));
        }
    }
    rejects_at_cli("references", source, &expected);
    rejects_with_cli(
        "references",
        "fn see<T>(a: &T) {} fn main() { see(()); }",
        &[(
            "()",
            "reference parameter requires an explicit reference argument with matching access",
        )],
    );
}

#[test]
fn invalid_unit_references_cannot_drive_inference_or_hide_argument_errors() {
    for (callee, site) in [("see", "see"), ("see::<Unit>", "<Unit>")] {
        let source = format!(
            "fn see<T>(a: &T) -> i32 {{ return 1; }} fn pair<T>(a: T, b: T) {{}} \
             fn main() {{ let u = (); pair({callee}(&u), true); }}"
        );
        rejects_with_cli("inference", &source, &[(site, POSITION)]);
        for assignment in ["x=1", "x+=1"] {
            let source = format!(
                "fn see<T>(a: &T, b: [i32; 1]) {{}} fn main() {{ let u = (); let mut x = 0; \
                 {callee}(&u, [{assignment}]); }}"
            );
            rejects_with_cli(
                "inference",
                &source,
                &[(site, POSITION), (assignment, NON_VALUE)],
            );
        }
    }
}

#[test]
fn unit_storage_keeps_reference_and_function_type_restrictions() {
    for ty in ["&Unit", "&mut Unit", "&[Unit]", "fn(Unit) -> i32"] {
        for params in ["", "<T>"] {
            rejects(
                &format!("fn f{params}(x: {ty}) {{}}"),
                &[("Unit", POSITION)],
            );
        }
    }
    rejects("fn f() { let x = 1 as Unit; }", &[("Unit", POSITION)]);
    rejects(
        "fn see<T>(a: &T) {} fn f(u: Unit) { see::<Unit>(&u); }",
        &[("<Unit>", POSITION)],
    );
    rejects(
        "fn f<T>(x: fn(T) -> i32) {}",
        &[(
            "T",
            "function signature types cannot depend on type parameters",
        )],
    );
    rejects(
        "fn f<T>(x: &[T]) {}",
        &[(
            "[T]",
            "slice element types cannot depend on type parameters",
        )],
    );
    for source in [
        "fn f(a: &(Unit, i32)) {}",
        "fn f<T>() {} fn g() { f::<(Unit, i32)>(); }",
    ] {
        rejects(
            source,
            &[(
                "(Unit, i32)",
                "tuple types are only supported in ordinary value declarations",
            )],
        );
    }
}

#[test]
fn unit_storage_keeps_size_and_move_checks_after_substitution() {
    rejects(
        "struct Box<T> { x: T } fn f(a: Box<[[Unit; 2]; 4611686018427387904]>) {}",
        &[(
            "[[Unit; 2]; 4611686018427387904]",
            "object size exceeds the Cytlus limit of 9223372036854775807 bytes",
        )],
    );
    rejects(
        "#[move] struct M<T> { x: T } fn f(a: [M<Unit>; 2]) {}",
        &[(
            "[M<Unit>; 2]",
            "array element types cannot contain move types",
        )],
    );
    rejects(
        "#[move] struct M { x: Unit } fn take(m: M) {} fn f(m: M) { take(m); take(m); }",
        &[("m", "use of moved value")],
    );
}

#[test]
fn unit_equality_requires_matching_types() {
    for op in ["==", "!="] {
        for (left, right, expected, found) in [
            ("u()", "1", "Unit", "i32"),
            ("true", "()", "bool", "Unit"),
            ("()", "s", "Unit", "S"),
        ] {
            rejects(
                &format!("struct S {{ x: i32 }} fn u() {{}} fn f(s: S) {{ {left} {op} {right}; }}"),
                &[(op, &format!("expected `{expected}`, found `{found}`"))],
            );
        }
    }
}

#[test]
fn unit_equality_uses_the_operand_types_of_each_specialization() {
    let source = r#"
fn same(u: Unit) -> bool { return u == u; }
fn different(u: Unit) -> bool { return u != u; }
fn self_eq<T: Eq>(u: T) -> bool { return u == u; }
fn self_ne<T: Eq>(u: T) -> bool { return u != u; }
fn eq<T: Eq>(x: T, y: T) -> bool { return x == y; }
fn ne<T: Eq>(x: T, y: T) -> bool { return x != y; }
#[export] fn check() -> bool {
    let u = ();
    let equal = u == ();
    u != u;
    return equal && same(u) && !different(u) && self_eq::<Unit>(u) && !self_ne(u)
        && eq(u, u) && !ne(u, u) && !eq(1, 2) && ne(1, 2);
}
"#;
    let driver = "int main(void) { return !check(); }";
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let program = run_c_matrix("unit_equality", source, profile, driver, 0, b"");
        let c = &program.c;
        assert!(!c.contains("(void)equal;"), "{c}");
        for op in [" == ", " != "] {
            assert_eq!(c.matches(op).count(), 1, "{c}");
        }
        for result in [0, 1] {
            let sequence = format!("return (void)(u), (void)(u), {result};");
            assert_eq!(c.matches(&sequence).count(), 2, "{c}");
        }
        assert!(c.contains("(void)((void)(u), (void)(u), 0);"), "{c}");
    }
}

#[test]
fn unit_equality_evaluates_both_sides_once_until_failure() {
    let source = r#"
extern "C" fn mark(n: i32);
fn a() { mark(1); }
fn b() { mark(2); }
fn eq<T: Eq>(x: T, y: T) -> bool { return x == y; }
fn ne<T: Eq>(x: T, y: T) -> bool { return x != y; }
#[export] fn compare() -> bool {
    a() == b(); mark(0);
    a() != b(); mark(0);
    eq(a(), b()); mark(0);
    ne(a(), b()); mark(0);
    let same = a() == b(); mark(0);
    let different = a() != b(); mark(0);
    let generic_same = eq(a(), b()); mark(0);
    let generic_different = ne(a(), b()); mark(0);
    return same && !different && generic_same && !generic_different;
}
fn first(fail: bool) -> std.Result<Unit, i32> {
    mark(1);
    if fail { return std.Result::<Unit, i32>::Err(7); }
    return std.Result::<Unit, i32>::Ok(());
}
fn attempt(fail: bool) -> std.Result<bool, i32> {
    let same = first(fail)? == b();
    return std.Result::<bool, i32>::Ok(same);
}
#[export] fn try_eq(fail: bool) -> bool {
    return match (attempt(fail)) { std.Result::Ok(x) => x, std.Result::Err(_) => false };
}
fn at(index: i32) -> Unit {
    let cells: [Unit; 1] = [()];
    mark(1);
    return cells[index];
}
#[export] fn trap(index: i32) { at(index) != b(); }
"#;
    let driver = r#"
#include <stdio.h>
void mark(int32_t n) { putchar(n ? '0' + n : '|'); }
int main(void) {
    if (!compare() || !try_eq(false)) return 1;
    mark(0);
    if (try_eq(true)) return 1;
    mark(0);
    return 0;
}
"#;
    run_c_matrix(
        "unit_equality_effects",
        source,
        TargetProfile::Hosted,
        driver,
        0,
        b"12|12|12|12|12|12|12|12|12|1|",
    );
    run_c_matrix(
        "unit_equality_trap",
        source,
        TargetProfile::Freestanding,
        &driver.replace("return 0;", "trap(1); return 0;"),
        43,
        b"12|12|12|12|12|12|12|12|12|1|1",
    );
}

#[test]
fn unit_annotations_require_unit_values_and_do_not_enable_other_operations() {
    for ty in ["Unit", "[Unit; 3]"] {
        rejects(
            &format!("fn f() {{ let x: {ty} = 0; }}"),
            &[("0", &format!("expected `{ty}`, found `i32`"))],
        );
    }
    for op in ["<", "+"] {
        let message = format!("`{op}` does not accept `Unit`");
        rejects(
            &format!("fn f(x: Unit, y: Unit) {{ x {op} y; }}"),
            &[("x", &message), ("y", &message)],
        );
    }
    rejects(
        "fn f(x: Unit) { if x {} }",
        &[("x", "expected `bool`, found `Unit`")],
    );
}

#[test]
fn duplicate_repr_c_fields_keep_unit_storage_diagnostics() {
    let duplicate = ("x", "duplicate field declaration `x`");
    let field = "`#[repr(C)]` struct fields must be fixed-width integers, f32, f64, bool or `#[repr(C)]` structs";
    for prefix in ["", "struct Wrap<T> { value: T }\n"] {
        for ty in ["Unit", "[Unit; 2]", "[[Unit; 2]; 3]"] {
            rejects(
                &format!("{prefix}#[repr(C)] struct P {{ x: i32, x: {ty} }}"),
                &[duplicate, (ty, field)],
            );
        }
        rejects(
            &format!("{prefix}#[repr(C)] struct P {{ x: Unit, x: i32 }}"),
            &[("Unit", field), duplicate],
        );
        rejects(
            &format!("{prefix}#[repr(C)] struct P {{ x: i32, x: [Unit; 0] }}"),
            &[
                duplicate,
                ("[Unit; 0]", field),
                ("0", "an array type cannot declare zero elements"),
            ],
        );
        rejects(
            &format!("{prefix}#[repr(C)] struct P {{ x: i32, x: [i32; 2] }}"),
            &[duplicate],
        );
        rejects(
            &format!("{prefix}#[repr(C)] struct P {{ x: i32, x: &i32 }}"),
            &[
                duplicate,
                (
                    "&",
                    "reference types are only allowed as function parameter types",
                ),
            ],
        );
    }
    rejects(
        "#[export] fn take(p: P) {}\n#[repr(C)] struct P { x: i32, x: Unit }",
        &[duplicate, ("Unit", field)],
    );
    rejects(
        "extern \"C\" fn take(p: P);\n#[repr(C)] struct P { x: i32, x: [Unit; 2] }",
        &[duplicate, ("[Unit; 2]", field)],
    );
    rejects(
        "struct Wrap<T> { value: T }\n#[repr(C)] struct P { x: i32, x: Wrap<Unit> }",
        &[
            duplicate,
            (
                "Wrap<Unit>",
                "generic types cannot be used in `#[repr(C)]` struct fields",
            ),
        ],
    );
}

#[test]
fn unit_storage_cannot_cross_c_parameter_boundaries() {
    for (signature, kind) in [
        ("extern \"C\" fn f(a: TYPE);", "external"),
        ("#[export] fn f(a: TYPE) {}", "exported"),
    ] {
        rejects(
            &signature.replace("TYPE", "Unit"),
            &[("Unit", "`Unit` is not allowed in this type position")],
        );
        let message = format!(
            "{kind} function types must be fixed-width integers, C integer types, f32, f64, bool or `#[repr(C)]` structs (Unit is allowed only as a return type)"
        );
        rejects(
            &signature.replace("TYPE", "[Unit; 2]"),
            &[("[Unit; 2]", &message)],
        );
    }
}

#[test]
fn unit_call_order_and_early_exits() {
    let source = r#"
extern "C" fn mark(n: i32);
extern "C" fn failed() -> bool;
fn a() { mark(1); }
fn b() { mark(2); }
fn id<T>(x: T) -> T { mark(3); return x; }
fn pair<T>(x: T, y: T) { x; y; mark(4); }
struct S { x: Unit, y: Unit }
impl S {
    fn touch(s: Self, x: Unit) { s.x; x; mark(5); }
}
fn make() -> S { mark(6); return S { x: (), y: () }; }
fn write() -> std.Result<Unit,i32> {
    mark(7);
    if failed() { return std.Result::<Unit,i32>::Err(8); }
    return std.Result::<Unit,i32>::Ok(());
}
fn u(x: Unit) { x; mark(9); }
#[export] fn calls() {
    ();
    a(); id(a());
    mark(2); id(mark(2));
    let f = fn() -> Unit { mark(1); return; };
    f(); id(f());
    let s = S { x: (), y: () };
    let x = (); x; s.x;
    s.touch(()); id(s.touch(()));
    make().touch(a()); id(make().touch(b()));
    let cells: [Unit;2] = [a(), b()];
    let t = (a(), b());
    let row = S { x: a(), y: b() };
    pair(a(), b());
    cells[0]; t.0; row.y;
}
fn attempt(mode: i32) -> std.Result<Unit,i32> {
    let s = S { x: (), y: () };
    if mode == 0 { s.touch(write()?); }
    if mode == 1 { id(s.touch(write()?)); }
    if mode == 2 { u(write()?); }
    if mode == 3 { pair(write()?, b()); }
    if mode == 4 { let t = (a(), write()?, b()); t.0; }
    if mode == 5 { let v: [Unit;2] = [write()?, b()]; v[0]; }
    if mode == 6 { let r = S { x: write()?, y: b() }; r.x; }
    return std.Result::<Unit,i32>::Ok(());
}
#[export] fn check(mode: i32) -> i32 {
    return match (attempt(mode)) { std.Result::Ok(_) => 0, std.Result::Err(e) => e };
}
#[export] fn stop(i: i32) {
    let cells: [Unit;1] = [a()];
    pair(cells[i], b());
}
"#;
    let driver = r#"
#include <stdint.h>
#include <stdio.h>
#include <stdbool.h>
static bool fail;
bool failed(void) { return fail; }
void mark(int32_t n) { putchar('0' + n); }
int main(void) {
    calls();
    for (int i = 0; i < 7; ++i) {
        putchar('|');
        fail = false;
        if (check(i)) return 1;
        putchar('/');
        fail = true;
        if (check(i) != 8) return 2;
    }
    putchar('|');
    stop(1);
    return 0;
}
"#;
    run_c_matrix(
        "unit_call_order",
        source,
        TargetProfile::Hosted,
        &driver.replace("stop(1);", "stop(0);"),
        0,
        b"1132231135536156253121212124|75/7|753/7|79/7|724/7|172/17|72/7|72/7|124",
    );
    run_c_matrix(
        "unit_call_order",
        source,
        TargetProfile::Freestanding,
        driver,
        43,
        b"1132231135536156253121212124|75/7|753/7|79/7|724/7|172/17|72/7|72/7|1",
    );
}

#[test]
fn unit_branch_order_and_result_storage() {
    let source = r#"
extern "C" fn mark(n: i32);
fn id<T>(x: T) -> T { mark(2); return x; }
fn write() -> std.Result<Unit,i32> {
    mark(1);
    return std.Result::<Unit,i32>::Ok(());
}
fn branches(b: bool, c: bool) -> std.Result<Unit,i32> {
    id(match (b) { true => if c { write()? } else { () }, false => () });
    (match (b) { true => if c { write()? } else { () }, false => () });
    return std.Result::<Unit,i32>::Ok(());
}
#[export] fn check(b: bool, c: bool) -> bool {
    return match (branches(b,c)) { std.Result::Ok(_) => true, std.Result::Err(_) => false };
}
"#;
    let driver = r#"
#include <stdint.h>
#include <stdio.h>
void mark(int32_t n) { putchar('0' + n); }
int main(void) { return !check(true,true) || !check(true,false) || !check(false,true); }
"#;
    for (case, input) in [
        ("unit_branch_order", source.to_owned()),
        (
            "unit_binding_order",
            source.replace("write()? }", "let x = write()? in x }"),
        ),
    ] {
        let c = run_c_matrix(case, &input, TargetProfile::Hosted, driver, 0, b"12122").c;
        let (value, statement) = c.split_once("while (0);").unwrap();
        let bindings = usize::from(case == "unit_binding_order");
        assert_eq!(
            value.matches("unsigned char cytlus_temp").count(),
            1 + bindings,
            "{c}"
        );
        assert_eq!(value.matches("cytlus_temp0 = ").count(), 3, "{c}");
        assert_eq!(
            statement.matches("cytlus_temp0 = ").count(),
            bindings,
            "{c}"
        );
        assert!(!c.contains("cytlus_temp0 = cytlus_temp0;"), "{c}");
        assert!(
            !statement
                .lines()
                .any(|line| line.starts_with("    (void)((void)")),
            "{c}"
        );
        assert_eq!(statement.matches(" = write();").count(), 1, "{c}");
    }
}

#[test]
fn unit_chain_depth_and_order() {
    for depth in [64, 65, 128] {
        let mut source = String::from(
            r#"
extern "C" fn mark(n: i32);
fn f(x: Unit) -> Unit { mark(1); return x; }
fn start() -> Unit { mark(2); }
fn number(x: Unit) -> i32 { x; mark(3); return 7; }
fn finish(x: i32) { if x == 7 { mark(4); } }
fn relay(x: i32) -> i32 { mark(5); return x; }
fn end(x: Unit) { x; mark(6); }
#[export] fn exercise() {
"#,
        );
        let plain = format!("{}(){}", "f(".repeat(depth), ")".repeat(depth));
        let scalar = format!(
            "finish({}7{}",
            "relay(".repeat(depth - 1),
            ")".repeat(depth)
        );
        let mut alternating = "start()".to_owned();
        for level in 0..depth {
            let name = if level % 2 == 0 { "number" } else { "finish" };
            alternating = format!("{name}({alternating})");
        }
        let consume = if depth % 2 == 0 { "end" } else { "finish" };
        source.push_str(&format!(
            "{plain}; let a = {plain}; end(a); {scalar}; let b = {scalar}; end(b);
             {alternating}; let c = {alternating}; {consume}(c); }}"
        ));
        let plain_trace = "1".repeat(depth);
        let scalar_trace = format!("{}4", "5".repeat(depth - 1));
        let alt_trace = format!(
            "2{}{}",
            "34".repeat(depth / 2),
            if depth % 2 == 0 { "" } else { "3" }
        );
        let last = if depth % 2 == 0 { "6" } else { "4" };
        let expected = format!(
            "{plain_trace}{plain_trace}6{scalar_trace}{scalar_trace}6{alt_trace}{alt_trace}{last}"
        );
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let case = format!("unit_chain_{depth}");
            let c = run_c_matrix(
                &case,
                &source,
                profile,
                CHAIN_DRIVER,
                0,
                expected.as_bytes(),
            )
            .c;
            let body = c
                .split_once("void exercise(void) {")
                .unwrap()
                .1
                .split_once("\n}")
                .unwrap()
                .0;
            assert_eq!(body.matches("f(").count(), 2 * depth, "{body}");
            for name in ["f", "finish", "start"] {
                assert!(!body.contains(&format!(" = {name}(")), "{body}");
            }
            let max = chain_parentheses(body);
            let spills = body.contains("cytlus_prefix_spills");
            assert_eq!(spills, depth > 64, "{body}");
            assert_eq!(max > 60, depth == 64, "{max}: {body}");
            record_chain_depth(&case, profile, max, spills);
        }
    }
}

const CHAIN_DRIVER: &str = r#"
#include <stdint.h>
#include <stdio.h>
void mark(int32_t n) { putchar('0' + n); }
int main(void) { exercise(); return 0; }
"#;

fn chain_parentheses(body: &str) -> usize {
    let mut current = 0usize;
    let mut max = 0;
    for byte in body.bytes() {
        match byte {
            b'(' => current += 1,
            b')' => current -= 1,
            _ => continue,
        }
        max = max.max(current);
    }
    assert_eq!(current, 0);
    max
}

fn record_chain_depth(case: &str, profile: TargetProfile, max: usize, spills: bool) {
    let dir = unit_test_output().join(case).join(format!("{profile:?}"));
    fs::write(
        dir.join("depth.txt"),
        format!("max={max} spills={spills}\n"),
    )
    .unwrap();
}

#[test]
fn unit_chain_propagation_and_trap() {
    for depth in [64, 128] {
        let nest = |name: &str, seed: &str| {
            format!(
                "{}{seed}{}",
                format!("{name}(").repeat(depth),
                ")".repeat(depth)
            )
        };
        let source = r#"
extern "C" fn mark(n: i32);
extern "C" fn index_now() -> i32;
fn f(x: Unit) -> Unit { mark(1); return x; }
fn g(x: i32) -> i32 { mark(2); return x; }
fn seed(b: bool) -> std.Result<Unit,i32> {
    mark(3);
    if b { return std.Result::<Unit,i32>::Err(8); }
    return std.Result::<Unit,i32>::Ok(());
}
fn scalar(b: bool) -> std.Result<i32,i32> {
    mark(4);
    if b { return std.Result::<i32,i32>::Err(8); }
    return std.Result::<i32,i32>::Ok(7);
}
fn run(b: bool, integers: bool, value: bool) -> std.Result<i32,i32> {
    if integers {
        if value { let n = INT; return std.Result::<i32,i32>::Ok(n); }
        INT;
    } else {
        if value { let u = UNIT; u; } else { UNIT; }
    }
    return std.Result::<i32,i32>::Ok(7);
}
fn step(x: Unit) -> Unit {
    x;
    let cells: [Unit;1] = [()];
    mark(5);
    return cells[index_now()];
}
#[export] fn check(b: bool, integers: bool, value: bool) -> i32 {
    return match (run(b, integers, value)) { std.Result::Ok(n) => n, std.Result::Err(e) => e };
}
#[export] fn exercise() {
    IF_CHAIN;
    LET_CHAIN;
    TRAP;
}
"#
        .replace("INT", &nest("g", "scalar(b)?"))
        .replace("UNIT", &nest("f", "seed(b)?"))
        .replace(
            "IF_CHAIN",
            &nest("f", "if true { mark(6) } else { mark(9) }"),
        )
        .replace(
            "LET_CHAIN",
            &nest("f", "if true { let x = mark(7) in x } else { mark(9) }"),
        )
        .replace("TRAP", &nest("step", "()"));
        let driver = CHAIN_DRIVER
            .replace(
                "exercise();",
                r#"
    for (int i = 0; i < 2; ++i) {
        for (int v = 0; v < 2; ++v) {
            if (check(false, i, v) != 7 || check(true, i, v) != 8) return 1;
        }
    }
    exercise();"#,
            )
            .replace(
                "int main",
                "int32_t index_now(void) { static int n; return ++n == 3; }\nint main",
            );
        let units = "1".repeat(depth);
        let integers = "2".repeat(depth);
        let expected = format!("3{units}33{units}34{integers}44{integers}46{units}7{units}555");
        let case = format!("unit_chain_propagation_{depth}");
        let profile = TargetProfile::Freestanding;
        let c = run_c_matrix(&case, &source, profile, &driver, 43, expected.as_bytes()).c;
        let max = chain_parentheses(&c);
        assert!(max <= 256, "{max}");
        record_chain_depth(&case, profile, max, c.contains("cytlus_prefix_spills"));
    }
}

fn check_cli_unit_abi(case: &str, profile: TargetProfile, c: &str, header: &str, driver: &str) {
    let dir = std::path::absolute(unit_test_output())
        .unwrap()
        .join(case)
        .join(format!("{profile:?}"));
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
    if profile == TargetProfile::Freestanding {
        cmd.arg("--freestanding");
    }
    check_command(
        &dir,
        "emit",
        cmd.args(["main.cyt", "--emit-header", "public.h"]),
        0,
        format!("{c}\n").as_bytes(),
    );
    assert_eq!(fs::read(dir.join("public.h")).unwrap(), header.as_bytes());
    let handwritten = "#include <stdint.h>\nvoid fire(void);\nint32_t version(void);\nvoid signal_event(void);\nvoid dispatch(void (*cb)(void), const char *text);";
    for (name, declarations) in [
        ("public", "#include \"../public.h\""),
        ("handwritten", handwritten),
    ] {
        let lane = dir.join(name);
        fs::create_dir_all(&lane).unwrap();
        fs::write(lane.join("generated.c"), c).unwrap();
        let handler = include_str!("traits/matrix/handler.c");
        fs::write(
            lane.join("driver.c"),
            format!("{declarations}\n{driver}\n{handler}"),
        )
        .unwrap();
        run_configurations(&lane, 0, b"AT");
    }
}

#[test]
fn unit_storage_is_rejected_at_the_declared_abi_type() {
    let types = "struct Inner { x: Unit } struct Outer { y: Inner }";
    for (index, ty) in [
        "Unit",
        "[Unit; 2]",
        "Inner",
        "Outer",
        "[Inner; 2]",
        "[[Unit; 2]; 3]",
    ]
    .into_iter()
    .enumerate()
    {
        for (kind, declaration) in [
            ("external", "extern \"C\" fn f(a: TYPE);"),
            ("exported", "#[export] fn f(a: TYPE) {}"),
            ("field", "#[repr(C)] struct P { x: TYPE }"),
        ] {
            let message = match (kind, ty) {
                ("field", _) => "`#[repr(C)]` struct fields must be fixed-width integers, f32, f64, bool or `#[repr(C)]` structs".to_owned(),
                (_, "Unit") => POSITION.to_owned(),
                (_, "Inner" | "Outer") => format!("struct `{ty}` must be declared with `#[repr(C)]` to be used in {kind} function types"),
                _ => format!("{kind} function types must be fixed-width integers, C integer types, f32, f64, bool or `#[repr(C)]` structs (Unit is allowed only as a return type)"),
            };
            let source = format!("{types} {}", declaration.replace("TYPE", ty));
            rejects_with_cli(&format!("abi_{kind}_{index}"), &source, &[(ty, &message)]);
        }
    }
}
