use super::CodeGenerator;
use crate::TargetProfile::{self, Freestanding, Hosted};
use crate::modules::{InMemoryModuleSource, load_provisional_iterators};
use std::process::Command;

fn generate(source: &str, profile: TargetProfile) -> String {
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    let mut pass = load_provisional_iterators("main.cyt", &files, &Default::default(), profile);
    assert!(pass.diagnostics.is_empty(), "{:?}", pass.diagnostics);
    assert!(pass.candidates.is_empty());
    let validated = crate::validated::analyze_loaded(&mut pass.loaded, pass.bundled_std).unwrap();
    CodeGenerator::with_profile(&validated, profile).generate()
}

fn execute(case: &str, source: &str, harness: &str) {
    execute_modes(case, source, harness, &[0]);
}

fn execute_modes(case: &str, source: &str, harness: &str, expected: &[i32]) {
    let root = std::env::var_os("CYTLUS_UNIT_TEST_OUTPUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target"));
    let dir = root.join(format!("str-borrow-{}-{case}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for profile in [Hosted, Freestanding] {
        let code = generate(source, profile);
        let file = dir.join(format!("{profile:?}.c"));
        let exe = file.with_extension("exe");
        std::fs::write(&file, format!("{code}\n#include <stdlib.h>\nvoid cytlus_trap_handler(void) {{ exit(99); }}\n{harness}\n")).unwrap();
        let mut tested = false;
        for cc in ["gcc", "clang"] {
            if !Command::new(cc)
                .arg("--version")
                .output()
                .is_ok_and(|o| o.status.success())
            {
                continue;
            }
            let mut cmd = Command::new(cc);
            if profile == Freestanding {
                cmd.arg("-ffreestanding");
            }
            let built = cmd
                .args([
                    "-std=c11",
                    "-pedantic-errors",
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                    "-O2",
                ])
                .arg(&file)
                .arg("-o")
                .arg(&exe)
                .output()
                .unwrap();
            assert!(
                built.status.success(),
                "{file:?} {}",
                String::from_utf8_lossy(&built.stderr)
            );
            for (mode, &code) in expected.iter().enumerate() {
                let run = Command::new(&exe).arg(mode.to_string()).output().unwrap();
                assert_eq!(
                    run.status.code(),
                    Some(code),
                    "{file:?} {cc} mode {mode}: {}",
                    String::from_utf8_lossy(&run.stderr)
                );
            }
            tested = true;
        }
        assert!(tested);
    }
}

#[test]
fn substring_status_and_utf8_forwarding() {
    execute(
        "branches",
        r#"
import std;
fn check(t: strview, a: i64, b: i64) -> i32 {
    if let part = t[a..b] { return 0; } else reason {
        return match (reason) {
            std.SubstrError::OutOfRange() => 1,
            std.SubstrError::NotBoundary() => 2,
        };
    }
}
fn relay(t: strview) -> i32 {
    if check(t, 0, 5) != 0 || check(t, 5, 5) != 0 { return 1; }
    if check(t, 2, 2) != 2 || check(t, 0, 3) != 2 || check(t, 2, 4) != 2 { return 2; }
    if check(t, 2, 1) != 1 || check(t, 2, 6) != 1 { return 3; }
    if check(t, -9223372036854775808, 4) != 1 || check(t, 2, 9223372036854775807) != 1 { return 4; }
    if let inner = t[1..4] {
        if check(inner, 0, 3) != 0 || check(inner, 1, 1) != 2 || check(inner, 3, 4) != 1 { return 5; }
    } else { return 6; }
    return 0;
}
#[export] fn probe() -> i32 {
    let mut buf: [u8; 7] = [255, 65, 227, 129, 130, 0, 255];
    if let t = strview::from_utf8(&buf[1..6]) {
        if relay(t) != 0 { return 7; }
    } else { return 8; }
    if let bad = strview::from_utf8(&buf) { return 9; } else { buf[0] = 0; }
    if let empty = strview::from_utf8(&buf[7..7]) {
        if check(empty, 0, 0) != 0 { return 10; }
    } else { return 11; }
    let s = "AあB";
    if let text = s[0..5] { return relay(text); } else { return 12; }
}
"#,
        "int main(void) { return probe(); }",
    );
}

