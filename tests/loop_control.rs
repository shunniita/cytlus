use cytlus::{CompileInput, compile};

fn run_c(source: &str, support: &str, expected_code: i32, extra_flags: &[&str]) {
    let c_code = compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .unwrap_or_else(|d| panic!("{source}\n{d:?}"));

    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("loop_control_e2e");
    std::fs::create_dir_all(&dir).unwrap();
    static TEST_COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let id = TEST_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let c_path = dir.join(format!("test_{id}.c"));
    std::fs::write(
        &c_path,
        format!("{c_code}\n#include <stdlib.h>\nvoid cytlus_trap_handler(void) {{ exit(43); }}\n{support}\n"),
    )
    .unwrap();

    let compilers = ["gcc", "clang"];
    for compiler in compilers {
        let exe_path = dir.join(format!("test_{id}_{compiler}.exe"));
        let exe = if std::process::Command::new(compiler)
            .arg("--version")
            .output()
            .is_ok()
        {
            std::path::PathBuf::from(compiler)
        } else {
            let msys_path = std::path::PathBuf::from(format!(
                "C:/msys64/{}/bin/{compiler}.exe",
                if compiler == "gcc" {
                    "ucrt64"
                } else {
                    "clang64"
                }
            ));
            if msys_path.exists() {
                msys_path
            } else {
                std::path::PathBuf::from(compiler)
            }
        };
        let mut cmd = std::process::Command::new(exe);
        cmd.args([
            "-std=c99",
            "-pedantic-errors",
            "-Werror=implicit-function-declaration",
            "-Werror=unused-function",
            "-Werror=parentheses",
            "-Werror=unused-label",
        ])
        .args(extra_flags)
        .arg(&c_path)
        .arg("-o")
        .arg(&exe_path);
        let build = cmd
            .output()
            .unwrap_or_else(|e| panic!("failed to run {compiler}: {e}"));
        assert!(
            build.status.success(),
            "{compiler} failed:\nstdout:\n{}\nstderr:\n{}\nC code:\n{c_code}",
            String::from_utf8_lossy(&build.stdout),
            String::from_utf8_lossy(&build.stderr),
        );
        let run = std::process::Command::new(&exe_path)
            .output()
            .unwrap_or_else(|e| panic!("failed to execute {exe_path:?}: {e}"));
        assert_eq!(
            run.status.code(),
            Some(expected_code),
            "execution failed for {compiler}: status={:?}, stderr={}",
            run.status,
            String::from_utf8_lossy(&run.stderr)
        );
    }
}

