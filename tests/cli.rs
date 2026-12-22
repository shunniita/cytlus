//! CLI の契約（標準出力・標準エラー出力・終了コード）を検証します。
//!
//! ライブラリ単体テストでは終了コードと出力先の振り分けを覆えないため、
//! `CARGO_BIN_EXE_cytlusc` で実際にバイナリを起動します。

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

fn run(source: &str, stem: &str) -> Output {
    let path = source_path(stem);
    fs::write(&path, source).expect("failed to write the test source");

    Command::new(env!("CARGO_BIN_EXE_cytlusc"))
        .arg(&path)
        .output()
        .expect("failed to run cytlusc")
}

fn source_path(stem: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{}.cyt", stem))
}

fn header_case(stem: &str, source: &str) -> PathBuf {
    let root = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    fs::create_dir_all(root).unwrap();
    let pid = std::process::id();
    let mut attempt = 0;
    let dir = loop {
        let path = root.join(format!("{stem}_{pid}_{attempt}"));
        match fs::create_dir(&path) {
            Ok(()) => break path,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => attempt += 1,
            Err(e) => panic!("cannot create {}: {e}", path.display()),
        }
    };
    fs::write(dir.join("root.cyt"), source).unwrap();
    dir
}

#[test]
fn header_cases_never_reuse_existing_directories() {
    let first = header_case("cli_header_repeat", "first");
    let second = header_case("cli_header_repeat", "second");
    assert_ne!(first, second);
    assert_eq!(fs::read(first.join("root.cyt")).unwrap(), b"first");
    assert_eq!(fs::read(second.join("root.cyt")).unwrap(), b"second");
}

fn header_command(dir: &std::path::Path, freestanding: bool) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
    if freestanding {
        command.arg("--freestanding");
    }
    command.arg(dir.join("root.cyt"));
    command
}

const HEADER_SOURCE: &str = "#[export] fn answer() -> i32 { return 42; }";

#[test]
fn emit_header_preserves_c_in_both_profiles_and_replaces_complete_files() {
    let dir = header_case("cli_header_valid", HEADER_SOURCE);
    let mut previous_header = None;
    for freestanding in [false, true] {
        let legacy = header_command(&dir, freestanding).output().unwrap();
        assert!(legacy.status.success(), "{:?}", legacy.stderr);
        for name in ["first.h", "別の出力.h"] {
            let path = dir.join(name);
            fs::write(&path, b"old header").unwrap();
            let out = header_command(&dir, freestanding)
                .arg("--emit-header")
                .arg(&path)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(0), "{:?}", out.stderr);
            assert!(out.stderr.is_empty());
            assert_eq!(out.stdout, legacy.stdout);
            let header = fs::read(&path).unwrap();
            let text = std::str::from_utf8(&header).unwrap();
            assert!(text.contains("int32_t answer(void);"), "{text}");
            assert!(text.ends_with("#endif\n"));
            if let Some(previous) = &previous_header {
                assert_eq!(&header, previous);
            }
            previous_header = Some(header);
        }
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
}

#[test]
fn emit_header_without_exports_has_a_guard_and_no_private_declarations() {
    let dir = header_case("cli_header_empty", "fn hidden() -> i32 { return 3; }");
    let path = dir.join("empty.h");
    let out = header_command(&dir, false)
        .arg("--emit-header")
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{:?}", out.stderr);
    let header = fs::read_to_string(&path).unwrap();
    assert!(header.starts_with("#ifndef CYTLUS_EH_"));
    assert!(header.ends_with("#endif\n"));
    assert!(!header.contains("hidden"));
}

#[test]
fn emit_header_rejects_malformed_arguments_without_creating_files() {
    let dir = header_case("cli_header_arguments", HEADER_SOURCE);
    let source = dir.join("root.cyt").into_os_string();
    let path = dir.join("invalid.h").into_os_string();
    let flag = std::ffi::OsString::from("--emit-header");
    let free = std::ffi::OsString::from("--freestanding");
    let cases = [
        vec![source.clone(), flag.clone()],
        vec![flag.clone(), path.clone()],
        vec![
            source.clone(),
            flag.clone(),
            path.clone(),
            flag.clone(),
            path.clone(),
        ],
        vec![flag.clone(), path.clone(), source.clone()],
        vec![source.clone(), path.clone(), flag.clone()],
        vec![source.clone(), flag.clone(), "".into()],
        vec!["".into(), flag.clone(), path.clone()],
        vec![source.clone(), flag.clone(), free.clone()],
        vec![source.clone(), flag.clone(), flag.clone()],
        vec![free.clone(), source.clone(), flag.clone()],
        vec![free.clone(), source.clone(), flag.clone(), "".into()],
        vec![
            free.clone(),
            source.clone(),
            flag.clone(),
            path.clone(),
            "extra".into(),
        ],
        vec![source.clone(), flag.clone(), path.clone(), free.clone()],
        vec![free.clone(), free, flag.clone(), path],
    ];
    for args in cases {
        let out = Command::new(env!("CARGO_BIN_EXE_cytlusc"))
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "args: {args:?}");
        assert!(out.stdout.is_empty(), "args: {args:?}");
        assert!(
            String::from_utf8_lossy(&out.stderr).starts_with("Usage:"),
            "args: {args:?}, {:?}",
            out.stderr
        );
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }
}

