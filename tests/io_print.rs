use cytlus::modules::{
    InMemoryModuleSource, compile_program_with_test_io, load_program_with_test_io,
};
use cytlus::reachability::IoRuntimeNeeds;
use cytlus::types::FunctionId;
use cytlus::validated::IoLeaf;
use cytlus::{
    CompileInput, TargetProfile, compile, compile_program, compile_program_with_header,
    compile_with_profile,
};

const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];

const BUNDLED_BYTES: &str = "import bytes;
fn main() -> i32 {
    let mut buf: [u8; 4] = [0, 0, 0, 0];
    bytes.fill(&mut buf, 42);
    for _ in buf {}
    return buf[0] as i32;
}
";

fn sources(files: &[(&str, &str)]) -> InMemoryModuleSource {
    let mut sources = InMemoryModuleSource::new();
    for &(name, text) in files {
        sources.add_file(name, text);
    }
    sources
}

fn messages(diagnostics: &[cytlus::diagnostic::Diagnostic]) -> Vec<(String, usize)> {
    diagnostics
        .iter()
        .map(|d| (d.message.clone(), d.span.start))
        .collect()
}

/// メモリ入力・ファイル入力・ヘッダー付きの各入口が、同じ対象環境で同じ選択をする。
fn assert_entries_agree(
    root: &str,
    files: &[(&str, &str)],
) -> Vec<Result<String, Vec<(String, usize)>>> {
    let sources = sources(files);
    PROFILES
        .iter()
        .map(|&profile| {
            let program = compile_program("main.cyt", &sources, profile)
                .map_err(|failure| messages(&failure.diagnostics));
            let header = compile_program_with_header("main.cyt", &sources, profile)
                .map(|output| output.c)
                .map_err(|failure| messages(&failure.diagnostics));
            assert_eq!(program, header, "{profile:?}");
            if files.len() == 1 {
                let single = compile_with_profile(
                    CompileInput {
                        source_name: "main.cyt",
                        source: root,
                    },
                    profile,
                )
                .map_err(|failure| messages(&failure.diagnostics));
                assert_eq!(program, single, "{profile:?}");
            }
            program
        })
        .collect()
}

#[test]
fn io_print_bundled_bytes_with_iterator_syntax_is_selected_by_every_entry() {
    let results = assert_entries_agree(BUNDLED_BYTES, &[("main.cyt", BUNDLED_BYTES)]);
    for result in &results {
        let c = result.as_ref().expect("bundled bytes compiles");
        assert!(c.contains("fill"), "{c}");
    }
    let hosted = compile(CompileInput {
        source_name: "main.cyt",
        source: BUNDLED_BYTES,
    })
    .map_err(|failure| messages(&failure.diagnostics));
    assert_eq!(hosted, results[0]);
}

#[test]
fn io_print_local_module_wins_over_bundled_bytes_in_every_profile() {
    let root = "import bytes;\nfn main() -> i32 {\n    return bytes.ping();\n}\n";
    let local = "pub fn ping() -> i32 {\n    return 7;\n}\n";
    for result in assert_entries_agree(root, &[("main.cyt", root), ("bytes.cyt", local)]) {
        assert!(result.expect("local bytes compiles").contains("ping"));
    }
}

#[test]
fn io_print_missing_local_module_diagnostics_match_across_entries_and_profiles() {
    let root = "import util;\nfn main() -> i32 {\n    return 0;\n}\n";
    let results = assert_entries_agree(root, &[("main.cyt", root)]);
    let expected = Err(vec![("module file `util.cyt` was not found".to_owned(), 7)]);
    assert!(
        results.iter().all(|result| *result == expected),
        "{results:?}"
    );
}

/// Runs the real `cytlusc` on `files` in a fresh directory; returns (exit, stdout, stderr, header).
fn run_cli(
    files: &[(&str, &str)],
    freestanding: bool,
    header: bool,
) -> (i32, Vec<u8>, String, Option<Vec<u8>>) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static CASE: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "cytlus-io-print-cli-{}-{}",
        std::process::id(),
        CASE.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let header_path = dir.join("exports.h");
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_cytlusc"));
    if freestanding {
        command.arg("--freestanding");
    }
    command.arg(dir.join("main.cyt"));
    if header {
        command.arg("--emit-header").arg(&header_path);
    }
    let output = command.output().unwrap();
    let written = header.then(|| std::fs::read(&header_path).ok()).flatten();
    std::fs::remove_dir_all(dir).unwrap();
    (
        output.status.code().unwrap(),
        output.stdout,
        String::from_utf8_lossy(&output.stderr).into_owned(),
        written,
    )
}

/// The CLI with and without a header agrees with the library on success, failure and profile.
fn assert_cli_agrees(files: &[(&str, &str)], results: &[Result<String, Vec<(String, usize)>>]) {
    for (result, freestanding) in results.iter().zip([false, true]) {
        for header in [false, true] {
            let (exit, stdout, stderr, _) = run_cli(files, freestanding, header);
            match result {
                Ok(c) => {
                    assert_eq!((exit, stderr.as_str()), (0, ""), "{freestanding}");
                    // The CLI ends the generated C with one newline.
                    let expected = format!("{c}\n");
                    assert_eq!(
                        String::from_utf8(stdout).unwrap(),
                        expected,
                        "{freestanding}"
                    );
                }
                Err(expected) => {
                    assert_eq!((exit, stdout.len()), (1, 0), "{freestanding}");
                    for (message, _) in expected {
                        let file_free = message.rsplit('`').next().unwrap();
                        assert!(stderr.contains(file_free), "{message}\n{stderr}");
                    }
                }
            }
        }
    }
}

const IO_USE_ROOT: &str = "import io;
fn main() -> i32 {
    let buf: [u8; 1] = [0];
    for _ in buf {}
    return match (io.print(1)) { std.Result::Ok(_) => 0, std.Result::Err(_) => 1 };
}
";

#[test]
fn io_print_io_import_selects_bundled_io_only_on_hosted() {
    let files = [("main.cyt", IO_USE_ROOT)];
    let results = assert_entries_agree(IO_USE_ROOT, &files);
    let c = results[0].as_ref().expect("hosted selects bundled io");
    assert!(c.contains("// IO Runtime"), "{c}");
    assert_eq!(
        results[1],
        Err(vec![("module file `io.cyt` was not found".to_owned(), 7)])
    );
    let memory = compile(CompileInput {
        source_name: "main.cyt",
        source: IO_USE_ROOT,
    })
    .map_err(|failure| messages(&failure.diagnostics));
    assert_eq!(memory, results[0]);
    let loaded = load_program_with_test_io(
        "main.cyt",
        &sources(&files),
        TargetProfile::Hosted,
        BUNDLED_IO,
    )
    .unwrap();
    let bundled = loaded.bundled_io_module.unwrap();
    assert_eq!(
        loaded.sources.files()[bundled.0].display_path,
        "/stdlib/io.cyt"
    );
    assert_cli_agrees(&files, &results);
}

