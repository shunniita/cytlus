//! 生成 C を翻訳する構成です。内部試験と統合試験の両方から読み込みます。

use std::path::Path;
use std::process::Command;

pub(crate) struct CCompiler {
    /// 並行する構成どうしで重ならない、ファイル名に使える名前です。
    pub(crate) name: String,
    arguments: Vec<String>,
}

impl CCompiler {
    /// `configuration` は、空白で区切ったコンパイラと追加の引数です。
    pub(crate) fn new(configuration: &str) -> Self {
        let words = configuration.split(|c: char| !c.is_ascii_alphanumeric());
        Self {
            name: words
                .filter(|word| !word.is_empty())
                .collect::<Vec<_>>()
                .join("-"),
            arguments: configuration.split(' ').map(str::to_owned).collect(),
        }
    }

    /// 警告をエラーにして翻訳します。`output` の拡張子が `o` ならリンクしません。
    pub(crate) fn command(&self, freestanding: bool, sources: &[&Path], output: &Path) -> Command {
        let mut command = Command::new(&self.arguments[0]);
        command.args(&self.arguments[1..]).args(sources);
        let object = output.extension().is_some_and(|extension| extension == "o");
        if object {
            command.arg("-c");
        }
        if self.arguments[0] == "cl" {
            // C4101 は、生成 C が使わない一時変数で出る。
            command.args(["/nologo", "/utf-8", "/W3", "/WX", "/wd4101"]);
            command.arg("-D_CRT_SECURE_NO_WARNINGS");
            if freestanding {
                // -ffreestanding に当たる指定はないので、C ランタイムを要するスタック保護だけを外す。
                command.arg("/GS-");
            }
            if object {
                command.arg(format!("/Fo{}", output.display()));
            } else {
                // 複数の入力の中間ファイルは、フォルダーでしか指定できない。
                let objects = output.with_extension("objects");
                std::fs::create_dir_all(&objects).unwrap();
                command.arg(format!("/Fo{}/", objects.display()));
                command.arg(format!("/Fe{}", output.display()));
            }
            return command;
        }
        command.args(["-pedantic-errors", "-Wall", "-Wextra", "-Werror"]);
        if freestanding {
            command.arg("-ffreestanding");
        }
        command.arg("-o").arg(output);
        command
    }
}

/// `CYTLUS_ALLOCATOR_CC` があればその構成だけを使います。
/// なければ、利用できる GCC・Clang の C99 の O0 と O2 を並行して回します。
pub(crate) fn each_compiler(run: impl Fn(&CCompiler) + Sync) {
    if let Ok(configuration) = std::env::var("CYTLUS_ALLOCATOR_CC") {
        return run(&CCompiler::new(&configuration));
    }
    let compilers: Vec<_> = ["gcc", "clang"]
        .into_iter()
        .filter(|compiler| {
            let version = Command::new(compiler).arg("--version").output();
            version.is_ok_and(|output| output.status.success())
        })
        .collect();
    assert!(!compilers.is_empty(), "GCC or Clang is required");
    std::thread::scope(|scope| {
        for compiler in compilers {
            for optimization in ["-O0", "-O2"] {
                let run = &run;
                let configuration = format!("{compiler} -std=c99 {optimization}");
                scope.spawn(move || run(&CCompiler::new(&configuration)));
            }
        }
    });
}

pub(crate) fn succeed(command: &mut Command) -> String {
    let output = command.output().unwrap();
    let printed = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{command:?}: {} {printed}{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    printed.into_owned()
}