#[test]
fn emit_header_invalid_source_preserves_destinations_and_exact_diagnostics() {
    let dir = header_case("cli_header_invalid", "fn main() -> i32 { return unknown; }");
    for freestanding in [false, true] {
        let legacy = header_command(&dir, freestanding).output().unwrap();
        assert_eq!(legacy.status.code(), Some(1));
        for existing in [false, true] {
            let path = dir.join(format!("invalid-{freestanding}-{existing}.h"));
            if existing {
                fs::write(&path, b"keep existing header").unwrap();
            }
            let out = header_command(&dir, freestanding)
                .arg("--emit-header")
                .arg(&path)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), legacy.status.code());
            assert_eq!(out.stderr, legacy.stderr);
            assert!(out.stdout.is_empty());
            if existing {
                assert_eq!(fs::read(&path).unwrap(), b"keep existing header");
            } else {
                assert!(!path.exists());
            }
        }
    }
}

#[test]
fn emit_header_protects_root_and_successfully_read_modules_through_relative_aliases() {
    let root = "import helper; #[export] fn answer() -> i32 { return helper.value(); }";
    let helper = "pub fn value() -> i32 { return 42; }";
    let dir = header_case("cli_header_collision", root);
    fs::write(dir.join("helper.cyt"), helper).unwrap();
    fs::create_dir(dir.join("sub")).unwrap();
    for name in ["root.cyt", "helper.cyt"] {
        for path in [dir.join(name), dir.join("sub").join("..").join(name)] {
            let out = header_command(&dir, false)
                .arg("--emit-header")
                .arg(&path)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(1));
            assert!(out.stdout.is_empty());
            let diagnostic = String::from_utf8_lossy(&out.stderr);
            assert!(diagnostic.contains("input"), "{diagnostic}");
            assert!(
                diagnostic.contains(&path.display().to_string()),
                "{diagnostic}"
            );
            assert_eq!(fs::read_to_string(dir.join("root.cyt")).unwrap(), root);
            assert_eq!(fs::read_to_string(dir.join("helper.cyt")).unwrap(), helper);
        }
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
}

#[test]
fn emit_header_io_failures_preserve_existing_data_and_remove_temporary_files() {
    let dir = header_case("cli_header_io", HEADER_SOURCE);
    let blocked = dir.join("blocked");
    fs::create_dir(&blocked).unwrap();
    fs::write(blocked.join("keep"), b"existing directory contents").unwrap();
    let not_dir = dir.join("not-dir");
    fs::write(&not_dir, b"existing file").unwrap();
    for path in [
        dir.join("missing").join("out.h"),
        not_dir.join("out.h"),
        blocked.clone(),
    ] {
        let out = header_command(&dir, false)
            .arg("--emit-header")
            .arg(&path)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains(&path.display().to_string()));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
        assert_eq!(fs::read(&not_dir).unwrap(), b"existing file");
        assert_eq!(
            fs::read(blocked.join("keep")).unwrap(),
            b"existing directory contents"
        );
    }
}

#[test]
fn emit_header_finishes_publication_before_reporting_unwritable_stdout() {
    let dir = header_case("cli_header_stdout", HEADER_SOURCE);
    let expected_path = dir.join("expected.h");
    let expected = header_command(&dir, false)
        .arg("--emit-header")
        .arg(&expected_path)
        .output()
        .unwrap();
    assert!(expected.status.success());
    let path = dir.join("actual.h");
    let out = header_command(&dir, false)
        .arg("--emit-header")
        .arg(&path)
        .stdout(fs::File::open(dir.join("root.cyt")).unwrap())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out.stderr).starts_with("Error writing generated C to stdout:")
    );
    assert_eq!(fs::read(path).unwrap(), fs::read(expected_path).unwrap());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
}

#[test]
fn emit_header_tracks_only_disk_inputs_when_bundled_std_is_loaded() {
    let dir = header_case(
        "cli_header_unread",
        "#[export] fn answer() -> i32 { return match (checked_add(41, 1)) { std.Option::Some(value) => value, std.Option::None() => 0 }; }",
    );
    let path = dir.join("unread.cyt");
    fs::write(&path, b"this disk source is never loaded").unwrap();
    let out = header_command(&dir, false)
        .arg("--emit-header")
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{:?}", out.stderr);
    assert!(
        fs::read_to_string(&path)
            .unwrap()
            .contains("int32_t answer(void);")
    );
}

#[cfg(windows)]
#[test]
fn emit_header_replace_failure_preserves_existing_file_and_cleans_temporary_file() {
    let dir = header_case("cli_header_readonly", HEADER_SOURCE);
    let path = dir.join("readonly.h");
    fs::write(&path, b"keep old header").unwrap();
    let original = fs::metadata(&path).unwrap().permissions();
    let mut readonly = original.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&path, readonly).unwrap();
    let out = header_command(&dir, false)
        .arg("--emit-header")
        .arg(&path)
        .output()
        .unwrap();
    fs::set_permissions(&path, original).unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains(&path.display().to_string()));
    assert_eq!(fs::read(&path).unwrap(), b"keep old header");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
}

