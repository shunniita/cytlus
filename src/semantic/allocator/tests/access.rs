use super::*;
use crate::types::{
    BlockAccess, BodyId, BodyOwner, BoundsLength, BoundsSite, EvaluationPlan, EvaluationTempKind,
};
use crate::validated::ValidatedProgram;

mod conflicts;
mod slices;

const DECLARATIONS: &str = "import std; import alloc;
    struct W<T> { value: T }
    #[move] struct Holder { block: alloc.Block, id: i64 }
    fn number(n: i64) {}
    fn number_ref(n: &i64) {}
    fn number_mut(n: &mut i64) {}
    fn byte_ref(x: &u8) {}
    fn byte_mut(x: &mut u8) {}
    fn next() -> i32 { return 0; }
    fn drop(a: &mut alloc.Fixed, b: alloc.Block) { a.free(b); }
    fn release(a: &mut alloc.Fixed, b: alloc.Block) -> u8 { a.free(b); return 0u8; }
    fn pair(x: u8, y: u8) {}
    fn same(b: alloc.Block) -> alloc.Block { return b; }
    fn same_holder(h: Holder) -> Holder { return h; }
    fn attempt() -> std.Result<i64, alloc.Error> {
        return std.Result::<i64, alloc.Error>::Ok(0);
    }
    ";

/// 本体の `$` に文を入れる関数。`root` は基底 `base` の根の束縛。
struct Base {
    function: &'static str,
    base: &'static str,
    root: &'static str,
    parameter: bool,
}

const fn base(function: &'static str, base: &'static str, parameter: bool) -> Base {
    let root = base.split_at(1).0;
    Base {
        function,
        base,
        root,
        parameter,
    }
}

const WRITABLE: &[Base] = &[
    base(
        "fn f(a: &mut alloc.Fixed, p: alloc.Block) { let mut b = p; $ a.free(b); }",
        "b",
        false,
    ),
    base(
        "fn f(a: &mut alloc.Fixed, p: alloc.Block) {
            let mut s = Holder { block: p, id: 1 }; $
            let Holder { block: inner, .. } = s; a.free(inner);
        }",
        "s.block",
        false,
    ),
    base("fn f(b: &mut alloc.Block) { $ }", "b", true),
    base("fn f(s: &mut Holder) { $ }", "s.block", true),
    base("fn f(w: &mut W<Holder>) { $ }", "w.value.block", true),
    base(
        "fn f<T>(t: T, w: &mut W<alloc.Block>) { $ }",
        "w.value",
        true,
    ),
    base(
        "fn f<T>(t: T, w: &mut W<alloc.Block>) { $ }
         fn call(w: &mut W<alloc.Block>) { f::<i32>(1, &mut w); f::<bool>(true, &mut w); }",
        "w.value",
        true,
    ),
    base(
        "fn f() { let g = fn() -> Unit {
            let mut a = alloc.fixed(8);
            match (a.alloc(8)) {
                std.Result::Ok(p) => { let mut b = p; $ a.free(b); },
                std.Result::Err(_) => {}
            }
            alloc.finish(a);
        }; }",
        "b",
        false,
    ),
];

const READ_ONLY: &[Base] = &[
    base(
        "fn f(a: &mut alloc.Fixed, p: alloc.Block) { let b = p; $ a.free(b); }",
        "b",
        false,
    ),
    base(
        "fn f(a: &mut alloc.Fixed, p: alloc.Block) {
            let s = Holder { block: p, id: 1 }; $
            let Holder { block: inner, .. } = s; a.free(inner);
        }",
        "s.block",
        false,
    ),
    base(
        "fn f(a: &mut alloc.Fixed, b: alloc.Block) { $ a.free(b); }",
        "b",
        true,
    ),
    base("fn f(b: &alloc.Block) { $ }", "b", true),
    base("fn f(s: &Holder) { $ }", "s.block", true),
    base("fn f<T>(t: T, w: &W<alloc.Block>) { $ }", "w.value", true),
    base(
        "fn f() { let g = fn() -> Unit {
            let mut a = alloc.fixed(8);
            match (a.alloc(8)) {
                std.Result::Ok(p) => { let b = p; $ a.free(b); },
                std.Result::Err(_) => {}
            }
            alloc.finish(a);
        }; }",
        "b",
        false,
    ),
];

