use crate::ast::{Expression, Program, Statement};
use crate::diagnostic::{Diagnostic, Span};
use crate::lexer::Lexer;
use crate::modules::InMemoryModuleSource;
use crate::parser::Parser;
use crate::{CompileInput, TargetProfile, compile, compile_program};
use std::collections::HashSet;

/// 型引数付きの型を含むプログラムは、別の経路で署名を検査する。
const GENERIC: &str = "struct Box<T> { v: T } fn boxed() { let b = Box::<i32> { v: 1 }; } ";

const LENGTH_TYPE: &str = "a length parameter must have a fixed-width integer or C integer type";

fn needs_length(name: &str) -> String {
    format!(
        "slice parameter `{name}` of an exported function needs a length parameter marked `#[length_of({name})]`"
    )
}

fn not_a_slice(name: &str) -> String {
    format!("`#[length_of({name})]` must name a slice parameter of the same declaration")
}

/// 単一ファイルの入口と、モジュールを読み込む入口は、別々に前処理を呼ぶ。
fn diagnostics(source: &str) -> Vec<Diagnostic> {
    let input = CompileInput {
        source_name: "main.cyt",
        source,
    };
    let single = compile(input).err().map(|failure| failure.diagnostics);
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    let loaded = compile_program("main.cyt", &sources, TargetProfile::Hosted)
        .err()
        .map(|failure| failure.diagnostics);
    assert_eq!(single, loaded, "{source}");
    single.unwrap_or_default()
}

/// 診断の文言と、その位置に書かれたソースを、順序によらず比べます。
fn expect(source: &str, expected: &[(&str, &str)]) {
    assert!(!checks_with_generics("") && checks_with_generics(GENERIC));
    for prefix in ["", GENERIC] {
        let source = format!("{prefix}{source}");
        let found = diagnostics(&source);
        let mut found: Vec<_> = found
            .iter()
            .map(|d| (d.message.as_str(), &source[d.span.start..d.span.end]))
            .collect();
        let mut expected = expected.to_vec();
        found.sort_unstable();
        expected.sort_unstable();
        assert_eq!(found, expected, "{source}");
    }
}

fn rewritten(source: &str) -> Program {
    let mut program = Parser::new(Lexer::new(source.to_owned())).parse_program();
    super::bind_lengths(&mut program);
    program
}

#[test]
fn a_wrong_correspondence_is_rejected_once() {
    for (parameters, expected) in [
        ("xs: &[i32]", vec![(needs_length("xs"), "&[i32]")]),
        ("xs: &mut [u8]", vec![(needs_length("xs"), "&mut [u8]")]),
        (
            "#[length_of(x)] n: i32, x: i32",
            vec![(not_a_slice("x"), "#[length_of(x)]")],
        ),
        (
            "#[length_of(n)] n: size_t",
            vec![(not_a_slice("n"), "#[length_of(n)]")],
        ),
        (
            "#[length_of(zs)] n: size_t, xs: &[i32], y: bool",
            vec![
                (not_a_slice("zs"), "#[length_of(zs)]"),
                (needs_length("xs"), "&[i32]"),
            ],
        ),
        (
            "xs: &[i32], #[length_of(xs)] n: size_t, #[length_of(xs)] m: size_t",
            vec![(
                "slice parameter `xs` already has a length parameter".into(),
                "#[length_of(xs)]",
            )],
        ),
        (
            "xs: &[i32], #[length_of(xs)] n: bool",
            vec![(LENGTH_TYPE.into(), "bool")],
        ),
        (
            "xs: &[i32], #[length_of(xs)] n: Missing",
            vec![(LENGTH_TYPE.into(), "Missing")],
        ),
        (
            "xs: &[i32], #[length_of(xs)] n: Plain",
            vec![(LENGTH_TYPE.into(), "Plain")],
        ),
    ] {
        let expected: Vec<_> = expected.iter().map(|(m, at)| (m.as_str(), *at)).collect();
        // 長さの型の誤りから、本体での使用の診断が派生しないことも確かめる。
        let source = format!("struct Plain {{ x: i32 }} #[export] fn f({parameters}) {{ }}");
        expect(&source, &expected);
        if parameters.contains(" n: ") {
            expect(
                &source.replace("{ }", "{ let copy = n; let sum = copy + 1; }"),
                &expected,
            );
        }
    }
    let mutable = ("mutable parameter is unsupported", "mut");
    expect(
        "#[export] fn f(xs: &[i32], #[length_of(xs)] mut n: size_t) { n = 2; }",
        &[mutable],
    );
}

