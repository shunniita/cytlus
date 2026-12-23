use super::CodeGenerator;
use crate::TargetProfile::{self, Freestanding, Hosted};
use crate::modules::{InMemoryModuleSource, load_provisional_iterators};

const CHECK: &str = "let b: [u8; 1] = [0]; if let t = strview::from_utf8(&b) {} else {}";

fn runtime(source: &str, profile: TargetProfile) -> Vec<String> {
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    let mut pass = load_provisional_iterators("main.cyt", &files, &Default::default(), profile);
    assert!(pass.diagnostics.is_empty(), "{:?}", pass.diagnostics);
    assert!(pass.candidates.is_empty());
    let validated = crate::validated::analyze_loaded(&mut pass.loaded, pass.bundled_std).unwrap();
    let generator = CodeGenerator::with_profile(&validated, profile);
    if profile == Freestanding {
        assert!(generator.names.io.headers().is_empty());
    }
    generator.io_runtime()
}

#[test]
fn validator_follows_only_reachable_utf8_borrows() {
    for profile in [Hosted, Freestanding] {
        for source in [
            format!("fn main() {{ {CHECK} let x = \"x\"; if let s = x[0..1] {{}} else {{}} }}"),
            format!("fn main() {{ let f = fn() -> Unit {{ {CHECK} }}; f(); }}"),
            format!("fn check<T>(x: T) {{ {CHECK} }} fn main() {{ check(1); check(true); }}"),
        ] {
            let sections = runtime(&source, profile);
            assert_eq!(sections.len(), 1, "{source}");
            let helper = &sections[0];
            assert!(helper.contains("static inline int cytlus_io_validate_utf8("));
            assert_eq!(helper.contains("size_t"), profile == Hosted);
            assert_eq!(
                helper.contains("u64 cytlus_io_len"),
                profile == Freestanding
            );
        }
        let unused = format!(
            "fn dead() {{ {CHECK} }} fn main() {{ let x = \"x\"; if let s = x[0..1] {{}} else {{}} }}"
        );
        assert!(runtime(&unused, profile).is_empty());
    }
}

#[test]
fn print_bytes_and_from_utf8_share_one_definition() {
    let source = format!("import io; fn main() {{ {CHECK} io.print_bytes(&b); }}");
    let sections = runtime(&source, Hosted).join("\n");
    assert!(sections.contains("cytlus_io_write_bytes("));
    assert_eq!(
        sections
            .matches("static inline int cytlus_io_validate_utf8(")
            .count(),
        1
    );
}

fn write_oracle(path: &std::path::Path) -> usize {
    use std::io::Write;
    let mut out = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut count = 0;
    let mut record = |bytes: &[u8]| {
        let mut row = [0; 10];
        row[0] = bytes.len() as u8;
        row[1] = u8::from(std::str::from_utf8(bytes).is_err());
        row[2..2 + bytes.len()].copy_from_slice(bytes);
        out.write_all(&row).unwrap();
        count += 1;
    };
    for ch in (0..=0x10ffff).filter_map(char::from_u32) {
        record(ch.encode_utf8(&mut [0; 4]).as_bytes());
    }
    for lead in 0..=255 {
        for second in 0..=255 {
            record(&[lead, second]);
            // Exercise second-byte restrictions even when two bytes alone are truncated.
            record(&[lead, second, 0x80]);
            record(&[lead, second, 0x80, 0x80]);
        }
    }
    for bytes in [
        &[][..],
        b"a\0b",
        b"\0\xf4\x8f\xbf\xbfZ",
        b"x\x80",
        b"\xc2",
        b"a\xe0\xa0",
        b"\xf0\x90\x80",
        b"\xc0\x80",
        b"\xe0\x80\x80",
        b"\xed\xa0\x80",
        b"\xf4\x90\x80\x80",
        b"\xe1\x80A",
        b"\xf1\x80\x80A",
        b"\xe3\x81\x82\xff",
        b"ab\xf0\x9f\x98\x80\0x",
    ] {
        record(bytes);
    }
    out.flush().unwrap();
    count
}

#[test]
fn validate_utf8_matches_rust_at_both_page_boundaries() {
    use std::process::Command;
    let root = std::env::var_os("CYTLUS_UNIT_TEST_OUTPUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target"));
    let dir = root.join(format!("str-utf8-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let oracle = dir.join("oracle.bin");
    let count = write_oracle(&oracle);
    assert_eq!(count, 1_112_064 + 3 * 65_536 + 15);
    let mut tested = false;
    for compiler in ["gcc", "clang"] {
        if !Command::new(compiler)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
        {
            continue;
        }
        for profile in [Hosted, Freestanding] {
            let helpers = runtime(&format!("fn main() {{ {CHECK} }}"), profile).join("\n");
            let source = dir.join(format!("{compiler}-{profile:?}.c"));
            let exe = source.with_extension("exe");
            let mut command = Command::new(compiler);
            let prelude = if profile == Freestanding {
                command.arg("-ffreestanding");
                "#include <stdint.h>\ntypedef uint64_t u64;"
            } else {
                "#include <stddef.h>"
            };
            let harness = include_str!("utf8_tests.c");
            std::fs::write(&source, format!("{prelude}\n{helpers}\n{harness}")).unwrap();
            let built = command
                .args([
                    "-std=c11",
                    "-pedantic-errors",
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                ])
                .arg(&source)
                .arg("-o")
                .arg(&exe)
                .output()
                .unwrap();
            assert!(
                built.status.success(),
                "{}",
                String::from_utf8_lossy(&built.stderr)
            );
            let run = Command::new(&exe)
                .arg("oracle.bin")
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                run.status.success(),
                "{compiler}/{profile:?}: {} {}",
                run.status,
                String::from_utf8_lossy(&run.stderr)
            );
            assert_eq!(
                String::from_utf8(run.stdout).unwrap().trim(),
                count.to_string()
            );
            eprintln!("{compiler}/{profile:?}: {count} records");
            tested = true;
        }
    }
    assert!(tested, "GCC or Clang is required");
}
