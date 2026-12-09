use std::path::Path;
use std::process::Command;

use cytlus::modules::InMemoryModuleSource;
use cytlus::{CompileInput, TargetProfile, compile, compile_program};

const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];
const RESERVED: &str =
    "module name `std` is reserved and cannot be defined by local file `std.cyt`";

const WITHOUT_IMPORT: &str = r"import bytes;

fn find() -> std.Option<i64> {
    let values: [u8; 2] = [3, 7];
    let index = bytes.find(&values, 7)?;
    return checked_add(index, 41);
}

fn cleanup() {}

fn forward(result: std.Result<i64, i32>) -> std.Result<i64, i32> {
    errdefer cleanup();
    let value = result?;
    return std.Result::<i64, i32>::Ok(value);
}

fn main() -> i32 {
    let std.Option::Some(found) = find() else { return 1; };
    let smaller = std.min::<i64>(found, 100i64);
    return match (forward(std.Result::<i64, i32>::Ok(smaller))) {
        std.Result::Ok(value) => value as i32,
        std.Result::Err(error) => error,
    };
}
";

fn modules(files: &[(&str, &str)]) -> InMemoryModuleSource {
    let mut modules = InMemoryModuleSource::new();
    for &(name, source) in files {
        modules.add_file(name, source);
    }
    modules
}

fn single_diagnostic(files: &[(&str, &str)], message: &str, file: &str, selected: &str) {
    let modules = modules(files);
    let source = files.iter().find(|(name, _)| *name == file).unwrap().1;
    for profile in PROFILES {
        let failure = compile_program("main.cyt", &modules, profile)
            .expect_err("the program must be rejected");
        assert_eq!(failure.diagnostics.len(), 1, "{:?}", failure.diagnostics);
        let diagnostic = &failure.diagnostics[0];
        assert_eq!(diagnostic.message, message, "{profile:?}");
        let (located, span) = failure.sources.locate(diagnostic.span);
        assert_eq!(located.display_path, file, "{profile:?}");
        let start = source.find(selected).unwrap();
        assert_eq!(
            (span.start, span.end),
            (start, start + selected.len()),
            "{profile:?}"
        );
    }
}

fn run_hosted(name: &str, c: &str, expected_exit: i32) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("std_prelude_e2e");
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join(format!("{name}.c"));
    std::fs::write(&source, c).unwrap();
    for compiler in ["gcc", "clang"] {
        let exe = dir.join(format!("{name}_{compiler}.exe"));
        let build = Command::new(compiler)
            .args([
                "-std=c99",
                "-pedantic-errors",
                "-Wall",
                "-Wextra",
                "-Werror",
            ])
            .arg(&source)
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap_or_else(|error| panic!("failed to run {compiler}: {error}"));
        assert!(build.status.success(), "{compiler}: {build:?}");
        let run = Command::new(&exe).output().unwrap();
        assert_eq!(run.status.code(), Some(expected_exit), "{compiler}");
    }
}

#[test]
fn std_needs_no_import_and_an_explicit_import_changes_nothing() {
    let explicit = format!("import std;\n{WITHOUT_IMPORT}");
    for profile in PROFILES {
        let implicit_c = compile_program(
            "main.cyt",
            &modules(&[("main.cyt", WITHOUT_IMPORT)]),
            profile,
        )
        .unwrap_or_else(|failure| panic!("{profile:?}: {:?}", failure.diagnostics));
        let explicit_c = compile_program("main.cyt", &modules(&[("main.cyt", &explicit)]), profile)
            .unwrap_or_else(|failure| panic!("{profile:?}: {:?}", failure.diagnostics));
        assert_eq!(implicit_c, explicit_c, "{profile:?}");
        if profile == TargetProfile::Hosted {
            run_hosted("single", &implicit_c, 42);
        }
    }
}