#[test]
fn the_length_keeps_the_rules_of_parameter_names() {
    for (source, expected) in [
        (
            "#[export] fn f(n: i32, xs: &[i32], #[length_of(xs)] n: size_t) {}",
            ("duplicate parameter declaration `n`", "n"),
        ),
        (
            "struct T { x: i32 } #[export] fn f(xs: &[i32], #[length_of(xs)] T: size_t) { let k = T; }",
            ("parameter name `T` conflicts with struct name `T`", "T"),
        ),
        (
            "#[export] fn f(xs: &[i32], #[length_of(xs)] restrict: size_t) {}",
            (
                "`restrict` is a C keyword and cannot be used as a parameter name",
                "restrict",
            ),
        ),
        (
            "#[export] fn f(xs: &[i32], #[length_of(xs)] std: size_t) {}",
            (
                "parameter name `std` conflicts with imported module `std`",
                "std",
            ),
        ),
        (
            "#[export] fn f(n: size_t) { let n = 1; }",
            ("duplicate variable declaration `n`", "n"),
        ),
    ] {
        expect(source, &[expected]);
    }
}

#[test]
fn a_const_export_is_judged_by_what_was_written() {
    let parameter = "const function parameter type must be a concrete integer or bool";
    let body = "const function body must contain a single return expression";
    let position = "C integer type `size_t` can only be used at the C boundary and in local variables; convert with `as`";
    for (function, expected) in [
        (
            "f(xs: &[i32], #[length_of(xs)] n: i32) -> i32 { return n; }",
            vec![(parameter, "&[i32]")],
        ),
        (
            "f(#[length_of(xs)] n: size_t, xs: &[i32]) -> i32 { return 0; }",
            vec![(position, "size_t"), (parameter, "&[i32]")],
        ),
        (
            "f(xs: &[i32], #[length_of(xs)] n: i32) -> i32 { let k = 1; return k; }",
            vec![(parameter, "&[i32]"), (body, "let")],
        ),
    ] {
        expect(&format!("#[export] const fn {function}"), &expected);
    }
}

#[test]
fn a_generic_export_only_reports_that_it_cannot_be_exported() {
    for parameters in [
        "xs: &[T]",
        "xs: &[T], #[length_of(xs)] n: size_t",
        "#[length_of(x)] n: Missing, x: T",
    ] {
        let source = format!("#[export] fn generic<T>({parameters}) {{}}");
        expect(
            &source,
            &[("generic functions cannot be exported", "generic")],
        );
    }
}

#[test]
fn lengths_become_leading_variables_with_distinct_positions() {
    let source = "#[export] fn f(#[length_of(b)] m: u8, a: &[i32], x: i32, b: &mut [u8], #[length_of(a)] n: size_t) { x; }";
    let function = &rewritten(source).functions[0];
    let names = |parameters: &[crate::ast::Parameter]| {
        let names = parameters
            .iter()
            .map(|p| p.binding_name().unwrap().value.clone());
        names.collect::<Vec<_>>()
    };
    assert_eq!(names(&function.params), ["a", "x", "b"]);
    assert_eq!(
        names(function.declared_parameters()),
        ["m", "a", "x", "b", "n"]
    );
    assert_eq!(function.length_bindings(), 2);
    assert_eq!(function.body.statements.len(), 3);

    let mut spans = HashSet::new();
    let mut bound = Vec::new();
    for statement in &function.body.statements[..2] {
        let Statement::Let {
            name,
            value,
            value_type: None,
            ..
        } = statement
        else {
            panic!("{statement:?}");
        };
        let Expression::Cast {
            operand, target, ..
        } = value
        else {
            panic!("{value:?}");
        };
        let Expression::MemberAccess { object, member, .. } = operand.as_ref() else {
            panic!("{operand:?}");
        };
        let at = |Span { start, end }| source[start..end].to_owned();
        bound.push(
            [
                &name.value,
                &at(object.span()),
                &member.value,
                &at(target.span()),
            ]
            .map(String::clone),
        );
        spans.extend([
            object.span(),
            operand.span(),
            value.span(),
            target.span(),
            name.token.span,
        ]);
    }
    assert_eq!(
        bound,
        [["m", "b", "len", "u8"], ["n", "a", "len", "size_t"]]
    );
    assert_eq!(spans.len(), 10);
}

