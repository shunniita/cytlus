use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CHAR_POSITION: &str = "C integer type `c_char` can only be used at the C boundary and in local variables; convert with `as`";
const INT_POSITION: &str = "C integer type `c_int` can only be used at the C boundary and in local variables; convert with `as`";
const GENERIC: &str = "struct Marker<T> { value: T }\n";
const ARRAY: &str = "let ch = 65 as c_char; let mut frame: [c_char; 2] = [ch, ch];";

fn compile(name: &str, source: &str, freestanding: bool) -> Output {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("c-buffers-and-strings");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.cyt"));
    fs::write(&path, source).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
    if freestanding {
        command.arg("--freestanding");
    }
    command.arg(path).output().unwrap()
}

fn compile_gcc(name: &str, source: &str, driver: &str) -> PathBuf {
    let output = compile(name, source, true);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr),
    );
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("c-buffers-and-strings")
        .join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("generated.c"), output.stdout).unwrap();
    fs::write(dir.join("driver.c"), driver).unwrap();
    let built = Command::new("gcc")
        .current_dir(&dir)
        .args([
            "-std=c11",
            "-pedantic-errors",
            "generated.c",
            "driver.c",
            "-o",
            "check.exe",
        ])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr),
    );
    dir.join("check.exe")
}

#[test]
fn string_byte_view_evaluates_indices_and_bounds_once() {
    let source = r#"
import std;
extern "C" fn next_byte_index() -> i64;
fn len(bytes: &[u8]) -> i64 { return bytes.len; }
fn at() -> std.Option<i64> { return std.Option::<i64>::Some(0); }
#[export] fn ordinary_index() -> i64 {
    let strings: [str; 2] = ["A", "BC"];
    return len(&strings[next_byte_index()].bytes);
}
fn propagating_index() -> std.Option<i64> {
    let strings: [str; 2] = ["A", "BC"];
    return std.Option::<i64>::Some(len(&strings[at()? + next_byte_index()].bytes));
}
#[export] fn after_propagation() -> i64 {
    return std.unwrap_or::<i64>(propagating_index(), -1);
}
"#;
    for freestanding in [false, true] {
        let output = compile("byte-view-index-once", source, freestanding);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr),
        );
        let code = String::from_utf8(output.stdout).unwrap();
        let definition = code.find(" cytlus_str_bytes(").unwrap();
        let descriptor = code.find("} cytlus_slice_0;").unwrap();
        assert!(descriptor < definition, "{code}");
        assert_eq!(code.matches("cytlus_str_bytes(").count(), 3, "{code}");
        assert_eq!(code.matches("next_byte_index(").count(), 3, "{code}");
        assert_eq!(code.matches("cytlus_index_i64(").count(), 3, "{code}");
    }
}

#[test]
fn string_byte_view_helper_emission_follows_retained_whole_views() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("c-buffers-and-strings");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("byte_view_library.cyt"),
        "fn len(bytes: &[u8]) -> i64 { return bytes.len; }\n\
         pub fn whole(text: str) -> i64 { return len(&text.bytes); }",
    )
    .unwrap();
    let source = r#"
import byte_view_library;
fn len(bytes: &[u8]) -> i64 { return bytes.len; }
#[export] fn kept() -> i64 { let text = "text"; return len(&text.bytes[0..1]); }
"#;
    let used = format!(
        "{source}\n#[export] fn force_whole_view() -> i64 {{ return byte_view_library.whole(\"Hi\"); }}"
    );
    for (suffix, source, expected) in [("range", source, 0), ("whole", used.as_str(), 2)] {
        let output = compile(&format!("byte-view-kept-{suffix}"), source, true);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr),
        );
        let code = String::from_utf8(output.stdout).unwrap();
        assert_eq!(
            code.matches("cytlus_str_bytes(").count(),
            expected,
            "{code}"
        );
    }
}

