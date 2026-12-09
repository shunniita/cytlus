use super::*;
use crate::TargetProfile;
use crate::entry_point::plan_entry_point;
use crate::lexer::Lexer;
use crate::modules::{InMemoryModuleSource, load_program};
use crate::parser::Parser;
use crate::reachability::KeepSet;
use crate::validated::validate_program;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const WIDE: &str = r#"extern "C" fn mark(v:i32);
extern "C" fn next_value() -> i32;
#[export] fn call_entry() -> i32 { mark(3); let x = main(); mark(4); return x; }
fn main()->i32 { defer mark(2); mark(1); return next_value(); }
"#;
const UNIT: &str = r#"extern "C" fn mark(v:i32);
#[export] fn call_entry() { mark(3); main(); mark(4); }
fn main() { defer mark(2); mark(1); }
"#;
const GUARDED: &str =
    "extern \"C\" fn LONG_WIDTH() -> i32; fn main() -> i32 { return LONG_WIDTH(); }";

fn generate_at(source: &str, profile: TargetProfile, location: &str) -> String {
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    let validated = validate_program(&program).unwrap();
    let keep = KeepSet::compute(&validated);
    let plan = plan_entry_point(&validated, profile, &keep, &|_| location.to_string()).unwrap();
    CodeGenerator::with_entry_plan(&validated, profile, plan, keep).generate()
}

fn directory() -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/hosted-entry-task4");
    fs::create_dir_all(&path).unwrap();
    path
}

fn command_output(command: &mut Command, label: &str) -> Output {
    let stem = directory().join(label);
    fs::write(stem.with_extension("command"), format!("{command:?}\n")).unwrap();
    let result = command.output().expect("C toolchain command");
    fs::write(stem.with_extension("stdout.log"), &result.stdout).unwrap();
    fs::write(stem.with_extension("stderr.log"), &result.stderr).unwrap();
    fs::write(stem.with_extension("exit"), result.status.to_string()).unwrap();
    result
}

fn expect_success(output: Output) {
    assert!(
        output.status.success(),
        "{}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}

fn c_command(compiler: &str, standard: &str) -> Command {
    let mut command = Command::new(compiler);
    command.args([
        &format!("-std={standard}"),
        "-pedantic-errors",
        "-Wall",
        "-Wextra",
        "-Werror=implicit-function-declaration",
        "-Werror=unused-function",
    ]);
    command
}

#[test]
fn typed_body_and_startup_have_separate_signatures_and_single_calls() {
    for (source, ty, value) in [
        (UNIT, "void", "return 0;"),
        (WIDE, "i32", "return (int)cytlus_entry_result;"),
    ] {
        let c = generate_at(source, TargetProfile::Hosted, "root.cyt:1:15");
        assert_eq!(
            c.matches(&format!("static {ty} cytlus_entry_body(void);"))
                .count(),
            1,
            "{c}"
        );
        assert_eq!(
            c.matches(&format!("static {ty} cytlus_entry_body(void) {{"))
                .count(),
            1,
            "{c}"
        );
        assert_eq!(c.matches("int main(void) {").count(), 1, "{c}");
        let startup = c.rsplit_once("int main(void) {").unwrap().1;
        assert_eq!(startup.matches("cytlus_entry_body()").count(), 1);
        assert!(startup.contains(value));
        assert_eq!(c.contains("#include <limits.h>"), ty == "i32");
        if ty == "i32" {
            assert!(startup.contains("#if INT_MIN > INT32_MIN"));
            assert!(startup.contains("#if INT_MAX < INT32_MAX"));
            assert_eq!(startup.matches("return EXIT_FAILURE;").count(), 2);
            assert!(
                c.find("#include <limits.h>").unwrap()
                    < c.find("// Basic Type Definitions").unwrap()
            );
        }
    }
}

#[test]
fn legacy_constructors_and_checked_none_preserve_their_output() {
    for (source, profile) in [
        (
            "#[export] fn answer() -> i32 { return 42; }",
            TargetProfile::Hosted,
        ),
        (
            "fn main(value: i32) -> bool { return value == 0; }",
            TargetProfile::Freestanding,
        ),
    ] {
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty());
        let validated = validate_program(&program).unwrap();
        let legacy = CodeGenerator::with_profile(&validated, profile).generate();
        assert_eq!(generate_at(source, profile, "root.cyt:1:1"), legacy);
        assert!(!legacy.contains("#include <limits.h>"));
    }
    for (source, signature) in [
        ("fn main() {}", "void main(void)"),
        ("fn main() -> i32 { return 0; }", "i32 main(void)"),
        (
            "fn main(value: i32) -> bool { return value == 0; }",
            "bool main(i32 value)",
        ),
    ] {
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        let validated = validate_program(&program).unwrap();
        let c = CodeGenerator::new(&validated).generate();
        assert_eq!(
            c,
            CodeGenerator::with_profile(&validated, TargetProfile::Hosted).generate()
        );
        assert!(c.contains(signature), "{c}");
        assert!(!c.contains("cytlus_entry_body"));
    }
}

#[test]
fn checked_constructor_uses_the_retention_set_passed_to_the_planner() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", "import child; fn main() -> i32 { return 0; }");
    sources.add_file(
        "child.cyt",
        "extern \"C\" fn LONG_WIDTH(); pub fn dead() { LONG_WIDTH(); }",
    );
    let loaded = load_program("root.cyt", &sources).unwrap();
    let validated = validate_program(&loaded.program).unwrap();
    let keep = KeepSet::compute(&validated);
    let plan = plan_entry_point(
        &validated,
        TargetProfile::Hosted,
        &keep,
        &|_| unreachable!(),
    )
    .unwrap();
    let c =
        CodeGenerator::with_entry_plan(&validated, TargetProfile::Hosted, plan, keep).generate();
    assert!(c.contains("int main(void) {"));
    assert!(!c.contains("LONG_WIDTH"));
    assert!(!c.contains("dead("));
}

