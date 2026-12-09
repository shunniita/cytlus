use super::*;
use crate::types::{BindingIdentity, BodyId, BodyOwner};

fn inspect(source: &str) -> BodyInspection {
    inspect_bodies_for_test(source)
}

fn clean(source: &str) -> BodyInspection {
    let result = inspect(source);
    assert!(
        result.diagnostics.is_empty(),
        "{source}: {:?}",
        result.diagnostics
    );
    result
}

fn at(source: &str, text: &str) -> Span {
    let start = source.rfind(text).unwrap();
    Span::new(start, start + text.len())
}

fn rejects(source: &str, text: &str, message: &str) {
    let result = inspect(source);
    assert!(
        result
            .diagnostics
            .iter()
            .any(|error| error.message == message && error.span == at(source, text)),
        "{source}: {:?}",
        result.diagnostics
    );
}

#[test]
fn expected_types_reach_both_branches_and_binding_body() {
    let source = "fn take(n: u8) {} fn main() -> u8 { let mut n: u8 = if true { let x = 1 in 2 } else { 3 }; take(if false { 4 } else { 5 }); n = if true { 7 } else { 8 }; let xs: [u8; 1] = [if true { 9 } else { n }]; let pair: (u8, bool) = (if true { n } else { n }, true); return if true { n } else { 6 }; }";
    let result = clean(source);
    let u8_ty = ResolvedType::Int {
        width: IntWidth::W8,
        signed: false,
    };
    for literal in ["2", "3", "4", "5", "6", "7", "8", "9"] {
        let start = source.find(&format!(" {literal} ")).unwrap() + 1;
        assert_eq!(
            result
                .literals
                .type_at(Span::new(start, start + literal.len())),
            Some(&u8_ty),
            "{literal}"
        );
    }
    let declaration = source.find("x = 1").unwrap();
    assert_eq!(
        result
            .declarations
            .type_at(Span::new(declaration, declaration + 1)),
        Some(&ResolvedType::Int {
            width: IntWidth::W32,
            signed: true
        })
    );
}

#[test]
fn inferred_branches_and_initializer_do_not_take_each_others_types() {
    rejects(
        "fn main() { let x = if true { 1u8 } else { 2 }; }",
        "2",
        "expected `u8`, found `i32`",
    );
    rejects(
        "fn main() -> u8 { return if true { let x = 1 in x } else { 2 }; }",
        "let x = 1 in x",
        "expected `u8`, found `i32`",
    );
    rejects(
        "fn main() { let x = if 1 { 2 } else { 3 }; }",
        "1",
        "expected `bool`, found `i32`",
    );
    rejects(
        "fn main() { let x = if true { 1 } else { missing }; }",
        "missing",
        "undefined variable `missing`",
    );
}

#[test]
fn unit_and_existing_value_position_limits_are_preserved() {
    clean("fn log() {} fn main() { (if true { log() } else { log() }); }");
    rejects(
        "fn log() {} fn main() { let x = if true { log() } else { log() }; }",
        "if true { log() } else { log() }",
        "expected a value, found `Unit`",
    );
    rejects(
        "fn log() {} fn main() { let x = if true { let y = log() in 1 } else { 2 }; }",
        "log()",
        "expected a value, found `Unit`",
    );
    rejects(
        "fn main(xs: &[i32]) { let n = if true { let y = xs in 1 } else { 2 }; }",
        "xs",
        "a slice parameter cannot be used as a value",
    );
    rejects(
        "fn main() { let x = if true { fn() -> i32 { return 1; } } else { fn() -> i32 { return 2; } }; }",
        "fn() -> i32 { return 2; }",
        "function literals are only allowed in immutable let bindings or matching call arguments",
    );
    rejects(
        "fn main() { let x = if true { let f = fn() -> i32 { return 1; } in f } else { 2 }; }",
        "f",
        "callable bindings are only allowed as callees or matching call arguments",
    );
}