#[cfg(unix)]
#[test]
fn emit_header_accepts_non_unicode_output_path() {
    use std::os::unix::ffi::OsStringExt;

    let dir = header_case("cli_header_nonunicode", HEADER_SOURCE);
    let path = dir.join(std::ffi::OsString::from_vec(b"header-\xff.h".to_vec()));
    let out = header_command(&dir, false)
        .arg("--emit-header")
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{:?}", out.stderr);
    assert!(
        fs::read_to_string(&path)
            .unwrap()
            .contains("int32_t answer(void);")
    );
}

#[cfg(unix)]
#[test]
fn emit_header_protects_symbolic_link_aliases_of_inputs() {
    let dir = header_case("cli_header_symlink", HEADER_SOURCE);
    let alias = dir.join("alias.h");
    std::os::unix::fs::symlink(dir.join("root.cyt"), &alias).unwrap();
    let out = header_command(&dir, false)
        .arg("--emit-header")
        .arg(&alias)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(fs::read_to_string(&alias).unwrap(), HEADER_SOURCE);
    assert!(alias.symlink_metadata().unwrap().file_type().is_symlink());
}

fn assert_no_raw_c0_or_del(stderr: &[u8], case_name: &str) {
    let unexpected = stderr
        .iter()
        .copied()
        .find(|byte| (*byte <= 0x1f && *byte != b'\n') || *byte == 0x7f);

    assert_eq!(
        unexpected, None,
        "{case_name}: stderr retained raw C0/DEL byte {unexpected:?}"
    );
}

fn assert_no_c1_scalars(stderr: &str, case_name: &str) {
    let unexpected = stderr
        .chars()
        .find(|character| ('\u{80}'..='\u{9f}').contains(character));

    assert_eq!(
        unexpected, None,
        "{case_name}: stderr retained C1 scalar {unexpected:?}"
    );
}

fn assert_five_line_diagnostic(
    rendered: &str,
    expected_path_and_position: &str,
    expected_source_line: &str,
    expected_caret_offset: usize,
    case_name: &str,
) {
    let lines: Vec<&str> = rendered.lines().collect();
    assert_eq!(lines.len(), 5, "{case_name}: got: {rendered:?}");
    assert_eq!(lines[0], "error: unknown character `@`", "{case_name}");
    assert_eq!(
        lines[1],
        format!(" --> {expected_path_and_position}"),
        "{case_name}"
    );
    assert_eq!(lines[2], "  |", "{case_name}");
    assert_eq!(lines[3], expected_source_line, "{case_name}");
    assert_eq!(
        lines[4],
        format!("  | {}^", " ".repeat(expected_caret_offset)),
        "{case_name}"
    );
}

#[test]
fn valid_source_writes_c_to_stdout_and_exits_zero() {
    let out = run("fn main() -> i32 {\n    return 2 + 3;\n}\n", "cli_valid");

    assert!(out.status.success(), "expected exit code 0");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("int main(void) {"));
    assert!(
        out.stderr.is_empty(),
        "stderr should be empty, got: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn long_logical_negations_compile() {
    let even = "!".repeat(4096);
    let odd = format!("{}false{}", "!(".repeat(4097), ")".repeat(4097));
    let source =
        format!("fn main() -> i32 {{ if {even}true && {odd} {{ return 42; }} return 1; }}");
    let out = run(&source, "cli_long_logical_negations");
    let diagnostics = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "exit {:?}: {diagnostics}", out.status);
    assert!(diagnostics.is_empty());
    let c = String::from_utf8_lossy(&out.stdout);
    assert!(c.contains("!!true"));
    assert!(c.contains("!!!false"));
}

#[test]
fn long_logical_negations_still_require_a_boolean() {
    let negations = "!".repeat(4096);
    let source = format!("fn main() -> i32 {{ if {negations}7 {{ return 42; }} return 1; }}");
    let out = run(&source, "cli_long_logical_negations_non_boolean");
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let diagnostics = String::from_utf8_lossy(&out.stderr);
    assert_eq!(diagnostics.matches("error: ").count(), 1);
    assert!(diagnostics.contains("error: `!` does not accept `i32`"));
    let marker = format!(":1:{}", source.find('7').unwrap() + 1);
    assert!(diagnostics.lines().any(|line| line.ends_with(&marker)));
    assert!(diagnostics.lines().any(|line| line.ends_with('^')));
}

#[test]
fn long_homogeneous_integer_prefixes_compile() {
    let complement = format!("{}42{}", "~(".repeat(4096), ")".repeat(4096));
    let negation = "- ".repeat(4097);
    let source = format!(
        "fn main() -> i32 {{ let x: u64 = {complement}; let one: i32 = 1; return ({negation}one) + ((x as i32) + 1); }}"
    );
    let out = run(&source, "cli_long_homogeneous_integer_prefixes");
    let diagnostics = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "exit {:?}: {diagnostics}", out.status);
    assert!(diagnostics.is_empty());
    let c = String::from_utf8_lossy(&out.stdout);
    assert!(c.contains("cytlus_bitwise_not_u64("));
    assert!(c.contains("cytlus_checked_neg_i32("));
}

