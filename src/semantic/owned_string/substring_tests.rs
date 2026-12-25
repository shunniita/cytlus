use super::*;

#[test]
fn owned_string_substring_plans_reject_corruption_before_generation() {
    let main = "import string; fn f(s: &string.String, lo: i64, hi: i64) { if let sub = s[lo..hi] { sub.len; } else {} } fn main() {}";
    for profile in PROFILES {
        for damage in 0..16 {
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
            let entry = facts.string_substrings[0];
            match damage {
                0 => facts.string_substrings.clear(),
                1 => facts.string_substrings.push(entry),
                2 => facts.string_substrings[0].0 = Span::new(0, 1),
                3 => facts.string_substrings[0].1.base = Span::new(0, 1),
                4 => facts.string_substrings[0].1.start = entry.1.end,
                5 => facts.string_substrings[0].1.end = entry.1.start,
                6 => facts.expression_types.retain(|(s, _)| *s != entry.1.base),
                7 => facts
                    .expression_types
                    .iter_mut()
                    .filter(|(s, _)| *s == entry.1.base)
                    .for_each(|(_, ty)| *ty = ResolvedType::Bool),
                8 => facts.expression_types.retain(|(s, _)| *s != entry.1.start),
                9 => facts
                    .expression_types
                    .iter_mut()
                    .filter(|(s, _)| *s == entry.1.end)
                    .for_each(|(_, ty)| *ty = ResolvedType::Bool),
                10 => facts
                    .expression_types
                    .push((entry.1.base, ResolvedType::Bool)),
                11 => facts.expression_types.retain(|(s, _)| *s != entry.1.end),
                12 => facts.takes_substring = false,
                13 => program.body_mut(None).string = None,
                14 => {
                    facts.string_substrings.clear();
                    program
                        .body_mut(None)
                        .body_analyses
                        .get_mut(other)
                        .string_substrings
                        .push(entry);
                }
                15 => facts.string_substrings.push((Span::new(0, 1), entry.1)),
                _ => unreachable!(),
            }
            let panic = catch_unwind(AssertUnwindSafe(|| program.check_string_plans()))
                .expect_err("corrupt substring plan must fail before generation");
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
fn owned_string_substring_plans_keep_generic_and_literal_body_identity() {
    let main = r#"import string; import alloc; import std;
        fn generic<T>(s: &string.String, tag: T) {
            if let sub = s[0..0] {} else {}
            let closure = fn() -> Unit {
                let mut a = alloc.fixed(1);
                match (string.create(&mut a, 0)) { std.Result::Ok(s) => { if let sub = s[0..0] {} else {} string.free(&mut a, s); }, std.Result::Err(_) => {}, };
                alloc.finish(a);
            };
        }
        fn call(s: &string.String) { generic::<i32>(&s, 0); generic::<bool>(&s, true); }
        fn main() {}"#;
    for profile in PROFILES {
        let (mut loaded, std) = load(main, profile);
        let mut program = analyze_loaded(&mut loaded, std).unwrap();
        program.check_string_plans();
        let mut counts = [0, 0];
        let bodies: Vec<_> = program
            .body_mut(None)
            .body_analyses
            .entries()
            .filter(|(body, _)| matches!(body.owner(), BodyOwner::Concrete(_)))
            .map(|(body, facts)| (body, facts.clone()))
            .collect();
        for (body, facts) in bodies {
            for &(site, plan) in &facts.string_substrings {
                assert_eq!(program.string_substring(body, site), Some(plan));
                counts[usize::from(matches!(body, BodyId::Literal { .. }))] += 1;
            }
        }
        assert_eq!(counts, [2, 2]);
    }
}