#[test]
fn io_print_local_io_wins_and_its_failures_never_fall_back_in_every_entry() {
    // Only the local module has `ping`; only the bundled one would satisfy IO_USE_ROOT.
    for (root, local, ok) in [
        (IO_ROOT, "pub fn ping() -> i32 { return 7; }", true),
        (IO_USE_ROOT, "pub fn other() {}", false),
        (IO_USE_ROOT, "pub fn print( {", false),
    ] {
        let files = [("main.cyt", root), ("io.cyt", local)];
        let results = assert_entries_agree(root, &files);
        for result in &results {
            assert_eq!(result.is_ok(), ok, "{local}: {result:?}");
            if let Ok(c) = result {
                assert!(c.contains("ping") && !c.contains("// IO Runtime"), "{c}");
            }
        }
        if !ok {
            assert_eq!(results[0], results[1], "{local}");
        }
        let failure = compile_program("main.cyt", &sources(&files), TargetProfile::Hosted);
        if let Err(failure) = failure {
            let paths: Vec<_> = failure
                .sources
                .files()
                .iter()
                .map(|f| &f.display_path)
                .collect();
            assert_eq!(paths[..2], ["main.cyt", "io.cyt"], "{local}");
            assert!(!paths.contains(&&"/stdlib/io.cyt".to_owned()), "{paths:?}");
        }
        assert_cli_agrees(&files, &results);
    }
}

#[test]
fn io_print_hello_world_runs_through_every_public_entry() {
    const HELLO: &str = "import io;
fn greet() -> std.Result<Unit, io.Error> {
    io.println(\"Hello, world!\")?;
    return io.print(42);
}
fn main() -> i32 {
    return match (greet()) { std.Result::Ok(_) => 0, std.Result::Err(_) => 1 };
}
";
    let files = [("main.cyt", HELLO)];
    let results = assert_entries_agree(HELLO, &files);
    let c = results[0]
        .clone()
        .unwrap_or_else(|errors| panic!("{errors:?}"));
    let memory = compile(CompileInput {
        source_name: "main.cyt",
        source: HELLO,
    })
    .unwrap();
    assert_eq!(memory, c);
    assert_cli_agrees(&files, &results);
    let native: &[u8] = if cfg!(windows) { b"\r\n" } else { b"\n" };
    let stdout = [b"Hello, world!".as_slice(), native, b"42"].concat();
    assert_eq!(run_generated(&c), (0, stdout, Vec::new()));
}

const IO_CANDIDATE: &str = "pub fn ping() -> i32 { return 7; }";
const IO_ROOT: &str = "import io;
fn main() -> i32 {
    let buf: [u8; 1] = [0];
    for _ in buf {}
    return io.ping();
}
";

#[test]
fn io_print_test_candidate_survives_iterator_replay_only_on_hosted() {
    let candidate = format!("{BUNDLED_IO}\n{IO_CANDIDATE}");
    let files = sources(&[("main.cyt", IO_ROOT)]);
    let loaded =
        load_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, &candidate).unwrap();
    let id = loaded.bundled_io_module.unwrap();
    assert_eq!(loaded.sources.files()[id.0].display_path, "/stdlib/io.cyt");
    assert_eq!(loaded.sources.files()[id.0].source, candidate);
    let c = compile_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, &candidate)
        .unwrap();
    assert!(c.contains("ping"));
    let failure = compile_program_with_test_io(
        "main.cyt",
        &files,
        TargetProfile::Freestanding,
        IO_CANDIDATE,
    )
    .unwrap_err();
    assert_eq!(
        messages(&failure.diagnostics),
        vec![("module file `io.cyt` was not found".into(), 7)]
    );
}

#[test]
fn io_print_local_errors_are_identical_with_and_without_candidate() {
    for local in ["pub fn other() {}", "pub fn ping( {"] {
        let files = sources(&[("main.cyt", IO_ROOT), ("io.cyt", local)]);
        let expected = compile_program("main.cyt", &files, TargetProfile::Hosted).unwrap_err();
        let failure =
            compile_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, IO_CANDIDATE)
                .unwrap_err();
        assert_eq!(
            messages(&failure.diagnostics),
            messages(&expected.diagnostics)
        );
        assert_eq!(failure.sources.files()[1].display_path, "io.cyt");
        assert_eq!(failure.sources.files()[1].source, local);
        assert_eq!(failure.sources.files().len(), 2);
    }
}

const BUNDLED_IO: &str = include_str!("../src/stdlib/io.cyt");

const IO_LEAVES: [(&str, &str); 10] = [
    ("leaf_signed", "1, s"),
    ("leaf_unsigned", "1, s"),
    ("leaf_f32", "1.5, s"),
    ("leaf_f64", "1.5, s"),
    ("leaf_bool", "true, s"),
    ("leaf_char", "'a', s"),
    ("leaf_text", "\"x\", s"),
    ("leaf_bytes", "&buf, s"),
    ("leaf_line", "io.Newline::Lf(), s"),
    ("leaf_flush", "s"),
];

#[test]
fn io_print_bundled_declarations_resolve_and_accept_external_print_impls() {
    let root = "import std;
import io;
struct Item { n: i32 }
impl io.Print for Item {
    fn write(value: &Self, dest: io.Stream) -> std.Result<Unit, io.Error> {
        value;
        dest;
        return std.Result::<Unit, io.Error>::Err(io.Error::Write());
    }
}
fn pick(s: io.Stream, line: io.Newline, e: io.Error) -> i32 {
    s;
    line;
    e;
    return 0;
}
fn main() -> i32 {
    let item = Item { n: 1 };
    item;
    pick(io.Stream::Err(), io.Newline::CrLf(), io.Error::InvalidUtf8());
    return pick(io.Stream::Out(), io.Newline::Native(), io.Error::Flush());
}
";
    let files = sources(&[("main.cyt", root)]);
    let loaded =
        load_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO).unwrap();
    let id = loaded.bundled_io_module.unwrap();
    assert_eq!(loaded.sources.files()[id.0].source, BUNDLED_IO);
    compile_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO)
        .unwrap_or_else(|failure| panic!("{:?}", messages(&failure.diagnostics)));
}

#[test]
fn io_print_bundled_leaves_reject_direct_external_calls() {
    for (leaf, args) in IO_LEAVES {
        let root = format!(
            "import io;
fn main() -> i32 {{
    let buf: [u8; 1] = [0];
    let s = io.Stream::Out();
    let _ = io.{leaf}({args});
    return buf[0] as i32;
}}
"
        );
        let files = sources(&[("main.cyt", &root)]);
        let failure =
            compile_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO)
                .unwrap_err();
        let expected = format!("function `{leaf}` is not public in module `io`");
        let found: Vec<_> = failure.diagnostics.iter().map(|d| &d.message).collect();
        assert_eq!(found, [&expected], "{leaf}");
    }
}

const SIMPLE_ROOT: &str = "import io; fn main() -> i32 { return 0; }";
const STR_IMPL: &str = "impl Print for str {
    fn write(value: &Self, dest: Stream) -> std.Result<Unit, Error> {
        value;
        dest;
        return std.Result::<Unit, Error>::Err(Error::Write());
    }
}";

fn candidate_errors(root: &str, candidate: &str, local: Option<&str>) -> Vec<String> {
    let mut files = sources(&[("main.cyt", root)]);
    if let Some(local) = local {
        files.add_file("io.cyt", local);
    }
    compile_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, candidate)
        .unwrap_err()
        .diagnostics
        .into_iter()
        .map(|d| d.message)
        .collect()
}

#[test]
fn io_print_str_impl_requires_both_bundled_identities() {
    let candidate = BUNDLED_IO;
    let files = sources(&[("main.cyt", SIMPLE_ROOT)]);
    compile_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, candidate)
        .unwrap_or_else(|failure| panic!("{:?}", messages(&failure.diagnostics)));
    let generic = r#"import io;