#[test]
fn only_valid_exports_are_rewritten() {
    for source in [
        "extern \"C\" fn f(xs: &[i32], #[length_of(xs)] n: size_t);",
        "#[export] fn f(xs: &[i32]) {}",
        "#[export] fn f(xs: &[i32], #[length_of(xs)] mut n: size_t) {}",
        "#[export] fn f(a: &[i32], #[length_of(a)] n: size_t, b: &[i32], #[length_of(c)] m: size_t) {}",
        "#[export] fn f<T>(xs: &[T], #[length_of(xs)] n: size_t) {}",
        "#[export] fn f(n: size_t) {}",
    ] {
        let before = Parser::new(Lexer::new(source.to_owned())).parse_program();
        assert_eq!(rewritten(source), before, "{source}");
    }
}

const INTEGERS: [&str; 8] = ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64"];
const C_INTEGERS: [&str; 12] = [
    "c_char",
    "c_schar",
    "c_uchar",
    "c_short",
    "c_ushort",
    "c_int",
    "c_uint",
    "c_long",
    "c_ulong",
    "c_longlong",
    "c_ulonglong",
    "size_t",
];

/// 診断の文言と、`declaration` の中での位置を返します。
fn rejections(prefix: &str, declaration: &str) -> Vec<(String, usize)> {
    const LIBRARY: &str = "#[repr(C)] pub struct Shared { x: i32 } #[repr(C)] struct Hidden { x: i32 } extern \"C\" type Open;";
    let source = format!("import lib; {prefix}{declaration}");
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source.as_str());
    sources.add_file("lib.cyt", LIBRARY);
    let failure = compile_program("main.cyt", &sources, TargetProfile::Hosted).err();
    let start = source.len() - declaration.len();
    let found = failure.map_or(Vec::new(), |failure| failure.diagnostics);
    let mut found: Vec<_> = found
        .into_iter()
        .map(|d| (d.message, d.span.start - start))
        .collect();
    found.sort_unstable();
    found
}

fn checks_with_generics(source: &str) -> bool {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    let (loaded, _) =
        crate::iterator_syntax::resolve_modules("main.cyt", &sources, TargetProfile::Hosted)
            .unwrap();
    crate::semantic::checks_with_generics(&loaded.program)
}