impl Base {
    /// 文の `B` を基底に置き換えて関数へ入れます。
    fn with(&self, statement: &str) -> String {
        let statement = statement.replace('B', self.base);
        format!("{DECLARATIONS}{}", self.function.replace('$', &statement))
    }
}

fn assert_accepted(source: &str) {
    for profile in PROFILES {
        assert_eq!(errors(&load_with(source, profile)), [], "{source}");
    }
}

/// `[|` と `|]` で囲んだ範囲ごとに、対応する診断がちょうど1件ずつ出ることを確かめます。
fn assert_rejected(marked: &str, messages: &[&str]) {
    let mut source = String::new();
    let mut expected = Vec::new();
    let mut rest = marked;
    for message in messages {
        let (before, tail) = rest.split_once("[|").expect("marked start");
        let (text, after) = tail.split_once("|]").expect("marked end");
        source.push_str(before);
        let start = source.len();
        source.push_str(text);
        expected.push(((*message).to_owned(), Span::new(start, source.len())));
        rest = after;
    }
    assert!(!rest.contains("[|"), "unexpected mark: {marked}");
    source.push_str(rest);
    for profile in PROFILES {
        assert_eq!(errors(&load_with(&source, profile)), expected, "{source}");
    }
}

#[test]
fn every_base_reads_the_length_and_elements() {
    for base in WRITABLE.iter().chain(READ_ONLY) {
        for statement in [
            "let n: i64 = B.len;",
            "number(B.len + 1); for i in 0i64..B.len { let x = B[i]; }",
            "let x: u8 = B[0]; pair(B[1], B[next()]);",
            "let x = B[B.len - 1];",
            "byte_ref(&B[0]); byte_ref(&B[next()]);",
            "match (B[0]) { 0u8 => {}, _ => {} }",
        ] {
            assert_accepted(&base.with(statement));
        }
    }
}

#[test]
fn writable_bases_accept_the_updates_that_read_only_bases_reject() {
    let updates = [
        "[|B[0]|] = 1u8;",
        "[|B[next()]|] = B[1];",
        "[|B[0]|] += 1u8;",
        "[|B[next()]|] <<= 1u8;",
    ];
    let borrows = ["byte_mut(&mut [|B[0]|]);", "byte_mut(&mut [|B[next()]|]);"];
    for base in WRITABLE {
        for statement in updates.iter().chain(&borrows) {
            assert_accepted(&base.with(&statement.replace("[|", "").replace("|]", "")));
        }
    }
    for base in READ_ONLY {
        let root = base.root;
        let assignment = if base.parameter {
            format!(
                "cannot assign to a field or element of parameter `{root}`; parameters are immutable"
            )
        } else {
            format!("cannot assign to a field or element of immutable variable `{root}`")
        };
        for statement in updates {
            assert_rejected(&base.with(statement), &[&assignment]);
        }
        let borrow = format!("cannot create mutable reference to immutable place `{root}`");
        for statement in borrows {
            assert_rejected(&base.with(statement), &[&borrow]);
        }
    }
}

#[test]
fn elements_accept_only_bytes() {
    for base in WRITABLE {
        assert_rejected(
            &base.with("B[0] = [|1i32|];"),
            &["expected `u8`, found `i32`"],
        );
        assert_rejected(
            &base.with("B[0] = [|256|];"),
            &["`256` does not fit in `u8`"],
        );
    }
}

