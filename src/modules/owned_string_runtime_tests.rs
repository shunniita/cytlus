use super::{InMemoryModuleSource, PROFILES, resolve_with_test_string};
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn generated_c_executes_with_fixed_oracles_before_publication() {
    run_fixture(
        "runtime",
        concat!(
            include_str!("../stdlib/string.cyt"),
            "\n",
            include_str!("../../tests/owned_string/runtime/declarations.cyt"),
        )
        .into(),
    );
}

#[test]
fn actual_bundled_string_lifecycle() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut source = std::fs::read_to_string(root.join("src/stdlib/string.cyt"))
        .expect("Task 3.1 must supply the actual bundled String implementation");
    source.push_str(include_str!(
        "../../tests/owned_string/lifecycle/observations.cyt"
    ));
    run_fixture("lifecycle", source);
}

#[test]
fn actual_bundled_string_reserve() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut source = std::fs::read_to_string(root.join("src/stdlib/string.cyt"))
        .expect("reserve must use the actual bundled String implementation");
    source.push_str(include_str!(
        "../../tests/owned_string/reserve/observations.cyt"
    ));
    run_fixture("reserve", source);
}

#[test]
fn actual_bundled_string_append() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut source = std::fs::read_to_string(root.join("src/stdlib/string.cyt"))
        .expect("append must use the actual bundled String implementation");
    source.push_str(include_str!(
        "../../tests/owned_string/append/observations.cyt"
    ));
    run_fixture("append", source);
}

#[test]
fn actual_bundled_string_ownership_and_cleanup() {
    let mut source = include_str!("../stdlib/string.cyt").to_owned();
    source.push_str(include_str!(
        "../../tests/owned_string/ownership/observations.cyt"
    ));
    run_fixture("ownership", source);
}

#[test]
fn actual_bundled_owned_string_whole_view() {
    run_fixture("view", include_str!("../stdlib/string.cyt").to_owned());
}

#[test]
fn actual_bundled_owned_string_foreach() {
    run_fixture("foreach", include_str!("../stdlib/string.cyt").to_owned());
}

fn run_fixture(suite: &str, string_source: String) {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/owned_string")
        .join(suite);
    let parent = std::env::var_os("CYTLUS_OWNED_STRING_RUN_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/owned-string-runtime")
        });
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let run = parent.join(format!("{suite}-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&parent).unwrap();
    std::fs::create_dir(&run).unwrap();
    for file in std::fs::read_dir(&fixtures).unwrap() {
        let path = file.unwrap().path();
        if path.is_file() {
            std::fs::copy(&path, run.join(path.file_name().unwrap())).unwrap();
        }
    }
    std::fs::write(run.join("string-test.cyt"), &string_source).unwrap();
    for profile in PROFILES {
        let mut sources = InMemoryModuleSource::new();
        let mut entry = std::fs::read_to_string(fixtures.join("entry.cyt")).unwrap();
        if profile == crate::TargetProfile::Hosted && fixtures.join("hosted-imports.cyt").exists() {
            entry.insert_str(
                0,
                &std::fs::read_to_string(fixtures.join("hosted-imports.cyt")).unwrap(),
            );
        }
        if profile == crate::TargetProfile::Hosted && fixtures.join("hosted.cyt").exists() {
            entry.push_str(&std::fs::read_to_string(fixtures.join("hosted.cyt")).unwrap());
        }
        sources.add_file("main.cyt", &entry);
        let (loaded, std) = resolve_with_test_string("main.cyt", &sources, profile, &string_source)
            .unwrap_or_else(|failure| {
                panic!("{profile:?}: {:?}; {}", failure.diagnostics, run.display())
            });
        assert!(loaded.sources.bundled_string_module.is_some());
        let c = crate::compile_loaded(loaded, std, profile, true).unwrap_or_else(|failure| {
            panic!("{profile:?}: {:?}; {}", failure.diagnostics, run.display())
        });
        if profile == crate::TargetProfile::Freestanding {
            assert!(
                !c.contains("malloc("),
                "fixed operations must not need the heap"
            );
        }
        let name = match profile {
            crate::TargetProfile::Hosted => "hosted",
            crate::TargetProfile::Freestanding => "freestanding",
        };
        std::fs::write(run.join(format!("{name}.c")), c).unwrap();
    }
    let python = std::env::var_os("CYTLUS_TEST_PYTHON").unwrap_or_else(|| "python3".into());
    let command = Command::new(python)
        .arg(fixtures.parent().unwrap().join("runtime.py"))
        .arg("--suite")
        .arg(suite)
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

#[test]
fn actual_bundled_string_length_and_capacity_reads() {
    run_fixture("access", include_str!("../stdlib/string.cyt").to_owned());
}

#[test]
fn actual_bundled_owned_string_index() {
    run_fixture("index", include_str!("../stdlib/string.cyt").to_owned());
}

#[test]
fn actual_bundled_owned_string_bytes() {
    run_fixture("bytes", include_str!("../stdlib/string.cyt").to_owned());
}

#[test]
fn actual_bundled_owned_string_substring() {
    run_fixture("substring", include_str!("../stdlib/string.cyt").to_owned());
}

#[test]
fn actual_bundled_owned_string_comparison() {
    run_fixture(
        "comparison",
        include_str!("../stdlib/string.cyt").to_owned(),
    );
}

#[test]
fn actual_bundled_owned_string_protection() {
    run_fixture(
        "protection",
        include_str!("../stdlib/string.cyt").to_owned(),
    );
}

#[test]
fn actual_bundled_owned_string_contracts() {
    let mut source = include_str!("../stdlib/string.cyt").to_owned();
    source.push_str(include_str!(
        "../../tests/owned_string/contracts/observations.cyt"
    ));
    run_fixture("contracts", source);
}