#[test]
fn modules_share_std_types_and_iterate_without_importing_std() {
    let counter = r"
pub struct Counter { value: i32 }
impl Counter {
    pub fn next(counter: &mut Self) -> std.Option<i32> {
        if counter.value == 16 { return std.Option::<i32>::None(); }
        let value = counter.value;
        counter.value += 1;
        return std.Option::<i32>::Some(value);
    }
}
pub fn start() -> Counter { return Counter { value: 13 }; }
pub fn unwrap(value: std.Option<i32>) -> i32 {
    return match (value) { std.Option::Some(n) => n, std.Option::None() => 0 };
}
";
    let main = r"
import counter;
fn main() -> i32 {
    let mut total = 0;
    for value in counter.start() { total += value; }
    return total + counter.unwrap(std.Option::<i32>::Some(0 - 42));
}
";
    let modules = modules(&[("main.cyt", main), ("counter.cyt", counter)]);
    for profile in PROFILES {
        compile_program("main.cyt", &modules, profile)
            .unwrap_or_else(|failure| panic!("{profile:?}: {:?}", failure.diagnostics));
    }
    run_hosted(
        "modules",
        &compile_program("main.cyt", &modules, TargetProfile::Hosted).unwrap(),
        0,
    );
}

#[test]
fn std_names_stay_qualified() {
    for (source, message, selected) in [
        (
            "fn main() { let value = Some(1); }",
            "undefined function `Some`",
            "Some",
        ),
        (
            "fn f(x: Option<i32>) {} fn main() {}",
            "undefined type name `Option`",
            "Option<i32>",
        ),
        (
            "fn main() -> i32 { return min::<i32>(1, 2); }",
            "undefined function `min`",
            "min",
        ),
        (
            "import std; import std; fn main() {}",
            "duplicate import `std`",
            "std",
        ),
    ] {
        let failure = compile(CompileInput {
            source_name: "main.cyt",
            source,
        })
        .expect_err(source);
        assert_eq!(
            failure.diagnostics.len(),
            1,
            "{source}: {:?}",
            failure.diagnostics
        );
        let diagnostic = &failure.diagnostics[0];
        assert_eq!(diagnostic.message, message, "{source}");
        let span = diagnostic.span;
        let expected = source.rfind(selected).unwrap();
        assert_eq!(
            (span.start, span.end),
            (expected, expected + selected.len()),
            "{source}"
        );
    }
}

#[test]
fn std_is_reserved_in_every_declaration_position() {
    for (source, message) in [
        (
            "const std: i32 = 1;",
            "constant name `std` conflicts with imported module name `std`",
        ),
        (
            "struct std { x: i32 }",
            "struct name `std` conflicts with imported module `std`",
        ),
        (
            "struct std<T> { x: T }",
            "struct name `std` conflicts with imported module `std`",
        ),
        (
            "enum std { A }",
            "enum name `std` conflicts with imported module `std`",
        ),
        (
            "trait std { fn mark(p: Self); }",
            "trait name `std` conflicts with imported module `std`",
        ),
        (
            "fn std() {}",
            "function name `std` conflicts with imported module `std`",
        ),
        (
            "const fn std() -> i32 { return 1; }",
            "function name `std` conflicts with imported module `std`",
        ),
        (
            "extern \"C\" fn std() -> i32;",
            "function name `std` conflicts with imported module `std`",
        ),
        (
            "fn f(std: i32) {}",
            "parameter name `std` conflicts with imported module `std`",
        ),
        (
            "fn f() { let std = 1; }",
            "variable name `std` conflicts with imported module `std`",
        ),
        (
            "fn f() { let (std, b) = (1, 2); }",
            "variable name `std` conflicts with imported module `std`",
        ),
        (
            "fn f() { let a: [i32; 2] = [1, 2]; for std in a {} }",
            "variable name `std` conflicts with imported module `std`",
        ),
        (
            "fn f() { let g = fn(std: i32) -> i32 { return std; }; }",
            "variable name `std` conflicts with imported module `std`",
        ),
        (
            "const N: i32 = if true { let std = 2 in std } else { 0 };",
            "variable name `std` conflicts with imported module `std`",
        ),
        (
            "fn f<std>() {}",
            "type parameter `std` conflicts with its function or an imported module",
        ),
    ] {
        for prefix in ["", "import std; "] {
            let source = format!("{prefix}{source} fn main() {{}}");
            let failure = compile(CompileInput {
                source_name: "main.cyt",
                source: &source,
            })
            .expect_err(&source);
            assert_eq!(
                failure.diagnostics.len(),
                1,
                "{source}: {:?}",
                failure.diagnostics
            );
            assert_eq!(failure.diagnostics[0].message, message, "{source}");
        }
    }

    for source in [
        "struct S { std: i32 }",
        "enum E { std }",
        "trait T { fn std(p: Self); }",
        "trait T { fn mark(std: Self); }",
    ] {
        compile(CompileInput {
            source_name: "main.cyt",
            source: &format!("{source} fn main() {{}}"),
        })
        .unwrap_or_else(|failure| panic!("{source}: {:?}", failure.diagnostics));
    }

    assert!(
        !include_str!("../src/stdlib/std.cyt").contains("std"),
        "the bundled std must not declare or bind the reserved name"
    );
}

