use super::*;
use crate::types::{ReferenceAccess, ReferenceArgumentKind, SubsliceSource, TempRole};

const CALLEES: &str = "
    fn read(xs: &[u8]) {}
    fn write(xs: &mut [u8]) {}
    fn read_two(x: &[u8], y: &[u8]) {}
    fn whole(b: &alloc.Block) {}
    fn whole_mut(b: &mut alloc.Block) {}
    fn ints(xs: &[i32]) {}
    fn i8s(xs: &[i8]) {}
    fn i8s_mut(xs: &mut [i8]) {}
    fn any<T>(x: &T) {}
    fn tagged<T>(xs: &[u8], x: T) {}
    fn at(n: i64) -> i64 { return n; }
    struct Sink { n: i64 }
    trait Reader { fn consume(self: &Self, xs: &[u8]); }
    impl Sink {
        fn put(self: &Self, xs: &[u8]) {}
        fn fill(self: &Self, xs: &mut [u8]) {}
    }
    impl Reader for Sink { fn consume(self: &Self, xs: &[u8]) {} }
    extern \"C\" fn c_read(data: &[u8], #[length_of(data)] n: size_t) -> i32;
    extern \"C\" fn c_short(#[length_of(data)] n: i32, data: &[u8]) -> i32;
    extern \"C\" fn c_write(data: &mut [u8], #[length_of(data)] n: size_t) -> i32;
    ";

fn with(base: &Base, statement: &str) -> String {
    format!("{}{CALLEES}", base.with(statement))
}

fn unmark(statement: &str) -> String {
    statement.replace("[|", "").replace("|]", "")
}

#[test]
fn every_base_lends_the_whole_block_and_its_ranges() {
    for base in WRITABLE.iter().chain(READ_ONLY) {
        for statement in [
            "read(&B);",
            "read(&B[0..2]); read(&B[0..0]); read(&B[3..3]);",
            "read(&B[at(1)..at(2)]); read(&B[0..B.len]);",
            "read_two(&B, &B[1..2]); read(&B); number(B.len);",
            "tagged::<i32>(&B, 1); tagged(&B[0..1], true);",
            "let sink = Sink { n: 1 }; sink.put(&B); sink.put(&B[0..1]); sink.consume(&B); sink.consume(&B[0..1]);",
            "c_read(&B); c_read(&B[0..0]); c_short(&B); c_short(&B[1..2]);",
            "if let t = strview::from_utf8(&B) { number(t.len); } else {}",
            "if let t = strview::from_utf8(&B[at(0)..2]) { number(t.len); } else {}",
        ] {
            assert_accepted(&with(base, statement));
        }
    }
}

#[test]
fn writable_bases_lend_the_mutable_slices_that_read_only_bases_reject() {
    let statements = [
        "write(&mut [|B|]);",
        "write(&mut [|B|][0..2]);",
        "write(&mut [|B|][at(1)..at(1)]);",
        "c_write(&mut [|B|]);",
        "c_write(&mut [|B|][0..0]);",
        "let sink = Sink { n: 1 }; sink.fill(&mut [|B|]);",
        "let sink = Sink { n: 1 }; sink.fill(&mut [|B|][0..1]);",
    ];
    for base in WRITABLE {
        for statement in statements {
            assert_accepted(&with(base, &unmark(statement)));
        }
    }
    for base in READ_ONLY {
        let message = format!(
            "cannot create mutable reference to immutable place `{}`",
            base.root
        );
        for statement in statements {
            assert_rejected(&with(base, statement), &[&message]);
        }
    }
}

#[test]
fn the_access_of_a_slice_argument_must_match_the_parameter() {
    let access = "reference argument access does not match the parameter";
    let missing =
        "reference parameter requires an explicit reference argument with matching access";
    for (statement, message) in [
        ("read([|&mut B|]);", access),
        ("write([|&B|]);", access),
        ("read([|&mut B[0..1]|]);", access),
        ("write([|&B[0..1]|]);", access),
        ("read([|B|]);", missing),
    ] {
        assert_rejected(&with(&WRITABLE[2], statement), &[message]);
    }
}