fn show<T: io.Print>(value: T) {
    let _ = io.Print::<T>::write(&value, io.Stream::Out());
}
fn main() -> i32 { show::<str>("hello"); return 0; }"#;
    assert_types_with_bundled_io(generic);
    let unsupported = "impl requires a concrete implementation type";
    assert_eq!(
        candidate_errors(SIMPLE_ROOT, BUNDLED_IO, Some(candidate)),
        [unsupported]
    );
    let orphan = "import io; impl io.Print for i32 {} fn main() -> i32 { return 0; }";
    let errors = candidate_errors(orphan, candidate, None);
    assert!(
        errors
            .iter()
            .any(|e| e.contains("must be in the trait's or the type's declaring module")),
        "{errors:?}"
    );
    let root = "import io; impl io.Print for str {} fn main() -> i32 { return 0; }";
    assert_eq!(candidate_errors(root, candidate, None), [unsupported]);
    let other =
        format!("{candidate}\ntrait Other {{ fn check(value: &Self); }} impl Other for str {{}}");
    assert_eq!(candidate_errors(SIMPLE_ROOT, &other, None), [unsupported]);
    let duplicate = format!("{candidate}\n{STR_IMPL}");
    let errors = candidate_errors(SIMPLE_ROOT, &duplicate, None);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].starts_with("duplicate impl for trait "),
        "{errors:?}"
    );
}

#[test]
fn io_print_invalid_bundled_declarations_stop_generation() {
    let tail = &BUNDLED_IO[BUNDLED_IO.find("fn leaf_flush(").unwrap()..];
    let flush = &tail[..=tail.find('}').unwrap()];
    for candidate in [
        BUNDLED_IO.replace(flush, ""),
        format!("{BUNDLED_IO}\n{flush}"),
        BUNDLED_IO.replace("value: i64", "value: u64"),
        BUNDLED_IO.replacen(
            "-> std.Result<Unit, Error> {",
            "-> std.Result<bool, Error> {",
            1,
        ),
        BUNDLED_IO.replace(
            "fn leaf_line(line: Newline, dest: Stream)",
            "fn leaf_line(line: Newline, dest: Newline)",
        ),
        BUNDLED_IO.replace("fn leaf_bool", "pub fn leaf_bool"),
        BUNDLED_IO.replace("data: &[u8]", "data: &[i8]"),
        BUNDLED_IO.replace("value: &Self", "value: Self"),
        BUNDLED_IO.replace("pub trait Print", "trait Print"),
        BUNDLED_IO.replace("Out, Err", "Out, Other"),
        BUNDLED_IO.replace("Native, Lf", "Native, Lf(i32)"),
        BUNDLED_IO.replace("InvalidUtf8, Write", "InvalidText, Write"),
        IO_CANDIDATE.to_owned(),
    ] {
        let errors = candidate_errors(SIMPLE_ROOT, &candidate, None);
        assert!(
            errors
                .iter()
                .any(|e| e == "internal error: inconsistent bundled io declarations"),
            "{errors:?}"
        );
    }
}

#[test]
fn io_print_classifies_only_checked_bundled_ids() {
    let root = "import io; fn leaf_signed() {} fn main() -> i32 { leaf_signed(); return 0; }";
    let files = sources(&[("main.cyt", root)]);
    let loaded =
        load_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO).unwrap();
    let module = loaded.bundled_io_module.unwrap();
    let (leaves, _) = cytlus::inspect_test_io(&loaded).unwrap();
    let expected = [
        ("leaf_signed", IoLeaf::Signed),
        ("leaf_unsigned", IoLeaf::Unsigned),
        ("leaf_f32", IoLeaf::F32),
        ("leaf_f64", IoLeaf::F64),
        ("leaf_bool", IoLeaf::Bool),
        ("leaf_char", IoLeaf::Char),
        ("leaf_text", IoLeaf::Text),
        ("leaf_bytes", IoLeaf::Bytes),
        ("leaf_line", IoLeaf::Line),
        ("leaf_flush", IoLeaf::Flush),
    ];
    assert_eq!(leaves.iter().flatten().count(), expected.len());
    for (name, kind) in expected {
        let index = loaded
            .program
            .functions
            .iter()
            .position(|f| f.module == module && f.name.value == name)
            .unwrap();
        assert_eq!(leaves[index], Some(kind), "{name}");
    }
    compile_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO).unwrap();

    let files = sources(&[
        (
            "main.cyt",
            "import io; fn main() -> i32 { return io.leaf_signed(); }",
        ),
        ("io.cyt", "pub fn leaf_signed() -> i32 { return 1; }"),
    ]);
    let local =
        load_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO).unwrap();
    assert!(
        cytlus::inspect_test_io(&local)
            .unwrap()
            .0
            .iter()
            .all(Option::is_none)
    );
    compile_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO).unwrap();
}

#[test]
fn io_print_checked_instances_and_empty_lines_never_emit_placeholders() {
    for (body, expected) in [
        ("io.print(42);", IoLeaf::Signed),
        ("let item = true; io.print_ref(&item);", IoLeaf::Bool),
        ("io.println();", IoLeaf::Line),
        ("io.print(42 as u64);", IoLeaf::Unsigned),
        (r#"io.print("hello");"#, IoLeaf::Text),
        (
            "let buf: [u8; 1] = [1]; io.print_bytes(&buf);",
            IoLeaf::Bytes,
        ),
        ("io.flush();", IoLeaf::Flush),
    ] {
        let root = format!("import io; fn main() -> i32 {{ {body} return 0; }}");
        let files = sources(&[("main.cyt", &root)]);
        let loaded =
            load_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO)
                .unwrap();
        let (leaves, kept) = cytlus::inspect_test_io(&loaded).unwrap();
        let selected: Vec<_> = leaves
            .into_iter()
            .enumerate()
            .filter(|(id, _)| kept.keeps_function(FunctionId(*id)))
            .filter_map(|(_, kind)| kind)
            .collect();
        assert_eq!(selected, [expected], "{body}");
        let c = compile_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO)
            .unwrap_or_else(|failure| panic!("{:?}", messages(&failure.diagnostics)));
        assert_eq!(c.matches("switch (").count(), 1, "{body}\n{c}");
        assert_runtime_sections(&c, &reached(&root).1);
        // The stand-in bodies discard their parameters as statements.
        assert!(
            !c.lines()
                .any(|line| ["value;", "dest;", "line;", "data.len;"].contains(&line.trim())),
            "{body}\n{c}"
        );
    }
}

const RUNTIME_HELPERS: [&str; 12] = [
    "cytlus_io_write_bytes",
    "cytlus_io_flush",
    "cytlus_io_write_unsigned",
    "cytlus_io_write_signed",
    "cytlus_io_write_bool",
    "cytlus_io_write_newline",
    "cytlus_io_validate_utf8",
    "cytlus_io_float_digits",
    "cytlus_io_write_f32",
    "cytlus_io_write_f64",
    "cytlus_io_encode_utf8",
    "cytlus_io_write_char",
];

fn assert_runtime_sections(c: &str, needs: &IoRuntimeNeeds) {
    let wanted = [
        needs.write_bytes,
        needs.flush,
        needs.unsigned_fmt,
        needs.signed_fmt,
        needs.bool_fmt,
        needs.newline,
        needs.utf8_validate,
        needs.f32_fmt || needs.f64_fmt,
        needs.f32_fmt,
        needs.f64_fmt,
        needs.encode_utf8,
        needs.char_fmt,
    ];
    for (helper, wanted) in RUNTIME_HELPERS.into_iter().zip(wanted) {
        assert_eq!(c.contains(&format!("{helper}(")), wanted, "{helper}\n{c}");
    }
    assert!(!c.contains("cytlus-io:"), "{c}");
    assert_eq!(c.contains("// IO Runtime"), needs.needs_any(), "{c}");
}

const RUN_PRELUDE: &str = "import std;
import io;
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
";

