use cytlus::diagnostic::{Diagnostic, render_in};
use cytlus::modules::InMemoryModuleSource;
use cytlus::{TargetProfile, compile_program, compile_program_with_header};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub const PROFILES: [(TargetProfile, &str); 2] = [
    (TargetProfile::Hosted, "hosted"),
    (TargetProfile::Freestanding, "freestanding"),
];

/// `tests/<名前>` に置いた組と実行器を使います。
pub struct Fixtures(pub &'static str);

impl Fixtures {
    pub fn fixtures(&self) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join(self.0)
    }

    pub fn run_directory(&self, label: &str) -> PathBuf {
        let root = format!("CYTLUS_{}_RUN_ROOT", self.0.to_uppercase());
        let parent = std::env::var_os(root).map_or_else(
            || {
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("target")
                    .join(format!("{}-runtime", self.0.replace('_', "-")))
            },
            PathBuf::from,
        );
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let run = parent.join(format!("{label}-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(&run).unwrap();
        run
    }

    pub fn python(&self, script: &str, arguments: &[&dyn AsRef<std::ffi::OsStr>]) {
        let interpreter =
            std::env::var_os("CYTLUS_TEST_PYTHON").unwrap_or_else(|| "python3".into());
        let mut command = Command::new(interpreter);
        command.arg(self.fixtures().join(script)).args(arguments);
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "{command:?}: {}\n{}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// 組の入力を C にし、固定した期待値で実行します。
    pub fn run_suite(&self, suite: &str) {
        let run = self.run_directory(suite);
        let read = |name: &str| {
            let path = self.fixtures().join(suite).join(name);
            path.exists()
                .then(|| std::fs::read_to_string(path).unwrap().replace("\r\n", "\n"))
        };
        let declarations = read("declarations.cyt");
        let library = read("lib.cyt");
        for (profile, name) in PROFILES {
            let mut entry = read("entry.cyt").unwrap();
            if profile == TargetProfile::Hosted {
                entry += &read("hosted.cyt").unwrap_or_default();
            }
            let mut files = vec![("main.cyt", entry.as_str())];
            files.extend(declarations.as_deref().map(|text| ("array.cyt", text)));
            files.extend(library.as_deref().map(|text| ("lib.cyt", text)));
            let compilation = run.join("compilation").join(name);
            let c = compile_both(&compilation, &files, profile)
                .unwrap_or_else(|(_, rendered)| panic!("{suite} {name}: {rendered}"));
            std::fs::write(run.join(format!("{name}.c")), c).unwrap();
            std::fs::copy(compilation.join("out.h"), run.join(format!("{name}.h"))).unwrap();
        }
        let output = run.join("execution");
        self.python(
            "runtime.py",
            &[
                &"--self-test",
                &"--suite",
                &suite,
                &"--generated",
                &run,
                &"--output",
                &output,
            ],
        );
    }
}

/// ライブラリと CLI で C にし、出力・ヘッダー・診断・終了値が1バイトまで同じことを確かめます。
/// 拒否された入力では、位置まで描画した診断を返します。
pub fn compile_both(
    directory: &Path,
    files: &[(&str, &str)],
    profile: TargetProfile,
) -> Result<String, (Vec<Diagnostic>, String)> {
    std::fs::create_dir_all(directory).unwrap();
    let mut sources = InMemoryModuleSource::new();
    for (name, text) in files {
        std::fs::write(directory.join(name), text).unwrap();
        sources.add_file(name, *text);
    }
    let cli = |header: bool| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
        command.current_dir(directory);
        if profile == TargetProfile::Freestanding {
            command.arg("--freestanding");
        }
        command.arg("main.cyt");
        if header {
            command.args(["--emit-header", "out.h"]);
        }
        let output = command.output().unwrap();
        (
            output.status.code(),
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
        )
    };
    match compile_program_with_header("main.cyt", &sources, profile) {
        Ok(output) => {
            assert_eq!(
                compile_program("main.cyt", &sources, profile).unwrap(),
                output.c
            );
            for header in [false, true] {
                let expected = (Some(0), format!("{}\n", output.c), String::new());
                assert_eq!(cli(header), expected, "{}", directory.display());
            }
            let header = std::fs::read_to_string(directory.join("out.h")).unwrap();
            assert_eq!(header, output.header);
            for internal in ["cytlus_owned", "cytlus_generic", "cytlus_alloc"] {
                assert!(!header.contains(internal), "{internal}: {header}");
            }
            Ok(output.c)
        }
        Err(failure) => {
            let plain = compile_program("main.cyt", &sources, profile).unwrap_err();
            assert_eq!(plain.diagnostics, failure.diagnostics);
            let rendered: String = failure
                .diagnostics
                .iter()
                .map(|diagnostic| format!("{}\n\n", render_in(&failure.sources, diagnostic)))
                .collect();
            for header in [false, true] {
                let expected = (Some(1), String::new(), rendered.clone());
                assert_eq!(cli(header), expected, "{}", directory.display());
                assert!(!directory.join("out.h").exists());
            }
            Err((failure.diagnostics, rendered))
        }
    }
}

macro_rules! suites {
    ($($name:ident: $suite:literal,)*) => {
        $(#[test] fn $name() { FIXTURES.run_suite($suite); })*

        #[test]
        fn every_fixture_directory_has_a_test() {
            let mut found: Vec<_> = std::fs::read_dir(FIXTURES.fixtures())
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .filter(|path| path.join("entry.cyt").exists())
                .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
                .collect();
            found.sort();
            let mut tested = vec![$($suite),*];
            tested.sort();
            assert_eq!(found, tested);
        }
    };
}

pub(crate) use suites;
