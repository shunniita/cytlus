use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::ops::{Deref, DerefMut};
use std::panic::Location;
use std::path::{Path, PathBuf};
use std::process::Command;

use cytlus::modules::ModuleSource;
pub use cytlus::*;

type Files = BTreeMap<String, String>;

thread_local! {
    static MODULES: RefCell<Files> = RefCell::default();
}

fn record(kind: &str, site: &Location<'_>, entry: &str, files: &Files) {
    let current = std::thread::current();
    let test = current.name().unwrap();
    let mut row = format!(
        "\n@@freeze\t{kind}\t{test}\t{}\t{}\t{entry}",
        site.file(),
        site.line()
    );
    for (path, text) in files {
        write!(row, "\t{path}\t").unwrap();
        for byte in text.bytes() {
            write!(row, "{byte:02x}").unwrap();
        }
    }
    println!("{row}");
}

#[track_caller]
pub fn compile(input: CompileInput<'_>) -> Result<String, CompileFailure<'_>> {
    compile_with_profile(input, TargetProfile::Hosted)
}

#[track_caller]
pub fn compile_with_profile(
    input: CompileInput<'_>,
    profile: TargetProfile,
) -> Result<String, CompileFailure<'_>> {
    record(
        "compile",
        Location::caller(),
        input.source_name,
        &Files::from([(input.source_name.into(), input.source.into())]),
    );
    cytlus::compile_with_profile(input, profile)
}

#[track_caller]
pub fn lexer(input: String) -> cytlus::lexer::Lexer {
    record(
        "lexer",
        Location::caller(),
        "main.cyt",
        &Files::from([("main.cyt".into(), input.clone())]),
    );
    cytlus::lexer::Lexer::new(input)
}

pub struct Cli(Command);

impl Cli {
    pub fn new() -> Self {
        Self(Command::new(env!("FREEZE_CLI")))
    }

    #[track_caller]
    pub fn arg(&mut self, arg: impl AsRef<OsStr>) -> &mut Self {
        let path = Path::new(arg.as_ref());
        if path.extension() == Some(OsStr::new("cyt")) {
            let cwd = self
                .0
                .get_current_dir()
                .map_or_else(|| std::env::current_dir().unwrap(), PathBuf::from);
            let path = cwd.join(path);
            let files = path
                .parent()
                .unwrap()
                .read_dir()
                .unwrap()
                .map(|file| file.unwrap().path())
                .filter(|file| file.extension() == Some(OsStr::new("cyt")) && file.is_file())
                .map(|file| {
                    (
                        file.file_name().unwrap().to_str().unwrap().into(),
                        std::fs::read_to_string(file).unwrap(),
                    )
                })
                .collect();
            let entry = path.file_name().unwrap().to_str().unwrap();
            record("cli", Location::caller(), entry, &files);
        }
        self.0.arg(arg);
        self
    }
}

impl Deref for Cli {
    type Target = Command;

    fn deref(&self) -> &Command {
        &self.0
    }
}

impl DerefMut for Cli {
    fn deref_mut(&mut self) -> &mut Command {
        &mut self.0
    }
}

struct RecordReads<'a>(&'a dyn ModuleSource);

impl ModuleSource for RecordReads<'_> {
    fn split_root_path<'p>(&self, path: &'p str) -> (&'p str, &'p str) {
        self.0.split_root_path(path)
    }

    fn module_display_path(&self, dir: &str, name: &str) -> String {
        self.0.module_display_path(dir, name)
    }

    fn read(&self, dir: &str, name: &str) -> Result<String, String> {
        let value = self.0.read(dir, name)?;
        MODULES.with_borrow_mut(|files| {
            files.insert(
                self.0.module_display_path(dir, name).replace('\\', "/"),
                value.clone(),
            );
        });
        Ok(value)
    }

    fn exists_exact(&self, dir: &str, name: &str) -> bool {
        self.0.exists_exact(dir, name)
    }

    fn try_exists_exact(&self, dir: &str, name: &str) -> Result<bool, String> {
        self.0.try_exists_exact(dir, name)
    }
}

#[track_caller]
pub fn compile_program(
    root: &str,
    sources: &dyn ModuleSource,
    profile: TargetProfile,
) -> Result<String, ProgramFailure> {
    let site = Location::caller();
    MODULES.with_borrow_mut(Files::clear);
    let result = cytlus::compile_program(root, &RecordReads(sources), profile);
    MODULES.with_borrow(|files| record("program", site, root, files));
    result
}

pub mod modules {
    use super::*;
    pub use cytlus::modules::*;

    #[derive(Debug, Default, Clone)]
    pub struct InMemoryModuleSource {
        inner: cytlus::modules::InMemoryModuleSource,
        files: Files,
    }

    impl InMemoryModuleSource {
        pub fn new() -> Self {
            Self::default()
        }

        pub fn add_file(&mut self, path: &str, source: impl Into<String>) {
            let source = source.into();
            self.inner.add_file(path, source.clone());
            self.files.insert(path.replace('\\', "/"), source);
        }

        pub fn add(
            &mut self,
            dir: impl Into<String>,
            name: impl Into<String>,
            source: impl Into<String>,
        ) {
            let (dir, name, source) = (dir.into(), name.into(), source.into());
            let path = self.inner.module_display_path(&dir, &name);
            self.inner.add(dir, name, source.clone());
            self.files.insert(path.replace('\\', "/"), source);
        }
    }

    impl ModuleSource for InMemoryModuleSource {
        fn split_root_path<'p>(&self, path: &'p str) -> (&'p str, &'p str) {
            MODULES.with_borrow_mut(|files| files.extend(self.files.clone()));
            self.inner.split_root_path(path)
        }

        fn read(&self, dir: &str, name: &str) -> Result<String, String> {
            self.inner.read(dir, name)
        }

        fn exists_exact(&self, dir: &str, name: &str) -> bool {
            self.inner.exists_exact(dir, name)
        }
    }

    #[track_caller]
    pub fn load_program(
        root: &str,
        sources: &dyn ModuleSource,
    ) -> Result<LoadedProgram, ProgramFailure> {
        let site = Location::caller();
        MODULES.with_borrow_mut(Files::clear);
        let result = cytlus::modules::load_program(root, &RecordReads(sources));
        MODULES.with_borrow(|files| record("loader", site, root, files));
        result
    }
}
