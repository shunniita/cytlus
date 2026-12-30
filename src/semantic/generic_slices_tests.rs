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

mod declare {
    use super::*;

    const TYPES: &str = "import std;
        struct Tag<T> { n: i32 }
        struct Pair<T> { n: i32, value: T }
        enum Choice<T> { One(T), None }
        #[move] struct Owned { n: i32 }
        ";

    #[test]
    fn dependent_elements_are_declared_and_called_with_explicit_arguments() {
        for reference in ["&", "&mut "] {
            for element in [
                "T",
                "[T; 2]",
                "std.Option<T>",
                "Tag<T>",
                "Pair<T>",
                "Choice<[T; 2]>",
            ] {
                accepts(&format!(
                    "{TYPES}fn f<T>(xs: {reference}[{element}]) -> i64 {{ return xs.len; }}"
                ));
            }
        }
        accepts(&format!(
            "{TYPES}
            fn len<T>(xs: &[T]) -> i64 {{ return xs.len; }}
            fn put<T: Copy>(xs: &mut [T], v: T) {{ xs[0] = v; }}
            fn rows<T>(xs: &[[T; 2]]) -> i64 {{ return xs.len; }}
            fn tags<T>(xs: &[Tag<T>]) -> i32 {{ return xs[0].n; }}
            fn options<T>(xs: &[std.Option<T>]) -> i64 {{ return xs.len; }}
            fn with<T, U>(xs: &[T], u: U) -> i64 {{ let kept = u; return xs.len; }}
            fn forward<T>(xs: &mut [T]) -> i64 {{ return len::<T>(&xs) + len::<T>(&xs[0..1]); }}
            fn main() {{
                let mut a: [i32; 2] = [1, 2];
                let m: [[u8; 2]; 1] = [[1, 2]];
                let t: [Tag<Owned>; 1] = [Tag::<Owned> {{ n: 3 }}];
                let o: [std.Option<Unit>; 1] = [std.Option::<Unit>::None()];
                len::<i32>(&a); len::<i32>(&a[1..1]); len::<[u8; 2]>(&m); rows::<u8>(&m); tags::<Owned>(&t);
                put::<i32>(&mut a, 3); forward::<i32>(&mut a); options::<Unit>(&o);
                with::<i32, Unit>(&a, ()); with::<i32, Owned>(&a, Owned {{ n: 1 }}); put(&mut a, 4i32);
            }}"
        ));
        accepts(
            "extern \"C\" fn write(xs: &[u8], #[length_of(xs)] n: i32) -> i32;
            fn f<T: Copy>(xs: &[T], b: &[u8]) -> i32 { let x = xs[0]; return write(&b); }
            fn main() { let b: [u8; 1] = [1]; f::<u8>(&b, &b); }",
        );
    }

    #[test]
    fn tuples_and_other_positions_keep_their_diagnostics() {
        const PARAMETER: &str = "reference types are only allowed as function parameter types";
        for (source, messages) in [
            (
                "fn f<T>(xs: &[[|(T, i32)|]]) {}",
                &["tuple types with generic parameters are not supported"][..],
            ),
            (
                "fn f<T>(xs: &[[|Unit|]]) {}",
                &["`Unit` is not allowed in this type position"],
            ),
            ("struct S<T> { xs: [|&|][T] }", &[PARAMETER]),
            ("fn f<T>() -> [|&|][T] {}", &[PARAMETER]),
            ("fn f<T>(g: fn([|&|][T]) -> Unit) {}", &[PARAMETER]),
            (
                "fn f<T>() { let g = fn(xs: [|&|][T]) -> Unit {}; }",
                &[PARAMETER],
            ),
            (
                "fn f<T>(xs: &[T]) { let y = [|xs|]; }",
                &["a slice parameter cannot be used as a value"],
            ),
            (
                "fn f<T>(xs: [T[|]|]) {}",
                &["expected `;` after the array element type, found `]`"],
            ),
            (
                "#[export] fn [|f|]<T>(xs: &[T]) {}",
                &["generic functions cannot be exported"],
            ),
            (
                "extern \"C\" fn f[|<|]T>(xs: &[T]);",
                &["external functions cannot declare type parameters"],
            ),
        ] {
            rejects(source, messages);
        }
        rejects(
            "const fn f<[|T|]>(xs: [|&[T]|]) -> i32 { return 1; }",
            &[
                "const functions cannot have type parameters",
                "const function parameter type must be a concrete integer or bool",
            ],
        );
    }