#[test]
fn substring_order_propagation_and_cleanup() {
    execute(
        "order",
        r#"
import std;
extern "C" fn mark(n: i32) -> i64;
fn fail() -> std.Result<i64, i32> { mark(6); return std.Result::<i64, i32>::Err(1); }
fn stop() -> std.Result<i32, i32> {
    let s = "abc";
    defer mark(7);
    if let t = s[fail()?..mark(9)] { mark(9); } else { mark(9); }
    return std.Result::<i32, i32>::Ok(0);
}
fn touch(t: strview) { if let part = t[0..3] { mark(5); } else { mark(9); } }
#[export] fn probe() -> i32 {
    let rows: [str; 2] = ["あ", "b"];
    let mut i = 0;
    if let t = rows[i + (mark(1) as i32)][mark(2)..mark(3)] {
        i = 1;
        defer touch(t);
        defer mark(4);
        if let wrong = t[1..1] { return 1; } else {}
    } else { return 2; }
    stop();
    return i - 1;
}
"#,
        r#"
static unsigned trace;
i64 mark(i32 n) { trace = trace * 10 + n; return n == 3 ? 3 : 0; }
int main(void) { return probe() || trace != 1234567; }
"#,
    );
}

#[test]
fn utf8_without_string_literals_or_substrings() {
    let source = r#"
fn read<T>(ok: T, bad: T, bytes: &[u8]) -> T {
    if let t = strview::from_utf8(&bytes) { return ok; } else { return bad; }
}
#[export] fn probe() -> i32 {
    let b: [u8; 1] = [0];
    return read(0, 1, &b);
}
"#;
    let code = generate(source, Freestanding);
    assert!(code.contains("typedef struct cytlus_str "));
    assert!(!code.contains("cytlus_str_sub("));
    assert!(!code.contains("#include <stdio.h>"));
    execute("utf8-only", source, "int main(void) { return probe(); }");
}

#[test]
fn utf8_operands_and_branch_exits() {
    execute(
        "exits",
        r#"
import std;
extern "C" fn mark(n: i32) -> i64;
fn fail() -> std.Result<i64, i32> { mark(7); return std.Result::<i64, i32>::Err(1); }
fn stop() -> std.Result<i32, i32> {
    let b: [u8; 2] = [0, 1];
    defer mark(8);
    if let t = strview::from_utf8(&b[mark(6)..fail()?]) { mark(0); } else { mark(0); }
    return std.Result::<i32, i32>::Ok(0);
}
fn early() -> std.Result<i32, i32> {
    let s = "abc";
    if let t = s[0..2] { defer mark(8); fail()?; } else { mark(0); }
    return std.Result::<i32, i32>::Ok(0);
}
fn ret() -> i32 {
    let s = "";
    if let t = s[0..0] { defer mark(5); return mark(4) as i32; } else { return 1; }
}
#[export] fn probe() -> i32 {
    let mut b: [u8; 2] = [0, 1];
    let mut i = 0;
    while i < 2 {
        i += 1;
        if let t = strview::from_utf8(&b[mark(1)..mark(2)]) {
            defer mark(3);
            if i == 1 { continue; }
            break;
        } else { return 1; }
    }
    if ret() != 0 { return 2; }
    stop();
    early();
    b[0] = 255;
    if let bad = strview::from_utf8(&b) { return 3; } else { defer mark(9); b[0] = 0; }
    return b[0] as i32;
}
"#,
        r#"
static unsigned long long trace;
i64 mark(i32 n) { trace = trace * 10 + n; return n == 2 ? 2 : 0; }
int main(void) { return probe() || trace != 12312345678789ULL; }
"#,
    );
}

