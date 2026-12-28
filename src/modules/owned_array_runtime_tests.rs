use super::{PROFILES, files, resolve_with_test_array};
use crate::TargetProfile;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn read(path: &Path) -> Option<String> {
    path.exists()
        .then(|| std::fs::read_to_string(path).unwrap().replace("\r\n", "\n"))
}

const ARRAY: &str = include_str!("../stdlib/array.cyt");
const HEAP: &str = include_str!("../stdlib/array_heap.cyt");

/// `tests/owned_array/<suite>` の入力を両プロファイルで C にし、固定した期待値で実行します。
fn run_fixture(suite: &str, array: [&str; 2]) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/owned_array");
    let fixtures = root.join(suite);
    let parent = std::env::var_os("CYTLUS_OWNED_ARRAY_RUN_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/owned-array-runtime")
        });
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let run = parent.join(format!("{suite}-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&parent).unwrap();
    std::fs::create_dir(&run).unwrap();
    for (profile, name) in PROFILES.into_iter().zip(["hosted", "freestanding"]) {
        let mut entry = read(&fixtures.join("entry.cyt")).unwrap();
        if profile == TargetProfile::Hosted
            && let Some(hosted) = read(&fixtures.join("hosted.cyt"))
        {
            entry += &hosted;
        }
        let sources = files(&[("main.cyt", &entry)]);
        let c = resolve_with_test_array("main.cyt", &sources, profile, array)
            .and_then(|(loaded, std)| {
                assert!(loaded.sources.bundled_array_module.is_some());
                crate::compile_loaded(loaded, std, profile, true)
            })
            .unwrap_or_else(|failure| {
                panic!("{name}: {:?}; {}", failure.diagnostics, run.display())
            });
        std::fs::write(run.join(format!("{name}.c")), c).unwrap();
    }
    let python = std::env::var_os("CYTLUS_TEST_PYTHON").unwrap_or_else(|| "python3".into());
    let output = Command::new(python)
        .arg(root.join("runtime.py"))
        .args(["--self-test", "--suite", suite, "--generated"])
        .arg(&run)
        .arg("--output")
        .arg(run.join("execution"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}: {}\n{}\n{}",
        run.display(),
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn generated_c_runs_with_fixed_oracles_before_publication() {
    let array = concat!(
        include_str!("../stdlib/array.cyt"),
        "\n",
        include_str!("../../tests/owned_array/runtime/declarations.cyt"),
    );
    run_fixture("runtime", [array, HEAP]);
}

#[test]
fn fixed_regions_stop_through_the_real_trap_without_indexing_or_arithmetic() {
    run_fixture("lifecycle", [ARRAY, HEAP]);
}

#[test]
fn one_body_grows_on_every_source_and_recovers_from_failures() {
    run_fixture("growth", [ARRAY, HEAP]);
}

#[test]
fn elements_are_read_written_and_popped_within_the_length() {
    run_fixture("index", [ARRAY, HEAP]);
}

#[test]
fn whole_and_partial_ranges_reach_slices_and_c_without_a_copy() {
    run_fixture("slices", [ARRAY, HEAP]);
}

#[test]
fn loops_visit_the_length_and_leave_in_order() {
    run_fixture("foreach", [ARRAY, HEAP]);
}

#[test]
fn one_generic_body_runs_every_operation_for_every_element_and_source() {
    run_fixture("generic", [ARRAY, HEAP]);
}

#[test]
fn earlier_reads_finish_before_a_release_and_cleanup_runs_in_reverse() {
    run_fixture("order", [ARRAY, HEAP]);
}

#[test]
fn a_region_is_used_once_at_a_time_and_only_until_it_is_finished() {
    run_fixture("regions", [ARRAY, HEAP]);
}

#[test]
fn arrays_blocks_and_strings_keep_their_own_contents() {
    run_fixture("coexist", [ARRAY, HEAP]);
}
