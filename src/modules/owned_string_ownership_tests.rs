use super::PROFILES;
use super::bindings::compile;
use crate::diagnostic::{Diagnostic, Span};

const STRING: &str = include_str!("../stdlib/string.cyt");

fn rejects(body: &str, marked: &str, message: &str) {
    let main = format!("import string; import alloc; import std; {body} fn main() {{}}");
    let start = main.find('@').expect("one diagnostic marker");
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
fn owned_string_moves_through_functions_generics_and_nested_structures() {
    for (body, marked) in [
        (
            "fn keep<T>(s: T) -> T { return s; } fn f(a: &mut alloc.Fixed, s: string.String) { let moved = keep(s); string.free(&mut a, moved); string.free(&mut a, @s); }",
            "s",
        ),
        (
            "fn f(a: &mut alloc.Fixed, s: string.String) { string.free(&mut a, s); string.free(&mut a, @s); }",
            "s",
        ),
        (
            "fn f(a: &mut alloc.Fixed, s: string.String) { let mut owned = s; string.free(&mut a, owned); string.clear(&mut @owned); }",
            "owned",
        ),
        (
            "struct Inner { text: string.String } struct Outer { inner: Inner } fn f(a: &mut alloc.Fixed, x: Outer) { let y = x; let Outer { inner: Inner { text: s } } = y; string.free(&mut a, s); let again = @x; }",
            "x",
        ),
    ] {
        rejects(body, marked, "use of moved value");
    }
}

#[test]
fn owned_string_leaks_are_allowed_and_mutable_references_accept_all_changes() {
    let body = r#"import string; import alloc; import std;
        fn leak(s: string.String) {}
        fn keep<T>(s: T) -> T { return s; }
        fn f(a: &mut alloc.Fixed, s: &mut string.String) -> std.Result<Unit, alloc.Error> {
            string.push(&mut a, &mut s, "a")?;
            string.push_char(&mut a, &mut s, 'b')?;
            string.reserve(&mut a, &mut s, 1)?;
            string.clear(&mut s);
            return std.Result::<Unit, alloc.Error>::Ok(());
        }
        fn create_and_forget(a: &mut alloc.Fixed) -> std.Result<Unit, alloc.Error> {
            let s = string.create(&mut a, 0)?;
            let alias = keep(s);
            return std.Result::<Unit, alloc.Error>::Ok(());
        }
        fn main() {}"#;
    for profile in PROFILES {
        compile(body, STRING, profile).unwrap();
    }
}

#[test]
fn owned_string_changes_require_mutable_places() {
    for call in [
        "string.push(&mut a, &mut @s, \"x\");",
        "string.push_char(&mut a, &mut @s, 'x');",
        "string.reserve(&mut a, &mut @s, 1);",
        "string.clear(&mut @s);",
    ] {
        for parameter in ["s: string.String", "s: &string.String"] {
            rejects(
                &format!("fn f(a: &mut alloc.Fixed, {parameter}) {{ {call} }}"),
                "s",
                "cannot create mutable reference to immutable place `s`",
            );
        }
        rejects(
            &format!(
                "fn f(a: &mut alloc.Fixed, original: string.String) {{ let s = original; {call} }}"
            ),
            "s",
            "cannot create mutable reference to immutable place `s`",
        );
    }
}

#[test]
fn owned_string_and_nested_values_cannot_cross_c_value_boundaries() {
    for ty in ["string.String", "Outer"] {
        let prefix = "struct Inner { text: string.String } struct Outer { inner: Inner }";
        rejects(
            &format!("{prefix} extern \"C\" fn take(s: @{ty});"),
            ty,
            "move types cannot be used in external function types at the external C boundary",
        );
        rejects(
            &format!("{prefix} extern \"C\" fn make() -> @{ty};"),
            ty,
            "move types cannot be used in external function types at the external C boundary",
        );
        rejects(
            &format!("{prefix} #[export] fn take(s: @{ty}) {{}}"),
            ty,
            "move types cannot be used in exported function types at the external C boundary",
        );
        rejects(
            &format!("{prefix} #[export] fn make() -> @{ty} {{ return make(); }}"),
            ty,
            "move types cannot be used in exported function types at the external C boundary",
        );
        rejects(
            &format!("{prefix} fn f(x: @[{ty}; 1]) {{}}"),
            &format!("[{ty}; 1]"),
            "array element types cannot contain move types",
        );
    }
}

#[test]
fn owned_string_does_not_satisfy_copy_eq_or_ord() {
    for bound in ["Copy", "Eq", "Ord"] {
        for ty in ["string.String", "Outer"] {
            rejects(
                &format!(
                    "struct Inner {{ text: string.String }} struct Outer {{ inner: Inner }} fn require<T: {bound}>(s: T) {{}} fn f(s: {ty}) {{ @require(s); }}"
                ),
                "require",
                &format!(
                    "`{}` does not satisfy built-in bound `{bound}`",
                    if ty == "string.String" { "String" } else { ty }
                ),
            );
        }
    }
}

#[test]
fn owned_string_moved_diagnostics_preserve_source_order_and_count() {
    let main = "import string; import alloc; fn first(a: &mut alloc.Fixed, s: string.String) { string.free(&mut a, s); string.free(&mut a, s); } fn second(a: &mut alloc.Fixed, s: string.String) { string.free(&mut a, s); string.free(&mut a, s); } fn main() {}";
    let sites: Vec<_> = main
        .match_indices("string.free(&mut a, s)")
        .skip(1)
        .step_by(2)
        .map(|(start, call)| start + call.len() - 2)
        .collect();
    let expected: Vec<_> = sites
        .into_iter()
        .map(|start| Diagnostic::new("use of moved value", Span::new(start, start + 1)))
        .collect();
    assert_eq!(expected.len(), 2);
    for profile in PROFILES {
        assert_eq!(compile(main, STRING, profile).unwrap_err(), expected);
    }
}