#[test]
fn the_length_is_neither_assignable_nor_borrowable() {
    let assigned = "the length of an `alloc.Block` cannot be assigned; change it with `resize`";
    let borrowed =
        "reference argument requires a place; the length of an `alloc.Block` is not a place";
    for base in WRITABLE.iter().chain(READ_ONLY) {
        for (statement, message) in [
            ("[|B.len|] = 1;", assigned),
            ("[|B.len|] += 1;", assigned),
            ("number_ref([|&|]B.len);", borrowed),
            ("number_mut([|&|]mut B.len);", borrowed),
        ] {
            assert_rejected(&base.with(statement), &[message]);
        }
    }
}

#[test]
fn a_user_field_named_len_keeps_the_ordinary_rules() {
    assert_accepted(&format!(
        "{DECLARATIONS} #[move] struct Sized {{ len: i64, block: alloc.Block }}
         fn f(s: &mut Sized) {{
             s.len = s.block.len; s.len += 1; number_ref(&s.len); number_mut(&mut s.len);
         }}"
    ));
}

#[test]
fn indices_accept_exactly_the_integer_types_of_a_slice() {
    let integers = ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64"];
    let others = ["bool", "f32", "f64", "char"];
    let statements = [
        "let x = b[[|i|]];",
        "b[[|i|]] = 1u8;",
        "b[[|i|]] += 1u8;",
        "byte_ref(&b[[|i|]]);",
        "byte_mut(&mut b[[|i|]]);",
    ];
    for container in ["alloc.Block", "[u8]"] {
        for statement in statements {
            let function = |ty: &str, statement: &str| {
                format!("{DECLARATIONS} fn f(b: &mut {container}, i: {ty}) {{ {statement} }}")
            };
            for ty in integers {
                let statement = statement.replace("[|", "").replace("|]", "");
                assert_accepted(&function(ty, &statement));
            }
            for ty in others {
                let message = format!("an array index does not accept `{ty}`");
                assert_rejected(&function(ty, statement), &[&message]);
            }
        }
    }
}

#[test]
fn constant_negative_indices_are_rejected_and_other_constants_wait_for_the_length() {
    for base in WRITABLE {
        for statement in [
            "let x = B[[|-1|]];",
            "B[[|-1|]] = 1u8;",
            "B[[|-1|]] += 1u8;",
            "byte_ref(&B[[|-1|]]);",
            "byte_mut(&mut B[[|-1|]]);",
        ] {
            assert_rejected(
                &base.with(statement),
                &["block index `-1` cannot be negative"],
            );
        }
        for index in ["0", "9223372036854775807i64", "18446744073709551615u64"] {
            assert_accepted(&base.with(&format!("B[{index}] = 1u8;")));
        }
    }
    // 名前や演算を含む添字は、スライスと同じく実行時の検査に任せる。
    for container in ["alloc.Block", "[u8]"] {
        assert_accepted(&format!(
            "{DECLARATIONS} const N: i32 = 1 - 2; fn f(b: &{container}) {{ b[N]; b[1 - 2]; }}"
        ));
    }
}

