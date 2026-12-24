use super::{PROFILES, sources};
use cytlus::TargetProfile::{self, Freestanding, Hosted};
use cytlus::modules::compile_program_with_test_alloc;
use std::path::{Path, PathBuf};
use std::process::Command;

fn design_example() -> &'static str {
    include_str!("../../.kiro/specs/allocator/design.md")
        .split_once("```cytlus")
        .unwrap()
        .1
        .split_once("```")
        .unwrap()
        .0
}

/// 設計の例の `fill` を変えず、呼び出し側だけをヒープに差し替えます。
fn heap_example() -> String {
    let (fill, _) = design_example().split_once("#[export]").unwrap();
    format!(
        "{fill}
        fn handle() -> i32 {{
            let mut a = alloc.heap();
            return match (fill(&mut a)) {{
                std.Result::Ok(_) => 0,
                std.Result::Err(_) => 1,
            }};
        }}
        fn main() -> i32 {{
            for call in 0..5 {{ if (handle() != 0) {{ return call + 1; }} }}
            return 0;
        }}"
    )
}

const BOTH: &str = "import alloc; import std;
    fn holds(b: &alloc.Block, base: u8, step: u8) -> bool {
        for i in 0..b.len { if (b[i] != base + (i as u8) * step) { return false; } }
        return b.len == 8;
    }
    fn paint(b: &mut alloc.Block, base: u8) {
        for i in 0..b.len { b[i] = base + (i as u8); }
    }
    fn run(f: &mut alloc.Fixed, h: &mut alloc.Heap) -> std.Result<i32, alloc.Error> {
        let mut a = f.alloc(8)?;
        let mut b = f.alloc(8)?;
        let mut c = h.alloc(8)?;
        let mut d = h.alloc(8)?;
        if (!holds(&a, 0, 0) || !holds(&b, 0, 0) || !holds(&c, 0, 0) || !holds(&d, 0, 0)) {
            return std.Result::<i32, alloc.Error>::Ok(1);
        }
        paint(&mut a, 10);
        paint(&mut b, 20);
        paint(&mut c, 30);
        paint(&mut d, 40);
        f.free(a);
        if (!holds(&b, 20, 1) || !holds(&c, 30, 1) || !holds(&d, 40, 1)) {
            return std.Result::<i32, alloc.Error>::Ok(2);
        }
        h.free(c);
        if (!holds(&b, 20, 1) || !holds(&d, 40, 1)) {
            return std.Result::<i32, alloc.Error>::Ok(3);
        }
        f.free(b);
        h.free(d);
        return std.Result::<i32, alloc.Error>::Ok(0);
    }
    fn once() -> i32 {
        let mut f = alloc.fixed(16);
        defer alloc.finish(f);
        let mut h = alloc.heap();
        return match (run(&mut f, &mut h)) {
            std.Result::Ok(code) => code,
            std.Result::Err(_) => 4,
        };
    }
    fn main() -> i32 {
        // 2回目は前回書き込んだ固定領域を使い直すので、ゼロ初期化が効いていないと失敗する。
        let first = once();
        if (first != 0) { return first; }
        return once();
    }";

pub(super) fn generate(source: &str, profile: TargetProfile) -> String {
    compile_program_with_test_alloc("main.cyt", &sources(&[("main.cyt", source)]), profile)
        .unwrap_or_else(|failure| panic!("{profile:?}: {:?}", failure.diagnostics))
}

pub(super) fn write_c(label: &str, c: &str) -> PathBuf {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/allocator-programs");
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join(format!("{label}.c"));
    std::fs::write(&path, c).unwrap();
    path
}

pub(super) fn succeed(command: &mut Command) -> String {
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{command:?}: {} {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// 利用できる GCC・Clang の O0 と O2 を並行して回します。
pub(super) fn each_compiler(run: impl Fn(&str, &str) + Sync) {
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
                scope.spawn(move || run(compiler, optimization));
            }
        }
    });
}

pub(super) fn compiler_command(
    compiler: &str,
    optimization: &str,
    profile: TargetProfile,
) -> Command {
    let mut command = Command::new(compiler);
    command.args([
        "-std=c99",
        "-pedantic-errors",
        "-Wall",
        "-Wextra",
        "-Werror",
        optimization,
    ]);
    if profile == Freestanding {
        command.arg("-ffreestanding");
    }
    command
}

