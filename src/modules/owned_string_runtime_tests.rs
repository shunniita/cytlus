use super::{InMemoryModuleSource, PROFILES, resolve_with_test_string};
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn generated_c_executes_with_fixed_oracles_before_publication() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/owned_string/runtime");
    let parent = std::env::var_os("CYTLUS_OWNED_STRING_RUN_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/owned-string-runtime")
        });
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let run = parent.join(format!("{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&parent).unwrap();
    std::fs::create_dir(&run).unwrap();
    for name in [
        "entry.cyt",
        "declarations.cyt",
        "driver.c",
        "expectations.json",
    ] {
        std::fs::copy(fixtures.join(name), run.join(name)).unwrap();
    }
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "main.cyt",
        include_str!("../../tests/owned_string/runtime/entry.cyt"),
    );
    for profile in PROFILES {
        let (loaded, std) = resolve_with_test_string(
            "main.cyt",
            &sources,
            profile,
            include_str!("../../tests/owned_string/runtime/declarations.cyt"),
        )
        .unwrap_or_else(|failure| {
            panic!("{profile:?}: {:?}; {}", failure.diagnostics, run.display())
        });
        assert!(loaded.sources.bundled_string_module.is_some());
        let c = crate::compile_loaded(loaded, std, profile, true).unwrap_or_else(|failure| {
            panic!("{profile:?}: {:?}; {}", failure.diagnostics, run.display())
        });
        let name = match profile {
            crate::TargetProfile::Hosted => "hosted",
            crate::TargetProfile::Freestanding => "freestanding",
        };
        std::fs::write(run.join(format!("{name}.c")), c).unwrap();
    }
    let python = std::env::var_os("CYTLUS_TEST_PYTHON").unwrap_or_else(|| "python3".into());
    let command = Command::new(python)
        .arg(fixtures.parent().unwrap().join("runtime.py"))
        .arg("--generated")
        .arg(&run)
        .arg("--output")
        .arg(run.join("execution"))
        .arg("--self-test")
        .output()
        .unwrap();
    std::fs::write(run.join("runner.stdout"), &command.stdout).unwrap();
    std::fs::write(run.join("runner.stderr"), &command.stderr).unwrap();
    std::fs::write(run.join("runner.exit"), command.status.to_string()).unwrap();
    assert!(
        command.status.success(),
        "{}: {}\n{}\n{}",
        run.display(),
        command.status,
        String::from_utf8_lossy(&command.stdout),
        String::from_utf8_lossy(&command.stderr)
    );
    println!("owned-string runtime evidence: {}", run.display());
}
