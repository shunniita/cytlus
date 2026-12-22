use super::*;
use std::{path::PathBuf, process::Command};

#[test]
fn order_helper_compiles_and_runs() {
    let names = super::tests::names();
    let helper = order_helper(&names, "compare");
    assert!(!helper.contains("memcmp"));
    let root = std::env::var_os("CYTLUS_UNIT_TEST_OUTPUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/str-order-tests")
        });
    let dir = root.join(format!("str-order-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cases: &[(&[u8], &[u8], i32)] = &[
        (b"", b"", 0),
        (b"", b"a", -1),
        (b"a", b"a", 0),
        (b"a", b"a\0", -1),
        (b"a\0b", b"a\0c", -1),
        (b"z", "é".as_bytes(), -1),
        (b"\x7f", b"\x80", -1),
        (b"\x7f", "é".as_bytes(), -1),
        ("é".as_bytes(), "e\u{301}".as_bytes(), 1),
        (b"A", b"a", -1),
        ("あ".as_bytes(), "い".as_bytes(), -1),
        (b"a\0b", b"a\0b", 0),
    ];
    let mut checks = String::new();
    for &(left, right, expected) in cases {
        for (l, r, sign) in [(left, right, expected), (right, left, -expected)] {
            let literal = |bytes: &[u8]| {
                format!(
                    "(cytlus_str){{(const unsigned char *)\"{}\", {}}}",
                    escaped_bytes(bytes),
                    bytes.len()
                )
            };
            let (l, r) = (literal(l), literal(r));
            let predicate = match sign {
                -1 => "<",
                0 => "==",
                1 => ">",
                _ => unreachable!(),
            };
            checks.push_str(&format!(
                "if (!(compare({l}, {r}) {predicate} 0)) return 1;\n"
            ));
        }
    }
    let needs = StringHelperNeeds {
        next_char: false,
        eq: false,
        compare: false,
        at_signed: false,
        at_unsigned: false,
        c_string: false,
    };
    let declaration = string_support(&names, needs, None).join("\n");
    assert!(!declaration.contains("compare"));
    let compilers: Vec<_> = ["gcc", "clang"]
        .into_iter()
        .filter(|compiler| {
            Command::new(compiler)
                .arg("--version")
                .output()
                .is_ok_and(|output| output.status.success())
        })
        .collect();
    assert!(
        !compilers.is_empty(),
        "GCC or Clang is required for the ordering helper execution test"
    );
    for profile in ["hosted", "freestanding"] {
        let preamble = if profile == "hosted" {
            "#include <stdint.h>\ntypedef int64_t i64;"
        } else {
            "typedef signed long long i64;"
        };
        let source = dir.join(format!("{profile}.c"));
        std::fs::write(
            &source,
            format!(
                "{preamble}\n{declaration}\n{helper}\nint main(void) {{\n{checks}return 0;\n}}\n"
            ),
        )
        .unwrap();
        for &compiler in &compilers {
            let exe = dir.join(format!("{profile}-{compiler}.exe"));
            let mut command = Command::new(compiler);
            command.args([
                "-std=c99",
                "-pedantic-errors",
                "-Wall",
                "-Wextra",
                "-Werror",
            ]);
            if profile == "freestanding" {
                command.arg("-ffreestanding");
            }
            let output = command.arg(&source).arg("-o").arg(&exe).output().unwrap();
            std::fs::write(
                dir.join(format!("{profile}-{compiler}.log")),
                &output.stderr,
            )
            .unwrap();
            assert!(
                output.status.success(),
                "{compiler}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let run = Command::new(exe).output().unwrap();
            assert_eq!(run.status.code(), Some(0), "{profile} {compiler}: {run:?}");
        }
    }
}