#[test]
fn string_byte_view_runs_through_gcc_and_traps_outside_the_range() {
    let source = r#"
import std;
extern "C" fn next_byte_index() -> i64;
fn first(bytes: &[u8]) -> u8 { return bytes[0]; }
fn at() -> std.Option<i64> { return std.Option::<i64>::Some(0); }
fn propagated_range() -> std.Option<u8> {
    let strings: [str; 2] = ["AB", "CD"];
    return std.Option::<u8>::Some(first(&strings[at()? + next_byte_index()].bytes[1..2]));
}
#[export] fn exercise(mode: i32) -> u8 {
    let text = "AB";
    if mode == 0 { return first(&text.bytes); }
    if mode == 1 { return first(&text.bytes[1..2]); }
    if mode == 2 { return std.unwrap_or::<u8>(propagated_range(), 0); }
    return first(&text.bytes[0..3]);
}
"#;
    let driver = r#"
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
extern uint8_t exercise(int32_t mode);
static int calls;
int64_t next_byte_index(void) { calls += 1; return 1; }
void cytlus_trap_handler(void) { puts("CYTLUS_TRAP_HANDLER"); exit(42); }
int main(int argc, char **argv) {
    if (argc > 1) { return exercise(3); }
    if (exercise(0) != 65 || exercise(1) != 66 || exercise(2) != 68) { return 1; }
    return calls == 1 ? 0 : 2;
}
"#;
    let exe = compile_gcc("byte-view-execution", source, driver);
    for (args, code, stdout) in [
        (&[][..], 0, ""),
        (&["trap"][..], 42, "CYTLUS_TRAP_HANDLER\n"),
    ] {
        let run = Command::new(&exe).args(args).output().unwrap();
        assert_eq!(run.status.code(), Some(code), "{args:?}: {run:?}");
        assert!(run.stderr.is_empty(), "{run:?}");
        assert_eq!(
            String::from_utf8(run.stdout).unwrap().replace("\r\n", "\n"),
            stdout
        );
    }
}

fn reject(name: &str, source: &str, expected: &[&str]) {
    for (suffix, header) in [("ordinary", ""), ("generic", GENERIC)] {
        let source = format!("{header}{source}");
        let output = compile(&format!("{name}-{suffix}"), &source, true);
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(1), "{source}\n{stderr}");
        assert!(output.stdout.is_empty(), "{source}\n{stderr}");
        let messages: Vec<_> = stderr
            .lines()
            .filter_map(|line| line.strip_prefix("error: "))
            .collect();
        assert_eq!(messages, expected, "{source}\n{stderr}");
    }
}

#[test]
fn external_buffer_prototypes_and_thunks_follow_the_c_declaration_order() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("c-buffers-and-strings");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("extern_buffer_library.cyt"),
        r#"
extern "C" fn describe_merged(label: str);
pub fn again(text: str) { describe_merged(text); }
"#,
    )
    .unwrap();
    let source = r#"
import extern_buffer_library;
extern "C" fn process(#[length_of(input)] count: size_t, input: &[u8], flag: i32, text: str, out: &mut [c_char], #[length_of(out)] written: i64);
extern "C" fn unused(text: str);
extern "C" fn describe(describe: str);
extern "C" fn describe_merged(text: str);
extern "C" fn unchanged(value: i32) -> i32;
#[export] fn exercise() -> i32 {
    let input: [u8; 1] = [1];
    let mut out: [c_char; 2] = [0 as c_char, 0 as c_char];
    process(&input, 7, "text", &mut out);
    describe("text");
    describe_merged("text");
    extern_buffer_library.again("other");
    return unchanged(1);
}
"#;
    let output = compile("extern-buffer-prototypes", source, true);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr),
    );
    let code = String::from_utf8(output.stdout).unwrap();
    for text in [
        "extern void process(size_t count, const u8 *input, i32 flag, const char *text, char *out, i64 written);",
        "extern void unused(const char *text);",
        "extern void describe(const char *describe);",
        "extern i32 unchanged(i32 value);",
        "return unchanged(1);",
        "static inline void cytlus_extern_process(",
        "process((size_t)input.",
        "(const char *)text.cytlus_bytes",
        "describe((const char *)cytlus_extern_argument.cytlus_bytes);",
    ] {
        assert!(code.contains(text), "{text}:\n{code}");
    }
    assert_eq!(code.matches("cytlus_extern_process(").count(), 2, "{code}");
    assert_eq!(
        code.matches("extern void describe_merged(").count(),
        1,
        "{code}"
    );
    assert_eq!(
        code.matches("cytlus_extern_describe_merged(").count(),
        3,
        "{code}"
    );
    assert!(!code.contains("cytlus_extern_unused("), "{code}");
    assert!(!code.contains("cytlus_extern_unchanged("), "{code}");
}