#[test]
fn real_c_observes_unit_and_i32_startup_and_direct_calls_once() {
    for (case, source, prototype, check) in [
        ("unit", UNIT, "void call_entry(void);", "call_entry();"),
        (
            "wide",
            WIDE,
            "int32_t call_entry(void);",
            "assert(call_entry() == 65536);",
        ),
    ] {
        let c = generate_at(source, TargetProfile::Hosted, "root.cyt:1:1");
        fs::write(directory().join(format!("{case}-generated.c")), &c).unwrap();
        let observed = directory().join(format!("{case}-observed.c"));
        fs::write(
            &observed,
            c.replace("int main(void) {", "int cytlus_test_startup(void) {"),
        )
        .unwrap();
        let host = directory().join(format!("{case}-host.c"));
        let expected_startup = if case == "wide" { 65536 } else { 0 };
        fs::write(
            &host,
            format!(
                r#"#include <assert.h>
#include <stdint.h>
int cytlus_test_startup(void);
{prototype}
static int trace[6];
static int used;
static int calls;
void mark(int32_t value) {{ assert(used < 6); trace[used++] = value; }}
int32_t next_value(void) {{ ++calls; return 65536; }}
int main(void) {{
    assert(cytlus_test_startup() == {expected_startup});
    assert(used == 2 && trace[0] == 1 && trace[1] == 2);
    {check}
    assert(used == 6);
    const int expected[6] = {{1, 2, 3, 1, 2, 4}};
    for (int i = 0; i < 6; ++i) {{ assert(trace[i] == expected[i]); }}
    assert(calls == {});
    return 0;
}}
"#,
                if case == "wide" { 2 } else { 0 }
            ),
        )
        .unwrap();
        for compiler in ["gcc", "clang"] {
            for standard in ["c99", "c11", "c17", "c23"] {
                for optimization in ["-O0", "-O2"] {
                    let lane = format!("{case}-{compiler}-{standard}{optimization}");
                    let executable = directory().join(format!("{lane}.exe"));
                    let mut build = c_command(compiler, standard);
                    build
                        .arg(optimization)
                        .arg(&observed)
                        .arg(&host)
                        .arg("-o")
                        .arg(&executable);
                    expect_success(command_output(&mut build, &format!("{lane}-build")));
                    expect_success(command_output(
                        &mut Command::new(&executable),
                        &format!("{lane}-run"),
                    ));
                }
            }
        }
    }
}