#[test]
fn long_mixed_integer_prefixes_compile() {
    let prefixes = "-~".repeat(4096);
    let source = format!("fn main() -> i32 {{ let x: i32 = 0; return {prefixes}x; }}");
    let out = run(&source, "cli_long_mixed_integer_prefixes");
    let diagnostics = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "exit {:?}: {diagnostics}", out.status);
    assert!(diagnostics.is_empty());
    let c = String::from_utf8_lossy(&out.stdout);
    assert!(c.contains("cytlus_bitwise_not_i32("));
    assert!(c.contains("cytlus_checked_neg_i32("));
}

#[test]
fn long_mixed_integer_prefixes_compile_with_propagation() {
    let prefixes = "-~".repeat(1024);
    let source = format!(
        "fn f(x: std.Option<i32>) -> std.Option<i32> {{ return std.Option::<i32>::Some({prefixes}x?); }}
         fn main() -> i32 {{ return match(f(std.Option::<i32>::Some(0))) {{
             std.Option::Some(value) => value, std.Option::None() => 1
         }}; }}"
    );
    let out = run(&source, "cli_long_mixed_integer_prefixes_propagate");
    let diagnostics = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "exit {:?}: {diagnostics}", out.status);
    assert!(diagnostics.is_empty());
    assert!(String::from_utf8_lossy(&out.stdout).contains("cytlus_prefix_spills_i64["));
}

#[test]
fn nested_ordinary_calls_compile() {
    let depth = 128;
    let source = format!(
        "fn id(x: u8) -> u8 {{ return x; }} fn main() -> i32 {{ return {}42u8{} as i32; }}",
        "id(".repeat(depth),
        ")".repeat(depth),
    );
    let out = run(&source, "cli_nested_ordinary_calls");
    let diagnostics = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "exit {:?}: {diagnostics}", out.status);
    assert!(diagnostics.is_empty());
    let c = String::from_utf8_lossy(&out.stdout);
    assert!(c.contains("int main(void) {"));
    // 64bit幅の退避先から狭い仮引数へ渡す箇所は、MSVC の縮小警告を避けるため明示キャストする
    assert!(c.contains("id((u8)cytlus_call_spills_u64["), "{c}");
}

#[test]
fn long_integer_expressions_compile_with_both_associations() {
    let expressions = [
        (
            "cli_long_left_associated_expression",
            format!("42{}", " + 0".repeat(4096)),
        ),
        (
            "cli_long_right_associated_expression",
            format!("{}42{}", "0 - (".repeat(4096), ")".repeat(4096)),
        ),
    ];
    for (stem, expression) in expressions {
        let source = format!("fn main() -> i32 {{ return {expression}; }}");
        let out = run(&source, stem);
        assert!(out.status.success(), "{stem}: {:?}", out.status);
        assert!(
            out.stderr.is_empty(),
            "{stem}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(String::from_utf8_lossy(&out.stdout).contains("int main(void) {"));
    }
}

#[cfg(target_os = "linux")]
#[test]
fn root_source_from_a_pipe_is_compiled_on_the_first_read() {
    use std::io::Write;
    use std::process::Stdio;

    let source = "fn main() -> i32 { return 42; }";
    let expected = run(source, "cli_root_pipe");
    assert!(expected.status.success() && expected.stderr.is_empty());
    assert!(String::from_utf8_lossy(&expected.stdout).contains("int main(void)"));
    let mut child = Command::new(env!("CARGO_BIN_EXE_cytlusc"))
        .arg("/dev/stdin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(source.as_bytes())
        .unwrap();
    let actual = child.wait_with_output().unwrap();
    assert!(actual.status.success(), "{:?}", actual.stderr);
    assert!(actual.stderr.is_empty());
    assert_eq!(actual.stdout, expected.stdout);
}

#[test]
fn unwritable_stdout_reports_an_output_error() {
    let path = source_path("cli_unwritable_stdout");
    fs::write(&path, "fn main() -> i32 { return 42; }").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cytlusc"))
        .arg(&path)
        .stdout(fs::File::open(&path).unwrap())
        .output()
        .unwrap();

    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .starts_with("Error writing generated C to stdout:")
    );
}

#[test]
fn unwritable_stderr_preserves_compilation_failure() {
    let path = source_path("cli_unwritable_stderr");
    fs::write(&path, "fn main() -> i32 { return missing; }").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cytlusc"))
        .arg(&path)
        .stderr(fs::File::open(&path).unwrap())
        .output()
        .unwrap();

    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
}

#[test]
fn invalid_source_writes_nothing_to_stdout_and_exits_nonzero() {
    let out = run(
        "fn main() -> i32 {\n    let x = 5 @ 3;\n    return x;\n}\n",
        "cli_invalid",
    );

    assert!(!out.status.success(), "expected a non-zero exit code");
    assert!(
        out.stdout.is_empty(),
        "no C code must reach stdout, got: {}",
        String::from_utf8_lossy(&out.stdout)
    );

    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("unknown character `@`"), "got: {}", stderr);
    // 該当ソース行とキャレットが提示されること
    assert!(stderr.contains("let x = 5 @ 3;"), "got: {}", stderr);
    assert!(stderr.contains('^'), "got: {}", stderr);
}

#[test]
fn diagnostic_includes_the_source_file_path_with_line_and_column() {
    let out = run(
        "fn main() -> i32 {\n    let x = @;\n    return x;\n}\n",
        "cli_path",
    );
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(
        stderr.contains("cli_path.cyt:2:13"),
        "expected `<path>:<line>:<column>`, got: {}",
        stderr
    );
}

#[test]
fn raw_stderr_escapes_source_controls_without_changing_the_cli_contract() {
    struct Case {
        name: &'static str,
        control: char,
        visible_escape: &'static str,
        projected_caret_offset: usize,
    }

    let cases = [
        Case {
            name: "nul",
            control: '\0',
            visible_escape: r"\u{0}",
            projected_caret_offset: 14,
        },
        Case {
            name: "bel",
            control: '\u{7}',
            visible_escape: r"\u{7}",
            projected_caret_offset: 14,
        },
        Case {
            name: "tab",
            control: '\t',
            visible_escape: r"\t",
            projected_caret_offset: 11,
        },
        Case {
            name: "esc",
            control: '\u{1b}',
            visible_escape: r"\u{1b}",
            projected_caret_offset: 15,
        },
        Case {
            name: "del",
            control: '\u{7f}',
            visible_escape: r"\u{7f}",
            projected_caret_offset: 15,
        },
        Case {
            name: "c1_next_line",
            control: '\u{85}',
            visible_escape: r"\u{85}",
            projected_caret_offset: 15,
        },
    ];

    for case in cases {
        let stem = format!("cli_terminal_{}", case.name);
        let source = format!(
            "fn first() -> i32 {{\n    /*{}*/ @\n}}\nfn second() -> i32 {{\n    @\n}}\n",
            case.control
        );
        let out = run(&source, &stem);

        assert!(
            !out.status.success(),
            "{}: expected a non-zero exit code",
            case.name
        );
        assert!(
            out.stdout.is_empty(),
            "{}: no C code must reach stdout, got: {}",
            case.name,
            String::from_utf8_lossy(&out.stdout)
        );

        let stderr = std::str::from_utf8(&out.stderr)
            .unwrap_or_else(|error| panic!("{}: stderr is not valid UTF-8: {error}", case.name));
        assert_no_raw_c0_or_del(&out.stderr, case.name);
        assert_no_c1_scalars(stderr, case.name);

        let diagnostics: Vec<&str> = stderr
            .split("\n\n")
            .filter(|diagnostic| !diagnostic.is_empty())
            .collect();
        assert_eq!(
            diagnostics.len(),
            2,
            "{}: expected two source-ordered diagnostics, got: {stderr:?}",
            case.name
        );

        let path = source_path(&stem);
        assert_five_line_diagnostic(
            diagnostics[0],
            &format!("{}:2:11", path.display()),
            &format!("2 |     /*{}*/ @", case.visible_escape),
            case.projected_caret_offset,
            case.name,
        );
        assert_five_line_diagnostic(
            diagnostics[1],
            &format!("{}:5:5", path.display()),
            "5 |     @",
            4,
            case.name,
        );
    }
}

/// 単一診断のstderrを、5行構成の1チャンクとして取り出します。
fn sole_diagnostic<'a>(stderr: &'a str, case_name: &str) -> &'a str {
    let diagnostics: Vec<&str> = stderr
        .split("\n\n")
        .filter(|diagnostic| !diagnostic.is_empty())
        .collect();
    assert_eq!(
        diagnostics.len(),
        1,
        "{case_name}: expected one diagnostic, got: {stderr:?}"
    );
    diagnostics[0]
}