/// Builds the C with GCC and every warning as an error, runs it, and returns (exit, stdout, stderr).
fn run_generated(c: &str) -> (i32, Vec<u8>, Vec<u8>) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static CASE: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "cytlus-io-print-{}-{}",
        std::process::id(),
        CASE.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("main.c");
    let exe = dir.join("main.exe");
    std::fs::write(&source, c).unwrap();
    let build = std::process::Command::new("gcc")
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
        .expect("gcc must be on PATH");
    assert!(
        build.status.success(),
        "{}\n{c}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = std::process::Command::new(&exe).output().unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    (run.status.code().unwrap(), run.stdout, run.stderr)
}

#[test]
fn io_print_each_leaf_runs_with_only_its_runtime() {
    let native: &[u8] = if cfg!(windows) { b"\r\n" } else { b"\n" };
    let cases: [(&str, i32, &[u8], &[u8]); 9] = [
        (
            r#"return code(io.print("Hello, World!"));"#,
            0,
            b"Hello, World!",
            b"",
        ),
        ("return code(io.eprint(-42));", 0, b"", b"-42"),
        (
            "let v: u64 = 18446744073709551615; return code(io.print(v));",
            0,
            b"18446744073709551615",
            b"",
        ),
        ("return code(io.eprint(false));", 0, b"", b"false"),
        ("return code(io.println());", 0, native, b""),
        (
            "return code(io.eprintln_with(io.Newline::CrLf()));",
            0,
            b"",
            b"\r\n",
        ),
        (
            "let buf: [u8; 5] = [65, 0, 13, 10, 66]; return code(io.print_bytes(&buf));",
            0,
            b"A\0\r\nB",
            b"",
        ),
        (
            "let buf: [u8; 2] = [65, 255]; return code(io.print_bytes(&buf));",
            1,
            b"",
            b"",
        ),
        ("return code(io.flush());", 0, b"", b""),
    ];
    for (body, exit, stdout, stderr) in cases {
        let root = format!("{RUN_PRELUDE}fn main() -> i32 {{ {body} }}");
        let files = sources(&[("main.cyt", &root)]);
        let c = compile_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO)
            .unwrap_or_else(|failure| panic!("{body}: {:?}", messages(&failure.diagnostics)));
        assert_runtime_sections(&c, &reached(&root).1);
        assert_eq!(
            run_generated(&c),
            (exit, stdout.to_vec(), stderr.to_vec()),
            "{body}"
        );
    }
}

#[test]
fn io_print_char_writes_utf8_bytes_through_every_output_function() {
    let native: &[u8] = if cfg!(windows) { b"\r\n" } else { b"\n" };
    for literal in ["'A'", "'\u{e9}'", "'\u{3042}'", "'\u{1f600}'", "'\\0'"] {
        let ch = literal.trim_matches('\'');
        let bytes = if ch == "\\0" {
            vec![0]
        } else {
            ch.as_bytes().to_vec()
        };
        let root = format!(
            "{RUN_PRELUDE}fn show<T: io.Print>(x: T) -> i32 {{ return code(io.print(x)); }}
fn main() -> i32 {{
    let c: char = {literal};
    let lf = io.Newline::Lf();
    let r = code(io.print(c)) + code(io.println(c)) + code(io.println_with(c, lf))
        + code(io.print_ref(&c)) + code(io.println_ref(&c, lf)) + show::<char>(c);
    let e = code(io.eprint(c)) + code(io.eprintln(c)) + code(io.eprintln_with(c, lf))
        + code(io.eprint_ref(&c)) + code(io.eprintln_ref(&c, lf));
    return r + e;
}}"
        );
        let files = sources(&[("main.cyt", &root)]);
        let c = compile_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO)
            .unwrap_or_else(|failure| panic!("{literal}: {:?}", messages(&failure.diagnostics)));
        assert_runtime_sections(&c, &reached(&root).1);
        let with = |tail: &[&[u8]]| {
            let mut out = Vec::new();
            for part in tail {
                out.extend_from_slice(&bytes);
                out.extend_from_slice(part);
            }
            out
        };
        let stdout = with(&[b"", native, b"\n", b"", b"\n", b""]);
        let stderr = with(&[b"", native, b"\n", b"", b"\n"]);
        assert_eq!(run_generated(&c), (0, stdout, stderr), "{literal}");
    }
}

#[test]
fn io_print_unused_io_import_matches_output_without_it() {
    let main = "#[export] fn add(a: i32, b: i32) -> i32 { return a + b; }
fn main() -> i32 { return add(1, 2); }";
    let with_import = format!("import io;\n{main}");
    let header = |root: &str| {
        let output = compile_program_with_header(
            "main.cyt",
            &sources(&[("main.cyt", root)]),
            TargetProfile::Hosted,
        )
        .unwrap();
        (output.c, output.header)
    };
    let without = header(main);
    assert_eq!(header(&with_import), without);
    let memory = |source| {
        compile(CompileInput {
            source_name: "main.cyt",
            source,
        })
        .unwrap()
    };
    assert_eq!(memory(&with_import), without.0);
    let cli = |root: &str| run_cli(&[("main.cyt", root)], false, true);
    let (exit, stdout, stderr, written) = cli(&with_import);
    assert_eq!((exit, stderr.as_str()), (0, ""));
    assert_eq!((stdout, written), {
        let (_, stdout, _, written) = cli(main);
        (stdout, written)
    });
}

fn reached(root: &str) -> (Vec<IoLeaf>, IoRuntimeNeeds) {
    let files = sources(&[("main.cyt", root)]);
    let loaded =
        load_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO).unwrap();
    let (leaves, kept) =
        cytlus::inspect_test_io(&loaded).unwrap_or_else(|errors| panic!("{:?}", messages(&errors)));
    let mut selected: Vec<_> = leaves
        .into_iter()
        .enumerate()
        .filter(|(id, _)| kept.keeps_function(FunctionId(*id)))
        .filter_map(|(_, kind)| kind)
        .collect();
    selected.sort();
    (selected, kept.io_needs())
}

