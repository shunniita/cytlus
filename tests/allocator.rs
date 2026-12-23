use cytlus::modules::{
    InMemoryModuleSource, LoadedProgram, ModuleSource, compile_program_with_test_alloc,
    load_program, load_program_with_test_alloc,
};
use cytlus::{CompileInput, TargetProfile, compile, compile_program};

const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];
const UNAVAILABLE: &str = "is not available in freestanding output";

fn sources(files: &[(&str, &str)]) -> InMemoryModuleSource {
    let mut sources = InMemoryModuleSource::new();
    for (path, content) in files {
        sources.add_file(path, *content);
    }
    sources
}

fn load(main: &str, profile: TargetProfile) -> LoadedProgram {
    load_program_with_test_alloc("main.cyt", &sources(&[("main.cyt", main)]), profile).unwrap()
}

fn bundled_names(loaded: &LoadedProgram) -> Vec<&str> {
    let module = loaded.bundled_alloc_module.expect("bundled alloc");
    let program = &loaded.program;
    program
        .structs
        .iter()
        .filter(|def| def.module == module)
        .map(|def| def.name.value.as_str())
        .chain(
            program
                .functions
                .iter()
                .filter(|function| function.module == module)
                .map(|function| function.name.value.as_str()),
        )
        .collect()
}

fn errors(files: &[(&str, &str)], profile: TargetProfile) -> Vec<(String, usize)> {
    compile_program_with_test_alloc("main.cyt", &sources(files), profile)
        .unwrap_err()
        .diagnostics
        .into_iter()
        .map(|diagnostic| (diagnostic.message, diagnostic.span.start))
        .collect()
}

#[test]
fn bundled_alloc_loads_and_type_checks_with_the_heap_only_in_hosted() {
    let main = "import alloc; import std;
        fn use_fixed(a: &mut alloc.Fixed) -> std.Result<Unit, alloc.Error> {
            let mut b = a.alloc(8)?;
            a.resize(&mut b, 16)?;
            a.free(b);
            return std.Result::<Unit, alloc.Error>::Ok(());
        }
        #[export] fn f() {
            let mut a = alloc.fixed(64);
            use_fixed(&mut a);
            alloc.finish(a);
        }";
    for profile in PROFILES {
        let loaded = load(main, profile);
        let names = bundled_names(&loaded);
        for name in ["Fixed", "Block", "fixed", "finish"] {
            assert!(names.contains(&name), "{profile:?} {name}");
        }
        let hosted = profile == TargetProfile::Hosted;
        assert_eq!(names.contains(&"Heap"), hosted, "{profile:?}");
        assert_eq!(names.contains(&"heap"), hosted, "{profile:?}");
        compile_program_with_test_alloc("main.cyt", &sources(&[("main.cyt", main)]), profile)
            .unwrap();
    }
    let heap = "import alloc; #[export] fn f() {
        let mut a = alloc.heap();
        match (a.alloc(1)) { std.Result::Ok(b) => { a.free(b); }, std.Result::Err(_) => {} }
    }";
    let heap = format!("import std; {heap}");
    compile_program_with_test_alloc(
        "main.cyt",
        &sources(&[("main.cyt", &heap)]),
        TargetProfile::Hosted,
    )
    .unwrap();
}

#[test]
fn freestanding_reports_each_heap_reference_where_it_appears() {
    let main = "import alloc;
        struct W<T> { value: T }
        fn unused_call() { alloc.heap(); }
        fn unused_param(a: &mut alloc.Heap) {}
        fn unused_argument(a: W<alloc.Heap>) {}
        trait T { fn m(self: &Self, other: &Self); }
        impl T for alloc.Heap { fn m(self: &Self, other: &Self) {} }
        #[export] fn f() {}";
    let expected: Vec<(String, usize)> = [
        ("heap", main.find("heap();").unwrap()),
        ("Heap", main.find("alloc.Heap)").unwrap()),
        ("Heap", main.find("alloc.Heap>").unwrap()),
        ("Heap", main.find("alloc.Heap { fn").unwrap()),
    ]
    .into_iter()
    .map(|(name, at)| (format!("`alloc.{name}` {UNAVAILABLE}"), at))
    .collect();
    assert_eq!(
        errors(&[("main.cyt", main)], TargetProfile::Freestanding),
        expected
    );
}

