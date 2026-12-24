use super::PROFILES;
use super::bindings::compile;
use crate::diagnostic::{Diagnostic, Span};

const STRING: &str = include_str!("../stdlib/string.cyt");
const PREFIX: &str = "import string; import alloc; import std; struct Holder { text: string.String, other: string.String, count: i64 } fn make() -> string.String { return make(); } fn consume(s: string.String) {} fn consume_holder(h: Holder) {} fn free_holder(a: &mut alloc.Fixed, h: Holder) { let Holder { text: s, other: t, .. } = h; string.free(&mut a, s); string.free(&mut a, t); } fn text(v: strview) {} fn bytes(v: &[u8]) {}";

fn accepts(body: &str) {
    let source = format!("{PREFIX} {body} fn main() {{}}");
    for profile in PROFILES {
        compile(&source, STRING, profile)
            .unwrap_or_else(|diagnostics| panic!("{profile:?}: {source}\n{diagnostics:?}"));
    }
}

fn rejects(body: &str, marked: &str, message: &str) {
    let source = format!("{PREFIX} {body} fn main() {{}}");
    let at = source.find('@').unwrap();
    let source = source.replacen('@', "", 1);
    assert!(source[at..].starts_with(marked));
    for profile in PROFILES {
        assert_eq!(
            compile(&source, STRING, profile).unwrap_err(),
            [Diagnostic::new(message, Span::new(at, at + marked.len()))],
            "{profile:?}: {source}"
        );
    }
}

#[test]
fn owned_string_protection_isolated_reads_keep_move_checks() {
    for read in [
        "s.len;",
        "s.capacity;",
        "s[0];",
        "text(&s);",
        "bytes(&s.bytes);",
        "bytes(&s.bytes[0..0]);",
        "if let sub = s[0..0] {} else {}",
        "for c in s {}",
        "s == \"abc\";",
    ] {
        for tail in ["string.free(&mut a, @s);", "consume(@s);"] {
            rejects(
                &format!(
                    "fn f(a: &mut alloc.Fixed, s: string.String) {{ {read} string.free(&mut a, s); {tail} }}"
                ),
                "s",
                "use of moved value",
            );
        }
    }
}

#[test]
fn owned_string_protection_scoped_loans_reject_each_action_and_parent() {
    for (open, close, name) in [
        ("if let sub = BASE[0..0] {", "} else {}", "sub"),
        ("if let sub = BASE[0..1] {", "} else {}", "sub"),
        ("for c in BASE {", "}", "c"),
    ] {
        for (setup, base, owner) in [
            ("let mut alias = initial;", "alias", "alias"),
            (
                "let mut h = Holder { text: initial, other: make(), count: 0 };",
                "h.text",
                "h",
            ),
        ] {
            let actions = [
                (
                    format!("string.push(&mut a, @&mut {base}, \"\");"),
                    format!("&mut {base}"),
                ),
                (
                    format!("string.reserve(&mut a, @&mut {base}, 0);"),
                    format!("&mut {base}"),
                ),
                (
                    format!("string.clear(@&mut {base});"),
                    format!("&mut {base}"),
                ),
                (
                    if owner == "h" {
                        "free_holder(&mut a, @h);".to_owned()
                    } else {
                        format!("string.free(&mut a, @{base});")
                    },
                    owner.to_owned(),
                ),
                (
                    format!(
                        "{}(@{owner});",
                        if owner == "h" {
                            "consume_holder"
                        } else {
                            "consume"
                        }
                    ),
                    owner.to_owned(),
                ),
                (
                    format!(
                        "@{owner} = {};",
                        if owner == "h" {
                            "Holder { text: make(), other: make(), count: 0 }"
                        } else {
                            "make()"
                        }
                    ),
                    owner.to_owned(),
                ),
            ];
            for (action, marked) in actions {
                for deferred in [false, true] {
                    let action = if deferred {
                        format!("defer {{ {action} }}")
                    } else {
                        action.clone()
                    };
                    let open = open.replace("BASE", base);
                    rejects(
                        &format!(
                            "fn f(a: &mut alloc.Fixed, initial: string.String) {{ {setup} {open} {action} {close} }}"
                        ),
                        &marked,
                        &format!(
                            "cannot change, mutably borrow or move this place while `{name}` borrows it"
                        ),
                    );
                }
            }
        }
    }
}

