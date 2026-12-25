use super::*;
use std::cell::Cell;

const DECLARATIONS: &str = concat!(
    include_str!("../stdlib/string.cyt"),
    "\npub fn value() -> i32 { return 7; }",
);
const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];

#[test]
fn bundled_string_compiles_in_both_profiles() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "main.cyt",
        "import string; fn main() -> i32 { return string.value(); }",
    );
    for profile in PROFILES {
        let (loaded, std) = resolve_with_test_string("main.cyt", &sources, profile, DECLARATIONS)
            .expect("test-only bundled string must load");
        let string = loaded.sources.bundled_string_module.unwrap();
        assert_eq!(
            loaded.sources.files()[string.0].display_path,
            "<cytlus:string>"
        );
        assert_eq!(loaded.sources.files()[string.0].source, DECLARATIONS);
        assert_eq!(
            Import::resolve(&loaded.program.imports, ModuleId(0), "string"),
            Some(string)
        );
        assert_eq!(
            Import::resolve(&loaded.program.imports, string, "alloc"),
            loaded.bundled_alloc_module
        );
        let c = crate::compile_loaded(loaded, std, profile, true).unwrap();
        assert!(c.contains("return 7;"), "{c}");
    }
}

#[test]
fn bundled_string_stays_disabled_at_normal_entry_points() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", "import string; fn main() {}");
    for profile in PROFILES {
        let failure = crate::compile_program("main.cyt", &sources, profile).unwrap_err();
        assert_eq!(
            failure.diagnostics,
            [Diagnostic::new(
                "module file `string.cyt` was not found",
                Span::new(7, 13),
            )]
        );
        assert_eq!(failure.sources.bundled_string_module, None);
    }
    assert_eq!(
        load_program("main.cyt", &sources)
            .unwrap_err()
            .diagnostics
            .len(),
        1
    );
}

#[test]
fn bundled_string_enablement_does_not_change_unused_programs() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", "fn main() -> i32 { return 3; }");
    for profile in PROFILES {
        let (loaded, std) =
            resolve_with_test_string("main.cyt", &sources, profile, "invalid source").unwrap();
        assert_eq!(loaded.sources.bundled_string_module, None);
        assert_eq!(
            crate::compile_loaded(loaded, std, profile, true).unwrap(),
            crate::compile_program("main.cyt", &sources, profile).unwrap()
        );
    }
}

#[test]
fn local_string_keeps_its_own_allocator_and_identity_in_each_load() {
    let mut sources = InMemoryModuleSource::new();
    let root = "/stdlib/main.cyt";
    sources.add_file(
        root,
        "import string; fn main() -> i32 { return string.value(); }",
    );
    sources.add_file("/stdlib/alloc.cyt", "pub fn value() -> i32 { return 42; }");
    for profile in PROFILES {
        let (bundled, _) = resolve_with_test_string(root, &sources, profile, DECLARATIONS).unwrap();
        assert!(bundled.sources.bundled_string_module.is_some());
    }
    sources.add_file(
        "/stdlib/string.cyt",
        "import alloc; pub fn value() -> i32 { return alloc.value(); }",
    );
    for profile in PROFILES {
        let (local, std) =
            resolve_with_test_string(root, &sources, profile, "invalid source").unwrap();
        assert_eq!(local.sources.bundled_string_module, None);
        assert_eq!(local.bundled_alloc_module, None);
        assert_eq!(local.sources.files()[1].display_path, "/stdlib/string.cyt");
        assert!(
            crate::compile_loaded(local, std, profile, true)
                .unwrap()
                .contains("return 42;")
        );
    }
}

struct LocalAlloc {
    files: InMemoryModuleSource,
    alloc_lookups: Cell<usize>,
}