#[test]
fn a_non_ascii_source_line_is_quoted_verbatim_with_a_character_based_column() {
    let stem = "cli_non_ascii";
    let out = run(
        "fn main() -> i32 {\n    let 変数 = @;\n    return 0;\n}\n",
        stem,
    );

    assert!(!out.status.success(), "expected a non-zero exit code");
    assert!(
        out.stdout.is_empty(),
        "no C code must reach stdout, got: {}",
        String::from_utf8_lossy(&out.stdout)
    );

    let stderr = std::str::from_utf8(&out.stderr).expect("stderr must be valid UTF-8");
    // 通常のUnicodeはエスケープ対象ではないので、行はそのまま引用される
    assert_no_raw_c0_or_del(&out.stderr, stem);
    assert_no_c1_scalars(stderr, stem);

    assert_five_line_diagnostic(
        sole_diagnostic(stderr, stem),
        &format!("{}:2:14", source_path(stem).display()),
        "2 |     let 変数 = @;",
        13,
        stem,
    );
}

#[test]
fn a_crlf_source_quotes_the_line_without_leaking_the_carriage_return() {
    let stem = "cli_crlf";
    let out = run(
        "fn main() -> i32 {\r\n    let x = @;\r\n    return 0;\r\n}\r\n",
        stem,
    );

    assert!(!out.status.success(), "expected a non-zero exit code");
    assert!(
        out.stdout.is_empty(),
        "no C code must reach stdout, got: {}",
        String::from_utf8_lossy(&out.stdout)
    );

    let stderr = std::str::from_utf8(&out.stderr).expect("stderr must be valid UTF-8");
    // CRLF の CR は行区切りなので、引用行にもエスケープとしても現れない
    assert_no_raw_c0_or_del(&out.stderr, stem);
    assert!(
        !stderr.contains(r"\u{d}"),
        "{stem}: the CRLF delimiter must not be escaped into the quoted line, got: {stderr:?}"
    );

    assert_five_line_diagnostic(
        sole_diagnostic(stderr, stem),
        &format!("{}:2:13", source_path(stem).display()),
        "2 |     let x = @;",
        12,
        stem,
    );
}