#[test]
fn temporaries_must_be_bound_first() {
    let length = "bind the `alloc.Block` to a variable before reading its length";
    let element = "bind the `alloc.Block` to a variable before accessing its bytes";
    let place = "reference argument requires a place";
    let left = "invalid left-hand side of assignment";
    for (parameters, value) in [
        ("p: alloc.Block", "same(p)"),
        ("p: Holder", "same_holder(p).block"),
        ("a: &mut alloc.Fixed", "a.alloc(8)?"),
    ] {
        let function = |statement: &str| {
            format!(
                "{DECLARATIONS} fn f({parameters}) -> std.Result<i64, alloc.Error> {{
                    {}
                    return std.Result::<i64, alloc.Error>::Ok(0);
                }}",
                statement.replace('B', value)
            )
        };
        for (statement, messages) in [
            ("let n = [|B|].len;", vec![length]),
            ("let x = [|B|][0];", vec![element]),
        ] {
            assert_rejected(&function(statement), &messages);
        }
        // 代入と参照は場所でないこと自体も既存の規則で診断される。
        for (statement, first, second) in [
            ("[|B|][0] = 1u8;", left, element),
            ("[|B|][0] += 1u8;", left, element),
            ("[|B|].len = 1;", left, length),
            ("byte_ref(&[|B|][0]);", place, element),
            ("number_ref(&[|B|].len);", place, length),
        ] {
            let source = function(&statement.replace("[|", "").replace("|]", ""));
            for profile in PROFILES {
                let messages: Vec<_> = errors(&load_with(&source, profile))
                    .into_iter()
                    .map(|(message, _)| message)
                    .collect();
                assert_eq!(messages.len(), 2, "{messages:?}");
                assert!(messages.iter().any(|m| m == first), "{messages:?}");
                assert!(messages.iter().any(|m| m == second), "{messages:?}");
            }
        }
    }
    assert_accepted(&format!(
        "{DECLARATIONS} fn f(a: &mut alloc.Fixed) -> std.Result<i64, alloc.Error> {{
             let b = a.alloc(8)?; let n = b.len; let x = b[0]; a.free(b);
             return std.Result::<i64, alloc.Error>::Ok(n);
         }}"
    ));
}

#[test]
fn access_does_not_move_the_block_or_hide_a_later_move() {
    let function = |body: &str| {
        format!("{DECLARATIONS} fn f(a: &mut alloc.Fixed, b: alloc.Block) {{ {body} }}")
    };
    assert_accepted(&function("number(b.len); let x = b[0]; drop(&mut a, b);"));
    for body in [
        "drop(&mut a, b); number([|b.len|]);",
        "drop(&mut a, b); let x = [|b[0]|];",
        "number(b.len); drop(&mut a, b); drop(&mut a, [|b|]);",
        "let x = b[0]; drop(&mut a, b); drop(&mut a, [|b|]);",
    ] {
        assert_rejected(&function(body), &["use of moved value"]);
    }
}

fn validated(loaded: &LoadedProgram) -> ValidatedProgram<'_> {
    analyze_program_with_sources(
        &loaded.program,
        checked(loaded),
        None,
        Some(&loaded.sources),
        None,
    )
    .unwrap()
}

#[test]
fn accesses_and_runtime_checks_are_recorded_in_every_body() {
    let source = format!(
        "{DECLARATIONS}
        fn f<T>(x: T, s: &mut Holder, i: u32) {{
            number(s.block.len); s.block[0]; s.block[7] = 1u8; s.block[i] += 1u8;
            byte_ref(&s.block[2]); byte_mut(&mut s.block[3]);
            let g = fn() -> Unit {{
                let mut a = alloc.fixed(8);
                match (a.alloc(8)) {{
                    std.Result::Ok(b) => {{ b.len; b[4]; a.free(b); }},
                    std.Result::Err(_) => {{}}
                }}
                alloc.finish(a);
            }};
        }}
        fn call(s: &mut Holder) {{ f::<i32>(1, &mut s, 1u32); f::<bool>(true, &mut s, 1u32); }}"
    );
    let at = |text: &str| call_at(&source, text, 0);
    let elements = [
        ("s.block[0]", "s.block", true, false),
        ("s.block[7]", "s.block", true, false),
        ("s.block[i]", "s.block", false, false),
        ("s.block[2]", "s.block", true, false),
        ("s.block[3]", "s.block", true, false),
        ("b[4]", "b", true, true),
    ];
    for profile in PROFILES {
        let loaded = load_with(&source, profile);
        let program = validated(&loaded);
        let model = semantic(&loaded);
        let mut concrete = [0, 0];
        for (body, facts) in model.body_analyses.entries() {
            let literal = matches!(body, BodyId::Literal { .. });
            if facts.block_accesses.is_empty() {
                continue;
            }
            let mut expected: HashMap<_, _> = elements
                .iter()
                .filter(|element| element.3 == literal)
                .map(|element| (at(element.0), BlockAccess::Element))
                .collect();
            expected.insert(
                at(if literal { "b.len" } else { "s.block.len" }),
                BlockAccess::Length,
            );
            assert_eq!(facts.block_accesses, expected, "{profile:?} {body:?}");
            if !matches!(body.owner(), BodyOwner::Concrete(_)) {
                continue;
            }
            concrete[usize::from(literal)] += 1;
            let model = program.body_semantics(body).unwrap();
            for &(text, base, signed, _) in elements.iter().filter(|e| e.3 == literal) {
                let site = at(text);
                assert_eq!(program.block_access(body, site), Some(BlockAccess::Element));
                let length = BoundsLength::Block(Span::new(site.start, site.start + base.len()));
                assert_eq!(
                    model.bounds_site_at(site),
                    Some(&BoundsSite::Runtime { signed, length }),
                    "{text}"
                );
            }
        }
        assert_eq!(concrete, [2, 2], "{profile:?}");
    }
}

