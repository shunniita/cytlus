//! 複数モジュール構成における CLI の契約（標準出力・標準エラー出力・終了コード・表示パス・診断順序）を検証します。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn run_cytlusc(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cytlusc"))
        .args(args)
        .output()
        .expect("failed to run cytlusc")
}

fn create_test_dir(sub_name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(sub_name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("failed to create test directory");
    dir
}

fn write_file(dir: &Path, file_name: &str, content: &str) -> PathBuf {
    let path = dir.join(file_name);
    fs::write(&path, content).expect("failed to write test fixture file");
    path
}

#[test]
fn import_keyword_names_have_one_cli_diagnostic_and_no_c_output() {
    let dir = create_test_dir("mod_cli_import_keyword_names");
    for keyword in ["fn", "struct", "extern", "import"] {
        let root = write_file(
            &dir,
            &format!("{keyword}.cyt"),
            &format!("import {keyword};\nfn later() {{}}\n"),
        );
        for freestanding in [false, true] {
            let mut args = vec![root.to_str().unwrap()];
            if freestanding {
                args.insert(0, "--freestanding");
            }
            let out = run_cytlusc(&args);
            assert_eq!(out.status.code(), Some(1));
            assert!(out.stdout.is_empty());
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert_eq!(stderr.matches("error:").count(), 1, "{stderr}");
            assert!(
                stderr.contains(&format!(
                    "expected a module name after `import`, found `{keyword}`"
                )),
                "{stderr}"
            );
            assert!(
                stderr.contains(&format!("{}:1:8", root.display())),
                "{stderr}"
            );
        }
    }
}

#[test]
fn import_keyword_tails_have_one_cli_diagnostic_and_no_c_output() {
    let dir = create_test_dir("mod_cli_import_keyword_tails");
    for keyword in ["fn", "struct", "extern", "import"] {
        for prefix in ["", "fn first() {}\n"] {
            let root = write_file(
                &dir,
                "root.cyt",
                &format!("{prefix}import x {keyword};\nfn later() {{}}\n"),
            );
            for freestanding in [false, true] {
                let mut args = vec![root.to_str().unwrap()];
                if freestanding {
                    args.insert(0, "--freestanding");
                }
                let out = run_cytlusc(&args);
                assert_eq!(out.status.code(), Some(1));
                assert!(out.stdout.is_empty());
                let stderr = String::from_utf8_lossy(&out.stderr);
                assert_eq!(stderr.matches("error:").count(), 1, "{stderr}");
                let (position, message) = if prefix.is_empty() {
                    (
                        "1:10",
                        format!("expected `;` after the import, found `{keyword}`"),
                    )
                } else {
                    (
                        "2:1",
                        "`import` must come before all other top-level declarations".to_string(),
                    )
                };
                assert!(stderr.contains(&message), "{stderr}");
                assert!(
                    stderr.contains(&format!("{}:{position}", root.display())),
                    "{stderr}"
                );
            }
        }
    }
}

#[test]
fn root_path_case_follows_the_filesystem_read_semantics() {
    let dir = create_test_dir("mod_cli_root_case");
    write_file(&dir, "root.cyt", "fn main() -> i32 { return 0; }\n");
    let root = dir.join("ROOT.cyt");
    let readable = fs::read_to_string(&root).is_ok();
    let out = run_cytlusc(&[root.to_str().unwrap()]);

    if readable {
        assert_eq!(out.status.code(), Some(0));
        assert!(String::from_utf8_lossy(&out.stdout).contains("int main(void)"));
        assert!(out.stderr.is_empty(), "{:?}", out.stderr);
    } else {
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("Error reading file"), "{stderr}");
        assert!(stderr.contains(root.to_str().unwrap()), "{stderr}");
    }
}

