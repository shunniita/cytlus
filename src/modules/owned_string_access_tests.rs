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