#[test]
fn exported_parameters_follow_external_declarations() {
    let mut parameters = Vec::new();
    let named = [
        "Handle",
        "Point",
        "lib.Shared",
        "lib.Hidden",
        "lib.Open",
        "Plain",
        "Owner",
        "Choice",
        "Box<i32>",
        "std.Option<i32>",
        "bool",
        "f32",
        "f64",
        "str",
        "strview",
        "Unit",
        "Missing",
        "lib.Missing",
        "missing.Point",
        "i32<bool>",
        "&i32",
        "[i32; 2]",
        "(i32, i32)",
        "fn(i32) -> i32",
    ];
    for access in ["&", "&mut "] {
        for ty in INTEGERS.iter().chain(&C_INTEGERS).chain(&named) {
            parameters.push(format!("p: {access}{ty}"));
            parameters.push(format!("xs: {access}[{ty}], #[length_of(xs)] n: size_t"));
        }
    }
    for ty in INTEGERS.iter().chain(&C_INTEGERS).chain(&named) {
        parameters.push(format!("xs: &[i32], #[length_of(xs)] n: {ty}"));
    }
    parameters.extend(
        [
            "xs: &[i32]",
            "#[length_of(x)] n: i32, x: i32",
            "#[length_of(n)] n: i32",
            "xs: &[i32], #[length_of(xs)] n: i32, #[length_of(xs)] m: i32",
            "a: &[i32], #[length_of(b)] n: i32, b: &mut [u8], #[length_of(a)] m: i64",
            "#[length_of(xs)] n: Missing, xs: &[Missing], y: Missing",
            "xs: &[i32], #[length_of(xs)] mut n: i32",
            "mut p: &i32",
            "p: Point",
            "p: Plain",
        ]
        .map(String::from),
    );
    let declarations = "extern \"C\" type Handle; #[repr(C)] struct Point { x: i32 } struct Plain { x: i32 } #[move] struct Owner { x: i32 } enum Choice { A, B } ";
    let generic = format!("{declarations}{GENERIC}");
    assert!(!checks_with_generics(declarations) && checks_with_generics(&generic));
    let external = "extern \"C\" fn f(";
    let exported = "#[export] fn f(";
    let mut accepted = 0;
    for parameters in &parameters {
        for prefix in [declarations, &generic] {
            let wanted: Vec<_> = rejections(prefix, &format!("{external}{parameters});"))
                .into_iter()
                .map(|(message, at)| {
                    let message = message
                        .replace("an external C function", "an exported function")
                        .replace("external function types", "exported function types");
                    (message, at - external.len())
                })
                .collect();
            let found: Vec<_> = rejections(prefix, &format!("{exported}{parameters}) {{}}"))
                .into_iter()
                .map(|(message, at)| (message, at - exported.len()))
                .collect();
            assert_eq!(found, wanted, "{prefix}{parameters}");
            accepted += usize::from(found.is_empty());
        }
    }
    // 参照先は整数20種と、構造体2種、不透明型2種。要素は整数9種と構造体2種、長さは20種。
    assert_eq!(accepted, 2 * (2 * 24 + 2 * 11 + 20 + 2));
}

#[test]
fn owned_handles_strings_and_callbacks_stay_rejected() {
    let abi = "exported function types must be fixed-width integers, C integer types, f32, f64, bool or `#[repr(C)]` structs (Unit is allowed only as a return type)";
    let owned = "move types cannot be used in exported function types at the external C boundary";
    let callback =
        "function types cannot be used in exported function signatures at the external C boundary";
    for (declaration, expected) in [
        ("#[export] fn f(h: Handle) {}", (owned, "Handle) {}")),
        (
            "extern \"C\" fn open() -> Handle; #[export] fn f(h: &Handle) -> Handle { return open(); }",
            (owned, "Handle { return"),
        ),
        ("#[export] fn f(s: str) {}", (abi, "str")),
        ("#[export] fn f() -> str { return \"a\"; }", (abi, "str")),
        (
            "#[export] fn f(p: fn(i32) -> i32) {}",
            (callback, "fn(i32)"),
        ),
    ] {
        for prefix in ["", GENERIC] {
            let prefix = format!("extern \"C\" type Handle; {prefix}");
            let at = declaration.rfind(expected.1).unwrap();
            assert_eq!(
                rejections(&prefix, declaration),
                [(expected.0.to_owned(), at)],
                "{declaration}"
            );
        }
    }
}

/// 長さを `n: i64` として書いた通常の関数と、受理・拒否と診断が同じになる本体です。
const BODIES: [&str; 22] = [
    "let k = n + a.len; let s = a[0];",
    "n = 1;",
    "n += 1;",
    "let n = 2;",
    "let k: i32 = n;",
    "a[0] = 1;",
    "a = a;",
    "a.len = 1;",
    "for x in a { let y = x; }",
    "read(&a); read(&a[0..1]); lend(&a); lend(&a[1..2]);",
    "write(&mut a);",
    "a[0] += 2; write(&mut a[0..1]); fill(&mut a);",
    "let b = a;",
    "lend(&a, 1);",
    "defer { let k = n; } let z = n;",
    "let f = fn(q: i64) -> i64 { return q + n; };",
    "if n > 0 { let n = 1; }",
    "let k = missing;",
    "f(&a);",
    "f(&mut a);",
    "return n;",
    "n;",
];