    #[test]
    fn elements_that_may_move_cannot_be_read_replaced_or_walked() {
        const READ: &str = "cannot move an element out of an array";
        for element in ["T", "[T; 2]", "std.Option<T>", "Pair<T>"] {
            for (body, message) in [
                ("let x = [|xs[0]|];", READ),
                ("[|xs[0]|] = v;", "cannot replace a move array element"),
                ("for x in [|xs|] {}", READ),
            ] {
                rejects(
                    &format!("{TYPES}fn f<T>(xs: &mut [{element}], v: {element}) {{ {body} }}"),
                    &[message],
                );
                let copied = body.replace("[|", "").replace("|]", "");
                accepts(&format!(
                    "{TYPES}fn f<T: Copy>(xs: &mut [{element}], v: {element}) {{ {copied} }}"
                ));
            }
        }
        accepts(&format!(
            "{TYPES}fn f<T>(xs: &mut [Tag<T>], v: Tag<T>) {{ let x = xs[0]; xs[0] = v; for y in xs {{ let n = y.n; }} }}"
        ));
    }

    #[test]
    fn substituted_elements_and_arguments_are_checked_separately() {
        const UNIT: &str = "`Unit` is not allowed in this type position";
        for reference in ["&", "&mut "] {
            rejects(
                &format!(
                    "fn f<T: Copy>(xs: {reference}[T]) {{}} fn main() {{ let mut a: [i32; 1] = [1]; f::[|<Unit>|]({reference}a); }}"
                ),
                &[UNIT],
            );
        }
        for (argument, message) in [
            (
                "[|(i32, i32)|]",
                "tuple types are only supported in ordinary value declarations",
            ),
            (
                "[|c_char|]",
                "C integer type `c_char` can only be used at the C boundary and in local variables; convert with `as`",
            ),
        ] {
            rejects(
                &format!(
                    "fn f<T>(xs: &[T]) {{}} fn main() {{ let a: [i32; 1] = [1]; f::<{argument}>(&a); }}"
                ),
                &[message],
            );
        }
        rejects(
            "fn f<T: Ord>(xs: &[T]) {} fn main() { let a: [bool; 1] = [true]; [|f::<bool>(&a)|]; }",
            &["`bool` does not satisfy built-in bound `Ord`"],
        );
        rejects(
            "fn f<T: Copy>(xs: &[T]) {} fn main() { let a: [i32; 1] = [1]; f::<u8>([|&a|]); }",
            &["expected `&[u8]`, found `&[i32]`"],
        );
        rejects(
            "fn g(xs: &[i32]) {} fn f<T: Copy>(xs: &[T]) { g([|&xs|]); } fn main() { let a: [i32; 1] = [1]; f::<i32>(&a); }",
            &["expected `&[i32]`, found `&[T]`"],
        );
    }

    #[test]
    fn move_elements_are_reported_at_the_declaration_with_the_request() {
        let source = "#[move] struct M { n: i32 } fn f<T>(xs: &[|[T]|]) {} fn g<T>(xs: &[|[T]|]) { f::<T>(&xs); } fn main() { let a: [i32; 1] = [1]; g::<M>(&a); }";
        let plain = source.replace("[|", "").replace("|]", "");
        let message = |name: &str, call: &str| {
            let column = plain.find(call).unwrap() + 1;
            format!(
                "array element types cannot contain move types (in {name}::<M>, requested at main.cyt:1:{column})"
            )
        };
        rejects(
            source,
            &[&message("f", "f::<T>(&xs)"), &message("g", "g::<M>(&a)")],
        );
    }
}

mod elements {
    use super::*;

    const TYPES: &str = "import std;
        struct Tag<T> { n: i32 }
        struct Pair<T> { n: i32, value: T }
        fn item<T>(x: &T) {}
        fn item_mut<T>(x: &mut T) {}
        fn number(x: &i32) {}
        ";

    #[test]
    fn elements_that_may_move_can_still_be_measured_lent_and_partly_read() {
        for (element, body) in [
            ("T", "item::<T>(&xs[0]); item_mut::<T>(&mut xs[1]);"),
            ("[T; 2]", "item::<T>(&xs[0][1]);"),
            ("std.Option<T>", "item::<std.Option<T>>(&xs[0]);"),
            (
                "Pair<T>",
                "let n: i32 = xs[0].n; xs[0].n += 1; number(&xs[0].n); item::<T>(&xs[0].value);",
            ),
        ] {
            accepts(&format!(
                "{TYPES}fn len<T>(xs: &[{element}]) -> i64 {{ return xs.len; }}
                fn f<T>(xs: &mut [{element}]) -> i64 {{ {body} return len::<T>(&xs) + len::<T>(&xs[0..1]); }}"
            ));
        }
        rejects(
            &format!("{TYPES}fn f<T>(xs: &[Pair<T>]) -> T {{ return [|xs[0].value|]; }}"),
            &["cannot move a field out of a struct"],
        );
    }

