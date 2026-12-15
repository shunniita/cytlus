use cytlus::modules::{
    InMemoryModuleSource, compile_program_with_test_io, load_program_with_test_io,
};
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

#[test]
fn io_print_unresolved_io_import_stays_unselected_until_bundled_io_exists() {
    let root = "import io;\nfn main() -> i32 {\n    return 0;\n}\n";
    let results = assert_entries_agree(root, &[("main.cyt", root)]);
    let expected = Err(vec![("module file `io.cyt` was not found".to_owned(), 7)]);
    assert!(
        results.iter().all(|result| *result == expected),
        "{results:?}"
    );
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
    let files = sources(&[("main.cyt", IO_ROOT)]);
    let loaded =
        load_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, IO_CANDIDATE).unwrap();
    let id = loaded.bundled_io_module.unwrap();
    assert_eq!(loaded.sources.files()[id.0].display_path, "/stdlib/io.cyt");
    assert_eq!(loaded.sources.files()[id.0].source, IO_CANDIDATE);
    let c = compile_program_with_test_io("main.cyt", &files, TargetProfile::Hosted, IO_CANDIDATE)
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
