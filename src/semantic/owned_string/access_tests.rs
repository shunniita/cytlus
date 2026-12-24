use super::*;
use crate::TargetProfile;
use crate::modules::{InMemoryModuleSource, resolve_with_test_string};
use crate::types::{BodyId, BodyOwner, StringAccess};
use crate::validated::analyze_loaded;
use std::panic::{AssertUnwindSafe, catch_unwind};

const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];
const STRING: &str = include_str!("../../stdlib/string.cyt");
fn load(
    main: &str,
    profile: TargetProfile,
) -> (
    crate::modules::LoadedProgram,
    Option<crate::modules::BundledStd>,
) {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", main);
    resolve_with_test_string("main.cyt", &sources, profile, STRING).unwrap()
}

#[test]
fn owned_string_access_plans_are_checked_before_generation() {
    let main =
        "import string; fn f(s: &string.String) -> i64 { return s.len + s.capacity; } fn main() {}";
    for profile in PROFILES {
        for damage in 0..11 {
            let (mut loaded, std) = load(main, profile);
            let owner = FunctionId(
                loaded
                    .program
                    .functions
                    .iter()
                    .position(|f| f.name.value == "f")
                    .unwrap(),
            );
            let body = BodyId::Function(BodyOwner::Concrete(owner));
            let other = BodyId::Function(BodyOwner::Concrete(FunctionId(
                loaded
                    .program
                    .functions
                    .iter()
                    .position(|f| f.name.value == "main")
                    .unwrap(),
            )));
            let mut program = analyze_loaded(&mut loaded, std).unwrap();
            program.check_string_plans();
            assert!(program.owned_string_type().is_some());
            let facts = program.body_mut(None).body_analyses.get_mut(body);
            let length = facts
                .string_accesses
                .iter()
                .find(|(_, a)| *a == StringAccess::Length)
                .unwrap()
                .0;
            let capacity = facts
                .string_accesses
                .iter()
                .find(|(_, a)| *a == StringAccess::Capacity)
                .unwrap()
                .0;
            match damage {
                0 => facts.string_accesses.retain(|(span, _)| *span != length),
                1 => facts.string_accesses.push((length, StringAccess::Length)),
                2 => {
                    facts
                        .string_accesses
                        .iter_mut()
                        .find(|(span, _)| *span == length)
                        .unwrap()
                        .1 = StringAccess::Capacity
                }
                3 => facts
                    .string_accesses
                    .push((Span::new(0, 1), StringAccess::Length)),
                4 => facts
                    .expression_types
                    .iter_mut()
                    .filter(|(span, _)| *span == capacity)
                    .for_each(|(_, ty)| *ty = ResolvedType::Bool),
                5 => facts.expression_types.retain(|(span, _)| *span != length),
                6 => facts
                    .expression_types
                    .iter_mut()
                    .filter(|(span, _)| {
                        span.start == capacity.start && span.end == capacity.start + 1
                    })
                    .for_each(|(_, ty)| *ty = ResolvedType::Bool),
                7 => facts.expression_types.retain(|(span, _)| {
                    !(span.start == capacity.start && span.end == capacity.start + 1)
                }),
                8 => program.body_mut(None).string = None,
                9 => facts.string_accesses.retain(|(span, _)| *span != capacity),
                10 => {
                    facts.string_accesses.clear();
                    program
                        .body_mut(None)
                        .body_analyses
                        .get_mut(other)
                        .string_accesses
                        .push((length, StringAccess::Length));
                }
                _ => unreachable!(),
            }
            let panic = catch_unwind(AssertUnwindSafe(|| program.check_string_plans()))
                .expect_err("damaged plans must stop before generation");
            let message = panic
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied())
                .unwrap();
            assert!(
                message.contains("internal error"),
                "{profile:?} damage {damage}: {message}"
            );
        }
    }
}

