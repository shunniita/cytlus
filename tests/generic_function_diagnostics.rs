use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use cytlus::diagnostic::{render, render_in};
use cytlus::modules::InMemoryModuleSource;
use cytlus::{CompileInput, TargetProfile, compile_program, compile_with_profile};

const DIR: &str = "tests/generic_functions/diagnostics";
const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];
const UNUSED: &str = include_str!("generic_functions/diagnostics/unused.cyt");

fn cli(file: &str, profile: TargetProfile) -> Output {
    run_cli(Path::new(&format!("{DIR}/{file}")), profile)
}

fn run_cli(path: &Path, profile: TargetProfile) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
    if profile == TargetProfile::Freestanding {
        command.arg("--freestanding");
    }
    command.arg(path).output().unwrap()
}

fn write_case(name: &str, source: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("generic-function-review");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, source).unwrap();
    path
}

fn messages_and_locations(rendered: &str) -> Vec<(&str, &str)> {
    rendered
        .split("\n\n")
        .filter(|block| !block.trim().is_empty())
        .map(|block| {
            let mut lines = block.lines();
            (
                lines.next().unwrap().strip_prefix("error: ").unwrap(),
                lines.next().unwrap().trim().strip_prefix("--> ").unwrap(),
            )
        })
        .collect()
}

#[test]
fn string_storage_in_emitted_types_requests_string_support() {
    let plain = "struct Message { text: str }\nfn pass(m: Message) -> Message { return m; }\nfn main() {}\n";
    let with_generic = format!("{plain}fn identity<T>(value: T) -> T {{ return value; }}\n");
    let baseline = write_case("string-field-plain.cyt", plain);
    let probe = write_case("string-field-generic.cyt", &with_generic);
    let instance = write_case(
        "string-field-instance.cyt",
        "struct Box<T> { value: T }\nfn spin<T>() -> Box<T> { return spin::<T>(); }\nfn main() { spin::<str>(); }",
    );
    for profile in PROFILES {
        let baseline = run_cli(&baseline, profile);
        let probe = run_cli(&probe, profile);
        let instance = run_cli(&instance, profile);
        for output in [&baseline, &probe, &instance] {
            assert_eq!(output.status.code(), Some(0), "{output:?}");
            assert!(output.stderr.is_empty(), "{output:?}");
        }
        assert_eq!(probe.stdout, baseline.stdout);
        let instance_c = String::from_utf8(instance.stdout).unwrap();
        assert!(
            instance_c.contains("typedef struct cytlus_str {"),
            "{instance_c}"
        );
        assert!(instance_c.contains("cytlus_str value;"), "{instance_c}");
    }
}

#[test]
fn calls_to_rejected_functions_report_the_declaration_error() {
    for (name, source, message) in [
        (
            "c-keyword.cyt",
            "fn int() -> i32 { return 1; }\nfn id<T>(x: T) -> T { return x; }\nfn main() -> i32 { return int(); }",
            "`int` is a C keyword and cannot be used as a function name",
        ),
        (
            "overflow-prefix.cyt",
            "fn wrapping_in_generic<T>(x: T, a: i32, b: i32) -> i32 { return a; }\nfn main() -> i32 { if wrapping_in_generic::<i32>(1, 2, 3) != 0 { return 1; } return 0; }",
            "`wrapping_in_generic` is reserved for an explicit overflow operation and cannot be used as a function name",
        ),
    ] {
        let path = write_case(name, source);
        let location = format!("{}:1:4", path.display());
        for profile in PROFILES {
            let output = run_cli(&path, profile);
            assert_eq!(output.status.code(), Some(1), "{output:?}");
            assert!(output.stdout.is_empty(), "{output:?}");
            let stderr = String::from_utf8(output.stderr).unwrap();
            assert_eq!(
                messages_and_locations(&stderr),
                [(message, location.as_str())]
            );
        }
    }
}

#[test]
fn fixed_signature_error_is_reported_once_and_other_instances_are_checked() {
    let source = concat!(
        "#[move] struct Owned { v: i32 }\n",
        "fn g<U>() -> [U; 1] { return g::<U>(); }\n",
        "fn f<T>() { let _x = g::<Owned>(); }\n",
    );
    let single = write_case(
        "fixed-array.cyt",
        &format!("{source}fn main() {{ f::<i32>(); }}"),
    );
    let multiple = write_case(
        "fixed-array-and-other-instance.cyt",
        &format!(
            "{source}#[move] struct Other {{}}\nfn main() {{ g::<Owned>(); f::<i32>(); g::<Other>(); }}"
        ),
    );
    let message = "array element types cannot contain move types";
    for profile in PROFILES {
        let output = run_cli(&single, profile);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(
            messages_and_locations(&stderr),
            [(message, format!("{}:3:25", single.display()).as_str())]
        );

        let output = run_cli(&multiple, profile);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        let path = multiple.display();
        assert_eq!(
            messages_and_locations(&stderr),
            [
                (
                    format!("{message} (in g::<Other>, requested at {path}:5:39)").as_str(),
                    format!("{path}:2:14").as_str()
                ),
                (message, format!("{path}:3:25").as_str()),
            ]
        );
    }
}