#[test]
fn external_buffer_length_type_is_included_even_when_the_rest_of_the_program_uses_no_c_integers() {
    let source = r#"
extern "C" fn measure(data: &[u8], #[length_of(data)] count: size_t) -> i32;
#[export] fn exercise() -> i32 {
    let data: [u8; 1] = [1];
    return measure(&data);
}
"#;
    let output = compile("extern-buffer-header", source, true);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let code = String::from_utf8(output.stdout).unwrap();
    assert!(code.contains("#include <stddef.h>"), "{code}");
    assert!(code.contains("#include <limits.h>"), "{code}");
    assert!(
        code.contains("extern i32 measure(const u8 *data, size_t count);"),
        "{code}"
    );
}

#[test]
fn external_buffer_thunk_preserves_nullable_opaque_results() {
    let source = r#"
import std;
extern "C" type Handle;
extern "C" fn find(data: &[u8], #[length_of(data)] count: i64) -> std.Option<Handle>;
extern "C" fn dispose(handle: Handle);
fn found(handle: Handle) -> i32 { dispose(handle); return 1; }
#[export] fn exercise() -> i32 {
    let data: [u8; 1] = [1];
    return match (find(&data)) {
        std.Option::Some(handle) => found(handle),
        std.Option::None() => 0,
    };
}
"#;
    let output = compile("extern-buffer-nullable", source, true);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let code = String::from_utf8(output.stdout).unwrap();
    assert!(
        code.contains("extern struct Handle * find(const u8 *data, i64 count);"),
        "{code}"
    );
    assert!(
        code.contains("static inline struct Handle * cytlus_extern_find("),
        "{code}"
    );
    assert!(
        code.lines()
            .any(|line| line.contains("cytlus_nullable_opaque_")
                && line.contains("(cytlus_extern_find(")),
        "{code}"
    );
}