#[test]
fn an_empty_source_produces_header_only_c_and_exits_zero() {
    let out = run("", "cli_empty");

    assert!(out.status.success(), "expected exit code 0");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("typedef int32_t i32;"), "got: {}", stdout);
    assert!(!stdout.contains("// Function Prototypes"));
}

#[test]
fn a_missing_file_is_reported_without_a_panic() {
    let out = Command::new(env!("CARGO_BIN_EXE_cytlusc"))
        .arg("does-not-exist.cyt")
        .output()
        .expect("failed to run cytlusc");

    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Error reading file"), "got: {}", stderr);
}

#[test]
fn unclosed_block_writes_nothing_to_stdout_and_exits_nonzero() {
    // adversarial-review-2026-08-13.md Critical 1:
    // 修正前は診断0件・終了コード0で、閉じ `}` を補った不正なCコードを
    // 標準出力へ出力する
    let out = run("fn main() -> i32 { return 1;\n", "cli_c1_unclosed_block");

    assert!(!out.status.success(), "expected a non-zero exit code");
    assert!(
        out.stdout.is_empty(),
        "no C code must reach stdout, got: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.is_empty(),
        "expected a diagnostic on stderr for an unclosed block"
    );
    assert!(stderr.contains('^'), "got: {}", stderr);
}

#[test]
fn non_finite_float_literal_writes_nothing_to_stdout_and_exits_nonzero() {
    // adversarial-review-2026-08-13.md Critical 2:
    // 修正前は診断0件・終了コード0で `return inf;` を標準出力へ出力し、
    // 生成CはgccでUnable to compile (`'inf' undeclared`) となる
    let out = run(
        "fn main() -> f64 { return 1e309; }\n",
        "cli_c2_non_finite_float",
    );

    assert!(!out.status.success(), "expected a non-zero exit code");
    assert!(
        out.stdout.is_empty(),
        "no C code must reach stdout, got: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.is_empty(),
        "expected a diagnostic on stderr for a non-finite float literal"
    );
    assert!(stderr.contains('^'), "got: {}", stderr);
}

#[test]
fn embedded_nul_writes_nothing_to_stdout_and_exits_nonzero() {
    // adversarial-review-2026-08-13.md Critical 3:
    // 修正前は実入力のU+0000をLexer内部のEOF番兵と誤認し、以降を無言で捨てて
    // 先頭宣言だけを終了コード0で標準出力へ出力する
    let out = run(
        "fn a() -> i32 { return 1; }\0fn b() -> i32 { return 2; }\n",
        "cli_c3_embedded_nul",
    );

    assert!(!out.status.success(), "expected a non-zero exit code");
    assert!(
        out.stdout.is_empty(),
        "no C code must reach stdout, got: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.is_empty(),
        "expected a diagnostic on stderr for the embedded NUL byte"
    );
}

#[test]
fn adjacent_expression_without_semicolon_writes_nothing_to_stdout_and_exits_nonzero() {
    // adversarial-review-2026-08-13.md Important 2:
    // 修正前は診断0件で `return 1 2;` を `return 1; 1; 2;` という別の意味の
    // Cコードへ無言で再解釈し、終了コード0で標準出力へ出力する
    let out = run(
        "fn main() -> i32 { return 1 2; }\n",
        "cli_i2_adjacent_expression",
    );

    assert!(!out.status.success(), "expected a non-zero exit code");
    assert!(
        out.stdout.is_empty(),
        "no C code must reach stdout, got: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.is_empty(),
        "expected a diagnostic on stderr for the missing statement terminator"
    );
    assert!(stderr.contains('^'), "got: {}", stderr);
}

#[test]
fn invalid_digit_in_binary_literal_writes_nothing_to_stdout_and_exits_nonzero() {
    // adversarial-review-2026-08-13.md Important 3:
    // 修正前は基数ごとの有効桁だけを読み、`0b102` を `0b10` と `2` の
    // 別々のトークンへ分割し、診断0件で別の値を持つCコードを終了コード0で
    // 標準出力へ出力する
    let out = run(
        "fn main() -> i32 { let x = 0b102; return x; }\n",
        "cli_i3_invalid_binary_digit",
    );

    assert!(!out.status.success(), "expected a non-zero exit code");
    assert!(
        out.stdout.is_empty(),
        "no C code must reach stdout, got: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.is_empty(),
        "expected a diagnostic on stderr for the malformed binary literal"
    );
    assert!(stderr.contains('^'), "got: {}", stderr);
}

#[test]
fn non_identifier_in_parameter_name_position_writes_nothing_to_stdout_and_exits_nonzero() {
    // adversarial-review-2026-08-13.md Important 4:
    // 修正前は関数パラメータ名の位置でトークン種を検査せず、数値リテラルを
    // そのまま識別子として受理し、C識別子位置に数値を置いた不正なCコードを
    // 終了コード0で標準出力へ出力する
    let out = run(
        "fn f(1: i32) -> i32 { return 1; }\n",
        "cli_i4_non_identifier_param",
    );

    assert!(!out.status.success(), "expected a non-zero exit code");
    assert!(
        out.stdout.is_empty(),
        "no C code must reach stdout, got: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.is_empty(),
        "expected a diagnostic on stderr for the non-identifier parameter name"
    );
    assert!(stderr.contains('^'), "got: {}", stderr);
}