#[test]
fn aggregate_branches_use_existing_context_rules() {
    let source =
        "fn main() { let xs: [u8; 2] = if true { let n = 1u8 in [n, 2] } else { [3, 4] }; }";
    let analyzed = clean(source);
    for literal in ["[n, 2]", "[3, 4]"] {
        let plan = analyzed.array_literal_values.plan_at(at(source, literal));
        assert!(plan.is_some(), "missing array value at {literal}");
    }
    for source in [
        "fn main() { let xs: [u8; 2] = if true { [1, 2] } else { [3, 4] }; }",
        "fn main() { let pair: (u8, bool) = if true { (1, true) } else { (2, false) }; }",
        "struct Box { n: i32 } fn main() { let b = if true { Box { n: 1 } } else { Box { n: 2 } }; }",
        "enum Choice { A(i32), B } fn main() { let x = if true { Choice::A(1) } else { Choice::B() }; }",
        "#[move] struct Resource { n: i32 } fn main(x: Resource, y: Resource) { let z = if true { x } else { y }; }",
    ] {
        clean(source);
    }
    rejects(
        "fn main() { let xs = if true { [1, 2] } else { [3, 4] }; }",
        "[3, 4]",
        "an array literal without a type annotation is unsupported",
    );
    rejects(
        "fn main() { let xs: [u8; 2] = if true { [1, 2] } else { [3] }; }",
        "[3]",
        "expected 2 elements, found 1",
    );
}

#[test]
fn lexical_binding_begins_after_initializer_and_ends_with_body() {
    let source = "fn main() { let x = 7; let result = if true { let x = x + 1 in let y = x in y } else { x }; x; }";
    let result = clean(source);
    let outer = at(source, "x = 7").start;
    let local = at(source, "x = x + 1").start;
    for (usage, declaration) in [
        (at(source, "x + 1").start, outer),
        (at(source, "x in y").start, local),
        (at(source, "x }; x;").start, outer),
        (at(source, "x;").start, outer),
    ] {
        assert_eq!(
            result
                .references
                .recorded_declaration(Span::new(usage, usage + 1)),
            Some(Span::new(declaration, declaration + 1))
        );
    }
    rejects(
        "fn main() { let n = if true { let x = x in 1 } else { 0 }; }",
        "x",
        "undefined variable `x`",
    );
    rejects(
        "fn main() { let n = if true { let x = 1 in x } else { x }; }",
        "x",
        "undefined variable `x`",
    );
    rejects(
        "fn main() { let n = if true { let x = 1 in x } else { 0 }; x; }",
        "x",
        "undefined variable `x`",
    );
    rejects(
        "fn change(x: &mut i32) -> i32 { return 1; } fn main() { let n = if true { let x = 1 in change(&mut x) } else { 0 }; }",
        "x",
        "cannot create mutable reference to immutable place `x`",
    );
    rejects(
        "struct Point {} fn main() { let n = if true { let Point = 1 in 2 } else { 0 }; }",
        "Point",
        "variable name `Point` conflicts with struct name `Point`",
    );
}

#[test]
fn local_bindings_keep_earlier_defer_name_restrictions() {
    let source = "fn log(x: i32) {} fn main(yes: bool) -> i32 { let x = 3; defer log(x); return if yes { let x = 9 in x } else { 0 }; }";
    let result = inspect(source);
    let declaration = at(source, "x = 9").start;
    assert!(
        result.diagnostics.iter().any(|error| error.message
            == "`x` is used by an earlier `defer` in this block and cannot be declared again"
            && error.span == Span::new(declaration, declaration + 1)),
        "{:?}",
        result.diagnostics
    );
    let source = "import std; fn log(x: i32) {} fn run(yes: bool) -> std.Result<i32, i32> { let x = 3; errdefer log(x); return if yes { let x = 9 in std.Result::<i32, i32>::Ok(x) } else { std.Result::<i32, i32>::Err(0) }; } fn main() {}";
    let mut modules = crate::modules::InMemoryModuleSource::new();
    modules.add_file("main.cyt", source);
    let failure = crate::compile_program("main.cyt", &modules, crate::TargetProfile::Freestanding)
        .unwrap_err();
    assert_eq!(failure.diagnostics.len(), 1, "{:?}", failure.diagnostics);
    assert_eq!(
        failure.diagnostics[0].message,
        "`x` is used by an earlier `errdefer` in this block and cannot be declared again"
    );
    let declaration = at(source, "x = 9").start;
    assert_eq!(
        failure.sources.locate(failure.diagnostics[0].span).1,
        Span::new(declaration, declaration + 1)
    );
}