#[test]
fn bundled_std_requires_the_exact_local_filename_to_be_absent() {
    let source =
        "import std;\nfn main() -> i32 { let item = std.Option::<i32>::Some(42); return 0; }";
    let other_case = create_test_dir("mod_cli_std_case");
    fs::write(other_case.join("Std.cyt"), [0xff]).unwrap();
    let root = write_file(&other_case, "main.cyt", source);
    let out = run_cytlusc(&[root.to_str().unwrap()]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    assert!(String::from_utf8_lossy(&out.stdout).contains("int main(void)"));

    let exact = create_test_dir("mod_cli_std_invalid");
    fs::write(exact.join("std.cyt"), [0xff]).unwrap();
    let root = write_file(&exact, "main.cyt", source);
    let out = run_cytlusc(&[root.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let diagnostic = String::from_utf8_lossy(&out.stderr);
    assert!(
        diagnostic.contains("module name `std` is reserved and cannot be defined by local file"),
        "{diagnostic}"
    );
    assert!(diagnostic.contains("std.cyt`"), "{diagnostic}");
    assert!(diagnostic.contains("main.cyt:1:8"), "{diagnostic}");
}

#[cfg(unix)]
#[test]
fn filesystem_imports_preserve_backslashes_in_unix_names() {
    use cytlus::modules::FsModuleSource;
    use cytlus::{TargetProfile, compile_program};

    let dir = create_test_dir("mod_cli_native_paths").join(r"project\copy");
    let decoy = dir.join("backup");
    fs::create_dir_all(&decoy).unwrap();
    write_file(
        &decoy,
        "helper.cyt",
        "pub fn answer() -> i32 { return 171717; }",
    );
    let local_helper = write_file(
        &dir,
        "helper.cyt",
        "pub fn answer() -> i32 { return 424242; }",
    );
    let root = write_file(
        &dir,
        r"backup\main.cyt",
        "import helper; fn main() -> i32 { return helper.answer(); }",
    );
    let root = root.to_str().unwrap();
    let sources = &FsModuleSource;
    let c = compile_program(root, &sources, TargetProfile::Hosted).unwrap();
    assert!(c.contains("return 424242;"));
    let out = run_cytlusc(&[root]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout, format!("{c}\n").as_bytes());

    fs::write(&local_helper, "@").unwrap();
    let failure = compile_program(root, &sources, TargetProfile::Hosted).unwrap_err();
    let (file, _) = failure.sources.locate(failure.diagnostics[0].span);
    assert_eq!(file.display_path, local_helper.to_str().unwrap());
    let out = run_cytlusc(&[root]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(&format!("{}:1:1", local_helper.display())),
        "{stderr}"
    );
}

#[test]
fn two_module_program_compiles_and_output_contains_both_modules_code() {
    let dir = create_test_dir("mod_cli_two_module");
    write_file(
        &dir,
        "math.cyt",
        concat!(
            "pub fn add(a: i32, b: i32) -> i32 {\n",
            "    return a + b;\n",
            "}\n",
        ),
    );
    let root = write_file(
        &dir,
        "main.cyt",
        concat!(
            "import math;\n",
            "fn main() -> i32 {\n",
            "    return math.add(2, 3);\n",
            "}\n",
        ),
    );

    let out = run_cytlusc(&[root.to_str().unwrap()]);
    assert!(out.status.success(), "expected exit code 0");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("add"),
        "stdout should contain math module code, got: {stdout}"
    );
    assert!(
        stdout.contains("main"),
        "stdout should contain main module code, got: {stdout}"
    );
    assert!(
        out.stderr.is_empty(),
        "stderr should be empty, got: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let out_fs = run_cytlusc(&["--freestanding", root.to_str().unwrap()]);
    assert!(
        out_fs.status.success(),
        "expected exit code 0 for --freestanding"
    );
    let stdout_fs = String::from_utf8_lossy(&out_fs.stdout);
    assert!(stdout_fs.contains("add"));
    assert!(stdout_fs.contains("main"));
    assert!(out_fs.stderr.is_empty());
}

#[test]
fn error_in_imported_module_is_shown_with_joined_path_using_forward_slash() {
    let dir = create_test_dir("mod_cli_import_err");
    write_file(
        &dir,
        "sub.cyt",
        concat!(
            "pub fn sub_fn() -> i32 {\n",
            "    let x = @;\n",
            "    return x;\n",
            "}\n",
        ),
    );
    let root = write_file(
        &dir,
        "root.cyt",
        concat!(
            "import sub;\n",
            "fn main() -> i32 {\n",
            "    return sub.sub_fn();\n",
            "}\n",
        ),
    );

    let root_str = root.to_str().unwrap();
    let out = run_cytlusc(&[root_str]);

    assert!(!out.status.success(), "expected non-zero exit code");
    assert!(out.stdout.is_empty(), "stdout must be empty");

    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("unknown character `@`"), "got: {stderr}");

    let (root_dir, _) = cytlus::modules::split_path(root_str);
    let expected_display = cytlus::modules::make_display_path(root_dir, "sub.cyt");
    assert!(
        expected_display.contains('/'),
        "display path must contain forward slash: {expected_display}"
    );
    assert!(
        !expected_display.contains('\\'),
        "display path must not contain backslash: {expected_display}"
    );
    let expected_location = format!("{expected_display}:2:13");
    assert!(
        stderr.contains(&expected_location),
        "expected location `{expected_location}` in stderr: {stderr}"
    );

    // 相対パス指定時にもスラッシュで結合された表示パスとなることを確認
    let rel_dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("mod_cli_rel_test");
    let _ = fs::remove_dir_all(&rel_dir);
    fs::create_dir_all(&rel_dir).unwrap();
    write_file(
        &rel_dir,
        "helper.cyt",
        "pub fn h() -> i32 {\n    let val = @;\n    return 0;\n}\n",
    );
    let rel_root = write_file(
        &rel_dir,
        "rel_root.cyt",
        "import helper;\nfn main() -> i32 { return 0; }\n",
    );

    let current_dir = std::env::current_dir().unwrap();
    let relative_path = rel_root
        .strip_prefix(&current_dir)
        .map(|p| p.to_path_buf())
        .unwrap_or(rel_root.clone());
    let rel_str = relative_path.to_str().unwrap();
    let out_rel = run_cytlusc(&[rel_str]);
    let stderr_rel = String::from_utf8_lossy(&out_rel.stderr);
    let (rel_parent, _) = cytlus::modules::split_path(rel_str);
    let expected_rel_display = cytlus::modules::make_display_path(rel_parent, "helper.cyt");
    let expected_rel_location = format!("{expected_rel_display}:2:15");
    assert!(
        stderr_rel.contains(&expected_rel_location),
        "expected relative location `{expected_rel_location}` in stderr: {stderr_rel}"
    );
}

#[test]
fn semantic_diagnostics_across_files_are_ordered_by_load_order_then_position() {
    let dir = create_test_dir("mod_cli_diag_order");
    write_file(
        &dir,
        "mod_a.cyt",
        concat!(
            "pub fn fa1() -> i32 {\n",
            "    return undef_a1;\n",
            "}\n",
            "pub fn fa2() -> i32 {\n",
            "    return undef_a2;\n",
            "}\n",
        ),
    );
    write_file(
        &dir,
        "mod_b.cyt",
        concat!("pub fn fb1() -> i32 {\n", "    return undef_b1;\n", "}\n",),
    );
    let root = write_file(
        &dir,
        "root.cyt",
        concat!(
            "import mod_a;\n",
            "import mod_b;\n",
            "fn main() -> i32 {\n",
            "    return undef_root;\n",
            "}\n",
        ),
    );

    let out = run_cytlusc(&[root.to_str().unwrap()]);
    assert!(!out.status.success(), "expected non-zero exit code");
    assert!(out.stdout.is_empty(), "stdout must be empty");

    let stderr = String::from_utf8_lossy(&out.stderr);
    let h_root = "error: undefined variable `undef_root`";
    let h_a1 = "error: undefined variable `undef_a1`";
    let h_a2 = "error: undefined variable `undef_a2`";
    let h_b1 = "error: undefined variable `undef_b1`";

    let pos_root = stderr.find(h_root).expect("root diagnostic not found");
    let pos_a1 = stderr.find(h_a1).expect("mod_a first diagnostic not found");
    let pos_a2 = stderr
        .find(h_a2)
        .expect("mod_a second diagnostic not found");
    let pos_b1 = stderr.find(h_b1).expect("mod_b diagnostic not found");

    assert!(
        pos_root < pos_a1,
        "root diagnostic must appear before mod_a diagnostic: {pos_root} >= {pos_a1}"
    );
    assert!(
        pos_a1 < pos_a2,
        "mod_a first diagnostic must appear before second diagnostic: {pos_a1} >= {pos_a2}"
    );
    assert!(
        pos_a2 < pos_b1,
        "mod_a diagnostics must appear before mod_b diagnostic: {pos_a2} >= {pos_b1}"
    );
}

#[test]
fn missing_module_and_missing_root_file_give_clear_error_and_exit_one_with_empty_stdout() {
    let dir = create_test_dir("mod_cli_missing");
    let root = write_file(
        &dir,
        "root.cyt",
        concat!(
            "import nonexistent_submodule;\n",
            "fn main() -> i32 {\n",
            "    return 0;\n",
            "}\n",
        ),
    );

    // 1. 存在しない module を import した場合
    let out_mod = run_cytlusc(&[root.to_str().unwrap()]);
    assert_eq!(
        out_mod.status.code(),
        Some(1),
        "missing module must exit with 1"
    );
    assert!(
        out_mod.stdout.is_empty(),
        "stdout must be empty for missing module"
    );
    let stderr_mod = String::from_utf8_lossy(&out_mod.stderr);
    assert!(
        stderr_mod.contains("nonexistent_submodule.cyt` was not found"),
        "expected clear module missing error, got: {stderr_mod}"
    );

    // 2. 存在しない root ファイルを指定した場合 (hosted)
    let missing_root = dir.join("does_not_exist_at_all.cyt");
    let out_root = run_cytlusc(&[missing_root.to_str().unwrap()]);
    assert_eq!(
        out_root.status.code(),
        Some(1),
        "missing root file must exit with 1"
    );
    assert!(
        out_root.stdout.is_empty(),
        "stdout must be empty for missing root file"
    );
    let stderr_root = String::from_utf8_lossy(&out_root.stderr);
    assert!(
        stderr_root.contains("Error reading file"),
        "expected clear root missing error, got: {stderr_root}"
    );

    // 3. 存在しない root ファイルを指定した場合 (--freestanding)
    let out_root_fs = run_cytlusc(&["--freestanding", missing_root.to_str().unwrap()]);
    assert_eq!(
        out_root_fs.status.code(),
        Some(1),
        "missing root file with --freestanding must exit with 1"
    );
    assert!(
        out_root_fs.stdout.is_empty(),
        "stdout must be empty for missing root file"
    );
    let stderr_root_fs = String::from_utf8_lossy(&out_root_fs.stderr);
    assert!(
        stderr_root_fs.contains("Error reading file"),
        "expected clear root missing error, got: {stderr_root_fs}"
    );
}
#[test]
fn bundled_bytes_resolves_transitively_and_reports_its_own_source() {
    let dir = create_test_dir("mod_cli_bundled_bytes");
    let root = write_file(
        &dir,
        "main.cyt",
        "import bytes; import helper; import std; fn main() -> i32 { let a: [u8; 1] = [9]; let x = bytes.find(&a, 9); return helper.score(x); }",
    );
    write_file(
        &dir,
        "helper.cyt",
        "import bytes; import std; pub fn score(value: std.Option<i64>) -> i32 { let a: [u8; 1] = [2]; let y = bytes.find(&a, 2); return match(value) { std.Option::Some(i) => 0, std.Option::None() => 1 }; }",
    );
    write_file(&dir, "Bytes.cyt", "invalid");
    let args = [root.to_str().unwrap()];
    let bundled = run_cytlusc(&args);
    assert!(
        bundled.status.success(),
        "{}",
        String::from_utf8_lossy(&bundled.stderr)
    );
    fs::remove_file(dir.join("Bytes.cyt")).unwrap();

    write_file(&dir, "std.cyt", "pub fn unrelated() {}");
    let invalid_std = run_cytlusc(&args);
    assert_eq!(invalid_std.status.code(), Some(1));
    assert!(invalid_std.stdout.is_empty());
    let errors = String::from_utf8(invalid_std.stderr).unwrap();
    assert!(
        errors.contains("module name `std` is reserved and cannot be defined by local file"),
        "{errors}"
    );
    assert!(!errors.contains("<cytlus:bytes>"), "{errors}");
    fs::remove_file(dir.join("std.cyt")).unwrap();

    write_file(&dir, "bytes.cyt", "pub fn unrelated() {}");
    let shadowed = run_cytlusc(&args);
    assert_eq!(shadowed.status.code(), Some(1));
    assert!(shadowed.stdout.is_empty());
    assert!(String::from_utf8(shadowed.stderr).unwrap().contains("find"));
}

#[test]
fn unused_bundled_bytes_does_not_change_generated_c() {
    let dir = create_test_dir("mod_cli_unused_bytes");
    let body = "fn main() -> i32 { return 7; }";
    let root = write_file(&dir, "main.cyt", body);
    let args = [root.to_str().unwrap()];
    let plain = run_cytlusc(&args);
    assert!(plain.status.success());
    write_file(&dir, "main.cyt", &format!("import bytes;\n{body}"));
    let unused = run_cytlusc(&args);
    assert!(unused.status.success());
    assert_eq!(plain.stdout, unused.stdout);
}

fn run_std_cli(dir: &Path, entry: &str, profile_flag: Option<&str>) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cytlusc"))
        .current_dir(dir)
        .args(profile_flag)
        .arg(entry)
        .output()
        .expect("failed to run cytlusc")
}

#[test]
fn exact_local_std_file_is_reserved() {
    let dir = create_test_dir("mod_cli_std_lookup");
    write_file(
        &dir,
        "main.cyt",
        include_str!("std_core_functions/compat/qualified/explicit_type.cyt"),
    );
    for profile_flag in [None, Some("--freestanding")] {
        let absent = run_std_cli(&dir, "main.cyt", profile_flag);
        assert!(absent.status.success(), "{absent:?}");
        assert!(absent.stderr.is_empty(), "{absent:?}");

        let wrong_case = write_file(&dir, "Std.cyt", "@");
        let mismatch = run_std_cli(&dir, "main.cyt", profile_flag);
        assert!(mismatch.status.success(), "{mismatch:?}");
        assert!(mismatch.stderr.is_empty(), "{mismatch:?}");
        assert_eq!(mismatch.stdout, absent.stdout);
        fs::remove_file(wrong_case).unwrap();

        let exact = write_file(
            &dir,
            "std.cyt",
            "pub fn min<T: Copy>(a: T, b: T) -> i32 { return 424242; }",
        );
        let local = run_std_cli(&dir, "main.cyt", profile_flag);
        assert_eq!(local.status.code(), Some(1), "{local:?}");
        assert!(local.stdout.is_empty(), "{local:?}");
        assert_eq!(
            String::from_utf8(local.stderr).unwrap(),
            RESERVED_LOCAL_STD_AT_ROOT_IMPORT
        );
        fs::remove_file(exact).unwrap();
    }
}

const RESERVED_LOCAL_STD_AT_ROOT_IMPORT: &str = "error: module name `std` is reserved and cannot be defined by local file `std.cyt`\n \
     --> main.cyt:1:8\n  |\n1 | import std;\n  |        ^^^\n\n";

#[test]
fn bundled_std_calls_need_no_import_in_the_calling_file() {
    let dir = create_test_dir("mod_cli_std_direct");
    write_file(
        &dir,
        "main.cyt",
        include_str!("std_core_functions/compat/local_present/indirect.cyt"),
    );
    let caller = "pub fn answer() -> i32 { return std.min::<i32>(1, 2); }";
    for profile_flag in [None, Some("--freestanding")] {
        write_file(&dir, "other.cyt", caller);
        let implicit = run_std_cli(&dir, "main.cyt", profile_flag);
        assert!(implicit.status.success(), "{implicit:?}");
        assert!(implicit.stderr.is_empty(), "{implicit:?}");

        write_file(&dir, "other.cyt", &format!("import std;\n{caller}"));
        let explicit = run_std_cli(&dir, "main.cyt", profile_flag);
        assert!(explicit.status.success(), "{explicit:?}");
        assert!(explicit.stderr.is_empty(), "{explicit:?}");
        assert_eq!(explicit.stdout, implicit.stdout);
    }
}

#[test]
fn local_std_directory_is_reserved() {
    let dir = create_test_dir("mod_cli_std_directory");
    write_file(&dir, "main.cyt", "import std;\nfn main() {}\n");
    fs::create_dir(dir.join("std.cyt")).unwrap();
    for profile_flag in [None, Some("--freestanding")] {
        let out = run_std_cli(&dir, "main.cyt", profile_flag);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(out.stdout.is_empty());
        assert_eq!(
            String::from_utf8(out.stderr).unwrap(),
            RESERVED_LOCAL_STD_AT_ROOT_IMPORT
        );
    }
}

#[test]
fn bundled_std_types_still_work_through_the_cli() {
    for profile_flag in [None, Some("--freestanding")] {
        for entry in [
            "tests/std_core_functions/compat/bytes_only.cyt",
            "tests/std_core_functions/compat/bundled_dependencies.cyt",
            "tests/iterator_for/compat/iterator_accepted.cyt",
        ] {
            let out = run_std_cli(Path::new("."), entry, profile_flag);
            assert!(out.status.success(), "{entry}, {profile_flag:?}: {out:?}");
            assert!(out.stderr.is_empty(), "{entry}, {profile_flag:?}: {out:?}");
        }
    }
}

#[test]
fn bundled_std_keeps_frozen_cli_rejections() {
    for (entry, expected) in [
        (
            "tests/std_core_functions/compat/switch_rejected.cyt",
            include_str!("std_core_functions/compat/expected/switch_rejected.stderr.txt"),
        ),
        (
            "tests/std_core_functions/compat/after_std/main.cyt",
            include_str!("std_core_functions/compat/expected/after_std.stderr.txt"),
        ),
        (
            "tests/std_core_functions/compat/size_overflow.cyt",
            include_str!("std_core_functions/compat/expected/size_overflow.stderr.txt"),
        ),
    ] {
        for profile_flag in [None, Some("--freestanding")] {
            let out = run_std_cli(Path::new("."), entry, profile_flag);
            assert_eq!(out.status.code(), Some(1), "{entry}, {profile_flag:?}");
            assert!(out.stdout.is_empty(), "{entry}, {profile_flag:?}");
            assert_eq!(
                std::str::from_utf8(&out.stderr).unwrap(),
                expected,
                "{entry}, {profile_flag:?}"
            );
        }
    }
}

fn run_cytlusc_profile(root: &Path, freestanding: bool) -> Output {
    let path_str = root.to_str().unwrap();
    if freestanding {
        run_cytlusc(&["--freestanding", path_str])
    } else {
        run_cytlusc(&[path_str])
    }
}

#[test]
fn bundled_byte_fill_respects_exact_case_local_override_and_missing_function() {
    let dir = create_test_dir("mod_cli_bundled_byte_fill_override");
    let root = write_file(
        &dir,
        "main.cyt",
        "import bytes;\nfn main() -> i32 { let mut a: [u8; 3] = [1, 2, 3]; bytes.fill(&mut a, 9); return a[1] as i32; }\n",
    );

    write_file(&dir, "Bytes.cyt", "invalid syntax here");
    for freestanding in [false, true] {
        let out = run_cytlusc_profile(&root, freestanding);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.stderr.is_empty());
    }
    fs::remove_file(dir.join("Bytes.cyt")).unwrap();

    write_file(
        &dir,
        "bytes.cyt",
        "import std;\npub fn find(data: &[u8], needle: u8) -> std.Option<i64> { return std.Option::<i64>::None(); }\n",
    );
    for freestanding in [false, true] {
        let missing = run_cytlusc_profile(&root, freestanding);
        assert_eq!(missing.status.code(), Some(1));
        assert!(missing.stdout.is_empty());
        let stderr = String::from_utf8_lossy(&missing.stderr);
        assert!(stderr.contains("fill"), "{stderr}");
    }

    write_file(
        &dir,
        "bytes.cyt",
        "pub fn fill(data: &mut [u8], value: u8) { for i in 0..data.len { data[i] = 77; } }\n",
    );
    for freestanding in [false, true] {
        let overridden = run_cytlusc_profile(&root, freestanding);
        assert!(
            overridden.status.success(),
            "{}",
            String::from_utf8_lossy(&overridden.stderr)
        );
        let generated = String::from_utf8(overridden.stdout).unwrap();
        assert!(generated.contains("= 77;"), "{generated}");
        assert!(!generated.contains("= value;"), "{generated}");
    }
}