#[test]
fn recursive_calls_use_the_typed_body_without_the_startup_conversion() {
    let source = "extern \"C\" fn next_value() -> i32; fn main() -> i32 { if next_value() == 0 { return main(); } return 65536; }";
    let c = generate_at(source, TargetProfile::Hosted, "root.cyt:1:1");
    assert_eq!(c.matches("cytlus_entry_body()").count(), 2, "{c}");
    let generated = directory().join("recursive.c");
    fs::write(
        &generated,
        c.replace("int main(void) {", "int cytlus_test_startup(void) {"),
    )
    .unwrap();
    let host = directory().join("recursive-host.c");
    fs::write(&host, "#include <stdint.h>\nstatic int calls;\nint32_t next_value(void) { return calls++; }\nint cytlus_test_startup(void);\nint main(void) { return cytlus_test_startup() == 65536 && calls == 2 ? 0 : 1; }\n").unwrap();
    let executable = directory().join("recursive.exe");
    let mut build = c_command("gcc", "c99");
    build.arg(&generated).arg(&host).arg("-o").arg(&executable);
    expect_success(command_output(&mut build, "recursive-build"));
    expect_success(command_output(
        &mut Command::new(&executable),
        "recursive-run",
    ));
}

#[test]
fn conditional_guards_keep_every_definition_in_the_success_lane() {
    let c = generate_at(GUARDED, TargetProfile::Hosted, "folder/root.cyt:12:15");
    let guard = c.find("#if defined(LONG_WIDTH)").unwrap();
    let alternative = c[guard..].find("#else\n").unwrap() + guard;
    assert!(c.find("#include <limits.h>").unwrap() < guard);
    assert!(c.contains("#line 12 \"folder/root.cyt\""), "{c}");
    assert!(c.contains("folder/root.cyt:12:15"));
    assert!(alternative < c.find("// Basic Type Definitions").unwrap());
    assert!(c.trim_end().ends_with("#endif"));
    let source = "extern \"C\" fn LONG_WIDTH(); extern \"C\" fn BOOL_WIDTH(); fn main() -> i32 { return 0; }";
    let c = generate_at(source, TargetProfile::Hosted, "root.cyt:1:1");
    assert_eq!(c.matches("#if defined(LONG_WIDTH)").count(), 1);
    assert_eq!(c.matches("#elif defined(BOOL_WIDTH)").count(), 1);
}

#[test]
fn guard_origins_escape_directives_and_fall_back_for_invalid_line_numbers() {
    for (location, expected) in [
        (
            "C:\\folder\\root.cyt:9:15",
            "#line 9 \"C:\\\\folder\\\\root.cyt\"",
        ),
        ("root.cyt:2147483647:1", "#line 2147483647 \"root.cyt\""),
        ("root.cyt:2147483648:1", "#line 1 \"cytlus-entry-source\""),
        (
            "root.cyt:999999999999999999999999999999999999:1",
            "#line 1 \"cytlus-entry-source\"",
        ),
        ("root.cyt:0:1", "#line 1 \"cytlus-entry-source\""),
        ("unknown location", "#line 1 \"cytlus-entry-source\""),
    ] {
        let c = generate_at(GUARDED, TargetProfile::Hosted, location);
        assert!(c.contains(expected), "{location}: {c}");
        assert!(
            c.lines()
                .find(|line| line.starts_with("#error "))
                .unwrap()
                .contains(location.replace('\\', "\\\\").as_str())
        );
    }
    let location = "root\"\\??/\r\n#error injected\n\0\u{85}.cyt:3:15";
    let c = generate_at(GUARDED, TargetProfile::Hosted, location);
    assert_eq!(
        c.lines().count(),
        generate_at(GUARDED, TargetProfile::Hosted, "root.cyt:3:15")
            .lines()
            .count()
    );
    let line = c.lines().find(|line| line.starts_with("#line ")).unwrap();
    assert!(
        line.contains(
            "root\\\"\\\\\\?\\?/\\\\015\\\\012#error injected\\\\012\\\\000\\\\302\\\\205.cyt"
        ),
        "{line}"
    );
}