#[test]
fn substring_reuses_string_parameters_only_when_reached() {
    let check = "fn check(s: str) { if let t = s[0..0] {} else {} }";
    for profile in [Hosted, Freestanding] {
        let dead = generate(&format!("{check} fn main() {{}}"), profile);
        assert!(!dead.contains("cytlus_str_sub("));
        let live = generate(&format!("{check} fn main() {{ check(\"x\"); }}"), profile);
        assert_eq!(live.matches("static int cytlus_str_sub(cytlus_str cytlus_str_value, i64 cytlus_str_left, i64 cytlus_str_right, cytlus_str *cytlus_str_index)").count(), 1);
    }
}

#[test]
fn borrowed_bytes_lengths_and_c_ranges() {
    execute(
        "bytes",
        r#"
extern "C" fn inspect(b: &[u8], #[length_of(b)] n: i64) -> i32;
extern "C" fn next() -> u64;
fn length(t: strview) -> i64 { return t.len; }
fn byte(t: strview, i: i64) -> u8 { return t[i]; }
fn head(b: &[u8]) -> u8 { return b[0]; }
fn read(t: strview) -> i32 {
    if length(t) != 4 || byte(t, 0) != 227 || t[next()] != 129 || t[2u8] != 130 || t[3] != 0 { return 1; }
    if head(&t.bytes) != 227 || head(&t.bytes[1..3]) != 129 { return 2; }
    if inspect(&t.bytes) != 4 || inspect(&t.bytes[1..3]) != 2 { return 3; }
    if let inner = strview::from_utf8(&t.bytes[0..3]) {
        if inner.len != 3 { return 4; }
    } else { return 5; }
    if let empty = t[t.len..t.len] {
        if empty.len != 0 || inspect(&empty.bytes) != 0 { return 6; }
    } else { return 7; }
    return 0;
}
#[export] fn probe() -> i32 {
    let s = "Aあ\0B";
    if let t = s[1..5] { return read(t); } else { return 8; }
}
"#,
        r#"
static unsigned calls;
u64 next(void) { ++calls; return 1; }
i32 inspect(const u8 *b, i64 n) {
    if (n == 4 && b[0] == 227 && b[1] == 129 && b[2] == 130 && b[3] == 0) return 4;
    if (n == 2 && b[0] == 129 && b[1] == 130) return 2;
    return n == 0 ? 0 : -1;
}
int main(void) { return probe() || calls != 1; }
"#,
    );
}

#[test]
fn borrowed_bytes_trap_before_reading_outside_the_view() {
    execute_modes(
        "index-trap",
        r#"
#[export] fn probe(mode: i32) -> u8 {
    let s = "AあB";
    if let t = s[1..4] {
        if mode == 1 { return t[-1]; }
        if mode == 2 { return t[3u64]; }
        if mode == 3 { return t[18446744073709551615u64]; }
        if let empty = t[0..0] { return empty[0]; } else { return 2; }
    } else { return 1; }
}
"#,
        r#"
#include <signal.h>
static void stopped(int sig) { (void)sig; _Exit(99); }
int main(int argc, char **argv) {
    if (argc != 2 || signal(SIGABRT, stopped) == SIG_ERR) return 4;
    (void)probe(argv[1][0] - '0');
    return 3;
}
"#,
        &[99, 99, 99, 99],
    );
}

#[test]
fn borrowed_bytes_propagating_indices_and_deferred_reads() {
    execute(
        "propagate-bytes",
        r#"
import std;
extern "C" fn record(n: i64);
fn at() -> std.Option<i64> { return std.Option::<i64>::Some(1); }
fn head(b: &[u8]) -> u8 { return b[0]; }
fn read(t: strview) -> std.Option<u8> {
    defer record(t.len);
    if head(&t.bytes[at()?..t.len]) != 129 { return std.Option::<u8>::None(); }
    return std.Option::<u8>::Some(t[at()?]);
}
#[export] fn probe() -> u8 {
    let mut s = "AあB";
    let mut result = 0u8;
    if let t = s[1..4] {
        defer record(t[2] as i64);
        result = std.unwrap_or::<u8>(read(t), 0);
    } else { return 0; }
    s = "";
    return result;
}
"#,
        r#"
static unsigned trace;
void record(i64 n) { trace = trace * 1000 + (unsigned)n; }
int main(void) { return probe() != 129 || trace != 3130; }
"#,
    );
}