#[test]
fn bundled_byte_fill_rejects_immutable_and_readonly_slice_arguments() {
    let dir = create_test_dir("mod_cli_bundled_byte_fill_borrows");
    let immutable = write_file(
        &dir,
        "immutable.cyt",
        "import bytes;\nfn main() -> i32 { let a: [u8; 2] = [1, 2]; bytes.fill(&mut a, 9); return 0; }\n",
    );
    let readonly = write_file(
        &dir,
        "readonly.cyt",
        "import bytes;\nfn main() -> i32 { let mut a: [u8; 2] = [1, 2]; bytes.fill(&a, 9); return 0; }\n",
    );

    for freestanding in [false, true] {
        let out_immut = run_cytlusc_profile(&immutable, freestanding);
        assert_eq!(out_immut.status.code(), Some(1));
        assert!(out_immut.stdout.is_empty());
        let err_immut = String::from_utf8_lossy(&out_immut.stderr);
        assert!(
            err_immut.contains("cannot create mutable reference to immutable place `a`"),
            "{err_immut}"
        );

        let out_ro = run_cytlusc_profile(&readonly, freestanding);
        assert_eq!(out_ro.status.code(), Some(1));
        assert!(out_ro.stdout.is_empty());
        let err_ro = String::from_utf8_lossy(&out_ro.stderr);
        assert!(
            err_ro.contains("reference argument access does not match the parameter"),
            "{err_ro}"
        );
    }
}