#[test]
fn io_print_runtime_needs_follow_direct_empty_line_and_trait_paths() {
    let none = IoRuntimeNeeds::default();
    let write = IoRuntimeNeeds {
        write_bytes: true,
        ..none
    };
    let cases = [
        (
            "io.flush();",
            vec![IoLeaf::Flush],
            IoRuntimeNeeds {
                flush: true,
                ..none
            },
        ),
        (
            "let buf: [u8; 2] = [1, 2]; io.eprint_bytes(&buf);",
            vec![IoLeaf::Bytes],
            IoRuntimeNeeds {
                utf8_validate: true,
                ..write
            },
        ),
        (
            "io.println();",
            vec![IoLeaf::Line],
            IoRuntimeNeeds {
                newline: true,
                ..write
            },
        ),
        (
            "io.eprintln_with(io.Newline::Lf());",
            vec![IoLeaf::Line],
            IoRuntimeNeeds {
                newline: true,
                ..write
            },
        ),
        (
            "io.print(42);",
            vec![IoLeaf::Signed],
            IoRuntimeNeeds {
                signed_fmt: true,
                ..write
            },
        ),
        (
            "io.print(true);",
            vec![IoLeaf::Bool],
            IoRuntimeNeeds {
                bool_fmt: true,
                ..write
            },
        ),
        (
            "io.print('a');",
            vec![IoLeaf::Char],
            IoRuntimeNeeds {
                char_fmt: true,
                encode_utf8: true,
                ..write
            },
        ),
        (r#"io.print("hi");"#, vec![IoLeaf::Text], write),
        (
            "show::<u16>(7);",
            vec![IoLeaf::Unsigned],
            IoRuntimeNeeds {
                unsigned_fmt: true,
                ..write
            },
        ),
        (
            "io.println(Item { n: -1 });",
            vec![IoLeaf::Signed, IoLeaf::Line],
            IoRuntimeNeeds {
                signed_fmt: true,
                newline: true,
                ..write
            },
        ),
        (
            "io.flush(); io.print(1);",
            vec![IoLeaf::Signed, IoLeaf::Flush],
            IoRuntimeNeeds {
                signed_fmt: true,
                flush: true,
                ..write
            },
        ),
        ("", vec![], none),
    ];
    for (body, leaves, needs) in cases {
        let root = format!(
            "import std;
import io;
struct Item {{ n: i32 }}
impl io.Print for Item {{
    fn write(value: &Self, dest: io.Stream) -> std.Result<Unit, io.Error> {{
        dest;
        return io.print(value.n);
    }}
}}
fn show<T: io.Print>(x: T) {{
    io.print(x);
}}
fn main() -> i32 {{ {body} return 0; }}"
        );
        assert_eq!(reached(&root), (leaves, needs), "{body}");
        assert_eq!(needs.needs_any(), !body.is_empty(), "{body}");
    }
}

#[test]
fn io_print_unused_import_and_dead_functions_add_no_runtime_needs() {
    assert_eq!(
        reached("import io; fn main() -> i32 { return 0; }"),
        (vec![], IoRuntimeNeeds::default())
    );
    let files = sources(&[
        (
            "main.cyt",
            "import io; import lib; fn main() -> i32 { return 0; }",
        ),
        (
            "lib.cyt",
            "import io; fn dead() { io.print(1); io.println(); io.flush(); } pub fn unused() { dead(); }",
        ),
    ]);
    let loaded =
        load_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO).unwrap();
    let (_, kept) = cytlus::inspect_test_io(&loaded).unwrap();
    assert!(!kept.io_needs().needs_any());
}

#[test]
fn io_print_ref_checks_mutable_overlap_before_generation() {
    let root = "import io; import std;
fn change(x: &mut i32) -> i32 { x = 2; return x; }
fn check(x: i32, result: std.Result<Unit, io.Error>) { x; result; }
fn main() -> i32 {
    let mut n = 1;
    check(change(&mut n), io.print_ref(&n));
    return 0;
}";
    assert_eq!(
        candidate_errors(root, BUNDLED_IO, None),
        ["place overlaps a mutable reference call in the same full expression"]
    );
}

fn assert_types_with_bundled_io(root: &str) {
    let files = sources(&[("main.cyt", root)]);
    let loaded =
        load_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO).unwrap();
    cytlus::inspect_test_io(&loaded).unwrap_or_else(|errors| panic!("{:?}", messages(&errors)));
}

#[test]
fn io_print_infers_integer_literals_for_both_streams() {
    assert_types_with_bundled_io(
        "import io;
fn main() -> i32 {
    io.print(42);
    io.eprint(42);
    return 0;
}
",
    );
}

#[test]
fn io_print_every_builtin_type_by_value_borrow_and_generic_wrapper() {
    let cases = [
        ("i8", "-8"),
        ("i16", "-16"),
        ("i32", "-32"),
        ("i64", "-64"),
        ("u8", "8"),
        ("u16", "16"),
        ("u32", "32"),
        ("u64", "64"),
        ("bool", "true"),
        ("char", "'a'"),
        ("str", "\"text\""),
    ];
    let mut body = String::new();
    for (ty, literal) in cases {
        body.push_str(&format!(
            "    let v_{ty}: {ty} = {literal};
    io.print(v_{ty});
    io.eprint(v_{ty});
    io.print_ref(&v_{ty});
    io.eprint_ref(&v_{ty});
    show::<{ty}>(v_{ty});
"
        ));
    }
    assert_types_with_bundled_io(&format!(
        "import io;
fn show<T: io.Print>(x: T) {{
    io.print(x);
}}
fn main() -> i32 {{
{body}    return 0;
}}
"
    ));
}