#[test]
fn a_local_std_file_is_reserved_once_wherever_it_is_mentioned() {
    let local = ("std.cyt", "pub enum Option<T> { None, Some(T) }");
    single_diagnostic(
        &[("main.cyt", "import std; fn main() {}"), local],
        RESERVED,
        "main.cyt",
        "std",
    );
    single_diagnostic(
        &[("main.cyt", "fn main() {}"), local],
        RESERVED,
        "main.cyt",
        "",
    );
    single_diagnostic(
        &[
            ("main.cyt", "import other; fn main() {}"),
            ("other.cyt", "import std; pub fn f() {}"),
            local,
        ],
        RESERVED,
        "other.cyt",
        "std",
    );
    single_diagnostic(
        &[
            (
                "main.cyt",
                "import bytes; fn main() { let v: [u8; 1] = [7]; bytes.find(&v, 7); }",
            ),
            local,
        ],
        RESERVED,
        "main.cyt",
        "",
    );
}

#[test]
fn differently_cased_std_and_single_file_names_do_not_collide() {
    let modules = modules(&[("main.cyt", WITHOUT_IMPORT), ("Std.cyt", "@")]);
    for profile in PROFILES {
        compile_program("main.cyt", &modules, profile)
            .unwrap_or_else(|failure| panic!("{profile:?}: {:?}", failure.diagnostics));
    }

    compile(CompileInput {
        source_name: "std.cyt",
        source: "fn main() -> i32 { return std.min::<i32>(1, 2) - 1; }",
    })
    .unwrap_or_else(|failure| panic!("{:?}", failure.diagnostics));
}

#[test]
fn a_local_bytes_file_still_overrides_the_bundled_one() {
    let modules = modules(&[
        (
            "main.cyt",
            "import bytes; fn main() -> i32 { return bytes.answer(); }",
        ),
        ("bytes.cyt", "pub fn answer() -> i32 { return 42; }"),
    ]);
    for profile in PROFILES {
        compile_program("main.cyt", &modules, profile)
            .unwrap_or_else(|failure| panic!("{profile:?}: {:?}", failure.diagnostics));
    }
}

fn doc_text(path: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(path))
        .unwrap()
        .replace("\r\n", "\n")
}

fn block_after<'a>(text: &'a str, marker: &str, open: &str, close: &str) -> &'a str {
    let rest = &text[text.find(marker).unwrap_or_else(|| panic!("{marker}"))..];
    let start = rest.find(open).unwrap() + open.len();
    let end = start + rest[start..].find(close).unwrap();
    &rest[start..end]
}

#[test]
fn published_std_prelude_examples_behave_as_documented() {
    let spec = doc_text("docs/LANGUAGE_SPEC.md");
    let accepted = block_after(&spec, "## 標準OptionとResult", "```cytlus\n", "```");
    for profile in PROFILES {
        compile_program("main.cyt", &modules(&[("main.cyt", accepted)]), profile)
            .unwrap_or_else(|failure| panic!("{profile:?}: {:?}", failure.diagnostics));
    }
    let c = compile_program(
        "main.cyt",
        &modules(&[("main.cyt", accepted)]),
        TargetProfile::Hosted,
    )
    .unwrap();
    run_hosted("doc_half", &c, 42);

    let rejected = block_after(
        &spec,
        "次の例は関数名に`std`を使うため拒否されます。",
        "```cytlus\n",
        "```",
    );
    let message = block_after(
        &spec,
        "次の例は関数名に`std`を使うため拒否されます。",
        "```text\nerror: ",
        "\n```",
    );
    single_diagnostic(&[("main.cyt", rejected)], message, "main.cyt", "std");

    for readme in ["README.md", "README.ja.md"] {
        let text = doc_text(readme);
        let example = block_after(&text, "```powershell\n", "@'\n", "'@");
        assert!(!example.contains("import std;"), "{readme}");
        let c = compile_program(
            "main.cyt",
            &modules(&[("main.cyt", example)]),
            TargetProfile::Hosted,
        )
        .unwrap_or_else(|failure| panic!("{readme}: {:?}", failure.diagnostics));
        run_hosted(&format!("doc_{}", readme.replace('.', "_")), &c, 0);
    }
}
