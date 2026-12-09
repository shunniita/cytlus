use super::saturating_helper;
use crate::types::{IntWidth, SaturatingOp, SaturatingPlan};
use std::fmt::Write;
use std::path::Path;
use std::process::Command;

fn c_literal(value: i128, signed: bool) -> String {
    if value < 0 {
        format!("(-INT64_C({}) - 1)", -value - 1)
    } else if signed {
        format!("INT64_C({value})")
    } else {
        format!("UINT64_C({value})")
    }
}

fn mathematical_cases(width: IntWidth, signed: bool) -> (String, usize) {
    let bits = width.bits();
    let max = (1i128 << (bits - u32::from(signed))) - 1;
    let min = if signed { -(1i128 << (bits - 1)) } else { 0 };
    let operands: Vec<i128> = if bits == 8 {
        (min..=max).collect()
    } else if signed {
        vec![min, min + 1, -2, -1, 0, 1, 2, max - 1, max]
    } else {
        vec![0, 1, 2, max / 2, max / 2 + 1, max - 2, max - 1, max]
    };
    let mut rows = String::new();
    for &left in &operands {
        for &right in &operands {
            let values = [
                left,
                right,
                (left + right).clamp(min, max),
                (left - right).clamp(min, max),
            ];
            let values = values.map(|value| c_literal(value, signed));
            writeln!(rows, "    {{{}}},", values.join(", ")).unwrap();
        }
    }
    (rows, operands.len() * operands.len())
}

fn harness() -> (String, usize) {
    let mut c = String::from("#include <stdint.h>\n#include <stddef.h>\n#include <stdio.h>\n");
    let mut main = String::from("int main(void) {\n");
    let mut checks = 0;
    for width in [IntWidth::W8, IntWidth::W16, IntWidth::W32, IntWidth::W64] {
        for signed in [true, false] {
            let bits = width.bits();
            let ty = format!("{}{bits}", if signed { 'i' } else { 'u' });
            writeln!(
                c,
                "typedef {}int{bits}_t {ty};",
                if signed { "" } else { "u" }
            )
            .unwrap();
            for (op, name) in [(SaturatingOp::Add, "add"), (SaturatingOp::Sub, "sub")] {
                let plan = SaturatingPlan { op, width, signed };
                writeln!(
                    c,
                    "{}",
                    saturating_helper(
                        &plan,
                        &format!("check_{name}_{ty}"),
                        "first_value",
                        "second_value"
                    )
                )
                .unwrap();
            }
            let (rows, count) = mathematical_cases(width, signed);
            writeln!(
                c,
                "static const struct {{ {ty} left, right, add, sub; }} cases_{ty}[] = {{\n{rows}}};"
            )
            .unwrap();
            writeln!(main, "    for (size_t row = 0; row < sizeof(cases_{ty}) / sizeof(cases_{ty}[0]); ++row) {{").unwrap();
            for op in ["add", "sub"] {
                writeln!(main, "        if (check_{op}_{ty}(cases_{ty}[row].left, cases_{ty}[row].right) != cases_{ty}[row].{op}) {{ fprintf(stderr, \"{ty} {op} row %zu\\n\", row); return 1; }}").unwrap();
            }
            main.push_str("    }\n");
            checks += count * 2;
        }
    }
    writeln!(
        main,
        "    puts(\"passed {checks} mathematical comparisons\");\n    return 0;\n}}"
    )
    .unwrap();
    c.push_str(&main);
    (c, checks)
}

fn run_logged(command: &mut Command, directory: &Path, name: &str) -> String {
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
    assert!(output.status.success(), "{log}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn helpers_match_mathematics_in_both_c_compilers() {
    let directory =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-logs/saturating-task-1.1");
    std::fs::create_dir_all(&directory).unwrap();
    let source = directory.join("helpers.c");
    let (c, checks) = harness();
    std::fs::write(&source, c).unwrap();
    for compiler in ["gcc", "clang"] {
        run_logged(
            Command::new(compiler).arg("--version"),
            &directory,
            &format!("{compiler}-version"),
        );
        for optimization in ["-O0", "-O2"] {
            let lane = format!("{compiler}{}", optimization);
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
                    .arg("-o")
                    .arg(&executable),
                &directory,
                &format!("{lane}-compile"),
            );
            let stdout = run_logged(
                &mut Command::new(&executable),
                &directory,
                &format!("{lane}-run"),
            );
            assert_eq!(
                stdout.trim(),
                format!("passed {checks} mathematical comparisons")
            );
        }
    }
}
