//! `--freestanding` の CLI 契約（引数の解釈・誤りの拒否・出力）を検証します。

use std::ffi::OsStr;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use cytlus::{CompileInput, TargetProfile, compile_with_profile};

const SOURCE: &str = "fn main() -> i32 { return 1 + 2; }\n";

fn source_path(stem: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{stem}.cyt"));
    fs::write(&path, SOURCE).expect("failed to write the test source");
    path
}

fn cytlusc<T: AsRef<OsStr>>(args: &[T]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cytlusc"))
        .args(args)
        .output()
        .expect("failed to run cytlusc")
}

fn expected(profile: TargetProfile, path: &str) -> String {
    let c = compile_with_profile(
        CompileInput {
            source_name: path,
            source: SOURCE,
        },
        profile,
    )
    .expect("the source must compile");
    format!("{c}\n")
}

fn assert_usage_error(out: &Output, case: &str) {
    assert_eq!(out.status.code(), Some(1), "{case}");
    assert!(out.stdout.is_empty(), "{case}: stdout must be empty");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("[--freestanding] <source_file>"),
        "{case}: {stderr}"
    );
}

#[test]
fn freestanding_flag_writes_the_freestanding_output() {
    let path = source_path("fs_cli_ok");
    let path = path.to_str().unwrap();
    let out = cytlusc(&["--freestanding", path]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        expected(TargetProfile::Freestanding, path)
    );
}

#[test]
fn without_the_flag_extra_arguments_are_still_ignored() {
    let path = source_path("fs_cli_legacy");
    let path = path.to_str().unwrap();
    let out = cytlusc(&[path, "extra", "--other"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        expected(TargetProfile::Hosted, path)
    );
}

#[cfg(any(unix, windows))]
#[test]
fn only_the_selected_source_argument_needs_to_be_unicode() {
    #[cfg(unix)]
    use std::os::unix::ffi::OsStrExt;
    #[cfg(windows)]
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};

    #[cfg(unix)]
    let invalid = OsStr::from_bytes(b"invalid\xff");
    #[cfg(windows)]
    let invalid_name = OsString::from_wide(&[0xd800]);
    #[cfg(windows)]
    let invalid = invalid_name.as_os_str();

    let path = source_path("fs_cli_native_args");
    let source = path.as_os_str();
    let flag = OsStr::new("--freestanding");
    let hosted = cytlusc(&[source, invalid]);
    assert!(hosted.status.success());
    assert_eq!(
        hosted.stdout,
        expected(TargetProfile::Hosted, path.to_str().unwrap()).as_bytes()
    );
    assert!(hosted.stderr.is_empty());
    assert_usage_error(&cytlusc(&[source, invalid, flag]), "misplaced flag");
    assert_usage_error(
        &cytlusc(&[flag, source, invalid]),
        "extra after freestanding",
    );

    for args in [vec![invalid], vec![flag, invalid]] {
        let output = cytlusc(&args);
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        assert!(
            output
                .stderr
                .starts_with(b"Source file path is not valid Unicode")
        );
    }
}

#[test]
fn misplaced_or_incomplete_freestanding_arguments_are_rejected() {
    let path = source_path("fs_cli_bad");
    let path = path.to_str().unwrap();
    for (case, args) in [
        ("flag only", vec!["--freestanding"]),
        ("extra after source", vec!["--freestanding", path, "extra"]),
        ("flag after source", vec![path, "--freestanding"]),
        (
            "repeated flag",
            vec!["--freestanding", "--freestanding", path],
        ),
        (
            "repeated flag only",
            vec!["--freestanding", "--freestanding"],
        ),
    ] {
        assert_usage_error(&cytlusc(&args), case);
    }
}

#[test]
fn no_arguments_keep_the_original_usage_message() {
    let out = cytlusc::<&str>(&[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("<source_file>"), "{stderr}");
    assert!(!stderr.contains("--freestanding"), "{stderr}");
}
