use super::PROFILES;
use super::bindings::compile;
use crate::diagnostic::{Diagnostic, Span};
const STRING: &str = include_str!("../stdlib/string.cyt");
fn rejects(body: &str, marked: &str, message: &str) {
    let main = format!("import string; import alloc; import std; {body} fn main() {{}}");
    let start = main.find('@').unwrap();
    let main = main.replacen('@', "", 1);
    assert!(main[start..].starts_with(marked));
    for profile in PROFILES {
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
#[test]
fn owned_string_lengths_accept_bound_places_and_references() {
    let main = r#"import string;
        struct Holder<T> { text: T }
        fn value(s: string.String) -> i64 { return s.len + s.capacity; }
        fn shared(s: &string.String) -> i64 { return s.len + s.capacity; }
        fn mutable(s: &mut string.String) -> i64 { return s.len + s.capacity; }
        fn nested(h: &Holder<string.String>) -> i64 { return h.text.len + h.text.capacity; }
        fn main() {}"#;
    for profile in PROFILES {
        compile(main, STRING, profile).unwrap();
    }
}
#[test]
fn owned_string_lengths_reject_temporary_values_and_temporary_fields() {
    for (member, purpose) in [
        ("len", "reading its length"),
        ("capacity", "reading its capacity"),
    ] {
        for (expression, marked) in [
            (format!("make().{member}"), "make()"),
            (format!("make_holder().text.{member}"), "make_holder().text"),
        ] {
            let expression = expression.replacen(marked, &format!("@{marked}"), 1);
            rejects(
                &format!(
                    "struct Holder {{ text: string.String }} fn make() -> string.String {{ let mut a = alloc.fixed(1); match (string.create(&mut a, 0)) {{ std.Result::Ok(s) => {{ return s; }}, std.Result::Err(_) => {{ return make(); }} }}; }} fn make_holder() -> Holder {{ return Holder {{ text: make() }}; }} fn f() {{ {expression}; }}"
                ),
                marked,
                &format!("bind the `string.String` to a variable before {purpose}"),
            );
        }
    }
}
#[test]
fn owned_string_capacity_read_keeps_ownership_checks_active() {
    for member in ["len", "capacity"] {
        for (tail, marked) in [
            ("string.free(&mut a, @s);".to_owned(), "s".to_owned()),
            (format!("@s.{member};"), format!("s.{member}")),
        ] {
            rejects(
                &format!(
                    "fn f(a: &mut alloc.Fixed, s: string.String) {{ s.{member}; string.free(&mut a, s); {tail} }}"
                ),
                &marked,
                "use of moved value",
            );
        }
    }
}

#[test]
fn owned_string_quantities_cannot_be_updated_or_borrowed() {
    for (member, quantity) in [("len", "length"), ("capacity", "capacity")] {
        for base in ["s", "h.text"] {
            for operator in ["=", "+="] {
                let marked = format!("{base}.{member}");
                rejects(
                    &format!(
                        "struct Holder {{ text: string.String }} fn f(s: &mut string.String, h: &mut Holder) {{ @{marked} {operator} 1; }}"
                    ),
                    &marked,
                    &format!(
                        "the {quantity} of a `string.String` cannot be assigned; change it with the string operations"
                    ),
                );
            }
            for access in ["&", "&mut "] {
                rejects(
                    &format!(
                        "struct Holder {{ text: string.String }} fn number(n: {access}i64) {{}} fn f(s: &mut string.String, h: &mut Holder) {{ number(@{access}{base}.{member}); }}"
                    ),
                    "&",
                    &format!(
                        "reference argument requires a place; the {quantity} of a `string.String` is not a place"
                    ),
                );
            }
        }
    }
}

#[test]
fn owned_string_quantity_diagnostics_preserve_source_order() {
    let main =
        "import string; fn f(s: &mut string.String) { s.capacity = 1; s.len += 2; } fn main() {}";
    let capacity = main.find("s.capacity").unwrap();
    let length = main.find("s.len").unwrap();
    for profile in PROFILES {
        assert_eq!(
            compile(main, STRING, profile).unwrap_err(),
            [
                Diagnostic::new(
                    "the capacity of a `string.String` cannot be assigned; change it with the string operations",
                    Span::new(capacity, capacity + 10)
                ),
                Diagnostic::new(
                    "the length of a `string.String` cannot be assigned; change it with the string operations",
                    Span::new(length, length + 5)
                ),
            ]
        );
    }
}

#[test]
fn ordinary_same_name_quantities_still_support_updates_and_references() {
    let main = "import string; struct String { len: i64, capacity: i64 } fn number(n: &mut i64) {} fn shared(n: &i64) {} fn f() { let mut s = String { len: 1, capacity: 2 }; s.len += 1; s.capacity = 3; number(&mut s.capacity); shared(&s.capacity); } fn main() {}";
    for profile in PROFILES {
        compile(main, STRING, profile).unwrap();
    }
}

#[test]
fn owned_string_whole_view_accepts_bound_places_and_preserves_references() {
    let main = r#"import string; import alloc; import std;
        struct Holder { text: string.String }
        fn show(v: strview) -> i64 { return v.len; }
        fn read(s: &string.String) -> i64 { return show(&s); }
        fn mutable(s: &mut string.String) -> i64 { return show(&s); }
        fn field(h: &Holder) -> i64 { return show(&h.text); }
        fn ordinary(s: &string.String) -> i64 { return read(&s); }
        fn append(a: &mut alloc.Fixed, target: &mut string.String, source: &string.String) -> std.Result<Unit, alloc.Error> {
            string.push(&mut a, &mut target, &source)?;
            string.clear(&mut target);
            return std.Result::<Unit, alloc.Error>::Ok(());
        }
        fn main() {}"#;
    for profile in PROFILES {
        compile(main, STRING, profile).unwrap();
    }
}

#[test]
fn owned_string_whole_view_rejections_have_exact_diagnostics() {
    let definitions = "fn show(v: strview) {} fn both(v: strview, u: Unit) {} fn take(v: str) {}";
    for (statement, marked) in [("show(@s);", "s"), ("show(@&mut s);", "&mut s")] {
        rejects(
            &format!("{definitions} fn f(s: &mut string.String) {{ {statement} }}"),
            marked,
            "borrow a `string.String` with `&` for a `strview` parameter",
        );
    }
    for (statement, marked, message) in [
        (
            "string.push(&mut a, &mut s, @&s);",
            "&s",
            "overlapping reference arguments are not allowed when either is mutable",
        ),
        (
            "both(@&s, string.clear(&mut s));",
            "&s",
            "place overlaps a mutable reference call in the same full expression",
        ),
        (
            "both(@&s, string.free(&mut a, s));",
            "&s",
            "reference argument overlaps a move in another argument of the same call",
        ),
        (
            "take(@&s);",
            "&s",
            "reference argument cannot be passed to a value parameter",
        ),
        (
            "show(&s); string.free(&mut a, s); show(&@s);",
            "s",
            "use of moved value",
        ),
        (
            "show(&s); string.free(&mut a, s); string.free(&mut a, @s);",
            "s",
            "use of moved value",
        ),
        ("let moved = keep(s); show(&@s);", "s", "use of moved value"),
    ] {
        rejects(
            &format!(
                "{definitions} fn keep<T>(x: T) -> T {{ return x; }} fn f(a: &mut alloc.Fixed, original: string.String) {{ let mut s = original; {statement} }}"
            ),
            marked,
            message,
        );
    }
}

#[test]
fn owned_string_whole_view_rejects_temporary_and_temporary_field() {
    for place in ["make()", "make_holder().text"] {
        rejects(
            &format!(
                "struct Holder {{ text: string.String }} fn make() -> string.String {{ return make(); }} fn make_holder() -> Holder {{ return Holder {{ text: make() }}; }} fn show(v: strview) {{}} fn f() {{ show(&@{place}); }}"
            ),
            place,
            "bind the `string.String` to a variable before borrowing it",
        );
    }
}

#[test]
fn owned_string_whole_view_rejects_even_empty_self_append() {
    rejects(
        "fn f(a: &mut alloc.Fixed) -> std.Result<Unit, alloc.Error> { let mut s = string.create(&mut a, 0)?; string.push(&mut a, &mut s, @&s)?; return std.Result::<Unit, alloc.Error>::Ok(()); }",
        "&s",
        "overlapping reference arguments are not allowed when either is mutable",
    );
    for (call, message) in [
        (
            "both(@&s, string.clear(&mut s));",
            "place overlaps a mutable reference call in the same full expression",
        ),
        (
            "both(@&s, string.free(&mut a, s));",
            "reference argument overlaps a move in another argument of the same call",
        ),
        (
            "both(@&s, consume(s));",
            "reference argument overlaps a move in another argument of the same call",
        ),
        (
            "result(@&s, string.reserve(&mut a, &mut s, 0));",
            "place overlaps a mutable reference call in the same full expression",
        ),
    ] {
        rejects(
            &format!(
                "fn both(v: strview, u: Unit) {{}} fn result(v: strview, r: std.Result<Unit, alloc.Error>) {{}} fn consume(s: string.String) {{}} fn f(a: &mut alloc.Fixed) -> std.Result<Unit, alloc.Error> {{ let mut s = string.create(&mut a, 0)?; {call} return std.Result::<Unit, alloc.Error>::Ok(()); }}"
            ),
            "&s",
            message,
        );
    }
}

#[test]
fn owned_string_whole_view_keeps_ordinary_reference_diagnostics() {
    for imports in ["", "import string;"] {
        for argument in ["&missing", "&n"] {
            let main = format!(
                "{imports} fn show(v: strview) {{}} fn main() {{ let n: i64 = 1; show({argument}); }}"
            );
            let start = main.rfind('&').unwrap();
            for profile in PROFILES {
                assert_eq!(
                    compile(&main, STRING, profile).unwrap_err(),
                    [Diagnostic::new(
                        "references are only allowed as call arguments",
                        Span::new(start, start + 1)
                    )]
                );
            }
        }
    }
}

#[test]
fn owned_string_whole_view_names_are_reachable_and_collision_free() {
    let prefix = "import string; import alloc; import std; fn show(v: strview) -> i64 { return v.len; } fn unused(s: &string.String) -> i64 { return show(&s); }";
    for profile in PROFILES {
        let dead = compile(&format!("{prefix} fn main() {{}}"), STRING, profile).unwrap();
        assert!(!dead.contains("cytlus_string_view"));
        assert!(!dead.contains("cytlus_string_value"));
        let active = compile(&format!("{prefix} fn cytlus_string_view() -> i64 {{ return 11; }} fn cytlus_string_value() -> i64 {{ return 13; }} fn read(s: &string.String) -> i64 {{ return show(&s); }} #[export] fn run_case() -> i64 {{ let mut a = alloc.fixed(1); match (string.create(&mut a, 0)) {{ std.Result::Ok(s) => {{ let n = read(&s); string.free(&mut a, s); alloc.finish(a); return n + cytlus_string_view() + cytlus_string_value(); }}, std.Result::Err(_) => {{ alloc.finish(a); return 99; }} }}; }}"), STRING, profile).unwrap();
        assert!(
            active.contains("cytlus_string_view_0(const String *cytlus_string_value_0)"),
            "{active}"
        );
        let helper = active
            .find("static cytlus_str cytlus_string_view_0(")
            .unwrap();
        assert!(active[..helper].contains("} String;"));
        assert_eq!(
            active
                .matches("static cytlus_str cytlus_string_view_0(")
                .count(),
            1
        );
        assert!(helper < active.find("static i64 read(").unwrap());
    }
}

#[test]
fn owned_string_whole_view_diagnostics_keep_order_and_call_chain_guidance() {
    let main = "import string; fn show(v: strview) {} fn make() -> string.String { return make(); } fn f(s: &mut string.String) { show(s); show(&mut s); show(make()); } fn main() {}";
    let sites = ["show(s)", "show(&mut s)", "show(make())"];
    let marked = ["s", "&mut s", "make()"];
    let expected: Vec<_> = sites
        .into_iter()
        .zip(marked)
        .map(|(site, marked)| {
            let start = main.find(site).unwrap() + 5;
            Diagnostic::new(
                "borrow a `string.String` with `&` for a `strview` parameter",
                Span::new(start, start + marked.len()),
            )
        })
        .collect();
    for profile in PROFILES {
        assert_eq!(compile(main, STRING, profile).unwrap_err(), expected);
    }
}

#[test]
fn owned_string_whole_view_protects_parent_places_and_allows_disjoint_fields() {
    let declarations = "struct Holder { text: string.String, other: i64 } fn show(v: strview) -> i64 { return v.len; } fn both(v: strview, u: Unit) {} fn number(n: i64, u: Unit) {} fn touch(n: &mut i64) { n += 1; } fn change(h: &mut Holder) { h.other += 1; }";
    for (body, marked, message) in [
        (
            "both(@&h.text, change(&mut h));",
            "&h.text",
            "place overlaps a mutable reference call in the same full expression",
        ),
        (
            "number(show(@&h.text), string.clear(&mut h.text));",
            "&h.text",
            "place overlaps a mutable reference call in the same full expression",
        ),
        (
            "both(@&h.text, consume(h));",
            "&h.text",
            "reference argument overlaps a move in another argument of the same call",
        ),
    ] {
        rejects(
            &format!(
                "{declarations} fn consume(h: Holder) {{}} fn f(original: Holder) {{ let mut h = original; {body} }}"
            ),
            marked,
            message,
        );
    }
    let main = format!(
        "import string; {declarations} fn f(h: &mut Holder) {{ both(&h.text, touch(&mut h.other)); show(&h.text); string.clear(&mut h.text); }} fn main() {{}}"
    );
    for profile in PROFILES {
        compile(&main, STRING, profile).unwrap();
    }
}

#[test]
fn owned_string_index_accepts_all_integer_types_and_bound_places() {
    let mut main =
        String::from("import string; struct Holder { text: string.String } fn main() {} ");
    for ty in ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64"] {
        main.push_str(&format!(
            "fn read_{ty}(s: &string.String, m: &mut string.String, h: &Holder, i: {ty}) -> u8 {{ s[i]; m[i]; return h.text[i]; }}"
        ));
    }
    main.push_str("fn value(s: string.String) -> u8 { return s[0]; }");
    for profile in PROFILES {
        compile(&main, STRING, profile).unwrap();
    }
}

#[test]
fn owned_string_index_rejections_have_exact_diagnostics() {
    for base in ["s", "h.text"] {
        for op in ["=", "+="] {
            rejects(
                &format!(
                    "struct Holder {{ text: string.String }} fn f(s: &mut string.String, h: &mut Holder) {{ @{base}[0] {op} 65; }}"
                ),
                &format!("{base}[0]"),
                "the byte of a `string.String` cannot be assigned; change it with the string operations",
            );
        }
        for access in ["&", "&mut "] {
            rejects(
                &format!(
                    "struct Holder {{ text: string.String }} fn take(x: {access}u8) {{}} fn f(s: &mut string.String, h: &mut Holder) {{ take(@{access}{base}[0]); }}"
                ),
                "&",
                "reference argument requires a place; the byte of a `string.String` is not a place",
            );
        }
        for value in ["-1", "-1i64"] {
            rejects(
                &format!(
                    "struct Holder {{ text: string.String }} fn f(s: &string.String, h: &Holder) {{ {base}[@{value}]; }}"
                ),
                value.trim_matches(['(', ')']),
                "string index `-1` cannot be negative",
            );
        }
        rejects(
            &format!(
                "struct Holder {{ text: string.String }} fn f(s: &string.String, h: &Holder) {{ {base}[@true]; }}"
            ),
            "true",
            "an array index does not accept `bool`",
        );
    }
}

#[test]
fn owned_string_index_rejects_temporary_values_and_temporary_fields() {
    for base in ["make()", "make_holder().text"] {
        rejects(
            &format!(
                "struct Holder {{ text: string.String }} fn make() -> string.String {{ return make(); }} fn make_holder() -> Holder {{ return Holder {{ text: make() }}; }} fn f() {{ @{base}[0]; }}"
            ),
            base,
            "bind the `string.String` to a variable before reading its byte",
        );
    }
}

#[test]
fn owned_string_index_keeps_ownership_checks_active() {
    for (tail, marked) in [("string.free(&mut a, @s);", "s"), ("@s[0];", "s[0]")] {
        rejects(
            &format!(
                "fn f(a: &mut alloc.Fixed, s: string.String) {{ s[0]; string.free(&mut a, s); {tail} }}"
            ),
            marked,
            "use of moved value",
        );
    }
    for (tail, marked) in [("destroy(&mut a, @h);", "h"), ("@h.text[0];", "h.text[0]")] {
        rejects(
            &format!(
                "struct Holder {{ text: string.String }} fn destroy(a: &mut alloc.Fixed, h: Holder) {{ let Holder {{ text: s }} = h; string.free(&mut a, s); }} fn f(a: &mut alloc.Fixed, h: Holder) {{ h.text[0]; destroy(&mut a, h); {tail} }}"
            ),
            marked,
            "use of moved value",
        );
    }
}

#[test]
fn owned_string_index_diagnostics_preserve_order() {
    let main =
        "import string; fn f(s: &mut string.String) { s[-1]; s[0] = 65; s[0] += 1; } fn main() {}";
    let negative = main.find("-1").unwrap();
    let assignment = main.find("s[0] =").unwrap();
    let compound = main.find("s[0] +=").unwrap();
    for profile in PROFILES {
        assert_eq!(
            compile(main, STRING, profile).unwrap_err(),
            [
                Diagnostic::new(
                    "string index `-1` cannot be negative",
                    Span::new(negative, negative + 2)
                ),
                Diagnostic::new(
                    "the byte of a `string.String` cannot be assigned; change it with the string operations",
                    Span::new(assignment, assignment + 4)
                ),
                Diagnostic::new(
                    "the byte of a `string.String` cannot be assigned; change it with the string operations",
                    Span::new(compound, compound + 4)
                ),
            ]
        );
    }
}

#[test]
fn owned_string_index_names_follow_reachability_and_avoid_collisions() {
    let main = r#"import string; import alloc; import std;
        fn cytlus_string_view() {} fn cytlus_string_value() {}
        fn unused(s: &string.String) -> u8 { return s[0]; }
        fn main() {}"#;
    for profile in PROFILES {
        let c = compile(main, STRING, profile).unwrap();
        assert!(!c.contains("// Owned String Support"));
        let main = main.replace("fn main() {}", "fn main() { let mut a = alloc.fixed(1); match (string.create(&mut a, 0)) { std.Result::Ok(s) => { unused(&s); string.free(&mut a, s); }, std.Result::Err(_) => {}, }; alloc.finish(a); cytlus_string_view(); cytlus_string_value(); }");
        let c = compile(&main, STRING, profile).unwrap();
        assert!(c.contains("// Owned String Support"));
        assert!(c.contains("cytlus_string_view_"));
    }
}

#[path = "owned_string_bytes_tests.rs"]
mod bytes;

#[path = "owned_string_substring_tests.rs"]
mod substring;

#[path = "owned_string_comparison_tests.rs"]
mod comparison;
