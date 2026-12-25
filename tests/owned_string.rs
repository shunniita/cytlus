use cytlus::diagnostic::{Diagnostic, render_in};
use cytlus::modules::InMemoryModuleSource;
use cytlus::{TargetProfile, compile_program, compile_program_with_header};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];

fn run_directory(label: &str) -> PathBuf {
    let parent = std::env::var_os("CYTLUS_OWNED_STRING_RUN_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/owned-string-runtime")
        });
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let run = parent.join(format!("public-{label}-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&run).unwrap();
    run
}

fn record(run: &Path, name: &str, command: &mut Command) -> std::process::Output {
    std::fs::create_dir_all(run).unwrap();
    std::fs::write(
        run.join(format!("{name}.command")),
        format!("{command:?}\n"),
    )
    .unwrap();
    let output = command.output().unwrap();
    std::fs::write(run.join(format!("{name}.stdout")), &output.stdout).unwrap();
    std::fs::write(run.join(format!("{name}.stderr")), &output.stderr).unwrap();
    std::fs::write(run.join(format!("{name}.exit")), output.status.to_string()).unwrap();
    output
}

fn python(script: &str, run: &Path, stage: &str, arguments: &[&Path]) {
    let interpreter = std::env::var_os("CYTLUS_TEST_PYTHON").unwrap_or_else(|| "python3".into());
    let mut command = Command::new(interpreter);
    command.arg(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/owned_string")
            .join(script),
    );
    command.args(arguments);
    let output = record(run, stage, &mut command);
    assert!(output.status.success(), "{}: {output:?}", run.display());
}

fn sources(source: &str, extra: &[(&str, &str)]) -> InMemoryModuleSource {
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    for (name, text) in extra {
        files.add_file(name, *text);
    }
    files
}

fn cli(run: &Path, profile: TargetProfile, header: bool) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
    command.current_dir(run);
    if profile == TargetProfile::Freestanding {
        command.arg("--freestanding");
    }
    command.arg("main.cyt");
    if header {
        command.args(["--emit-header", "out.h"]);
    }
    record(run, if header { "cli-header" } else { "cli" }, &mut command)
}

fn compile_both(
    run: &Path,
    source: &str,
    extra: &[(&str, &str)],
    profile: TargetProfile,
) -> String {
    std::fs::create_dir_all(run).unwrap();
    std::fs::write(run.join("main.cyt"), source).unwrap();
    for (name, text) in extra {
        std::fs::write(run.join(name), text).unwrap();
    }
    let files = sources(source, extra);
    let output = compile_program_with_header("main.cyt", &files, profile)
        .unwrap_or_else(|failure| panic!("{}: {:?}", run.display(), failure.diagnostics));
    assert_eq!(
        compile_program("main.cyt", &files, profile).unwrap(),
        output.c
    );
    std::fs::write(run.join("library.c"), &output.c).unwrap();
    std::fs::write(run.join("library.h"), &output.header).unwrap();
    for header in [false, true] {
        let result = cli(run, profile, header);
        assert_eq!(
            result.status.code(),
            Some(0),
            "{}: {result:?}",
            run.display()
        );
        assert!(result.stderr.is_empty(), "{result:?}");
        assert_eq!(result.stdout, format!("{}\n", output.c).into_bytes());
    }
    assert_eq!(
        std::fs::read_to_string(run.join("out.h")).unwrap(),
        output.header
    );
    if profile == TargetProfile::Freestanding {
        for forbidden in [
            "malloc(",
            "calloc(",
            "realloc(",
            "#include <stdio.h>",
            "#include <stdlib.h>",
            "#include <locale.h>",
            "setlocale(",
        ] {
            assert!(
                !output.c.contains(forbidden),
                "{forbidden}: {}",
                run.display()
            );
        }
    }
    output.c
}

fn reject_both(run: &Path, source: &str, expected: &[Diagnostic], profile: TargetProfile) {
    std::fs::create_dir_all(run).unwrap();
    std::fs::write(run.join("main.cyt"), source).unwrap();
    let files = sources(source, &[]);
    let failure = compile_program("main.cyt", &files, profile).unwrap_err();
    assert_eq!(failure.diagnostics, expected, "{}: {source}", run.display());
    let with_header = compile_program_with_header("main.cyt", &files, profile).unwrap_err();
    assert_eq!(with_header.diagnostics, expected);
    let rendered: String = expected
        .iter()
        .map(|diagnostic| format!("{}\n\n", render_in(&failure.sources, diagnostic)))
        .collect();
    std::fs::write(run.join("library.diagnostics"), &rendered).unwrap();
    for header in [false, true] {
        let result = cli(run, profile, header);
        assert_eq!(result.status.code(), Some(1), "{result:?}");
        assert!(result.stdout.is_empty(), "{result:?}");
        assert_eq!(String::from_utf8(result.stderr).unwrap(), rendered);
        assert!(!run.join("out.h").exists());
    }
}

#[test]
fn public_owned_string_is_available_in_both_profiles() {
    let run = run_directory("entry");
    for profile in PROFILES {
        compile_both(
            &run.join(format!("{profile:?}")),
            "import string; fn main() {}",
            &[],
            profile,
        );
    }
}

#[path = "owned_string/public_t1.rs"]
mod t1;

