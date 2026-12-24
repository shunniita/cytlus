use cytlus::modules::{
    InMemoryModuleSource, LoadedProgram, ModuleSource, check_program_with_test_alloc,
    compile_program_with_test_alloc, load_program, load_program_with_test_alloc,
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
        check_program_with_test_alloc("main.cyt", &sources(&[("main.cyt", main)]), profile)
            .unwrap();
    }
    let heap = "import alloc; #[export] fn f() {
        let mut a = alloc.heap();
        match (a.alloc(1)) { std.Result::Ok(b) => { a.free(b); }, std.Result::Err(_) => {} }
    }";
    let heap = format!("import std; {heap}");
    check_program_with_test_alloc(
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
        check_program_with_test_alloc("main.cyt", &sources(&[("main.cyt", &main)]), profile)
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

const FIXED: &str =
    "obtain it from `alloc.fixed` and use it with `alloc`, `resize`, `free`, and `alloc.finish`";
const HEAP: &str = "obtain it from `alloc.heap` and use it with `alloc`, `resize`, and `free`";
const BLOCK: &str = "obtain it from an allocator's `alloc` and use it with `resize` and `free`";

#[test]
fn an_unused_bundled_module_leaves_no_trace_in_the_output() {
    let body = "struct Empty {} enum E { A, B(i32) } #[export] fn f(e: i32) -> i32 { let x = Empty {}; return e; }";
    for profile in PROFILES {
        let compile = |import: &str| {
            let source = format!("import std; {import} {body}");
            let files = sources(&[("main.cyt", &source)]);
            compile_program_with_test_alloc("main.cyt", &files, profile).unwrap()
        };
        let unused = "import alloc; fn unused() { alloc.finish(alloc.fixed(8)); }";
        assert_eq!(compile(unused), compile(""), "{profile:?}");
    }
}

#[test]
fn bundled_types_do_not_use_the_member_of_empty_structs() {
    let main = "import alloc; #[move] struct Holder { a: alloc.Fixed } #[export] fn f() {}";
    for profile in PROFILES {
        for (declaration, expected) in [("", false), ("struct Empty {}", true)] {
            let source = format!("{main} {declaration}");
            let files = sources(&[("main.cyt", &source)]);
            let c = compile_program_with_test_alloc("main.cyt", &files, profile).unwrap();
            assert_eq!(c.contains("cytlus_empty"), expected, "{c}");
        }
    }
}

/// `@` の位置だけに1件の診断が出ることを確かめます。
fn assert_rejected(marked: &str, profile: TargetProfile, expected: &str) {
    let at = marked.find('@').expect("marked position");
    let source = marked.replacen('@', "", 1);
    assert_eq!(
        errors(&[("main.cyt", &source)], profile),
        [(expected.to_owned(), at)],
        "{profile:?}: {marked}"
    );
}

fn assert_accepted(source: &str, profile: TargetProfile) {
    let result =
        check_program_with_test_alloc("main.cyt", &sources(&[("main.cyt", source)]), profile);
    assert!(result.is_ok(), "{profile:?}: {source}\n{result:?}");
}

/// 拒否例の本体を許可された操作に置き換えた対照例を、同じ宣言の下で受理します。
const HOLDERS: &str = "import alloc; import std;
    struct W<T> { value: T }
    #[move] struct Holder { block: alloc.Block, id: i32 }
    fn drop(a: &mut alloc.Fixed, b: alloc.Block) { a.free(b); }
    ";

#[test]
fn sealed_values_cannot_be_constructed_outside_the_bundled_module() {
    let message = format!("`alloc.Block` cannot be constructed directly; {BLOCK}");
    for profile in PROFILES {
        for body in [
            "fn unused() { let b = alloc.@Block {}; }",
            "fn unused() { let b: alloc.Block = alloc.@Block { len: 1 }; }",
            "fn f(a: &mut alloc.Fixed) { a.free(alloc.@Block {}); }",
            "fn f(a: &mut alloc.Fixed) { drop(&mut a, alloc.@Block {}); }",
            "fn f() -> alloc.Block { return alloc.@Block {}; }",
            "fn f() { let w = W::<alloc.Block> { value: alloc.@Block {} }; }",
            "fn f() { let h = Holder { block: alloc.@Block {}, id: 1 }; }",
            "fn f() -> std.Result<alloc.Block, alloc.Error> {
                return std.Result::<alloc.Block, alloc.Error>::Ok(alloc.@Block {});
            }",
            "fn f() { let g = fn() -> Unit { let b = alloc.@Block {}; }; }",
            "fn g<T>(x: T) { let b = alloc.@Block {}; } fn f() { g::<i32>(1); g::<u8>(1u8); }",
            "trait Make { fn make() -> Self; }
             impl Make for alloc.Block { fn make() -> Self { return alloc.@Block {}; } }",
        ] {
            assert_rejected(&format!("{HOLDERS}{body}"), profile, &message);
        }
        assert_rejected(
            "import alloc; fn unused() { let a = alloc.@Fixed {}; }",
            profile,
            &format!("`alloc.Fixed` cannot be constructed directly; {FIXED}"),
        );
        assert_accepted(
            &format!(
                "{HOLDERS} fn g<T>(x: T) {{}}
                fn f() -> std.Result<Unit, alloc.Error> {{
                    let mut a = alloc.fixed(64);
                    let b = a.alloc(8)?;
                    let h = Holder {{ block: b, id: 1 }};
                    let w = W::<Holder> {{ value: h }};
                    let W {{ value: Holder {{ block: inner, .. }} }} = w;
                    drop(&mut a, inner);
                    g::<i32>(1);
                    alloc.finish(a);
                    return std.Result::<Unit, alloc.Error>::Ok(());
                }}"
            ),
            profile,
        );
    }
    assert_rejected(
        "import alloc; fn unused() { let a = alloc.@Heap {}; }",
        TargetProfile::Hosted,
        &format!("`alloc.Heap` cannot be constructed directly; {HEAP}"),
    );
    assert_accepted(
        "import alloc; fn unused() { let a = alloc.heap(); }",
        TargetProfile::Hosted,
    );
}

