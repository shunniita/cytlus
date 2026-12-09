use super::*;
use crate::modules::{InMemoryModuleSource, load_for_compilation};
use crate::reachability::KeepSet;
use crate::types::{BodyId, BodyOwner, CallTarget};

fn check(files: &[(&str, &str)], check: impl FnOnce(&ValidatedProgram<'_>)) {
    let mut source = InMemoryModuleSource::new();
    for &(name, text) in files {
        source.add_file(name, text);
    }
    let (mut loaded, std) = load_for_compilation("root.cyt", &source).unwrap();
    let checked = std.map(|std| crate::checked_operations::attach(&mut loaded, std));
    let validated = analyze_program(&loaded.program, checked, None).unwrap();
    check(&validated);
}

#[test]
fn literal_dependencies_keep_only_created_bodies_and_their_concrete_callees() {
    check(
        &[
            (
                "root.cyt",
                "import lib; fn main() { lib.owner::<i32>(); lib.owner::<bool>(); }",
            ),
            (
                "lib.cyt",
                "import dep; pub fn owner<T>() { let f = fn() -> i32 { let inner = fn() -> i32 { dep.touch::<T>(); return dep.value(); }; return inner(); }; f(); } pub fn unused<T>() { let f = fn() -> i32 { dep.unused(); return 1; }; } pub fn same_signature() { let f = fn() -> i32 { dep.unused(); return 2; }; }",
            ),
            (
                "dep.cyt",
                "pub struct Token { value: i32 } pub fn touch<T>() { let t = Token { value: 1 }; } pub fn value() -> i32 { return 7; } pub fn unused() {}",
            ),
        ],
        |v| {
            let kept = KeepSet::compute(v);
            assert!(!kept.keeps_body(BodyId::Function(BodyOwner::Declaration(FunctionId(0)))));
            let instances: Vec<_> = v
                .defined_functions()
                .filter(|(id, f)| v.is_instance(*id) && f.name.value == "owner")
                .collect();
            assert_eq!(instances.len(), 2);
            let touches: Vec<_> = v
                .defined_functions()
                .filter(|(id, f)| v.is_instance(*id) && f.name.value == "touch")
                .collect();
            assert_eq!(
                touches.len(),
                2,
                "child-only calls need distinct concrete instances"
            );
            for &(id, _) in &touches {
                assert!(kept.keeps_function(id));
            }
            for (id, f) in v.defined_functions() {
                if f.name.value == "same_signature" {
                    let facts = v
                        .body_analysis(BodyId::Function(BodyOwner::Concrete(id)))
                        .unwrap();
                    for &(site, body) in &facts.children {
                        assert!(!kept.keeps_body(body));
                        assert_eq!(
                            v.literal_body_at(BodyId::Function(BodyOwner::Concrete(id)), site),
                            Some(body)
                        );
                    }
                }
                assert_eq!(
                    kept.keeps_function(id),
                    matches!(f.name.value.as_str(), "main" | "owner" | "touch" | "value"),
                    "{} {id:?}",
                    f.name.value
                );
            }
            for (id, _) in instances {
                let root = BodyId::Function(BodyOwner::Concrete(id));
                let facts = v.body_analysis(root).unwrap();
                let (child_site, child_id) = facts.children[0];
                assert_eq!(v.literal_body_at(root, child_site), Some(child_id));
                assert!(kept.keeps_body(child_id));
                let child = v.body_analysis(child_id).unwrap();
                let (inner_site, inner_id) = child.children[0];
                assert_eq!(v.literal_body_at(child_id, inner_site), Some(inner_id));
                assert!(kept.keeps_body(inner_id));
                let inner = v.body_analysis(inner_id).unwrap();
                assert!(inner.calls.iter().any(|(_, call)| matches!(call, CallTarget::Direct(callee) if touches.iter().any(|(target, _)| callee == target))));
                assert!(
                    facts
                        .calls
                        .iter()
                        .any(|(_, call)| matches!(call, CallTarget::Callable { .. }))
                );
            }
        },
    );
}

#[test]
fn literal_type_dependencies_and_indirect_calls_work_without_modules() {
    check(
        &[(
            "root.cyt",
            "struct Packet { value: i32 } fn invoke(f: fn() -> Packet) { f(); } fn main() { invoke(fn() -> Packet { return Packet { value: 3 }; }); }",
        )],
        |v| {
            let kept = KeepSet::compute(v);
            assert_eq!(v.function_count(), 2);
            assert!(kept.keeps_type(&ResolvedType::Struct(StructId(0))));
            let invoke = v
                .defined_functions()
                .find(|(_, f)| f.name.value == "invoke")
                .unwrap()
                .0;
            let facts = v
                .body_analysis(BodyId::Function(BodyOwner::Concrete(invoke)))
                .unwrap();
            assert!(matches!(facts.calls[0].1, CallTarget::Callable { .. }));
            assert!(
                v.body(Some(invoke))
                    .call_function_at(facts.calls[0].0)
                    .is_none()
            );
        },
    );
}

#[test]
fn checked_helpers_used_only_in_children_and_grandchildren_are_retained() {
    for op in ["add", "sub", "neg", "mul", "div", "rem"] {
        let args = if op == "neg" { "8i32" } else { "8i32, 2i32" };
        for nested in [false, true] {
            let inner = format!("let result = checked_{op}({args});");
            let child = if nested {
                format!("let inner = fn() -> Unit {{ {inner} }}; inner();")
            } else {
                inner
            };
            let source =
                format!("import std; fn main() {{ let f = fn() -> Unit {{ {child} }}; f(); }}");
            check(&[("root.cyt", &source)], |v| {
                let kept = KeepSet::compute(v);
                let expected = format!("{op}_i32");
                let helper = v
                    .defined_functions()
                    .find(|(_, f)| f.name.value == expected)
                    .unwrap()
                    .0;
                assert!(kept.keeps_function(helper), "{op}, nested={nested}");
                if op == "rem" {
                    let div = v
                        .defined_functions()
                        .find(|(_, f)| f.name.value == "div_i32")
                        .unwrap()
                        .0;
                    assert!(kept.keeps_function(div));
                }
                for (id, f) in v.defined_functions() {
                    if f.name.value == "add_u64" {
                        assert!(!kept.keeps_function(id));
                    }
                }
            });
        }
    }
}

#[test]
fn nested_type_changing_recursion_reports_the_call_edge_and_same_keys_are_shared() {
    for depth in [1, 2] {
        for mutual in [false, true] {
            for different in [false, true] {
                let dest = if mutual { "hop" } else { "walk" };
                let arg = if different { "bool" } else { "T" };
                let call = format!("{dest}::<{arg}>(n - 1)");
                let mut body = format!("return {call};");
                for _ in 0..depth {
                    body = format!("let f = fn() -> i32 {{ {body} }}; return f();");
                }
                let bridge = if mutual {
                    "fn hop<U>(n: i32) -> i32 { return walk::<U>(n); }"
                } else {
                    ""
                };
                let source = format!(
                    "{bridge} fn walk<T>(n: i32) -> i32 {{ if n == 0 {{ return 17; }} {body} }} fn main() -> i32 {{ return walk::<i32>(3); }}"
                );
                let mut parser =
                    crate::parser::Parser::new(crate::lexer::Lexer::new(source.clone()));
                let program = parser.parse_program();
                assert!(parser.diagnostics.is_empty());
                let result =
                    analyze_program(&program, None, Some(&|span| format!("at:{}", span.start)));
                if different {
                    let errors = result.unwrap_err();
                    let error = errors
                        .iter()
                        .find(|e| {
                            e.message.starts_with(
                                "generic function re-entry with different type arguments:",
                            )
                        })
                        .expect("literal edge must enter the existing re-entry check");
                    assert_eq!(
                        &source[error.span.start..error.span.end],
                        if mutual { "walk::<U>(n)" } else { &call }
                    );
                    assert!(error.message.contains("walk::<i32>"));
                    assert!(error.message.contains("walk::<bool>"));
                    assert!(error.message.contains("requested at at:"));
                    if mutual {
                        assert!(error.message.contains("hop::<bool>"));
                    }
                } else {
                    let v = result.unwrap();
                    let walk = v
                        .defined_functions()
                        .filter(|(id, f)| v.is_instance(*id) && f.name.value == "walk")
                        .collect::<Vec<_>>();
                    assert_eq!(walk.len(), 1);
                    assert_eq!(
                        v.defined_functions()
                            .filter(|(id, _)| v.is_instance(*id))
                            .count(),
                        if mutual { 2 } else { 1 }
                    );
                }
            }
        }
    }
}

#[test]
fn child_only_aggregate_definitions_are_available_without_a_module_filter() {
    check(
        &[(
            "root.cyt",
            "fn main() { let f = fn() -> Unit { let a: [i32; 2] = [1i32, 2i32]; let t = (a, true); }; }",
        )],
        |v| {
            let kept = KeepSet::compute(v);
            let array = ResolvedType::Array {
                element: Box::new(ResolvedType::Int {
                    width: crate::types::IntWidth::W32,
                    signed: true,
                }),
                length: 2,
            };
            assert!(kept.keeps_type(&array));
            assert!(v.type_definitions().contains(&TypeDefinition::Array(array)));
            let root = BodyId::Function(BodyOwner::Concrete(FunctionId(0)));
            let facts = v.body_analysis(root).unwrap();
            assert_eq!(facts.children.len(), 1);
            assert!(kept.keeps_body(facts.children[0].1));
            assert!(!kept.keeps_body(BodyId::Literal {
                owner: BodyOwner::Concrete(FunctionId(0)),
                site: Span::new(0, 1)
            }));
        },
    );
}

#[test]
fn nominal_types_and_identical_sources_do_not_merge_literal_owners() {
    let owner = "import lib; pub struct Marker { v: i32 } pub fn wrap<T>(n: i32) -> i32 { let outer = fn() -> i32 { let inner = fn() -> i32 { let packed = lib.Stamp::<T> { live_marker: n }; return lib.echo::<T>(packed.live_marker); }; return inner(); }; return outer(); } fn ignored<T>() -> i32 { let dead = fn() -> i32 { lib.discarded::<T>(); return 9; }; return dead(); }";
    check(
        &[
            (
                "root.cyt",
                "import left; import right; import unused; fn main() -> i32 { return left.wrap::<left.Marker>(4) + right.wrap::<right.Marker>(7); }",
            ),
            ("left.cyt", owner),
            ("right.cyt", owner),
            ("unused.cyt", owner),
            (
                "lib.cyt",
                "pub struct Stamp<T> { live_marker: i32 } pub fn echo<T>(n: i32) -> i32 { return n; } pub fn discarded<T>() {}",
            ),
        ],
        |v| {
            let kept = KeepSet::compute(v);
            let instances: Vec<_> = v
                .defined_functions()
                .filter(|(id, _)| v.is_instance(*id))
                .collect();
            assert_eq!(instances.len(), 4);
            assert!(instances.iter().all(|(id, _)| kept.keeps_function(*id)));
            assert_eq!(
                instances
                    .iter()
                    .filter(|(_, f)| f.name.value == "echo")
                    .count(),
                2
            );
            let mut stamps = Vec::new();
            for definition in v.type_definitions() {
                if let TypeDefinition::Struct(id) = definition {
                    let ty = ResolvedType::Struct(*id);
                    if v.struct_fields(*id)
                        .iter()
                        .any(|field| field.name == "live_marker")
                    {
                        assert!(kept.keeps_type(&ty));
                        stamps.push(ty);
                    }
                }
            }
            assert_eq!(stamps.len(), 2);
            assert_ne!(stamps[0], stamps[1]);
            for (id, f) in instances
                .into_iter()
                .filter(|(_, f)| f.name.value == "wrap")
            {
                let root = BodyId::Function(BodyOwner::Concrete(id));
                let child = v.body_analysis(root).unwrap().children[0].1;
                let inner = v.body_analysis(child).unwrap().children[0].1;
                for body in [root, child, inner] {
                    assert!(kept.keeps_body(body));
                }
                let facts = v.body_analysis(inner).unwrap();
                assert_eq!(facts.parent, Some(child));
                assert_eq!(facts.captures.len(), 1);
                assert_eq!(facts.captures[0].source.body, root);
                assert_eq!(facts.captures[0].from.body, child);
                assert!(
                    facts.used_types.iter().any(|ty| stamps.contains(ty)),
                    "{f:?}"
                );
            }
        },
    );
}

#[test]
fn child_only_extern_calls_keep_the_canonical_target_and_no_other_extern() {
    check(
        &[
            ("root.cyt", "import lib; fn main() { lib.create(); }"),
            (
                "lib.cyt",
                "extern \"C\" fn chosen(x: i32); extern \"C\" fn other(x: i32); pub fn create() { let f = fn() -> Unit { chosen(1); }; } pub fn unused() { let f = fn() -> Unit { other(2); }; }",
            ),
        ],
        |v| {
            let kept = KeepSet::compute(v);
            for (id, f) in v.extern_functions() {
                assert_eq!(
                    kept.keeps_extern(v.canonical_function(id)),
                    f.name.value == "chosen"
                );
            }
        },
    );
}
