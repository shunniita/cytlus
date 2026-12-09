use super::*;
use crate::types::{BodyId, BodyOwner, CallTarget, OperandCapture, ResolvedType, TempRole};
use crate::{lexer::Lexer, parser::Parser};

fn parse(source: &str) -> Program {
    let mut parser = Parser::new(Lexer::new(source.into()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    program
}

#[test]
fn closure_evaluation_keeps_parent_argument_order_plans() {
    let source = "fn tick(n: i32) -> i32 { return n; } fn use_it(f: fn(i32) -> i32, n: i32) -> i32 { return f(n); } fn main() -> i32 { let limit = 3; return use_it(fn(x: i32) -> i32 { return x + limit; }, tick(2)); }";
    let program = parse(source);
    let v = analyze_program(&program, None, None).unwrap();
    let main = v.body(Some(FunctionId(2)));
    assert!(
        main.evaluation_plan_sites().count() > 0,
        "literal creation must participate in parent argument sequencing"
    );
    assert_eq!(
        captures(
            main,
            site(
                source,
                "use_it(fn(x: i32) -> i32 { return x + limit; }, tick(2))"
            )
        ),
        [site(source, "fn(x: i32) -> i32 { return x + limit; }")]
    );
}

fn site(source: &str, text: &str) -> Span {
    let start = source
        .find(text)
        .unwrap_or_else(|| panic!("missing {text}"));
    Span::new(start, start + text.len())
}

fn root(id: usize) -> BodyId {
    BodyId::Function(BodyOwner::Concrete(FunctionId(id)))
}

fn captures(model: &SemanticModel, at: Span) -> Vec<Span> {
    model
        .evaluation_plans_at(at)
        .iter()
        .find_map(|p| match p {
            EvaluationPlan::OrderedValues { captures } => {
                Some(captures.iter().map(OperandCapture::operand).collect())
            }
            _ => None,
        })
        .unwrap_or_default()
}

#[test]
fn closure_evaluation_creation_reads_roots_once_and_keeps_child_effects_separate() {
    let source = "extern \"C\" fn note(n: i32); fn consume(f: fn(i32) -> i32, n: i32) -> i32 { return f(n); } fn main() -> i32 { let x = 3; return consume(fn(n: i32) -> i32 { note(x); defer note(x); return n + x; }, 2); }";
    let program = parse(source);
    let v = analyze_program(&program, None, None).unwrap();
    let literal = site(
        source,
        "fn(n: i32) -> i32 { note(x); defer note(x); return n + x; }",
    );
    let plan = v.closure_creation_at(root(1), literal).unwrap();
    assert_eq!(plan.parent, root(1));
    assert_eq!(plan.captures.len(), 1);
    assert_eq!(
        plan.captures[0].source.declaration,
        Span::new(
            site(source, "let x = 3").start + 4,
            site(source, "let x = 3").start + 5
        )
    );
    assert_eq!(plan.captures[0].uses.len(), 3);
    assert!(v.closure_creation_at(root(0), literal).is_none());
    let child = v.body_semantics(plan.child).unwrap();
    assert_eq!(
        child.resolved_type_at(plan.captures[0].from.declaration),
        &plan.captures[0].ty
    );
    assert!(child.call_function_at(site(source, "note(x)")).is_some());
    assert!(
        v.body(Some(FunctionId(1)))
            .call_function_at(site(source, "note(x)"))
            .is_none()
    );
    assert!(child.closure_creation_at(literal).is_none());
    assert!(
        !child
            .evaluation_temp_requests()
            .iter()
            .any(|r| r.key.owner == literal)
    );
    let uses: Vec<_> = v.evaluation_plan_uses().collect();
    let unique: std::collections::HashSet<_> = uses.iter().copied().collect();
    assert_eq!(
        unique.len(),
        uses.len(),
        "body plans must not repeat for shared source models"
    );
}

#[test]
fn closure_evaluation_indirect_arguments_aggregate_projection_and_unit_are_typed_once() {
    let source = "fn tick(n: i32) -> i32 { return n; } fn run(f: fn(i32, i32, i32) -> [i32; 2]) -> i32 { return f(tick(1), tick(2), tick(3))[tick(4)]; } fn clean(f: fn(i32, i32) -> Unit) { f(tick(5), tick(6)); } fn main() { let f = fn(a: i32, b: i32, c: i32) -> [i32; 2] { let out: [i32; 2] = [a + b, c]; return out; }; run(f); clean(fn(a: i32, b: i32) -> Unit {}); }";
    let program = parse(source);
    let v = analyze_program(&program, None, None).unwrap();
    let run = v.body(Some(FunctionId(1)));
    let call = site(source, "f(tick(1), tick(2), tick(3))");
    assert_eq!(
        captures(run, call),
        [site(source, "tick(1)"), site(source, "tick(2)")]
    );
    let access = site(source, "f(tick(1), tick(2), tick(3))[tick(4)]");
    assert_eq!(run.call_result_at(access).unwrap().call, call);
    assert!(
        run.evaluation_plans_at(access)
            .iter()
            .any(|p| matches!(p, EvaluationPlan::ReadAccess { .. }))
    );
    let clean = v.body(Some(FunctionId(2)));
    assert_eq!(
        captures(clean, site(source, "f(tick(5), tick(6))")),
        [site(source, "tick(5)")]
    );
    assert!(
        clean
            .evaluation_temp_requests()
            .iter()
            .all(|r| r.ty != ResolvedType::Unit)
    );
    assert!(
        v.body_analysis(root(2))
            .unwrap()
            .calls
            .iter()
            .any(|(s, t)| *s == site(source, "f(tick(5), tick(6))")
                && matches!(t, CallTarget::Callable { .. }))
    );
    assert!(
        run.evaluation_temp_requests()
            .iter()
            .all(|r| r.key.role != TempRole::Legacy)
    );
}

#[test]
fn closure_evaluation_forwarding_has_no_creation_or_environment_requests() {
    let source = "fn forward(f: fn(i32) -> i32, x: i32) -> i32 { return relay(f, x); } fn relay(g: fn(i32) -> i32, y: i32) -> i32 { return g(y); } fn main() -> i32 { let limit = 3; let f = fn(x: i32) -> i32 { return x + limit; }; return forward(f, 2); }";
    let program = parse(source);
    let v = analyze_program(&program, None, None).unwrap();
    for id in [0, 1] {
        let body = v.body_analysis(root(id)).unwrap();
        assert!(body.children.is_empty());
        assert!(
            v.evaluation_plan_uses()
                .all(|((b, _), kind)| b != root(id) || kind != EvaluationPlanKind::ClosureCreation)
        );
        assert!(
            v.body(Some(FunctionId(id)))
                .evaluation_temp_requests()
                .is_empty()
        );
    }
    assert!(
        v.body_analysis(root(1))
            .unwrap()
            .calls
            .iter()
            .any(|(_, target)| matches!(target, CallTarget::Callable { .. }))
    );
}

#[test]
fn closure_evaluation_creation_stays_in_short_circuit_defer_guard_and_selected_arm() {
    let source = "fn test(f: fn() -> bool) -> bool { return f(); } fn run(f: fn() -> i32) -> i32 { return f(); } fn clean(f: fn() -> Unit) { f(); } fn main() -> i32 { let n = 3; if false && test(fn() -> bool { return n == 1; }) {} if true || test(fn() -> bool { return n == 2; }) {} defer clean(fn() -> Unit { let copy = n; }); return match (n) { 1 if test(fn() -> bool { return n == 3; }) => run(fn() -> i32 { return n + 4; }), _ => run(fn() -> i32 { return n + 5; }) }; }";
    let program = parse(source);
    let v = analyze_program(&program, None, None).unwrap();
    let parent = root(3);
    let literals = [
        "fn() -> bool { return n == 1; }",
        "fn() -> bool { return n == 2; }",
        "fn() -> Unit { let copy = n; }",
        "fn() -> bool { return n == 3; }",
        "fn() -> i32 { return n + 4; }",
        "fn() -> i32 { return n + 5; }",
    ];
    let facts = v.body_analysis(parent).unwrap();
    assert_eq!(facts.children.len(), literals.len());
    for literal in literals {
        let at = site(source, literal);
        let plan = v.closure_creation_at(parent, at).unwrap();
        assert_eq!(plan.child, v.literal_body_at(parent, at).unwrap());
        assert_eq!(plan.captures.len(), 1);
        assert_eq!(
            &source[plan.captures[0].source.declaration.start
                ..plan.captures[0].source.declaration.end],
            "n"
        );
        assert_eq!(
            v.evaluation_plan_uses()
                .filter(|((id, s), k)| *id == parent
                    && *s == at
                    && *k == EvaluationPlanKind::ClosureCreation)
                .count(),
            1
        );
    }
    let main = v.body(Some(FunctionId(3)));
    for text in [
        "false && test(fn() -> bool { return n == 1; })",
        "true || test(fn() -> bool { return n == 2; })",
    ] {
        assert!(
            main.evaluation_plans_at(site(source, text)).is_empty(),
            "short circuit must not hoist argument captures"
        );
    }
    let match_site = facts
        .expressions
        .iter()
        .find(|s| source[s.start..s.end].starts_with("match"))
        .unwrap();
    let matched = main.match_plan_at(*match_site).unwrap();
    assert_eq!(
        matched.arms[0].guard.as_ref().unwrap().span,
        site(source, "test(fn() -> bool { return n == 3; })")
    );
    assert_eq!(matched.arms.len(), 2);
    assert!(main.evaluation_temp_requests().iter().all(|r| {
        !literals
            .iter()
            .any(|literal| r.key.owner == site(source, literal))
    }));
}

#[test]
fn closure_evaluation_generic_instances_and_nested_bodies_have_independent_plans() {
    let source = "fn owner<T>() { let x = 3; let a = fn() -> i32 { let inner = fn() -> i32 { return x + 1; }; return inner(); }; let b = fn() -> i32 { return x + 2; }; a(); b(); } fn main() { owner::<i32>(); owner::<bool>(); }";
    let program = parse(source);
    let v = analyze_program(&program, None, None).unwrap();
    let owners: Vec<_> = v
        .defined_functions()
        .filter(|(id, f)| v.is_instance(*id) && f.name.value == "owner")
        .map(|(id, _)| id)
        .collect();
    assert_eq!(owners.len(), 2);
    let mut children = std::collections::HashSet::new();
    for owner in owners {
        let parent = BodyId::Function(BodyOwner::Concrete(owner));
        for &(site, child) in &v.body_analysis(parent).unwrap().children {
            assert!(children.insert(child));
            assert_eq!(v.closure_creation_at(parent, site).unwrap().child, child);
            assert!(v.body_semantics(child).is_some());
            for &(site, grandchild) in &v.body_analysis(child).unwrap().children {
                assert!(children.insert(grandchild));
                assert_eq!(
                    v.closure_creation_at(child, site).unwrap().child,
                    grandchild
                );
                assert!(v.body_semantics(grandchild).is_some());
            }
        }
    }
    assert_eq!(children.len(), 6);
    let uses: Vec<_> = v.evaluation_plan_uses().collect();
    let unique: std::collections::HashSet<_> = uses.iter().copied().collect();
    assert_eq!(unique.len(), uses.len());
}

#[test]
fn closure_evaluation_shared_normal_models_keep_two_nested_trees_unique() {
    let source = "fn left() { let a = fn() -> i32 { let b = fn() -> i32 { return 1; }; return b(); }; } fn right() { let c = fn() -> i32 { let d = fn() -> i32 { return 2; }; return d(); }; }";
    let program = parse(source);
    let v = analyze_program(&program, None, None).unwrap();
    let left_site = v.body_analysis(root(0)).unwrap().children[0].0;
    assert!(v.closure_creation_at(root(1), left_site).is_none());
    let uses: Vec<_> = v.evaluation_plan_uses().collect();
    let unique: std::collections::HashSet<_> = uses.iter().copied().collect();
    assert_eq!(unique.len(), uses.len());
    assert_eq!(
        uses.iter()
            .filter(|(_, k)| *k == EvaluationPlanKind::ClosureCreation)
            .count(),
        4
    );
}

#[test]
fn closure_evaluation_match_guards_and_arms_capture_their_own_binders() {
    let source = include_str!("../../tests/nonescaping_closures/evaluation/match.cyt");
    let program = parse(source);
    let v = analyze_program(&program, None, None).unwrap();
    let (id, _) = v
        .defined_functions()
        .find(|(_, f)| f.name.value == "evaluate")
        .unwrap();
    let parent = BodyId::Function(BodyOwner::Concrete(id));
    let model = v.body_semantics(parent).unwrap();
    let facts = v.body_analysis(parent).unwrap();
    let matched = facts
        .expressions
        .iter()
        .find_map(|&site| model.match_plan_at(site))
        .unwrap();
    let children = &facts.children;
    assert_eq!(children.len(), 4);
    let plans: Vec<_> = children
        .iter()
        .map(|&(site, _)| v.closure_creation_at(parent, site).unwrap())
        .collect();
    let first = matched.arms[0].bindings[0].declaration;
    let second = matched.arms[1].bindings[0].declaration;
    assert_ne!(first, second);
    for index in [0, 1] {
        assert_eq!(plans[index].captures[0].source.declaration, first);
    }
    assert_eq!(plans[2].captures[0].source.declaration, second);
    assert!(plans[3].captures.is_empty());
    assert_eq!(
        matched.arms[0].guard.as_ref().unwrap().span,
        site(source, "test(fn()->bool { return tap(2,n)==2; })")
    );
}

#[test]
fn closure_evaluation_aggregate_snapshots_keep_types_and_forward_without_recreation() {
    use crate::modules::{InMemoryModuleSource, load_for_compilation};
    let mut files = InMemoryModuleSource::new();
    files.add_file(
        "root.cyt",
        include_str!("../../tests/nonescaping_closures/evaluation/aggregate.cyt"),
    );
    files.add_file(
        "lib.cyt",
        include_str!("../../tests/nonescaping_closures/evaluation/lib.cyt"),
    );
    let (loaded, standard) = load_for_compilation("root.cyt", &files).unwrap();
    assert!(standard.is_none());
    let v = analyze_program(&loaded.program, None, None).unwrap();
    let (id, _) = v
        .defined_functions()
        .find(|(_, f)| f.name.value == "evaluate")
        .unwrap();
    let parent = BodyId::Function(BodyOwner::Concrete(id));
    let children = &v.body_analysis(parent).unwrap().children;
    assert_eq!(children.len(), 2);
    let plans: Vec<_> = children
        .iter()
        .map(|&(site, child)| {
            let plan = v.closure_creation_at(parent, site).unwrap();
            assert_eq!(plan.child, child);
            plan
        })
        .collect();
    assert_ne!(plans[0].child, plans[1].child);
    assert_eq!(plans[0].signature, plans[1].signature);
    for plan in &plans {
        assert_eq!(plan.captures.len(), 3);
        assert!(matches!(plan.captures[0].ty, ResolvedType::Enum(_)));
        assert!(matches!(plan.captures[1].ty, ResolvedType::Array { .. }));
        assert!(matches!(plan.captures[2].ty, ResolvedType::Tuple(_)));
        assert!(
            plan.captures
                .iter()
                .all(|capture| capture.source.body == parent && capture.from.body == parent)
        );
        let child = v.body_semantics(plan.child).unwrap();
        for capture in &plan.captures {
            assert_eq!(
                child.resolved_type_at(capture.from.declaration),
                &capture.ty
            );
        }
        assert!(child.evaluation_plan_sites().count() > 0);
    }
    assert_eq!(
        plans[0]
            .captures
            .iter()
            .map(|c| c.source)
            .collect::<Vec<_>>(),
        plans[1]
            .captures
            .iter()
            .map(|c| c.source)
            .collect::<Vec<_>>()
    );
    for (id, _) in v
        .defined_functions()
        .filter(|(_, f)| matches!(f.name.value.as_str(), "route" | "forward"))
    {
        let body = BodyId::Function(BodyOwner::Concrete(id));
        assert!(v.body_analysis(body).unwrap().children.is_empty());
        assert!(
            v.evaluation_plan_uses()
                .all(|((owner, _), kind)| owner != body
                    || kind != EvaluationPlanKind::ClosureCreation)
        );
    }
}
