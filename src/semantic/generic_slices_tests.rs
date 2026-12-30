//! 型仮引数に依存するスライス引数と、スライス引数の `for` での走査を確かめます。
use super::*;
use crate::TargetProfile;
use crate::diagnostic::Diagnostic as Reported;
use crate::modules::InMemoryModuleSource;
use crate::types::{EvaluationTempKind, ForEachSourcePlan};

const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];

fn compiled(main: &str, profile: TargetProfile) -> Result<String, Vec<Reported>> {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", main);
    crate::compile_program("main.cyt", &sources, profile).map_err(|failure| failure.diagnostics)
}

fn accepts(source: &str) -> [String; 2] {
    PROFILES.map(|profile| compiled(source, profile).unwrap_or_else(|e| panic!("{source}: {e:?}")))
}

/// `[|` と `|]` で囲んだ位置ごとに、診断が1件ずつ順に出ることを確かめます。
fn rejects(marked: &str, messages: &[&str]) {
    let (mut source, mut spans) = (String::new(), Vec::new());
    let mut rest = marked;
    while let Some((before, tail)) = rest.split_once("[|") {
        let (text, after) = tail.split_once("|]").unwrap();
        source += before;
        spans.push(Span::new(source.len(), source.len() + text.len()));
        source += text;
        rest = after;
    }
    source += rest;
    assert_eq!(spans.len(), messages.len(), "{marked}");
    let expected: Vec<_> = messages
        .iter()
        .zip(spans)
        .map(|(message, span)| Reported::new(*message, span))
        .collect();
    for profile in PROFILES {
        assert_eq!(
            compiled(&source, profile),
            Err(expected.clone()),
            "{source}"
        );
    }
}

mod walk {
    use super::*;

    const PREFIX: &str = "import std;
        struct Row { cells: [i32; 2], n: i32 }
        impl Row { fn total(self: &Row, xs: &[i32]) -> i32 { let mut t = self.n; for x in xs { t += x; } return t; } }
        fn item(x: &i32) {}
        fn item_mut(x: &mut i32) {}
        fn view(x: &[i32]) {}
        fn view_mut(x: &mut [i32]) {}
        fn fail() -> std.Result<Unit, i32> { return std.Result::<Unit, i32>::Err(1); }
        ";
    const HELD: &str = "cannot change, mutably borrow or move this place while `x` borrows it";