#[test]
fn both_public_entries_and_cli_accept_unused_generic_declarations() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("unused.cyt", UNUSED);
    for profile in PROFILES {
        let from_text = compile_with_profile(
            CompileInput {
                source_name: "unused.cyt",
                source: UNUSED,
            },
            profile,
        )
        .unwrap();
        let entry = match profile {
            TargetProfile::Hosted => "int main(void) {",
            TargetProfile::Freestanding => "i32 main(void) {",
        };
        assert!(from_text.contains(entry));
        assert!(!from_text.contains("identity"));
        assert_eq!(
            from_text,
            compile_program("unused.cyt", &sources, profile).unwrap()
        );
        let output = cli("unused.cyt", profile);
        assert!(output.status.success(), "{:?}", output);
        assert!(output.stderr.is_empty());
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            format!("{from_text}\n")
        );
    }
}

#[test]
fn single_source_diagnostics_preserve_independent_declaration_and_instance_errors() {
    let source = concat!(
        "#[move] struct Owned {}\n",
        "fn bad<T>() { missing(); }\n",
        "fn store<T>(value: T) { let values: [T; 1] = [value]; }\n",
        "fn main() { bad::<i32>(); bad::<bool>(); store::<Owned>(Owned {}); }\n",
    );
    let expected = [
        ("undefined function `missing`", "root.cyt:2:15"),
        (
            "array element types cannot contain move types (in store::<Owned>, requested at root.cyt:4:42)",
            "root.cyt:3:37",
        ),
    ];
    for profile in PROFILES {
        let failure = compile_with_profile(
            CompileInput {
                source_name: "root.cyt",
                source,
            },
            profile,
        )
        .unwrap_err();
        let rendered = failure
            .diagnostics
            .iter()
            .map(|error| render(error, source, failure.source_name))
            .collect::<Vec<_>>()
            .join("\n\n");
        assert_eq!(messages_and_locations(&rendered), expected);
    }
}

#[test]
fn multi_file_diagnostics_match_exact_messages_and_primary_locations() {
    let files = [
        (
            "request.cyt",
            include_str!("generic_functions/diagnostics/request.cyt"),
        ),
        (
            "arrays.cyt",
            include_str!("generic_functions/diagnostics/arrays.cyt"),
        ),
        (
            "left.cyt",
            include_str!("generic_functions/diagnostics/left.cyt"),
        ),
        (
            "right.cyt",
            include_str!("generic_functions/diagnostics/right.cyt"),
        ),
        (
            "reentry.cyt",
            include_str!("generic_functions/diagnostics/reentry.cyt"),
        ),
        (
            "cycle.cyt",
            include_str!("generic_functions/diagnostics/cycle.cyt"),
        ),
    ];
    let mut sources = InMemoryModuleSource::new();
    for (name, source) in files {
        sources.add_file(&format!("{DIR}/{name}"), source);
    }

    let cause = format!("{DIR}/arrays.cyt:1:29");
    let reentry = format!("{DIR}/cycle.cyt:6:5");
    for (file, expected) in [
        (
            "request.cyt",
            vec![
                (
                    format!(
                        "array element types cannot contain move types (in make::<left.Owned, i32>, requested at {DIR}/request.cyt:6:5)"
                    ),
                    cause.clone(),
                ),
                (
                    format!(
                        "array element types cannot contain move types (in make::<right.Owned, bool>, requested at {DIR}/request.cyt:8:5)"
                    ),
                    cause.clone(),
                ),
                (
                    format!(
                        "array element types cannot contain move types (in make::<left.Owned, bool>, requested at {DIR}/request.cyt:9:5)"
                    ),
                    cause,
                ),
            ],
        ),
        (
            "reentry.cyt",
            vec![(
                format!(
                    "generic function re-entry with different type arguments: start::<i32> (requested at {DIR}/reentry.cyt:4:5) --[{DIR}/cycle.cyt:2:5] -> bridge --[{reentry}] -> start::<bool>"
                ),
                reentry,
            )],
        ),
    ] {
        let expected: Vec<_> = expected
            .iter()
            .map(|(message, site)| (message.as_str(), site.as_str()))
            .collect();
        for profile in PROFILES {
            for _ in 0..2 {
                let failure =
                    compile_program(&format!("{DIR}/{file}"), &sources, profile).unwrap_err();
                let rendered = failure
                    .diagnostics
                    .iter()
                    .map(|error| render_in(&failure.sources, error))
                    .collect::<Vec<_>>()
                    .join("\n\n");
                assert_eq!(messages_and_locations(&rendered), expected);
            }
            let output = cli(file, profile);
            assert_eq!(output.status.code(), Some(1));
            assert!(output.stdout.is_empty());
            let stderr = String::from_utf8(output.stderr)
                .unwrap()
                .replace("\r\n", "\n");
            assert_eq!(messages_and_locations(&stderr), expected);
        }
    }
}
