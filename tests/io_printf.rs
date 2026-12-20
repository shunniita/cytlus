use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

fn compile(source: &str) -> (PathBuf, Output) {
    static CASE: AtomicUsize = AtomicUsize::new(0);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("io_printf")
        .join(CASE.fetch_add(1, Ordering::Relaxed).to_string());
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.cyt"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_cytlusc"))
        .current_dir(&dir)
        .arg("main.cyt")
        .output()
        .unwrap();
    (dir, output)
}

// The bars delimit the expected underline in the original, still-escaped source.
fn rejects(marked: &str, message: &str) {
    let (before, rest) = marked.split_once('|').unwrap();
    let (target, after) = rest.split_once('|').unwrap();
    let source = format!("import io;\n{before}{target}{after}\n");
    let line = 2 + before.matches('\n').count();
    let column = before.rsplit('\n').next().unwrap().chars().count() + 1;
    let text = source.lines().nth(line - 1).unwrap();
    let expected = format!(
        "error: {message}\n --> main.cyt:{line}:{column}\n  |\n{line} | {text}\n  | {}{}\n\n",
        " ".repeat(column - 1),
        "^".repeat(target.chars().count())
    );
    let (_, output) = compile(&source);
    assert_eq!(output.status.code(), Some(1), "{source}\n{output:?}");
    assert!(output.stdout.is_empty(), "{source}\n{output:?}");
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        expected,
        "{source}"
    );
}

fn rejects_call(call: &str, message: &str) {
    rejects(
        &format!("fn f(x: i32, b: &mut [u8], fmt: str) {{\n    {call};\n}}"),
        message,
    );
}

#[test]
fn call_shape_and_argument_counts() {
    for (call, message) in [
        (
            r#"io.printf::|<i32>|("ok")"#,
            "`printf` does not accept type arguments",
        ),
        (
            r#"io.sprintf::|<u8>|(&mut b, "ok")"#,
            "`sprintf` does not accept type arguments",
        ),
        ("|io.printf()|", "`printf` requires a format string"),
        ("|io.sprintf(&mut b)|", "`sprintf` requires a format string"),
        ("io.printf(|fmt|)", "format must be a string literal"),
        (
            "io.sprintf(&mut b, |fmt|)",
            "format must be a string literal",
        ),
        (
            r#"|io.printf("%% %d %s", 1)|"#,
            "expected 2 format arguments, found 1",
        ),
        (
            r#"|io.printf("%d")|"#,
            "expected 1 format argument, found 0",
        ),
        (
            r#"|io.sprintf(&mut b, "%%", 1)|"#,
            "expected 0 format arguments, found 1",
        ),
        (
            "let p = |io.printf|",
            "undefined name `printf` in module `io`",
        ),
        (
            "let p = |io.sprintf|",
            "undefined name `sprintf` in module `io`",
        ),
    ] {
        rejects_call(call, message);
    }
}

