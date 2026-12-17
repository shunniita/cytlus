use cytlus::modules::InMemoryModuleSource;
use cytlus::{TargetProfile, compile_program};

fn generated(body: &str) -> String {
    let mut files = InMemoryModuleSource::new();
    files.add_file(
        "main.cyt",
        format!("import io; fn main() {{ let mut b: [u8; 2] = [49,0]; {body} }}"),
    );
    compile_program("main.cyt", &files, TargetProfile::Hosted)
        .unwrap_or_else(|e| panic!("{:?}", e.diagnostics))
}

#[test]
fn input_leaves_include_only_needed_runtime() {
    for (body, included, excluded) in [
        (
            "io.read(&mut b);",
            vec!["read_byte", "read"],
            vec!["peek_byte", "read_line", "parse_digits", "write_bytes"],
        ),
        (
            "io.read_line(&mut b);",
            vec!["read_byte", "peek_byte", "read_line"],
            vec!["parse_digits", "write_bytes"],
        ),
        (
            "io.parse_i8(&b);",
            vec!["parse_digits", "parse_signed"],
            vec!["read_byte", "parse_unsigned", "write_bytes"],
        ),
        (
            "io.parse_u64(&b);",
            vec!["parse_digits", "parse_unsigned"],
            vec!["read_byte", "parse_signed", "write_bytes"],
        ),
    ] {
        let c = generated(body);
        for name in included {
            assert!(
                c.contains(&format!("static int cytlus_io_{name}(")),
                "{name}"
            );
        }
        for name in excluded {
            assert!(
                !c.contains(&format!("static int cytlus_io_{name}(")),
                "{name}"
            );
        }
        assert!(!c.contains("_isatty"));
        assert!(!c.contains("malloc("));
    }
}

#[test]
fn input_bounds_and_result_payloads_are_derived_from_types() {
    for ty in ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64"] {
        let c = generated(&format!("io.parse_{ty}(&b);"));
        assert!(c.contains(&format!("({ty})value")), "{ty}");
    }
    assert!(generated("io.parse_i64(&b);").contains("INT64_MIN, INT64_C(9223372036854775807)"));
    assert!(generated("io.parse_u64(&b);").contains("UINT64_C(18446744073709551615)"));
    assert!(!generated("io.read(&mut b);").contains("case 8: return"));
    let c = generated("io.read(&mut b); io.read_line(&mut b);");
    for case in [
        "case 0: return",
        "case 5: return",
        "case 6: return",
        "case 8: return",
        "default: return",
    ] {
        assert!(c.contains(case));
    }
}

#[test]
fn input_runtime_names_and_windows_crt_names_do_not_collide() {
    let mut files = InMemoryModuleSource::new();
    let mut source = String::from("import io; fn read() {} fn close() {} ");
    for suffix in ["eof", "fd", "buf", "pos", "len", "fill"] {
        source.push_str(&format!("fn cytlus_io_stdin_{suffix}() {{}} "));
    }
    source
        .push_str("fn main() { let mut b: [u8; 1] = [0]; io.read_line(&mut b); read(); close(); }");
    files.add_file("main.cyt", source);
    let c = compile_program("main.cyt", &files, TargetProfile::Hosted).unwrap();
    assert!(!c.contains("void read(void)"));
    assert!(!c.contains("void close(void)"));
    assert!(c.contains("static int cytlus_io_stdin_eof_"));
    files.add_file(
        "main.cyt",
        "import io; #[export] fn read() { let mut b: [u8; 1] = [0]; io.read(&mut b); }",
    );
    let errors = compile_program("main.cyt", &files, TargetProfile::Hosted).unwrap_err();
    assert!(errors.diagnostics.iter().any(|e| {
        e.message
            .contains("fixed C name `read` conflicts with a Windows CRT header name")
    }));
}

#[test]
fn single_input_leaves_compile_without_unused_static_warnings_and_execute() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = std::path::PathBuf::from(home)
        .join("AI-Temp/work")
        .join(format!("io-input-leaves-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    for (call, expected, input) in [
        ("read", 3, &b"ab\n"[..]),
        ("read_line", 2, &b"ab\n"[..]),
        ("parse_i8", 49, &b""[..]),
        ("parse_u64", 49, &b""[..]),
    ] {
        let read = matches!(call, "read" | "read_line");
        let body = if read {
            format!(
                "let mut b: [u8; 4] = [0,0,0,0]; return match (io.{call}(&mut b)) {{ std.Result::Ok(v) => match (v) {{ std.Option::Some(n) => n as i32, std.Option::None() => 99 }}, std.Result::Err(_) => 98 }};"
            )
        } else {
            format!(
                "let b: [u8; 2] = [52,57]; return match (io.{call}(&b)) {{ std.Result::Ok(n) => n as i32, std.Result::Err(_) => 98 }};"
            )
        };
        let mut files = InMemoryModuleSource::new();
        files.add_file(
            "main.cyt",
            format!("import io; fn main() -> i32 {{ {body} }}"),
        );
        let c = compile_program("main.cyt", &files, TargetProfile::Hosted).unwrap();
        let source = directory.join(format!("{call}.c"));
        let exe = directory.join(format!("{call}.exe"));
        std::fs::write(&source, c).unwrap();
        let build = Command::new("gcc")
            .args([
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Wpedantic",
                "-Wunused",
                "-Werror",
            ])
            .arg(&source)
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        assert!(
            build.status.success() && build.stderr.is_empty(),
            "{call}: {:?}",
            build
        );
        let mut child = Command::new(&exe)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input).unwrap();
        let result = child.wait_with_output().unwrap();
        assert_eq!(result.status.code(), Some(expected), "{call}: {result:?}");
        assert!(result.stdout.is_empty() && result.stderr.is_empty());
    }
    std::fs::remove_dir_all(directory).unwrap();
}