#[test]
fn public_owned_string_documentation_examples_execute() {
    let run = run_directory("docs");
    python(
        "docs.py",
        &run,
        "extract",
        &[
            Path::new("--extract"),
            Path::new("--output"),
            &run.join("inputs"),
        ],
    );
    let inputs = run.join("inputs");
    for entry in ["library", "cli"] {
        let generated = run.join(entry);
        std::fs::create_dir_all(&generated).unwrap();
        std::fs::copy(
            inputs.join("manifest.json"),
            generated.join("manifest.json"),
        )
        .unwrap();
    }
    let entries = std::fs::read_to_string(inputs.join("entries.tsv")).unwrap();
    let mut count = 0;
    for line in entries.lines() {
        let (name, stem) = line.split_once('\t').unwrap();
        let profile = if name == "hosted" {
            TargetProfile::Hosted
        } else {
            TargetProfile::Freestanding
        };
        let source =
            std::fs::read_to_string(inputs.join("sources").join(format!("{stem}.cyt"))).unwrap();
        let case = run.join("compilation").join(name).join(stem);
        let c = compile_both(&case, &source, &[], profile);
        std::fs::write(run.join("library").join(format!("{stem}-{name}.c")), c).unwrap();
        std::fs::copy(
            case.join("cli.stdout"),
            run.join("cli").join(format!("{stem}-{name}.c")),
        )
        .unwrap();
        count += 1;
    }
    assert_eq!(
        count, 28,
        "seven examples, profiles, and each string.free removed once"
    );
    for entry in ["library", "cli"] {
        python(
            "docs.py",
            &run,
            &format!("execute-{entry}"),
            &[
                Path::new("--generated"),
                &run.join(entry),
                Path::new("--output"),
                &run.join(format!("execution-{entry}")),
            ],
        );
    }
    println!("public owned-string docs evidence: {}", run.display());
}

#[test]
fn public_owned_string_all_operations_execute() {
    let run = run_directory("operations");
    for entry in ["library", "cli"] {
        std::fs::create_dir_all(run.join(entry)).unwrap();
    }
    let base = include_str!("owned_string/public/entry.cyt");
    for (name, profile, source) in [
        ("hosted", TargetProfile::Hosted, base.to_owned()),
        ("freestanding", TargetProfile::Freestanding, base.to_owned()),
        (
            "heap-hosted",
            TargetProfile::Hosted,
            base.replace("let mut a = alloc.fixed(128);", "let mut a = alloc.heap();")
                .replace("alloc.finish(a);", ""),
        ),
    ] {
        let case = run.join("compilation").join(name);
        let c = compile_both(&case, &source, &[], profile);
        std::fs::write(run.join("library").join(format!("{name}.c")), c).unwrap();
        std::fs::copy(
            case.join("cli.stdout"),
            run.join("cli").join(format!("{name}.c")),
        )
        .unwrap();
    }
    for entry in ["library", "cli"] {
        python(
            "run.py",
            &run,
            &format!("execute-{entry}"),
            &[
                Path::new("--generated"),
                &run.join(entry),
                Path::new("--output"),
                &run.join(format!("execution-{entry}")),
            ],
        );
    }
    println!("public owned-string operations evidence: {}", run.display());
}

#[test]
fn public_owned_string_entry_variants_preserve_origin_and_replay() {
    let source = "import string; import std; struct Cursor {} impl Cursor { fn next(c: &mut Self) -> std.Option<i32> { return std.Option::<i32>::None(); } } fn f(s: &string.String) -> i64 { return s.len; } fn main() { let mut c = Cursor {}; for _ in c {} }";
    for profile in PROFILES {
        let files = sources(source, &[]);
        let loaded = cytlus::modules::load_program("main.cyt", &files).unwrap();
        assert!(
            loaded
                .sources
                .files()
                .iter()
                .any(|file| file.display_path == "<cytlus:string>"
                    && file.source == include_str!("../src/stdlib/string.cyt"))
        );
        compile_program("main.cyt", &files, profile).unwrap();
        cytlus::compile_with_profile(
            cytlus::CompileInput {
                source_name: "main.cyt",
                source,
            },
            profile,
        )
        .unwrap();
        // Overriding only I/O must retain the default bundled string source.
        cytlus::modules::compile_program_with_test_io(
            "main.cyt",
            &files,
            profile,
            "unused invalid io",
        )
        .unwrap();
    }
}

#[test]
fn public_owned_string_unused_imports_and_types_emit_no_extra_c_or_header() {
    let run = run_directory("unused");
    for profile in PROFILES {
        let plain = compile_both(
            &run.join(format!("plain-{profile:?}")),
            "fn main() -> i32 { return 3; }",
            &[],
            profile,
        );
        for (name, source) in [
            ("import", "import string; fn main() -> i32 { return 3; }"),
            (
                "type",
                "import string; fn unused(s: string.String) {} fn main() -> i32 { return 3; }",
            ),
        ] {
            let case = run.join(format!("{name}-{profile:?}"));
            assert_eq!(compile_both(&case, source, &[], profile), plain);
            assert_eq!(
                std::fs::read(case.join("out.h")).unwrap(),
                std::fs::read(run.join(format!("plain-{profile:?}")).join("out.h")).unwrap()
            );
        }
    }
}

#[test]
fn owned_string_matrix_result_contract() {
    let run = run_directory("matrix-contract");
    python("test_matrix.py", &run, "contract", &[]);
}