#[test]
fn io_print_move_values_survive_repeated_shared_borrows() {
    assert_types_with_bundled_io(
        "import std;
import io;
#[move]
struct Item { n: i32 }
impl io.Print for Item {
    fn write(x: &Self, dest: io.Stream) -> std.Result<Unit, io.Error> {
        io.write_str(\"Item(\", dest);
        io.Print::<i32>::write(&x.n, dest);
        return io.write_str(\")\", dest);
    }
}
fn consume(item: Item) -> i32 {
    return item.n;
}
fn main() -> i32 {
    let item = Item { n: 3 };
    io.print_ref(&item);
    io.eprint_ref(&item);
    io.print_ref(&item);
    io.eprint_ref(&item);
    return consume(item);
}
",
    );
}

#[test]
fn io_print_line_bytes_and_flush_return_unit_results() {
    assert_types_with_bundled_io(
        "import std;
import io;
fn check(result: std.Result<Unit, io.Error>) {
    result;
}
fn main() -> i32 {
    let n: i32 = 42;
    check(io.println(n));
    check(io.eprintln(true));
    check(io.println_with(n, io.Newline::Lf()));
    check(io.eprintln_with(n, io.Newline::CrLf()));
    check(io.println_ref(&n, io.Newline::Native()));
    check(io.eprintln_ref(&n, io.Newline::Lf()));
    let buf: [u8; 3] = [65, 0, 66];
    check(io.write_bytes(&buf, io.Stream::Err()));
    check(io.print_bytes(&buf));
    check(io.eprint_bytes(&buf));
    check(io.println_bytes(&buf, io.Newline::Lf()));
    check(io.eprintln_bytes(&buf, io.Newline::CrLf()));
    check(io.flush());
    check(io.eflush());
    return 0;
}
",
    );
}

#[test]
fn io_print_empty_line_helpers_reject_direct_external_calls() {
    for (name, args) in [
        ("println_empty", ""),
        ("eprintln_empty", ""),
        ("println_with_empty", "io.Newline::Lf()"),
        ("eprintln_with_empty", "io.Newline::CrLf()"),
    ] {
        let root = format!("import io; fn main() -> i32 {{ io.{name}({args}); return 0; }}");
        assert_eq!(
            candidate_errors(&root, BUNDLED_IO, None),
            [format!("function `{name}` is not public in module `io`")]
        );
    }
}

#[test]
fn io_print_empty_lines_type_check_for_both_streams() {
    assert_types_with_bundled_io(
        "import std;
import io;
fn check(result: std.Result<Unit, io.Error>) {
    result;
}
fn main() -> i32 {
    check(io.println());
    check(io.eprintln());
    check(io.println_with(io.Newline::Lf()));
    check(io.eprintln_with(io.Newline::CrLf()));
    return 0;
}
",
    );
}

#[test]
fn io_print_misused_empty_lines_and_unsupported_values_are_diagnosed_in_order() {
    let lines = [
        (
            "io.println::<i32>();",
            "<i32>",
            "only generic functions accept explicit type arguments",
        ),
        (
            "io.println_with::<i32>(io.Newline::Lf());",
            "<i32>",
            "only generic functions accept explicit type arguments",
        ),
        (
            "io.print();",
            "print",
            "`print` takes 1 argument(s) but 0 were supplied",
        ),
        (
            "io.eprint(1, 2);",
            "eprint",
            "`eprint` takes 1 argument(s) but 2 were supplied",
        ),
        (
            "io.println(1, 2);",
            "println",
            "`println` takes 0 or 1 argument(s) but 2 were supplied",
        ),
        (
            "io.eprintln_with();",
            "eprintln_with",
            "`eprintln_with` takes 1 or 2 argument(s) but 0 were supplied",
        ),
        (
            "io.println_with(1, io.Newline::Lf(), 3);",
            "println_with",
            "`println_with` takes 1 or 2 argument(s) but 3 were supplied",
        ),
        (
            "io.eprintln_empty();",
            "eprintln_empty",
            "function `eprintln_empty` is not public in module `io`",
        ),
        (
            "io.eprintln(n);",
            "io",
            "C integer type `c_int` can only be used at the C boundary and in local variables; convert with `as`",
        ),
        (
            "io.println(Item { n: 1 });",
            "io",
            "`Item` does not implement `Print`",
        ),
    ];
    let mut root =
        "import io;\nstruct Item { n: i32 }\nfn main() -> i32 {\n    let n = 1 as c_int;\n"
            .to_owned();
    let mut expected = Vec::new();
    for (line, anchor, message) in lines {
        expected.push((
            message.to_owned(),
            root.len() + 4 + line.find(anchor).unwrap(),
        ));
        root.push_str(&format!("    {line}\n"));
    }
    root.push_str("    return 0;\n}\n");
    let files = sources(&[("main.cyt", &root)]);
    let failure =
        compile_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO)
            .unwrap_err();
    assert_eq!(messages(&failure.diagnostics), expected);
}

/// Every public entry rejects `root` with exactly `expected`, and the CLI writes no C.
fn assert_public_rejects(root: &str, expected: Vec<(String, usize)>) {
    let files = [("main.cyt", root)];
    let results = assert_entries_agree(root, &files);
    assert_eq!(results[0], Err(expected), "{root}");
    assert_cli_agrees(&files, &results);
}

/// Builds `main` from `setup` and one call per line; each line expects one diagnostic at its anchor.
fn assert_calls_rejected(items: &str, setup: &str, lines: &[(&str, &str, &str)]) {
    let mut root = format!("import io;\n{items}fn main() -> i32 {{\n{setup}");
    let mut expected = Vec::new();
    for (line, anchor, message) in lines {
        expected.push((
            (*message).to_owned(),
            root.len() + 4 + line.find(anchor).unwrap(),
        ));
        root.push_str(&format!("    {line}\n"));
    }
    root.push_str("    return 0;\n}\n");
    assert_public_rejects(&root, expected);
}

#[test]
fn io_print_public_entries_reject_unsupported_values_at_each_call() {
    let c_int = "C integer type `c_int` can only be used at the C boundary and in local variables; convert with `as`";
    assert_calls_rejected(
        "struct Plain { n: i32 }\nenum Bare { A }\n",
        "    let c = 1 as c_int;\n    let b = Bare::A();\n",
        &[
            ("io.print(c);", "io", c_int),
            ("io.eprintln_ref(&c, io.Newline::Lf());", "io", c_int),
            (
                "io.print(Plain { n: 1 });",
                "io",
                "`Plain` does not implement `Print`",
            ),
            (
                "io.eprintln(Plain { n: 2 });",
                "io",
                "`Plain` does not implement `Print`",
            ),
            (
                "io.eprint_ref(&b);",
                "io",
                "`Bare` does not implement `Print`",
            ),
            (
                "io.println_with(b, io.Newline::CrLf());",
                "io",
                "`Bare` does not implement `Print`",
            ),
        ],
    );
}

#[test]
fn io_print_public_entries_reject_wrong_argument_counts() {
    let lines: Vec<(&str, &str, String)> = [
        ("io.print();", "print", "1", 0),
        ("io.print(1, 2);", "print", "1", 2),
        ("io.eprint();", "eprint", "1", 0),
        ("io.print_ref(&n, &n);", "print_ref", "1", 2),
        ("io.println(1, 2);", "println", "0 or 1", 2),
        ("io.eprintln(1, 2);", "eprintln", "0 or 1", 2),
        ("io.println_with();", "println_with", "1 or 2", 0),
        (
            "io.println_with(1, io.Newline::Lf(), 3);",
            "println_with",
            "1 or 2",
            3,
        ),
        (
            "io.eprintln_with(1, io.Newline::Lf(), 3);",
            "eprintln_with",
            "1 or 2",
            3,
        ),
    ]
    .into_iter()
    .map(|(line, name, takes, given)| {
        let message = format!("`{name}` takes {takes} argument(s) but {given} were supplied");
        (line, name, message)
    })
    .collect();
    let lines: Vec<_> = lines.iter().map(|(l, a, m)| (*l, *a, m.as_str())).collect();
    assert_calls_rejected("", "    let n = 1;\n", &lines);
}

#[test]
fn io_print_public_entries_reject_user_str_impls() {
    for root in [
        "import io;
impl io.Print for str {
    fn write(v: &Self, dest: io.Stream) -> std.Result<Unit, io.Error> { return io.write_str(v, dest); }
}
fn main() -> i32 { return 0; }
",
        "import io;
trait Mine { fn mine(v: &Self); }
impl Mine for str { fn mine(v: &Self) { v; } }
fn main() -> i32 { io.print(\"x\"); return 0; }
",
    ] {
        let at = root.find("for str").unwrap() + "for ".len();
        assert_public_rejects(
            root,
            vec![("impl requires a concrete implementation type".to_owned(), at)],
        );
    }
}

#[test]
fn io_print_public_entries_reject_borrowing_a_mutably_borrowed_place() {
    let root = "import io; import std;
fn change(x: &mut i32) -> i32 { x = 2; return x; }
fn check(x: i32, result: std.Result<Unit, io.Error>) { x; result; }
fn main() -> i32 {
    let mut n = 1;
    check(change(&mut n), io.print_ref(&n));
    check(change(&mut n), io.eprintln_ref(&n, io.Newline::Lf()));
    return 0;
}
";
    let message = "place overlaps a mutable reference call in the same full expression";
    let expected = root
        .match_indices("(&n")
        .map(|(at, _)| (message.to_owned(), at + 1))
        .collect();
    assert_public_rejects(root, expected);
}

#[test]
fn io_print_reentry_with_another_type_is_rejected_but_direct_trait_write_runs() {
    for wrapper in ["print", "eprint"] {
        let item = |body: &str| {
            format!(
                "import io;
struct S {{ n: i32 }}
impl io.Print for S {{
    fn write(x: &Self, dest: io.Stream) -> std.Result<Unit, io.Error> {{
        {body}
    }}
}}
fn main() -> i32 {{ io.{wrapper}(S {{ n: 7 }}); return 0; }}
"
            )
        };
        let call = format!("io.{wrapper}(x.n)");
        let reentry = item(&format!("dest;\n        return {call};"));
        let files = [("main.cyt", reentry.as_str())];
        let results = assert_entries_agree(&reentry, &files);
        let errors = results[0].clone().unwrap_err();
        assert_eq!(errors.len(), 1, "{errors:?}");
        let (message, at) = &errors[0];
        assert!(
            message.starts_with(&format!(
                "generic function re-entry with different type arguments: {wrapper}::<S>"
            )) && message.ends_with(&format!("-> {wrapper}::<i32>")),
            "{message}"
        );
        assert_eq!(*at, reentry.find(&call).unwrap());
        let (exit, stdout, stderr, _) = run_cli(&files, false, false);
        assert_eq!((exit, stdout.len()), (1, 0), "{stderr}");
        assert!(stderr.contains("generic function re-entry"), "{stderr}");

        let direct = item("return io.Print::<i32>::write(&x.n, dest);");
        let files = [("main.cyt", direct.as_str())];
        let results = assert_entries_agree(&direct, &files);
        let c = results[0].clone().unwrap_or_else(|e| panic!("{e:?}"));
        assert_cli_agrees(&files, &results);
        let streams = if wrapper == "print" {
            (b"7".to_vec(), Vec::new())
        } else {
            (Vec::new(), b"7".to_vec())
        };
        assert_eq!(run_generated(&c), (0, streams.0, streams.1));
    }
}

#[test]
fn io_print_local_io_never_redirects_empty_lines() {
    let local = "pub fn println(x: i32) -> i32 { return x; }
pub fn println_empty() -> i32 { return 0; }
";
    let root = "import io; fn main() -> i32 { return io.println(); }";
    let expected = vec![(
        "`println` takes 1 argument(s) but 0 were supplied".to_owned(),
        root.find("println").unwrap(),
    )];
    for candidate in [IO_CANDIDATE, BUNDLED_IO] {
        let files = sources(&[("main.cyt", root), ("io.cyt", local)]);
        let failure =
            compile_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, candidate)
                .unwrap_err();
        assert_eq!(messages(&failure.diagnostics), expected);
    }
}

#[test]
fn io_print_invalid_empty_line_declarations_stop_generation() {
    for candidate in [
        BUNDLED_IO.replace("fn println_empty()", "fn println_blank()"),
        BUNDLED_IO.replace("fn eprintln_empty()", "pub fn eprintln_empty()"),
        BUNDLED_IO.replace(
            "fn println_with_empty(line: Newline)",
            "fn println_with_empty(line: Stream)",
        ),
        BUNDLED_IO.replace(
            "fn eprintln_with_empty(line: Newline)",
            "fn eprintln_with_empty()",
        ),
        BUNDLED_IO.replace(
            "fn println_with<T: Print>(x: T, line: Newline)",
            "fn println_with<T: Print>(x: T, line: Stream)",
        ),
        BUNDLED_IO.replace("pub fn eprintln<T: Print>", "fn eprintln<T: Print>"),
        format!(
            "{BUNDLED_IO}\nfn println_empty() -> std.Result<Unit, Error> {{ return leaf_flush(Stream::Out()); }}"
        ),
    ] {
        let errors = candidate_errors(SIMPLE_ROOT, &candidate, None);
        assert!(
            errors
                .iter()
                .any(|e| e == "internal error: inconsistent bundled io declarations"),
            "{errors:?}"
        );
    }
}

#[test]
fn io_print_windows_names_remain_available_without_a_writer() {
    for (root, other) in [
        ("import io; #[export] fn close() {}", ""),
        (
            "import lib; #[export] fn close() {}",
            "import io; fn dead() { io.print(1); }",
        ),
    ] {
        let files = sources(&[("main.cyt", root), ("lib.cyt", other)]);
        let c = compile_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO)
            .unwrap();
        assert!(c.contains("void close(void)"), "{c}");
        for absent in [
            "#include <io.h>",
            "#include <fcntl.h>",
            "cytlus_io_write_bytes",
        ] {
            assert!(!c.contains(absent), "{c}");
        }
    }
}

#[test]
fn io_print_writer_rejects_fixed_crt_names_before_placeholder_generation() {
    let root = r#"import io;
extern "C" fn close();
#[export] fn O_BINARY() { close(); io.print(1); }
"#;
    let files = sources(&[("main.cyt", root)]);
    let failure =
        compile_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO)
            .unwrap_err();
    assert_eq!(failure.diagnostics.len(), 2, "{:?}", failure.diagnostics);
    for (d, name) in failure.diagnostics.iter().zip(["close", "O_BINARY"]) {
        assert_eq!(
            d.message,
            format!("fixed C name `{name}` conflicts with a Windows CRT header name")
        );
        let start = root.find(name).unwrap();
        assert_eq!(
            d.span,
            cytlus::diagnostic::Span::new(start, start + name.len())
        );
    }
}