#[test]
fn only_a_byte_slice_parameter_turns_a_block_into_a_slice() {
    let place = "reference argument requires a place";
    let range = "subslice ranges are only allowed in slice arguments";
    for base in WRITABLE {
        for statement in ["whole(&B); whole_mut(&mut B);", "any(&B);"] {
            assert_accepted(&with(base, statement));
        }
        for (statement, message) in [
            ("ints([|&B|]);", "expected `&[i32]`, found `&[u8]`"),
            ("ints([|&B[0..1]|]);", "expected `&[i32]`, found `&[u8]`"),
            ("i8s([|&B|]);", "expected `&[i8]`, found `&[u8]`"),
            (
                "i8s_mut([|&mut B[0..1]|]);",
                "expected `&mut [i8]`, found `&mut [u8]`",
            ),
        ] {
            assert_rejected(&with(base, statement), &[message]);
        }
        for statement in ["whole([|&|]B[0[|..|]1]);", "any([|&|]B[0[|..|]1]);"] {
            assert_rejected(&with(base, statement), &[place, range]);
        }
    }
}

#[test]
fn a_generic_reference_keeps_the_block_type() {
    let source = format!(
        "{DECLARATIONS}{CALLEES} fn same_type<T>(x: &T, y: &T) {{}}
         fn f(b: &alloc.Block, xs: &[u8]) {{ same_type(&b, &b); any(&b); any::<alloc.Block>(&b); }}"
    );
    assert_accepted(&source);
    for profile in PROFILES {
        let loaded = load_with(&source, profile);
        let program = validated(&loaded);
        let model = semantic(&loaded);
        let block = ResolvedType::Struct(model.alloc.as_ref().unwrap().block);
        for text in ["same_type(&b, &b)", "any(&b)"] {
            let site = Span::new(
                call_at(&source, text, 0).end - 3,
                call_at(&source, text, 0).end - 1,
            );
            let reference = program.reference_argument_at(site).unwrap();
            assert_eq!(reference.ty, block, "{text}");
            assert_eq!(reference.kind, ReferenceArgumentKind::Address, "{text}");
        }
    }
}

#[test]
fn endpoints_accept_exactly_the_integer_types_of_a_slice() {
    let integers = ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64"];
    for container in ["alloc.Block", "[u8]"] {
        for statement in [
            "read(&b[[|i|]..j]);",
            "read(&b[j..[|i|]]);",
            "write(&mut b[[|i|]..j]);",
            "write(&mut b[j..[|i|]]);",
            "c_read(&b[[|i|]..j]);",
        ] {
            let function = |ty: &str, other: &str, statement: &str| {
                format!(
                    "{DECLARATIONS}{CALLEES} fn f(b: &mut {container}, i: {ty}, j: {other}) {{ {statement} }}"
                )
            };
            for ty in integers {
                for other in ["i64", "u8"] {
                    assert_accepted(&function(ty, other, &unmark(statement)));
                }
            }
            for ty in ["bool", "f32", "f64", "char"] {
                let message = format!("a subslice endpoint does not accept `{ty}`");
                assert_rejected(&function(ty, "i64", statement), &[&message]);
            }
        }
    }
}

#[test]
fn constant_endpoints_are_rejected_only_when_no_length_can_satisfy_them() {
    let negative = "subslice endpoint `-1` cannot be negative";
    let reversed = "subslice start `2` exceeds end `1`";
    for base in WRITABLE {
        for (range, messages) in [
            ("[|-1|]..2", vec![negative]),
            ("2[|..|]1", vec![reversed]),
            ("at(0)..[|-1|]", vec![negative]),
        ] {
            for call in ["read(&B[R]);", "write(&mut B[R]);", "c_read(&B[R]);"] {
                let statement = call.replace('R', range);
                assert_rejected(&with(base, &statement), &messages);
            }
            let text = "if let t = strview::from_utf8(&B[R]) {} else {}";
            let statement = text.replace('R', range);
            assert_rejected(&with(base, &statement), &messages);
        }
        for range in [
            "0..9223372036854775807i64",
            "18446744073709551615u64..18446744073709551615u64",
            "9..9",
        ] {
            assert_accepted(&with(base, &format!("read(&B[{range}]);")));
        }
    }
}

#[test]
fn temporaries_must_be_bound_before_lending_their_bytes() {
    let message = "bind the `alloc.Block` to a variable before borrowing its bytes";
    for (parameters, value) in [
        ("p: alloc.Block", "same(p)"),
        ("p: Holder", "same_holder(p).block"),
        ("a: &mut alloc.Fixed", "a.alloc(8)?"),
    ] {
        for statement in [
            "read(&[|B|]);",
            "read(&[|B|][0..1]);",
            "write(&mut [|B|]);",
            "write(&mut [|B|][0..1]);",
            "c_read(&[|B|]);",
            "if let t = strview::from_utf8(&[|B|]) {} else {}",
            "if let t = strview::from_utf8(&[|B|][0..1]) {} else {}",
        ] {
            let source = format!(
                "{DECLARATIONS}{CALLEES} fn f({parameters}) -> std.Result<i64, alloc.Error> {{
                    {}
                    return std.Result::<i64, alloc.Error>::Ok(0);
                }}",
                statement.replace('B', value)
            );
            assert_rejected(&source, &[message]);
        }
    }
}

