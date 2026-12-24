use super::{PROFILES, assert_accepted, errors, sources};
use cytlus::TargetProfile;
use cytlus::modules::{check_program_with_test_alloc, compile_program_with_test_alloc};

/// `@` で挟んだ範囲を指す診断が1件だけ出ることを確かめます。
fn assert_rejected(source: &str, profile: TargetProfile, expected: &str) {
    let parts: Vec<_> = source.split('@').collect();
    assert_eq!(parts.len(), 3, "{source}");
    let start = parts[0].len();
    let failure = compile_program_with_test_alloc(
        "main.cyt",
        &sources(&[("main.cyt", &parts.concat())]),
        profile,
    )
    .expect_err(source);
    let actual: Vec<_> = failure
        .diagnostics
        .iter()
        .map(|d| (d.message.as_str(), d.span.start, d.span.end))
        .collect();
    assert_eq!(
        actual,
        [(expected, start, start + parts[1].len())],
        "{profile:?}: {source}"
    );
}

const CONSTANTS: &str = "const SMALL: u8 = 8; const WIDE: u64 = 4000000000;
    const ZERO: i32 = 0; const LARGE: u64 = 9223372036854775808; const FLAG: bool = true;
    const fn twice(n: u32) -> u32 { return n * 2; }
    ";

#[test]
fn capacities_accept_every_integer_constant_an_array_length_accepts() {
    for profile in PROFILES {
        for capacity in [
            "1",
            "64",
            "3000000000",
            "9223372036854775807",
            "9223372036854775807i64",
            "9223372036854775807u64",
        ] {
            assert_accepted(
                &format!("import alloc; fn f() {{ alloc.finish(alloc.fixed({capacity})); }}"),
                profile,
            );
        }
        for capacity in [
            "SMALL",
            "WIDE",
            "WIDE + 1",
            "twice(32)",
            "twice(16) + 1",
            "SMALL * 2 + 1",
            "if (FLAG) { 4 } else { 8 }",
        ] {
            let array = format!("{CONSTANTS} fn f(x: &[u8; {capacity}]) {{}}");
            assert_accepted(&array, profile);
            assert_accepted(
                &format!(
                    "import alloc; {CONSTANTS} fn f() {{ alloc.finish(alloc.fixed({capacity})); }}"
                ),
                profile,
            );
        }
    }
}

#[test]
fn imported_constants_can_be_capacities() {
    let main = "import alloc; import size;
        #[export] fn f() { alloc.finish(alloc.fixed(size.N)); alloc.finish(alloc.fixed(size.half(size.N))); }";
    let size = "pub const N: u16 = 512; pub const fn half(n: u16) -> u16 { return n / 2; } const HIDDEN: i32 = 1;";
    for profile in PROFILES {
        check_program_with_test_alloc(
            "main.cyt",
            &sources(&[("main.cyt", main), ("size.cyt", size)]),
            profile,
        )
        .unwrap();
        let hidden = "import alloc; import size; fn f() { alloc.fixed(size.HIDDEN); }";
        assert_eq!(
            errors(&[("main.cyt", hidden), ("size.cyt", size)], profile),
            [(
                "name `HIDDEN` is not public in module `size`".to_owned(),
                hidden.find("HIDDEN").unwrap()
            )]
        );
    }
}

#[test]
fn capacities_outside_the_array_length_range_are_rejected_once() {
    const NOT_CONSTANT: &str = "expression is not allowed in a constant context";
    const ZERO: &str = "a fixed allocator cannot have zero capacity";
    const POSITIVE: &str = "fixed allocator capacity must be positive";
    const LIMIT: &str = "fixed allocator capacity cannot exceed i64::MAX";
    const INTEGER: &str = "fixed allocator capacity must be an integer";
    for profile in PROFILES {
        for (capacity, expected) in [
            ("0", ZERO),
            ("0u8", ZERO),
            ("ZERO", ZERO),
            ("-1", POSITIVE),
            ("ZERO - 1", POSITIVE),
            ("9223372036854775808", LIMIT),
            ("9223372036854775808u64", LIMIT),
            ("LARGE", LIMIT),
            ("true", INTEGER),
            ("FLAG", INTEGER),
            ("1.5", NOT_CONSTANT),
            ("[1, 2]", NOT_CONSTANT),
            ("&xs", NOT_CONSTANT),
            ("&mut ys", NOT_CONSTANT),
            ("&ys[0..1]", NOT_CONSTANT),
            ("xs[0]", NOT_CONSTANT),
            ("n as i64", NOT_CONSTANT),
            ("n", "constant expression cannot depend on runtime name `n`"),
            (
                "xs",
                "constant expression cannot depend on runtime name `xs`",
            ),
            ("p", "constant expression cannot depend on runtime name `p`"),
        ] {
            // 利用しない関数と汎用関数でも、具体化の数によらず1件にする。
            for signature in ["f", "f<T>"] {
                let source = format!(
                    "import alloc; {CONSTANTS} extern \"C\" type Raw;
                     fn {signature}(n: i64, xs: &[u8], ys: &mut [u8; 2], p: Raw) {{
                         let mut a = alloc.fixed(@{capacity}@);
                         alloc.finish(a);
                     }}"
                );
                assert_rejected(&source, profile, expected);
            }
        }
        assert_rejected(
            "import alloc; fn g<T>(x: T) { alloc.finish(alloc.fixed(@0@)); }
             fn f() { g(1); g(true); }",
            profile,
            ZERO,
        );
        assert_rejected(
            "import alloc; fn f() { alloc.finish(alloc.fixed(1 / @0@)); }",
            profile,
            "division by zero",
        );
        for source in [
            "fn f() { alloc.finish(alloc.fixed(alloc.@fixed@(0))); }",
            "fn f(x: &[u8; alloc.@fixed@(0)]) {}",
            "const N: i64 = alloc.@fixed@(0);",
            "const fn f() -> i64 { return alloc.@fixed@(0); }",
        ] {
            assert_rejected(
                &format!("import alloc; {source}"),
                profile,
                "undefined const function `fixed`",
            );
        }
    }
}

