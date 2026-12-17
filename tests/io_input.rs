use cytlus::diagnostic::render_in;
use cytlus::modules::InMemoryModuleSource;
use cytlus::{TargetProfile, compile_program, compile_program_with_header};

fn compile(
    source: &str,
    local: Option<&str>,
    profile: TargetProfile,
) -> Result<String, Vec<String>> {
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    if let Some(module) = local {
        files.add_file("io.cyt", module);
    }
    let render = |failure: cytlus::ProgramFailure| {
        failure
            .diagnostics
            .iter()
            .map(|d| render_in(&failure.sources, d))
            .collect::<Vec<_>>()
    };
    let plain = compile_program("main.cyt", &files, profile).map_err(render);
    let with_header = compile_program_with_header("main.cyt", &files, profile)
        .map(|output| output.c)
        .map_err(render);
    assert_eq!(plain, with_header);
    plain
}

#[test]
fn mutable_arrays_and_partial_slices_work_with_try_and_let_else() {
    let source = r#"import io;
fn read_both() -> std.Result<std.Option<i64>, io.ReadError> {
    let mut buf: [u8; 4] = [0, 0, 0, 0];
    let first = io.read(&mut buf)?;
    let std.Option::Some(_) = first else { return io.read_line(&mut buf); };
    let _ = io.read_line(&mut buf[1..3])?;
    return io.read(&mut buf[0..2]);
}
fn parse(buf: &[u8]) -> std.Result<i64, io.ParseIntError> {
    let n = io.parse_i32(&buf)?;
    return std.Result::<i64, io.ParseIntError>::Ok(n as i64);
}
fn main() -> i32 {
    read_both();
    let a: [u8; 1] = [55];
    parse(&a);
    return match (io.print(1)) {
        std.Result::Ok(_) => 0,
        std.Result::Err(io.Error::InvalidUtf8()) => 1,
        std.Result::Err(io.Error::Write()) => 2,
        std.Result::Err(io.Error::Flush()) => 3,
    };
}
"#;
    compile(source, None, TargetProfile::Hosted).unwrap();
}

#[test]
fn readonly_slice_cannot_be_a_destination() {
    for name in ["read", "read_line"] {
        let source = format!("import io;\nfn f(b: &[u8]) {{ io.{name}(&b); }}");
        let errors = compile(&source, None, TargetProfile::Hosted).unwrap_err();
        assert_eq!(
            errors,
            [format!(
                "error: reference argument access does not match the parameter\n --> main.cyt:2:{}\n  |\n2 | fn f(b: &[u8]) {{ io.{name}(&b); }}\n  | {}^^",
                22 + name.len(),
                " ".repeat(21 + name.len())
            )]
        );
    }
}

#[test]
fn eof_is_not_an_integer_and_read_errors_are_not_output_errors() {
    let source =
        "import io;\nfn f(b: &mut [u8]) -> std.Result<i64, io.Error> { return io.read(&mut b); }";
    assert_eq!(
        compile(source, None, TargetProfile::Hosted).unwrap_err(),
        [
            "error: expected `std.Result<i64, io.Error>`, found `std.Result<std.Option<i64>, io.ReadError>`\n --> main.cyt:2:58\n  |\n2 | fn f(b: &mut [u8]) -> std.Result<i64, io.Error> { return io.read(&mut b); }\n  |                                                          ^^^^^^^^^^^^^^^"
        ]
    );
}

#[test]
fn integer_parsers_preserve_the_requested_width() {
    let source = "import io;\nfn f(b: &[u8]) -> std.Result<u64, io.ParseIntError> { return io.parse_u8(&b); }";
    assert_eq!(
        compile(source, None, TargetProfile::Hosted).unwrap_err(),
        [
            "error: expected `std.Result<u64, io.ParseIntError>`, found `std.Result<u8, io.ParseIntError>`\n --> main.cyt:2:62\n  |\n2 | fn f(b: &[u8]) -> std.Result<u64, io.ParseIntError> { return io.parse_u8(&b); }\n  |                                                              ^^^^^^^^^^^^^^^"
        ]
    );
}

#[test]
fn freestanding_has_no_bundled_input() {
    let source = "import io;\nfn f(b: &mut [u8]) { io.read(&mut b); }";
    assert_eq!(
        compile(source, None, TargetProfile::Freestanding).unwrap_err(),
        [
            "error: module file `io.cyt` was not found\n --> main.cyt:1:8\n  |\n1 | import io;\n  |        ^^"
        ]
    );
}

#[test]
fn local_io_does_not_acquire_input_declarations() {
    let local = Some("pub fn read() -> i32 { return 42; }");
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let code = compile(
            "import io;\nfn main() -> i32 { return io.read(); }",
            local,
            profile,
        )
        .unwrap();
        assert!(!code.contains("cytlus_io_read_byte"));
        let source = "import io;\nfn f(b: &mut [u8]) { io.read_line(&mut b); }";
        assert_eq!(
            compile(source, local, profile).unwrap_err(),
            [
                "error: undefined function `read_line`\n --> main.cyt:2:25\n  |\n2 | fn f(b: &mut [u8]) { io.read_line(&mut b); }\n  |                         ^^^^^^^^^",
                "error: a slice parameter can only be borrowed as a slice argument\n --> main.cyt:2:35\n  |\n2 | fn f(b: &mut [u8]) { io.read_line(&mut b); }\n  |                                   ^"
            ]
        );
    }
}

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
    #[cfg(windows)]
    let root =
        std::path::PathBuf::from(std::env::var_os("USERPROFILE").unwrap()).join("AI-Temp/work");
    #[cfg(not(windows))]
    let root = std::env::temp_dir();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = root.join(format!("io-input-leaves-{}-{stamp}", std::process::id()));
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
