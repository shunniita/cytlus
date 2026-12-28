use super::*;
use std::cell::Cell;

const COMMON: &str = concat!(
    include_str!("../stdlib/array.cyt"),
    "\npub fn value() -> i32 { return 7; }",
    "\npub fn failed() -> alloc.Error { return alloc.Error::OutOfMemory(); }\n",
);
const HOSTED: &str = include_str!("../stdlib/array_heap.cyt");
const SOURCE: [&str; 2] = [COMMON, HOSTED];
const INVALID: [&str; 2] = ["invalid source", ""];
const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];

fn files(entries: &[(&str, &str)]) -> InMemoryModuleSource {
    let mut sources = InMemoryModuleSource::new();
    for (path, content) in entries {
        sources.add_file(path, *content);
    }
    sources
}

fn compiled(
    root: &str,
    sources: &dyn ModuleSource,
    profile: TargetProfile,
    array: [&str; 2],
) -> (LoadedProgram, String) {
    let (loaded, std) = resolve_with_test_array(root, sources, profile, array).unwrap();
    let kept = LoadedProgram {
        program: loaded.program.clone(),
        sources: loaded.sources.clone(),
        bundled_io_module: loaded.bundled_io_module,
        bundled_alloc_module: loaded.bundled_alloc_module,
    };
    (
        kept,
        crate::compile_loaded(loaded, std, profile, true).unwrap(),
    )
}

#[test]
fn bundled_array_loads_the_declarations_of_its_profile() {
    let sources = files(&[(
        "main.cyt",
        "import array; fn main() -> i32 { return array.value(); }",
    )]);
    for profile in PROFILES {
        let (loaded, c) = compiled("main.cyt", &sources, profile, SOURCE);
        let array = loaded.sources.bundled_array_module.unwrap();
        let file = &loaded.sources.files()[array.0];
        assert_eq!(file.display_path, "<cytlus:array>");
        let expected = match profile {
            TargetProfile::Hosted => SOURCE.concat(),
            TargetProfile::Freestanding => COMMON.to_owned(),
        };
        assert_eq!(file.source, expected);
        assert_eq!(
            Import::resolve(&loaded.program.imports, array, "alloc"),
            loaded.bundled_alloc_module
        );
        assert!(c.contains("return 7;"), "{c}");
    }
}

#[test]
fn normal_entry_points_offer_the_bundled_array() {
    let used = files(&[(
        "main.cyt",
        "import array; fn main() { array.finish(array.fixed::<i32>(1)); }",
    )]);
    let imported = files(&[("main.cyt", "import array; fn main() {}")]);
    let plain = files(&[("main.cyt", "fn main() {}")]);
    for profile in PROFILES {
        crate::compile_program("main.cyt", &used, profile).unwrap();
        crate::compile_program_with_header("main.cyt", &used, profile).unwrap();
        assert_eq!(
            crate::compile_program("main.cyt", &imported, profile).unwrap(),
            crate::compile_program("main.cyt", &plain, profile).unwrap()
        );
    }
    let loaded = load_program("main.cyt", &used).unwrap();
    let array = loaded.sources.bundled_array_module.unwrap();
    assert_eq!(
        loaded.sources.files()[array.0].source,
        concat!(
            include_str!("../stdlib/array.cyt"),
            include_str!("../stdlib/array_heap.cyt")
        )
    );
}

#[test]
fn an_unused_bundled_array_changes_nothing() {
    let sources = files(&[("main.cyt", "fn main() -> i32 { return 3; }")]);
    for profile in PROFILES {
        let (loaded, c) = compiled("main.cyt", &sources, profile, INVALID);
        assert_eq!(loaded.sources.bundled_array_module, None);
        assert_eq!(
            c,
            crate::compile_program("main.cyt", &sources, profile).unwrap()
        );
    }
}