#[test]
fn e2e_requirements_intro_program() {
    let source = r#"
fn main() -> i32 {
    let mut sum: i32 = 0;

    // while with continue and break
    let mut i: i32 = 0;
    while (true) {
        i = i + 1;
        if (i == 2) {
            continue;
        }
        if (i > 4) {
            break;
        }
        sum = sum + i; // 1 + 3 + 4 = 8
    }

    // C-style for with continue (update runs on continue)
    for (let mut j: i32 = 0; j < 5; j = j + 1) {
        if (j % 2 == 1) {
            continue;
        }
        sum = sum + j; // 0 + 2 + 4 = 6 -> sum = 14
    }

    // for-each range with break
    for k in 0..10 {
        if (k == 4) {
            break;
        }
        sum = sum + k; // 0 + 1 + 2 + 3 = 6 -> sum = 20
    }

    // for-each array with continue
    let arr: [i32; 3] = [10, 99, 12];
    for x in arr {
        if (x == 99) {
            continue;
        }
        sum = sum + x; // 10 + 12 = 22 -> sum = 42
    }

    return sum; // 42
}
"#;
    run_c(source, "", 42, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_while_break_and_continue() {
    let source = r#"
fn main() -> i32 {
    let mut i: i32 = 0;
    let mut sum: i32 = 0;
    while (i < 10) {
        i = i + 1;
        if (i == 2) {
            continue;
        }
        if (i == 6) {
            break;
        }
        sum = sum + i;
    }
    return sum; // 1 + 3 + 4 + 5 = 13
}
"#;
    run_c(source, "", 13, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_c_style_for_break_and_continue() {
    let source = r#"
fn main() -> i32 {
    let mut sum: i32 = 0;
    for (let mut i: i32 = 0; i < 10; i = i + 1) {
        if (i % 2 == 1) {
            continue;
        }
        if (i == 8) {
            break;
        }
        sum = sum + i;
    }
    return sum; // 0 + 2 + 4 + 6 = 12
}
"#;
    run_c(source, "", 12, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_exclusive_range_foreach() {
    let source = r#"
fn main() -> i32 {
    let mut sum: i32 = 0;
    for i in 0..10 {
        if (i == 2) {
            continue;
        }
        if (i == 6) {
            break;
        }
        sum = sum + i;
    }
    return sum; // 0 + 1 + 3 + 4 + 5 = 13
}
"#;
    run_c(source, "", 13, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_inclusive_range_foreach_at_type_max() {
    let source = r#"
fn main() -> i32 {
    let mut count: i32 = 0;
    for i in 250u8..=255u8 {
        if (i == 252u8) {
            continue;
        }
        if (i == 255u8) {
            continue;
        }
        count = count + 1;
    }
    return count; // 250, 251, 253, 254 = 4
}
"#;
    run_c(source, "", 4, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_inclusive_range_foreach_break() {
    let source = r#"
fn main() -> i32 {
    let mut count: i32 = 0;
    for i in 250u8..=255u8 {
        if (i == 253u8) {
            break;
        }
        count = count + 1;
    }
    return count; // 250, 251, 252 = 3
}
"#;
    run_c(source, "", 3, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_array_foreach_break_and_continue() {
    let source = r#"
fn main() -> i32 {
    let arr: [i32; 5] = [10, 20, 30, 40, 50];
    let mut sum: i32 = 0;
    for x in arr {
        if (x == 20) {
            continue;
        }
        if (x == 40) {
            break;
        }
        sum = sum + x;
    }
    return sum; // 10 + 30 = 40
}
"#;
    run_c(source, "", 40, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_nested_loops_inner_only() {
    let source = r#"
fn main() -> i32 {
    let mut outer_sum: i32 = 0;
    for i in 1..4 {
        let mut inner_sum: i32 = 0;
        for j in 1..6 {
            if (j == 2) {
                continue;
            }
            if (j == 4) {
                break;
            }
            inner_sum = inner_sum + j; // j = 1, 3 -> 4
        }
        outer_sum = outer_sum + inner_sum; // 4 * 3 = 12
    }
    return outer_sum; // 12
}
"#;
    run_c(source, "", 12, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_match_statement_arm_break_and_continue() {
    let source = r#"
enum Command {
    Add(i32),
    Skip,
    Stop,
}

fn main() -> i32 {
    let commands: [Command; 6] = [
        Command::Add(5),
        Command::Skip(),
        Command::Add(15),
        Command::Stop(),
        Command::Add(100),
        Command::Add(200)
    ];
    let mut sum: i32 = 0;
    for cmd in commands {
        match (cmd) {
            Command::Add(val) => {
                sum = sum + val;
            },
            Command::Skip() => {
                continue;
            },
            Command::Stop() => {
                break;
            },
        }
    }
    return sum; // 5 + 15 = 20
}
"#;
    run_c(source, "", 20, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_defers_innermost_first_on_break() {
    let source = r#"
extern "C" fn push_log(val: i32);
extern "C" fn verify_log() -> i32;

fn test_break() {
    while (true) {
        defer push_log(1);
        if (true) {
            defer push_log(2);
            if (true) {
                defer push_log(3);
                break;
            }
        }
    }
}

fn main() -> i32 {
    test_break();
    return verify_log();
}
"#;
    let support = r#"
static int log_trace[4];
static int log_count = 0;
void push_log(int val) {
    if (log_count < 4) {
        log_trace[log_count++] = val;
    }
}
int verify_log(void) {
    if (log_count == 3 && log_trace[0] == 3 && log_trace[1] == 2 && log_trace[2] == 1) {
        return 42;
    }
    return 99;
}
"#;
    run_c(source, support, 42, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_defers_innermost_first_on_continue() {
    let source = r#"
extern "C" fn push_log(val: i32);
extern "C" fn verify_log() -> i32;

fn test_continue() {
    let mut i: i32 = 0;
    while (i < 1) {
        i = i + 1;
        defer push_log(1);
        if (true) {
            defer push_log(2);
            if (true) {
                defer push_log(3);
                continue;
            }
        }
    }
}

fn main() -> i32 {
    test_continue();
    return verify_log();
}
"#;
    let support = r#"
static int log_trace[4];
static int log_count = 0;
void push_log(int val) {
    if (log_count < 4) {
        log_trace[log_count++] = val;
    }
}
int verify_log(void) {
    if (log_count == 3 && log_trace[0] == 3 && log_trace[1] == 2 && log_trace[2] == 1) {
        return 42;
    }
    return 99;
}
"#;
    run_c(source, support, 42, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_defer_before_for_update_on_continue() {
    let source = r#"
extern "C" fn push_log(val: i32);
extern "C" fn verify_order() -> i32;

fn update_helper(val: i32) -> i32 {
    push_log(val);
    return 1;
}

fn main() -> i32 {
    for (let mut i: i32 = 0; i < 1; i = i + update_helper(9)) {
        defer push_log(1);
        continue;
    }
    return verify_order();
}
"#;
    let support = r#"
static int log_trace[4];
static int log_count = 0;
void push_log(int val) {
    if (log_count < 4) {
        log_trace[log_count++] = val;
    }
}
int verify_order(void) {
    if (log_count == 2 && log_trace[0] == 1 && log_trace[1] == 9) {
        return 42;
    }
    return 99;
}
"#;
    run_c(source, support, 42, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_same_block_defers_are_lifo_on_break() {
    let source = r#"
fn main() -> i32 {
    let mut order: i32 = 0;
    while (true) {
        defer order = order * 10 + 1;
        defer order = order * 10 + 2;
        break;
    }
    return order;
}
"#;
    run_c(source, "", 21, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_same_block_defers_are_lifo_on_continue() {
    let source = r#"
fn main() -> i32 {
    let mut order: i32 = 0;
    let mut i: i32 = 0;
    while (i < 1) {
        i = i + 1;
        defer order = order * 10 + 1;
        defer order = order * 10 + 2;
        continue;
    }
    return order;
}
"#;
    run_c(source, "", 21, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_range_continue_runs_defer_before_endpoint_exit() {
    let source = r#"
fn main() -> i32 {
    let mut count: i32 = 0;
    for i in 254u8..=255u8 {
        defer count = count + 1;
        continue;
    }
    return count;
}
"#;
    run_c(source, "", 2, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn e2e_loop_ending_in_break_no_duplicate_defer() {
    let source = r#"
extern "C" fn count_defer();
extern "C" fn get_defer_count() -> i32;

fn main() -> i32 {
    while (true) {
        defer count_defer();
        break;
    }
    return get_defer_count();
}
"#;
    let support = r#"
static int defer_count = 0;
void count_defer(void) {
    defer_count++;
}
int get_defer_count(void) {
    return defer_count;
}
"#;
    run_c(source, support, 1, &["-Wall", "-Wextra", "-Werror"]);
}

#[test]
fn program_without_break_continue_has_no_loop_labels() {
    let source = "fn main() -> i32 { let mut s: i32 = 0; while (s < 10) { s = s + 1; } return s; }";
    let c = compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .expect("compile ok");
    assert!(!c.contains("cytlus_break"));
    assert!(!c.contains("cytlus_continue"));
}

fn rejects(source: &str, expected: &[(&str, &str)]) {
    let result = compile(CompileInput {
        source_name: "main.cyt",
        source,
    });
    let diagnostics = result.unwrap_err().diagnostics;
    assert_eq!(
        diagnostics.len(),
        expected.len(),
        "{source}\nActual diagnostics: {diagnostics:#?}"
    );
    for (message, site) in expected {
        assert!(
            diagnostics.iter().any(|d| {
                d.message.contains(message) && &source[d.span.start..d.span.end] == *site
            }),
            "Expected diagnostic containing {:?} at {:?}\nActual diagnostics: {diagnostics:#?}",
            message,
            site
        );
    }
}

#[test]
fn reject_break_outside_loop() {
    rejects(
        "fn main() -> i32 { break; return 0; }",
        &[("`break` outside of a loop", "break")],
    );
}

#[test]
fn reject_continue_outside_loop() {
    rejects(
        "fn main() -> i32 { continue; return 0; }",
        &[("`continue` outside of a loop", "continue")],
    );
}

#[test]
fn reject_break_and_continue_directly_inside_defer() {
    rejects(
        "fn main() -> i32 { while (true) { defer break; } return 0; }",
        &[("`break` is not allowed inside `defer`", "break")],
    );
    rejects(
        "fn main() -> i32 { while (true) { defer continue; } return 0; }",
        &[("`continue` is not allowed inside `defer`", "continue")],
    );
}

#[test]
fn reject_break_and_continue_inside_loop_nested_in_defer() {
    rejects(
        "fn main() -> i32 { defer { while (true) { break; } } return 0; }",
        &[("`break` is not allowed inside `defer`", "break")],
    );
    rejects(
        "fn main() -> i32 { defer { while (true) { continue; } } return 0; }",
        &[("`continue` is not allowed inside `defer`", "continue")],
    );
}

#[test]
fn reject_break_with_value_expression() {
    rejects(
        "fn main() -> i32 { while (true) { break 42; } return 0; }",
        &[(
            "expected `;` after the expression statement, found `42`",
            "42",
        )],
    );
    rejects(
        "fn main() -> i32 { while (true) { continue 1; } return 0; }",
        &[(
            "expected `;` after the expression statement, found `1`",
            "1",
        )],
    );
}

#[test]
fn reject_break_outside_loop_continues_analysis_for_later_errors() {
    rejects(
        "fn main() -> i32 { break; let x: i32 = true; return 0; }",
        &[
            ("`break` outside of a loop", "break"),
            ("expected `i32`, found `bool`", "true"),
        ],
    );
}

#[test]
fn reject_break_and_continue_as_c_keyword_identifiers() {
    rejects(
        "fn main() -> i32 { let break = 1; return 0; }",
        &[(
            "`break` is a C keyword and cannot be used as a variable name",
            "break",
        )],
    );
    rejects(
        "fn continue() -> i32 { return 0; } fn main() -> i32 { return 0; }",
        &[(
            "`continue` is a C keyword and cannot be used as a function name",
            "continue",
        )],
    );
}

#[test]
fn reject_use_of_moved_value_after_break() {
    let source = "#[move]\nstruct Handle { n: i32 }\nfn eat(h: Handle) {}\nfn main() -> i32 {\n    let h = Handle { n: 1 };\n    while (true) {\n        eat(h);\n        break;\n    }\n    eat(h);\n    return 0;\n}";
    rejects(source, &[("use of moved value", "h")]);
}

#[test]
fn reject_use_of_moved_value_on_next_iteration_after_continue() {
    let source = "#[move]\nstruct Handle { n: i32 }\nfn eat(h: Handle) {}\nfn main() -> i32 {\n    let h = Handle { n: 1 };\n    let mut i: i32 = 0;\n    while (i < 2) {\n        i = i + 1;\n        eat(h);\n        continue;\n    }\n    return 0;\n}";
    rejects(source, &[("use of moved value", "h")]);
}

#[test]
fn reject_value_protected_by_defer_on_break_path() {
    let source1 = "#[move]\nstruct Handle { n: i32 }\nfn eat(h: Handle) {}\nfn main() -> i32 {\n    let h = Handle { n: 1 };\n    while (true) {\n        defer eat(h);\n        eat(h);\n        break;\n    }\n    return 0;\n}";
    rejects(source1, &[("cannot move a value protected by defer", "h")]);

    let source2 = "#[move]\nstruct Handle { n: i32 }\nfn eat(h: Handle) {}\nfn main() -> i32 {\n    let h = Handle { n: 1 };\n    while (true) {\n        defer eat(h);\n        break;\n    }\n    eat(h);\n    return 0;\n}";
    rejects(source2, &[("use of moved value", "h")]);
}

#[test]
fn reject_missing_return_in_function_with_while_true_break() {
    let source = "fn f() -> i32 {\n    while (true) {\n        break;\n    }\n}\nfn main() -> i32 {\n    return f();\n}";
    rejects(
        source,
        &[("`f` does not return a value on every path", "f")],
    );
}
