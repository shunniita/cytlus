use super::PROFILES;
use super::bindings::compile;
use crate::diagnostic::{Diagnostic, Span};
const STRING: &str = include_str!("../stdlib/string.cyt");
#[test]
fn owned_string_foreach_accepts_places_and_preserves_ownership() {
    let source = "import string; import alloc; struct Holder { text: string.String, other: string.String } fn value(a: &mut alloc.Fixed,s: string.String) { for c in s { let ch: char = c; } string.free(&mut a,s); } fn shared(s: &string.String) { for c in s {} } fn mutable(s: &mut string.String) { for c in s {} string.clear(&mut s); for c in s {} } fn field(h: &mut Holder) { for c in h.text { string.clear(&mut h.other); } string.clear(&mut h.text); } fn main() {}";
    for profile in PROFILES {
        compile(source, STRING, profile).unwrap();
    }
}

fn rejects(body: &str, marked: &str, message: &str) {
    let source = format!("import string; import alloc; import std; {body} fn main() {{}}");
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
fn owned_string_foreach_rejects_temporary_sources() {
    for base in ["make()", "make_holder().text"] {
        rejects(
            &format!(
                "struct Holder {{ text: string.String }} fn make() -> string.String {{ return make(); }} fn make_holder() -> Holder {{ return Holder {{ text: make() }}; }} fn f() {{ for c in @{base} {{}} }}"
            ),
            base,
            "bind the `string.String` to a variable before iterating over it",
        );
    }
}
#[test]
fn owned_string_foreach_protects_body_and_cleanup_on_every_exit() {
    for exit in ["", "continue;", "break;", "return;", "fail()?;"] {
        let result = if exit.contains('?') {
            " -> std.Result<Unit,alloc.Error>"
        } else {
            ""
        };
        let tail = if exit.contains('?') {
            "return std.Result::<Unit,alloc.Error>::Ok(());"
        } else {
            ""
        };
        for action in [
            "string.clear(@&mut s);",
            "string.free(&mut a,@s);",
            "consume(@s);",
            "@s = make();",
            "string.reserve(&mut a,@&mut s,0);",
        ] {
            for deferred in [false, true] {
                let action = if deferred {
                    format!("defer {{ {action} }}")
                } else {
                    action.to_owned()
                };
                let marked = if action.contains("&mut s") {
                    "&mut s"
                } else {
                    "s"
                };
                rejects(
                    &format!(
                        "fn make() -> string.String {{ return make(); }} fn consume(s: string.String) {{}} fn fail() -> std.Result<Unit,alloc.Error> {{ return std.Result::<Unit,alloc.Error>::Err(alloc.Error::OutOfMemory()); }} fn f(a: &mut alloc.Fixed,initial: string.String){result} {{ let mut s = initial; for c in s {{ {action} {exit} }} {tail} }}"
                    ),
                    marked,
                    "cannot change, mutably borrow or move this place while `c` borrows it",
                );
            }
        }
    }
    rejects(
        "struct Holder { text: string.String } fn change(h: &mut Holder) {} fn f(h: &mut Holder) { for c in h.text { change(@&mut h); } }",
        "&mut h",
        "cannot change, mutably borrow or move this place while `c` borrows it",
    );
}
#[test]
fn owned_string_foreach_keeps_use_after_free_and_double_free_rejections() {
    for body in [
        "for c in s {} string.free(&mut a,s); string.free(&mut a,@s);",
        "string.free(&mut a,s); for c in @s {}",
    ] {
        rejects(
            &format!("fn f(a: &mut alloc.Fixed,s: string.String) {{ {body} }}"),
            "s",
            "use of moved value",
        );
    }
}
#[test]
fn owned_string_foreach_outer_cleanup_and_nested_loans_release_in_order() {
    let source = r#"import string; import alloc; import std;
        fn fail() -> std.Result<Unit,alloc.Error> { return std.Result::<Unit,alloc.Error>::Err(alloc.Error::OutOfMemory()); }
        fn f(a: &mut alloc.Fixed,s: string.String,other: &mut string.String) -> std.Result<Unit,alloc.Error> {
            defer string.free(&mut a,s);
            for c in s {
                defer s.len;
                for nested in s { defer s.capacity; if nested == 'x' { continue; } break; }
                if let sub = s[0..0] { defer sub.len; } else {}
                string.clear(&mut other);
                if c == 'a' { continue; }
                if c == 'b' { break; }
                if c == 'c' { return std.Result::<Unit,alloc.Error>::Ok(()); }
                fail()?;
            }
            for c in s {}
            return std.Result::<Unit,alloc.Error>::Ok(());
        } fn main() {}"#;
    for profile in PROFILES {
        compile(source, STRING, profile).unwrap();
    }
}
#[test]
fn owned_string_foreach_helpers_follow_reachability_without_literals() {
    let prefix =
        "import string; import alloc; import std; fn read(s: &string.String) { for c in s {} }";
    for profile in PROFILES {
        let dead = compile(&format!("{prefix} fn main() {{}}"), STRING, profile).unwrap();
        assert!(!dead.contains("cytlus_string_view"));
        let c=compile(&format!("{prefix} fn cytlus_string_view() {{}} fn cytlus_string_value() {{}} #[export] fn run_case(scalar: i32) {{ let mut a = alloc.fixed(1); match (string.create(&mut a,0)) {{ std.Result::Ok(s) => {{ read(&s); string.free(&mut a,s); }}, std.Result::Err(_) => {{}}, }}; alloc.finish(a); cytlus_string_view(); cytlus_string_value(); }}"),STRING,profile).unwrap();
        assert!(c.contains("} cytlus_str;"));
        assert!(c.contains("cytlus_string_view_0(const String *cytlus_string_value_0)"));
        assert!(c.contains("0xC2u"));
        assert_eq!(
            c.lines()
                .filter(|line| line.contains("= cytlus_string_view_0("))
                .count(),
            1
        );
    }
}

#[test]
fn owned_string_foreach_nested_borrow_keeps_the_outer_place_protected() {
    rejects(
        "fn f(s: &mut string.String) { for outer in s { for inner in s { break; } string.clear(@&mut s); } }",
        "&mut s",
        "cannot change, mutably borrow or move this place while `outer` borrows it",
    );
    rejects(
        "fn f(s: &mut string.String) { if let sub = s[0..0] { for c in s { break; } string.clear(@&mut s); } else {} }",
        "&mut s",
        "cannot change, mutably borrow or move this place while `sub` borrows it",
    );
    rejects(
        "fn f(s: &string.String) { for c in s { string.clear(&mut @s); } }",
        "s",
        "cannot create mutable reference to immutable place `s`",
    );
}
