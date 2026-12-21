use super::{CodeGenerator, sequencing::PlanLedger};
use crate::TargetProfile;
use crate::modules::{FsModuleSource, InMemoryModuleSource, LoadedProgram, load_program};
use crate::reachability::KeepSet;
use crate::validated::validate_program;
use std::fs;
use std::path::Path;

#[path = "../../tests/test_support/internal_linkage.rs"]
mod internal_linkage;

fn load_case(directory: &Path) -> LoadedProgram {
    let mut sources = InMemoryModuleSource::new();
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "cyt") {
            sources.add_file(
                path.file_name().unwrap().to_str().unwrap(),
                fs::read_to_string(&path).unwrap(),
            );
        }
    }
    load_program("main.cyt", &sources).unwrap()
}

fn load_sources(root: &str, library: &str) -> LoadedProgram {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", root);
    sources.add_file("library.cyt", library);
    load_program("main.cyt", &sources).unwrap()
}

fn units(source: &str) -> Vec<&str> {
    let mut result = Vec::new();
    let mut start = None;
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        let text = line.trim_end_matches(['\r', '\n']);
        let end = offset + line.len();
        if start.is_none() {
            if text.is_empty() || text.starts_with('#') || text.starts_with("//") {
                offset = end;
                continue;
            }
            assert!(!text.starts_with(char::is_whitespace), "{text}");
            start = Some(offset);
            if text.ends_with(';') || text.ends_with('}') {
                result.push(&source[start.take().unwrap()..end]);
            } else {
                assert!(text.ends_with('{'), "unknown unit: {text}");
            }
        } else if text.starts_with('}') {
            // 生成Cでは最外側の閉じ括弧だけが行頭に来る。文字列や内側の文の括弧は数えない。
            assert!(text.ends_with(';') || text == "}", "{text}");
            result.push(&source[start.take().unwrap()..end]);
        }
        offset = end;
    }
    assert!(start.is_none(), "unterminated unit");
    result
}

fn assert_units_unchanged(expected: &[impl AsRef<str>], output: &str) {
    let actual = units(output);
    assert!(!actual.is_empty());
    let mut remaining = expected;
    for unit in actual {
        let index = remaining
            .iter()
            .position(|candidate| candidate.as_ref() == unit)
            .unwrap_or_else(|| panic!("changed, added or reordered unit:\n{unit}"));
        remaining = &remaining[index + 1..];
    }
}

fn assert_no_empty_headings(output: &str) {
    for (heading, prefix) in [
        ("// Struct Definitions\n", "typedef struct "),
        ("// Function Prototypes\n", ""),
    ] {
        if let Some((_, section)) = output.split_once(heading) {
            let first = section.lines().next().unwrap();
            assert!(!first.is_empty() && !first.starts_with("//"), "{output}");
            assert!(first.starts_with(prefix), "{first}");
            if prefix.is_empty() {
                assert!(first.ends_with(';'), "{first}");
            }
        }
    }
}

