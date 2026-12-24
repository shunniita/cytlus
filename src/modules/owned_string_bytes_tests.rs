use super::*;

#[test]
fn owned_string_bytes_accept_bound_places_and_references() {
    let main = r#"import string;
        struct Holder { text: string.String }
        fn show(v: &[u8]) -> i64 { return v.len; }
        fn generic<T>(v: &[u8], tag: T) -> T { return tag; }
        fn value(s: string.String) { show(&s.bytes); show(&s.bytes[0..0]); }
        fn shared(s: &string.String) { show(&s.bytes); show(&s.bytes[0..0]); }
        fn mutable(s: &mut string.String) {
            generic(&s.bytes, true); generic(&s.bytes[0..0], 1);
            string.clear(&mut s);
        }
        fn field(h: &Holder) { show(&h.text.bytes); show(&h.text.bytes[0..0]); }
        fn main() {}"#;
    for profile in PROFILES {
        compile(main, STRING, profile).unwrap();
    }
}

#[test]
fn owned_string_bytes_reject_mutation_temporary_values_and_mismatches() {
    for range in ["", "[0..0]"] {
        for function in ["show", "generic"] {
            let tail = if function == "generic" { ", true" } else { "" };
            let argument = format!("&mut s.bytes{range}");
            rejects(
                &format!(
                    "fn show(v: &[u8]) {{}} fn generic<T>(v: &[u8], tag: T) {{}} fn f(s: &mut string.String) {{ {function}(@{argument}{tail}); }}"
                ),
                &argument,
                "the bytes of a `String` cannot be modified",
            );
        }
        for base in ["make()", "make_holder().text"] {
            let argument = format!("&{base}.bytes{range}");
            rejects(
                &format!(
                    "struct Holder {{ text: string.String }} fn make() -> string.String {{ return make(); }} fn make_holder() -> Holder {{ return Holder {{ text: make() }}; }} fn show(v: &[u8]) {{}} fn f() {{ show(@{argument}); }}"
                ),
                &argument,
                "bind the `string.String` to a variable before borrowing its bytes",
            );
        }
        for (parameter, message) in [
            (
                "&mut [u8]",
                "reference argument access does not match the parameter",
            ),
            ("&[i32]", "expected `&[i32]`, found `&[u8]`"),
        ] {
            let argument = format!("&s.bytes{range}");
            rejects(
                &format!(
                    "fn show(v: {parameter}) {{}} fn f(s: &string.String) {{ show(@{argument}); }}"
                ),
                &argument,
                message,
            );
        }
    }
}

#[test]
fn owned_string_bytes_keep_ownership_checks_active() {
    for range in ["", "[0..0]"] {
        for (tail, marked) in [
            ("string.free(&mut a, @s);".to_owned(), "s".to_owned()),
            (format!("show(&@s.bytes{range});"), "s.bytes".to_owned()),
        ] {
            rejects(
                &format!(
                    "fn show(v: &[u8]) {{}} fn f(a: &mut alloc.Fixed, s: string.String) {{ show(&s.bytes{range}); string.free(&mut a, s); {tail} }}"
                ),
                &marked,
                "use of moved value",
            );
        }
    }
}

#[test]
fn owned_string_bytes_reject_call_conflicts_and_allow_disjoint_places() {
    for range in ["", "[0..0]"] {
        for (call, message) in [
            (
                format!("both(@&s.bytes{range}, string.clear(&mut s));"),
                "place overlaps a mutable reference call in the same full expression",
            ),
            (
                format!("both(@&s.bytes{range}, string.free(&mut a, s));"),
                "reference argument overlaps a move in another argument of the same call",
            ),
            (
                format!("pair(&s.bytes{range}, @&mut s);"),
                "overlapping reference arguments are not allowed when either is mutable",
            ),
        ] {
            let marked = if call.starts_with("pair") {
                "&mut s".to_owned()
            } else {
                format!("&s.bytes{range}")
            };
            rejects(
                &format!(
                    "fn both(v: &[u8], u: Unit) {{}} fn pair(v: &[u8], s: &mut string.String) {{}} fn f(a: &mut alloc.Fixed, original: string.String) {{ let mut s = original; {call} }}"
                ),
                &marked,
                message,
            );
        }
        let marked = format!("&h.text.bytes{range}");
        rejects(
            &format!(
                "struct Holder {{ text: string.String, other: i64 }} fn change(h: &mut Holder) {{ h.other += 1; }} fn both(v: &[u8], u: Unit) {{}} fn f(h: &mut Holder) {{ both(@{marked}, change(&mut h)); }}"
            ),
            &marked,
            "place overlaps a mutable reference call in the same full expression",
        );
        let main = format!(
            "import string; struct Holder {{ text: string.String, other: i64 }} fn touch(n: &mut i64) {{ n += 1; }} fn both(v: &[u8], u: Unit) {{}} fn f(h: &mut Holder, other: &mut string.String) {{ both(&h.text.bytes{range}, touch(&mut h.other)); both(&h.text.bytes{range}, string.clear(&mut other)); string.clear(&mut h.text); }} fn main() {{}}"
        );
        for profile in PROFILES {
            compile(&main, STRING, profile).unwrap();
        }
    }
}

