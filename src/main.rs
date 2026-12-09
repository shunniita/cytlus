mod header_output;

use std::cell::{Cell, RefCell};
use std::env;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process;

use cytlus::TargetProfile;
use cytlus::diagnostic::render_in;
use cytlus::modules::{FsModuleSource, ModuleSource};

const FREESTANDING_FLAG: &str = "--freestanding";
const HEADER_FLAG: &str = "--emit-header";

struct CliModuleSource<'a> {
    root_key: (&'a str, &'a str),
    root_text: Cell<Option<String>>,
    input_paths: Option<RefCell<Vec<PathBuf>>>,
}

impl ModuleSource for CliModuleSource<'_> {
    fn split_root_path<'p>(&self, path: &'p str) -> (&'p str, &'p str) {
        FsModuleSource.split_root_path(path)
    }

    fn module_display_path(&self, dir: &str, file_name: &str) -> String {
        FsModuleSource.module_display_path(dir, file_name)
    }

    fn read(&self, dir: &str, file_name: &str) -> Result<String, String> {
        if (dir, file_name) == self.root_key
            && let Some(source) = self.root_text.take()
        {
            return Ok(source);
        }
        let source = FsModuleSource.read(dir, file_name)?;
        if let Some(paths) = &self.input_paths {
            paths.borrow_mut().push(if dir.is_empty() {
                PathBuf::from(file_name)
            } else {
                Path::new(dir).join(file_name)
            });
        }
        Ok(source)
    }

    fn exists_exact(&self, dir: &str, file_name: &str) -> bool {
        FsModuleSource.exists_exact(dir, file_name)
    }

    fn try_exists_exact(&self, dir: &str, file_name: &str) -> Result<bool, String> {
        FsModuleSource.try_exists_exact(dir, file_name)
    }
}

fn exit_with_error(message: fmt::Arguments<'_>) -> ! {
    let _ = writeln!(io::stderr().lock(), "{message}");
    process::exit(1)
}

fn write_generated_c(c_code: &str) -> io::Result<()> {
    #[cfg(unix)]
    let mut output = {
        use std::os::fd::AsFd;
        // Unix の Stdout は EBADF を成功として扱うため、File 経由で書き込みエラーを受け取る。
        fs::File::from(io::stdout().as_fd().try_clone_to_owned()?)
    };
    #[cfg(not(unix))]
    let mut output = io::stdout().lock();

    #[cfg(windows)]
    {
        use std::os::windows::io::{AsHandle, AsRawHandle};
        // Windows の Stdout は無効なハンドルへの書き込みを、ハンドルの複製は NULL を成功扱いする。
        let handle = output.as_handle().try_clone_to_owned()?;
        if handle.as_raw_handle().is_null() {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "standard output is not connected",
            ));
        }
    }
    writeln!(output, "{c_code}")?;
    output.flush()
}

fn main() {
    let args: Vec<OsString> = env::args_os().collect();

    if args.len() < 2 {
        exit_with_error(format_args!("Usage: {} <source_file>", args[0].display()));
    }

    let header_mode = select_header_mode(&args);
    let (profile, filename) = match header_mode {
        Some((profile, filename, _)) => (profile, filename),
        None => select_profile(&args),
    };
    let filename = filename.to_str().unwrap_or_else(|| {
        exit_with_error(format_args!(
            "Source file path is not valid Unicode: {filename:?}"
        ))
    });
    // root の読み取りエラーは CLI の形式で報告し、読み取れた内容をそのまま loader に渡す。
    let root = fs::read_to_string(filename).unwrap_or_else(|err| {
        exit_with_error(format_args!("Error reading file {filename}: {err}"))
    });
    let sources = CliModuleSource {
        root_key: FsModuleSource.split_root_path(filename),
        root_text: Cell::new(Some(root)),
        input_paths: header_mode.map(|_| RefCell::new(vec![PathBuf::from(filename)])),
    };
    let result = if let Some((_, _, destination)) = header_mode {
        cytlus::compile_program_with_header(filename, &sources, profile).map(|output| {
            header_output::write_header(
                Path::new(destination),
                &output.header,
                &sources.input_paths.as_ref().unwrap().borrow(),
            )
            .unwrap_or_else(|err| {
                exit_with_error(format_args!(
                    "Error writing header {}: {err}",
                    destination.display()
                ))
            });
            output.c
        })
    } else {
        cytlus::compile_program(filename, &sources, profile)
    };
    match result {
        Ok(c_code) => write_generated_c(&c_code).unwrap_or_else(|err| {
            exit_with_error(format_args!("Error writing generated C to stdout: {err}"))
        }),
        Err(failure) => {
            let mut stderr = io::stderr().lock();
            for diagnostic in &failure.diagnostics {
                if writeln!(stderr, "{}\n", render_in(&failure.sources, diagnostic)).is_err() {
                    break;
                }
            }
            process::exit(1);
        }
    }
}