#[test]
fn bodies_follow_ordinary_functions() {
    let helpers = "extern \"C\" fn lend(p: &[u8], #[length_of(p)] n: size_t); extern \"C\" fn fill(p: &mut [u8], #[length_of(p)] n: size_t); fn read(a: &[u8]) -> i64 { return a.len; } fn write(a: &mut [u8]) { a[0] = 1; } ";
    let mut accepted = 0;
    for access in ["&", "&mut "] {
        for body in BODIES {
            for prefix in [helpers.to_owned(), format!("{helpers}{GENERIC}")] {
                let exported =
                    format!("#[export] fn f(a: {access}[u8], #[length_of(a)] n: i64) {{ ");
                // 通常の関数は長さを呼び出しで受け取るので、再帰だけは仮引数の数が違う。
                let ordinary = format!("fn f(a: {access}[u8], n: i64) {{ ");
                let at = |start: &str, body: &str| -> Vec<_> {
                    let found = rejections(&prefix, &format!("{start}{body} }}"));
                    found
                        .into_iter()
                        .map(|(message, at)| (message, at - start.len()))
                        .collect()
                };
                let found = at(&exported, body);
                let recursion = body.starts_with("f(");
                if !recursion {
                    assert_eq!(found, at(&ordinary, body), "{access} {body}");
                }
                accepted += usize::from(found.is_empty());
                assert!(
                    !recursion || found.is_empty() || access == "&" || body == "f(&a);",
                    "{found:?}"
                );
            }
        }
    }
    assert_eq!(accepted, 2 * (8 + 11));
}

#[test]
fn c_integer_references_allow_only_what_local_variables_do() {
    let operator = |op| {
        format!(
            "C integer type `c_int` does not support `{op}`; convert to a fixed-width integer with `as` first"
        )
    };
    let immutable = "cannot assign to parameter `p`; parameters are immutable".to_owned();
    let place = "cannot create mutable reference to immutable place `p`".to_owned();
    let helpers = "extern \"C\" fn get(p: &c_int); extern \"C\" fn set(p: &mut c_int); ";
    for (access, body, expected) in [
        ("&", "let k = p as i32; let c: c_int = p; get(&p);", vec![]),
        (
            "&mut ",
            "p = 1 as c_int; p = p; set(&mut p); get(&p); let k = p as i64;",
            vec![],
        ),
        ("&", "p = 1 as c_int;", vec![(immutable, "p =")]),
        ("&", "set(&mut p);", vec![(place, "p)")]),
        ("&", "let k = p + p;", vec![(operator("+"), "+")]),
        ("&", "let k = p == p;", vec![(operator("=="), "==")]),
        ("&mut ", "p += 1 as c_int;", vec![(operator("+="), "+=")]),
        (
            "&mut ",
            "p = 1;",
            vec![("expected `c_int`, found `i32`".into(), "1;")],
        ),
        (
            "&",
            "let k: i32 = p;",
            vec![("expected `i32`, found `c_int`".into(), "p;")],
        ),
    ] {
        for prefix in ["", GENERIC] {
            let expected: Vec<_> = expected
                .iter()
                .map(|(message, at)| (message.clone(), body.find(at).unwrap()))
                .collect();
            let start = format!("#[export] fn f(p: {access}c_int) {{ ");
            let found = rejections(&format!("{helpers}{prefix}"), &format!("{start}{body} }}"));
            let found: Vec<_> = found
                .into_iter()
                .map(|(message, at)| (message, at - start.len()))
                .collect();
            assert_eq!(found, expected, "{access} {body}");
        }
    }
    let position = "C integer type `c_int` can only be used at the C boundary and in local variables; convert with `as`";
    assert_eq!(
        rejections("", "fn f(p: &c_int) {}"),
        [(position.to_owned(), 9)]
    );
}

