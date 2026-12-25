use super::*;

#[test]
fn owned_string_substring_accepts_places_and_releases_both_branches() {
    let main = r#"import string; import alloc; import std;
        struct Holder { text: string.String, other: i64 }
        fn value(s: string.String) { if let sub = s[0..0] { sub.len; } else {} }
        fn shared(s: &string.String) { if let sub = s[0..0] { sub.len; } else {} }
        fn mutable(s: &mut string.String) { if let sub = s[0..0] { sub.len; } else { string.clear(&mut s); } string.clear(&mut s); }
        fn field(a: &mut alloc.Fixed, h: &mut Holder, other: &mut string.String) {
            if let sub = h.text[0..0] { h.other += 1; string.clear(&mut other); string.push(&mut a, &mut other, sub); defer sub.len; } else { string.clear(&mut h.text); }
            if let again = h.text[0..0] { again.len; } else {}
            string.clear(&mut h.text);
        }
        fn main() {}"#;
    for profile in PROFILES {
        compile(main, STRING, profile).unwrap();
    }
}

#[test]
fn owned_string_substring_rejects_temporary_bases() {
    for base in ["make()", "make_holder().text"] {
        rejects(
            &format!(
                "struct Holder {{ text: string.String }} fn make() -> string.String {{ return make(); }} fn make_holder() -> Holder {{ return Holder {{ text: make() }}; }} fn f() {{ if let sub = @{base}[0..0] {{}} else {{}} }}"
            ),
            base,
            "bind the `string.String` to a variable before borrowing a substring",
        );
    }
}

#[test]
fn owned_string_substring_protects_success_and_cleanup() {
    for statement in [
        "string.clear(@&mut s);",
        "defer string.clear(@&mut s);",
        "string.reserve(&mut a, @&mut s, 0);",
        "string.push(&mut a, @&mut s, sub);",
        "string.free(&mut a, @s);",
        "consume(@s);",
        "@s = make();",
    ] {
        let marked = if statement.contains("&mut s") {
            "&mut s"
        } else {
            "s"
        };
        rejects(
            &format!(
                "fn consume(s: string.String) {{}} fn make() -> string.String {{ return make(); }} fn f(a: &mut alloc.Fixed, original: string.String) {{ let mut s = original; if let sub = s[0..0] {{ {statement} }} else {{}} }}"
            ),
            marked,
            "cannot change, mutably borrow or move this place while `sub` borrows it",
        );
    }
    rejects(
        "struct Holder { text: string.String } fn change(h: &mut Holder) {} fn f(h: &mut Holder) { if let sub = h.text[0..0] { change(@&mut h); } else {} }",
        "&mut h",
        "cannot change, mutably borrow or move this place while `sub` borrows it",
    );
}

#[test]
fn owned_string_substring_keeps_move_checks() {
    rejects(
        "fn f(a: &mut alloc.Fixed, s: string.String) { if let sub = s[0..0] {} else {} string.free(&mut a, s); string.free(&mut a, @s); }",
        "s",
        "use of moved value",
    );
    rejects(
        "fn f(a: &mut alloc.Fixed, s: string.String) { string.free(&mut a, s); if let sub = @s[0..0] {} else {} }",
        "s",
        "use of moved value",
    );
}

#[test]
fn owned_string_substring_endpoint_diagnostics_preserve_order() {
    let main = "import string; fn f(s: &string.String) { if let sub = s[true..false] {} else {} } fn main() {}";
    let expected: Vec<_> = ["true", "false"]
        .into_iter()
        .map(|text| {
            let at = main.find(text).unwrap();
            Diagnostic::new(
                "expected `i64`, found `bool`",
                Span::new(at, at + text.len()),
            )
        })
        .collect();
    for profile in PROFILES {
        assert_eq!(compile(main, STRING, profile).unwrap_err(), expected);
    }
}

#[test]
fn owned_string_substring_cannot_escape_or_become_str() {
    for statement in [
        "let saved = @sub;",
        "let saved: str = @sub;",
        "return @sub;",
        "let saved = @sub as str;",
    ] {
        rejects(
            &format!(
                "fn f(s: &string.String) -> str {{ if let sub = s[0..0] {{ {statement} }} else {{}} return \"\"; }}"
            ),
            "sub",
            "a borrowed string cannot be stored or used as a value",
        );
    }
}

#[test]
fn owned_string_substring_header_protects_base_during_endpoints() {
    for ty in ["str", "string.String"] {
        for range in ["change(&mut s)..0", "0..change(&mut s)"] {
            rejects(
                &format!(
                    "fn change(s: &mut {ty}) -> i64 {{ return 0; }} fn f(s: &mut {ty}) {{ if let sub = @s[{range}] {{}} else {{}} }}"
                ),
                "s",
                "place overlaps a mutable reference call in the same full expression",
            );
        }
    }
}

#[test]
fn owned_string_substring_names_follow_reachability_without_str_literals() {
    let prefix = "import string; import alloc; import std; fn read(s: &string.String) -> i64 { if let sub = s[0..0] { return sub.len; } else { return 99; } }";
    for profile in PROFILES {
        let dead = compile(&format!("{prefix} fn main() {{}}"), STRING, profile).unwrap();
        assert!(!dead.contains("cytlus_string_view"));
        let active=compile(&format!("{prefix} fn cytlus_string_view() -> i64 {{ return 11; }} fn cytlus_string_value() -> i64 {{ return 13; }} #[export] fn run_case() -> i64 {{ let mut a = alloc.fixed(1); match (string.create(&mut a, 0)) {{ std.Result::Ok(s) => {{ let n = read(&s); string.free(&mut a, s); alloc.finish(a); return n + cytlus_string_view() + cytlus_string_value(); }}, std.Result::Err(_) => {{ return 99; }}, }}; }}"),STRING,profile).unwrap();
        assert!(active.contains("} cytlus_str;"), "{active}");
        assert!(
            active.contains("cytlus_string_view_0(const String *cytlus_string_value_0)"),
            "{active}"
        );
        assert!(active.contains("cytlus_str_sub("), "{active}");
        assert_eq!(
            active
                .lines()
                .filter(|line| line
                    .contains("const cytlus_str cytlus_sub_input = cytlus_string_view_0("))
                .count(),
            1
        );
    }
}