#[test]
fn owned_string_bytes_bounds_diagnostics_keep_order_and_count() {
    let main = "import string; fn show(v: &[u8]) {} fn f(s: &string.String) { show(&s.bytes[-1..-2]); show(&s.bytes[0..true]); } fn main() {}";
    let at = |text: &str| {
        let start = main.find(text).unwrap();
        Span::new(start, start + text.len())
    };
    for profile in PROFILES {
        assert_eq!(
            compile(main, STRING, profile).unwrap_err(),
            [
                Diagnostic::new("subslice endpoint `-1` cannot be negative", at("-1")),
                Diagnostic::new("subslice start `-1` exceeds end `-2`", at("..")),
                Diagnostic::new("subslice endpoint `-2` cannot be negative", at("-2")),
                Diagnostic::new("a subslice endpoint does not accept `bool`", at("true")),
            ]
        );
    }
}

#[test]
fn owned_string_bytes_utf8_borrow_accepts_both_forms_and_protects_success() {
    for range in ["", "[0..0]"] {
        let main = format!(
            "import string; fn f(s: &mut string.String) {{ if let v = strview::from_utf8(&s.bytes{range}) {{ v.len; }} else {{ string.clear(&mut s); }} string.clear(&mut s); }} fn main() {{}}"
        );
        for profile in PROFILES {
            compile(&main, STRING, profile).unwrap();
        }
        rejects(
            &format!(
                "fn f(s: &mut string.String) {{ if let v = strview::from_utf8(&s.bytes{range}) {{ string.clear(@&mut s); v.len; }} else {{}} }}"
            ),
            "&mut s",
            "cannot change, mutably borrow or move this place while `v` borrows it",
        );
    }
}

#[test]
fn owned_string_bytes_alone_names_required_types_and_helpers() {
    for range in ["", "[0..0]"] {
        let prefix = format!(
            "import string; import alloc; import std; fn show(v: &[u8]) -> i64 {{ return v.len; }} fn unused(s: &string.String) -> i64 {{ return show(&s.bytes{range}); }}"
        );
        for profile in PROFILES {
            let dead = compile(&format!("{prefix} fn main() {{}}"), STRING, profile).unwrap();
            assert!(!dead.contains("cytlus_string_view"));
            let active = compile(&format!("{prefix} fn cytlus_string_view() -> i64 {{ return 11; }} fn cytlus_string_value() -> i64 {{ return 13; }} #[export] fn run_case() -> i64 {{ let mut a = alloc.fixed(1); match (string.create(&mut a, 0)) {{ std.Result::Ok(s) => {{ let n = unused(&s); string.free(&mut a, s); alloc.finish(a); return n + cytlus_string_view() + cytlus_string_value(); }}, std.Result::Err(_) => {{ alloc.finish(a); return 99; }} }}; }}"), STRING, profile).unwrap();
            assert!(active.contains("} cytlus_str;"), "{active}");
            assert_eq!(
                active
                    .matches("static cytlus_str cytlus_string_view_0(")
                    .count(),
                1,
                "{active}"
            );
            assert!(
                active.contains("const String *cytlus_string_value_0"),
                "{active}"
            );
            if range.is_empty() {
                assert!(active.contains("cytlus_str_bytes("), "{active}");
            }
        }
    }
}

#[test]
fn owned_string_bytes_inference_keeps_conflict_and_temporary_diagnostics() {
    for range in ["", "[0..0]"] {
        for (argument, marked, tail, message) in [
            (
                format!("@&s.bytes{range}"),
                format!("&s.bytes{range}"),
                "string.clear(&mut s)",
                "place overlaps a mutable reference call in the same full expression",
            ),
            (
                format!("@&s.bytes{range}"),
                format!("&s.bytes{range}"),
                "string.free(&mut a, s)",
                "reference argument overlaps a move in another argument of the same call",
            ),
        ] {
            rejects(
                &format!(
                    "fn both<T>(v: &[u8], tag: T) {{}} fn f(a: &mut alloc.Fixed, original: string.String) {{ let mut s = original; both({argument}, {tail}); }}"
                ),
                &marked,
                message,
            );
        }
        for base in ["make()", "make_holder().text"] {
            let argument = format!("&{base}.bytes{range}");
            rejects(
                &format!(
                    "struct Holder {{ text: string.String }} fn make() -> string.String {{ return make(); }} fn make_holder() -> Holder {{ return Holder {{ text: make() }}; }} fn show<T>(v: &[u8], tag: T) {{}} fn f() {{ show(@{argument}, true); }}"
                ),
                &argument,
                "bind the `string.String` to a variable before borrowing its bytes",
            );
        }
    }
    let mut main = "import string; fn show(v: &[u8]) {} fn f(s: &string.String) { ".to_owned();
    let integers = ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64"];
    for start in integers {
        for end in integers {
            main.push_str(&format!("show(&s.bytes[0{start}..0{end}]);"));
        }
    }
    main.push_str("} fn main() {}");
    for profile in PROFILES {
        compile(&main, STRING, profile).unwrap();
    }
}

#[test]
fn owned_string_bytes_do_not_change_user_fields_or_expose_a_value() {
    let main = "import string; struct Packet { bytes: [u8; 2] } fn take(v: &mut [u8]) {} fn f(p: &mut Packet) { take(&mut p.bytes); take(&mut p.bytes[0..2]); } fn main() {}";
    for profile in PROFILES {
        compile(main, STRING, profile).unwrap();
    }
    for statement in ["let value = s.@bytes;", "s.@bytes = 0;"] {
        rejects(
            &format!("fn f(s: &mut string.String) {{ {statement} }}"),
            "bytes",
            "`string.String` does not expose field `bytes`; use the string operations",
        );
    }
}