#[test]
fn handles_cannot_be_moved_out_of_exported_references() {
    let helpers = "extern \"C\" type Handle; extern \"C\" fn close(h: Handle); extern \"C\" fn look(h: &Handle); extern \"C\" fn turn(h: &mut Handle); fn relay(h: &Handle) { look(&h); } ";
    let moved = "cannot move a value through a reference parameter";
    for (access, body, expected) in [
        ("&", "look(&h); relay(&h);", None),
        ("&mut ", "turn(&mut h); look(&h);", None),
        ("&", "close(h);", Some((moved, 6))),
        ("&mut ", "close(h);", Some((moved, 6))),
        ("&", "let k = h;", Some((moved, 8))),
        (
            "&",
            "turn(&mut h);",
            Some(("cannot create mutable reference to immutable place `h`", 10)),
        ),
    ] {
        for prefix in ["", GENERIC] {
            let start = format!("#[export] fn f(h: {access}Handle) {{ ");
            let found = rejections(&format!("{helpers}{prefix}"), &format!("{start}{body} }}"));
            let expected: Vec<_> = expected
                .iter()
                .map(|(message, at)| ((*message).to_owned(), at + start.len()))
                .collect();
            assert_eq!(found, expected, "{access} {body}");
        }
    }
}

#[test]
fn calls_omit_the_length_and_keep_the_borrow_rules() {
    let parameters = [
        "one(#[length_of(a)] n: u8, a: &[u8], x: i32)",
        "both(a: &mut [u8], #[length_of(a)] n: size_t, b: &[u8], #[length_of(b)] m: size_t)",
        "pair(p: &mut i32, q: &i32)",
    ];
    let external: String = parameters
        .iter()
        .map(|p| format!("extern \"C\" fn {p}; "))
        .collect();
    let exported: String = parameters
        .iter()
        .map(|p| format!("#[export] fn {p} {{}} "))
        .collect();
    let overlap = "overlapping reference arguments are not allowed when either is mutable";
    for (body, expected) in [
        ("one(&a, 1); one(&a[0..1], 2);", None),
        ("let s = \"abc\"; one(&s.bytes, 1);", None),
        ("one(&owned, 1); one(&owned[0..1], 2);", None),
        ("both(&mut a, &b);", None),
        (
            "one(2, &a, 1);",
            Some("`one` takes 2 argument(s) but 3 were supplied"),
        ),
        (
            "one(a, 1);",
            Some(
                "reference parameter requires an explicit reference argument with matching access",
            ),
        ),
        ("both(&mut a, &a);", Some(overlap)),
        ("both(&mut a[0..1], &a[1..2]);", Some(overlap)),
        ("pair(&mut i, &i);", Some(overlap)),
        (
            "pair(&i, &i);",
            Some("reference argument access does not match the parameter"),
        ),
    ] {
        let lends_owned = body.contains("owned");
        let (parameter, import) = if lends_owned {
            ("owned: &array.Array<u8>", "import array; ")
        } else {
            ("", "")
        };
        let caller = format!(
            "fn caller({parameter}) {{ let mut a: [u8; 2] = [1, 2]; let b: [u8; 1] = [3]; let mut i = 1; {body} }}"
        );
        for generic in ["", GENERIC] {
            let prefix = format!("{import}{generic}");
            // 所有配列は型引数付きなので、使うプログラムはいつも型引数付きの経路で検査される。
            assert_eq!(
                checks_with_generics(&format!("{prefix}{external}{caller}")),
                lends_owned || !generic.is_empty()
            );
            let found = rejections(&format!("{prefix}{exported}"), &caller);
            assert_eq!(
                found,
                rejections(&format!("{prefix}{external}"), &caller),
                "{body}"
            );
            assert_eq!(
                found.first().map(|(message, _)| message.as_str()),
                expected,
                "{body}"
            );
        }
    }
}