/// `f` の本体を解析し、`text` の位置にある評価計画を返します。
fn plans_at(source: &str, text: &str) -> Vec<EvaluationPlan> {
    let loaded = load_with(source, TargetProfile::Hosted);
    let program = validated(&loaded);
    let index = loaded
        .program
        .functions
        .iter()
        .position(|f| f.name.value == "f")
        .unwrap();
    let body = BodyId::Function(BodyOwner::Concrete(FunctionId(index)));
    program
        .body_semantics(body)
        .unwrap()
        .evaluation_plans_at(call_at(source, text, 0))
        .to_vec()
}

#[test]
fn an_element_is_read_before_a_later_argument_releases_the_block() {
    let source = format!(
        "{DECLARATIONS} fn f(a: &mut alloc.Fixed, b: alloc.Block) {{ pair(b[0], release(&mut a, b)); }}"
    );
    let plans = plans_at(&source, "pair(b[0], release(&mut a, b))");
    let [EvaluationPlan::OrderedValues { captures }] = plans.as_slice() else {
        panic!("{plans:?}");
    };
    assert_eq!(captures.len(), 1, "{plans:?}");
}

#[test]
fn an_assigned_element_is_checked_before_the_right_hand_side() {
    let source = format!(
        "{DECLARATIONS} fn f(b: &mut alloc.Block) {{ b[0] = same_byte(1u8); }}
        fn same_byte(x: u8) -> u8 {{ return x; }}"
    );
    let plans = plans_at(&source, "b[0] = same_byte(1u8)");
    let [EvaluationPlan::AssignmentPlace { anchors }] = plans.as_slice() else {
        panic!("{plans:?}");
    };
    assert_eq!(anchors[0].anchor.access, call_at(&source, "b[0]", 0));
}

#[test]
fn a_propagating_index_keeps_the_address_of_the_block() {
    for (access, statement, expected) in [
        (
            "&",
            "let x = b[attempt()?];",
            EvaluationTempKind::ReadOnlyPlacePointer,
        ),
        (
            "&mut",
            "b[attempt()?] = 1u8;",
            EvaluationTempKind::PlacePointer,
        ),
    ] {
        let source = format!(
            "{DECLARATIONS} fn f(b: {access} alloc.Block) -> std.Result<Unit, alloc.Error> {{
                {statement} return std.Result::<Unit, alloc.Error>::Ok(());
            }}"
        );
        let loaded = load_with(&source, TargetProfile::Hosted);
        let program = validated(&loaded);
        let model = semantic(&loaded);
        let block = ResolvedType::Struct(model.alloc.as_ref().unwrap().block);
        let kinds: Vec<_> = model
            .body_analyses
            .entries()
            .filter_map(|(body, _)| program.body_evaluation_temp_requests(body))
            .flatten()
            .filter(|request| request.ty == block)
            .map(|request| request.kind)
            .collect();
        assert_eq!(kinds, [expected], "{statement}");
    }
}