#[test]
fn a_semantic_diagnostic_keeps_the_same_cli_contract_as_a_syntax_one() {
    let out = run(
        "fn main() -> i32 {\n    return absent;\n}\n",
        "cli_semantic",
    );

    assert!(!out.status.success(), "expected a non-zero exit code");
    assert!(
        out.stdout.is_empty(),
        "no C code must reach stdout, got: {}",
        String::from_utf8_lossy(&out.stdout)
    );

    let stderr = String::from_utf8_lossy(&out.stderr);
    let lines: Vec<&str> = stderr.trim_end().lines().collect();
    assert_eq!(lines.len(), 5, "got: {stderr:?}");
    assert_eq!(lines[0], "error: undefined variable `absent`");
    assert!(
        lines[1].ends_with("cli_semantic.cyt:2:12"),
        "got: {}",
        lines[1]
    );
    assert_eq!(lines[2], "  |");
    assert_eq!(lines[3], "2 |     return absent;");
    assert_eq!(lines[4], "  |            ^^^^^^");
}

#[test]
fn assigning_to_an_immutable_let_is_diagnosed_with_the_standard_cli_format() {
    let source = "fn main() -> i32 {\n    let x: i32 = 0;\n    x = 1;\n    return x;\n}\n";
    let out = run(source, "cli_immutable_assign");

    assert!(!out.status.success(), "expected a non-zero exit code");
    assert!(
        out.stdout.is_empty(),
        "no C code must reach stdout, got: {}",
        String::from_utf8_lossy(&out.stdout)
    );

    let stderr = String::from_utf8_lossy(&out.stderr);
    let lines: Vec<&str> = stderr.trim_end().lines().collect();
    assert_eq!(lines.len(), 5, "got: {stderr:?}");
    assert_eq!(lines[0], "error: cannot assign to immutable variable `x`");
    assert!(
        lines[1].ends_with("cli_immutable_assign.cyt:3:5"),
        "got: {}",
        lines[1]
    );
    assert_eq!(lines[2], "  |");
    assert_eq!(lines[3], "3 |     x = 1;");
    assert_eq!(lines[4], "  |     ^");
}

#[test]
fn a_mutability_diagnostic_exits_nonzero_and_writes_no_c_output() {
    let out = run(
        "fn f(n: i32) -> i32 {\n    n = 1;\n    return n;\n}\n",
        "cli_mutability_no_output",
    );

    assert!(!out.status.success(), "expected a non-zero exit code");
    assert!(
        out.stdout.is_empty(),
        "no C code must reach stdout, got: {}",
        String::from_utf8_lossy(&out.stdout)
    );

    let stderr = String::from_utf8_lossy(&out.stderr);
    let lines: Vec<&str> = stderr.trim_end().lines().collect();
    assert_eq!(
        lines[0], "error: cannot assign to parameter `n`; parameters are immutable",
        "got: {stderr}"
    );
    assert!(
        lines[1].ends_with("cli_mutability_no_output.cyt:2:5"),
        "got: {}",
        lines[1]
    );
}

#[test]
fn two_independent_mutability_violations_are_reported_in_source_order() {
    let source = concat!(
        "fn main() -> i32 {\n",
        "    let x: i32 = 0;\n",
        "    let y: i32 = 0;\n",
        "    x = 1;\n",
        "    y = 2;\n",
        "    return 0;\n",
        "}\n"
    );
    let out = run(source, "cli_two_mutability_violations");

    assert!(!out.status.success(), "expected a non-zero exit code");
    assert!(
        out.stdout.is_empty(),
        "no C code must reach stdout, got: {}",
        String::from_utf8_lossy(&out.stdout)
    );

    let stderr = String::from_utf8_lossy(&out.stderr);
    let headers: Vec<&str> = stderr
        .lines()
        .filter(|line| line.starts_with("error: "))
        .collect();
    assert_eq!(
        headers,
        vec![
            "error: cannot assign to immutable variable `x`",
            "error: cannot assign to immutable variable `y`",
        ],
        "got: {stderr}"
    );
    let locations: Vec<&str> = stderr
        .lines()
        .filter(|line| line.trim_start().starts_with("-->"))
        .collect();
    assert_eq!(locations.len(), 2, "got: {stderr}");
    assert!(
        locations[0].ends_with("cli_two_mutability_violations.cyt:4:5"),
        "got: {stderr}"
    );
    assert!(
        locations[1].ends_with("cli_two_mutability_violations.cyt:5:5"),
        "got: {stderr}"
    );
}

