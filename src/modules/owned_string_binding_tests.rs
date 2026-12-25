use super::*;

const STRING: &str = include_str!("../stdlib/string.cyt");
const INCONSISTENT: &str = "internal error: inconsistent bundled string declarations";

pub(super) fn compile(
    main: &str,
    string: &str,
    profile: TargetProfile,
) -> Result<String, Vec<Diagnostic>> {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", main);
    let (loaded, std) = resolve_with_test_string("main.cyt", &sources, profile, string)
        .map_err(|failure| failure.diagnostics)?;
    crate::compile_loaded(loaded, std, profile, true).map_err(|failure| failure.diagnostics)
}

#[test]
fn external_string_fields_and_construction_are_protected() {
    let cases = [
        (
            "fn f(s: &mut string.String) { s.len = 7; }",
            "s.len",
            "the length of a `string.String` cannot be assigned; change it with the string operations",
        ),
        (
            "fn f(s: &mut string.String) { s.len += 7; }",
            "s.len",
            "the length of a `string.String` cannot be assigned; change it with the string operations",
        ),
        (
            "fn f(s: &string.String) { s.block; }",
            "block",
            "`string.String` does not expose field `block`; use the string operations",
        ),
        (
            "fn f() { string.String { len: 0 }; }",
            "String",
            "`string.String` cannot be constructed directly; use the string operations",
        ),
        (
            "fn f(s: string.String) { let string.String { .. } = s; }",
            "string.String",
            "`string.String` cannot be destructured; use the string operations",
        ),
    ];
    for profile in PROFILES {
        for (body, marked, message) in cases {
            let main = format!("import string; {body} fn main() {{}}");
            let start = main.rfind(marked).unwrap();
            assert_eq!(
                compile(&main, STRING, profile).unwrap_err(),
                [Diagnostic::new(
                    message,
                    Span::new(start, start + marked.len())
                )],
                "{profile:?}: {main}"
            );
        }
    }
}

#[test]
fn malformed_string_declarations_stop_at_import() {
    for profile in PROFILES {
        for string in [
            STRING.replace("#[move] pub struct String", "pub struct String"),
            STRING.replace("len: i64,", "len: i32,"),
            STRING.replace("pub fn clear", "fn clear"),
        ] {
            assert_eq!(
                compile(
                    "import string; fn main() { string.missing(); }",
                    &string,
                    profile
                )
                .unwrap_err(),
                [Diagnostic::new(INCONSISTENT, Span::new(7, 13))]
            );
        }
    }
}

#[test]
fn string_protection_follows_resolved_types_in_every_body() {
    let cases = [
        "fn f(s: string.String) { let alias = s; alias.block; }",
        "struct Box<T> { value: T } fn f(x: &Box<string.String>) { x.value.block; }",
        "fn f(r: std.Result<string.String, i32>) { match (r) { std.Result::Ok(s) => { s.block; }, std.Result::Err(_) => {} }; }",
        "fn f() { let callback = fn() -> Unit { let mut a = alloc.fixed(1); match (string.create(&mut a, 1)) { std.Result::Ok(s) => { s.block; }, std.Result::Err(_) => {} }; }; }",
        "fn f<T>(unused: T, s: &string.String) { s.block; }",
        "fn keep<T>(value: T) -> T { return value; } fn f(s: string.String) { let alias = keep(s); alias.block; }",
    ];
    for profile in PROFILES {
        for body in cases {
            let main = format!("import string; import std; import alloc; {body} fn main() {{}}");
            let start = main.rfind("block").unwrap();
            assert_eq!(
                compile(&main, STRING, profile).unwrap_err(),
                [Diagnostic::new(
                    "`string.String` does not expose field `block`; use the string operations",
                    Span::new(start, start + 5)
                )],
                "{profile:?}: {main}"
            );
        }
    }
}

#[test]
fn string_length_references_and_nested_updates_are_rejected() {
    for profile in PROFILES {
        for base in ["s", "h.value"] {
            for statement in [format!("{base}.len = 1;"), format!("{base}.len += 1;")] {
                let main = format!(
                    "import string; struct Holder<T> {{ value: T }} fn f(s: &mut string.String, h: &mut Holder<string.String>) {{ {statement} }} fn main() {{}}"
                );
                let marked = format!("{base}.len");
                let start = main.rfind(&marked).unwrap();
                assert_eq!(
                    compile(&main, STRING, profile).unwrap_err(),
                    [Diagnostic::new(
                        "the length of a `string.String` cannot be assigned; change it with the string operations",
                        Span::new(start, start + marked.len())
                    )],
                    "{main}"
                );
            }
            for access in ["&", "&mut "] {
                let main = format!(
                    "import string; struct Holder<T> {{ value: T }} fn number(n: {access}i64) {{}} fn f(s: &mut string.String, h: &mut Holder<string.String>) {{ number({access}{base}.len); }} fn main() {{}}"
                );
                let start = main.rfind(&format!("{access}{base}.len")).unwrap();
                assert_eq!(
                    compile(&main, STRING, profile).unwrap_err(),
                    [Diagnostic::new(
                        "reference argument requires a place; the length of a `string.String` is not a place",
                        Span::new(start, start + 1)
                    )],
                    "{main}"
                );
            }
        }
    }
}

#[test]
fn ordinary_same_name_types_and_outer_destructuring_remain_valid() {
    let main = "import string; import alloc;
        struct String { block: i64, len: i64 }
        #[move] struct Holder { text: string.String, id: i64 }
        fn number(n: &mut i64) {}
        fn local() { let mut s = String { block: 1, len: 2 }; s.len += 1; number(&mut s.len); let String { block: b, len: n } = s; }
        fn outer(a: &mut alloc.Fixed, h: Holder) { let Holder { text: s, id: _ } = h; string.free(&mut a, s); }
        fn main() {}";
    for profile in PROFILES {
        compile(main, STRING, profile).unwrap();
    }
}

#[test]
fn test_observation_privileges_stay_inside_bundled_string() {
    let string = format!(
        "{STRING}\npub fn observe(s: &mut String) -> i64 {{ s.len = 0; return s.block.len; }}"
    );
    for profile in PROFILES {
        compile("import string; fn f(s: &mut string.String) -> i64 { return string.observe(&mut s); } fn main() {}", &string, profile).unwrap();
        let main = "import string; fn f(s: &mut string.String) -> i64 { return s.block.len; } fn main() {}";
        let start = main.find("block").unwrap();
        assert_eq!(
            compile(main, &string, profile).unwrap_err(),
            [Diagnostic::new(
                "`string.String` does not expose field `block`; use the string operations",
                Span::new(start, start + 5)
            )]
        );
    }
}

#[test]
fn diagnostic_order_and_count_follow_source_order() {
    let main = "import string; fn first(s: &mut string.String) { s.len = 9; } fn second(s: &string.String) { s.block; } fn main() {}";
    let length = main.find("s.len").unwrap();
    let block = main.find("block").unwrap();
    for profile in PROFILES {
        assert_eq!(
            compile(main, STRING, profile).unwrap_err(),
            [
                Diagnostic::new(
                    "the length of a `string.String` cannot be assigned; change it with the string operations",
                    Span::new(length, length + 5)
                ),
                Diagnostic::new(
                    "`string.String` does not expose field `block`; use the string operations",
                    Span::new(block, block + 5)
                ),
            ]
        );
    }
}