fn rejects_format(format: &str, message: &str) {
    rejects_call(&format!(r#"io.printf("{format}")"#), message);
}

#[test]
fn malformed_conversions_and_escaped_source_positions() {
    rejects_format(r#"\n\t\"\\%|q|"#, "unknown format conversion `q`");
    rejects_format("end|%|", "incomplete format conversion");
    rejects_format("%|*|d", "dynamic format width is not supported");
    rejects_format("%8.|*|f", "dynamic format precision is not supported");
    for modifier in ["hh", "h", "l", "ll", "j", "z", "t", "L"] {
        rejects_format(
            &format!("%|{modifier}|d"),
            "format length modifiers are not supported",
        );
    }
    for c in "pnaA".chars() {
        rejects_format(
            &format!("%|{c}|"),
            &format!("unsupported format conversion `%{c}`"),
        );
    }
}

#[test]
fn char_conversion_rejects_extra_flags_and_precision_at_their_positions() {
    for flag in ['+', ' ', '#', '0'] {
        rejects_format(
            &format!("%|{flag}|c"),
            &format!("flag `{flag}` is not allowed with `%c`"),
        );
    }
    rejects_format("%|.1|c", "precision is not allowed with `%c`");
    rejects_format("%-5|.|c", "precision is not allowed with `%c`");
    rejects_format(r"\u{3042}%|+|c", "flag `+` is not allowed with `%c`");
    rejects_format(r"\u{3042}%5|.1|c", "precision is not allowed with `%c`");
}

#[test]
fn incompatible_flags_and_field_limits() {
    for (flag, conversions) in [
        ('#', "diusc"),
        ('0', "sc"),
        ('+', "uxXosc"),
        (' ', "uxXosc"),
    ] {
        for c in conversions.chars() {
            rejects_format(
                &format!("%-|{flag}|{c}"),
                &format!("flag `{flag}` is not allowed with `%{c}`"),
            );
        }
    }
    for field in ["-", "8", ".2"] {
        rejects_format(
            &format!("%|{field}|%"),
            "`%%` does not accept flags, width or precision",
        );
    }
    rejects_format("%|4096|d", "format width exceeds 4095");
    rejects_format("%.|4096|f", "format precision exceeds 4095");
}

#[test]
fn mismatched_values_name_the_conversion_and_actual_type() {
    for (conversions, value, expected, found) in [
        ("di", "1u32", "a signed integer", "u32"),
        ("uxXo", "1i16", "an unsigned integer", "i16"),
        ("s", "&b", "a string", "&[u8]"),
        ("c", "1u32", "a character", "u32"),
        ("s", "'a'", "a string", "char"),
        ("d", "'a'", "a signed integer", "char"),
        ("fFeEgG", "true", "a floating-point number", "bool"),
        ("d", "&x", "a signed integer", "&i32"),
    ] {
        for c in conversions.chars() {
            rejects_call(
                &format!(r#"io.printf("%{c}", |{value}|)"#),
                &format!("`%{c}` expects {expected}, found `{found}`"),
            );
        }
    }
    rejects_call(
        r#"io.sprintf(&mut b, "%s%d", "ok", |false|)"#,
        "`%d` expects a signed integer, found `bool`",
    );
}

#[test]
fn format_recovery_reports_one_error_in_slices_and_generic_bodies() {
    for body in [
        r#"fn f(buf: &mut [u8]) { io.sprintf(&mut buf, "%|q|"); }"#,
        r#"fn f(arr: &mut [u8; 5]) { io.sprintf(&mut arr[0..4], "%|q|"); }"#,
        r#"fn f<T>(x: T) { io.printf("%|q|", x); }
fn main() { f(1); f(true); }"#,
    ] {
        rejects(body, "unknown format conversion `q`");
    }
    rejects(
        r#"fn f<T>(x: T) { io.printf("%d", |x|); }
fn main() { f(1); f(2i16); }"#,
        "`%d` expects a signed integer, found `T`",
    );
}

#[test]
fn constant_context_rejects_formatted_output() {
    rejects(
        r#"const N: i32 = io.printf(|"%d"|, 1);"#,
        "expression is not allowed in a constant context",
    );
}

#[test]
fn unsuffixed_integers_outside_the_conversion_range() {
    for (value, message) in [
        (
            "-9223372036854775809",
            "`-9223372036854775809` does not fit in `i64`",
        ),
        (
            "9223372036854775808",
            "`9223372036854775808` does not fit in `i64`",
        ),
    ] {
        rejects_call(&format!(r#"io.printf("%d", |{value}|)"#), message);
    }
    rejects_call(
        r#"io.printf("%u", |18446744073709551616|)"#,
        "numeric literal is out of range for its type",
    );
    for c in "uxXo".chars() {
        rejects_call(
            &format!(r#"io.printf("%{c}", -|1|)"#),
            "unary `-` does not accept `u64`",
        );
    }
}

const PRELUDE: &str = r#"import io;
import std;
fn code(r: std.Result<Unit, io.Error>) -> i32 {
    return match (r) {
        std.Result::Ok(_) => 0,
        std.Result::Err(e) => match (e) {
            io.Error::InvalidUtf8() => 1,
            io.Error::Write() => 2,
            io.Error::Flush() => 3,
        },
    };
}
"#;

const GENERATED: &str = "#include \"generated.c\"\n";

fn run(program: &str, driver: &str, exit: i32, stdout: &[u8], stderr: &[u8]) {
    let (dir, output) = compile(&format!("{PRELUDE}{program}"));
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{program}\n{output:?}"
    );
    fs::write(dir.join("generated.c"), output.stdout).unwrap();
    fs::write(dir.join("driver.c"), driver).unwrap();
    for compiler in ["gcc", "clang"] {
        let build = Command::new(compiler)
            .current_dir(&dir)
            .args([
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Wpedantic",
                "-Werror",
                "driver.c",
                "-o",
                "run.exe",
            ])
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "{compiler} {dir:?}\n{}",
            String::from_utf8_lossy(&build.stderr)
        );
        let result = Command::new(dir.join("run.exe"))
            .current_dir(&dir)
            .output()
            .unwrap();
        assert_eq!(
            (
                result.status.code(),
                result.stdout.as_slice(),
                result.stderr.as_slice()
            ),
            (Some(exit), stdout, stderr),
            "{compiler} {program}\n{result:?}"
        );
    }
}

#[test]
fn printf_writes_characters_as_utf8_with_byte_width_padding() {
    let expected = [
        &b"A|"[..],
        "あ|".as_bytes(),
        "😀|".as_bytes(),
        b"\0|",
        b"x    |",
        b"    y|",
        "  あ|".as_bytes(),
        "あ|".as_bytes(),
        "あ|".as_bytes(),
        b"7z",
    ]
    .concat();
    run(
        r#"
fn main() -> i32 {
    return code(io.printf("%c|%c|%c|%c|%-5c|%5c|%5c|%2c|%-2c|%d%c",
                          'A', 'あ', '😀', '\0', 'x', 'y', 'あ', 'あ', 'あ', 7, 'z'));
}
"#,
        GENERATED,
        0,
        &expected,
        b"",
    );
}

#[test]
fn sprintf_writes_characters_and_leaves_the_buffer_untouched_when_too_small() {
    run(
        r#"
fn main() -> i32 {
    let mut a: [u8; 6] = [9, 9, 9, 9, 9, 9];
    let n = match (io.sprintf(&mut a[0..6], "%c%c%c", 'A', 'あ', '\0')) {
        std.Result::Ok(count) => count,
        std.Result::Err(_) => -1i64,
    };
    if n != 5 || a[0] != 65 || a[1] != 227 || a[2] != 129 || a[3] != 130 || a[4] != 0 || a[5] != 9 {
        return 10;
    }
    let mut b: [u8; 4] = [9, 9, 9, 9];
    let first = match (io.sprintf(&mut b[0..2], "%c", 'あ')) {
        std.Result::Ok(_) => 0,
        std.Result::Err(_) => 1,
    };
    let second = match (io.sprintf(&mut b[0..3], "A%c", '😀')) {
        std.Result::Ok(_) => 0,
        std.Result::Err(_) => 1,
    };
    let third = match (io.sprintf(&mut b[0..3], "%4c", 'x')) {
        std.Result::Ok(_) => 0,
        std.Result::Err(_) => 1,
    };
    if first != 1 || second != 1 || third != 1 {
        return 11;
    }
    if b[0] != 9 || b[1] != 9 || b[2] != 9 || b[3] != 9 {
        return 12;
    }
    return 0;
}
"#,
        GENERATED,
        0,
        b"",
        b"",
    );
}

#[test]
fn unsuffixed_integer_endpoints() {
    run(
        r#"
fn main() -> i32 {
    return code(io.printf("%d %i %u %u", -9223372036854775808, 9223372036854775807,
                          0, 18446744073709551615));
}
"#,
        GENERATED,
        0,
        b"-9223372036854775808 9223372036854775807 0 18446744073709551615",
        b"",
    );
}

#[test]
fn propagated_values_and_narrow_temporaries() {
    run(
        r#"
fn fallible() -> std.Result<i64, io.Error> {
    return std.Result::<i64, io.Error>::Ok(4294967297);
}
fn narrow_i32() -> i32 { return -17; }
fn narrow_f32() -> std.Result<f32, io.Error> {
    return std.Result::<f32, io.Error>::Ok(1.25f32);
}
fn show() -> std.Result<Unit, io.Error> {
    io.printf("%d", fallible()?)?;
    io.printf("|")?;
    return io.printf("%d %f", narrow_i32(), narrow_f32()?);
}
fn main() -> i32 { return code(show()); }
"#,
        GENERATED,
        0,
        b"4294967297|-17 1.250000",
        b"",
    );
}

#[test]
fn compound_expressions_and_casts_in_generic_calls() {
    run(
        r#"
fn show<T>(next: T, c: bool, x: i32) -> std.Result<T, io.Error> {
    io.printf("%d %d %u;", if c { x } else { 0 }, (1 + 2) + x, 255 as u8)?;
    return std.Result::<T, io.Error>::Ok(next);
}
fn both() -> std.Result<Unit, io.Error> {
    let c = show(false, true, -9)?;
    let n = show(42, c, 12)?;
    return io.printf("%d", n);
}
fn main() -> i32 { return code(both()); }
"#,
        GENERATED,
        0,
        b"-9 -6 255;0 15 255;42",
        b"",
    );
}

const TRACE: &str = r#"
#include <stdio.h>
#include "generated.c"
i32 mark(i32 n) { fputc('0' + n, stderr); return n; }
"#;

#[test]
fn arguments_are_evaluated_once_from_left_to_right() {
    run(
        r#"
extern "C" fn mark(n: i32) -> i32;
fn main() -> i32 {
    return code(io.printf("%d:%d:%d", mark(3), mark(1), mark(2)));
}
"#,
        TRACE,
        0,
        b"3:1:2",
        b"312",
    );
}

#[test]
fn sprintf_evaluates_the_subslice_before_its_values() {
    run(
        r#"
extern "C" fn mark(n: i32) -> i32;
fn main() -> i32 {
    let mut arr: [u8; 5] = [9, 9, 9, 9, 9];
    let n = match (io.sprintf(&mut arr[0..4], "%04d", 12)) {
        std.Result::Ok(count) => count,
        std.Result::Err(_) => -1i64,
    };
    if n != 4 || arr[0] != 48 || arr[1] != 48 || arr[2] != 49 || arr[3] != 50 || arr[4] != 9 {
        return 10;
    }
    return match (io.sprintf(&mut arr[mark(0)..mark(4)], "%d%d", mark(3), mark(2))) {
        std.Result::Ok(count) => if count == 2 && arr[0] == 51 && arr[1] == 50 && arr[2] == 49 { 0 } else { 11 },
        std.Result::Err(_) => 12,
    };
}
"#,
        TRACE,
        0,
        b"",
        b"0432",
    );
}

#[test]
fn argument_error_returns_before_output_or_later_arguments() {
    run(
        r#"
extern "C" fn unexpected() -> i32;
fn fail() -> std.Result<i32, io.Error> {
    return std.Result::<i32, io.Error>::Err(io.Error::InvalidUtf8());
}
fn show() -> std.Result<Unit, io.Error> {
    return io.printf("prefix %d %d %d", 7, fail()?, unexpected());
}
fn main() -> i32 { return code(show()); }
"#,
        r#"
#include <stdlib.h>
#include "generated.c"
i32 unexpected(void) { exit(99); }
"#,
        1,
        b"",
        b"",
    );
}

#[test]
fn argument_trap_precedes_any_output() {
    run(
        r#"
#[export] fn probe(index: i32) -> i32 {
    let values: [i32; 1] = [42];
    return code(io.printf("prefix %d %d", 7, values[index]));
}
"#,
        r#"
#include <signal.h>
#include <stdlib.h>
#include <stdio.h>
#include "generated.c"
static void trapped(int sig) { (void)sig; _Exit(43); }
int main(void) {
    if (setvbuf(stdout, NULL, _IONBF, 0) || signal(SIGABRT, trapped) == SIG_ERR) return 44;
    return probe(1);
}
"#,
        43,
        b"",
        b"",
    );
}

#[test]
fn write_failure_propagates_and_runs_cleanups_in_reverse_order() {
    let program = r#"
extern "C" fn record(n: i32);
fn show() -> std.Result<Unit, io.Error> {
    defer record(1);
    errdefer record(2);
    defer record(3);
    errdefer record(4);
    io.printf("body %d", 42)?;
    record(5);
    return std.Result::<Unit, io.Error>::Ok(());
}
fn main() -> i32 { return code(show()); }
"#;
    let control = r#"
#include <stdio.h>
#include "generated.c"
void record(i32 n) { fputc('0' + n, stderr); }
"#;
    run(program, control, 0, b"body 42", b"531");
    let driver = r#"
#include <stdio.h>
#ifdef _WIN32
#include <io.h>
static int fail_write(int fd, const void *p, unsigned int n) {
    (void)fd; (void)p; (void)n; return -1;
}
#define _write fail_write
#else
static size_t fail_write(const void *p, size_t size, size_t n, FILE *stream) {
    (void)p; (void)size; (void)n; (void)stream; return 0;
}
#define fwrite fail_write
#endif
#include "generated.c"
void record(i32 n) { fputc('0' + n, stderr); }
"#;
    run(program, driver, 2, b"", b"4321");
}