#[test]
fn owned_string_protection_call_loans_reject_each_change_and_move() {
    for (ty, argument) in [
        ("strview", "&BASE"),
        ("&[u8]", "&BASE.bytes"),
        ("&[u8]", "&BASE.bytes[0..0]"),
        ("&[u8]", "&BASE.bytes[0..1]"),
    ] {
        for (setup, base, owner) in [
            ("let mut alias = initial;", "alias", "alias"),
            (
                "let mut h = Holder { text: initial, other: make(), count: 0 };",
                "h.text",
                "h",
            ),
        ] {
            let argument = argument.replace("BASE", base);
            for action in [
                format!("string.push(&mut a, &mut {base}, \"\")"),
                format!("string.reserve(&mut a, &mut {base}, 0)"),
                format!("string.clear(&mut {base})"),
            ] {
                rejects(
                    &format!(
                        "fn both<T>(v: {ty}, result: T) {{}} fn f(a: &mut alloc.Fixed, initial: string.String) {{ {setup} both(@{argument}, {action}); }}"
                    ),
                    &argument,
                    "place overlaps a mutable reference call in the same full expression",
                );
            }
            for action in [
                if owner == "h" {
                    "free_holder(&mut a, h)".to_owned()
                } else {
                    format!("string.free(&mut a, {base})")
                },
                format!(
                    "{}({owner})",
                    if owner == "h" {
                        "consume_holder"
                    } else {
                        "consume"
                    }
                ),
            ] {
                rejects(
                    &format!(
                        "fn both(v: {ty}, result: Unit) {{}} fn f(a: &mut alloc.Fixed, initial: string.String) {{ {setup} both(@{argument}, {action}); }}"
                    ),
                    &argument,
                    "reference argument overlaps a move in another argument of the same call",
                );
            }
            if owner == "h" {
                rejects(
                    &format!(
                        "fn update(h: &mut Holder) {{ h.count += 1; }} fn both(v: {ty}, result: Unit) {{}} fn f(initial: string.String) {{ {setup} both(@{argument}, update(&mut h)); }}"
                    ),
                    &argument,
                    "place overlaps a mutable reference call in the same full expression",
                );
            }
        }
    }
}

#[test]
fn owned_string_protection_disjoint_places_and_released_loans_accept_changes() {
    accepts(
        r#"
        fn f(a: &mut alloc.Fixed, initial: string.String) {
            let mut h = Holder { text: initial, other: make(), count: 0 };
            if let sub = h.text[0..0] {
                string.push(&mut a, &mut h.other, sub);
                string.reserve(&mut a, &mut h.other, 0);
                string.clear(&mut h.other);
                h.count += 1;
                defer sub.len;
            } else {
                string.clear(&mut h.text);
                string.reserve(&mut a, &mut h.text, 0);
                string.push(&mut a, &mut h.text, "");
            }
            for c in h.text {
                string.push(&mut a, &mut h.other, "");
                string.reserve(&mut a, &mut h.other, 0);
                string.clear(&mut h.other);
                h.count += 1;
                defer h.text.len;
            }
            text(&h.text); bytes(&h.text.bytes); bytes(&h.text.bytes[0..0]);
            string.clear(&mut h.text);
            string.reserve(&mut a, &mut h.text, 0);
            string.push(&mut a, &mut h.text, "");
            if let again = h.text[0..0] { text(again); } else {}
            let Holder { text: s, other: other, .. } = h;
            string.free(&mut a, s); string.free(&mut a, other);
        }
        fn call<T>(v: strview, result: T) {}
        fn call_bytes<T>(v: &[u8], result: T) {}
        fn distinct(a: &mut alloc.Fixed, h: &mut Holder) {
            call(&h.text, string.push(&mut a, &mut h.other, ""));
            call(&h.text, string.reserve(&mut a, &mut h.other, 0));
            call(&h.text, string.clear(&mut h.other));
            call_bytes(&h.text.bytes, string.clear(&mut h.other));
            call_bytes(&h.text.bytes[0..0], string.reserve(&mut a, &mut h.other, 0));
        }
    "#,
    );
}