#[test]
fn sealed_values_do_not_expose_fields() {
    for profile in PROFILES {
        for (field, body) in [
            ("data", "fn unused(b: &alloc.Block) { let p = b.@data; }"),
            ("base", "fn f(b: &mut alloc.Block) { b.@base = 0; }"),
            ("base", "fn f(b: &mut alloc.Block) { b.@base += 1; }"),
            ("owner", "fn f(h: &mut Holder) { h.block.@owner = 0; }"),
            ("owner", "fn f(w: &W<alloc.Block>) { w.value.@owner; }"),
            ("top", "fn f(b: &alloc.Block) { let n = b.@top; }"),
            (
                "base",
                "fn g(n: &mut i64) {} fn f(b: &mut alloc.Block) { g(&mut b.@base); }",
            ),
            (
                "data",
                "fn f(a: &mut alloc.Fixed) {
                    match (a.alloc(1)) {
                        std.Result::Ok(b) => { b.@data; a.free(b); },
                        std.Result::Err(_) => {}
                    }
                }",
            ),
            (
                "data",
                "fn f() { let g = fn() -> Unit {
                    let mut a = alloc.fixed(8);
                    match (a.alloc(1)) {
                        std.Result::Ok(b) => { b.@data; a.free(b); },
                        std.Result::Err(_) => {}
                    }
                }; }",
            ),
            (
                "data",
                "trait Peek { fn peek(self: &Self); }
                 impl Peek for alloc.Block { fn peek(self: &Self) { self.@data; } }",
            ),
        ] {
            assert_rejected(
                &format!("{HOLDERS}{body}"),
                profile,
                &format!("`alloc.Block` does not expose field `{field}`; {BLOCK}"),
            );
        }
        assert_rejected(
            "import alloc; fn f(a: &mut alloc.Fixed) { a.@top = 0; }",
            profile,
            &format!("`alloc.Fixed` does not expose field `top`; {FIXED}"),
        );
        assert_accepted(
            &format!("{HOLDERS} fn f(h: &mut Holder, w: &W<Holder>) {{ h.id += 1; w.value.id; }}"),
            profile,
        );
    }
    assert_rejected(
        "import alloc; fn f(a: &alloc.Heap) { a.@x; }",
        TargetProfile::Hosted,
        &format!("`alloc.Heap` does not expose field `x`; {HEAP}"),
    );
}