#[test]
fn other_missing_names_keep_the_ordinary_diagnostic() {
    let missing = "import alloc; #[export] fn f() { alloc.nothing(); }";
    let actual = errors(&[("main.cyt", missing)], TargetProfile::Freestanding);
    assert_eq!(actual.len(), 1, "{actual:?}");
    assert_eq!(actual[0].0, "undefined function `nothing`");

    let local = [
        (
            "main.cyt",
            "import alloc; #[export] fn f() { alloc.heap(); }",
        ),
        ("alloc.cyt", "pub fn other() {}"),
    ];
    for profile in PROFILES {
        let actual = errors(&local, profile);
        assert_eq!(actual.len(), 1, "{actual:?}");
        assert_eq!(actual[0].0, "undefined function `heap`");
    }
}

#[test]
fn a_local_file_wins_over_the_bundled_module_whatever_its_display_path() {
    for profile in PROFILES {
        for (root, local) in [
            ("main.cyt", "alloc.cyt"),
            ("/stdlib/main.cyt", "/stdlib/alloc.cyt"),
            ("<cytlus:main>.cyt", "alloc.cyt"),
        ] {
            let files = sources(&[
                (root, "import alloc; fn main() { alloc.heap(); }"),
                (local, "pub fn heap() {}"),
            ]);
            let loaded = load_program_with_test_alloc(root, &files, profile).unwrap();
            assert_eq!(loaded.bundled_alloc_module, None, "{local}");
        }
    }
}

#[test]
fn lookup_and_read_failures_are_not_replaced_by_the_bundled_module() {
    struct Failing {
        lookup: bool,
    }
    impl ModuleSource for Failing {
        fn read(&self, _: &str, name: &str) -> Result<String, String> {
            match name {
                "main.cyt" => Ok("import alloc; fn main() {}".into()),
                _ => Err("read failed".into()),
            }
        }
        fn exists_exact(&self, _: &str, _: &str) -> bool {
            true
        }
        fn try_exists_exact(&self, _: &str, name: &str) -> Result<bool, String> {
            if name == "alloc.cyt" && self.lookup {
                return Err("lookup failed".into());
            }
            Ok(name != "std.cyt")
        }
    }
    for (lookup, expected) in [
        (
            true,
            "could not inspect module file `alloc.cyt`: lookup failed",
        ),
        (false, "could not read module file `alloc.cyt`: read failed"),
    ] {
        for profile in PROFILES {
            let failure =
                load_program_with_test_alloc("main.cyt", &Failing { lookup }, profile).unwrap_err();
            assert_eq!(failure.diagnostics.len(), 1);
            assert_eq!(failure.diagnostics[0].message, expected);
        }
    }
}

#[test]
fn bundled_identity_survives_iterator_replay() {
    let main = "import alloc;
        struct Cursor {}
        impl Cursor {
            fn next(value: &mut Self) -> std.Option<i32> { return std.Option::<i32>::None(); }
        }
        #[export] fn f() {
            let mut a = alloc.fixed(8);
            let mut cursor = Cursor {};
            for _ in cursor {}
            alloc.finish(a);
        }";
    let main = format!("import std; {main}");
    for profile in PROFILES {
        let loaded = load(&main, profile);
        let id = loaded.bundled_alloc_module.unwrap();
        assert_eq!(
            loaded.sources.files()[id.0].display_path,
            "<cytlus:alloc>",
            "{profile:?}"
        );
        compile_program_with_test_alloc("main.cyt", &sources(&[("main.cyt", &main)]), profile)
            .unwrap();
    }
}

#[test]
fn public_entry_points_do_not_provide_the_bundled_module() {
    let main = "import alloc; fn main() {}";
    let files = sources(&[("main.cyt", main)]);
    let expected = "module file `alloc.cyt` was not found";
    let mut failures = vec![load_program("main.cyt", &files).unwrap_err().diagnostics];
    for profile in PROFILES {
        failures.push(
            compile_program("main.cyt", &files, profile)
                .unwrap_err()
                .diagnostics,
        );
    }
    let single = CompileInput {
        source_name: "main.cyt",
        source: main,
    };
    failures.push(compile(single).unwrap_err().diagnostics);
    for diagnostics in failures {
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].message, expected);
    }
}
