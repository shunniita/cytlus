use cytlus::{CompileInput, TargetProfile, compile, compile_with_profile};

const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];

fn emit(source: &str, profile: TargetProfile) -> String {
    compile_with_profile(
        CompileInput {
            source_name: "char.cyt",
            source,
        },
        profile,
    )
    .unwrap_or_else(|failure| panic!("{source}: {:?}", failure.diagnostics))
}

fn messages(source: &str) -> Vec<String> {
    compile(CompileInput {
        source_name: "char.cyt",
        source,
    })
    .expect_err("the program must not generate C")
    .diagnostics
    .into_iter()
    .map(|diagnostic| diagnostic.message)
    .collect()
}

#[test]
fn char_variables_parameters_and_returns_compile_in_both_profiles() {
    let source = r#"fn id(c: char) -> char { return c; }
        fn main() -> i32 {
            let a: char = 'A';
            let b = id('あ');
            let c: [char; 2] = ['a', '😀'];
            return 0;
        }"#;
    for profile in PROFILES {
        let c = emit(source, profile);
        for expected in [
            "u32 id(u32 c)",
            "const u32 a = 65;",
            "const u32 b = id(12354);",
            "const cytlus_array_char_2 c = { { 97, 128512 } };",
        ] {
            assert!(c.contains(expected), "{profile:?}: missing {expected}\n{c}");
        }
    }
}

#[test]
fn a_char_literal_emits_the_same_c_as_the_u32_literal_of_its_value() {
    let with = |literal: &str, profile| {
        emit(
            &format!("fn main() -> i32 {{ let a = {literal}; let b = a; return 0; }}"),
            profile,
        )
    };
    for profile in PROFILES {
        assert_eq!(with("'A'", profile), with("65u32", profile));
        assert_eq!(with("'\\u{1F600}'", profile), with("128512u32", profile));
        assert_eq!(with("'\\0'", profile), with("0u32", profile));
    }
}

#[test]
fn char_is_a_reserved_type_name_wherever_str_is() {
    for (template, kind) in [
        ("fn NAME() {}", "function"),
        ("const fn NAME() -> i32 { return 1; }", "function"),
        ("struct NAME { x: i32 }", "struct"),
        ("extern \"C\" type NAME;", "opaque type"),
        ("enum NAME { A }", "enum"),
        ("enum E { NAME }", "variant"),
        ("enum E { NAME(i32) }", "variant"),
        ("trait NAME { fn m(); }", "trait"),
        ("trait T { fn NAME(); }", "function"),
        ("struct S {} impl S { fn NAME() {} }", "function"),
        ("fn f(NAME: i32) {}", "parameter"),
        ("const fn g(NAME: i32) -> i32 { return 1; }", "parameter"),
        ("const NAME: i32 = 1;", "constant"),
        ("struct Bad<NAME> {}", "type parameter"),
        ("fn f<NAME>() {}", "type parameter"),
        ("fn f() { let NAME = 1; }", "variable"),
        ("fn f() { let (NAME, b) = (1, 2); }", "variable"),
        ("fn f() { for NAME in [1, 2] {} }", "variable"),
        (
            "fn f() { let g = fn(NAME: i32) -> i32 { return 1; }; }",
            "variable",
        ),
        (
            "enum E { A(i32) } fn f(e: E) -> i32 { return match (e) { E::A(NAME) => 1 }; }",
            "variable",
        ),
    ] {
        for name in ["str", "char"] {
            let source = template.replace("NAME", name);
            let expected = format!("reserved type name `{name}` cannot be used as a {kind} name");
            assert!(
                messages(&source).contains(&expected),
                "{source}: expected {expected}"
            );
        }
    }
}

#[test]
fn a_field_named_char_keeps_its_existing_c_keyword_diagnostic() {
    // 予約型名の検査はfield名に及ばない。`char` が拒否されるのはCのキーワードだからで、`str` とは別の理由。
    assert_eq!(
        messages("struct S { char: i32 }"),
        ["`char` is a C keyword and cannot be used as a field name"]
    );
}