#[test]
fn io_print_preserves_existing_stdio_fixed_name_diagnostics() {
    for body in ["", "io.flush();"] {
        for (decl, name, expected) in [
            (
                "#[export] fn fflush() {}",
                "fflush",
                "exported function names must be unreserved ASCII C symbols, starting with a letter and at most 31 characters",
            ),
            (
                "extern \"C\" fn stdout();",
                "stdout",
                "`stdout` is a macro from a C header the generated code includes and cannot be used as a function name",
            ),
        ] {
            let root = format!("import io; {decl} fn main() {{ {body} }}");
            let files = sources(&[("main.cyt", &root)]);
            let failure =
                compile_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO)
                    .unwrap_err();
            assert_eq!(failure.diagnostics.len(), 1, "{:?}", failure.diagnostics);
            let d = &failure.diagnostics[0];
            let start = root.find(name).unwrap();
            assert_eq!(
                d.span,
                cytlus::diagnostic::Span::new(start, start + name.len())
            );
            assert_eq!(d.message, expected);
        }
    }
}

#[test]
fn io_print_pre_release_exports() {
    let root = format!("{RUN_PRELUDE}{}", include_str!("io_print/pre_release.cyt"));
    let files = sources(&[("main.cyt", &root)]);
    let c = compile_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO)
        .unwrap_or_else(|failure| panic!("{:?}", messages(&failure.diagnostics)));
    assert_runtime_sections(&c, &reached(&root).1);
    if let Some(path) = std::env::var_os("CYTLUS_IO_TEST_C") {
        std::fs::write(path, c).unwrap();
    }
}

#[test]
fn io_print_float_private_leaves_are_lowered_through_private_probes() {
    for (ty, other) in [("f32", "f64"), ("f64", "f32")] {
        let candidate = format!(
            "{BUNDLED_IO}\npub fn probe(value: {ty}, dest: Stream) -> std.Result<Unit, Error> {{ return leaf_{ty}(value, dest); }}"
        );
        let root = format!(
            "{RUN_PRELUDE} fn main() -> i32 {{ return code(io.probe(1.5, io.Stream::Out())); }}"
        );
        let files = sources(&[("main.cyt", &root)]);
        let c = compile_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, &candidate)
            .unwrap_or_else(|failure| panic!("{:?}", messages(&failure.diagnostics)));
        for helper in ["write_bytes", "float_digits", &format!("write_{ty}")] {
            assert!(
                c.contains(&format!("cytlus_io_{helper}(")),
                "{ty}: {helper}"
            );
        }
        assert!(!c.contains(&format!("cytlus_io_write_{other}(")), "{c}");
        assert!(
            !c.lines()
                .any(|line| ["value;", "dest;"].contains(&line.trim())),
            "{c}"
        );
        assert_eq!(run_generated(&c), (0, b"1.5".to_vec(), Vec::new()));
    }
}

