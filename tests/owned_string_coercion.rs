use cytlus::diagnostic::Span;
use cytlus::modules::InMemoryModuleSource;
use cytlus::{CompileInput, TargetProfile, compile_program, compile_with_profile};
use std::{fs, process::Command};

fn compile(source: &str, profile: TargetProfile) -> String {
    compile_with_profile(
        CompileInput {
            source_name: "main.cyt",
            source,
        },
        profile,
    )
    .unwrap()
}

fn directory() -> std::path::PathBuf {
    let root = std::env::var_os("CYTLUS_UNIT_TEST_OUTPUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-output")
        });
    let path = root.join(format!("strview-coercion-{}", std::process::id()));
    fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn direct_strview_preserves_all_bytes_order_and_value_passing() {
    let source = r#"
extern "C" fn inspect(b: &[u8], #[length_of(b)] n: i64) -> bool;
extern "C" fn mark(n: i32);
extern "C" fn trace() -> i32;
fn read(t: strview) -> bool { return inspect(&t.bytes); }
fn empty(t: strview) -> bool { return t.len == 0; }
fn forward(t: strview) -> str { if read(t) { return "A\0é\u{301}😀Z"; } return ""; }
fn relay<T: Eq>(t: strview, other: T, expected: T) -> bool { return other == expected && read(t); }
fn make(n: i32) -> str { mark(n); return "A\0é\u{301}😀Z"; }
fn choose() -> bool { mark(2); return false; }
fn pair(a: strview, b: strview, c: strview) -> bool { return read(a) && read(b) && read(c); }
fn change(s: &mut str, t: strview) -> bool { s = "changed"; return read(t); }
fn change_after(t: strview, s: &mut str) -> bool { s = "changed"; return read(t); }
struct Reader { marker: i32 }
impl Reader { fn read(self: &Self, t: strview) -> bool { return self.marker == 0 && read(t); } }
fn main() -> i32 {
    if !empty("") { return 8; }
    let mut s = "A\0é\u{301}😀Z";
    if !read("A\0é\u{301}😀Z") || !read(s) { return 1; }
    if !pair(make(1), if choose() { make(9) } else { make(3) }, make(4)) { return 2; }
    if trace() != 1234 { return 3; }
    if !relay(s, 1, 1) || !relay::<bool>(s, true, true) { return 4; }
    let reader = Reader { marker: 0 };
    if !reader.read(s) { return 5; }
    if !change(&mut s, s) { return 6; }
    if s != "changed" { return 6; }
    s = "A\0é\u{301}😀Z";
    if !change_after(s, &mut s) { return 7; }
    if s != "changed" { return 7; }
    return 0;
}
"#;
    // The Windows debug CLI also overflows at 128 for ordinary str in the start version.
    // Keep all 128 calls in library C; compare and execute the CLI at its verified depth 32.
    let deep = format!("{}s{}", "forward(".repeat(128), ")".repeat(128));
    let short = format!("{}s{}", "forward(".repeat(32), ")".repeat(32));
    let source = source.replace(
        "    let reader = Reader { marker: 0 };",
        &format!(
            "    if !read({}s{}) {{ return 9; }}\n    let reader = Reader {{ marker: 0 }};",
            "forward(".repeat(128),
            ")".repeat(128),
        ),
    );
    let cli_source = source.replace(&deep, &short);
    let source = source.as_str();
    let harness = r#"
#include <string.h>
#include <stdlib.h>
static int32_t seen;
bool inspect(const uint8_t *b, int64_t n) {
    static const uint8_t expected[] = {65, 0, 0xc3, 0xa9, 0xcc, 0x81, 0xf0, 0x9f, 0x98, 0x80, 90};
    return n == (int64_t)sizeof(expected) && memcmp(b, expected, sizeof(expected)) == 0;
}
void mark(int32_t n) { seen = 10 * seen + n; }
int32_t trace(void) { return seen; }
void cytlus_trap_handler(void) { exit(99); }
"#;
    let root = directory();
    fs::write(root.join("main.cyt"), &cli_source).unwrap();
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let single = compile(source, profile);
        let mut files = InMemoryModuleSource::new();
        files.add_file("main.cyt", source);
        assert_eq!(
            single,
            compile_program("main.cyt", &files, profile).unwrap()
        );
        let mut cli = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
        cli.current_dir(&root);
        if profile == TargetProfile::Freestanding {
            cli.arg("--freestanding");
        }
        let output = cli.arg("main.cyt").output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stderr.is_empty());
        fs::write(root.join(format!("{profile:?}-cli.c")), &output.stdout).unwrap();
        fs::write(root.join(format!("{profile:?}-library.c")), &single).unwrap();
        let cli_expected = compile(&cli_source, profile);
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            format!("{cli_expected}\n")
        );
        for (route, code) in [("library128", single), ("cli32", cli_expected)] {
            let path = root.join(format!("{profile:?}-{route}.c"));
            fs::write(&path, format!("{code}\n{harness}")).unwrap();
            for cc in ["gcc", "clang"] {
                let exe = root.join(format!("{profile:?}-{route}-{cc}.exe"));
                let mut cmd = Command::new(cc);
                if profile == TargetProfile::Freestanding {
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
                    .arg(&path)
                    .arg("-o")
                    .arg(&exe)
                    .output()
                    .unwrap();
                fs::write(exe.with_extension("build.stdout"), &built.stdout).unwrap();
                fs::write(exe.with_extension("build.stderr"), &built.stderr).unwrap();
                fs::write(
                    exe.with_extension("build.exit"),
                    built.status.code().unwrap().to_string(),
                )
                .unwrap();
                assert!(
                    built.status.success(),
                    "{path:?} {cc}: {}",
                    String::from_utf8_lossy(&built.stderr)
                );
                let run = Command::new(&exe).output().unwrap();
                fs::write(exe.with_extension("run.stdout"), &run.stdout).unwrap();
                fs::write(exe.with_extension("run.stderr"), &run.stderr).unwrap();
                fs::write(
                    exe.with_extension("run.exit"),
                    run.status.code().unwrap().to_string(),
                )
                .unwrap();
                assert_eq!(run.status.code(), Some(0), "{path:?} {cc}: {run:?}");
                assert!(run.stdout.is_empty() && run.stderr.is_empty(), "{run:?}");
            }
        }
    }
}