#[test]
fn a_local_array_wins_in_the_directory_of_the_root() {
    let root = "/stdlib/main.cyt";
    let main = "import array; fn main() -> i32 { return array.value(); }";
    let local = files(&[
        (root, main),
        (
            "/stdlib/array.cyt",
            "import alloc; pub fn value() -> i32 { return alloc.value(); }",
        ),
        ("/stdlib/alloc.cyt", "pub fn value() -> i32 { return 42; }"),
    ]);
    let bundled = files(&[
        (root, main),
        ("/stdlib/alloc.cyt", "pub fn value() -> i32 { return 42; }"),
    ]);
    for profile in PROFILES {
        let (loaded, c) = compiled(root, &local, profile, INVALID);
        assert_eq!(loaded.sources.bundled_array_module, None);
        assert_eq!(loaded.bundled_alloc_module, None);
        assert!(c.contains("return 42;"), "{c}");
        let (loaded, _) = compiled(root, &bundled, profile, SOURCE);
        assert!(loaded.sources.bundled_array_module.is_some());
    }
}

struct Counted {
    files: InMemoryModuleSource,
    alloc_lookups: Cell<usize>,
}

impl ModuleSource for Counted {
    fn read(&self, dir: &str, name: &str) -> Result<String, String> {
        self.files.read(dir, name)
    }

    fn exists_exact(&self, dir: &str, name: &str) -> bool {
        self.files.exists_exact(dir, name)
    }

    fn try_exists_exact(&self, dir: &str, name: &str) -> Result<bool, String> {
        if name == "alloc.cyt" {
            self.alloc_lookups.set(self.alloc_lookups.get() + 1);
        }
        Ok(self.exists_exact(dir, name))
    }
}

#[test]
fn the_bundled_array_uses_the_bundled_alloc_beside_a_local_one() {
    let sources = Counted {
        files: files(&[
            (
                "main.cyt",
                "import alloc; import array; fn main() -> i32 { array.failed(); return alloc.value(); }",
            ),
            ("alloc.cyt", "pub fn value() -> i32 { return 42; }"),
        ]),
        alloc_lookups: Cell::new(0),
    };
    for profile in PROFILES {
        sources.alloc_lookups.set(0);
        let (loaded, _) = resolve_with_test_array("main.cyt", &sources, profile, SOURCE).unwrap();
        assert_eq!(sources.alloc_lookups.get(), 1);
        let array = loaded.sources.bundled_array_module.unwrap();
        let local = Import::resolve(&loaded.program.imports, ModuleId(0), "alloc");
        let bundled = Import::resolve(&loaded.program.imports, array, "alloc");
        assert_eq!(bundled, loaded.bundled_alloc_module);
        assert_ne!(local, bundled);
    }
}

#[test]
fn the_origin_survives_iterator_reparsing() {
    let sources = files(&[(
        "main.cyt",
        "import array; import std; struct Cursor {} impl Cursor {
            fn next(c: &mut Self) -> std.Option<i32> { return std.Option::<i32>::None(); } }
         fn main() -> i32 { let mut c = Cursor {}; for _ in c {} return array.value(); }",
    )]);
    for profile in PROFILES {
        let mut passes = 0;
        let (loaded, _) = crate::iterator_syntax::resolve_syntax(|replay| {
            passes += 1;
            let bundled = BundledOverrides {
                array: Some(SOURCE),
                ..Default::default()
            };
            let pass = load_provisional_iterators_with_check(
                "main.cyt", &sources, replay, true, profile, bundled,
            );
            assert!(pass.loaded.sources.bundled_array_module.is_some());
            pass
        })
        .unwrap();
        assert!(passes >= 2, "expected actual iterator replay, got {passes}");
        assert!(loaded.sources.bundled_array_module.is_some());
    }
}