#[test]
fn io_print_float_leaves_reject_malformed_bundled_declarations() {
    for (ty, wrong) in [("f32", "f64"), ("f64", "f32")] {
        let name = format!("leaf_{ty}");
        let signature = format!("fn {name}(value: {ty}, dest: Stream) -> std.Result<Unit, Error>");
        let tail = &BUNDLED_IO[BUNDLED_IO.find(&signature).unwrap()..];
        let declaration = &tail[..=tail.find('}').unwrap()];
        for candidate in [
            BUNDLED_IO.replace(declaration, ""),
            format!("{BUNDLED_IO}\n{declaration}"),
            BUNDLED_IO.replace(
                &signature,
                &signature.replace(&name, &format!("{name}_other")),
            ),
            BUNDLED_IO.replace(
                &signature,
                &signature.replace(&format!("value: {ty}"), &format!("value: {wrong}")),
            ),
            BUNDLED_IO.replace(
                &signature,
                &signature.replace(&format!("value: {ty}"), &format!("value: &{ty}")),
            ),
            BUNDLED_IO.replace(
                &signature,
                &signature.replace("dest: Stream", "dest: Newline"),
            ),
            BUNDLED_IO.replace(
                &signature,
                &signature.replace("std.Result<Unit, Error>", "std.Result<bool, Error>"),
            ),
            BUNDLED_IO.replace(&signature, &format!("pub {signature}")),
        ] {
            assert_ne!(candidate, BUNDLED_IO);
            let errors = candidate_errors(SIMPLE_ROOT, &candidate, None);
            assert!(
                errors
                    .iter()
                    .any(|e| e == "internal error: inconsistent bundled io declarations"),
                "{ty}: {errors:?}"
            );
        }
    }
}

#[test]
fn io_print_float_shared_helpers_are_collision_safe_and_only_reached_when_used() {
    let files = sources(&[("main.cyt", SIMPLE_ROOT)]);
    let unused = compile_program("main.cyt", &files, TargetProfile::Hosted).unwrap();
    assert_runtime_sections(&unused, &IoRuntimeNeeds::default());

    let names: Vec<_> = [
        "write_bytes",
        "write_f32",
        "write_f64",
        "float_digits",
        "float_digits_big",
        "float_digits_set",
        "float_digits_shift",
        "float_digits_mul",
        "float_digits_pow10",
        "float_digits_cmp",
        "float_digits_add",
        "float_digits_sub",
        "float_digits_generate",
        "float_digits_format",
    ]
    .into_iter()
    .map(|suffix| format!("cytlus_io_{suffix}"))
    .collect();
    let collisions = names
        .iter()
        .map(|name| format!("#[export] fn {name}() -> i32 {{ return 0; }}"))
        .collect::<Vec<_>>()
        .join("\n");
    let root = format!(
        "{RUN_PRELUDE}\n{collisions}\nfn show<T: io.Print>(value: T) -> std.Result<Unit, io.Error> {{ return io.eprint(value); }}\nfn main() -> i32 {{ let x: f32 = 0.1; io.println(1.5); return code(show::<f32>(x)); }}"
    );
    let files = sources(&[("main.cyt", &root)]);
    let loaded =
        load_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO).unwrap();
    let (_, kept) = cytlus::inspect_test_io(&loaded).unwrap();
    assert_eq!(
        kept.io_needs(),
        IoRuntimeNeeds {
            f32_fmt: true,
            f64_fmt: true,
            write_bytes: true,
            newline: true,
            ..Default::default()
        }
    );
    let c = compile_program("main.cyt", &files, TargetProfile::Hosted)
        .unwrap_or_else(|failure| panic!("{:?}", messages(&failure.diagnostics)));
    for name in names {
        let renamed = if name.ends_with("_big") {
            format!("}} {name}_0;")
        } else if name.ends_with("_generate") {
            // Exported declarations select the existing 31-character C naming limit.
            "cytlus_io_float_digits_genera_0(".to_owned()
        } else {
            format!("{name}_0(")
        };
        assert!(c.contains(&renamed), "{name}: {c}");
    }
    assert_eq!(c.matches("static int cytlus_io_float_digits_0(").count(), 1);
    let digits = c.find("static int cytlus_io_float_digits_0(").unwrap();
    let f32 = c.find("static int cytlus_io_write_f32_0(").unwrap();
    let f64 = c.find("static int cytlus_io_write_f64_0(").unwrap();
    assert!(digits < f32 && f32 < f64, "{c}");
    assert_eq!(
        run_generated(&c),
        (
            0,
            if cfg!(windows) {
                b"1.5\r\n".to_vec()
            } else {
                b"1.5\n".to_vec()
            },
            b"0.1".to_vec()
        )
    );
}

#[test]
fn io_print_float_public_functions_accept_both_widths_and_generic_borrows() {
    let native: &[u8] = if cfg!(windows) { b"\r\n" } else { b"\n" };
    let expected = [b"0.10.1".as_slice(), native, b"0.1\r\n0.10.1\n0.10.1"].concat();
    for ty in ["f32", "f64"] {
        let root = format!(
            "{RUN_PRELUDE}
fn show<T: io.Print>(value: T) -> std.Result<Unit, io.Error> {{
    io.print_ref(&value)?;
    return io.eprint_ref(&value);
}}
fn emit(value: {ty}) -> std.Result<Unit, io.Error> {{
    io.print(value)?;
    io.eprint(value)?;
    io.println(value)?;
    io.eprintln(value)?;
    io.println_with(value, io.Newline::CrLf())?;
    io.eprintln_with(value, io.Newline::CrLf())?;
    io.print_ref(&value)?;
    io.eprint_ref(&value)?;
    io.println_ref(&value, io.Newline::Lf())?;
    io.eprintln_ref(&value, io.Newline::Lf())?;
    show(value)?;
    return show::<{ty}>(value);
}}
fn main() -> i32 {{ let value: {ty} = 0.1; return code(emit(value)); }}"
        );
        let files = [("main.cyt", root.as_str())];
        let results = assert_entries_agree(&root, &files);
        let c = results[0]
            .as_ref()
            .unwrap_or_else(|errors| panic!("{ty}: {errors:?}"));
        assert_eq!(
            results[1],
            Err(vec![("module file `io.cyt` was not found".into(), 19)])
        );
        assert_cli_agrees(&files, &results);
        assert_eq!(
            run_generated(c),
            (0, expected.clone(), expected.clone()),
            "{ty}"
        );
    }
}

#[test]
fn io_print_float_unsuffixed_literal_uses_f64_and_freestanding_stays_unresolved() {
    let root = "import io;\nfn main() -> i32 { io.print(1.5); return 0; }";
    let files = [("main.cyt", root)];
    let results = assert_entries_agree(root, &files);
    let c = results[0]
        .as_ref()
        .unwrap_or_else(|errors| panic!("{errors:?}"));
    assert!(c.contains("cytlus_io_write_f64("), "{c}");
    assert!(!c.contains("cytlus_io_write_f32("), "{c}");
    assert_eq!(
        results[1],
        Err(vec![("module file `io.cyt` was not found".into(), 7)])
    );
    assert_cli_agrees(&files, &results);
    assert_eq!(run_generated(c), (0, b"1.5".to_vec(), Vec::new()));
}

#[test]
fn io_print_float_public_runtime_is_reachable_only_for_each_width() {
    for (ty, other) in [("f32", "f64"), ("f64", "f32")] {
        let root = format!(
            "import lib;
{RUN_PRELUDE}fn main() -> i32 {{ let value: {ty} = 0.1; return code(io.print(value)); }}"
        );
        let dead = format!("import io; fn unused(value: {other}) {{ io.eprint(value); }}");
        let files = sources(&[("main.cyt", &root), ("lib.cyt", &dead)]);
        let loaded =
            load_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, BUNDLED_IO)
                .unwrap();
        let (_, kept) = cytlus::inspect_test_io(&loaded).unwrap();
        let needs = kept.io_needs();
        assert_eq!(
            needs,
            IoRuntimeNeeds {
                write_bytes: true,
                f32_fmt: ty == "f32",
                f64_fmt: ty == "f64",
                ..Default::default()
            }
        );
        let c = compile_program("main.cyt", &files, TargetProfile::Hosted).unwrap();
        assert_runtime_sections(&c, &needs);
        assert_eq!(run_generated(&c), (0, b"0.1".to_vec(), Vec::new()));
    }
}