#[test]
fn runtime_names_hide_constants_in_capacities() {
    for profile in PROFILES {
        for function in [
            "fn f(N: i32) { alloc.finish(alloc.fixed(@N@)); }",
            "fn f<T>(N: T) { alloc.finish(alloc.fixed(@N@)); }",
            "fn f() { let N = 4; alloc.finish(alloc.fixed(@N@)); }",
            "fn f() { for N in 0..4 { alloc.finish(alloc.fixed(@N@)); } }",
            "fn f() { let g = fn(N: i32) -> Unit { alloc.finish(alloc.fixed(@N@)); }; g(1); }",
            "fn f() { let N = 4; defer alloc.finish(alloc.fixed(@N + 1@)); }",
        ] {
            let source = format!("import alloc; const N: i32 = 8; {function}");
            // 診断は式全体ではなく、隠された名前を指す。
            let source = source.replace("@N + 1@", "@N@ + 1");
            assert_rejected(
                &source,
                profile,
                "constant expression cannot depend on runtime name `N`",
            );
        }
        assert_accepted(
            "import alloc; const N: i32 = 8;
             fn f() { if (true) { let N = 4; } alloc.finish(alloc.fixed(N)); let N = 4; }",
            profile,
        );
    }
}

#[test]
fn capacities_are_evaluated_wherever_a_call_can_appear() {
    for profile in PROFILES {
        for body in [
            "defer alloc.finish(alloc.fixed(@C@));",
            "defer { alloc.finish(alloc.fixed(@C@)); }",
            "let g = fn() -> Unit { alloc.finish(alloc.fixed(@C@)); }; g();",
            "match (n) { 0 => { alloc.finish(alloc.fixed(@C@)); }, _ => {} }",
            "if (n == 0) { alloc.finish(alloc.fixed(@C@)); }",
            "let mut i = n; while (i > 0) { alloc.finish(alloc.fixed(@C@)); i -= 1; }",
            "let h = Holder { a: alloc.fixed(@C@), n: next() };",
            "take(next(), alloc.fixed(@C@), next());",
        ] {
            let source = format!(
                "import alloc; const C: u32 = 8; #[move] struct Holder {{ a: alloc.Fixed, n: i32 }}
                 fn next() -> i32 {{ return 1; }}
                 fn take(x: i32, a: alloc.Fixed, y: i32) {{ alloc.finish(a); }}
                 #[export] fn f(n: i32) {{ {body} }}"
            );
            assert_accepted(&source.replace('@', ""), profile);
            assert_rejected(
                &source.replace("@C@", "@0@"),
                profile,
                "a fixed allocator cannot have zero capacity",
            );
        }
    }
}

#[test]
fn fixed_must_be_called_directly() {
    const VALUE: &str = "`fixed` is a function, not a value";
    const CALLBACK: &str =
        "callback argument must name a non-generic top-level `#[callback]` function definition";
    for profile in PROFILES {
        for (source, expected) in [
            ("fn f() { let make = @alloc.fixed@; }", VALUE),
            ("fn f() { let make = @alloc.fixed@; make(8); }", VALUE),
            (
                "fn call(make: fn(i64) -> Unit) { make(8); }
                 fn f() { call(@alloc.fixed@); }",
                VALUE,
            ),
            ("fn id<T>(x: T) {} fn f() { id(@alloc.fixed@); }", VALUE),
            (
                "extern \"C\" fn install(cb: fn(i64) -> Unit); fn f() { install(@alloc.fixed@); }",
                CALLBACK,
            ),
        ] {
            assert_rejected(&format!("import alloc; {source}"), profile, expected);
        }
    }
}

#[test]
fn the_storage_has_no_name_and_the_allocator_is_not_an_array() {
    for profile in PROFILES {
        for (statement, expected) in [
            ("let x = @a@[0];", "indexing does not accept `Fixed`"),
            (
                "read(@&a@);",
                "slice argument requires an array place or slice parameter",
            ),
        ] {
            assert_rejected(
                &format!(
                    "import alloc; fn read(x: &[u8]) {{}}
                     fn f() {{ let a = alloc.fixed(8); {statement} }}"
                ),
                profile,
                expected,
            );
        }
    }
}