#[test]
fn a_field_named_bytes_follows_the_same_rules() {
    let function = |body: &str| {
        format!(
            "{DECLARATIONS}{CALLEES} #[move] struct Buffer {{ bytes: alloc.Block }}
             fn same_buffer(b: Buffer) -> Buffer {{ return b; }}
             fn f(b: &mut Buffer, p: Buffer) {{ {body} }}"
        )
    };
    assert_accepted(&function(
        "read(&b.bytes); write(&mut b.bytes); read(&b.bytes[0..1]); write(&mut b.bytes[0..1]);",
    ));
    assert_rejected(
        &function("read(&[|same_buffer(p).bytes|]);"),
        &["bind the `alloc.Block` to a variable before borrowing its bytes"],
    );
}

#[test]
fn lending_does_not_hide_a_later_move() {
    let moved = "use of moved value";
    let overlap = "reference argument overlaps a move in another argument of the same call";
    let function = |body: &str| {
        format!(
            "{DECLARATIONS}{CALLEES} fn mixed(xs: &[u8], n: u8) {{}}
             fn f(a: &mut alloc.Fixed, p: alloc.Block) {{ let mut b = p; {body} }}"
        )
    };
    for lend in [
        "read(&b);",
        "write(&mut b);",
        "read(&b[0..at(1)]);",
        "write(&mut b[0..1]);",
        "c_read(&b);",
        "c_write(&mut b[0..0]);",
        "if let t = strview::from_utf8(&b) {} else {}",
        "if let t = strview::from_utf8(&b[0..1]) {} else {}",
    ] {
        assert_accepted(&function(&format!("{lend} a.free(b);")));
        assert_rejected(
            &function(&format!("{lend} a.free(b); a.free([|b|]);")),
            &[moved],
        );
    }
    for (body, message) in [
        ("a.free(b); read(&[|b|]);", moved),
        (
            "a.free(b); if let t = strview::from_utf8(&[|b|]) {} else {}",
            moved,
        ),
        ("mixed([|&b|], release(&mut a, b));", overlap),
        ("mixed([|&b[0..1]|], release(&mut a, b));", overlap),
    ] {
        assert_rejected(&function(body), &[message]);
    }
}

#[test]
fn a_borrowed_text_protects_the_block_it_came_from() {
    for argument in ["&b", "&b[0..0]"] {
        let source = format!(
            "{DECLARATIONS}{CALLEES} fn f(b: &mut alloc.Block) {{
                if let t = strview::from_utf8({argument}) {{ [|b[0]|] = 1u8; number(t.len); }} else {{ b[0] = 1u8; }}
                b[0] = 1u8;
            }}"
        );
        assert_rejected(
            &source,
            &["cannot change, mutably borrow or move this place while `t` borrows it"],
        );
    }
}