#[test]
fn owned_string_protection_evaluated_values_and_cleanup_release_ownership() {
    accepts(
        r#"
        fn boolean(value: bool, done: Unit) {}
        fn byte(value: u8, done: Unit) {}
        fn number(value: i64, done: Unit) {}
        fn comparison(a: &mut alloc.Fixed, s: string.String) { boolean(s == "abc", string.free(&mut a, s)); }
        fn index(a: &mut alloc.Fixed, s: string.String) { byte(s[0], string.free(&mut a, s)); }
        fn length(a: &mut alloc.Fixed, s: string.String) { number(s.len, string.free(&mut a, s)); }
        fn capacity(a: &mut alloc.Fixed, s: string.String) { number(s.capacity, string.free(&mut a, s)); }
        fn cleanup(a: &mut alloc.Fixed, original: string.String) {
            let mut s = original;
            defer string.free(&mut a, s);
            for c in s { defer s.len; if c == 'x' { return; } }
            if let sub = s[0..0] { defer sub.len; } else {}
            text(&s); bytes(&s.bytes); string.clear(&mut s);
        }
    "#,
    );
    rejects(
        "fn f(a: &mut alloc.Fixed, initial: string.String) { let mut s = initial; string.push(&mut a, &mut s, @&s); }",
        "&s",
        "overlapping reference arguments are not allowed when either is mutable",
    );
}

#[test]
fn owned_string_protection_overwrite_helper_and_borrow_diagnostics_are_independent() {
    // Replacing a move value through a reference is itself forbidden. Keep that
    // diagnostic separate from the call's borrow conflict, including its order.
    for (ty, argument) in [
        ("strview", "&BASE"),
        ("&[u8]", "&BASE.bytes"),
        ("&[u8]", "&BASE.bytes[0..0]"),
    ] {
        for (place_type, setup, base, owner) in [
            (
                "string.String",
                "let mut alias = initial;",
                "alias",
                "alias",
            ),
            (
                "Holder",
                "let mut h = Holder { text: initial, other: make(), count: 0 };",
                "h.text",
                "h",
            ),
        ] {
            let argument = argument.replace("BASE", base);
            let source = format!(
                "{PREFIX} fn overwrite(target: &mut {place_type}, next: {place_type}) {{ target = next; }} fn both(v: {ty}, done: Unit) {{}} fn next() -> {place_type} {{ return next(); }} fn f(initial: string.String) {{ {setup} both({argument}, overwrite(&mut {owner}, next())); }} fn main() {{}}"
            );
            let target = source.find("target = next").unwrap();
            let borrow = source.find(&format!("both({argument},")).unwrap() + 5;
            for profile in PROFILES {
                assert_eq!(
                    compile(&source, STRING, profile).unwrap_err(),
                    [
                        Diagnostic::new(
                            "cannot replace a move value through a reference parameter",
                            Span::new(target, target + 6)
                        ),
                        Diagnostic::new(
                            "place overlaps a mutable reference call in the same full expression",
                            Span::new(borrow, borrow + argument.len())
                        ),
                    ],
                    "{profile:?}: {source}"
                );
            }
        }
    }
}

#[test]
fn owned_string_protection_all_actions_are_allowed_after_borrows_end() {
    for read in [
        "text(&alias);",
        "bytes(&alias.bytes);",
        "bytes(&alias.bytes[0..0]);",
        "if let sub = alias[0..0] { defer sub.len; } else {}",
        "if let sub = alias[0..1] { defer sub.len; } else {}",
        "for c in alias { defer alias.len; }",
    ] {
        for action in [
            "string.push(&mut a, &mut alias, \"\");",
            "string.reserve(&mut a, &mut alias, 0);",
            "string.clear(&mut alias);",
            "string.free(&mut a, alias);",
            "consume(alias);",
            "alias = make();",
        ] {
            accepts(&format!(
                "fn f(a: &mut alloc.Fixed, initial: string.String) {{ let mut alias = initial; {read} {action} }}"
            ));
        }
    }
    for action in [
        "string.push(&mut a, &mut alias, \"\");",
        "string.reserve(&mut a, &mut alias, 0);",
        "string.clear(&mut alias);",
        "string.free(&mut a, alias);",
        "consume(alias);",
        "alias = make();",
    ] {
        accepts(&format!(
            "fn f(a: &mut alloc.Fixed, initial: string.String) {{ let mut alias = initial; if let sub = alias[0..0] {{ sub.len; }} else {{ {action} }} }}"
        ));
    }
}

