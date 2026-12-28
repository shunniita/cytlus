//! 文書の例を抽出し、試験用の入口で C にして実行します。
use super::{PROFILES, files, resolve_with_test_array};
use crate::diagnostic::render_in;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const ARRAY: [&str; 2] = [
    include_str!("../stdlib/array.cyt"),
    include_str!("../stdlib/array_heap.cyt"),
];

fn check(arguments: &[&Path]) {
    let python = std::env::var_os("CYTLUS_TEST_PYTHON").unwrap_or_else(|| "python3".into());
    let output = Command::new(python)
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/owned_array/docs.py"))
        .args(arguments)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn documented_examples_run_and_missing_releases_are_noticed() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let run = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/owned-array-docs")
        .join(format!("{}-{stamp}", std::process::id()));
    let inputs = run.join("inputs");
    std::fs::create_dir_all(&run).unwrap();
    check(&[Path::new("--extract"), Path::new("--output"), &inputs]);
    let generated = run.join("generated");
    std::fs::create_dir(&generated).unwrap();
    std::fs::copy(
        inputs.join("manifest.json"),
        generated.join("manifest.json"),
    )
    .unwrap();
    for line in std::fs::read_to_string(inputs.join("entries.tsv"))
        .unwrap()
        .lines()
    {
        let (name, stem) = line.split_once('\t').unwrap();
        let profile = PROFILES[usize::from(name == "freestanding")];
        let source =
            std::fs::read_to_string(inputs.join("sources").join(format!("{stem}.cyt"))).unwrap();
        let sources = files(&[("main.cyt", &source)]);
        let compiled = resolve_with_test_array("main.cyt", &sources, profile, ARRAY)
            .and_then(|(loaded, std)| crate::compile_loaded(loaded, std, profile, true));
        let (extension, text) = match compiled {
            Ok(c) => ("c", c),
            Err(failure) => (
                "err",
                failure
                    .diagnostics
                    .iter()
                    .map(|diagnostic| format!("{}\n\n", render_in(&failure.sources, diagnostic)))
                    .collect(),
            ),
        };
        std::fs::write(generated.join(format!("{stem}-{name}.{extension}")), text).unwrap();
    }
    check(&[
        Path::new("--generated"),
        &generated,
        Path::new("--output"),
        &run.join("execution"),
    ]);
}