fn select_header_mode(args: &[OsString]) -> Option<(TargetProfile, &OsStr, &OsStr)> {
    if !args.iter().skip(1).any(|arg| arg == HEADER_FLAG) {
        return None;
    }
    let selected = match &args[1..] {
        [source, flag, destination] if flag == HEADER_FLAG => {
            Some((TargetProfile::Hosted, source, destination))
        }
        [profile, source, flag, destination]
            if profile == FREESTANDING_FLAG && flag == HEADER_FLAG =>
        {
            Some((TargetProfile::Freestanding, source, destination))
        }
        _ => None,
    };
    if let Some((profile, source, destination)) = selected {
        let reserved = |value: &OsStr| value == HEADER_FLAG || value == FREESTANDING_FLAG;
        if !source.is_empty()
            && !reserved(source)
            && !destination.is_empty()
            && !reserved(destination)
        {
            return Some((profile, source, destination));
        }
    }
    exit_with_error(format_args!(
        "Usage: {} [{FREESTANDING_FLAG}] <source_file> {HEADER_FLAG} <path>",
        args[0].display()
    ));
}

/// 第1引数の `--freestanding` だけを profile の指定と読み、flag なしの形は第2引数以降を無視する従来の扱いを保つ。
/// flag が他の位置にあると黙って hosted 出力になるので、その形は拒否する。
fn select_profile(args: &[OsString]) -> (TargetProfile, &OsStr) {
    let flag_elsewhere = args.iter().skip(2).any(|arg| arg == FREESTANDING_FLAG);
    match (args[1] == FREESTANDING_FLAG, args.get(2)) {
        (true, Some(source)) if args.len() == 3 && source != FREESTANDING_FLAG => {
            (TargetProfile::Freestanding, source)
        }
        (false, _) if !flag_elsewhere => (TargetProfile::Hosted, &args[1]),
        _ => {
            exit_with_error(format_args!(
                "Usage: {} [{FREESTANDING_FLAG}] <source_file>",
                args[0].display()
            ));
        }
    }
}

#[cfg(all(windows, test))]
#[test]
fn disconnected_standard_output_is_an_error() {
    use std::os::windows::io::{AsRawHandle, RawHandle};

    const CHILD: &str = "CYTLUS_TEST_DISCONNECTED_STDOUT";
    const VERIFIED: i32 = 42;
    if env::var_os(CHILD).is_none() {
        let status = process::Command::new(env::current_exe().unwrap())
            .args(["--exact", "disconnected_standard_output_is_an_error"])
            .env(CHILD, "1")
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(VERIFIED));
        return;
    }

    unsafe extern "system" {
        fn SetStdHandle(kind: u32, handle: RawHandle) -> i32;
    }
    let file = fs::File::open(env::current_exe().unwrap()).unwrap();
    let closed = file.as_raw_handle();
    drop(file);
    for handle in [std::ptr::null_mut(), usize::MAX as RawHandle, closed] {
        // 無効な値をstdoutに設定するのは、この試験だけを実行する子プロセスに限る。
        assert_ne!(unsafe { SetStdHandle(-11i32 as u32, handle) }, 0);
        assert!(write_generated_c("generated C").is_err());
    }
    process::exit(VERIFIED);
}