#[test]
fn direct_strview_needs_no_conversion_c_and_infers_str() {
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let source = "fn read(t: strview) -> i64 { return t.len; } fn main() -> i32 { return read(\"\") as i32; }";
        assert_eq!(
            compile(source, profile),
            compile(&source.replace("t: strview", "t: str"), profile)
        );
        compile(
            r#"fn id<T>(x: T) -> T { return x; } fn f<T>(x: strview, y: T) -> T { return y; }
fn main() -> i32 { let s: str = id("x"); let t: str = id(s); let u: str = f("", t); return u.len as i32 - 1; }"#,
            profile,
        );
    }
}

#[test]
fn direct_strview_keeps_escape_and_reverse_conversion_rejections() {
    let prefix = "fn id<T>(x: T) {} fn take(x: str) {} ";
    for (body, marker, message) in [
        (
            "fn read(t: strview) { let x = t; } fn main() { read(\"a\"); }",
            "t;",
            "a borrowed string cannot be stored or used as a value",
        ),
        (
            "fn read(t: strview) -> str { return t; } fn main() { read(\"a\"); }",
            "t;",
            "a borrowed string cannot be stored or used as a value",
        ),
        (
            "fn read(t: strview) { id(t); } fn main() { read(\"a\"); }",
            "t);",
            "a borrowed string cannot be stored or used as a value",
        ),
        (
            "fn read(t: strview) { take(t); } fn main() { read(\"a\"); }",
            "t);",
            "a borrowed string cannot be stored or used as a value",
        ),
        (
            "fn read(t: strview) { let s = t as str; } fn main() { read(\"a\"); }",
            "t as",
            "a borrowed string cannot be stored or used as a value",
        ),
    ] {
        let source = format!("{prefix}{body}");
        let start = source.find(marker).unwrap();
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let error = compile_with_profile(
                CompileInput {
                    source_name: "main.cyt",
                    source: &source,
                },
                profile,
            )
            .unwrap_err();
            let actual: Vec<_> = error
                .diagnostics
                .iter()
                .map(|d| (d.message.as_str(), d.span))
                .collect();
            assert_eq!(actual, [(message, Span::new(start, start + 1))], "{source}");
        }
    }
}

#[test]
fn direct_strview_keeps_full_expression_mutable_call_conflicts() {
    let source = "fn read(t: strview, n: i32) {} fn change(s: &mut str) -> i32 { return 0; } fn main() { let mut s = \"a\"; read(s, change(&mut s)); }";
    let start = source.find("s, change").unwrap();
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let error = compile_with_profile(
            CompileInput {
                source_name: "main.cyt",
                source,
            },
            profile,
        )
        .unwrap_err();
        let actual: Vec<_> = error
            .diagnostics
            .iter()
            .map(|d| (d.message.as_str(), d.span))
            .collect();
        assert_eq!(
            actual,
            [(
                "place overlaps a mutable reference call in the same full expression",
                Span::new(start, start + 1)
            )]
        );
    }
}

#[test]
fn direct_strview_rejects_reference_arguments_and_explicit_view_type_arguments() {
    for (source, marker, width, message) in [
        (
            "fn read(t: strview) {} fn main() { let s = \"a\"; read(&s); }",
            "&s",
            1,
            "references are only allowed as call arguments",
        ),
        (
            "fn id<T>(x: T) {} fn main() { id::<strview>(\"a\"); }",
            "strview",
            7,
            "`strview` is only allowed as a function parameter type",
        ),
    ] {
        let start = source.find(marker).unwrap();
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let error = compile_with_profile(
                CompileInput {
                    source_name: "main.cyt",
                    source,
                },
                profile,
            )
            .unwrap_err();
            let actual: Vec<_> = error
                .diagnostics
                .iter()
                .map(|d| (d.message.as_str(), d.span))
                .collect();
            assert_eq!(
                actual,
                [(message, Span::new(start, start + width))],
                "{source}"
            );
        }
    }
}

#[test]
fn direct_strview_returned_values_work_in_single_argument_call_chains() {
    let document = include_str!("../docs/LANGUAGE_SPEC.md").replace("\r\n", "\n");
    let example = document
        .split_once("<!-- str-example: direct -->\n```cytlus\n")
        .unwrap()
        .1
        .split_once("```")
        .unwrap()
        .0;
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        compile(example, profile);
        compile(
            "fn read(t: strview) -> i64 { return t.len; } fn make() -> str { return \"x\"; } fn wrap(n: i64) -> str { return \"y\"; } fn main() -> i32 { return read(wrap(read(make()))) as i32 - 1; }",
            profile,
        );
    }
}