#[test]
fn owned_string_access_plans_keep_instantiation_and_literal_body_identity() {
    let main = r#"import string; import alloc; import std;
        fn f<T>(tag: T, s: &string.String) {
            s.len; s.capacity;
            let closure = fn() -> Unit {
                let mut a = alloc.fixed(1);
                match (string.create(&mut a, 0)) {
                    std.Result::Ok(inside) => { inside.len; inside.capacity; string.free(&mut a, inside); },
                    std.Result::Err(_) => {},
                };
                alloc.finish(a);
            };
        }
        fn call(s: &string.String) { f::<i32>(1, &s); f::<bool>(true, &s); }
        fn main() {}"#;
    for profile in PROFILES {
        let (mut loaded, std) = load(main, profile);
        let mut program = analyze_loaded(&mut loaded, std).unwrap();
        let mut counts = [0, 0];
        let bodies: Vec<_> = program
            .body_mut(None)
            .body_analyses
            .entries()
            .filter(|(body, _)| matches!(body.owner(), BodyOwner::Concrete(_)))
            .map(|(body, facts)| (body, facts.clone()))
            .collect();
        for (body, facts) in bodies {
            if facts.string_accesses.is_empty() {
                continue;
            }
            assert_eq!(facts.string_accesses.len(), 2, "{body:?}");
            counts[usize::from(matches!(body, BodyId::Literal { .. }))] += 1;
            for &(site, access) in &facts.string_accesses {
                assert_eq!(program.string_access(body, site), Some(access));
                assert!(
                    facts
                        .expression_types
                        .iter()
                        .any(|(span, ty)| *span == site && *ty == primitive_type("i64").unwrap())
                );
            }
        }
        assert_eq!(counts, [2, 2], "{profile:?}");
    }
}

#[test]
fn owned_string_whole_view_plans_reject_missing_duplicate_and_inconsistent_records() {
    use crate::types::{ReferenceAccess, ReferenceArgumentKind};
    let main = "import string; fn show(v: strview) -> i64 { return v.len; } fn f(s: &string.String) -> i64 { return show(&s); } fn main() {}";
    for profile in PROFILES {
        for damage in 0..10 {
            let (mut loaded, std) = load(main, profile);
            let owner = FunctionId(
                loaded
                    .program
                    .functions
                    .iter()
                    .position(|f| f.name.value == "f")
                    .unwrap(),
            );
            let body = BodyId::Function(BodyOwner::Concrete(owner));
            let mut program = analyze_loaded(&mut loaded, std).unwrap();
            program.check_string_plans();
            let model = program.body_mut(Some(owner));
            let index = model
                .references
                .arguments
                .iter()
                .position(|(_, _, r)| r.kind == ReferenceArgumentKind::OwnedStringView)
                .unwrap();
            let entry = model.references.arguments[index].clone();
            let base = Span::new(entry.0.start + 1, entry.0.end);
            match damage {
                0 => {
                    model.references.arguments.remove(index);
                }
                1 => model.references.arguments.push(entry),
                2 => model.references.arguments[index].2.kind = ReferenceArgumentKind::Address,
                3 => model.references.arguments[index].2.ty = ResolvedType::Bool,
                4 => model.references.arguments[index].2.access = ReferenceAccess::Mutable,
                5 => model.references.arguments[index].0 = Span::new(0, 1),
                6 => program
                    .body_mut(None)
                    .body_analyses
                    .get_mut(body)
                    .expression_types
                    .iter_mut()
                    .filter(|(s, _)| *s == base)
                    .for_each(|(_, ty)| *ty = ResolvedType::Bool),
                7 => program
                    .body_mut(None)
                    .body_analyses
                    .get_mut(body)
                    .expression_types
                    .retain(|(s, _)| *s != base),
                8 => program.body_mut(None).string = None,
                9 => program
                    .body_mut(None)
                    .body_analyses
                    .get_mut(body)
                    .calls
                    .clear(),
                _ => unreachable!(),
            }
            let panic = catch_unwind(AssertUnwindSafe(|| program.check_string_plans()))
                .expect_err("damaged owned view plans must stop before generation");
            let message = panic
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied())
                .unwrap();
            assert!(
                message.contains("internal error"),
                "{profile:?} damage {damage}: {message}"
            );
        }
    }
}

#[test]
fn owned_string_whole_view_plans_keep_generic_and_literal_body_identity() {
    let main = r#"import string; import alloc; import std;
        fn show(v: strview) -> i64 { return v.len; }
        fn f<T>(tag: T, s: &string.String) {
            show(&s);
            let closure = fn() -> Unit {
                let mut a = alloc.fixed(1);
                match (string.create(&mut a, 0)) {
                    std.Result::Ok(inside) => { show(&inside); string.free(&mut a, inside); },
                    std.Result::Err(_) => {},
                };
                alloc.finish(a);
            };
        }
        fn call(s: &string.String) { f::<i32>(1, &s); f::<bool>(true, &s); }
        fn main() {}"#;
    for profile in PROFILES {
        let (mut loaded, std) = load(main, profile);
        let program = analyze_loaded(&mut loaded, std).unwrap();
        program.check_string_plans();
        let mut counts = [0, 0];
        let mut sites = std::collections::HashSet::new();
        for ((body, span), _) in program.body_uses(|model| model.owned_string_views()) {
            assert!(sites.insert((body, span)));
            counts[usize::from(matches!(body, BodyId::Literal { .. }))] += 1;
        }
        assert_eq!(counts, [2, 2]);
    }
}