    /// `&[E; 2]` と `&[E]` で同じ本体を書き、位置をそろえた診断まで比べます。
    #[test]
    fn every_bound_allows_the_same_operations_as_a_fixed_array_reference() {
        let bounds = [
            "",
            "Copy",
            "Eq",
            "Ord",
            "Add",
            "Copy + Eq",
            "Copy + Ord",
            "Copy + Add",
            "Copy + Neg",
            "Copy + Float",
        ];
        let bodies = [
            "let x = xs[0];",
            "xs[0] = v;",
            "xs[0] = xs[1];",
            "xs[0] += v;",
            "let x = xs[0] + v;",
            "let x = -xs[0];",
            "let x = xs[0] == v;",
            "let x = xs[0] < xs[1];",
            "item::<T>(&xs[0]);",
            "item_mut::<T>(&mut xs[0]);",
            "let x = xs[true];",
        ];
        let (mut accepted, mut rejected) = (0, 0);
        for bound in bounds {
            let bound = if bound.is_empty() {
                String::new()
            } else {
                format!(": {bound}")
            };
            for reference in ["&", "&mut "] {
                for body in bodies {
                    let source = |ty: &str| {
                        format!("{TYPES}fn f<T{bound}>(v: T, xs: {reference}{ty}) {{ {body} }}")
                    };
                    let (array, slice) = (source("[T; 2]"), source("[T   ]"));
                    assert_eq!(array.len(), slice.len());
                    for profile in PROFILES {
                        let [array_result, slice_result] =
                            [&array, &slice].map(|source| compiled(source, profile).err());
                        assert_eq!(slice_result, array_result, "{slice}");
                        if slice_result.is_some() {
                            rejected += 1
                        } else {
                            accepted += 1
                        }
                    }
                }
            }
        }
        // `Copy` なしの4境界は要素の参照だけ（共有1・可変2）を許す。`Copy` は7通りで、
        // `Eq` が2、`Ord` が4、`Add` が3、`Neg` が2通りを加える。
        let combinations = 4 * 3 + 7 + 9 + 11 + 10 + 9 + 7;
        assert_eq!(accepted, combinations * PROFILES.len());
        assert_eq!(accepted + rejected, 10 * 2 * 11 * PROFILES.len());
    }
}

mod infer {
    use super::*;

    const PREFIX: &str = "import std; import array; import alloc;
        struct Row { cells: [i32; 3], n: i32 }
        #[move] struct Owned { n: i32 }
        fn len<T>(xs: &[T]) -> i64 { return xs.len; }
        fn put<T: Copy>(xs: &mut [T], v: T) { xs[0] = v; }
        fn rows<T>(xs: &[[T; 2]]) -> i64 { return xs.len; }
        fn options<T>(xs: &[std.Option<T>]) -> i64 { return xs.len; }
        fn both<T, U>(xs: &[T], ys: &mut [U]) -> i64 { return xs.len + ys.len; }
        fn with<T, U>(xs: &[T], u: U) -> i64 { let kept = u; return xs.len; }
        ";