#[test]
fn local_lookup_and_read_errors_are_not_hidden() {
    struct Failing {
        lookup: bool,
    }
    impl ModuleSource for Failing {
        fn read(&self, _: &str, name: &str) -> Result<String, String> {
            match name {
                "main.cyt" => Ok("import array; fn main() {}".into()),
                "array.cyt" => Err("read failed".into()),
                _ => panic!("unexpected read of {name}"),
            }
        }
        fn exists_exact(&self, _: &str, name: &str) -> bool {
            matches!(name, "main.cyt" | "array.cyt")
        }
        fn try_exists_exact(&self, dir: &str, name: &str) -> Result<bool, String> {
            if name == "array.cyt" && self.lookup {
                return Err("lookup failed".into());
            }
            Ok(self.exists_exact(dir, name))
        }
    }
    for profile in PROFILES {
        for (lookup, message) in [
            (
                true,
                "could not inspect module file `array.cyt`: lookup failed",
            ),
            (false, "could not read module file `array.cyt`: read failed"),
        ] {
            let failure = resolve_with_test_array("main.cyt", &Failing { lookup }, profile, SOURCE)
                .unwrap_err();
            assert_eq!(
                failure.diagnostics,
                [Diagnostic::new(message, Span::new(7, 12))]
            );
            assert_eq!(failure.sources.bundled_array_module, None);
        }
    }
}

#[test]
fn a_display_path_does_not_grant_the_bundled_origin() {
    struct Pseudo(InMemoryModuleSource);
    impl ModuleSource for Pseudo {
        fn read(&self, dir: &str, name: &str) -> Result<String, String> {
            self.0.read(dir, name)
        }
        fn exists_exact(&self, dir: &str, name: &str) -> bool {
            self.0.exists_exact(dir, name)
        }
        fn module_display_path(&self, _: &str, name: &str) -> String {
            if name == "array.cyt" {
                "<cytlus:array>".into()
            } else {
                name.into()
            }
        }
    }
    let sources = Pseudo(files(&[
        (
            "main.cyt",
            "import array; fn main() -> i32 { return array.value(); }",
        ),
        ("array.cyt", "pub fn value() -> i32 { return 42; }"),
    ]));
    for profile in PROFILES {
        let (loaded, _) = compiled("main.cyt", &sources, profile, SOURCE);
        assert_eq!(loaded.sources.files()[1].display_path, "<cytlus:array>");
        assert_eq!(loaded.sources.bundled_array_module, None);
    }
}

#[test]
fn freestanding_reports_the_heap_where_it_is_named() {
    // `heap` 以外は同じ名前でも環境の制約ではなく、通常の未定義として扱う。
    let source = "import array; fn a() { array.finish(array.heap::<i32>()); }
        fn b<T: Copy>(x: T) { array.finish(array.heap::<T>()); } fn main() {}";
    let sources = files(&[("main.cyt", source)]);
    let failure =
        resolve_with_test_array("main.cyt", &sources, TargetProfile::Freestanding, SOURCE)
            .unwrap_err();
    let expected: Vec<_> = source
        .match_indices("array.heap")
        .map(|(at, name)| {
            let start = at + "array.".len();
            Diagnostic::new(
                "`array.heap` is not available in freestanding output",
                Span::new(start, at + name.len()),
            )
        })
        .collect();
    assert_eq!(expected.len(), 2);
    assert_eq!(failure.diagnostics, expected);
    compiled("main.cyt", &sources, TargetProfile::Hosted, SOURCE);

    let undefined = files(&[(
        "main.cyt",
        "import array; fn f(x: array.Heap) {} fn main() {}",
    )]);
    let (loaded, std) =
        resolve_with_test_array("main.cyt", &undefined, TargetProfile::Freestanding, SOURCE)
            .unwrap();
    let failure =
        crate::compile_loaded(loaded, std, TargetProfile::Freestanding, true).unwrap_err();
    assert!(
        failure
            .diagnostics
            .iter()
            .all(|error| !error.message.contains("freestanding")),
        "{:?}",
        failure.diagnostics
    );

    let local = files(&[
        (
            "main.cyt",
            "import array; fn main() -> i32 { return array.heap(); }",
        ),
        ("array.cyt", "pub fn heap() -> i32 { return 5; }"),
    ]);
    let (_, c) = compiled("main.cyt", &local, TargetProfile::Freestanding, INVALID);
    assert!(c.contains("return 5;"), "{c}");
}
