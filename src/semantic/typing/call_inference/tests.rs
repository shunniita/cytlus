use super::*;
use crate::lexer::Lexer;
use crate::parser::Parser;
use crate::semantic::generic_types::type_declaration_bodies;
use crate::types::{ParameterPassing, ReferenceAccess};

const CALLEE: FunctionId = FunctionId(0);
const U8: ResolvedType = ResolvedType::Int {
    width: IntWidth::W8,
    signed: false,
};
const I32: ResolvedType = ResolvedType::Int {
    width: IntWidth::W32,
    signed: true,
};
const F64: ResolvedType = ResolvedType::Float(FloatWidth::F64);

fn globals(source: &str) -> ResolvedGlobals {
    let mut parser = Parser::new(Lexer::new(source.into()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    let (_, inputs, diagnostics, _) =
        type_declaration_bodies(&program, None, &Default::default(), Default::default());
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    inputs.globals
}

fn conflict(first: (ResolvedType, usize), second: (ResolvedType, usize)) -> Decision {
    Decision::Conflict {
        first: Binding {
            ty: first.0,
            position: first.1,
        },
        second: Binding {
            ty: second.0,
            position: second.1,
        },
    }
}

#[test]
fn references_bind_the_type_of_the_place_for_both_access_modes() {
    let globals = globals("fn f<T>(x: &T, y: &mut T) {}");
    let params = &globals.signatures[0].params;
    for (param, access) in params
        .iter()
        .zip([ReferenceAccess::Shared, ReferenceAccess::Mutable])
    {
        assert_eq!(param.passing, ParameterPassing::Reference(access));
        let mut inference = Inference::new(CALLEE, &globals);
        assert_eq!(inference.unify(&param.ty, &U8, 1), Outcome::Bound);
        assert_eq!(inference.decide(), [Decision::Inferred(U8)]);
    }
}

#[test]
fn different_array_lengths_still_bind_the_element() {
    let globals = globals("fn f<T>(x: [T; 2]) {} fn g(y: [u8; 3]) {}");
    let mut inference = Inference::new(CALLEE, &globals);
    let parameter = &globals.signatures[0].params[0].ty;
    let argument = &globals.signatures[1].params[0].ty;
    assert_eq!(inference.unify(parameter, argument, 1), Outcome::Bound);
    assert_eq!(inference.decide(), [Decision::Inferred(U8)]);
}

#[test]
fn named_instances_bind_by_declaration_and_argument_order() {
    let globals = globals(
        "struct Box<A> { value: A } enum Option<A> { None, Some(A) }
         struct Pair<A, B> { left: A, right: B }
         fn f<T, U>(x: Pair<Box<U>, Option<T>>, y: T) {}
         fn g(x: Pair<Box<bool>, Option<u8>>) {}",
    );
    let params = &globals.signatures[0].params;
    let mut inference = Inference::new(CALLEE, &globals);
    let argument = &globals.signatures[1].params[0].ty;
    assert_eq!(inference.unify(&params[0].ty, argument, 1), Outcome::Bound);
    assert_eq!(
        inference.literal(&params[1].ty, Literal::Integer, 2),
        Outcome::Literal
    );
    assert_eq!(
        inference.decide(),
        [
            Decision::Inferred(U8),
            Decision::Inferred(ResolvedType::Bool)
        ]
    );
}

#[test]
fn similarly_shaped_instances_of_other_declarations_do_not_bind() {
    let globals = globals(
        "struct Box<A> { value: A } struct Other<A> { value: A }
         enum Option<A> { None, Some(A) }
         fn f<T>(x: Box<T>) {} fn g(x: Other<u8>, y: Option<u8>) {}",
    );
    let parameter = &globals.signatures[0].params[0].ty;
    let mut inference = Inference::new(CALLEE, &globals);
    for argument in &globals.signatures[1].params {
        assert_eq!(
            inference.unify(parameter, &argument.ty, 1),
            Outcome::ShapeMismatch
        );
    }
    assert_eq!(inference.decide(), [Decision::Undetermined]);
}

#[test]
fn repeated_parameter_can_conflict_within_one_argument() {
    let globals = globals(
        "struct Pair<A, B> { left: A, right: B }
         fn f<T>(x: Pair<T, T>) {} fn g(x: Pair<u8, bool>) {}",
    );
    let mut inference = Inference::new(CALLEE, &globals);
    let parameter = &globals.signatures[0].params[0].ty;
    let argument = &globals.signatures[1].params[0].ty;
    assert_eq!(inference.unify(parameter, argument, 1), Outcome::Bound);
    assert_eq!(
        inference.decide(),
        [conflict((U8, 1), (ResolvedType::Bool, 1))]
    );
}

#[test]
fn conflict_keeps_the_first_binding_and_first_disagreement() {
    let globals = globals("fn f<T>(a: T, b: T, c: T, d: T) {}");
    let mut inference = Inference::new(CALLEE, &globals);
    let parameter = &globals.signatures[0].params[0].ty;
    for (i, ty) in [I32, I32, U8, F64].iter().enumerate() {
        assert_eq!(inference.unify(parameter, ty, i + 1), Outcome::Bound);
    }
    assert_eq!(inference.decide(), [conflict((I32, 1), (U8, 3))]);
}

#[test]
fn fixed_part_mismatch_discards_the_whole_argument() {
    let globals = globals(
        "struct Pair<A, B> { left: A, right: B }
         fn f<T>(x: Pair<T, i32>, y: T) {} fn g(x: Pair<u8, bool>) {}",
    );
    let params = &globals.signatures[0].params;
    let argument = &globals.signatures[1].params[0].ty;
    let mut inference = Inference::new(CALLEE, &globals);
    assert_eq!(
        inference.unify(&params[0].ty, argument, 1),
        Outcome::ShapeMismatch
    );
    assert_eq!(
        inference.literal(&params[1].ty, Literal::Integer, 2),
        Outcome::Literal
    );
    assert_eq!(inference.decide(), [Decision::Inferred(I32)]);
}

#[test]
fn a_fixed_array_part_must_match_without_disturbing_prior_bindings() {
    let globals = globals(
        "struct Pair<A, B> { left: A, right: B }
         fn f<T>(x: Pair<T, [i32; 2]>, y: Pair<T, [i32; 2]>) {}
         fn g(x: Pair<u8, [i32; 2]>, y: Pair<bool, [i32; 3]>) {}",
    );
    let params = &globals.signatures[0].params;
    let args = &globals.signatures[1].params;
    let mut inference = Inference::new(CALLEE, &globals);
    assert_eq!(
        inference.unify(&params[0].ty, &args[0].ty, 1),
        Outcome::Bound
    );
    assert_eq!(
        inference.unify(&params[1].ty, &args[1].ty, 2),
        Outcome::ShapeMismatch
    );
    assert_eq!(inference.decide(), [Decision::Inferred(U8)]);
}

#[test]
fn literals_only_bind_bare_callee_parameters() {
    let globals = globals(
        "enum Option<A> { None, Some(A) }
         fn f<T>(x: Option<T>) {} fn g<T>(x: T) {}",
    );
    let mut inference = Inference::new(CALLEE, &globals);
    for signature in &globals.signatures {
        assert_eq!(
            inference.literal(&signature.params[0].ty, Literal::Integer, 1),
            Outcome::ShapeMismatch
        );
    }
    assert_eq!(inference.decide(), [Decision::Undetermined]);
}

#[test]
fn literal_defaults_and_conflicts_follow_occurrence_order() {
    use Literal::{Float, Integer};
    let globals = globals("fn f<T>(x: T, y: T) {}");
    let parameter = &globals.signatures[0].params[0].ty;
    for (a, b, expected) in [
        (Integer, Integer, Decision::Inferred(I32)),
        (Float, Float, Decision::Inferred(F64)),
        (Integer, Float, conflict((I32, 1), (F64, 2))),
        (Float, Integer, conflict((F64, 1), (I32, 2))),
    ] {
        let mut inference = Inference::new(CALLEE, &globals);
        assert_eq!(inference.literal(parameter, a, 1), Outcome::Literal);
        assert_eq!(inference.literal(parameter, b, 2), Outcome::Literal);
        assert_eq!(inference.decide(), [expected]);
    }
}

#[test]
fn known_type_overrides_even_mixed_literals() {
    let globals = globals("fn f<T>(a: T, b: T, c: T) {}");
    let parameter = &globals.signatures[0].params[0].ty;
    let mut inference = Inference::new(CALLEE, &globals);
    inference.literal(parameter, Literal::Integer, 1);
    inference.literal(parameter, Literal::Float, 2);
    inference.unify(parameter, &U8, 3);
    assert_eq!(inference.decide(), [Decision::Inferred(U8)]);
}

#[test]
fn caller_parameter_is_a_known_type_even_in_a_recursive_call() {
    let globals = globals("fn first<T>(x: T, y: T) {} fn outer<T>(x: T) {}");
    let parameter = &globals.signatures[0].params[0].ty;
    for signature in &globals.signatures {
        let argument = &signature.params[0].ty;
        let mut inference = Inference::new(CALLEE, &globals);
        assert_eq!(inference.unify(parameter, argument, 1), Outcome::Bound);
        inference.literal(parameter, Literal::Integer, 2);
        assert_eq!(inference.decide(), [Decision::Inferred(argument.clone())]);
    }
}

fn diagnostics(source: &str) -> Vec<crate::diagnostic::Diagnostic> {
    use crate::modules::{InMemoryModuleSource, load_program};

    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    sources.add_file(
        "support.cyt",
        "pub fn first<T>(a: T, b: T) -> T { return a; }",
    );
    let loaded = load_program("main.cyt", &sources).unwrap();
    crate::semantic::generic_types::check_function_bodies(&loaded.program, None)
        .1
        .into_iter()
        .map(|error| error.diagnostic)
        .collect()
}

fn rejects(source: &str, expected: &[(&str, &str)]) {
    let expected: Vec<_> = expected
        .iter()
        .map(|&(fragment, message)| {
            let start = source.rfind(fragment).unwrap();
            crate::diagnostic::Diagnostic::new(message, Span::new(start, start + fragment.len()))
        })
        .collect();
    assert_eq!(diagnostics(source), expected, "{source}");
}

const FIRST: &str = "fn first<T>(a: T, b: T) -> T { return a; }";
const ID: &str = "fn id<T>(x: T) -> T { return x; }";
const PAIR: &str = "struct Pair<A, B> { left: A, right: B }";

#[test]
fn conflicts_point_to_the_later_argument() {
    for (args, later, a, b) in [
        ("1u8, 2i32", "2i32", "u8", "i32"),
        ("id(1), 2u8", "2u8", "i32", "u8"),
        ("1, 1.5", "1.5", "i32", "f64"),
        ("-(1 + 2), 1u8", "1u8", "i32", "u8"),
    ] {
        rejects(
            &format!("{FIRST} {ID} fn g() {{ first({args}); }}"),
            &[(
                later,
                &format!(
                    "conflicting types for type parameter `T` of `first`: `{a}` from argument 1, `{b}` from argument 2"
                ),
            )],
        );
    }
    rejects(
        &format!("{PAIR} fn f<T>(a: Pair<T, T>) {{}} fn g(x: Pair<u8, bool>) {{ f(x); }}"),
        &[(
            "x",
            "conflicting types for type parameter `T` of `f`: `u8` from argument 1, `bool` from argument 1",
        )],
    );
}

#[test]
fn undetermined_parameters_are_listed_once_in_declaration_order() {
    rejects(
        "fn pair<T, U>(a: [T; 2], b: [U; 2]) {} fn g() { pair([1, 2], [3, 4]); }",
        &[(
            "pair",
            "cannot infer type arguments `T`, `U` of `pair`; write them explicitly as `pair::<...>`",
        )],
    );
    rejects(
        "fn pair<T, U>(a: T) {} fn g() { pair(true); }",
        &[(
            "pair",
            "cannot infer type argument `U` of `pair`; write them explicitly as `pair::<...>`",
        )],
    );
}

#[test]
fn each_conflicting_parameter_is_reported_even_at_the_same_span() {
    rejects(
        &format!(
            "{PAIR} fn f<T, U>(a: T, b: U, c: Pair<T, U>) {{}} fn g(p: Pair<bool, u8>) {{ f(1u8, true, p); }}"
        ),
        &[
            (
                "p",
                "conflicting types for type parameter `T` of `f`: `u8` from argument 1, `bool` from argument 3",
            ),
            (
                "p",
                "conflicting types for type parameter `U` of `f`: `bool` from argument 2, `u8` from argument 3",
            ),
        ],
    );
}

const REFERENCE: &str =
    "reference parameter requires an explicit reference argument with matching access";
const UNDEFINED: &str = "undefined variable `undefined`";
const CALLABLE: &str = "callable bindings are only allowed as callees or matching call arguments";
const COVERAGE: &str = "non-exhaustive `match`: `false` is not covered";
const CB: &str = "let cb = fn(x: i32) -> i32 { return x; };";
const SEE: &str = "fn see<T>(x: &T) {}";
const BAD: &str = "fn bad<T: Add>(x: T) -> T { return x; }";
const BOUND: &str = "`bool` does not satisfy built-in bound `Add`";
const C_INT: &str = "C integer type `c_int` can only be used at the C boundary and in local variables; convert with `as`";

fn same_as_explicit(source: &str, name: &str, types: &str, messages: &[&str]) {
    let start = source.rfind(&format!("{name}(")).unwrap();
    let insertion = start + name.len();
    let syntax = format!("::<{types}>");
    let mut explicit = source.to_owned();
    explicit.insert_str(insertion, &syntax);
    let mut expected = diagnostics(&explicit);
    assert_eq!(
        expected
            .iter()
            .map(|d| d.message.as_str())
            .collect::<Vec<_>>(),
        messages,
        "{explicit}: {expected:?}"
    );
    for error in &mut expected {
        let span = &mut error.span;
        if span.start >= insertion + syntax.len() {
            span.start -= syntax.len();
            span.end -= syntax.len();
        } else if span.start >= insertion {
            assert!(span.end <= insertion + syntax.len());
            *span = Span::new(start, insertion);
        } else if span.end > insertion {
            assert!(span.end >= insertion + syntax.len());
            span.end -= syntax.len();
        }
    }
    assert_eq!(diagnostics(source), expected, "{source}");
}

#[test]
fn shape_mismatches_suppress_only_parameters_with_no_other_occurrences() {
    rejects(
        "import std; fn g(x: i32, y: i32) { std.swap(x, y); }",
        &[("x", REFERENCE), ("y", REFERENCE)],
    );
    rejects(
        "fn f<T>(a: &T, b: [T; 2]) {} fn g(x: i32) { f(x, [1, 2]); }",
        &[
            (
                "f",
                "cannot infer type argument `T` of `f`; write them explicitly as `f::<...>`",
            ),
            ("x", REFERENCE),
        ],
    );
    rejects(
        &format!("{PAIR} fn f<T>(a: Pair<T, i32>) {{}} fn g(p: Pair<u8, bool>) {{ f(p); }}"),
        &[("p", "expected `Pair<T, i32>`, found `Pair<u8, bool>`")],
    );
    rejects(
        &format!("{PAIR} fn f<T, U>(a: Pair<[T; 2], U>, b: T) {{}} fn g() {{ f(1, true); }}"),
        &[("1", "expected `Pair<[bool; 2], U>`, found `i32`")],
    );
}

#[test]
fn unit_calls_bind_value_parameters_but_do_not_supply_references() {
    same_as_explicit(
        "fn f<T>(a: T) {} fn u() {} fn g() { f(u()); }",
        "f",
        "Unit",
        &[],
    );
    rejects(
        "fn f<T>(a: T) {} fn u() {} fn g() { f::<i32>(u()); }",
        &[("u()", "expected `i32`, found `Unit`")],
    );
    rejects(
        "fn f<T>(a: &T, b: [T; 2]) {} fn u() {} fn g() { f(u(), [1, 2]); }",
        &[
            (
                "f",
                "cannot infer type argument `T` of `f`; write them explicitly as `f::<...>`",
            ),
            ("u()", REFERENCE),
        ],
    );
    rejects(
        "fn f<T>(a: &T, b: [T; 2]) {} fn u() {} fn g() { f::<i32>(u(), [1, 2]); }",
        &[("u()", REFERENCE)],
    );
    rejects(
        &format!("{SEE} fn u() {{}} fn g() {{ see(u()); }}"),
        &[("u()", REFERENCE)],
    );
}

#[test]
fn non_values_and_uncertain_arguments_suppress_undetermined_parameters() {
    same_as_explicit(
        "fn f<T>(a: T) {} fn g() { f(undefined); }",
        "f",
        "i32",
        &[UNDEFINED],
    );
    same_as_explicit(
        &format!("{SEE} fn g() {{ see(undefined); }}"),
        "see",
        "i32",
        &[UNDEFINED],
    );
    same_as_explicit(
        &format!("{SEE} fn g() {{ see([1, 2]); }}"),
        "see",
        "[i32; 2]",
        &[REFERENCE],
    );
    for (arg, error) in [("cb", CALLABLE), ("undefined", UNDEFINED)] {
        same_as_explicit(
            &format!("fn f<T>(a: &T, b: [T; 2]) {{}} fn g() {{ {CB} f({arg}, [1, 2]); }}"),
            "f",
            "i32",
            &[error],
        );
    }
    same_as_explicit(
        "fn f<T>(a: &T) {} fn g() { f(fn(x: i32) -> i32 { return x; }); }",
        "f",
        "i32",
        &[
            "function literals are only allowed in immutable let bindings or matching call arguments",
        ],
    );
}

#[test]
fn coverage_errors_and_concrete_arguments_keep_their_own_diagnostics() {
    same_as_explicit(
        &format!("{FIRST} fn g() {{ first(match (true) {{ true => 1 }}, 2u8); }}"),
        "first",
        "u8",
        &[COVERAGE],
    );
    same_as_explicit(
        &format!("{SEE} fn g() {{ see(match (true) {{ true => 1 }}); }}"),
        "see",
        "i32",
        &[REFERENCE, COVERAGE],
    );
    same_as_explicit(
        "fn f<T>(a: T, b: u8) {} fn g() { f(undefined, true); }",
        "f",
        "i32",
        &[UNDEFINED, "expected `u8`, found `bool`"],
    );
    same_as_explicit(
        &format!("fn f<T>(a: T, b: T, c: T) {{}} fn g() {{ {CB} f(cb, 256, 1u8); }}"),
        "f",
        "u8",
        &[CALLABLE, "`256` does not fit in `u8`"],
    );
}

#[test]
fn arity_errors_leave_inner_calls_independent() {
    same_as_explicit(
        "import support; fn g() { support.first(1); }",
        "first",
        "i32",
        &["`first` takes 2 argument(s) but 1 were supplied"],
    );
    rejects(
        &format!("{BAD} fn f<T>(x: T) {{}} fn g() {{ f(1, bad::<bool>(true)); }}"),
        &[
            ("f", "`f` takes 1 argument(s) but 2 were supplied"),
            ("bad::<bool>(true)", BOUND),
        ],
    );
    rejects(
        "fn pair<T, U>(a: T, b: U) {} fn g() { pair::<i32>(1, true); }",
        &[("<i32>", "expected 2 type argument(s), found 1")],
    );
}

#[test]
fn independent_inner_errors_do_not_cascade() {
    for (inner, error) in [
        ("id::<c_int>(1)", C_INT),
        ("id::<i32>(true)", "expected `i32`, found `bool`"),
    ] {
        same_as_explicit(
            &format!("{ID} fn row<T>(xs: [T; 1]) {{}} fn g() {{ row([{inner}]); }}"),
            "row",
            "i32",
            &[error],
        );
    }
    same_as_explicit(
        &format!(
            "{FIRST} {ID} fn g() {{ first(if id::<c_int>(1) {{ true }} else {{ false }}, 2u8); }}"
        ),
        "first",
        "u8",
        &[
            C_INT,
            "expected `u8`, found `bool`",
            "expected `u8`, found `bool`",
        ],
    );
    same_as_explicit(
        &format!("{FIRST} {ID} fn g() {{ first(if id::<c_int>(1) {{ 1 }} else {{ 2 }}, 2u8); }}"),
        "first",
        "u8",
        &[C_INT],
    );
    same_as_explicit(
        &format!(
            "{FIRST} {ID} fn g() {{ first(if id::<c_int>(1) {{ 1i32 }} else {{ 2 }}, 2u8); }}"
        ),
        "first",
        "u8",
        &[C_INT, "expected `u8`, found `i32`"],
    );
    same_as_explicit(
        &format!("{FIRST} {BAD} fn g() {{ first(bad::<bool>(true), 1); }}"),
        "first",
        "i32",
        &[BOUND],
    );
}

#[test]
fn passing_mismatches_and_byte_borrows_keep_explicit_priority() {
    for (passing, message) in [
        ("&", "a slice parameter cannot be used as a value"),
        (
            "&mut ",
            "a slice parameter can only be borrowed as a slice argument",
        ),
    ] {
        same_as_explicit(
            &format!(
                "fn see<T>(x: {passing}T) {{}} fn g(xs: {passing}[u8]) {{ see({passing}xs); }}"
            ),
            "see",
            "u8",
            &[message],
        );
    }
    for (arg, message) in [
        ("&mut s.bytes", "the bytes of a `str` cannot be modified"),
        (
            "&\"hi\".bytes",
            "bind the `str` to a variable before borrowing its bytes",
        ),
        (
            "&mut s",
            "reference argument access does not match the parameter",
        ),
    ] {
        same_as_explicit(
            &format!("{SEE} fn g(s: str) {{ see({arg}); }}"),
            "see",
            "str",
            &[message],
        );
    }
    rejects(
        &format!("{ID} fn g(s: str) {{ id(&s.bytes); }}"),
        &[("&s.bytes", "expected `T`, found `&[u8]`")],
    );
    for arg in ["&x", "&undef.bytes"] {
        same_as_explicit(
            &format!("{ID} fn g(x: i32) {{ id({arg}); }}"),
            "id",
            "i32",
            &["reference argument cannot be passed to a value parameter"],
        );
    }
}

#[test]
fn suppression_tracks_each_parameter_and_the_bytes_base_separately() {
    rejects(
        "fn pair<T, U>(a: T, b: [U; 1]) {} fn g() { pair(undefined, [1]); }",
        &[
            (
                "pair",
                "cannot infer type argument `U` of `pair`; write them explicitly as `pair::<...>`",
            ),
            ("undefined", UNDEFINED),
        ],
    );
    let bytes = r#"&(if id::<c_int>(1) { "a" } else { "b" }).bytes"#;
    same_as_explicit(
        &format!("{ID} fn f<T>(a: &T, b: [T; 2]) {{}} fn g() {{ f({bytes}, [1, 2]); }}"),
        "f",
        "i32",
        &[
            "bind the `str` to a variable before borrowing its bytes",
            C_INT,
        ],
    );
}

#[test]
fn uncertain_arguments_preserve_determined_types_in_byte_borrow_diagnostics() {
    same_as_explicit(
        "struct Box<A> { x: A } fn f<T>(a: T, b: [T; 1], c: Box<T>) {}
         fn g(x: [u8; 1], s: str) { f(undefined, x, &s.bytes); }",
        "f",
        "u8",
        &[UNDEFINED, "expected `Box<u8>`, found `&[u8]`"],
    );
    rejects(
        &format!(
            "{PAIR} fn f<T, U>(a: Pair<[T; 2], U>, b: T) {{}} fn g(s: str) {{ f(&s.bytes, true); }}"
        ),
        &[("&s.bytes", "expected `Pair<[bool; 2], U>`, found `&[u8]`")],
    );
}

#[test]
fn uncertain_branches_do_not_compare_defaulted_tuple_elements() {
    rejects(
        &format!(
            "{FIRST} {ID} fn g(t: (u8, u8)) {{
                first(if id::<c_int>(1) {{ (1, 2) }} else {{ (3, 4) }}, t);
            }}"
        ),
        &[("c_int", C_INT)],
    );
    rejects(
        &format!(
            "{FIRST} {ID} fn g(t: (bool, (f32, u8)), fixed: (bool, (f64, i32))) {{
                first(if id::<c_int>(1) {{ (true, (1.5, 2)) }} else {{ fixed }}, t);
            }}"
        ),
        &[
            ("c_int", C_INT),
            (
                "fixed",
                "expected `(bool, (f32, u8))`, found `(bool, (f64, i32))`",
            ),
        ],
    );
}

#[test]
fn determined_parameters_supply_the_same_argument_context_as_explicit_calls() {
    same_as_explicit(
        "fn see<T>(a: &[T; 2], b: T) {} fn g() { see([1, 300], 1u8); }",
        "see",
        "u8",
        &["`300` does not fit in `u8`"],
    );
    same_as_explicit(
        &format!(
            "{PAIR} fn f<T>(a: Pair<T, i32>, b: T) {{}} fn g(p: Pair<u8, bool>) {{ f(p, true); }}"
        ),
        "f",
        "bool",
        &["expected `Pair<bool, i32>`, found `Pair<u8, bool>`"],
    );
    same_as_explicit(
        "fn f<T>(a: T, b: T, c: T) {} fn g(s: str) { f(undefined, &s.bytes, 1u8); }",
        "f",
        "u8",
        &[UNDEFINED, "expected `u8`, found `&[u8]`"],
    );
}