#[test]
fn nested_closures_capture_real_let_in_identity_without_branch_bodies() {
    let source = "fn main() -> i32 { return if true { let x = 2 in let parent = fn() -> i32 { let child = fn() -> i32 { return x; }; return child(); } in parent() } else { 0 }; }";
    let result = clean(source);
    let owner = BodyOwner::Concrete(FunctionId(0));
    let root = BodyId::Function(owner);
    let declaration = at(source, "x = 2").start;
    let declaration = Span::new(declaration, declaration + 1);
    let parent = BodyId::Literal {
        owner,
        site: at(
            source,
            "fn() -> i32 { let child = fn() -> i32 { return x; }; return child(); }",
        ),
    };
    let child = BodyId::Literal {
        owner,
        site: at(source, "fn() -> i32 { return x; }"),
    };
    let facts = result.bodies.get(root).unwrap();
    assert!(facts.locals.contains(&declaration));
    assert_eq!(facts.children.len(), 1);
    assert_eq!(result.bodies.get(parent).unwrap().parent, Some(root));
    assert_eq!(result.bodies.get(child).unwrap().parent, Some(parent));
    for (body, from) in [(parent, root), (child, parent)] {
        let captures = &result.bodies.get(body).unwrap().captures;
        assert_eq!(captures.len(), 1);
        assert_eq!(
            captures[0].source,
            BindingIdentity {
                body: root,
                declaration
            }
        );
        assert_eq!(
            captures[0].from,
            BindingIdentity {
                body: from,
                declaration
            }
        );
    }
}

#[test]
fn branch_operands_are_assessed_once_and_failed_scopes_are_closed() {
    let source = "fn f() -> i32 { return 1; } fn main() { let x = if true { let n = f() in n + f() } else { f() }; }";
    let result = clean(source);
    let facts = result
        .bodies
        .get(BodyId::Function(BodyOwner::Concrete(FunctionId(1))))
        .unwrap();
    for text in [
        "if true { let n = f() in n + f() } else { f() }",
        "let n = f() in n + f()",
        "n + f()",
    ] {
        let site = at(source, text);
        assert_eq!(
            facts
                .expression_types
                .iter()
                .filter(|(span, _)| *span == site)
                .count(),
            1,
            "{text}"
        );
    }
    let failed = inspect("fn main() { let x = if true { let n = missing in 1 } else { n }; n; }");
    assert_eq!(
        failed
            .diagnostics
            .iter()
            .filter(|error| error.message == "undefined variable `n`")
            .count(),
        2
    );
}

#[test]
fn results_are_values_and_do_not_become_assignment_or_borrow_places() {
    rejects(
        "fn main() { let mut x = 1; let mut y = 2; (if true { x } else { y }) = 3; }",
        "if true { x } else { y }",
        "invalid left-hand side of assignment",
    );
    rejects(
        "fn use_ref(x: &i32) {} fn main() { let x = 1; use_ref(&(if true { x } else { x })); }",
        "&",
        "reference argument requires a place",
    );
}

#[test]
fn unused_and_concrete_generics_preserve_branch_rules_and_body_facts() {
    fn parse(source: &str) -> Program {
        let mut parser = crate::parser::Parser::new(crate::lexer::Lexer::new(source.into()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        program
    }
    let source = "fn pick<T>(x: T) -> T { return if true { let y = x in y } else { x }; } fn main() -> i32 { return pick::<i32>(1); }";
    let program = parse(source);
    let (bodies, diagnostics, signatures) = generic_types::check_function_bodies(&program, None);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let declaration = bodies
        .body_analyses
        .get(BodyId::Function(BodyOwner::Declaration(FunctionId(0))))
        .unwrap();
    assert!(declaration.expression_types.iter().any(|(span, ty)| *span
        == at(source, "if true { let y = x in y } else { x }")
        && matches!(ty, ResolvedType::OpaqueParameter { .. })));
    let instances =
        generic_types::check_instances(&program, None, &bodies, &diagnostics, &signatures, None);
    let concrete = instances
        .body_analyses
        .get(BodyId::Function(BodyOwner::Concrete(FunctionId(2))))
        .unwrap();
    assert!(concrete.expression_types.iter().any(|(span, ty)| *span
        == at(source, "if true { let y = x in y } else { x }")
        && *ty
            == ResolvedType::Int {
                width: IntWidth::W32,
                signed: true
            }));
    for source in [
        "fn unused<T>(x: T) -> T { return if true { x } else { 1 }; } fn main() {}",
        "fn unused<T>(x: T) -> T { return if true { x } else { missing }; } fn main() {}",
    ] {
        let (_, errors, _) = generic_types::check_function_bodies(&parse(source), None);
        assert!(
            errors
                .iter()
                .any(|error| error.message.contains("expected `T`")
                    || error.message == "undefined variable `missing`"),
            "{errors:?}"
        );
    }
}
