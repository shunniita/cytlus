use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

pub fn run_c(c: &str, expected: i32) {
    static CASE: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "cytlus-iterator-for-{}-{}",
        std::process::id(),
        CASE.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("test.c");
    std::fs::write(
        &source,
        format!("{c}\n{}", include_str!("../traits/matrix/handler.c")),
    )
    .unwrap();
    for compiler in ["gcc", "clang"] {
        let exe = dir.join(format!("{compiler}.exe"));
        let output = Command::new(compiler)
            .args([
                "-std=c99",
                "-pedantic-errors",
                "-Werror=implicit-function-declaration",
                "-Werror=unused-function",
                "-Werror=parentheses",
                "-Werror=unused-label",
                "-Wall",
                "-Wextra",
                "-Werror",
            ])
            .arg(&source)
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap_or_else(|error| panic!("failed to run {compiler}: {error}"));
        assert!(
            output.status.success(),
            "{compiler}: {}\n{c}",
            String::from_utf8_lossy(&output.stderr)
        );
        let run = Command::new(exe).output().unwrap();
        assert_eq!(
            run.status.code(),
            Some(expected),
            "{compiler}: {run:?}\n{c}"
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}