#[test]
fn only_c_calls_go_through_the_checked_entry() {
    let source = "#[export] fn plain(x: i32) -> i32 { return x; } #[export] fn sum(xs: &[i32], #[length_of(xs)] n: size_t) -> i64 { return xs.len; } fn relay(xs: &[i32]) -> i64 { return sum(&xs) + plain(1) as i64; } #[export] fn first(xs: &[i32], #[length_of(xs)] n: i64) -> i64 { return relay(&xs) + first(&xs); }";
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    let output =
        crate::compile_program_with_header("main.cyt", &sources, TargetProfile::Hosted).unwrap();
    let input = CompileInput {
        source_name: "main.cyt",
        source,
    };
    // モジュールを読み込まない入口も、別に前処理を呼ぶ。
    assert_eq!(compile(input).unwrap(), output.c);
    for declaration in [
        "int32_t plain(int32_t x);",
        "int64_t sum(const int32_t *xs, size_t n);",
        "int64_t first(const int32_t *xs, int64_t n);",
    ] {
        assert!(
            output.header.lines().any(|line| line == declaration),
            "{declaration}"
        );
    }
    for definition in [
        "i32 plain(i32 x) {",
        "static i64 cytlus_export_body_0(cytlus_slice_0 xs) {",
        "i64 sum(const i32 *xs, size_t n) {",
        "static i64 cytlus_export_body_1(cytlus_slice_0 xs) {",
        "i64 first(const i32 *xs, i64 n) {",
    ] {
        assert_eq!(
            output.c.lines().filter(|line| *line == definition).count(),
            1,
            "{definition}"
        );
    }
    // 公開名が宣言と定義にしか現れなければ、Cytlus からの呼び出しは本体へ直接届く。
    for name in [" sum(", " first("] {
        assert_eq!(output.c.matches(name).count(), 2, "{}", output.c);
    }
}

/// 目印のマクロを除いた、生成ヘッダーの中身です。
fn header_of(source: &str) -> String {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    let [hosted, freestanding] =
        [TargetProfile::Hosted, TargetProfile::Freestanding].map(|profile| {
            crate::compile_program_with_header("main.cyt", &sources, profile)
                .unwrap()
                .header
        });
    assert_eq!(hosted, freestanding);
    let lines: Vec<_> = hosted.lines().collect();
    lines[2..lines.len() - 1].join("\n")
}

#[test]
fn headers_include_only_what_the_declarations_need() {
    for (source, expected) in [
        (
            "#[export] fn f(xs: &[c_char], #[length_of(xs)] n: size_t) {}",
            "#include <stddef.h>\n\nvoid f(const char *xs, size_t n);",
        ),
        (
            "#[export] fn f(#[length_of(xs)] n: u32, xs: &mut [c_char]) {}",
            "#include <stdint.h>\n\nvoid f(uint32_t n, char *xs);",
        ),
        (
            "#[export] fn f(xs: &[u8], #[length_of(xs)] n: c_int) {}",
            "#include <stdint.h>\n\nvoid f(const uint8_t *xs, int n);",
        ),
        ("#[export] fn f(x: &c_int) {}", "void f(const int *x);"),
        (
            "extern \"C\" type H; extern \"C\" type Unused; #[export] fn f(h: &H, g: &mut H) {} fn g(h: &Unused) {}",
            "struct H;\n\nvoid f(const struct H *h, struct H *g);",
        ),
        (
            "extern \"C\" type H; #[repr(C)] struct Inner { x: bool } #[repr(C)] struct S { inner: Inner } #[repr(C)] struct Unused { x: i32 } #[export] fn f(s: &mut S, h: &H) {}",
            "#include <stdbool.h>\n\nstruct H;\n\ntypedef struct Inner {\n    bool x;\n} Inner;\n\ntypedef struct S {\n    Inner inner;\n} S;\n\nvoid f(S *s, const struct H *h);",
        ),
    ] {
        assert_eq!(header_of(source), expected, "{source}");
    }
}
