use cytlus::{CompileInput, compile};
use std::path::Path;
use std::process::Command;

#[path = "saturating/constants.rs"]
mod constant_tests;

fn emit(source: &str) -> String {
    compile(CompileInput {
        source_name: "saturating.cyt",
        source,
    })
    .unwrap_or_else(|failure| panic!("{source}: {:?}", failure.diagnostics))
}

#[test]
fn fixed_width_and_pending_operands_use_their_final_integer_type() {
    for ty in ["i8", "u8", "i16", "u16", "i32", "u32", "i64", "u64"] {
        let c = emit(&format!(
            "#[export] fn f(x: {ty}) -> {ty} {{ return saturating_sub(saturating_add(x, 1), 2); }}"
        ));
        for op in ["add", "sub"] {
            assert_eq!(
                c.matches(&format!("static inline {ty} cytlus_saturating_{op}_{ty}("))
                    .count(),
                1,
                "{c}"
            );
        }
        let c = emit(&format!(
            "#[export] fn f() -> {ty} {{ let x = saturating_add(saturating_sub(1, 2), 3) + 4{ty}; return x; }}"
        ));
        assert!(
            c.contains(&format!("static inline {ty} cytlus_saturating_add_{ty}(")),
            "{c}"
        );
    }
    let c = emit("#[export] fn f() -> i32 { let x = saturating_add(1, 2); return x; }");
    assert!(
        c.contains("static inline i32 cytlus_saturating_add_i32("),
        "{c}"
    );
}

#[test]
fn invalid_calls_preserve_integer_and_name_diagnostics() {
    for (expression, message, fragment) in [
        (
            "saturating_add(true, 1)",
            "`saturating_add` does not accept `bool`",
            "true",
        ),
        (
            "saturating_sub(1, 2.0)",
            "`saturating_sub` does not accept `f64`",
            "2.0",
        ),
        (
            "saturating_add(1i32, 2u8)",
            "expected `i32`, found `u8`",
            "2u8",
        ),
        (
            "saturating_add(1)",
            "`saturating_add` takes 2 argument(s) but 1 were supplied",
            "saturating_add",
        ),
        (
            "saturating_sub(1, 2, 3)",
            "`saturating_sub` takes 2 argument(s) but 3 were supplied",
            "saturating_sub",
        ),
        (
            "saturating_add::<i32>(1, 2)",
            "built-in operations do not accept explicit type arguments",
            "<i32>",
        ),
        (
            "saturating_add",
            "undefined variable `saturating_add`",
            "saturating_add",
        ),
        (
            "saturating_sub",
            "undefined variable `saturating_sub`",
            "saturating_sub",
        ),
        (
            "saturating_mul(1, 2)",
            "undefined function `saturating_mul`",
            "saturating_mul",
        ),
    ] {
        let source = format!("fn f() -> i32 {{ return {expression}; }}");
        let failure = compile(CompileInput {
            source_name: "bad.cyt",
            source: &source,
        })
        .unwrap_err();
        assert_eq!(
            failure.diagnostics.len(),
            1,
            "{source}: {:?}",
            failure.diagnostics
        );
        let diagnostic = &failure.diagnostics[0];
        assert_eq!(diagnostic.message, message, "{source}");
        let start = source.find(fragment).unwrap();
        assert_eq!(
            diagnostic.span,
            cytlus::diagnostic::Span::new(start, start + fragment.len()),
            "{source}"
        );
    }
    for source in [
        "fn f() -> u8 { return saturating_add(256, 1); }",
        "fn f() -> u8 { let x = saturating_sub(256, 1) + 2u8; return x; }",
        "fn f() -> i32 { let saturating_add = 1; return saturating_add(1, 2); }",
        "fn saturating_add() -> i32 { return 1; } fn f() -> i32 { return saturating_add(); }",
    ] {
        assert!(
            compile(CompileInput {
                source_name: "bad.cyt",
                source
            })
            .is_err(),
            "{source}"
        );
    }
}

#[test]
fn constants_functions_and_array_lengths_accept_saturating_calls() {
    for source in [
        "const X: i32 = saturating_add(1, 2);",
        "const X: u8 = saturating_sub(1, 2);",
        "const fn f() -> i32 { return saturating_add(1, 2); }",
        "fn f(x: [i32; saturating_add(1, 2)]) {}",
    ] {
        emit(source);
    }
}

#[test]
fn helpers_share_names_safely_and_follow_instantiated_body_reachability() {
    let c = emit(
        "fn cytlus_saturating_add_i32() -> i32 { return 1; } fn cytlus_saturating_lhs() -> i32 { return 2; } #[export] fn f(x: i32) -> i32 { return saturating_add(saturating_add(x, cytlus_saturating_lhs()), cytlus_saturating_add_i32()); }",
    );
    assert_eq!(
        c.lines()
            .filter(|line| line.starts_with("static inline i32 cytlus_saturating_add_i32_"))
            .count(),
        1,
        "{c}"
    );
    assert!(
        !c.contains("static inline i32 cytlus_saturating_add_i32("),
        "{c}"
    );
    let c = emit(
        "fn f<T>(x: T) -> i32 { return saturating_add(1, 2); } fn main() -> i32 { let a = f::<u8>(100u8); let b = f::<i16>(2i16); if a == 3 && b == 3 { return 0; } return 1; }",
    );
    assert_eq!(
        c.matches("static inline i32 cytlus_saturating_add_i32(")
            .count(),
        1,
        "{c}"
    );
    let mut modules = cytlus::modules::InMemoryModuleSource::new();
    modules.add_file(
        "main.cyt",
        "import ops; fn main() -> i32 { return ops.used(); }",
    );
    modules.add_file("ops.cyt", "pub fn used() -> i32 { return saturating_add(1, 2); } fn unused(x: i64) -> i64 { return saturating_sub(x, 1); }");
    let c = cytlus::compile_program("main.cyt", &modules, cytlus::TargetProfile::Hosted).unwrap();
    assert!(c.contains("cytlus_saturating_add_i32"), "{c}");
    assert!(!c.contains("cytlus_saturating_sub_i64"), "{c}");
}