#[test]
fn baseline_modules_keep_identical_units_in_both_profiles() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut cases: Vec<_> = fs::read_dir(root.join("tests/modules/cases"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .collect();
    cases.push(root.join("tests/reachability/inputs/unused_declarations_helpers"));
    for directory in cases {
        let case = directory.file_name().unwrap().to_str().unwrap();
        let loaded = load_case(&directory);
        let validated = validate_program(&loaded.program).unwrap();
        for (profile_name, profile) in [
            ("hosted", TargetProfile::Hosted),
            ("freestanding", TargetProfile::Freestanding),
        ] {
            let baseline = fs::read_to_string(root.join(format!(
                "tests/reachability/baseline/{case}.{profile_name}.c"
            )))
            .unwrap();
            // 凍結した出力は旧規則のもの。非公開関数へ `static` を補い、新しい規則が
            // 落とす関数を除いたものが、旧 `All` と同じ入口の出力と単位ごとに一致する。
            let expected = internal_linkage::with_internal_linkage(
                &units(&baseline),
                &internal_linkage::linkage_of(case),
                profile == TargetProfile::Freestanding,
            );
            let all = CodeGenerator::with_profile(&validated, profile)
                .with_keep_set(KeepSet::compute_for_entry(&validated, true))
                .generate();
            assert_eq!(units(&all), expected, "{case}.{profile_name}");
            let keep = KeepSet::compute(&validated);
            let plan = crate::entry_point::plan_entry_point(&validated, profile, &keep, &|span| {
                let (file, local) = loaded.sources.locate(span);
                crate::diagnostic::source_position(&file.source, &file.display_path, local)
            })
            .unwrap();
            assert_eq!(
                crate::compile_program(
                    directory.join("main.cyt").to_str().unwrap(),
                    &FsModuleSource,
                    profile,
                )
                .unwrap(),
                CodeGenerator::with_entry_plan(&validated, profile, plan, keep).generate(),
                "{case}.{profile_name}"
            );
            let output = CodeGenerator::with_profile(&validated, profile)
                .with_keep_set(KeepSet::compute(&validated))
                .generate();
            assert_units_unchanged(&expected, &output);
            assert_no_empty_headings(&output);
            compile_c(case, profile_name, &output);
            if case == "unused_library_code" {
                for name in [
                    "checked(",
                    "compare(",
                    "index(",
                    "divide(",
                    "external(",
                    "unavailable(",
                    "Unused",
                    "cytlus_array_i32_2",
                    "cytlus_checked_",
                    "cytlus_float_",
                    "cytlus_str",
                    "cytlus_trap",
                    "// Struct Definitions",
                ] {
                    assert!(
                        !output.contains(name),
                        "{case}: {name}
{output}"
                    );
                }
                for name in [
                    "i32 cytlus_value(void)",
                    "i32 identity(i32 value)",
                    "extern void record(i32 value);",
                ] {
                    assert!(
                        output.contains(name),
                        "{case}: {name}
{output}"
                    );
                }
            } else if case == "unused_declarations_helpers" {
                for name in [
                    "checked(",
                    "compare(",
                    "index(",
                    "divide(",
                    "external(",
                    "unavailable(",
                    "Unused",
                    "cytlus_array_i32_2",
                    "cytlus_checked_",
                    "cytlus_float_",
                    "cytlus_str",
                    "cytlus_trap",
                ] {
                    assert!(!output.contains(name), "{case}: {name}\n{output}");
                }
                assert!(!output.contains("// Struct Definitions"));
                let expected: Vec<_> = expected
                    .iter()
                    .filter(|unit| {
                        unit.starts_with("typedef ") && !unit.starts_with("typedef struct ")
                            || unit.starts_with("i32 main(")
                    })
                    .collect();
                assert_eq!(units(&output), expected);
            } else {
                assert_eq!(units(&output), expected, "{case}.{profile_name}");
            }
        }
    }
}

fn compile_c(case: &str, profile: &str, output: &str) {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/reach-task23/generated");
    fs::create_dir_all(&directory).unwrap();
    let source = directory.join(format!("{case}.{profile}.c"));
    fs::write(&source, output).unwrap();
    let mut command = std::process::Command::new("gcc");
    command.args([
        "-std=c11",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-Werror=unused-function",
        "-c",
    ]);
    if profile == "freestanding" {
        command.arg("-ffreestanding");
    }
    let result = command
        .arg(&source)
        .arg("-o")
        .arg(source.with_extension("o"))
        .output()
        .unwrap();
    fs::write(source.with_extension("stdout.log"), &result.stdout).unwrap();
    fs::write(source.with_extension("stderr.log"), &result.stderr).unwrap();
    assert!(
        result.status.success(),
        "{case}.{profile}: {}\n{}",
        result.status,
        String::from_utf8_lossy(&result.stderr)
    );
}

// Keep build/run failures inspectable without mixing them with other regression cases.
fn run_c_command(command: &mut std::process::Command, log: &Path) {
    fs::write(log.with_extension("command"), format!("{command:?}\n")).unwrap();
    let result = command.output().unwrap();
    fs::write(log.with_extension("stdout.log"), &result.stdout).unwrap();
    fs::write(log.with_extension("stderr.log"), &result.stderr).unwrap();
    fs::write(log.with_extension("exit"), result.status.to_string()).unwrap();
    assert!(
        result.status.success(),
        "{}: {}\n{}",
        log.display(),
        result.status,
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn inferred_transitive_struct_array_retains_nested_strings_and_runs() {
    // main does not import model or name its Hidden type. The root's same-named
    // struct must retain its own C name while the inferred nested type survives.
    let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-logs/reachability-nested/generated");
    fs::create_dir_all(&directory).unwrap();
    let mut sources = InMemoryModuleSource::new();
    for (name, source) in [
        (
            "main.cyt",
            r#"import lib;
struct Hidden { value: i32 }
fn main() -> i32 {
    let mut rows = lib.make();
    rows[0].texts[1] = "def";
    if rows[0].texts[1][0] == 100 { return 0; }
    return 1;
}
"#,
        ),
        (
            "lib.cyt",
            r#"import model;
pub fn make() -> [model.Hidden; 1] {
    return [model.Hidden { texts: ["abc", "xyz"] }];
}
extern "C" fn missing() -> i32;
fn dead() -> i32 { return missing() + 1; }
"#,
        ),
        ("model.cyt", "pub struct Hidden { texts: [str; 2] }\n"),
    ] {
        sources.add_file(name, source);
        fs::write(directory.join(name), source).unwrap();
    }
    let loaded = load_program("main.cyt", &sources).unwrap();
    let validated = validate_program(&loaded.program).unwrap();
    let handler = directory.join("trap_handler.c");
    // A mistaken trap must fail the run, rather than hang or look like success.
    fs::write(
        &handler,
        "#include <stdlib.h>\nvoid cytlus_trap_handler(void) { exit(77); }\n",
    )
    .unwrap();
    for (profile_name, profile) in [
        ("hosted", TargetProfile::Hosted),
        ("freestanding", TargetProfile::Freestanding),
    ] {
        let plan = crate::entry_point::plan_entry_point(
            &validated,
            profile,
            &KeepSet::compute_for_entry(&validated, true),
            &|span| {
                let (file, local) = loaded.sources.locate(span);
                crate::diagnostic::source_position(&file.source, &file.display_path, local)
            },
        )
        .unwrap();
        let all = CodeGenerator::with_entry_plan(
            &validated,
            profile,
            plan,
            KeepSet::compute_for_entry(&validated, true),
        )
        .generate();
        let output = crate::compile_program("main.cyt", &sources, profile).unwrap();
        assert_units_unchanged(&units(&all), &output);
        assert_no_empty_headings(&output);
        for absent in ["missing(", "dead(", "cytlus_checked_", "cytlus_str_eq("] {
            assert!(
                !output.contains(absent),
                "{profile_name}: {absent}\n{output}"
            );
        }
        for present in [
            "typedef struct Hidden {\n    i32 value;\n} Hidden;",
            "typedef struct cytlus_Hidden {\n    cytlus_array_str_2 texts;\n} cytlus_Hidden;",
            "cytlus_Hidden cytlus_items[1];",
            "cytlus_array_Hidden_1 make(void)",
            "static u8 cytlus_str_at_i64(",
            "static void cytlus_trap(void)",
        ] {
            assert!(
                output.contains(present),
                "{profile_name}: {present}\n{output}"
            );
        }
        let mut previous = None;
        for definition in [
            "typedef struct cytlus_str {",
            "typedef struct cytlus_array_str_2 {",
            "typedef struct cytlus_Hidden {",
            "typedef struct cytlus_array_Hidden_1 {",
        ] {
            assert_eq!(output.matches(definition).count(), 1, "{output}");
            let position = output.find(definition).unwrap();
            assert!(previous.is_none_or(|before| before < position), "{output}");
            previous = Some(position);
        }
        assert_eq!(output.matches("static void cytlus_trap(void)").count(), 1);
        assert_eq!(
            output.contains("void cytlus_trap_handler(void);"),
            profile == TargetProfile::Freestanding
        );
        let source = directory.join(format!("{profile_name}.c"));
        fs::write(&source, output).unwrap();
        // No implementation of missing is linked, including at O0.
        for compiler in ["gcc", "clang"] {
            for standard in ["c99", "c11", "c17", "c23"] {
                for optimization in ["-O0", "-O2"] {
                    let lane = format!("{profile_name}-{compiler}-{standard}{optimization}");
                    let executable = directory.join(format!("{lane}.exe"));
                    let mut build = std::process::Command::new(compiler);
                    build.args([
                        &format!("-std={standard}"),
                        optimization,
                        "-Wall",
                        "-Wextra",
                        "-Werror",
                    ]);
                    if profile == TargetProfile::Freestanding {
                        build.arg("-ffreestanding").arg(&handler);
                    }
                    build.arg(&source).arg("-o").arg(&executable);
                    run_c_command(&mut build, &directory.join(format!("{lane}-build")));
                    run_c_command(
                        &mut std::process::Command::new(&executable),
                        &directory.join(format!("{lane}-run")),
                    );
                }
            }
        }
    }
}

#[test]
fn helpers_and_trap_follow_kept_sites_in_both_profiles() {
    for (name, params, result, expression, helper, traps, strings) in [
        (
            "checked",
            "x: i32",
            "i32",
            "x + 1",
            "cytlus_checked_add_i32",
            true,
            false,
        ),
        (
            "cast_checked",
            "x: i32",
            "i8",
            "x as i8",
            "cytlus_cast_i32_to_i8",
            true,
            false,
        ),
        (
            "cast_widen",
            "x: i8",
            "i32",
            "x as i32",
            "cytlus_cast_i8_to_i32",
            false,
            false,
        ),
        (
            "float_div",
            "x: f64",
            "f64",
            "x / 2.0",
            "cytlus_float_div_f64",
            true,
            false,
        ),
        (
            "float_add",
            "x: f64",
            "f64",
            "x + 2.0",
            "cytlus_float_add_f64",
            false,
            false,
        ),
        (
            "bitwise",
            "x: i32",
            "i32",
            "x & 1",
            "cytlus_bitwise_and_i32",
            false,
            false,
        ),
        (
            "wrapping_div",
            "x: i32",
            "i32",
            "wrapping_div(x, 2)",
            "cytlus_wrapping_div_i32",
            true,
            false,
        ),
        (
            "wrapping_rem",
            "x: i32",
            "i32",
            "wrapping_rem(x, 2)",
            "cytlus_wrapping_rem_i32",
            true,
            false,
        ),
        (
            "wrapping_add",
            "x: i32",
            "i32",
            "wrapping_add(x, 2)",
            "cytlus_wrapping_add_i32",
            false,
            false,
        ),
        (
            "compare",
            "x: str",
            "bool",
            "x == \"a\"",
            "cytlus_str_eq",
            false,
            true,
        ),
        (
            "index_signed",
            "x: str, i: i64",
            "u8",
            "x[i]",
            "cytlus_str_at_i64",
            true,
            true,
        ),
        (
            "index_unsigned",
            "x: str, i: u64",
            "u8",
            "x[i]",
            "cytlus_str_at_u64",
            true,
            true,
        ),
    ] {
        for keep in [false, true] {
            let library = format!(
                "pub fn removed({params}) -> {result} {{ return {expression}; }} pub fn retained({params}) -> {result} {{ return {expression}; }}"
            );
            let arguments = params
                .split(',')
                .map(|param| match param.split_once(':').unwrap().1.trim() {
                    "f64" => "0.0",
                    "str" => "\"a\"",
                    _ => "0",
                })
                .collect::<Vec<_>>()
                .join(", ");
            let call = |function: &str| format!("library.{function}({arguments})");
            // Functions are kept by calls from main only, so the program that uses the
            // helper everywhere is a root that calls both library functions.
            let root_all = format!(
                "import library; fn main() -> i32 {{ {}; {}; return 0; }}",
                call("removed"),
                call("retained")
            );
            let root = if keep {
                format!(
                    "import library; fn main() -> i32 {{ {}; return 0; }}",
                    call("retained")
                )
            } else {
                "import library; fn main() -> i32 { return 0; }".to_string()
            };
            let loaded_all = load_sources(&root_all, &library);
            let validated_all = validate_program(&loaded_all.program).unwrap();
            let loaded = load_sources(&root, &library);
            let validated = validate_program(&loaded.program).unwrap();
            let mut profiles = Vec::new();
            for (profile_name, profile) in [
                ("hosted", TargetProfile::Hosted),
                ("freestanding", TargetProfile::Freestanding),
            ] {
                let all = CodeGenerator::with_profile(&validated_all, profile).generate();
                assert!(all.contains(helper), "{name}: {all}");
                assert_eq!(all.contains("// Runtime"), traps, "{name}");
                let output = CodeGenerator::with_profile(&validated, profile)
                    .with_keep_set(KeepSet::compute(&validated))
                    .generate();
                assert_eq!(output.contains(helper), keep, "{name}: {output}");
                assert_eq!(
                    output.contains("// Runtime"),
                    keep && traps,
                    "{name}: {output}"
                );
                assert_eq!(
                    output.contains("void cytlus_trap_handler("),
                    keep && traps && profile == TargetProfile::Freestanding,
                    "{name}"
                );
                assert_eq!(
                    output.contains("typedef struct cytlus_str"),
                    keep && strings,
                    "{name}: {output}"
                );
                compile_c(&format!("{name}-{keep}"), profile_name, &output);
                profiles.push(
                    units(&output)
                        .into_iter()
                        .filter(|unit| {
                            !unit.contains("cytlus_trap_handler")
                                && !unit.starts_with("static void cytlus_trap(")
                        })
                        .map(str::to_owned)
                        .collect::<Vec<_>>(),
                );
            }
            assert_eq!(profiles[0], profiles[1], "{name}");
        }
    }
}

#[test]
fn mixed_helpers_keep_original_order_and_select_string_operations_independently() {
    let library = r#"
        pub fn removed_div(x: f64) -> f64 { return x / 2.0; }
        pub fn removed_mul(x: f64) -> f64 { return x * 2.0; }
        pub fn add(x: f64) -> f64 { return x + 2.0; }
        pub fn div(x: f64) -> f64 { return x / 2.0; }
        pub fn removed_cast(x: i32) -> i8 { return x as i8; }
        pub fn removed_checked(x: i32) -> i32 { return x + 1; }
        pub fn removed_bits(x: i32) -> i32 { return x & 1; }
        pub fn removed_wrap(x: i32) -> i32 { return wrapping_div(x, 2); }
        pub fn compare(x: str) -> bool { return x == "a"; }
        pub fn signed_index(x: str, i: i64) -> u8 { return x[i]; }
        pub fn unsigned_index(x: str, i: u64) -> u8 { return x[i]; }
    "#;
    // Only main's calls keep functions, so `every_library_call` is the program that would
    // have emitted every helper the selected one must leave out.
    let every_library_call = "library.removed_div(1.0); library.removed_mul(1.0); \
        library.removed_cast(1); library.removed_checked(1); library.removed_bits(1); \
        library.removed_wrap(1);";
    for (name, params, result, call, helper, arguments) in [
        (
            "eq",
            "x: str",
            "bool",
            "library.compare(x)",
            "cytlus_str_eq",
            "\"a\"",
        ),
        (
            "signed",
            "x: str, i: i64",
            "u8",
            "library.signed_index(x, i)",
            "cytlus_str_at_i64",
            "\"a\", 0",
        ),
        (
            "unsigned",
            "x: str, i: u64",
            "u8",
            "library.unsigned_index(x, i)",
            "cytlus_str_at_u64",
            "\"a\", 0",
        ),
    ] {
        let function_text = format!(
            "fn run(x: f64) -> f64 {{ return library.div(library.add(x)); }} fn text({params}) -> {result} {{ return {call}; }}"
        );
        let entry = format!("run(1.0); text({arguments});");
        let loaded = load_sources(
            &format!("import library; {function_text} fn main() -> i32 {{ {entry} return 0; }}"),
            library,
        );
        let validated = validate_program(&loaded.program).unwrap();
        let loaded_all = load_sources(
            &format!(
                "import library; {function_text} fn main() -> i32 {{ {entry} {every_library_call} return 0; }}"
            ),
            library,
        );
        let validated_all = validate_program(&loaded_all.program).unwrap();
        for (profile_name, profile) in [
            ("hosted", TargetProfile::Hosted),
            ("freestanding", TargetProfile::Freestanding),
        ] {
            let all = CodeGenerator::with_profile(&validated_all, profile).generate();
            let output = CodeGenerator::with_profile(&validated, profile)
                .with_keep_set(KeepSet::compute(&validated))
                .generate();
            for absent in [
                "cytlus_float_mul",
                "cytlus_cast_",
                "cytlus_checked_",
                "cytlus_bitwise_",
                "cytlus_wrapping_",
            ] {
                assert!(
                    all.contains(absent),
                    "{absent} must exist to be left out: {all}"
                );
                assert!(!output.contains(absent), "{output}");
            }
            for candidate in ["cytlus_str_eq", "cytlus_str_at_i64", "cytlus_str_at_u64"] {
                assert_eq!(output.contains(candidate), candidate == helper, "{output}");
            }
            let order = |c: &str| {
                let div = c.find("cytlus_float_div_f64").unwrap();
                let add = c.find("cytlus_float_add_f64").unwrap();
                div.cmp(&add)
            };
            assert_eq!(order(&output), order(&all));
            compile_c(&format!("mixed-{name}"), profile_name, &output);
        }
    }
}

#[test]
fn string_type_without_helpers_is_retained_only_when_used() {
    for root in [
        "import library; struct Root { label: str }",
        "import library; fn literal() -> str { return \"hello\"; } fn main() -> i32 { literal(); return 0; }",
        "import library; fn length(x: str) -> i64 { return x.len; } fn main() -> i32 { length(\"a\"); return 0; }",
    ] {
        let loaded = load_sources(
            root,
            "fn compare(x: str) -> bool { return x == \"a\"; } fn index(x: str) -> u8 { return x[0]; }",
        );
        let validated = validate_program(&loaded.program).unwrap();
        let output = CodeGenerator::new(&validated)
            .with_keep_set(KeepSet::compute(&validated))
            .generate();
        assert_eq!(output.matches("typedef struct cytlus_str").count(), 1);
        for absent in ["cytlus_str_eq(", "cytlus_str_at_", "cytlus_trap"] {
            assert!(!output.contains(absent), "{output}");
        }
    }
}

#[test]
fn removed_declarations_leave_neither_section_heading() {
    let loaded = load_sources(
        "import library;",
        "struct Unused { value: [i32; 2] } extern \"C\" fn unavailable(); fn unused() {}",
    );
    let validated = validate_program(&loaded.program).unwrap();
    let output = CodeGenerator::new(&validated)
        .with_keep_set(KeepSet::compute(&validated))
        .generate();
    assert!(!output.contains("// Struct Definitions"));
    assert!(!output.contains("// Function Prototypes"));
    assert_eq!(units(&output).len(), 10);
}

#[test]
fn kept_array_dependencies_and_canonical_extern_preserve_order() {
    let loaded = load_sources(
        "import library; struct Root { nested: [library.Item; 2] } extern \"C\" fn shared(x: i32) -> i32; fn main() -> i32 { return library.used(3); }",
        "pub struct Item { values: [i32; 3] } struct Unused { values: [u8; 4] } extern \"C\" fn shared(x: i32) -> i32; fn unused(x: i32) -> i32 { return x + 2; } pub fn used(x: i32) -> i32 { return shared(x + 1); }",
    );
    let validated = validate_program(&loaded.program).unwrap();
    let all = CodeGenerator::new(&validated)
        .with_keep_set(KeepSet::compute_for_entry(&validated, true))
        .generate();
    let output = CodeGenerator::new(&validated)
        .with_keep_set(KeepSet::compute(&validated))
        .generate();
    assert_units_unchanged(&units(&all), &output);
    assert_no_empty_headings(&output);
    for absent in ["Unused", "cytlus_array_u8_4", "unused("] {
        assert!(!output.contains(absent), "{output}");
    }
    for kept_by_the_flag in ["Unused", "cytlus_array_u8_4"] {
        assert!(all.contains(kept_by_the_flag), "{all}");
    }
    assert!(!all.contains("unused("), "{all}");
    for present in ["} Root;", "} Item;", "} cytlus_array_i32_3;", "i32 used("] {
        assert!(output.contains(present), "{output}");
    }
    assert_eq!(output.matches("extern i32 shared(i32 x);").count(), 1);
    assert_eq!(units(&all).len() - units(&output).len(), 2);
}

fn plan_fixture(keep: bool) -> LoadedProgram {
    load_sources(
        if keep {
            "import library; fn main() { library.run(); }"
        } else {
            "import library; fn main() {}"
        },
        "fn value() -> i32 { return 1; } fn take(x: i32, y: i32) {} pub fn run() { take(value(), value()); }",
    )
}

#[test]
fn removed_function_plans_need_not_be_rendered() {
    let loaded = plan_fixture(false);
    let validated = validate_program(&loaded.program).unwrap();
    assert!(validated.evaluation_plan_sites().next().is_some());
    let keep = KeepSet::compute(&validated);
    PlanLedger::default().assert_kept_rendered(&validated, &keep);
    let output = CodeGenerator::new(&validated)
        .with_keep_set(keep)
        .generate();
    assert!(!output.contains("run("));
}

#[test]
#[should_panic(expected = "was never rendered")]
fn kept_function_unrendered_plan_is_detected() {
    let loaded = plan_fixture(true);
    let validated = validate_program(&loaded.program).unwrap();
    PlanLedger::default().assert_kept_rendered(&validated, &KeepSet::compute(&validated));
}

#[test]
#[should_panic(expected = "was rendered twice")]
fn kept_function_double_render_is_detected() {
    let loaded = plan_fixture(true);
    let validated = validate_program(&loaded.program).unwrap();
    let (site, kind) = validated.evaluation_plan_sites().next().unwrap();
    let mut generator = CodeGenerator::new(&validated).with_keep_set(KeepSet::compute(&validated));
    generator.plan_ledger.record(
        crate::types::BodyId::Function(crate::types::BodyOwner::Concrete(
            validated.source_function_at(site).unwrap(),
        )),
        site,
        kind,
    );
    generator.generate();
}

fn library_entry(source: &str) -> String {
    crate::compile_with_profile(
        crate::CompileInput {
            source_name: "input.cyt",
            source,
        },
        TargetProfile::Hosted,
    )
    .unwrap()
}

fn cli_entry(source: &str) -> String {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", source);
    crate::compile_program("root.cyt", &sources, TargetProfile::Hosted).unwrap()
}

#[test]
fn both_entries_keep_unused_opaque_types_where_the_old_rule_kept_all() {
    for source in [
        "extern \"C\" type spare; fn unused() {} fn main() {}",
        "extern \"C\" type spare; fn take(cb: fn(i32) -> i32) {} fn main() {}",
    ] {
        for c in [library_entry(source), cli_entry(source)] {
            assert!(c.contains("struct spare;"), "{source}\n{c}");
            assert!(!c.contains("unused(") && !c.contains("take("), "{c}");
        }
    }
}

#[test]
fn both_entries_keep_an_unused_struct_holding_str_with_its_type_definitions() {
    let source = "struct Unused { text: str, rows: [i32; 2] } fn unused() {} fn main() {}";
    for c in [library_entry(source), cli_entry(source)] {
        for kept in [
            "typedef struct cytlus_str {",
            "typedef struct cytlus_array_i32_2 {",
            "typedef struct Unused {",
        ] {
            assert!(c.contains(kept), "{kept}\n{c}");
        }
        assert!(!c.contains("unused("), "{c}");
        assert!(
            c.find("typedef struct cytlus_str {").unwrap()
                < c.find("typedef struct Unused {").unwrap(),
            "{c}"
        );
    }
}

#[test]
fn only_the_library_entry_keeps_all_declarations_with_a_generic_struct() {
    let source = "extern \"C\" type spare; struct Box<T> { value: T } fn unused() {} fn main() {}";
    let library = library_entry(source);
    assert!(library.contains("struct spare;"), "{library}");
    assert!(!cli_entry(source).contains("struct spare;"));
    assert!(!library.contains("unused("));
}

#[test]
fn functions_are_selected_alike_with_and_without_imports() {
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let mut outputs = Vec::new();
        for root in [
            "fn unused() {} fn helper() {} #[export] fn api() { helper(); } fn main() {}",
            "import lib; fn unused() {} fn helper() {} #[export] fn api() { helper(); } fn main() {}",
        ] {
            let mut sources = InMemoryModuleSource::new();
            sources.add_file("root.cyt", root);
            sources.add_file("lib.cyt", "pub fn lib_unused() {}");
            let c = crate::compile_program("root.cyt", &sources, profile).unwrap();
            assert!(!c.contains("unused(") && !c.contains("lib_unused"), "{c}");
            assert!(c.contains("helper(") && c.contains("api("), "{c}");
            outputs.push(c);
        }
        assert_eq!(outputs[0], outputs[1]);
    }
}

fn function_lines(c: &str) -> Vec<&str> {
    c.lines()
        .filter(|line| line.ends_with(';') || line.ends_with(" {"))
        .filter(|line| line.contains('(') && !line.starts_with([' ', '#', '/']))
        .collect()
}

fn assert_linkage(c: &str, name: &str, external: bool) {
    let lines: Vec<_> = function_lines(c)
        .into_iter()
        .filter(|line| line.contains(&format!(" {name}(")) || line.contains(&format!("*{name}(")))
        .collect();
    assert_eq!(lines.len(), 2, "{name}\n{c}");
    for line in lines {
        assert_eq!(line.starts_with("static "), !external, "{name}: {line}");
    }
}

#[test]
fn only_exports_externs_and_the_freestanding_main_have_external_linkage() {
    let source = "import std;
        extern \"C\" fn dispatch(cb: fn(i32) -> i32) -> i32;
        #[callback] fn handler(x: i32) -> i32 { return x; }
        pub fn visible() -> i32 { return 1; }
        fn plain() -> i32 { return visible(); }
        #[export] fn api() -> i32 { return plain(); }
        fn main() -> i32 {
            std.char_from_u32(65);
            return dispatch(handler);
        }";
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", source);
    let freestanding =
        crate::compile_program("root.cyt", &sources, TargetProfile::Freestanding).unwrap();
    for name in ["visible", "plain", "handler", "char_from_u32"] {
        assert_linkage(&freestanding, name, false);
    }
    for name in ["api", "main"] {
        assert_linkage(&freestanding, name, true);
    }
    assert!(
        freestanding.contains("extern i32 dispatch("),
        "{freestanding}"
    );

    let hosted = crate::compile_program("root.cyt", &sources, TargetProfile::Hosted).unwrap();
    for name in [
        "visible",
        "plain",
        "handler",
        "char_from_u32",
        "cytlus_entry_body",
    ] {
        assert_linkage(&hosted, name, false);
    }
    assert_linkage(&hosted, "api", true);
    assert_eq!(hosted.matches("int main(void) {").count(), 1, "{hosted}");
    assert!(!hosted.contains("static int main"), "{hosted}");
}
