use super::*;

#[test]
fn owned_string_comparison_accepts_places_and_reference_parameters() {
    for operator in ["==", "!=", "<", "<=", ">", ">="] {
        let mut definitions = String::new();
        for (name, parameter, base) in [
            ("value", "s: string.String", "s"),
            ("shared", "s: &string.String", "s"),
            ("mutable", "s: &mut string.String", "s"),
            ("field", "h: &Holder", "h.text"),
            ("mutable_field", "h: &mut Holder", "h.text"),
        ] {
            definitions.push_str(&format!("fn {name}({parameter}, plain: str, view: strview, other: &string.String) {{ {base} {operator} plain; plain {operator} {base}; {base} {operator} view; view {operator} {base}; {base} {operator} other; other {operator} {base}; {base} {operator} {base}; {base}.len; }}"));
        }
        let main = format!(
            "import string; struct Holder {{ text: string.String }} {definitions} fn main() {{}}"
        );
        for profile in PROFILES {
            compile(&main, STRING, profile).unwrap();
        }
    }
}

#[test]
fn owned_string_comparison_rejects_temporaries_without_cascades() {
    for operator in ["==", "!=", "<", "<=", ">", ">="] {
        for place in ["make()", "make_holder().text"] {
            for expression in [
                format!("@{place} {operator} \"a\""),
                format!("\"a\" {operator} @{place}"),
            ] {
                rejects(
                    &format!(
                        "struct Holder {{ text: string.String }} fn make() -> string.String {{ return make(); }} fn make_holder() -> Holder {{ return Holder {{ text: make() }}; }} fn f() {{ {expression}; }}"
                    ),
                    place,
                    "bind the `string.String` to a variable before comparing it",
                );
            }
        }
    }
    let main = "import string; fn make() -> string.String { return make(); } fn f() { make() == make(); } fn main() {}";
    let sites: Vec<_> = main
        .match_indices("make()")
        .skip(2)
        .map(|(at, _)| {
            Diagnostic::new(
                "bind the `string.String` to a variable before comparing it",
                Span::new(at, at + 6),
            )
        })
        .collect();
    for profile in PROFILES {
        assert_eq!(compile(main, STRING, profile).unwrap_err(), sites);
    }
}

#[test]
fn owned_string_comparison_preserves_moves_and_generic_bounds() {
    for operator in ["==", "!=", "<", "<=", ">", ">="] {
        for (statement, marked) in [
            (
                format!("s {operator} \"\"; string.free(&mut a, s); @s {operator} \"\";"),
                "s",
            ),
            (
                format!("s {operator} \"\"; string.free(&mut a, s); \"\" {operator} @s;"),
                "s",
            ),
            (
                format!("s {operator} \"\"; string.free(&mut a, s); string.free(&mut a, @s);"),
                "s",
            ),
        ] {
            rejects(
                &format!("fn f(a: &mut alloc.Fixed, s: string.String) {{ {statement} }}"),
                marked,
                "use of moved value",
            );
        }
    }
    for bound in ["Copy", "Eq", "Ord"] {
        rejects(
            &format!(
                "fn require<T: {bound}>(x: T) {{}} fn f(s: string.String) {{ s == s; @require(s); }}"
            ),
            "require",
            &format!("`String` does not satisfy built-in bound `{bound}`"),
        );
    }
    let main = "import string; fn keep<T>(x: T) -> T { return x; } fn f(s: string.String) { s == s; let moved = keep(s); s == s; } fn main() {}";
    let at = main.rfind("s == s").unwrap();
    let expected =
        [at, at + 5].map(|at| Diagnostic::new("use of moved value", Span::new(at, at + 1)));
    for profile in PROFILES {
        assert_eq!(compile(main, STRING, profile).unwrap_err(), expected);
    }
}

#[test]
fn owned_string_comparison_rejects_mutation_in_the_same_expression() {
    for expression in ["@s == change(&mut s)", "change(&mut s) == @s"] {
        rejects(
            &format!(
                "fn change(s: &mut string.String) -> str {{ return \"\"; }} fn f(s: &mut string.String) {{ {expression}; }}"
            ),
            "s",
            "place overlaps a mutable reference call in the same full expression",
        );
    }
}