#[test]
fn external_argument_checks_wrap_each_generated_value_once() {
    let source = r#"
import std;
extern "C" fn consume_text(text: str, x: i32);
extern "C" fn consume_short(bytes: &[u8], #[length_of(bytes)] n: i8, x: i32);
extern "C" fn consume_wide(bytes: &[u8], #[length_of(bytes)] n: i64, x: i32);
extern "C" fn effect() -> i32;
struct Packet { text: str }
fn make() -> Packet { return Packet { text: "packet" }; }
fn option() -> std.Option<str> { return std.Option::<str>::Some("option"); }
fn checked() -> std.Option<i32> {
    let text = "bound";
    consume_text(text, effect());
    consume_text("literal", effect());
    consume_text(make().text, effect());
    consume_text(option()?, effect());
    let bytes: [u8; 2] = [1, 2];
    consume_short(&bytes[0..1], effect());
    consume_wide(&bytes, effect());
    return std.Option::<i32>::Some(0);
}
#[export] fn exercise() -> i32 { return std.unwrap_or::<i32>(checked(), -1); }
"#;
    let output = compile("extern-argument-checks-once", source, true);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let code = String::from_utf8(output.stdout).unwrap();
    assert_eq!(code.matches("cytlus_str_c_string(").count(), 5, "{code}");
    assert_eq!(
        code.matches("cytlus_length_slice_0_i8(").count(),
        2,
        "{code}"
    );
    assert!(!code.contains("cytlus_length_slice_0_i64"), "{code}");
    assert!(!code.contains("strlen("), "{code}");
    assert!(!code.contains("memchr("), "{code}");
}

#[test]
fn external_argument_checks_trap_before_later_arguments() {
    let source = r#"
import std;
extern "C" fn mark(value: i32) -> i32;
extern "C" fn observe_text(first: i32, text: str, last: i32) -> i32;
extern "C" fn observe_len(first: i32, bytes: &[u8], #[length_of(bytes)] n: i8, last: i32) -> i32;
fn later() -> std.Option<i32> { return std.Option::<i32>::Some(mark(2)); }
fn propagate() -> std.Option<i32> {
    return std.Option::<i32>::Some(observe_text(mark(1), "a\0b", later()?));
}
#[export] fn exercise(mode: i32) -> i32 {
    if mode == 1 { return observe_text(mark(1), "a\0b", mark(2)); }
    if mode == 2 { return std.unwrap_or::<i32>(propagate(), -1); }
    let bytes: [u8; 128] = [ARRAY_VALUES];
    if mode == 3 { return observe_len(mark(1), &bytes, mark(2)); }
    return observe_len(mark(1), &bytes[0..127], mark(2));
}
"#
    .replace("ARRAY_VALUES", &format!("{}0", "0, ".repeat(127)));
    let driver = r#"
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
extern int32_t exercise(int32_t mode);
int32_t mark(int32_t value) { printf("arg %d\n", (int)value); return value; }
int32_t observe_text(int32_t first, const char *text, int32_t last) {
    puts("called text");
    return 99;
}
int32_t observe_len(int32_t first, const uint8_t *bytes, int8_t n, int32_t last) {
    printf("length %d\n", (int)n);
    return n == 127 && first == 1 && last == 2 ? 0 : 99;
}
void cytlus_trap_handler(void) { puts("CYTLUS_TRAP_HANDLER"); exit(42); }
int main(int argc, char **argv) {
    return argc == 2 ? exercise((int32_t)(argv[1][0] - '0')) : 99;
}
"#;
    let exe = compile_gcc("extern-argument-trap", &source, driver);
    for (mode, code, stdout) in [
        ("1", 42, "arg 1\nCYTLUS_TRAP_HANDLER\n"),
        ("2", 42, "arg 1\nCYTLUS_TRAP_HANDLER\n"),
        ("3", 42, "arg 1\nCYTLUS_TRAP_HANDLER\n"),
        ("4", 0, "arg 1\narg 2\nlength 127\n"),
    ] {
        let run = Command::new(&exe).arg(mode).output().unwrap();
        assert_eq!(run.status.code(), Some(code), "{mode}: {run:?}");
        assert!(run.stderr.is_empty(), "{mode}: {run:?}");
        assert_eq!(
            String::from_utf8(run.stdout).unwrap().replace("\r\n", "\n"),
            stdout
        );
    }
}

#[test]
fn c_char_arrays_and_slices_pass_through_ordinary_and_generic_declarations() {
    let ordinary = r#"
extern "C" fn load() -> c_char;
extern "C" fn inspect(value: &c_char);
extern "C" fn replace(value: &mut c_char);

struct Reader {}
impl Reader {
    fn read(reader: &Self, input: &[c_char]) -> u8 {
        return input[0] as u8;
    }
    fn replace(reader: &Self, output: &mut [c_char], input: &[c_char]) {
        output[0] = input[0];
    }
}

fn copy_first(input: &[c_char], output: &mut [c_char]) {
    output[0] = input[0];
}

#[export] fn exercise() -> u8 {
    let ch = load();
    let source: [[c_char; 2]; 2] = [[ch, ch], [ch, ch]];
    let copy = source;
    let mut target: [c_char; 2] = [ch, ch];
    copy_first(&copy[0], &mut target);
    inspect(&target[0]);
    replace(&mut target[1]);
    let reader = Reader {};
    reader.replace(&mut target, &copy[1]);
    return reader.read(&target);
}
"#;
    let generic = r#"
extern "C" fn load() -> c_char;
fn copy_first<T>(input: &[c_char], output: &mut [c_char], marker: T) {
    output[0] = input[0];
}

#[export] fn exercise() -> u8 {
    let ch = load();
    let source: [c_char; 2] = [ch, ch];
    let mut target: [c_char; 2] = [ch, ch];
    copy_first::<i32>(&source, &mut target, 0);
    return target[0] as u8;
}
"#;
    for (name, source) in [("allowed-ordinary", ordinary), ("allowed-generic", generic)] {
        for freestanding in [false, true] {
            let output = compile(name, source, freestanding);
            let stderr = String::from_utf8(output.stderr).unwrap();
            assert_eq!(output.status.code(), Some(0), "{name}\n{stderr}");
            assert!(stderr.is_empty(), "{name}\n{stderr}");
            let code = String::from_utf8(output.stdout).unwrap();
            assert_eq!(
                code.matches("cytlus_cast_c_char_to_u8(").count(),
                2,
                "{code}"
            );
        }
    }
}

