use cytlus::diagnostic::{Diagnostic, Span, render_in};
use cytlus::modules::InMemoryModuleSource;
use cytlus::{TargetProfile, compile_program, compile_program_with_header};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const PROFILES: [(TargetProfile, &str); 2] = [
    (TargetProfile::Hosted, "hosted"),
    (TargetProfile::Freestanding, "freestanding"),
];

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/owned_array")
}

fn run_directory(label: &str) -> PathBuf {
    let parent = std::env::var_os("CYTLUS_OWNED_ARRAY_RUN_ROOT").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("target/owned-array-runtime"),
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

fn python(script: &str, arguments: &[&dyn AsRef<std::ffi::OsStr>]) {
    let interpreter = std::env::var_os("CYTLUS_TEST_PYTHON").unwrap_or_else(|| "python3".into());
    let mut command = Command::new(interpreter);
    command.arg(fixtures().join(script)).args(arguments);
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{command:?}: {}\n{}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// ライブラリと CLI で C にし、出力・ヘッダー・診断・終了値が1バイトまで同じことを確かめます。
/// 拒否された入力では、位置まで描画した診断を返します。
fn compile_both(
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

/// `tests/owned_array/<suite>` の入力を C にし、固定した期待値で実行します。
fn run_suite(suite: &str) {
    let run = run_directory(suite);
    let read = |name: &str| {
        let path = fixtures().join(suite).join(name);
        path.exists()
            .then(|| std::fs::read_to_string(path).unwrap().replace("\r\n", "\n"))
    };
    let declarations = read("declarations.cyt");
    for (profile, name) in PROFILES {
        let mut entry = read("entry.cyt").unwrap();
        if profile == TargetProfile::Hosted {
            entry += &read("hosted.cyt").unwrap_or_default();
        }
        let mut files = vec![("main.cyt", entry.as_str())];
        files.extend(declarations.as_deref().map(|text| ("array.cyt", text)));
        let c = compile_both(&run.join("compilation").join(name), &files, profile)
            .unwrap_or_else(|(_, rendered)| panic!("{suite} {name}: {rendered}"));
        std::fs::write(run.join(format!("{name}.c")), c).unwrap();
    }
    let output = run.join("execution");
    python(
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

macro_rules! suites {
    ($($name:ident: $suite:literal,)*) => {
        $(#[test] fn $name() { run_suite($suite); })*

        #[test]
        fn every_fixture_directory_has_a_test() {
            let mut found: Vec<_> = std::fs::read_dir(fixtures())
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

suites! {
    a_local_array_module_runs_instead_of_the_bundled_one: "runtime",
    fixed_regions_stop_through_the_real_trap_without_indexing_or_arithmetic: "lifecycle",
    one_body_grows_on_every_source_and_recovers_from_failures: "growth",
    elements_are_read_written_and_popped_within_the_length: "index",
    whole_and_partial_ranges_reach_slices_and_c_without_a_copy: "slices",
    loops_visit_the_length_and_leave_in_order: "foreach",
    one_generic_body_runs_every_operation_for_every_element_and_source: "generic",
    earlier_reads_finish_before_a_release_and_cleanup_runs_in_reverse: "order",
    a_region_is_used_once_at_a_time_and_only_until_it_is_finished: "regions",
    arrays_blocks_and_strings_keep_their_own_contents: "coexist",
}

#[test]
fn the_runner_compiles_the_same_fixtures_through_the_cli() {
    let output = run_directory("cli").join("execution");
    let compiler = env!("CARGO_BIN_EXE_cytlusc");
    for suite in ["runtime", "growth"] {
        let output = output.with_file_name(suite);
        python(
            "runtime.py",
            &[
                &"--self-test",
                &"--suite",
                &suite,
                &"--compiler",
                &compiler,
                &"--output",
                &output,
            ],
        );
    }
}

#[test]
fn documented_examples_run_and_missing_releases_are_noticed() {
    let run = run_directory("docs");
    let (inputs, generated) = (run.join("inputs"), run.join("generated"));
    python("docs.py", &[&"--extract", &"--output", &inputs]);
    std::fs::create_dir(&generated).unwrap();
    std::fs::copy(
        inputs.join("manifest.json"),
        generated.join("manifest.json"),
    )
    .unwrap();
    for line in std::fs::read_to_string(inputs.join("entries.tsv"))
        .unwrap()
        .lines()
    {
        let (name, stem) = line.split_once('\t').unwrap();
        let (profile, _) = PROFILES[usize::from(name == "freestanding")];
        let source =
            std::fs::read_to_string(inputs.join("sources").join(format!("{stem}.cyt"))).unwrap();
        let directory = run.join("compilation").join(name).join(stem);
        let (extension, text) = match compile_both(&directory, &[("main.cyt", &source)], profile) {
            Ok(c) => ("c", c),
            Err((_, rendered)) => ("err", rendered),
        };
        std::fs::write(generated.join(format!("{stem}-{name}.{extension}")), text).unwrap();
    }
    let output = run.join("execution");
    python(
        "docs.py",
        &[&"--generated", &generated, &"--output", &output],
    );
}

const PREFIX: &str = "import array; import alloc; import std;
    struct Holder { xs: array.Array<i32>, id: i64 }
    #[move] struct Owned { id: i32 }
    fn make() -> array.Array<i32> { return make(); }
    fn number(n: &i64) {}
    fn view(x: &[i32]) {}
    ";

#[test]
fn public_callers_can_use_every_permitted_element_and_take_holders_apart() {
    let elements = [
        "i8",
        "i16",
        "i32",
        "i64",
        "u8",
        "u16",
        "u32",
        "u64",
        "f32",
        "f64",
        "bool",
        "char",
        "str",
        "Unit",
        "Pair",
        "Slot",
        "Boxed<u8>",
        "[Pair; 2]",
        "[[i32; 2]; 2]",
    ];
    let uses: String = elements
        .iter()
        .enumerate()
        .map(|(index, element)| {
            format!("fn f{index}(xs: &mut array.Array<{element}>) {{ let x = xs[0]; xs[1] = x; for y in xs {{}} array.pop(&mut xs); }}\n")
        })
        .collect();
    let source = format!(
        "{PREFIX} struct Pair {{ x: i32, y: f64 }} enum Slot {{ Empty, Full(Pair) }} struct Boxed<T> {{ value: T }}
        {uses}
        fn drop(a: &mut array.Source<i32>, h: Holder) {{ let Holder {{ xs: xs, .. }} = h; array.free(&mut a, xs); }}
        fn read(h: &mut Holder) {{ h.id = h.xs.len + h.xs.capacity; view(&h.xs[0..1]); }}
        fn main() {{}}"
    );
    let run = run_directory("accepted");
    for (profile, name) in PROFILES {
        compile_both(&run.join(name), &[("main.cyt", &source)], profile)
            .unwrap_or_else(|(_, rendered)| panic!("{rendered}"));
    }
}

/// `@` を付けた位置の範囲と診断です。
#[test]
fn public_callers_cannot_cross_the_protected_boundaries() {
    let copy = "does not satisfy built-in bound `Copy`";
    let held = "cannot change, mutably borrow or move this place while `x` borrows it";
    let moved = "use of moved value";
    let foreign =
        "generic types cannot be used in external function types at the external C boundary";
    let cases = [
        (
            "fn f(xs: @array.Array<Owned>) {}",
            "array.Array<Owned>",
            copy,
        ),
        (
            "fn f(xs: @array.Array<array.Array<i32>>) {}",
            "array.Array<array.Array<i32>>",
            copy,
        ),
        (
            "fn f<T>(xs: @array.Array<T>) {}",
            "array.Array<T>",
            "type parameter `T` is missing built-in bound `Copy`",
        ),
        (
            "fn f() { array.@Array::<i32> { element: 1 }; }",
            "Array",
            "`array.Array` cannot be constructed directly; use the operations of `array`",
        ),
        (
            "fn f(a: array.Source<i32>) { let @array.Source { .. } = a; }",
            "array.Source",
            "`array.Source` cannot be destructured; use the operations of `array`",
        ),
        (
            "fn f(xs: &array.Array<i32>) { xs.@element; }",
            "element",
            "`array.Array` does not expose field `element`; use the operations of `array`",
        ),
        (
            "fn f(xs: &mut array.Array<i32>) { @xs.len = 0; }",
            "xs.len",
            "the length of an `array.Array` cannot be assigned; change it with the operations of `array`",
        ),
        (
            "fn f(xs: &array.Array<i32>) { number(@&xs.capacity); }",
            "&",
            "reference argument requires a place; the capacity of an `array.Array` is not a place",
        ),
        (
            "fn f() -> i32 { return @make()[0]; }",
            "make()",
            "bind the `array.Array` to a variable before accessing its elements",
        ),
        (
            "fn f(xs: &array.Array<i32>) -> i32 { return xs[@-1]; }",
            "-1",
            "array index `-1` cannot be negative",
        ),
        (
            "fn f(xs: &array.Array<i64>) { view(@&xs); }",
            "&xs",
            "expected `&[i32]`, found `&[i64]`",
        ),
        (
            "fn f(a: &mut array.Source<i32>, xs: &array.Array<i32>) { array.push(&mut a, &mut @xs, 1); }",
            "xs",
            "cannot create mutable reference to immutable place `xs`",
        ),
        (
            "fn f(xs: &mut array.Array<i32>) { for x in xs { array.clear(@&mut xs); } }",
            "&mut xs",
            held,
        ),
        (
            "fn f(a: &mut array.Source<i32>, xs: array.Array<i32>) { array.free(&mut a, xs); array.free(&mut a, @xs); }",
            "xs",
            moved,
        ),
        (
            "fn f(a: array.Source<i32>) { array.finish(a); array.finish(@a); }",
            "a",
            moved,
        ),
        (
            "fn f(a: &mut array.Source<i32>, xs: array.Array<i32>) { array.free(&mut a, xs); @xs.len; }",
            "xs.len",
            moved,
        ),
        (
            "extern \"C\" fn take(xs: @array.Array<i32>);",
            "array.Array<i32>",
            foreign,
        ),
        (
            "fn f() { array.finish(array.fixed::<i32>(@0)); }",
            "0",
            "a fixed allocator cannot have zero capacity",
        ),
        (
            "fn f(n: i64) { array.finish(array.fixed::<i32>(@n)); }",
            "n",
            "constant",
        ),
    ];
    let run = run_directory("rejected");
    for (index, (body, marked, message)) in cases.into_iter().enumerate() {
        let annotated = format!("{PREFIX}{body} fn main() {{}}");
        let at = annotated.find('@').unwrap();
        let source = annotated.replacen('@', "", 1);
        assert!(source[at..].starts_with(marked), "{source}");
        for (profile, name) in PROFILES {
            let directory = run.join(format!("{index}-{name}"));
            let (found, _) =
                compile_both(&directory, &[("main.cyt", &source)], profile).expect_err(&source);
            assert_eq!(found.len(), 1, "{found:?}: {source}");
            assert_eq!(
                found[0].span,
                Span::new(at, at + marked.len()),
                "{found:?}: {source}"
            );
            assert!(found[0].message.contains(message), "{found:?}: {source}");
        }
    }
}

#[test]
fn local_names_and_modules_keep_their_own_meaning() {
    let run = run_directory("local");
    let named = "struct Array { len: i32 } struct Source { n: i32 }
        fn fixed(n: i32) -> Source { return Source { n: n }; }
        fn create(a: Source) -> Array { return Array { len: a.n }; }
        fn array(n: i32) -> i32 { return n; }
        fn main() -> i32 { return array(create(fixed(7)).len); }";
    let main = "import array; fn main() -> i32 { return array.heap() + array.create(2); }";
    let module = "pub fn heap() -> i32 { return 40; } pub fn create(n: i32) -> i32 { return n; }";
    let missing = "import arrays; fn main() {}";
    for (profile, name) in PROFILES {
        let c = compile_both(
            &run.join("names").join(name),
            &[("main.cyt", named)],
            profile,
        );
        assert!(!c.unwrap().contains("cytlus_owned"));
        let files = [("main.cyt", main), ("array.cyt", module)];
        let c = compile_both(&run.join("module").join(name), &files, profile).unwrap();
        assert!(
            c.contains("return 40;") && !c.contains("cytlus_owned"),
            "{c}"
        );
        let broken = [("main.cyt", main), ("array.cyt", "pub fn heap( {")];
        let (_, rendered) =
            compile_both(&run.join("broken").join(name), &broken, profile).unwrap_err();
        let expected = "error: expected a parameter name, found `{`\n --> array.cyt:1:14\n  |\n1 | pub fn heap( {\n";
        assert!(rendered.starts_with(expected), "{rendered}");
        let (found, _) = compile_both(
            &run.join("missing").join(name),
            &[("main.cyt", missing)],
            profile,
        )
        .unwrap_err();
        assert_eq!(found[0].message, "module file `arrays.cyt` was not found");
        // 読めないローカル版を、同梱版で覆わない。
        let directory = run.join("unreadable").join(name);
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("main.cyt"), "import array; fn main() {}").unwrap();
        std::fs::write(directory.join("array.cyt"), [0xff, 0xfe]).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
        if profile == TargetProfile::Freestanding {
            command.arg("--freestanding");
        }
        let output = command
            .current_dir(&directory)
            .arg("main.cyt")
            .output()
            .unwrap();
        let printed = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(
            printed.contains("could not read module file `array.cyt`"),
            "{printed}"
        );
    }
}