    #[test]
    fn inferred_calls_generate_the_same_c_as_explicit_calls() {
        for (parameters, values, call, arguments) in [
            (
                "a: [i32; 3]",
                "let a: [i32; 3] = [1, 2, 3]; caller(a);",
                "len@(&a)",
                "i32",
            ),
            (
                "a: [i32; 3]",
                "let a: [i32; 3] = [1, 2, 3]; caller(a);",
                "len@(&a[0..2])",
                "i32",
            ),
            (
                "a: [i32; 3]",
                "let a: [i32; 3] = [1, 2, 3]; caller(a);",
                "len@(&a[1..1])",
                "i32",
            ),
            (
                "r: &Row",
                "let mut r = Row { cells: [1, 2, 3], n: 4 }; caller(&r);",
                "len@(&r.cells)",
                "i32",
            ),
            (
                "r: &mut Row",
                "let mut r = Row { cells: [1, 2, 3], n: 4 }; caller(&mut r);",
                "put@(&mut r.cells[1..3], r.n)",
                "i32",
            ),
            (
                "rs: &[Row]",
                "let q: [Row; 1] = [Row { cells: [1, 2, 3], n: 4 }]; caller(&q);",
                "len@(&rs[0].cells)",
                "i32",
            ),
            (
                "m: [[u8; 2]; 3]",
                "caller([[1, 2], [3, 4], [5, 6]]);",
                "len@(&m)",
                "[u8; 2]",
            ),
            (
                "m: [[u8; 2]; 3]",
                "caller([[1, 2], [3, 4], [5, 6]]);",
                "len@(&m[1])",
                "u8",
            ),
            (
                "m: [[u8; 2]; 3]",
                "caller([[1, 2], [3, 4], [5, 6]]);",
                "rows@(&m)",
                "u8",
            ),
            (
                "o: [std.Option<str>; 1]",
                "caller([std.Option::<str>::Some(\"a\")]);",
                "options@(&o)",
                "str",
            ),
            (
                "o: [std.Option<Unit>; 1]",
                "caller([std.Option::<Unit>::None()]);",
                "options@(&o)",
                "Unit",
            ),
            (
                "xs: &[f64]",
                "let mut x: [f64; 2] = [0.5, 1.5]; caller(&x);",
                "len@(&xs)",
                "f64",
            ),
            (
                "xs: &mut [f64]",
                "let mut x: [f64; 2] = [0.5, 1.5]; caller(&mut x);",
                "len@(&xs)",
                "f64",
            ),
            (
                "xs: &mut [f64]",
                "let mut x: [f64; 2] = [0.5, 1.5]; caller(&mut x);",
                "put@(&mut xs, 1.5)",
                "f64",
            ),
            (
                "xs: &mut [f64]",
                "let mut x: [f64; 2] = [0.5, 1.5]; caller(&mut x);",
                "put@(&mut xs[0..1], 1.5)",
                "f64",
            ),
            (
                "xs: &array.Array<bool>",
                "let mut s = array.fixed::<bool>(2); let std.Result::Ok(q) = array.create(&mut s, 2) else { return; }; let mut p = q; array.push(&mut s, &mut p, true); caller(&p); array.free(&mut s, p); array.finish(s);",
                "len@(&xs)",
                "bool",
            ),
            (
                "xs: &array.Array<bool>",
                "let mut s = array.fixed::<bool>(2); let std.Result::Ok(p) = array.create(&mut s, 2) else { return; }; caller(&p); array.free(&mut s, p); array.finish(s);",
                "len@(&xs)",
                "bool",
            ),
            (
                "xs: &array.Array<bool>",
                "let mut s = array.fixed::<bool>(2); let std.Result::Ok(p) = array.create(&mut s, 2) else { return; }; caller(&p); array.free(&mut s, p); array.finish(s);",
                "len@(&xs[0..0])",
                "bool",
            ),
            (
                "xs: &mut array.Array<bool>",
                "let mut s = array.fixed::<bool>(2); let std.Result::Ok(q) = array.create(&mut s, 2) else { return; }; let mut p = q; array.push(&mut s, &mut p, true); caller(&mut p); array.free(&mut s, p); array.finish(s);",
                "put@(&mut xs[0..xs.len], true)",
                "bool",
            ),
            (
                "b: &mut alloc.Block",
                "let mut s = alloc.fixed(4); let std.Result::Ok(q) = s.alloc(2) else { return; }; let mut p = q; caller(&mut p); s.free(p); alloc.finish(s);",
                "len@(&b)",
                "u8",
            ),
            (
                "b: &mut alloc.Block",
                "let mut s = alloc.fixed(4); let std.Result::Ok(q) = s.alloc(2) else { return; }; let mut p = q; caller(&mut p); s.free(p); alloc.finish(s);",
                "put@(&mut b[0..1], 7)",
                "u8",
            ),
            ("s: str", "caller(\"abc\");", "len@(&s.bytes)", "u8"),
            ("s: str", "caller(\"abc\");", "len@(&s.bytes[0..1])", "u8"),
            (
                "xs: &[i32], ys: &mut [str]",
                "let mut y: [str; 1] = [\"a\"]; let x: [i32; 2] = [1, 2]; caller(&x, &mut y);",
                "both@(&xs, &mut ys)",
                "i32, str",
            ),
            (
                "xs: &[i32]",
                "let x: [i32; 2] = [1, 2]; caller(&x);",
                "with@(&xs, ())",
                "i32, Unit",
            ),
            (
                "xs: &[i32], o: Owned",
                "let x: [i32; 2] = [1, 2]; caller(&x, Owned { n: 1 });",
                "with@(&xs, o)",
                "i32, Owned",
            ),
        ] {
            let source = |arguments: &str| {
                let call = call.replace('@', arguments);
                format!(
                    "{PREFIX}fn caller({parameters}) {{ {call}; }} #[export] fn root() {{ {values} }}"
                )
            };
            let (inferred, explicit) = (source(""), source(&format!("::<{arguments}>")));
            let c = accepts(&inferred);
            assert!(
                c[0].contains("cytlus_generic_fn_"),
                "the call must be reachable: {call}"
            );
            assert_eq!(c, accepts(&explicit), "{call}");
        }
    }

