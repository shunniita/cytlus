//! snapshot比較のTrimEndが隠す、期待Cの末尾改行の欠落・重複を検出します。

fn has_one_terminal_newline(bytes: &[u8]) -> bool {
    let body = bytes
        .strip_suffix(b"\r\n")
        .or_else(|| bytes.strip_suffix(b"\n"));
    body.is_some_and(|body| !body.ends_with(b"\r") && !body.ends_with(b"\n"))
}

#[test]
fn expected_c_snapshots_have_exactly_one_terminal_newline() {
    let directory =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshot/expected");
    let mut files: Vec<_> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "c"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no expected C snapshots were found");

    for path in files {
        let bytes = std::fs::read(&path).unwrap();
        assert!(
            has_one_terminal_newline(&bytes),
            "{} must end with exactly one LF or CRLF newline; regenerate with tests/snapshot/run_snapshot.ps1 --update",
            path.display()
        );
    }
}

#[test]
fn single_lf_and_crlf_terminal_newlines_are_accepted() {
    for text in ["int main(void) {}\n", "int main(void) {}\r\n"] {
        assert!(has_one_terminal_newline(text.as_bytes()), "{text:?}");
    }
}

#[test]
fn missing_or_repeated_terminal_newlines_are_rejected() {
    for text in [
        "",
        "int main(void) {}",
        "int main(void) {}\r",
        "int main(void) {}\n\n",
        "int main(void) {}\r\n\r\n",
        "int main(void) {}\n\r\n",
        "int main(void) {}\r\n\n",
        "int main(void) {}\r\r\n",
        "int main(void) {}\n ",
    ] {
        assert!(!has_one_terminal_newline(text.as_bytes()), "{text:?}");
    }
}
