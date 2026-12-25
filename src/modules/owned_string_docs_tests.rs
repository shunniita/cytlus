use super::{PROFILES, resolve_with_test_string};
use crate::modules::InMemoryModuleSource;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn python(script: &Path, run: &Path, stage: &str, arguments: &[&Path]) {
    let interpreter = std::env::var_os("CYTLUS_TEST_PYTHON").unwrap_or_else(|| "python3".into());
    let result = Command::new(interpreter)
        .arg(script)
        .args(arguments)
        .output()
        .unwrap();
    std::fs::write(run.join(format!("{stage}.stdout")), &result.stdout).unwrap();
    std::fs::write(run.join(format!("{stage}.stderr")), &result.stderr).unwrap();
    std::fs::write(run.join(format!("{stage}.exit")), result.status.to_string()).unwrap();
    assert!(
        result.status.success(),
        "{}: {}\n{}\n{}",
        run.display(),
        result.status,
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn owned_string_documentation_examples_execute_before_publication() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let parent = std::env::var_os("CYTLUS_OWNED_STRING_RUN_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target/owned-string-runtime"));
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let run = parent.join(format!("docs-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&run).unwrap();
    let script = root.join("tests/owned_string/docs.py");
    python(
        &script,
        &run,
        "extract",
        &[Path::new("--extract"), Path::new("--output"), &run],
    );
    let entries = std::fs::read_to_string(run.join("entries.tsv")).unwrap();
    let mut generated = 0;
    for line in entries.lines() {
        let (profile_name, stem) = line.split_once('\t').unwrap();
        let profile = PROFILES
            .into_iter()
            .find(|profile| {
                matches!(
                    (profile_name, profile),
                    ("hosted", crate::TargetProfile::Hosted)
                        | ("freestanding", crate::TargetProfile::Freestanding)
                )
            })
            .expect("known output profile");
        let source =
            std::fs::read_to_string(run.join("sources").join(format!("{stem}.cyt"))).unwrap();
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("main.cyt", &source);
        let (loaded, std) = resolve_with_test_string(
            "main.cyt",
            &sources,
            profile,
            include_str!("../stdlib/string.cyt"),
        )
        .unwrap_or_else(|failure| {
            panic!(
                "{stem}/{profile_name}: {:?}; {}",
                failure.diagnostics,
                run.display()
            )
        });
        assert!(loaded.sources.bundled_string_module.is_some());
        let c = crate::compile_loaded(loaded, std, profile, true).unwrap_or_else(|failure| {
            panic!(
                "{stem}/{profile_name}: {:?}; {}",
                failure.diagnostics,
                run.display()
            )
        });
        if profile == crate::TargetProfile::Freestanding {
            assert!(!c.contains("malloc("));
            assert!(!c.contains("#include <stdio.h>"));
        }
        std::fs::write(run.join(format!("{stem}-{profile_name}.c")), c).unwrap();
        generated += 1;
    }
    assert_eq!(
        generated, 28,
        "seven examples, both profiles except hosted I/O, with each release removed once"
    );
    python(
        &script,
        &run,
        "execute",
        &[
            Path::new("--generated"),
            &run,
            Path::new("--output"),
            &run.join("execution"),
        ],
    );
    println!("owned-string docs evidence: {}", run.display());
}