#[test]
fn c_char_array_annotation_and_element_type_rules() {
    reject(
        "missing-annotation",
        "fn f() { let ch = 65 as c_char; let _array = [ch, ch]; }",
        &[CHAR_POSITION, CHAR_POSITION],
    );
    reject(
        "c-int-array",
        "fn f() { let _array: [c_int; 2] = 0; }",
        &[INT_POSITION],
    );
    reject(
        "c-int-slice",
        "fn f(input: &mut [c_int]) {}",
        &[INT_POSITION],
    );
    for (name, source) in [
        ("array-parameter", "fn f(frame: [c_char; 2]) {}"),
        ("array-return", "fn f() -> [c_char; 2] { return 0; }"),
        ("array-reference", "fn f(frame: &[c_char; 2]) {}"),
        ("struct-field", "struct Packet { frame: [c_char; 2] }"),
        ("enum-payload", "enum Packet { Frame([c_char; 2]) }"),
        (
            "tuple-element",
            "fn f() { let _pair: ([c_char; 2], i32) = 0; }",
        ),
        (
            "closure-parameter",
            "fn f() { let _read = fn(frame: [c_char; 2]) -> i32 { return 0; }; }",
        ),
    ] {
        reject(name, source, &[CHAR_POSITION]);
    }
    reject(
        "constant",
        "const FRAME: [c_char; 2] = [1, 2];",
        &["constant type must be a concrete integer or bool"],
    );
    reject(
        "type-argument",
        &format!(
            "fn id<T>(value: T) -> T {{ return value; }} fn f() {{ {ARRAY} id::<c_char>(frame[0]); }}"
        ),
        &[CHAR_POSITION],
    );
    reject(
        "nested-type-argument",
        &format!("fn f() {{ {ARRAY} let _some = std.Option::<[c_char; 2]>::Some(frame); }}"),
        &[CHAR_POSITION],
    );
    reject(
        "closure-capture",
        &format!("fn f() {{ {ARRAY} let _read = fn() -> u8 {{ return frame[0] as u8; }}; }}"),
        &[CHAR_POSITION],
    );
}

#[test]
fn c_char_array_element_operators_and_inspection_are_rejected() {
    for (name, operation, operator) in [
        ("add", "let _result = frame[0] + frame[1];", "+"),
        ("equals", "let _result = frame[0] == frame[1];", "=="),
        ("negate", "let _result = -frame[0];", "-"),
        ("add-assign", "frame[0] += frame[1];", "+="),
    ] {
        let message = format!(
            "C integer type `c_char` does not support `{operator}`; convert to a fixed-width integer with `as` first"
        );
        reject(
            name,
            &format!("fn f() {{ {ARRAY} {operation} }}"),
            &[&message],
        );
    }
    reject(
        "match-array",
        &format!("fn f() {{ {ARRAY} match (frame) {{ _ => {{}} }} }}"),
        &[
            "`match` cannot inspect C integer type `c_char`; convert to a fixed-width integer with `as` first",
        ],
    );
    reject(
        "iterate-array",
        &format!("fn f() {{ {ARRAY} for ch in frame {{ let _value = ch as u8; }} }}"),
        &[CHAR_POSITION],
    );
}

#[test]
fn c_char_slices_in_the_same_call_cannot_overlap_a_mutable_borrow() {
    reject(
        "overlap",
        &format!(
            "fn take(out: &mut [c_char], input: &[c_char]) {{}} fn f() {{ {ARRAY} take(&mut frame, &frame[0..1]); }}"
        ),
        &["overlapping reference arguments are not allowed when either is mutable"],
    );
}

#[test]
fn byte_literals_emit_the_same_c_as_u8_literals() {
    let source = r#"
const FIRST: u8 = b'A';
#[export] fn category() -> i32 {
    let code = b'K';
    return match (code) { b'A' => FIRST as i32, b'B'..=b'Z' => 2, _ => 0 };
}
"#;
    let numeric = source
        .replace("b'A'", "65u8")
        .replace("b'B'", "66u8")
        .replace("b'K'", "75u8")
        .replace("b'Z'", "90u8");
    for freestanding in [false, true] {
        let byte_c = compile("byte-literal", source, freestanding);
        let num_c = compile("byte-literal-numeric", &numeric, freestanding);
        for output in [&byte_c, &num_c] {
            assert_eq!(output.status.code(), Some(0), "{output:?}");
            assert!(output.stderr.is_empty(), "{output:?}");
        }
        assert_eq!(byte_c.stdout, num_c.stdout);
    }
    reject(
        "byte-literal-mismatched-type",
        "fn f() { let _x: i32 = b'A'; }",
        &["expected `i32`, found `u8`"],
    );
}