#[test]
fn sealed_values_cannot_be_destructured_but_wrappers_can() {
    let message = format!("`alloc.Block` cannot be destructured; {BLOCK}");
    for profile in PROFILES {
        for body in [
            "fn unused(b: alloc.Block) { let @alloc.Block {} = b; }",
            "fn f(b: alloc.Block) { let @alloc.Block { .. } = b; }",
            "fn f(b: alloc.Block) { let @alloc.Block { len: n } = b; let m = n; }",
            "fn f(b: alloc.Block) { match (b) { @alloc.Block {} => {} } }",
            "fn f(@alloc.Block {}: alloc.Block) {}",
            "fn f(h: Holder) { let Holder { block: @alloc.Block {}, id: _ } = h; }",
            "fn f(w: W<alloc.Block>) { let W { value: @alloc.Block {} } = w; }",
            "fn f(r: std.Result<alloc.Block, alloc.Error>) {
                match (r) { std.Result::Ok(@alloc.Block {}) => {}, std.Result::Err(_) => {} }
            }",
            "fn f() { let g = fn() -> Unit {
                let mut a = alloc.fixed(8);
                match (a.alloc(1)) {
                    std.Result::Ok(@alloc.Block {}) => {},
                    std.Result::Err(_) => {}
                }
            }; }",
        ] {
            assert_rejected(&format!("{HOLDERS}{body}"), profile, &message);
        }
        assert_rejected(
            "import alloc; fn f(a: alloc.Fixed) { let @alloc.Fixed {} = a; }",
            profile,
            &format!("`alloc.Fixed` cannot be destructured; {FIXED}"),
        );
        assert_accepted(
            &format!(
                "{HOLDERS}
                #[move] struct Arena {{ a: alloc.Fixed, id: i32 }}
                fn f(a: &mut alloc.Fixed, h: Holder, w: W<Holder>, r: Arena) {{
                    let Holder {{ block: b, id: _ }} = h;
                    a.free(b);
                    let W {{ value: Holder {{ block: inner, .. }} }} = w;
                    a.free(inner);
                    let Arena {{ a: arena, id: _ }} = r;
                    alloc.finish(arena);
                }}"
            ),
            profile,
        );
    }
    assert_rejected(
        "import alloc; fn f(a: alloc.Heap) { let @alloc.Heap {} = a; }",
        TargetProfile::Hosted,
        &format!("`alloc.Heap` cannot be destructured; {HEAP}"),
    );
}

#[test]
fn unrelated_types_with_the_same_names_stay_ordinary() {
    let main = "import alloc; import other;
        struct Block { len: i64 }
        struct Fixed { top: i64 }
        struct Heap {}
        fn f() -> i64 {
            let mut b = Block { len: 1 };
            b.len += 1;
            let Block { len: n } = b;
            let a = Fixed { top: n };
            let Heap {} = Heap {};
            let o = other.Block { len: a.top };
            let other.Block { len: m } = o;
            return m + o.len;
        }";
    for profile in PROFILES {
        compile_program_with_test_alloc(
            "main.cyt",
            &sources(&[
                ("main.cyt", main),
                ("other.cyt", "pub struct Block { len: i64 }"),
            ]),
            profile,
        )
        .unwrap();
    }
}

#[test]
fn c_returns_and_raw_addresses_cannot_become_blocks() {
    for profile in PROFILES {
        for (source, expected) in [
            (
                "import alloc; extern \"C\" fn get() -> @alloc.Block;",
                "move types cannot be used in external function types at the external C boundary",
            ),
            (
                "import alloc; fn f() { let b: alloc.Block = @4096; }",
                "expected `Block`, found `i32`",
            ),
            (
                "import alloc; extern \"C\" fn get() -> u64;
                 fn f(a: &mut alloc.Fixed) { a.free(@get()); }",
                "expected `Block`, found `u64`",
            ),
            (
                "import alloc; fn f(p: u64) { let b = @p as alloc.Block; }",
                "a conversion from `u64` to `Block` is unsupported",
            ),
            (
                "import alloc; extern \"C\" type Raw; extern \"C\" fn use_raw(p: Raw);
                 fn f(a: &mut alloc.Fixed, p: Raw) { a.free(@p); }",
                "expected `Block`, found `Raw`",
            ),
        ] {
            assert_rejected(source, profile, expected);
        }
        assert_accepted(
            "import alloc; import std; extern \"C\" fn get() -> i64;
             fn f(a: &mut alloc.Fixed) {
                 match (a.alloc(get())) {
                     std.Result::Ok(b) => { a.free(b); },
                     std.Result::Err(_) => {}
                 }
             }",
            profile,
        );
    }
}

#[path = "allocator/ownership.rs"]
mod ownership;

#[path = "allocator/fixed.rs"]
mod fixed;

#[path = "allocator/programs.rs"]
mod programs;

#[path = "allocator/owners.rs"]
mod owners;

#[path = "allocator/profiles.rs"]
mod profiles;

#[path = "allocator/bytes.rs"]
mod bytes;

#[path = "allocator/lifetime.rs"]
mod lifetime;
