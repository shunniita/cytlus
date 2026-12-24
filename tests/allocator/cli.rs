use super::{PROFILES, sources};
use cytlus::diagnostic::render_in;
use cytlus::{TargetProfile, compile_program, compile_program_with_header};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn case(name: &str, source: &str) -> PathBuf {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("allocator-cli-{name}"));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("main.cyt"), source).unwrap();
    let header = directory.join("out.h");
    let _ = std::fs::remove_file(&header);
    assert!(!header.exists());
    directory
}

fn cytlusc(directory: &Path, profile: TargetProfile, header: bool) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
    command.current_dir(directory);
    if profile == TargetProfile::Freestanding {
        command.arg("--freestanding");
    }
    command.arg("main.cyt");
    if header {
        command.args(["--emit-header", "out.h"]);
    }
    command.output().unwrap()
}

#[test]
fn the_cli_and_the_library_generate_the_same_c_and_header() {
    let source = "import alloc;
        fn fill<A: alloc.Allocator>(a: &mut A) -> std.Result<Unit, alloc.Error> {
            let mut b = a.alloc(8)?;
            defer a.free(b);
            b[0] = 65;
            a.resize(&mut b, 16)?;
            return std.Result::<Unit, alloc.Error>::Ok(());
        }
        #[export] fn handle() -> i32 {
            let mut a = alloc.fixed(64);
            defer alloc.finish(a);
            return match (fill(&mut a)) { std.Result::Ok(_) => 0, std.Result::Err(_) => 1 };
        }";
    for profile in PROFILES {
        let directory = case(&format!("accept-{profile:?}"), source);
        let files = sources(&[("main.cyt", source)]);
        let expected = compile_program_with_header("main.cyt", &files, profile).unwrap();
        for header in [false, true] {
            let output = cytlusc(&directory, profile, header);
            assert_eq!(output.status.code(), Some(0), "{output:?}");
            assert!(output.stderr.is_empty(), "{output:?}");
            assert_eq!(output.stdout, format!("{}\n", expected.c).into_bytes());
        }
        let header = std::fs::read_to_string(directory.join("out.h")).unwrap();
        assert_eq!(header, expected.header);
    }
}

#[test]
fn rejected_programs_report_the_same_diagnostics_and_write_nothing() {
    const FORGED: &str = "error: `alloc.Block` cannot be constructed directly";
    let owned = |body: &str| {
        format!(
            "import alloc;
            fn read(x: &[u8], n: i64) {{}}
            fn drop(a: &mut alloc.Fixed, b: alloc.Block) -> i64 {{ a.free(b); return 0; }}
            #[export] fn f(n: i64) {{ let mut a = alloc.fixed(8); g(&mut a); alloc.finish(a); }}
            fn g(a: &mut alloc.Fixed) {{
                match (a.alloc(1)) {{ std.Result::Ok(b) => {{ {body} }}, std.Result::Err(_) => {{}} }}
            }}"
        )
    };
    let both = &PROFILES[..];
    let cases = [
        (
            "forged",
            owned("a.free(b); a.free(alloc.Block {});"),
            FORGED,
            both,
        ),
        (
            "double-free",
            owned("a.free(b); a.free(b);"),
            "error: use of moved value\n",
            both,
        ),
        (
            "lent",
            owned("read(&b, drop(&mut a, b));"),
            "error: reference argument overlaps a move in another argument of the same call\n",
            both,
        ),
        (
            "heap",
            "import alloc; #[export] fn f() { alloc.heap(); }".to_owned(),
            "error: `alloc.heap` is not available in freestanding output",
            &PROFILES[1..],
        ),
        (
            "capacity",
            "import alloc; #[export] fn f(n: i64) { alloc.finish(alloc.fixed(n)); }".to_owned(),
            "error: constant expression cannot depend on runtime name `n`",
            both,
        ),
        (
            "finished",
            "import alloc; #[export] fn f() {
                let mut a = alloc.fixed(8); alloc.finish(a); a.alloc(1);
            }"
            .to_owned(),
            "error: use of moved value\n",
            both,
        ),
    ];
    for (name, source, expected, profiles) in &cases {
        for &profile in *profiles {
            let directory = case(&format!("{name}-{profile:?}"), source);
            let files = sources(&[("main.cyt", source)]);
            let failure = compile_program("main.cyt", &files, profile).unwrap_err();
            assert_eq!(failure.diagnostics.len(), 1, "{name}: {failure:?}");
            let rendered: String = failure
                .diagnostics
                .iter()
                .map(|diagnostic| format!("{}\n\n", render_in(&failure.sources, diagnostic)))
                .collect();
            assert!(rendered.starts_with(expected), "{name}: {rendered}");
            for header in [false, true] {
                let output = cytlusc(&directory, profile, header);
                assert_eq!(output.status.code(), Some(1), "{name}: {output:?}");
                assert!(output.stdout.is_empty(), "{name}: {output:?}");
                assert_eq!(
                    String::from_utf8(output.stderr).unwrap(),
                    rendered,
                    "{name}"
                );
                assert!(!directory.join("out.h").exists(), "{name}");
            }
        }
    }
}

#[test]
fn documented_examples_run_and_release_every_block() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let output = Command::new("python")
        .arg(root.join("tests/allocator/docs.py"))
        .arg(env!("CARGO_BIN_EXE_cytlusc"))
        .arg(root.join("target/allocator-docs"))
        .output()
        .expect("Python, GCC and Clang are required for the documented examples");
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