#[test]
fn string_byte_views_report_concrete_misuses_before_normal_argument_errors() {
    let shared = r#"fn take(data: &[u8]) {} fn probe() { let mut s = "text"; "#;
    for (name, tail, message) in [
        (
            "bytes-as-value",
            "s.bytes; }",
            "borrow the bytes of a `str` as `&s.bytes`",
        ),
        (
            "range-as-value",
            "s.bytes[0..1]; }",
            "borrow the bytes of a `str` as `&s.bytes`",
        ),
        (
            "one-byte",
            "s.bytes[0]; }",
            "index the `str` directly with `s[i]` to read one byte",
        ),
        (
            "borrow-one-byte",
            "take(&s.bytes[0]); }",
            "index the `str` directly with `s[i]` to read one byte",
        ),
        (
            "mutable-shared-dest",
            "take(&mut s.bytes); }",
            "the bytes of a `str` cannot be modified",
        ),
        (
            "mutable-range",
            "take(&mut s.bytes[0..1]); }",
            "the bytes of a `str` cannot be modified",
        ),
        (
            "temporary",
            r#"take(&"text".bytes); }"#,
            "bind the `str` to a variable before borrowing its bytes",
        ),
        (
            "negative-endpoint",
            "take(&s.bytes[-1..1]); }",
            "subslice endpoint `-1` cannot be negative",
        ),
        (
            "reverse-range",
            "take(&s.bytes[2..1]); }",
            "subslice start `2` exceeds end `1`",
        ),
        (
            "not-an-argument",
            "let _p = &s.bytes; }",
            "references are only allowed as call arguments",
        ),
    ] {
        reject(name, &format!("{shared}{tail}"), &[message]);
    }
    reject(
        "mutable-view",
        r#"fn take(data: &mut [u8]) {} fn probe() { let mut s = "text"; take(&mut s.bytes); }"#,
        &["the bytes of a `str` cannot be modified"],
    );
    reject(
        "shared-to-mutable",
        r#"fn take(data: &mut [u8]) {} fn probe() { let mut s = "text"; take(&s.bytes); }"#,
        &["reference argument access does not match the parameter"],
    );
    reject(
        "call-result",
        r#"fn take(data: &[u8]) {} fn text() -> str { return "text"; } fn probe() { take(&text().bytes); }"#,
        &["bind the `str` to a variable before borrowing its bytes"],
    );
    reject(
        "str-constant",
        r#"const S: str = "text"; fn take(data: &[u8]) {} fn probe() { take(&S.bytes); }"#,
        &["constant type must be a concrete integer or bool"],
    );
    reject(
        "wrong-element",
        r#"fn take(data: &[i8]) {} fn probe() { let s = "text"; take(&s.bytes); }"#,
        &["expected `&[i8]`, found `&[u8]`"],
    );
    reject(
        "overlapping-str-view",
        r#"fn take(data: &[u8], owner: &mut str) {} fn probe() { let mut s = "text"; take(&s.bytes, &mut s); }"#,
        &["overlapping reference arguments are not allowed when either is mutable"],
    );
}

#[test]
fn ordinary_array_fields_named_bytes_still_borrow_as_arrays() {
    let source = r#"
struct Packet { bytes: [u8; 2] }
fn read(data: &[u8]) -> u8 { return data[0]; }
#[export] fn probe(i: i32) -> u8 {
    let p = Packet { bytes: [1, 2] };
    let packets: [Packet; 2] = [p, p];
    read(&p.bytes);
    return read(&packets[i].bytes);
}
"#;
    for (suffix, prefix) in [("ordinary", ""), ("generic", GENERIC)] {
        let source = format!("{prefix}{source}");
        let output = compile(&format!("field-bytes-{suffix}"), &source, true);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert!(output.stderr.is_empty(), "{output:?}");
    }
}

#[test]
fn a_field_named_bytes_keeps_the_existing_errors_outside_a_slice_parameter() {
    reject(
        "bytes-field-range-to-reference",
        "struct S { bytes: [u8; 2] } fn take(x: &u8) {} fn f(p: S) { take(&p.bytes[0..1]); }",
        &[
            "reference argument requires a place",
            "subslice ranges are only allowed in slice arguments",
        ],
    );
    reject(
        "unknown-bytes-field-to-value",
        "fn take(x: i32) {} fn f() { take(&missing.bytes); }",
        &["reference argument cannot be passed to a value parameter"],
    );
}