#[test]
fn a_rejected_name_is_diagnosed_at_every_declaration_position() {
    // `int8_t` は生成 C が typedef する名前なので、関数名では拒否されフィールド名では
    // 通る。両方を 1 本のソースへ置いて、宣言の種別が拒否の可否を決めることを固定する。
    let source = concat!(
        "struct NULL {\n",
        "    switch: i32,\n",
        "    int8_t: i32,\n",
        "}\n",
        "fn EOF(NULL: i32) -> i32 {\n",
        "    let restrict: i32 = 1;\n",
        "    return 0;\n",
        "}\n",
        "fn int8_t() -> i32 {\n",
        "    return 0;\n",
        "}\n",
        "fn main() -> i32 {\n",
        "    return 0;\n",
        "}\n"
    );

    let out = run(source, "cli_rejected_positions");

    assert!(!out.status.success(), "expected a non-zero exit code");
    assert!(
        out.stdout.is_empty(),
        "no C code must reach stdout, got: {}",
        String::from_utf8_lossy(&out.stdout)
    );

    let stderr = String::from_utf8_lossy(&out.stderr);
    let blocks: Vec<&str> = stderr
        .trim_end()
        .split("\n\n")
        .filter(|block| !block.is_empty())
        .collect();

    let headers: Vec<&str> = blocks
        .iter()
        .map(|block| block.lines().next().expect("a diagnostic has a header"))
        .collect();

    assert_eq!(
        headers,
        vec![
            "error: `NULL` is a macro from a C header the generated code includes and cannot be used as a struct name",
            "error: `switch` is a C keyword and cannot be used as a field name",
            "error: `EOF` is a macro from a C header the generated code includes and cannot be used as a function name",
            "error: `NULL` is a macro from a C header the generated code includes and cannot be used as a parameter name",
            "error: `restrict` is a C keyword and cannot be used as a variable name",
            "error: `int8_t` is a type name the generated code defines and cannot be used as a function name",
        ],
        "got: {stderr}"
    );

    for block in &blocks {
        assert_eq!(block.lines().count(), 5, "got: {block:?}");
    }

    let field = blocks[1].lines().collect::<Vec<_>>();
    assert!(
        field[1].ends_with("cli_rejected_positions.cyt:2:5"),
        "got: {}",
        field[1]
    );
    assert_eq!(field[2], "  |");
    assert_eq!(field[3], "2 |     switch: i32,");
    assert_eq!(field[4], "  |     ^^^^^^");
}

#[test]
fn a_name_only_a_later_edition_reserves_still_blocks_code_generation() {
    // 集合を C11 に固定していると、この 2 つが素通りして生成 C が壊れる。
    let source = concat!(
        "fn main() -> i32 {\n",
        "    let INT8_WIDTH: i32 = 1;\n",
        "    let constexpr: i32 = 2;\n",
        "    return 0;\n",
        "}\n"
    );

    let out = run(source, "cli_rejected_c23");

    assert!(!out.status.success(), "expected a non-zero exit code");
    assert!(
        out.stdout.is_empty(),
        "no C code must reach stdout, got: {}",
        String::from_utf8_lossy(&out.stdout)
    );

    let stderr = String::from_utf8_lossy(&out.stderr);
    let headers: Vec<&str> = stderr
        .lines()
        .filter(|line| line.starts_with("error: "))
        .collect();

    assert_eq!(
        headers,
        vec![
            "error: `INT8_WIDTH` is a macro from a C header the generated code includes and cannot be used as a variable name",
            "error: `constexpr` is a C keyword and cannot be used as a variable name",
        ],
        "got: {stderr}"
    );
}

#[test]
fn an_earlier_specs_diagnostic_keeps_the_c_name_reason_off_the_same_name() {
    // 5 つの宣言位置それぞれで、重複と拒否する名前が同時に成立する形を並べる。
    // 本仕様の診断は各位置で 1 件だけ、つまり重複した 2 件目には付かない。
    let source = concat!(
        "struct NULL {\n",
        "    switch: i32,\n",
        "    switch: i32,\n",
        "}\n",
        "struct NULL {\n",
        "    x: i32,\n",
        "}\n",
        "fn EOF(NULL: i32, NULL: i32) -> i32 {\n",
        "    let restrict: i32 = 1;\n",
        "    let restrict: i32 = 2;\n",
        "    return 0;\n",
        "}\n",
        "fn EOF() -> i32 {\n",
        "    return 0;\n",
        "}\n",
        "fn main() -> i32 {\n",
        "    return 0;\n",
        "}\n"
    );

    let out = run(source, "cli_rejected_with_prior");

    assert!(!out.status.success(), "expected a non-zero exit code");
    assert!(
        out.stdout.is_empty(),
        "no C code must reach stdout, got: {}",
        String::from_utf8_lossy(&out.stdout)
    );

    let stderr = String::from_utf8_lossy(&out.stderr);
    for kind in ["struct", "field", "function", "parameter", "variable"] {
        let hits = stderr
            .lines()
            .filter(|line| line.ends_with(&format!("cannot be used as a {kind} name")))
            .count();

        assert_eq!(hits, 1, "{kind}: got: {stderr}");
    }

    let duplicates = stderr
        .lines()
        .filter(|line| line.starts_with("error: duplicate "))
        .count();

    assert_eq!(duplicates, 5, "got: {stderr}");
}

#[test]
fn prefixed_keyword_name_reports_one_diagnostic_and_no_c() {
    let out = run(
        "pub fn fn() {}\npub fn later() {}\n",
        "cli_prefixed_keyword_name",
    );
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(stderr.matches("error:").count(), 1, "{stderr}");
    assert!(
        stderr.contains("expected a function name, found `fn`"),
        "{stderr}"
    );
    assert!(
        stderr.contains("cli_prefixed_keyword_name.cyt:1:8"),
        "{stderr}"
    );
}
