use super::PROFILES;
use super::bindings::compile;

const STRING: &str = include_str!("../stdlib/string.cyt");
const SCAN: &str = r#"for _ in "A\0é界😀" {}"#;
const CREATE: &str = r#"
    let mut a = alloc.fixed(4);
    match (string.create(&mut a, 0)) {
        std.Result::Ok(s) => { string.free(&mut a, s); },
        std.Result::Err(_) => { return 20; },
    };
    alloc.finish(a);
"#;

fn generated(body: &str, declarations: &str, profile: crate::TargetProfile) -> String {
    compile(
        &format!("import string; import alloc; import std; {declarations} #[export] fn run_case() -> i32 {{ {body} return 7; }}"),
        STRING,
        profile,
    ).unwrap()
}

fn decoder(c: &str) -> &str {
    let start = c.find("static u32 cytlus_str_next_char(").unwrap();
    let end = c[start..].find("\n}").unwrap() + start + 2;
    &c[start..end]
}

#[test]
fn owned_string_decoder_requires_both_reachable_features() {
    for profile in PROFILES {
        let plain = generated(SCAN, "", profile);
        let dead_owned = generated(
            SCAN,
            &format!("fn unused() -> i32 {{ {CREATE} return 0; }}"),
            profile,
        );
        assert_eq!(decoder(&plain), decoder(&dead_owned));
        assert!(!decoder(&plain).contains("0xC2u"));
        assert!(!plain.contains("cytlus_string_view"));
        assert!(!plain.contains("cytlus_string_minimum"));
        let only_owned = generated(CREATE, r#"fn unused_scan() { for _ in "x" {} }"#, profile);
        assert!(!only_owned.contains("static u32 cytlus_str_next_char("));
        assert!(!only_owned.contains("cytlus_string_minimum"));
        let checked = generated(&format!("{CREATE} {SCAN}"), "", profile);
        assert!(
            decoder(&checked).contains("0xC2u"),
            "owned string and ordinary text scan require checked decoding: {checked}"
        );
        assert!(!checked.contains("cytlus_string_view"));
    }
}

#[test]
fn owned_string_reachable_type_keeps_checked_decode_and_trap() {
    for profile in PROFILES {
        // No allocator operation can be the reason that the trap entry remains.
        let c = generated(SCAN, "struct Holder { text: string.String }", profile);
        assert!(decoder(&c).contains("0xC2u"));
        assert!(c.contains("static void cytlus_trap(void)"));
        assert_eq!(
            c.contains("cytlus_trap_handler"),
            profile == crate::TargetProfile::Freestanding
        );
    }
}

#[test]
fn owned_string_checked_decoder_names_avoid_user_names() {
    for profile in PROFILES {
        let c = generated(
            &format!("{CREATE} {SCAN} cytlus_string_minimum(); cytlus_string_byte();"),
            "fn cytlus_string_minimum() -> i32 { return 11; } fn cytlus_string_byte() -> i32 { return 13; }",
            profile,
        );
        let helper = decoder(&c);
        assert!(helper.contains("u32 cytlus_string_minimum_0;"), "{helper}");
        assert!(
            helper.contains("unsigned int cytlus_string_byte_0 ="),
            "{helper}"
        );
        assert!(c.contains("return 11;"));
        assert!(c.contains("return 13;"));
    }
}

#[test]
fn owned_string_checked_decoder_executes_boundary_and_invalid_sequences() {
    use std::path::PathBuf;
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};
    let parent = std::env::var_os("CYTLUS_OWNED_STRING_RUN_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/owned-string-runtime")
        });
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let run = parent.join(format!("decode-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&run).unwrap();
    let mut records = Vec::new();
    // UTF-8 encodings and expected scalar values derive from Unicode scalar inputs.
    for scalar in [
        0, 0x7f, 0x80, 0x7ff, 0x800, 0xd7ff, 0xe000, 0xffff, 0x10000, 0x10ffff,
    ] {
        let mut bytes = [0; 4];
        let width = char::from_u32(scalar)
            .unwrap()
            .encode_utf8(&mut bytes)
            .len();
        records.extend([width as u8, 1]);
        records.extend(bytes);
        records.extend(scalar.to_le_bytes());
    }
    let invalid: &[&[u8]] = &[
        &[0x80],
        &[0xbf],
        &[0xc0, 0x80],
        &[0xc1, 0xbf],
        &[0xf5, 0x80, 0x80, 0x80],
        &[0xff],
        &[0xc2],
        &[0xe0],
        &[0xe0, 0xa0],
        &[0xf0],
        &[0xf0, 0x90],
        &[0xf0, 0x90, 0x80],
        &[0xc2, 0x00],
        &[0xc2, 0xc0],
        &[0xe1, 0x80, 0x7f],
        &[0xe1, 0xff, 0x80],
        &[0xf1, 0x80, 0x80, 0xff],
        &[0xf1, 0x80, 0xc0, 0x80],
        &[0xe0, 0x80, 0x80],
        &[0xe0, 0x9f, 0xbf],
        &[0xf0, 0x80, 0x80, 0x80],
        &[0xf0, 0x8f, 0xbf, 0xbf],
        &[0xed, 0xa0, 0x80],
        &[0xed, 0xbf, 0xbf],
        &[0xf4, 0x90, 0x80, 0x80],
        &[0xf4, 0xbf, 0xbf, 0xbf],
    ];
    for bytes in invalid {
        records.extend([bytes.len() as u8, 0]);
        records.extend(bytes.iter().copied().chain(std::iter::repeat(0)).take(4));
        records.extend(0u32.to_le_bytes());
    }
    let oracle = run.join("oracle.bin");
    std::fs::write(&oracle, records).unwrap();
    let compilers: Vec<_> = ["gcc", "clang"]
        .into_iter()
        .filter(|compiler| {
            Command::new(compiler)
                .arg("--version")
                .output()
                .is_ok_and(|output| output.status.success())
        })
        .collect();
    assert!(!compilers.is_empty(), "GCC or Clang is required");
    for profile in PROFILES {
        let generated = generated(&format!("{CREATE} {SCAN}"), "", profile);
        for compiler in &compilers {
            let tag = format!("{compiler}-{profile:?}");
            let source = run.join(format!("{tag}.c"));
            let exe = source.with_extension("exe");
            std::fs::write(
                &source,
                format!(
                    "{generated}\n{}",
                    include_str!("../../tests/owned_string/decode/harness.c")
                ),
            )
            .unwrap();
            let mut command = Command::new(compiler);
            command.args([
                "-std=c11",
                "-pedantic-errors",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-Wno-unused-function",
                "-O2",
            ]);
            if profile == crate::TargetProfile::Freestanding {
                command.arg("-ffreestanding");
            }
            let built = command.arg(&source).arg("-o").arg(&exe).output().unwrap();
            std::fs::write(run.join(format!("{tag}.build.stdout")), &built.stdout).unwrap();
            std::fs::write(run.join(format!("{tag}.build.stderr")), &built.stderr).unwrap();
            std::fs::write(
                run.join(format!("{tag}.build.exit")),
                built.status.to_string(),
            )
            .unwrap();
            assert!(
                built.status.success(),
                "{tag}: {}\n{}",
                run.display(),
                String::from_utf8_lossy(&built.stderr)
            );
            for case in -1..invalid.len() as i32 {
                // -1 checks every valid boundary and the actual Cytlus creation/scan.
                let index = if case == -1 { -1 } else { case + 10 };
                let result = Command::new(&exe)
                    .arg(&oracle)
                    .arg(index.to_string())
                    .output()
                    .unwrap();
                std::fs::write(run.join(format!("{tag}.{index}.stdout")), &result.stdout).unwrap();
                std::fs::write(run.join(format!("{tag}.{index}.stderr")), &result.stderr).unwrap();
                std::fs::write(
                    run.join(format!("{tag}.{index}.exit")),
                    result.status.to_string(),
                )
                .unwrap();
                assert_eq!(
                    result.status.code(),
                    Some(if case == -1 {
                        0
                    } else if profile == crate::TargetProfile::Hosted {
                        86
                    } else {
                        87
                    }),
                    "{tag}/{index}: {}\n{}",
                    run.display(),
                    String::from_utf8_lossy(&result.stderr)
                );
            }
        }
    }
    println!("owned-string decoder evidence: {}", run.display());
}

#[test]
fn owned_string_checked_decode_follows_concrete_and_literal_bodies() {
    for profile in PROFILES {
        for (body, declaration) in [
            (
                "scan(1);".to_owned(),
                format!("fn scan<T>(value: T) {{ {SCAN} }}"),
            ),
            (
                format!("let scan = fn() -> Unit {{ {SCAN} }}; scan();"),
                String::new(),
            ),
        ] {
            let c = generated(
                &body,
                &format!("struct Holder {{ text: string.String }} {declaration}"),
                profile,
            );
            assert!(decoder(&c).contains("0xC2u"));
        }
    }
}