impl ModuleSource for LocalAlloc {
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
fn bundled_string_resolves_allocator_directly_and_coexists_with_local_allocator() {
    let mut files = InMemoryModuleSource::new();
    files.add_file(
        "main.cyt",
        concat!(
            "import alloc; import string; fn main() -> i32 { ",
            "let a = string.make(); string.finish(a); return alloc.value(); }",
        ),
    );
    files.add_file("alloc.cyt", "pub fn value() -> i32 { return 42; }");
    let declarations = concat!(
        include_str!("../stdlib/string.cyt"),
        "\npub fn make() -> alloc.Fixed { return alloc.fixed(1); } ",
        "pub fn finish(a: alloc.Fixed) { alloc.finish(a); }",
    );
    for profile in PROFILES {
        let sources = LocalAlloc {
            files: files.clone(),
            alloc_lookups: Cell::new(0),
        };
        let (loaded, std) =
            resolve_with_test_string("main.cyt", &sources, profile, declarations).unwrap();
        let string = loaded.sources.bundled_string_module.unwrap();
        let bundled_alloc = loaded.bundled_alloc_module.unwrap();
        let local_alloc = Import::resolve(&loaded.program.imports, ModuleId(0), "alloc").unwrap();
        assert_ne!(local_alloc, bundled_alloc);
        assert_eq!(
            Import::resolve(&loaded.program.imports, string, "alloc"),
            Some(bundled_alloc)
        );
        assert_eq!(
            sources.alloc_lookups.get(),
            1,
            "bundled dependency must bypass local lookup"
        );
        crate::compile_loaded(loaded, std, profile, true).unwrap();
    }
}

#[test]
fn bundled_string_identity_survives_iterator_reparsing() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "main.cyt",
        concat!(
            "import string; import std; struct Cursor {} impl Cursor { ",
            "fn next(c: &mut Self) -> std.Option<i32> { return std.Option::<i32>::None(); } } ",
            "fn main() -> i32 { let mut c = Cursor {}; for _ in c {} return string.value(); }",
        ),
    );
    for profile in PROFILES {
        let mut passes = 0;
        let (loaded, std) = crate::iterator_syntax::resolve_syntax(|replay| {
            passes += 1;
            let pass = load_provisional_iterators_with_check(
                "main.cyt",
                &sources,
                replay,
                true,
                profile,
                None,
                Some(DECLARATIONS),
            );
            let string = pass.loaded.sources.bundled_string_module.unwrap();
            assert_eq!(pass.loaded.sources.files()[string.0].source, DECLARATIONS);
            assert_eq!(
                Import::resolve(&pass.loaded.program.imports, string, "alloc"),
                pass.loaded.bundled_alloc_module
            );
            pass
        })
        .unwrap();
        assert!(passes >= 2, "expected actual iterator replay, got {passes}");
        assert!(loaded.sources.bundled_string_module.is_some());
        crate::compile_loaded(loaded, std, profile, true).unwrap();
    }
}

#[test]
fn bundled_string_lookup_and_read_errors_preserve_diagnostics() {
    struct Failing {
        lookup: bool,
    }
    impl ModuleSource for Failing {
        fn read(&self, _: &str, name: &str) -> Result<String, String> {
            match name {
                "main.cyt" => Ok("import string; fn main() {}".into()),
                "string.cyt" => Err("read failed".into()),
                _ => panic!("unexpected read of {name}"),
            }
        }
        fn exists_exact(&self, _: &str, name: &str) -> bool {
            matches!(name, "main.cyt" | "string.cyt")
        }
        fn try_exists_exact(&self, dir: &str, name: &str) -> Result<bool, String> {
            if name == "string.cyt" && self.lookup {
                return Err("lookup failed".into());
            }
            Ok(self.exists_exact(dir, name))
        }
    }
    for profile in PROFILES {
        for (lookup, message) in [
            (
                true,
                "could not inspect module file `string.cyt`: lookup failed",
            ),
            (
                false,
                "could not read module file `string.cyt`: read failed",
            ),
        ] {
            let sources = Failing { lookup };
            let candidate =
                resolve_with_test_string("main.cyt", &sources, profile, DECLARATIONS).unwrap_err();
            let normal = crate::compile_program("main.cyt", &sources, profile).unwrap_err();
            assert_eq!(
                candidate.diagnostics,
                [Diagnostic::new(message, Span::new(7, 13))]
            );
            assert_eq!(candidate.diagnostics, normal.diagnostics);
            assert_eq!(candidate.sources.files().len(), 1);
            assert_eq!(candidate.sources.bundled_string_module, None);
        }
    }
}

#[test]
fn pseudo_display_path_does_not_grant_bundled_origin() {
    struct Pseudo(InMemoryModuleSource);
    impl ModuleSource for Pseudo {
        fn read(&self, dir: &str, name: &str) -> Result<String, String> {
            self.0.read(dir, name)
        }
        fn exists_exact(&self, dir: &str, name: &str) -> bool {
            self.0.exists_exact(dir, name)
        }
        fn module_display_path(&self, _: &str, name: &str) -> String {
            if name == "string.cyt" {
                "<cytlus:string>".into()
            } else {
                name.into()
            }
        }
    }
    let mut files = InMemoryModuleSource::new();
    files.add_file(
        "main.cyt",
        "import string; fn main() -> i32 { return string.value(); }",
    );
    files.add_file(
        "string.cyt",
        "import alloc; pub fn value() -> i32 { return alloc.value(); }",
    );
    files.add_file("alloc.cyt", "pub fn value() -> i32 { return 42; }");
    let sources = Pseudo(files);
    for profile in PROFILES {
        let (loaded, std) =
            resolve_with_test_string("main.cyt", &sources, profile, DECLARATIONS).unwrap();
        assert_eq!(loaded.sources.files()[1].display_path, "<cytlus:string>");
        assert_eq!(loaded.sources.bundled_string_module, None);
        assert_eq!(loaded.bundled_alloc_module, None);
        crate::compile_loaded(loaded, std, profile, true).unwrap();
    }
}

#[path = "owned_string_runtime_tests.rs"]
mod runtime;

#[path = "owned_string_binding_tests.rs"]
mod bindings;

#[path = "owned_string_ownership_tests.rs"]
mod ownership;

#[path = "owned_string_access_tests.rs"]
mod access;

#[path = "owned_string_decode_tests.rs"]
mod decode;

#[path = "owned_string_foreach_tests.rs"]
mod foreach;

#[path = "owned_string_protection_tests.rs"]
mod protection;

#[path = "owned_string_docs_tests.rs"]
mod documentation;