#[test]
fn arguments_and_plans_keep_the_place_and_capture_it_once() {
    let source = format!(
        "{DECLARATIONS}{CALLEES}
        fn f<T>(x: T, s: &mut Holder) {{
            read(&s.block); write(&mut s.block);
            read(&s.block[at(1)..2u8]); write(&mut s.block[0..0]);
            let g = fn() -> Unit {{
                let mut a = alloc.fixed(8);
                match (a.alloc(8)) {{
                    std.Result::Ok(b) => {{ read(&b); a.free(b); }},
                    std.Result::Err(_) => {{}}
                }}
                alloc.finish(a);
            }};
        }}
        fn unused(s: &Holder) {{ c_read(&s.block); }}
        fn call(s: &mut Holder) {{ f::<i32>(1, &mut s); f::<bool>(true, &mut s); }}"
    );
    let shared = (
        ReferenceAccess::Shared,
        EvaluationTempKind::ReadOnlyPlacePointer,
    );
    let mutable = (ReferenceAccess::Mutable, EvaluationTempKind::PlacePointer);
    let arguments = [
        ("&s.block)", 1, "s.block", shared, 0),
        ("&mut s.block)", 5, "s.block", mutable, 0),
        ("&s.block[at(1)..2u8])", 1, "s.block", shared, 0),
        ("&mut s.block[0..0])", 5, "s.block", mutable, 0),
        ("&b)", 1, "b", shared, 0),
        ("&s.block)", 1, "s.block", shared, 1),
    ];
    for profile in PROFILES {
        let loaded = load_with(&source, profile);
        let program = validated(&loaded);
        let model = semantic(&loaded);
        let block = ResolvedType::Struct(model.alloc.as_ref().unwrap().block);
        let mut found = [0; 6];
        for (body, facts) in model.body_analyses.entries() {
            if !matches!(body.owner(), BodyOwner::Concrete(_)) {
                continue;
            }
            let model = program.body_semantics(body).unwrap();
            for (index, (text, amp, base, (access, pointer), nth)) in
                arguments.into_iter().enumerate()
            {
                let marked = call_at(&source, text, nth);
                let site = Span::new(marked.start, marked.end - 1);
                let base = Span::new(site.start + amp, site.start + amp + base.len());
                if !facts.buffer_accesses.contains_key(&site) {
                    continue;
                }
                found[index] += 1;
                assert_eq!(program.buffer_access(body, site), Some(BufferAccess::Range));
                let reference = model.reference_argument_at(site).unwrap();
                assert_eq!(reference.access, access);
                let fields = usize::from(base.end - base.start > 1);
                assert_eq!(reference.path.projections.len(), fields, "{text}");
                let plans = model.evaluation_plans_at(site);
                let ranged = text.contains("..");
                let role = if ranged {
                    assert_eq!(
                        reference.kind,
                        ReferenceArgumentKind::Subslice {
                            source: SubsliceSource::Buffer
                        }
                    );
                    let [
                        EvaluationPlan::ReferencePlace { anchors, .. },
                        EvaluationPlan::Subslice(plan),
                    ] = plans
                    else {
                        panic!("{plans:?}");
                    };
                    assert!(anchors.is_empty());
                    assert!(plan.start.operand.end < plan.end.operand.start);
                    TempRole::SubsliceBase
                } else {
                    assert_eq!(reference.kind, ReferenceArgumentKind::BufferSlice);
                    let [EvaluationPlan::ReferencePlace { anchors, .. }] = plans else {
                        panic!("{plans:?}");
                    };
                    assert_eq!(anchors.len(), 1);
                    assert_eq!(anchors[0].anchor.access, base);
                    TempRole::ReferenceAnchor
                };
                let bases: Vec<_> = program
                    .body_evaluation_temp_requests(body)
                    .unwrap()
                    .iter()
                    .filter(|request| request.key.owner == site && request.ty == block)
                    .map(|request| (request.key.role, request.kind))
                    .collect();
                assert_eq!(bases, [(role, pointer)], "{text}");
            }
        }
        assert_eq!(found, [2, 2, 2, 2, 2, 1], "{profile:?}");
    }
}

#[test]
fn a_range_is_checked_before_later_operands() {
    for (call, captures) in [
        ("tagged(&b[0..1], at(1))", 1),
        ("tagged(&b[at(0)..1], at(1))", 1),
    ] {
        let source = format!("{DECLARATIONS}{CALLEES} fn f(b: &alloc.Block) {{ {call}; }}");
        let loaded = load_with(&source, TargetProfile::Hosted);
        let program = validated(&loaded);
        let site = call_at(&source, call, 0);
        let plans = program.evaluation_plans_at(site);
        let [EvaluationPlan::OrderedValues { captures: actual }] = plans else {
            panic!("{plans:?}");
        };
        assert_eq!(actual.len(), captures);
        assert_eq!(actual[0].operand().start, site.start + "tagged(".len());
    }
}

#[test]
fn propagating_endpoints_and_operands_have_complete_plans() {
    for statement in [
        "read(&b[attempt()?..2]);",
        "write(&mut b[0..attempt()?]);",
        "tagged(&b, attempt()?);",
        "tagged(&b[0..1], attempt()?);",
        "if let t = strview::from_utf8(&b[0..attempt()?]) {} else {}",
    ] {
        assert_accepted(&format!(
            "{DECLARATIONS}{CALLEES} fn f(b: &mut alloc.Block) -> std.Result<Unit, alloc.Error> {{
                {statement} return std.Result::<Unit, alloc.Error>::Ok(());
            }}"
        ));
    }
}