fn run_logged(command: &mut Command, directory: &Path, name: &str, expected: i32) -> Vec<u8> {
    let output = command
        .output()
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
    let log = format!(
        "command: {command:?}\nexit: {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::write(directory.join(format!("{name}.log")), &log).unwrap();
    assert_eq!(output.status.code(), Some(expected), "{log}");
    output.stdout
}

fn execute_c(c: &str, name: &str, expected: i32) {
    let directory =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-logs/saturating-task-1.2");
    std::fs::create_dir_all(&directory).unwrap();
    let source = directory.join(format!("{name}.c"));
    std::fs::write(&source, c).unwrap();
    let effects = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/saturating/effects.c");
    for compiler in ["gcc", "clang"] {
        for optimization in ["-O0", "-O2"] {
            let lane = format!("{name}-{compiler}{optimization}");
            let executable = directory.join(format!("{lane}{}", std::env::consts::EXE_SUFFIX));
            run_logged(
                Command::new(compiler)
                    .args([
                        "-std=c11",
                        optimization,
                        "-Wall",
                        "-Wextra",
                        "-Werror",
                        "-pedantic-errors",
                    ])
                    .arg(&source)
                    .arg(&effects)
                    .arg("-o")
                    .arg(&executable),
                &directory,
                &format!("{lane}-compile"),
                0,
            );
            run_logged(
                &mut Command::new(&executable),
                &directory,
                &format!("{lane}-run"),
                expected,
            );
        }
    }
}

#[test]
fn generated_c_preserves_argument_effects_short_circuit_and_early_returns() {
    execute_c(&emit(include_str!("saturating/runtime.cyt")), "effects", 0);
    for (name, expression, trace) in [
        (
            "left-trap",
            "saturating_add(2147483647 + tick(1, 1), tick(2, 1))",
            1,
        ),
        (
            "right-trap",
            "saturating_sub(tick(1, 0), 2147483647 + tick(2, 1))",
            12,
        ),
    ] {
        let source = format!(
            "extern \"C\" fn tick(code: i32, value: i32) -> i32; extern \"C\" fn install_trap(expected: i32); fn main() -> i32 {{ install_trap({trace}); let x = {expression}; return x; }}"
        );
        execute_c(&emit(&source), name, 43);
    }
}

#[test]
fn saturation_updates_mutably_borrowed_slice_elements() {
    let source = r#"
const COUNT: i32 = saturating_sub(4, 1);

fn adjust(samples: &mut [i8], step: i8) {
    for i in 0..samples.len {
        samples[i] = saturating_add(samples[i], step);
    }
}

fn main() -> i32 {
    let mut samples: [i8; COUNT] = [120, 0, -125];
    adjust(&mut samples, 10);
    if samples[0] != 127i8 || samples[1] != 10i8 || samples[2] != -115i8 { return 1; }
    adjust(&mut samples, -20);
    if samples[0] != 107i8 || samples[1] != -10i8 || samples[2] != -128i8 { return 2; }
    return 0;
}
"#;
    execute_c(&emit(source), "mutable-slice", 0);
}

#[test]
fn lighting_and_sensor_examples_run_through_single_module_and_cli_entries() {
    let source = "fn main() -> i32 { if saturating_add(250u8, 10) != 255u8 { return 1; } if saturating_sub(3u8, 7) != 0u8 { return 2; } if saturating_add(-125i8, -10) != -128i8 { return 3; } if saturating_sub(124i8, -10) != 127i8 { return 4; } return 0; }";
    execute_c(&emit(source), "single", 0);
    let mut modules = cytlus::modules::InMemoryModuleSource::new();
    modules.add_file(
        "main.cyt",
        "import examples; fn main() -> i32 { return examples.check(); }",
    );
    modules.add_file(
        "examples.cyt",
        source.replace("fn main()", "pub fn check()"),
    );
    let c = cytlus::compile_program("main.cyt", &modules, cytlus::TargetProfile::Hosted).unwrap();
    execute_c(&c, "modules", 0);
    let directory =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-logs/saturating-task-1.2");
    let source_path = directory.join("cli.cyt");
    std::fs::write(&source_path, source).unwrap();
    let c = run_logged(
        Command::new(env!("CARGO_BIN_EXE_cytlusc")).arg(&source_path),
        &directory,
        "cli-generate",
        0,
    );
    execute_c(std::str::from_utf8(&c).unwrap(), "cli", 0);
}

#[test]
fn qualified_names_do_not_alias_unqualified_builtins() {
    let mut modules = cytlus::modules::InMemoryModuleSource::new();
    modules.add_file(
        "main.cyt",
        "import other; fn main() -> i32 { return other.saturating_add(1, 2); }",
    );
    modules.add_file("other.cyt", "pub fn value() -> i32 { return 1; }");
    let failure =
        cytlus::compile_program("main.cyt", &modules, cytlus::TargetProfile::Hosted).unwrap_err();
    assert_eq!(failure.diagnostics.len(), 1);
    assert_eq!(
        failure.diagnostics[0].message,
        "undefined function `saturating_add`"
    );
}