#[test]
fn owned_string_comparison_rejects_move_in_the_same_expression() {
    let helpers = "struct Holder { text: string.String } trait Take { fn eat(self: Self, a: &mut alloc.Fixed) -> str; } impl Take for string.String { fn eat(self: Self, a: &mut alloc.Fixed) -> str { string.free(&mut a, self); return \"\"; } } fn eat(a: &mut alloc.Fixed, s: string.String) -> str { string.free(&mut a, s); return \"\"; } fn eat_idx(a: &mut alloc.Fixed, s: string.String) -> i64 { string.free(&mut a, s); return 0; } fn eat_holder(a: &mut alloc.Fixed, h: Holder) -> str { let Holder { text: s } = h; string.free(&mut a, s); return \"\"; }";
    for operator in ["==", "!=", "<", "<=", ">", ">="] {
        for expression in [
            format!("@s {operator} eat(&mut a, s)"),
            format!("eat(&mut a, s) {operator} @s"),
        ] {
            rejects(
                &format!(
                    "{helpers} fn f(a: &mut alloc.Fixed, s: string.String) {{ {expression}; }}"
                ),
                "s",
                "use of moved value",
            );
        }
    }
    for (body, marked) in [
        (
            "fn f(a: &mut alloc.Fixed, h: Holder) { @h.text == eat_holder(&mut a, h); }",
            "h.text",
        ),
        (
            "fn f(a: &mut alloc.Fixed, s: string.String, cond: bool) { @s == if cond { eat(&mut a, s) } else { \"\" }; }",
            "s",
        ),
        (
            "fn f(a: &mut alloc.Fixed, s: string.String, k: i32) { @s == match (k) { 0 => eat(&mut a, s), _ => \"\", }; }",
            "s",
        ),
        (
            "fn f(a: &mut alloc.Fixed, s: string.String) { @s == s.eat(&mut a); }",
            "s",
        ),
        (
            "fn f(a: &mut alloc.Fixed, s: string.String) { let arr: [str; 1] = [\"\"]; @s == arr[eat_idx(&mut a, s)]; }",
            "s",
        ),
        (
            "fn f(a: &mut alloc.Fixed, s: string.String, k: i32) { match (k) { 1 if @s == eat(&mut a, s) => {}, _ => {}, }; }",
            "s",
        ),
        (
            "fn f(a: &mut alloc.Fixed, s: string.String, other: &string.String) { (s == other) && (@s == eat(&mut a, s)); }",
            "s",
        ),
        (
            "fn call(g: fn() -> std.Result<bool, alloc.Error>) {} fn f() { call(fn() -> std.Result<bool, alloc.Error> { let mut a = alloc.fixed(4); let s = string.create(&mut a, 2)?; let eq = @s == eat(&mut a, s); alloc.finish(a); return std.Result::<bool, alloc.Error>::Ok(eq); }); }",
            "s",
        ),
    ] {
        rejects(&format!("{helpers} {body}"), marked, "use of moved value");
    }
    let ok = format!(
        "import string; import alloc; import std; {helpers} fn f(a: &mut alloc.Fixed, s: string.String, other: string.String) -> bool {{ let same = s == s; let eq = s == eat(&mut a, other); string.free(&mut a, s); return same && eq; }} fn main() {{}}"
    );
    for profile in PROFILES {
        compile(&ok, STRING, profile).unwrap();
    }
}

#[test]
fn owned_string_comparison_helpers_follow_reachability_without_literals() {
    for profile in PROFILES {
        let prefix = "import string; import alloc; import std; fn read(s: &string.String) -> bool { return s == s && s <= s; }";
        let dead = compile(&format!("{prefix} fn main() {{}}"), STRING, profile).unwrap();
        assert!(!dead.contains("cytlus_string_view"));
        let active = compile(&format!("{prefix} fn cytlus_string_view() {{}} fn cytlus_string_value() {{}} #[export] fn run_case() -> bool {{ let mut a = alloc.fixed(1); match (string.create(&mut a,0)) {{ std.Result::Ok(s) => {{ let result = read(&s); string.free(&mut a,s); alloc.finish(a); cytlus_string_view(); cytlus_string_value(); return result; }}, std.Result::Err(_) => {{ alloc.finish(a); return false; }}, }}; }}"),STRING,profile).unwrap();
        assert!(active.contains("} cytlus_str;"), "{active}");
        assert!(
            active.contains("cytlus_string_view_0(const String *cytlus_string_value_0)"),
            "{active}"
        );
        assert!(active.contains("cytlus_str_eq("), "{active}");
        assert!(active.contains("cytlus_str_compare("), "{active}");
    }
}