#[test]
fn owned_string_index_plans_reject_missing_duplicate_and_inconsistent_records() {
    let main = "import string; fn f(s: &string.String, i: i64) -> u8 { return s[i]; } fn main() {}";
    for profile in PROFILES {
        for damage in 0..12 {
            let (mut loaded, std) = load(main, profile);
            let owner = FunctionId(
                loaded
                    .program
                    .functions
                    .iter()
                    .position(|f| f.name.value == "f")
                    .unwrap(),
            );
            let body = BodyId::Function(BodyOwner::Concrete(owner));
            let other = BodyId::Function(BodyOwner::Concrete(FunctionId(
                loaded
                    .program
                    .functions
                    .iter()
                    .position(|f| f.name.value == "main")
                    .unwrap(),
            )));
            let mut program = analyze_loaded(&mut loaded, std).unwrap();
            program.check_string_plans();
            let facts = program.body_mut(None).body_analyses.get_mut(body);
            let site = facts
                .string_accesses
                .iter()
                .find(|(_, a)| *a == StringAccess::Element)
                .unwrap()
                .0;
            let base = Span::new(site.start, site.start + 1);
            let index = Span::new(site.start + 2, site.start + 3);
            match damage {
                0 => facts.string_accesses.clear(),
                1 => facts.string_accesses.push((site, StringAccess::Element)),
                2 => facts.string_accesses[0].1 = StringAccess::Length,
                3 => facts
                    .string_accesses
                    .push((Span::new(0, 1), StringAccess::Element)),
                4 => facts
                    .expression_types
                    .iter_mut()
                    .filter(|(s, _)| *s == site)
                    .for_each(|(_, t)| *t = ResolvedType::Bool),
                5 => facts.expression_types.retain(|(s, _)| *s != site),
                6 => facts
                    .expression_types
                    .iter_mut()
                    .filter(|(s, _)| *s == base)
                    .for_each(|(_, t)| *t = ResolvedType::Bool),
                7 => facts.expression_types.retain(|(s, _)| *s != base),
                8 => facts
                    .expression_types
                    .iter_mut()
                    .filter(|(s, _)| *s == index)
                    .for_each(|(_, t)| *t = ResolvedType::Bool),
                9 => facts.expression_types.retain(|(s, _)| *s != index),
                10 => program.body_mut(None).string = None,
                11 => {
                    facts.string_accesses.clear();
                    program
                        .body_mut(None)
                        .body_analyses
                        .get_mut(other)
                        .string_accesses
                        .push((site, StringAccess::Element));
                }
                _ => unreachable!(),
            }
            let panic = catch_unwind(AssertUnwindSafe(|| program.check_string_plans()))
                .expect_err("damaged owned index plans must stop before generation");
            let message = panic
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied())
                .unwrap();
            assert!(
                message.contains("internal error"),
                "{profile:?} damage {damage}: {message}"
            );
        }
    }
}

#[test]
fn owned_string_index_plans_keep_generic_and_literal_body_identity() {
    let main = r#"import string; import alloc; import std;
        fn f<T>(tag: T, s: &string.String) {
            s[0];
            let closure = fn() -> Unit {
                let mut a = alloc.fixed(1);
                match (string.create(&mut a, 1)) {
                    std.Result::Ok(inside) => { inside[0]; string.free(&mut a, inside); },
                    std.Result::Err(_) => {},
                };
                alloc.finish(a);
            };
        }
        fn call(s: &string.String) { f::<i32>(1, &s); f::<bool>(true, &s); }
        fn main() {}"#;
    for profile in PROFILES {
        let (mut loaded, std) = load(main, profile);
        let mut program = analyze_loaded(&mut loaded, std).unwrap();
        program.check_string_plans();
        let mut counts = [0, 0];
        let mut sites = std::collections::HashSet::new();
        for (body, facts) in program.body_mut(None).body_analyses.entries() {
            if !matches!(body.owner(), BodyOwner::Concrete(_)) {
                continue;
            }
            for (site, access) in &facts.string_accesses {
                if *access == StringAccess::Element {
                    assert!(sites.insert((body, *site)));
                    counts[usize::from(matches!(body, BodyId::Literal { .. }))] += 1;
                }
            }
        }
        assert_eq!(counts, [2, 2]);
    }
}

#[path = "bytes_tests.rs"]
mod bytes;

#[path = "substring_tests.rs"]
mod substring;