    #[test]
    fn exported_callers_generate_the_same_c_as_explicit_calls() {
        let source = |a: &str, b: &str, c: &str| {
            format!(
                "fn last<T: Copy>(xs: &[T]) -> T {{ return xs[xs.len - 1]; }}
                fn fill<T: Copy>(xs: &mut [T], v: T) {{ for i in 0..xs.len {{ xs[i] = v; }} }}
                fn tail<T: Copy>(xs: &mut [T], v: T) -> T {{ fill{a}(&mut xs[1..xs.len], v); return last{a}(&xs); }}
                #[export] fn root(v: i32) -> i32 {{
                    let mut a: [i32; 3] = [1, 2, 3]; let s = \"abc\";
                    return tail{b}(&mut a, v) + (last{c}(&s.bytes[0..2]) as i32);
                }}"
            )
        };
        assert_eq!(
            accepts(&source("", "", "")),
            accepts(&source("::<T>", "::<i32>", "::<u8>"))
        );
    }

    /// 呼び出し先を最後に置き、呼び出し側の位置をそろえて診断を比べます。
    #[test]
    fn calls_are_checked_like_calls_with_the_element_written_out() {
        let callee = |parameters: &str, element: &str| {
            format!(
                " fn len{parameters}(xs: &[{element}]) -> i64 {{ return xs.len; }}
                fn pair{parameters}(xs: &mut [{element}], ys: &[{element}]) {{}}
                fn part{parameters}(xs: &mut [{element}], y: &{element}) {{}}
                fn twice{parameters}(xs: &mut [{element}], ys: &mut [{element}]) {{}}
                fn main() {{}}"
            )
        };
        let mut rejected = 0;
        let calls = [
            ("a: [i32; 3]", "len(&a);"),
            ("a: [i32; 3]", "len(&a[true..1]);"),
            ("a: [i32; 3]", "len(&a[0..true]);"),
            ("a: [i32; 3]", "len(&a[-1..1]);"),
            ("a: [i32; 3]", "len(&a[2..1]);"),
            ("a: [i32; 3]", "len(&a[0..4]);"),
            ("a: [i32; 3]", "len(&a[0..missing]);"),
            ("a: [i32; 3]", "len(&mut a);"),
            ("a: [i32; 3]", "len(a);"),
            ("a: [i32; 3]", "len(&[1, 2]);"),
            ("a: [i32; 3]", "len(&missing);"),
            ("a: i32", "len(&a);"),
            ("a: i32", "len(&a[0..1]);"),
            ("a: i32", "len(&a[true..1]);"),
            ("s: str", "len(&s);"),
            ("r: &mut [i32]", "pair(&mut r, &r);"),
            ("r: &mut [i32]", "pair(&mut r[0..1], &r[1..2]);"),
            ("r: &mut [i32]", "part(&mut r, &r[0]);"),
            ("r: &mut [i32]", "twice(&mut r, &mut r);"),
            (
                "r: &mut [i32], q: &mut [i32]",
                "twice(&mut r, &mut q); pair(&mut r, &q); part(&mut q, &r[0]);",
            ),
            ("r: &mut [i32]", "part(&mut r, &r[len(&r) - 1]);"),
            ("r: &[i32]", "pair(&mut r, &r);"),
            ("b: array.Array<i32>", "let c = b; len(&b);"),
            ("b: &mut array.Array<i32>", "pair(&mut b, &b);"),
            (
                "b: &mut array.Array<i32>",
                "array.clear(&mut b); pair(&mut b, &b[0..0]);",
            ),
            (
                "b: &mut array.Array<i32>, c: &array.Array<i32>",
                "pair(&mut b, &c);",
            ),
            (
                "b: &mut array.Array<i32>",
                "for x in b { twice(&mut b, &mut b); }",
            ),
            ("s: str", "len(&s.bytes);"),
            ("s: str", "len(&s.bytes[true..1]);"),
            ("s: str", "len(&s.bytes[2..1]);"),
            ("s: str", "len(&s.bytes[-1..1]);"),
            ("s: str", "len(&mut s.bytes);"),
            ("s: str", "len(&\"abc\".bytes);"),
            ("s: str", "len(&\"abc\".bytes[true..1]);"),
            ("s: str", "twice(&mut s.bytes, &s.bytes);"),
            ("s: str, r: &mut [u8]", "pair(&s.bytes, &r);"),
            ("s: str, r: &mut [u8]", "pair(&mut r, &s.bytes[0..1]);"),
        ];
        for (parameters, call) in calls {
            let source = |type_parameters: &str, element: &str| {
                format!(
                    "import array; fn caller({parameters}) {{ {call} }}{}",
                    callee(type_parameters, element)
                )
            };
            let element = if parameters.starts_with("s: str") {
                "u8"
            } else {
                "i32"
            };
            for profile in PROFILES {
                let concrete = compiled(&source("", element), profile).err();
                let generic = compiled(&source("<T>", "T"), profile).err();
                assert_eq!(generic, concrete, "{parameters}: {call}");
                rejected += usize::from(generic.is_some());
            }
        }
        let accepted = 5;
        assert_eq!(rejected, (calls.len() - accepted) * PROFILES.len());
    }

    #[test]
    fn failed_inference_reports_each_mistake_once() {
        for (body, messages) in [
            (
                "let a: [i32; 1] = [1]; put([|&a|], 2);",
                &["reference argument access does not match the parameter"][..],
            ),
            (
                "let mut a: [i32; 1] = [1]; put(&mut a, [|2u8|]);",
                &[
                    "conflicting types for type parameter `T` of `put`: `i32` from argument 1, `u8` from argument 2",
                ],
            ),
            (
                "let mut a: [i32; 1] = [1]; put(&mut a, [|()|]);",
                &[
                    "conflicting types for type parameter `T` of `put`: `i32` from argument 1, `Unit` from argument 2",
                ],
            ),
            (
                "let a: [i32; 1] = [1]; rows([|&a|]);",
                &["expected `&[[T; 2]]`, found `&[i32]`"],
            ),
            (
                "let a: [[i32; 3]; 1] = [[1, 2, 3]]; rows([|&a|]);",
                &["expected `&[[i32; 2]]`, found `&[[i32; 3]]`"],
            ),
            (
                "let a: [i32; 1] = [1]; options([|&a[0..1]|]);",
                &["expected `&[std.Option<T>]`, found `&[i32]`"],
            ),
            (
                "let a: [i32; 1] = [1]; len::<u8>([|&a|]);",
                &["expected `&[u8]`, found `&[i32]`"],
            ),
            (
                "let a: [(i32, i32); 1] = [(1, 2)]; [|len|](&a);",
                &["tuple types are only supported in ordinary value declarations"],
            ),
            (
                "let a: [c_char; 1] = [b'A' as c_char]; [|len|](&a);",
                &[
                    "C integer type `c_char` can only be used at the C boundary and in local variables; convert with `as`",
                ],
            ),
            (
                "let mut s = \"abc\"; put([|&mut s.bytes|], 1);",
                &["the bytes of a `str` cannot be modified"],
            ),
        ] {
            rejects(&format!("{PREFIX}fn main() {{ {body} }}"), messages);
        }
        for range in ["", "[0..1]", "[2..1]", "[true..1]"] {
            rejects(
                &format!("{PREFIX}fn main() {{ let s = \"abc\"; rows([|&s.bytes{range}|]); }}"),
                &["expected `&[[T; 2]]`, found `&[u8]`"],
            );
        }
        for (call, message) in [
            (
                "same(&s.bytes, [|1i32|])",
                "`u8` from argument 1, `i32` from argument 2",
            ),
            (
                "same(&s.bytes[0..1], [|1i32|])",
                "`u8` from argument 1, `i32` from argument 2",
            ),
            (
                "after(1i32, [|&s.bytes|])",
                "`i32` from argument 1, `u8` from argument 2",
            ),
            (
                "after(1i32, [|&s.bytes[0..1]|])",
                "`i32` from argument 1, `u8` from argument 2",
            ),
        ] {
            let name = call.split_once('(').unwrap().0;
            rejects(
                &format!(
                    "fn same<T>(xs: &[T], v: T) {{}} fn after<T>(v: T, xs: &[T]) {{}}
                    fn main() {{ let s = \"abc\"; {call}; }}"
                ),
                &[&format!(
                    "conflicting types for type parameter `T` of `{name}`: {message}"
                )],
            );
        }
        rejects(
            &format!("{PREFIX}fn f(xs: &array.Array<Unit>) {{ [|len|](&xs); }} fn main() {{}}"),
            &["`Unit` is not allowed in this type position"],
        );
    }

    /// 型引数が不適格でも、スライスとして正しい実引数には診断を重ねません。
    #[test]
    fn rejected_type_arguments_leave_valid_slice_arguments_alone() {
        const UNIT: &str = "`Unit` is not allowed in this type position";
        const ORD: &str = "`bool` does not satisfy built-in bound `Ord`";
        let callees = "import array; fn len<T>(xs: &[T], ys: &[i32]) {} fn top<T: Ord>(xs: &[T], ys: &[i32]) {}
            fn put<T>(xs: &mut [T], ys: &[i32]) {}";
        for place in ["a", "a[0..1]", "xs", "xs[0..1]", "o", "o[0..0]"] {
            for (call, message) in [
                (format!("len::[|<Unit>|](&{place}, &b[0..1])"), UNIT),
                (format!("put::[|<Unit>|](&mut {place}, &b)"), UNIT),
                (format!("[|top::<bool>(&{place}, &b)|]"), ORD),
            ] {
                rejects(
                    &format!(
                        "{callees} fn f(b: &[i32], xs: &mut [i32], o: &mut array.Array<i32>) {{ let mut a: [i32; 2] = [1, 2]; {call}; }} fn main() {{}}"
                    ),
                    &[message],
                );
            }
        }
        // 型引数や置き換えた要素型そのものが使えない場合も同じである。
        for (argument, message) in [
            (
                "(i32, i32)",
                "tuple types are only supported in ordinary value declarations",
            ),
            (
                "c_char",
                "C integer type `c_char` can only be used at the C boundary and in local variables; convert with `as`",
            ),
        ] {
            for place in [
                "a",
                "a[0..1]",
                "xs",
                "xs[0..1]",
                "o[0..0]",
                "s.bytes",
                "s.bytes[0..1]",
            ] {
                rejects(
                    &format!(
                        "{callees} fn f(xs: &[i32], o: &array.Array<i32>, s: str) {{ let a: [i32; 2] = [1, 2]; len::<[|{argument}|]>(&{place}, &xs[0..1]); }} fn main() {{}}"
                    ),
                    &[message],
                );
            }
        }
        for place in ["a[0..1]", "xs[0..1]", "s.bytes"] {
            let source = format!(
                "#[move] struct M {{ n: i32 }} fn len<T>(xs: &[|[T]|]) {{}}
                fn f(xs: &[i32], s: str) {{ let a: [i32; 2] = [1, 2]; len::<M>(&{place}); }} fn main() {{}}"
            );
            let line = source.lines().nth(1).unwrap();
            let column = line.find("len::<M>").unwrap() + 1;
            rejects(
                &source,
                &[&format!(
                    "array element types cannot contain move types (in len::<M>, requested at main.cyt:2:{column})"
                )],
            );
        }
        // 文字列のバイト列は別の経路で検査するので、2つ目の仮引数と個数の違いも含めて確かめる。
        let bytes = "fn see<T: Float>(xs: &[T], ys: &[u8]) {} fn len<T>(xs: &[T], ys: &[u8]) {}";
        const FLOAT: &str = "`u8` does not satisfy built-in bound `Float`";
        const COUNT: &str = "expected 1 type argument(s), found 2";
        for place in ["s.bytes", "s.bytes[0..1]", "o.bytes", "o.bytes[0..1]"] {
            for (call, message) in [
                (format!("len::[|<Unit>|](&{place}, &{place})"), UNIT),
                (format!("[|see::<u8>(&{place}, &{place})|]"), FLOAT),
                (format!("len::[|<u8, u8>|](&{place}, &{place})"), COUNT),
            ] {
                rejects(
                    &format!(
                        "import string; {bytes} fn f(s: str, o: &string.String) {{ defer {{ {call}; }} }} fn main() {{}}"
                    ),
                    &[message],
                );
            }
        }
        rejects(
            &format!(
                "{bytes} fn f(s: str) {{ len::[|<Unit>|](&s.bytes[[|true|]..1], &s.bytes); }} fn main() {{}}"
            ),
            &[UNIT, "a subslice endpoint does not accept `bool`"],
        );
        // 型引数と関係のない誤りは残す。
        for (argument, message) in [
            ("&[|missing|]", "undefined variable `missing`"),
            (
                "&a[0..[|true|]]",
                "a subslice endpoint does not accept `bool`",
            ),
            (
                "[|&n|]",
                "slice argument requires an array place or slice parameter",
            ),
        ] {
            rejects(
                &format!(
                    "{callees} fn f(a: [i32; 2], n: i32) {{ len::[|<Unit>|]({argument}, &a); }} fn main() {{}}"
                ),
                &[UNIT, message],
            );
        }
    }

    /// 借用できないバイト列からは型引数を決めないので、境界違反や矛盾を重ねません。
    #[test]
    fn invalid_byte_borrows_report_only_their_own_mistake() {
        const ACCESS: &str = "reference argument access does not match the parameter";
        const FIXED: &str = "the bytes of a `str` cannot be modified";
        const TEMPORARY: &str = "bind the `str` to a variable before borrowing its bytes";
        for (callee, argument, message) in [
            ("put", "[|&s.bytes|]", ACCESS),
            ("put", "[|&mut s.bytes|]", FIXED),
            ("see", "[|&mut s.bytes|]", FIXED),
            ("see", "[|&\"abc\".bytes|]", TEMPORARY),
            (
                "see",
                "&s.bytes[[|true|]..1]",
                "a subslice endpoint does not accept `bool`",
            ),
            (
                "see",
                "&s.bytes[[|-1|]..1]",
                "subslice endpoint `-1` cannot be negative",
            ),
        ] {
            for (bound, value) in [("Float", "1.5"), ("Copy", "1i32")] {
                rejects(
                    &format!(
                        "fn see<T: {bound}>(xs: &[T], v: T) {{}} fn put<T: {bound}>(xs: &mut [T], v: T) {{}}
                        fn main() {{ let mut s = \"abc\"; {callee}({argument}, {value}); }}"
                    ),
                    &[message],
                );
            }
        }
    }

    #[test]
    fn modules_traits_and_owned_strings_use_dependent_slices() {
        let library = "pub trait Score { fn score(x: Self) -> i32; }
            impl Score for i32 { fn score(x: i32) -> i32 { return x * 2; } }
            pub struct Pair<T> { n: i32, value: T }
            struct Secret { n: i32 }
            pub fn total<T: Copy + Score>(xs: &[T], f: fn(i32) -> i32) -> i32 {
                let mut t = 0; for x in xs { t += f(Score::<T>::score(x)); } return t;
            }
            pub fn len<T>(xs: &[Pair<T>]) -> i64 { return xs.len; }
            pub fn set<T: Copy>(xs: &mut [T], v: T) { for i in 0..xs.len { xs[i] = v; } }";
        let main = "import lib; import string;
            fn bytes(s: &string.String) -> i64 { return count(&s.bytes) + count(&s.bytes[0..1]); }
            fn count<T>(xs: &[T]) -> i64 { return xs.len; }
            #[export] fn root() -> i32 {
                let mut a: [i32; 2] = [1, 2]; let p: [lib.Pair<str>; 1] = [lib.Pair::<str> { n: 1, value: \"a\" }];
                lib.set(&mut a[0..1], 5);
                return lib.total(&a, fn(x: i32) -> i32 { return x + 1; }) + (lib.len(&p) as i32);
            }";
        let compile = |library: &str, profile| {
            let mut sources = InMemoryModuleSource::new();
            sources.add_file("main.cyt", main);
            sources.add_file("lib.cyt", library);
            crate::compile_program("main.cyt", &sources, profile).map_err(|e| e.diagnostics)
        };
        let leaks = format!(
            "{library} pub fn leak<T>(xs: &[Secret], v: T) {{}} pub fn nested<T>(xs: &[Pair<[Secret; 1]>], v: T) {{}}"
        );
        for profile in PROFILES {
            let c = compile(library, profile).unwrap();
            assert!(c.contains("cytlus_generic_fn_"), "{c}");
            let messages: Vec<_> = compile(&leaks, profile)
                .unwrap_err()
                .into_iter()
                .map(|e| e.message)
                .collect();
            assert_eq!(messages.len(), 2, "{messages:?}");
            assert!(
                messages.iter().all(|m| m.contains("Secret")),
                "{messages:?}"
            );
        }
    }

    #[test]
    fn generic_callers_pass_the_element_type_and_its_bounds_on() {
        accepts(&format!(
            "{PREFIX}
            fn copied<T: Copy>(xs: &mut [T], v: T) -> i64 {{ put(&mut xs[0..1], v); return len(&xs) + with(&xs, v); }}
            fn nested<T: Copy>(xs: &[[T; 2]]) -> i64 {{ return rows(&xs) + len(&xs) + len(&xs[0]); }}
            fn count<T>(xs: &[T], n: i32) -> i64 {{ if n == 0 {{ return 0; }} return count(&xs, n - 1); }}
            fn main() {{ let mut a: [i32; 1] = [1]; let m: [[u8; 2]; 1] = [[1, 2]]; copied(&mut a, 2); nested(&m); count(&a, 2); }}"
        ));
        rejects(
            &format!("{PREFIX}fn f<T>(xs: &mut [T], v: T) {{ [|put|](&mut xs, v); }}"),
            &["type parameter `T` is missing built-in bound `Copy`"],
        );
        rejects(
            "fn g(xs: &[i32]) {} fn f<T: Copy>(xs: &[T]) { g([|&xs|]); } fn main() { let a: [i32; 1] = [1]; f(&a); }",
            &["expected `&[i32]`, found `&[T]`"],
        );
        rejects(
            "fn f<T: Ord>(xs: &[T]) {} fn main() { let a: [bool; 1] = [true]; [|f|](&a); }",
            &["`bool` does not satisfy built-in bound `Ord`"],
        );
    }
}