#[test]
fn real_c_guard_failures_name_the_declaration_without_macro_expansion_errors() {
    for (case, location) in [
        ("normal", "folder/root.cyt:12:15"),
        ("escaped", "root\"\\??/\r\n#error injected\n.cyt:3:15"),
        ("large", "root.cyt:2147483648:15"),
        ("maximum", "root.cyt:2147483647:15"),
        ("control", "root\0\u{85}.cyt:3:15"),
        ("unknown", "unknown source location"),
    ] {
        let c = generate_at(GUARDED, TargetProfile::Hosted, location);
        let source = directory().join(format!("guard-{case}.c"));
        fs::write(&source, &c).unwrap();
        for compiler in ["gcc", "clang"] {
            let lane = format!("guard-{case}-{compiler}");
            let mut success = c_command(compiler, "c99");
            success.arg("-fsyntax-only").arg(&source);
            expect_success(command_output(&mut success, &format!("{lane}-inactive")));
            if case == "normal" {
                let observed = directory().join(format!("{lane}-observed.c"));
                fs::write(
                    &observed,
                    c.replace("int main(void) {", "int cytlus_test_startup(void) {"),
                )
                .unwrap();
                let host = directory().join(format!("{lane}-host.c"));
                fs::write(&host, "#include <stdint.h>\nint32_t LONG_WIDTH(void) { return 29; }\nint cytlus_test_startup(void);\nint main(void) { return cytlus_test_startup() == 29 ? 0 : 1; }\n").unwrap();
                let executable = directory().join(format!("{lane}.exe"));
                let mut build = c_command(compiler, "c99");
                build.arg(&observed).arg(&host).arg("-o").arg(&executable);
                expect_success(command_output(&mut build, &format!("{lane}-build")));
                expect_success(command_output(
                    &mut Command::new(&executable),
                    &format!("{lane}-run"),
                ));
            }
            let mut failure = c_command(compiler, "c99");
            failure
                .args(["-fsyntax-only", "-DLONG_WIDTH=32"])
                .arg(&source);
            let result = command_output(&mut failure, &format!("{lane}-active"));
            assert!(!result.status.success());
            let diagnostic = String::from_utf8_lossy(&result.stderr);
            assert!(
                diagnostic.contains("LONG_WIDTH")
                    && diagnostic.contains("conflicts with <limits.h>"),
                "{diagnostic}"
            );
            assert!(!diagnostic.contains("expected identifier"), "{diagnostic}");
            if case == "control" || case == "escaped" {
                assert_source_line_is_the_only_error(&diagnostic, ".cyt:3:");
                let mut native = c_command(compiler, "c23");
                native.arg("-fsyntax-only").arg(&source);
                let result = command_output(&mut native, &format!("{lane}-c23"));
                assert!(!result.status.success());
                assert_source_line_is_the_only_error(
                    &String::from_utf8_lossy(&result.stderr),
                    ".cyt:3:",
                );
            }
            if case == "normal" {
                assert!(diagnostic.contains("folder/root.cyt:12:"), "{diagnostic}");
                assert!(diagnostic.contains("folder/root.cyt:12:15"), "{diagnostic}");
            }
        }
    }
}

fn assert_source_line_is_the_only_error(diagnostic: &str, source_line: &str) {
    let mut errors = diagnostic.lines().filter_map(|s| s.split_once(": error:"));
    let (position, message) = errors.next().expect("expected a C compiler error");
    assert!(position.contains(source_line), "{diagnostic}");
    assert!(
        message.contains("conflicts with <limits.h>"),
        "{diagnostic}"
    );
    assert!(errors.next().is_none(), "{diagnostic}");
}
