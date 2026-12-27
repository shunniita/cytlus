use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// 公開前の試験と同じ組を、通常の CLI で C にして実行します。
fn run_with_cli(suite: &str) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let parent = std::env::var_os("CYTLUS_OWNED_ARRAY_RUN_ROOT")
        .map_or_else(|| root.join("target/owned-array-runtime"), PathBuf::from);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let run = parent.join(format!("cli-{suite}-{}-{stamp}", std::process::id()));
    let python = std::env::var_os("CYTLUS_TEST_PYTHON").unwrap_or_else(|| "python3".into());
    let output = Command::new(python)
        .arg(root.join("tests/owned_array/runtime.py"))
        .args(["--self-test", "--suite", suite, "--compiler"])
        .arg(env!("CARGO_BIN_EXE_cytlusc"))
        .arg("--output")
        .arg(&run)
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
fn the_cli_runs_the_same_fixtures_as_the_library_tests() {
    run_with_cli("runtime");
}
