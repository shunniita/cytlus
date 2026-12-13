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