#[test]
fn owned_string_protection_reference_aliases_preserve_the_same_place() {
    for base in ["alias", "h.text"] {
        let parameter = if base == "alias" {
            "alias: &mut string.String"
        } else {
            "h: &mut Holder"
        };
        for (header, closer, name) in [
            (format!("if let sub = {base}[0..0] {{"), "} else {}", "sub"),
            (format!("for c in {base} {{"), "}", "c"),
        ] {
            for action in [
                format!("string.push(&mut a, @&mut {base}, \"\");"),
                format!("string.reserve(&mut a, @&mut {base}, 0);"),
                format!("string.clear(@&mut {base});"),
            ] {
                rejects(
                    &format!(
                        "fn f(a: &mut alloc.Fixed, {parameter}) {{ {header} {action} {closer} }}"
                    ),
                    &format!("&mut {base}"),
                    &format!(
                        "cannot change, mutably borrow or move this place while `{name}` borrows it"
                    ),
                );
            }
        }
        accepts(&format!(
            "fn f(a: &mut alloc.Fixed, {parameter}) {{ text(&{base}); bytes(&{base}.bytes); if let sub = {base}[0..0] {{ defer sub.len; }} else {{ string.clear(&mut {base}); }} for c in {base} {{ defer {base}.len; }} string.push(&mut a, &mut {base}, \"\"); string.reserve(&mut a, &mut {base}, 0); string.clear(&mut {base}); }}"
        ));
    }
}

#[test]
fn owned_string_protection_parent_operations_resume_after_each_borrow() {
    for read in [
        "text(&h.text);",
        "bytes(&h.text.bytes);",
        "bytes(&h.text.bytes[0..0]);",
        "if let sub = h.text[0..0] { defer sub.len; } else {}",
        "for c in h.text { defer h.text.len; }",
    ] {
        for action in [
            "string.push(&mut a, &mut h.text, \"\");",
            "string.reserve(&mut a, &mut h.text, 0);",
            "string.clear(&mut h.text);",
            "free_holder(&mut a, h);",
            "consume_holder(h);",
            "h = Holder { text: make(), other: make(), count: 0 };",
        ] {
            accepts(&format!(
                "fn f(a: &mut alloc.Fixed, initial: Holder) {{ let mut h = initial; {read} {action} }}"
            ));
        }
    }
}

#[test]
fn owned_string_protection_call_reference_aliases_and_disjoint_operations() {
    for (ty, argument) in [
        ("strview", "&BASE"),
        ("&[u8]", "&BASE.bytes"),
        ("&[u8]", "&BASE.bytes[0..0]"),
    ] {
        for base in ["alias", "h.text"] {
            let parameter = if base == "alias" {
                "alias: &mut string.String"
            } else {
                "h: &mut Holder"
            };
            let argument = argument.replace("BASE", base);
            for action in [
                format!("string.push(&mut a, &mut {base}, \"\")"),
                format!("string.reserve(&mut a, &mut {base}, 0)"),
                format!("string.clear(&mut {base})"),
            ] {
                rejects(
                    &format!(
                        "fn both<T>(v: {ty}, result: T) {{}} fn f(a: &mut alloc.Fixed, {parameter}) {{ both(@{argument}, {action}); }}"
                    ),
                    &argument,
                    "place overlaps a mutable reference call in the same full expression",
                );
            }
        }
        let argument = argument.replace("BASE", "h.text");
        for action in [
            "string.push(&mut a, &mut h.other, \"\")",
            "string.reserve(&mut a, &mut h.other, 0)",
            "string.clear(&mut h.other)",
            "string.free(&mut a, separate)",
            "consume(separate)",
        ] {
            accepts(&format!(
                "fn both<T>(v: {ty}, result: T) {{}} fn f(a: &mut alloc.Fixed, h: &mut Holder, separate: string.String) {{ both({argument}, {action}); }}"
            ));
        }
    }
}