    #[test]
    fn slice_parameters_of_every_walkable_element_are_walked() {
        accepts(&format!(
            "{PREFIX}
            fn a(xs: &[i32]) {{ for x in xs {{ let y: i32 = x; }} }}
            fn b(xs: &mut [str]) {{ for x in xs {{ let y: str = x; }} xs[0] = \"\"; }}
            fn c(xs: &[(i32, bool)]) {{ for x in xs {{ let y: bool = x.1; }} }}
            fn d(xs: &[[i32; 2]]) {{ for x in xs {{ for y in x {{ item(&y); }} }} }}
            fn e(xs: &[Row]) {{ for x in xs {{ item(&x.cells[0]); }} }}
            fn f(xs: &[std.Option<Unit>]) {{ for x in xs {{}} }}
            fn g(xs: &[i32]) {{ for xs in xs {{ let y: i32 = xs; }} for x in (xs) {{ let xs = x; }} }}"
        ));
    }

    #[test]
    fn other_sources_and_elements_keep_their_diagnostics() {
        for (source, message) in [
            (
                "fn f(xs: &[c_char]) { for x in [|xs|] {} }",
                "C integer type `c_char` can only be used at the C boundary and in local variables; convert with `as`",
            ),
            (
                "fn f(xs: &[i32]) { for x in xs [|step|] 2 {} }",
                "`step` is only allowed after an integer range",
            ),
            (
                "fn f(xs: &[i32]) { for x in [|&|]xs {} }",
                "references are only allowed as call arguments",
            ),
            (
                "fn f(xs: &[i32]) { for x in xs[1[|..|]3] {} }",
                "subslice ranges are only allowed in slice arguments",
            ),
            (
                "fn f(xs: &[i32]) { for x in xs { [|x|] = 1; } }",
                "cannot assign to immutable variable `x`",
            ),
            (
                "fn f(xs: &[i32]) { let y = [|xs|]; }",
                "a slice parameter cannot be used as a value",
            ),
        ] {
            rejects(source, &[message]);
        }
    }

    #[test]
    fn changes_are_rejected_in_the_body_and_its_cleanup_on_every_exit() {
        for exit in ["", "continue;", "break;", "return;", "fail()?;"] {
            let (result, tail) = if exit.contains('?') {
                (
                    "-> std.Result<Unit, i32>",
                    "return std.Result::<Unit, i32>::Ok(());",
                )
            } else {
                ("", "")
            };
            for action in [
                "[|xs[0]|] = 1;",
                "[|xs[0]|] += 1;",
                "item_mut([|&mut xs[0]|]);",
                "view_mut([|&mut xs|]);",
                "view_mut([|&mut xs[0..0]|]);",
            ] {
                for action in [
                    action.to_owned(),
                    format!("defer {{ {action} }}"),
                    format!("for y in xs {{ {action} }}"),
                ] {
                    // 内側の走査も同じ場所を守るので、内側では診断が2件になる。
                    let inner = action.starts_with("for y");
                    let source = format!(
                        "{PREFIX}fn f(xs: &mut [i32]) {result} {{ for x in xs {{ {action} {exit} }} {tail} }}"
                    );
                    if inner {
                        rejects_twice(&source);
                    } else {
                        rejects(&source, &[HELD]);
                    }
                }
            }
        }
        rejects(
            &format!(
                "{PREFIX}fn f(rows: &mut [Row]) {{ for x in rows {{ [|rows[0].cells[1]|] = 1; }} }}"
            ),
            &[HELD],
        );
    }

    fn rejects_twice(marked: &str) {
        let (before, tail) = marked.split_once("[|").unwrap();
        let (text, after) = tail.split_once("|]").unwrap();
        let source = format!("{before}{text}{after}");
        let span = Span::new(before.len(), before.len() + text.len());
        let expected = [HELD.to_owned(), HELD.replace("`x`", "`y`")]
            .map(|message| Reported::new(message, span));
        for profile in PROFILES {
            assert_eq!(
                compiled(&source, profile),
                Err(expected.to_vec()),
                "{source}"
            );
        }
    }

    #[test]
    fn reads_and_other_places_stay_usable_and_the_loan_ends_with_the_loop() {
        accepts(&format!(
            "{PREFIX}
            fn f(xs: &mut [i32], ys: &mut [i32], n: &mut i32) -> std.Result<Unit, i32> {{
                for x in xs {{
                    defer item_mut(&mut n);
                    item(&xs[0]); view(&xs); view(&xs[0..1]);
                    ys[0] = xs[0] + x; ys[0] += 1; item_mut(&mut ys[0]); view_mut(&mut ys);
                    for y in xs {{ n += y; }}
                    if xs.len == 1 {{ continue; }}
                    if xs.len == 2 {{ break; }}
                    if xs.len == 3 {{ return std.Result::<Unit, i32>::Ok(()); }}
                    fail()?;
                }}
                xs[0] = 1; item_mut(&mut xs[0]); view_mut(&mut xs);
                for x in xs {{}}
                return std.Result::<Unit, i32>::Ok(());
            }}
            fn main() {{ let r = Row {{ cells: [1, 2], n: 0 }}; r.total(&r.cells); }}"
        ));
    }

    #[test]
    fn the_plan_and_the_output_keep_only_an_index() {
        let source = "#[export] fn root() -> i32 { let a: [i32; 2] = [4, 7]; return f(&a); }
            fn f(xs: &[i32]) -> i32 { let mut t = 0; for x in xs { t += x; } return t; }";
        let mut parser = crate::parser::Parser::new(crate::lexer::Lexer::new(source.to_owned()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty());
        let model = analyze_semantics(&program).unwrap();
        let [(site, ResolvedType::Slice { element, .. })] = model.foreach_sources() else {
            panic!("{:?}", model.foreach_sources())
        };
        let plan = model.foreach_plan_at(*site).unwrap();
        let ForEachSourcePlan::Slice {
            element: planned,
            index,
        } = &plan.source
        else {
            panic!("{plan:?}")
        };
        assert_eq!((planned, &plan.binding.ty), (&**element, &**element));
        let own: Vec<_> = model
            .evaluation_temp_requests()
            .iter()
            .filter(|request| request.key == *index || request.key == plan.binding.key)
            .map(|request| (request.key, request.ty.clone(), request.kind))
            .collect();
        let i64_type = ResolvedType::Int {
            width: IntWidth::W64,
            signed: true,
        };
        assert_eq!(
            own,
            [
                (*index, i64_type, EvaluationTempKind::Value),
                (
                    plan.binding.key,
                    (**element).clone(),
                    EvaluationTempKind::Value
                )
            ]
        );
        for c in accepts(source) {
            let body = c.rsplit_once("static i32 f(").unwrap().1;
            let slices = body.lines().filter(|line| line.contains("cytlus_slice_"));
            assert_eq!(slices.count(), 1, "only the parameter: {body}");
            assert!(!body.contains("cytlus_array_"), "{body}");
            assert!(!body.contains("alloc"), "{body}");
        }
    }
}