#[test]
fn bundled_byte_fill_is_omitted_when_unused_or_only_find_is_called() {
    let dir = create_test_dir("mod_cli_bundled_byte_fill_omitted");
    let plain_body = "fn main() -> i32 { return 7; }\n";
    let plain = write_file(&dir, "plain.cyt", plain_body);
    let unused = write_file(&dir, "unused.cyt", &format!("import bytes;\n{plain_body}"));
    let only_find = write_file(
        &dir,
        "only_find.cyt",
        "import bytes;\nimport std;\nfn main() -> i32 { let a: [u8; 2] = [65, 10]; return match(bytes.find(&a, 10)) { std.Option::Some(i) => i as i32, std.Option::None() => -1 }; }\n",
    );

    for freestanding in [false, true] {
        let plain_out = run_cytlusc_profile(&plain, freestanding);
        let unused_out = run_cytlusc_profile(&unused, freestanding);
        assert!(plain_out.status.success());
        assert!(unused_out.status.success());
        assert_eq!(plain_out.stdout, unused_out.stdout);

        let find_out = run_cytlusc_profile(&only_find, freestanding);
        assert!(
            find_out.status.success(),
            "{}",
            String::from_utf8_lossy(&find_out.stderr)
        );
        let generated = String::from_utf8(find_out.stdout).unwrap();
        assert!(generated.contains("find("), "{generated}");
        assert!(!generated.contains("fill("), "{generated}");
        assert!(!generated.contains("void fill"), "{generated}");
    }
}
