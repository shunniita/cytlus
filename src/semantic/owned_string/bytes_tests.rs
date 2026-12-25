use super::*;
use crate::types::{ReferenceAccess, ReferenceArgumentKind};

#[test]
fn owned_string_bytes_plans_reject_missing_duplicate_and_inconsistent_records() {
    for range in ["", "[0..0]"] {
        let main = format!(
            "import string; fn show(v: &[u8]) {{}} fn f(s: &string.String) {{ show(&s.bytes{range}); }} fn main() {{}}"
        );
        for profile in PROFILES {
            for damage in 0..if range.is_empty() { 11 } else { 13 } {
                let (mut loaded, std) = load(&main, profile);
                let owner = FunctionId(
                    loaded
                        .program
                        .functions
                        .iter()
                        .position(|f| f.name.value == "f")
                        .unwrap(),
                );
                let other = FunctionId(
                    loaded
                        .program
                        .functions
                        .iter()
                        .position(|f| f.name.value == "main")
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
                    .position(|(site, _, _)| site.start == main.find("&s.bytes").unwrap())
                    .unwrap();
                let entry = model.references.arguments[index].clone();
                let base = Span::new(entry.0.start + 1, entry.0.start + 2);
                match damage {
                    0 => {
                        model.references.arguments.remove(index);
                    }
                    1 => model.references.arguments.push(entry),
                    2 => model.references.arguments[index].2.kind = ReferenceArgumentKind::StrBytes,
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
                    9 => model.strings = Default::default(),
                    10 => {
                        model.references.arguments.remove(index);
                        program
                            .body_mut(Some(other))
                            .references
                            .arguments
                            .push(entry);
                    }
                    11 | 12 => {
                        let endpoint = Span::new(entry.0.end - 2, entry.0.end - 1);
                        let types = &mut program
                            .body_mut(None)
                            .body_analyses
                            .get_mut(body)
                            .expression_types;
                        if damage == 11 {
                            types
                                .iter_mut()
                                .filter(|(s, _)| *s == endpoint)
                                .for_each(|(_, ty)| *ty = ResolvedType::Bool);
                        } else {
                            types.retain(|(s, _)| *s != endpoint);
                        }
                    }
                    _ => unreachable!(),
                }
                let panic = catch_unwind(AssertUnwindSafe(|| program.check_string_plans()))
                    .expect_err("damaged owned bytes plans must stop before generation");
                let message = panic
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| panic.downcast_ref::<&str>().copied())
                    .unwrap();
                assert!(
                    message.contains("internal error"),
                    "{profile:?} {range} damage {damage}: {message}"
                );
            }
        }
    }
}

#[test]
fn owned_string_bytes_plans_keep_generic_and_literal_body_identity() {
    let main = r#"import string; import alloc; import std;
        fn show(v: &[u8]) {}
        fn f<T>(tag: T, s: &string.String) {
            show(&s.bytes); show(&s.bytes[0..0]);
            let closure = fn() -> Unit {
                let mut a = alloc.fixed(1);
                match (string.create(&mut a, 0)) {
                    std.Result::Ok(inside) => { show(&inside.bytes); show(&inside.bytes[0..0]); string.free(&mut a, inside); },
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
        for ((body, span), _) in program.body_uses(|model| model.owned_string_bytes()) {
            assert!(sites.insert((body, span)));
            counts[usize::from(matches!(body, BodyId::Literal { .. }))] += 1;
        }
        assert_eq!(counts, [4, 4]);
    }
}