#[test]
fn the_design_example_is_callable_from_c_repeatedly() {
    let driver = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/allocator/driver.c");
    let small = design_example().replace("alloc.fixed(64)", "alloc.fixed(8)");
    assert_ne!(small, design_example());
    for profile in PROFILES {
        for (name, source, expected) in [("design", design_example(), 0), ("small", &small, 1)] {
            let c = generate(source, profile);
            each_compiler(|compiler, optimization| {
                let label = format!("{name}-{profile:?}-{compiler}{optimization}");
                let path = write_c(&label, &c);
                let exe = path.with_extension("exe");
                succeed(
                    compiler_command(compiler, optimization, profile)
                        .arg(format!("-DEXPECTED={expected}"))
                        .args([&path, &driver])
                        .arg("-o")
                        .arg(&exe),
                );
                succeed(&mut Command::new(&exe));
            });
        }
    }
}

#[test]
fn the_heap_alone_and_beside_a_fixed_region_runs_without_extra_c() {
    for (name, source) in [("heap", heap_example()), ("both", BOTH.to_owned())] {
        let c = generate(&source, Hosted);
        each_compiler(|compiler, optimization| {
            let path = write_c(&format!("{name}-{compiler}{optimization}"), &c);
            let exe = path.with_extension("exe");
            succeed(
                compiler_command(compiler, optimization, Hosted)
                    .arg(&path)
                    .arg("-o")
                    .arg(&exe),
            );
            succeed(&mut Command::new(&exe));
        });
    }
}

fn calls(c: &str, function: &str) -> bool {
    let call = format!("{function}(");
    c.match_indices(&call).any(|(at, _)| {
        !c[..at].ends_with(|previous: char| previous.is_ascii_alphanumeric() || previous == '_')
    })
}

fn undefined_symbols(label: &str, c: &str, profile: TargetProfile) -> Vec<(String, Vec<String>)> {
    let found = std::sync::Mutex::new(Vec::new());
    each_compiler(|compiler, optimization| {
        let label = format!("{label}-{compiler}{optimization}");
        let path = write_c(&label, c);
        let object = path.with_extension("o");
        succeed(
            compiler_command(compiler, optimization, profile)
                .arg("-c")
                .arg(&path)
                .arg("-o")
                .arg(&object),
        );
        let symbols = succeed(Command::new("nm").arg("-u").arg(&object))
            .lines()
            .filter_map(|line| line.split_whitespace().last())
            // MinGW は DLL の関数を `__imp_` を付けた名前で参照する。
            .map(|name| name.strip_prefix("__imp_").unwrap_or(name).to_owned())
            .collect();
        found.lock().unwrap().push((label, symbols));
    });
    found.into_inner().unwrap()
}

#[test]
fn a_fixed_region_alone_needs_no_heap_or_library() {
    for profile in PROFILES {
        let c = generate(design_example(), profile);
        for function in ["malloc", "realloc", "free"] {
            assert!(!calls(&c, function), "{profile:?}: {function}\n{c}");
        }
    }
    let c = generate(design_example(), Freestanding);
    for (label, symbols) in undefined_symbols("symbols-fixed", &c, Freestanding) {
        for symbol in &symbols {
            // `__` で始まる名前は libgcc・compiler-rt の補助関数。
            assert!(
                [
                    "cytlus_trap_handler",
                    "memcpy",
                    "memmove",
                    "memset",
                    "memcmp"
                ]
                .contains(&symbol.as_str())
                    || symbol.starts_with("__"),
                "{label}: {symbol}"
            );
        }
    }
    let c = generate(&heap_example(), Hosted);
    for (label, symbols) in undefined_symbols("symbols-heap", &c, Hosted) {
        // 最適化すると確保と解放の組が消されることがあるので、陽性対照は O0 で見る。
        if !label.ends_with("-O0") {
            continue;
        }
        for function in ["malloc", "realloc", "free"] {
            assert!(calls(&c, function), "{function}\n{c}");
            assert!(
                symbols.iter().any(|symbol| symbol == function),
                "{label}: {function} {symbols:?}"
            );
        }
    }
}
