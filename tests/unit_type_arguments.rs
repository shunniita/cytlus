use cytlus::{CompileInput, compile};

const NON_VALUE: &str = "assignment does not produce a value";

fn rejects(source: &str, expected: &[(&str, &str)]) {
    let diagnostics = compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .unwrap_err()
    .diagnostics;
    assert_eq!(
        diagnostics.len(),
        expected.len(),
        "{source}\n{diagnostics:?}"
    );
    for (diagnostic, &(fragment, message)) in diagnostics.iter().zip(expected) {
        let start = source.rfind(fragment).unwrap();
        assert_eq!(diagnostic.message, message, "{source}");
        assert_eq!(diagnostic.span.start, start, "{source}");
        assert_eq!(diagnostic.span.end, start + fragment.len(), "{source}");
    }
}

#[test]
fn assignments_in_value_positions_highlight_only_the_assignment() {
    for assignment in ["x=1", "x+=1"] {
        for body in [
            "let a = @;",
            "let a = (@);",
            "let a: i32 = @;",
            "-(@);",
            "1 + (@);",
            "y += (@);",
            "wrapping_add(@, 2);",
            "checked_add(1, @);",
            "f(f(f(@)));",
            "for i in (@)..3 {}",
            "for i in 0..(@) {}",
            "take(@);",
            "see(@);",
            "see::<i32>(@);",
            "id(@);",
            "id::<i32>(@);",
            "id::<[i32;1]>([@]);",
        ] {
            let body = body.replace('@', assignment);
            let source = format!(
                "import std;
                 extern \"C\" fn take(cb: fn() -> Unit);
                 fn f(a: i32) -> i32 {{ return a; }}
                 fn see<T>(a: &T) {{}}
                 fn id<T>(a: T) -> T {{ return a; }}
                 fn main() {{ let mut x = 0; let mut y = 0; {body} }}"
            );
            rejects(&source, &[(assignment, NON_VALUE)]);
        }
        rejects(
            &format!("fn g() -> i32 {{ let mut x = 0; return {assignment}; }}"),
            &[(assignment, NON_VALUE)],
        );
    }
}

#[test]
fn propagation_and_match_require_values_even_in_statements() {
    for assignment in ["x=1", "x+=1"] {
        for body in [
            "(@)?;",
            "match (@) { _ => 1 };",
            "(match (true) { true if (@) => 1, _ => 2 });",
            "(if (@) { 1 } else { 2 });",
            "(match (true) { _ => @ })?;",
            "match (match (true) { _ => @ }) { _ => 1 };",
        ] {
            let body = body.replace('@', assignment);
            let source = format!("fn main() {{ let mut x = 0; {body} }}");
            rejects(&source, &[(assignment, NON_VALUE)]);
        }
    }
}

#[test]
fn nested_unit_branches_leave_the_diagnostic_to_the_consumer() {
    let inner = "if true { u() } else { u() }";
    let outer = format!("if true {{ {inner} }} else {{ u() }}");
    rejects(
        &format!("fn u() {{}} fn main() {{ let x = {outer}; }}"),
        &[(&outer, "expected a value, found `Unit`")],
    );
    for input in ["u()", inner, "if true { let n = 1 in u() } else { u() }"] {
        rejects(
            &format!("fn u() {{}} fn main() {{ ({input})?; }}"),
            &[(
                "?",
                "postfix `?` requires a bundled std.Result or std.Option operand",
            )],
        );
        rejects(
            &format!("fn u() {{}} fn main() {{ match ({input}) {{ _ => 0 }}; }}"),
            &[(
                input,
                "`match` scrutinee must be an enum, a struct, a tuple, an array, an integer, `bool`, `str`, `f32`, or `f64`, found `Unit`",
            )],
        );
    }
    rejects(
        "fn u() {} fn main() { let mut x = 0; let a = match (true) { true => match (true) { _ => u() }, false => x=1 }; }",
        &[("x=1", NON_VALUE)],
    );
}

#[test]
fn failed_match_arms_do_not_supply_a_result_type() {
    for binding in ["let a", "let a: i32"] {
        for arms in [
            "true => x=1, false => y+=2",
            "true => match (false) { true => x=1, false => 0 }, false => y+=2",
        ] {
            let source = format!(
                "fn main() {{ let mut x = 0; let mut y = 0; {binding} = match (true) {{ {arms} }}; }}"
            );
            rejects(&source, &[("x=1", NON_VALUE), ("y+=2", NON_VALUE)]);
        }
    }
    rejects(
        "fn u() {} fn main() { let mut x = 0; let a = match (true) { true => u(), false => x=1 }; }",
        &[("x=1", NON_VALUE)],
    );
}

#[test]
fn value_if_branch_assignments_still_fail_at_the_operator() {
    for (branch, operator) in [
        ("x=1", "="),
        ("let n = 1 in x+=n", "+="),
        ("match (true) { _ => x+=1 }", "+="),
    ] {
        let source =
            format!("fn main() {{ let mut x = 0; let a = if true {{ {branch} }} else {{ 0 }}; }}");
        rejects(
            &source,
            &[(
                operator,
                "assignment is not allowed in a value-if branch expression",
            )],
        );
    }
}

#[test]
fn recovery_checks_assignments_inside_invalid_places_and_unknown_types() {
    for assignment in ["x=1", "x+=1"] {
        let missing = ("Missing", "undefined type name `Missing`");
        for (source, error) in [
            (
                "fn main() { let mut x = 0; let a: Missing = (@); }",
                missing,
            ),
            (
                "fn see(a: &Missing) {} fn main() { let mut x = 0; see(&(@)); }",
                missing,
            ),
            (
                "fn see(a: &i32) {} fn main() { let mut x = 0; see(&(@)); }",
                ("&", "reference argument requires a place"),
            ),
            (
                "fn main() { let mut x = 0; match (&mut (@)) { _ => 1 }; }",
                (
                    "&",
                    "mutable reference cannot be used as an observed `match` subject; use `&place`",
                ),
            ),
            (
                "fn main() { let mut x = 0; (@) += 2; }",
                (assignment, "invalid left-hand side of assignment"),
            ),
        ] {
            rejects(
                &source.replace('@', assignment),
                &[error, (assignment, NON_VALUE)],
            );
        }
    }
}

#[test]
fn assignment_failures_preserve_independent_diagnostics() {
    rejects(
        "fn main() { let mut x = 0; let mut y = 0; (x=1)==(y=2); }",
        &[("x=1", NON_VALUE), ("y=2", NON_VALUE)],
    );
    rejects(
        "fn main() { let mut x = 0; let a = (x += true); }",
        &[("true", "`+` does not accept `bool`")],
    );
    rejects(
        "fn pair<T,U>(a:T,b:[U;1]) {} fn main() { let mut x = 0; pair(x=1,[1]); }",
        &[
            (
                "pair",
                "cannot infer type argument `U` of `pair`; write them explicitly as `pair::<...>`",
            ),
            ("x=1", NON_VALUE),
        ],
    );
    for operator in ["=", "+="] {
        rejects(
            &format!("fn main() {{ let a = missing {operator} other; }}"),
            &[
                ("missing", "undefined variable `missing`"),
                ("other", "undefined variable `other`"),
            ],
        );
    }
}

#[test]
fn assignments_are_allowed_in_statements_and_for_clauses() {
    for assignment in ["x=1", "x+=1"] {
        let source = format!(
            "fn main() {{ let mut x = 0; {assignment}; for ({assignment}; false; {assignment}) {{}} }}"
        );
        compile(CompileInput {
            source_name: "main.cyt",
            source: &source,
        })
        .unwrap();
    }
}
