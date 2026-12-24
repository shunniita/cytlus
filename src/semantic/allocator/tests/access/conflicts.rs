use super::*;

const CALLEES: &str = "
    #[move] struct Deep { holder: Holder, n: i64 }
    struct Pair { first: u8, n: i64 }
    enum Item { Full(u8, i64), Empty }
    fn read(xs: &[u8]) {}
    fn write(xs: &mut [u8]) -> i64 { return 0; }
    fn tagged(xs: &[u8], n: i64) -> i64 { return n; }
    fn tagged_mut(xs: &mut [u8], n: i64) -> i64 { return n; }
    fn seen(b: &alloc.Block, n: i64) -> i64 { return n; }
    fn byte(x: &u8, n: i64) -> i64 { return n; }
    fn byte_set(x: &mut u8, n: i64) -> i64 { return n; }
    fn value(x: u8, n: i64) -> i64 { return n; }
    fn both(x: &[u8], y: &[u8]) {}
    fn both_mut(x: &mut [u8], y: &mut [u8]) {}
    fn same_int(n: i64) -> i64 { return n; }
    fn start() -> i64 { return 0; }
    fn end() -> i64 { return 1; }
    fn touch<T>(x: &mut T) -> i64 { return 0; }
    fn shrink(a: &mut alloc.Fixed, b: &mut alloc.Block) -> i64 { a.resize(&mut b, 0); return 0; }
    fn shrink_any<A: alloc.Allocator>(a: &mut A, b: &mut alloc.Block) -> i64 { a.resize(&mut b, 0); return 0; }
    fn rel(a: &mut alloc.Fixed, b: alloc.Block) -> i64 { a.free(b); return 0; }
    fn rel_holder(a: &mut alloc.Fixed, s: Holder) -> i64 {
        let Holder { block: b, .. } = s; a.free(b); return 0;
    }
    fn rel_deep(a: &mut alloc.Fixed, d: Deep) -> i64 {
        let Deep { holder: s, .. } = d; return rel_holder(&mut a, s);
    }
    struct Sink { n: i64 }
    impl Sink {
        fn put(self: &Self, xs: &[u8]) {}
        fn fill(self: &Self, xs: &mut [u8]) {}
    }
    trait Touch {
        fn look(self: &Self, n: i64) -> i64;
        fn change(self: &mut Self, n: i64) -> i64;
        fn eat(self: Self) -> i64;
    }
    impl Touch for alloc.Block {
        fn look(self: &Self, n: i64) -> i64 { return n; }
        fn change(self: &mut Self, n: i64) -> i64 { return n; }
        fn eat(self: Self) -> i64 { return 0; }
    }
    ";

const LOAN: &str = "cannot change, mutably borrow or move this place while `t` borrows it";
const MUTATED: &str = "place overlaps a mutable reference call in the same full expression";
const CONSUMED: &str = "reference argument overlaps a move in another argument of the same call";
const PAIRED: &str = "overlapping reference arguments are not allowed when either is mutable";
const MOVED: &str = "use of moved value";

/// 文の `B` はブロック、`O` は `owners` の各要素、`M` は根を消費する式に置き換わる。
struct Owner {
    function: &'static str,
    block: &'static str,
    /// ブロック自身と、それを含む場所。
    owners: &'static [&'static str],
    /// 所有する基底だけが持つ、根を消費する式と上書きする文。
    owned: Option<(&'static str, &'static str)>,
}

const OWNERS: &[Owner] = &[
    Owner {
        function: "fn f(a: &mut alloc.Fixed, c: &mut alloc.Block, p: alloc.Block, q: alloc.Block) {
            let mut b = p; $
        }",
        block: "b",
        owners: &["b"],
        owned: Some(("rel(&mut a, b)", "[|b|] = q;")),
    },
    Owner {
        function: "fn f(a: &mut alloc.Fixed, c: &mut alloc.Block, p: alloc.Block, q: alloc.Block) {
            let mut s = Holder { block: p, id: 1 }; $
        }",
        block: "s.block",
        owners: &["s.block", "s"],
        owned: Some((
            "rel_holder(&mut a, s)",
            "[|s|] = Holder { block: q, id: 2 };",
        )),
    },
    Owner {
        function: "fn f(a: &mut alloc.Fixed, c: &mut alloc.Block, p: Holder, q: Holder) {
            let mut d = Deep { holder: p, n: 1 }; $
        }",
        block: "d.holder.block",
        owners: &["d.holder.block", "d.holder", "d"],
        owned: Some(("rel_deep(&mut a, d)", "[|d|] = Deep { holder: q, n: 2 };")),
    },
    Owner {
        function: "fn f(a: &mut alloc.Fixed, c: &mut alloc.Block, b: &mut alloc.Block) { $ }",
        block: "b",
        owners: &["b"],
        owned: None,
    },
    Owner {
        function: "fn f(a: &mut alloc.Fixed, c: &mut alloc.Block, s: &mut Holder) { $ }",
        block: "s.block",
        owners: &["s.block", "s"],
        owned: None,
    },
    Owner {
        function: "fn f(a: &mut alloc.Fixed, c: &mut alloc.Block, d: &mut Deep) { $ }",
        block: "d.holder.block",
        owners: &["d.holder.block", "d.holder", "d"],
        owned: None,
    },
];

impl Owner {
    fn with(&self, statement: &str) -> String {
        let consume = self.owned.map_or("", |(consume, _)| consume);
        let statement = statement.replace('M', consume).replace('B', self.block);
        format!(
            "{DECLARATIONS}{CALLEES}{}",
            self.function.replace('$', &statement)
        )
    }
}

fn owned() -> impl Iterator<Item = (&'static Owner, &'static str)> {
    OWNERS
        .iter()
        .filter_map(|owner| owner.owned.map(|(_, overwrite)| (owner, overwrite)))
}

/// 参照引数の `b` を基底にした本体。
fn borrowed(body: &str) -> String {
    format!(
        "{DECLARATIONS}{CALLEES}
         fn f(a: &mut alloc.Fixed, b: &mut alloc.Block, c: &mut alloc.Block) {{ {body} }}"
    )
}

/// 値で受けた `b` を基底にした本体。
fn taken(body: &str) -> String {
    format!(
        "{DECLARATIONS}{CALLEES}
         fn f(a: &mut alloc.Fixed, p: alloc.Block, q: alloc.Block) {{ let mut b = p; {body} }}"
    )
}

#[test]
fn a_borrowed_text_blocks_every_change_until_its_branch_ends() {
    let changes = [
        "a.resize([|&mut B|], 1);",
        "shrink_any(&mut a, [|&mut B|]);",
        "[|B[0]|] = 1u8;",
        "[|B[0]|] += 1u8;",
        "write([|&mut B|]);",
        "write([|&mut B[0..0]|]);",
        "byte_set([|&mut B[0]|], 1);",
        "[|B|].change(1);",
        "defer a.resize([|&mut B|], 1);",
        "if t.len == 0 { a.resize([|&mut B|], 1); }",
        "while t.len == 0 { a.resize([|&mut B|], 1); }",
        "for ch in t { [|B[0]|] = 1u8; }",
        "if let u = t[0..1] { [|B[0]|] = 1u8; } else {}",
        "if let u = t[0..1] {} else { [|B[0]|] = 1u8; }",
        "if let u = strview::from_utf8(&B) {} else {} [|B[0]|] = 1u8;",
    ];
    for owner in OWNERS {
        for source in ["&B", "&B[start()..end()]", "&B[0..0]"] {
            let borrow = |body: &str| {
                owner.with(&format!(
                    "if let t = strview::from_utf8({source}) {{ {body} }} else {{}}"
                ))
            };
            for change in changes {
                assert_rejected(&borrow(change), &[LOAN]);
            }
            for lent in owner.owners {
                assert_rejected(&borrow(&format!("touch([|&mut {lent}|]);")), &[LOAN]);
            }
            assert_accepted(&borrow(
                "read(&B); number(B.len); value(B[0], 1); byte(&B[0], 1); seen(&B, 1); B.look(1);
                 if let u = strview::from_utf8(&B) { number(t.len + u.len); } else {}
                 defer number(B.len);",
            ));
            assert_accepted(&borrow(
                "a.resize(&mut c, 1); c[0] = 1u8;
                 match (a.alloc(1)) {
                     std.Result::Ok(other) => { a.free(other); },
                     std.Result::Err(_) => {}
                 }",
            ));
            assert_accepted(&owner.with(&format!(
                "if let t = strview::from_utf8({source}) {{ number(t.len); }}
                 else {{ a.resize(&mut B, 1); B[0] = 1u8; }}
                 a.resize(&mut B, 1); B[0] = 1u8;"
            )));
        }
    }
}

#[test]
fn a_borrowed_text_blocks_moves_and_replacement_of_the_owner() {
    for (owner, overwrite) in owned() {
        let root = owner.owners.last().unwrap();
        let consume = owner
            .owned
            .unwrap()
            .0
            .replace(&format!(", {root})"), &format!(", [|{root}|])"));
        for source in ["&B", "&B[0..0]"] {
            let borrow = |body: &str| {
                owner.with(&format!(
                    "if let t = strview::from_utf8({source}) {{ {body} }} else {{}}"
                ))
            };
            for body in [
                format!("{consume};"),
                format!("let moved = [|{root}|];"),
                format!("defer {consume};"),
                format!("defer {{ {consume}; }}"),
                format!("if let u = t[0..1] {{ {consume}; }} else {{}}"),
                overwrite.to_owned(),
            ] {
                assert_rejected(&borrow(&body), &[LOAN]);
            }
            assert_accepted(&owner.with(&format!(
                "if let t = strview::from_utf8({source}) {{ number(t.len); }} else {{}} M;"
            )));
            assert_accepted(&owner.with(&format!(
                "if let t = strview::from_utf8({source}) {{ return; }} else {{ M; }}"
            )));
            assert_accepted(&owner.with(&format!(
                "defer M; if let t = strview::from_utf8({source}) {{ return; }} else {{}}"
            )));
        }
    }
}

#[test]
fn a_borrowed_text_leaves_the_neighbouring_fields_free() {
    for (parameter, base, updates) in [
        (
            "s: &mut Holder",
            "s.block",
            "s.id = t.len; s.id += 1; touch(&mut s.id);",
        ),
        (
            "d: &mut Deep",
            "d.holder.block",
            "d.n = t.len; d.holder.id += 1; touch(&mut d.n);",
        ),
    ] {
        for range in ["", "[0..0]"] {
            assert_accepted(&format!(
                "{DECLARATIONS}{CALLEES} fn f({parameter}) {{
                     if let t = strview::from_utf8(&{base}{range}) {{ {updates} }} else {{}}
                     tagged(&{base}{range}, touch(&mut {}));
                 }}",
                if base == "s.block" {
                    "s.id"
                } else {
                    "d.holder.id"
                }
            ));
        }
    }
}

#[test]
fn a_borrow_conflicts_with_a_mutable_lend_elsewhere_in_the_expression() {
    let statements = [
        "tagged([|&B|], L);",
        "tagged([|&B[0..1]|], L);",
        "tagged([|&B[0..0]|], same_int(same_int(L)));",
        "tagged([|&B[0..L]|], 1);",
        "tagged([|&B[L..1]|], 1);",
        "seen([|&B|], L);",
        "[|B|].look(L);",
        "byte([|&B[0]|], L);",
        "value([|B[0]|], L);",
        "[|B[L]|] = 1u8;",
        "[|B[L]|] += 1u8;",
        "[|B[0]|] = L as u8;",
        "[|B[0]|] |= L as u8;",
        "let n = [|B.len|] + L;",
        "let n = L + [|B.len|];",
        "let x = [|B[0]|] == 0u8 && L == 0;",
        "let x = L == 0 || [|B[0]|] == 0u8;",
        "let x = Pair { first: [|B[0]|], n: L };",
        "let x = Item::Full([|B[0]|], L);",
        "let xs: [i64; 2] = [[|B.len|], L];",
        "if tagged([|&B|], L) == 0 {}",
        "while tagged([|&B|], L) == 0 {}",
        "match (tagged([|&B|], L)) { _ => {} }",
        "tagged([|&B|], if (true) { L } else { 0 });",
        "tagged([|&B|], match (1) { 1 => L, _ => 0 });",
        "defer tagged([|&B|], L);",
        "if let t = strview::from_utf8([|&B[0..L]|]) {} else {}",
    ];
    for owner in OWNERS {
        let direct = format!("shrink(&mut a, &mut {})", owner.block);
        let parents = owner
            .owners
            .iter()
            .map(|lent| format!("touch(&mut {lent})"));
        for lend in std::iter::once(direct).chain(parents) {
            for statement in statements {
                assert_rejected(&owner.with(&statement.replace('L', &lend)), &[MUTATED]);
            }
            for statement in [
                "let n = L; tagged(&B, n);",
                "tagged(&c, L);",
                "value(1u8, L);",
            ] {
                assert_accepted(&owner.with(&statement.replace('L', &lend)));
            }
        }
    }
}

#[test]
fn a_completed_read_does_not_conflict_with_a_later_lend() {
    for owner in OWNERS {
        for statement in [
            "a.resize(&mut B, B.len * 2);",
            "a.resize(&mut B, B[0] as i64);",
            "a.resize(&mut B, tagged(&B, 1));",
            "let pair = (tagged(&B[0..1], 1), shrink(&mut a, &mut B));",
            "let pair = (B[0], shrink(&mut a, &mut B));",
            "if tagged(&B, 1) == 0 { shrink(&mut a, &mut B); }",
            "let n = if (B[0] == 0u8) { shrink(&mut a, &mut B) } else { B.len };",
            "match (B[0]) { 0u8 => { shrink(&mut a, &mut B); }, _ => {} }",
            "for i in B.len..shrink(&mut a, &mut B) {}",
        ] {
            assert_accepted(&owner.with(statement));
        }
    }
}

#[test]
fn a_borrow_conflicts_with_a_move_in_another_argument_but_a_read_does_not() {
    for (owner, _) in owned() {
        for statement in [
            "tagged([|&B|], M);",
            "tagged([|&B[0..1]|], M);",
            "tagged([|&B[0..0]|], same_int(same_int(M)));",
            "tagged_mut([|&mut B|], M);",
            "seen([|&B|], M);",
            "[|B|].look(M);",
            "[|B|].change(M);",
            "byte([|&B[0]|], M);",
            "byte_set([|&mut B[0]|], M);",
            "tagged([|&B|], if (B.len > 1) { M } else { 0 });",
            "tagged([|&B|], match (1) { 1 => M, _ => 0 });",
            "value(B[0], value(B[1], tagged([|&B|], M)));",
            "if tagged([|&B|], M) == 0 {}",
            "defer { tagged([|&B|], M); }",
        ] {
            assert_rejected(&owner.with(statement), &[CONSUMED]);
        }
        for statement in [
            "[|B[0]|] = M as u8;",
            "[|B[0]|] += M as u8;",
            "[|B[M]|] = 1u8;",
            "let x = [|B[M]|];",
            "byte(&[|B[M]|], 1);",
            "let x = value(1u8, M) + value([|B[0]|], 1);",
            "let x = Pair { n: M, first: [|B[0]|] };",
            "let x = M == 0 && [|B[0]|] == 0u8;",
        ] {
            assert_rejected(&owner.with(statement), &[MOVED]);
        }
        for statement in [
            "value(B[0], M);",
            "value(B[start()], same_int(M));",
            "value(B[0], if (B.len > 1) { M } else { 0 });",
            "value(B[0], value(B[1], value(B[2], M)));",
            "let x = (B[0] as i64) + M;",
            "let x = (B[0] as i64) | M;",
            "let x = (B[0], M);",
            "let x = Pair { first: B[0], n: M };",
            "let x = Item::Full(B[0], M);",
            "let xs: [i64; 2] = [B.len, M];",
            "let x = B[0] == 0u8 && M == 0;",
            "let x = tagged(&B, 1) + M;",
            "match (value(B[0], M)) { _ => {} }",
            "let mut xs: [i64; 2] = [0, 0]; xs[B[0]] = M;",
        ] {
            assert_accepted(&owner.with(statement));
        }
    }
}

#[test]
fn endpoints_cannot_move_or_lend_the_block_they_slice() {
    let calls = [
        "read(&R);",
        "tagged_mut(&mut R, 1);",
        "let sink = Sink { n: 1 }; sink.put(&R);",
        "let sink = Sink { n: 1 }; sink.fill(&mut R);",
    ];
    for (owner, _) in owned() {
        for call in calls {
            for range in ["[|B[M..1]|]", "[|B[0..M]|]"] {
                assert_rejected(&owner.with(&call.replace('R', range)), &[MOVED]);
            }
            for range in ["B[rel(&mut a, q)..1]", "B[0..rel(&mut a, q)]"] {
                assert_accepted(&taken(&call.replace('R', range).replace('B', "b")));
            }
        }
    }
    for call in calls {
        for range in ["b[b.eat()..1]", "b[0..b.eat()]"] {
            let call = call.replace('R', &format!("[|{range}|]"));
            assert_rejected(&taken(&call), &[MOVED]);
        }
        for range in [
            "b[shrink(&mut a, &mut c)..1]",
            "b[0..shrink(&mut a, &mut c)]",
        ] {
            assert_accepted(&borrowed(&call.replace('R', range)));
        }
    }
}

#[test]
fn blocks_and_slices_overlap_by_the_same_rules() {
    let rejected = [
        ("both_mut(&mut b, [|&mut b|]);", PAIRED),
        ("both_mut(&mut b[0..1], [|&mut b[1..2]|]);", PAIRED),
        ("both_mut(&mut b[0..0], [|&mut b[0..0]|]);", PAIRED),
        ("byte_two(&mut b[0], [|&mut b[0]|]);", PAIRED),
        ("byte_two(&mut b[0], [|&mut b[b.len - 1]|]);", PAIRED),
        ("byte([|&b[0]|], byte_set(&mut b[0], 1));", MUTATED),
        ("byte([|&b[0]|], byte_set(&mut b[start()], 1));", MUTATED),
        ("tagged([|&b|], byte_set(&mut b[0], 1));", MUTATED),
        ("let n = [|b.len|] + write(&mut b);", MUTATED),
        ("let n = [|b.len|] + write(&mut b[0..1]);", MUTATED),
    ];
    let accepted = [
        "both(&b, &b[0..1]);",
        "both_mut(&mut b, &mut c);",
        "byte_two(&mut b[0], &mut b[1]);",
        "byte(&b[0], byte_set(&mut b[1], 1));",
        "byte_set(&mut b[0], b.len);",
        "tagged_mut(&mut b, b.len);",
        "let n = b.len + byte_set(&mut b[0], 1);",
        "let n = b.len + byte_set(&mut b[start()], 1);",
    ];
    for container in ["alloc.Block", "[u8]"] {
        let function = |body: &str| {
            format!(
                "{DECLARATIONS}{CALLEES} fn byte_two(x: &mut u8, y: &mut u8) {{}}
                 fn f(b: &mut {container}, c: &mut {container}) {{ {body} }}"
            )
        };
        for (body, message) in rejected {
            assert_rejected(&function(body), &[message]);
        }
        for body in accepted {
            assert_accepted(&function(body));
        }
    }
}

#[test]
fn a_wrapper_cannot_receive_itself_and_its_own_block() {
    let function = |body: &str| {
        format!(
            "{DECLARATIONS}{CALLEES} #[move] struct Pool {{ inner: alloc.Fixed, block: alloc.Block }}
             impl alloc.Allocator for Pool {{
                 fn alloc(self: &mut Self, n: i64) -> std.Result<alloc.Block, alloc.Error> {{
                     return self.inner.alloc(n);
                 }}
                 fn resize(self: &mut Self, b: &mut alloc.Block, n: i64) -> std.Result<Unit, alloc.Error> {{
                     return self.inner.resize(&mut b, n);
                 }}
                 fn free(self: &mut Self, b: alloc.Block) {{ self.inner.free(b); }}
             }}
             fn f(w: &mut Pool, c: &mut alloc.Block) {{ {body} }}"
        )
    };
    let borrow = |body: &str| {
        function(&format!(
            "if let t = strview::from_utf8(&w.block) {{ {body} }} else {{}}"
        ))
    };
    assert_rejected(&function("w.resize([|&mut w.block|], 1);"), &[PAIRED]);
    assert_rejected(&borrow("[|w|].alloc(1);"), &[LOAN]);
    assert_accepted(&function("w.inner.resize(&mut w.block, w.block.len * 2);"));
    assert_accepted(&function("w.resize(&mut c, 1);"));
    assert_accepted(&borrow("w.inner.alloc(1); w.inner.resize(&mut c, 1);"));
}

#[test]
fn borrows_and_releases_are_checked_across_iterations() {
    let ok = "std.Result::Ok(next) =>";
    let err = "std.Result::Err(_) =>";
    for body in [
        "while b.len > 0 { if let t = strview::from_utf8(&b) { number(t.len); } else {} a.resize(&mut b, 0); } a.free(b);".to_owned(),
        "for i in 0i64..2i64 { read(&b); a.free(b); break; }".to_owned(),
        "for i in 0i64..2i64 { if let t = strview::from_utf8(&b) { continue; } else {} a.resize(&mut b, 1); } a.free(b);".to_owned(),
        format!("while start() < end() {{ match (a.alloc(1)) {{ {ok} {{ let mut n = next; read(&n); a.resize(&mut n, 2); a.free(n); }}, {err} {{}} }} }} a.free(b);"),
        format!("while start() < end() {{ match (a.alloc(1)) {{ {ok} {{ a.free(b); b = next; }}, {err} {{}} }} }} a.free(b);"),
        format!("while start() < end() {{ a.free(b); match (a.alloc(1)) {{ {ok} {{ b = next; }}, {err} {{ return; }} }} }} a.free(b);"),
    ] {
        assert_accepted(&taken(&body));
    }
    for (body, messages) in [
        ("for i in 0i64..2i64 { read(&[|b|]); a.free([|b|]); }".to_owned(), &[MOVED; 2][..]),
        ("for i in 0i64..2i64 { if let t = strview::from_utf8(&[|b|]) {} else {} a.free([|b|]); }".to_owned(), &[MOVED; 2]),
        ("for i in 0i64..2i64 { if let t = strview::from_utf8(&b) { a.resize([|&mut b|], 1); continue; } else {} }".to_owned(), &[LOAN]),
        (format!("while start() < end() {{ a.free([|b|]); match (a.alloc(1)) {{ {ok} {{ b = next; }}, {err} {{}} }} }}"), &[MOVED]),
        (format!("while start() < end() {{ a.free(b); match (a.alloc(1)) {{ {ok} {{ b = next; }}, {err} {{ break; }} }} }} a.free([|b|]);"), &[MOVED]),
    ] {
        assert_rejected(&taken(&body), messages);
    }
}

#[test]
fn generic_and_nested_bodies_check_the_same_conflicts() {
    for (function, message) in [
        (
            "fn f<A: alloc.Allocator>(a: &mut A, b: &mut alloc.Block) { tagged([|&b|], shrink_any(&mut a, &mut b)); }",
            MUTATED,
        ),
        (
            "fn f<A: alloc.Allocator>(a: &mut A, b: &mut alloc.Block) {
                if let t = strview::from_utf8(&b) { a.resize([|&mut b|], 1); } else {}
            }",
            LOAN,
        ),
        (
            "fn f<T>(x: T, a: &mut alloc.Fixed, b: alloc.Block) { tagged([|&b|], rel(&mut a, b)); }",
            CONSUMED,
        ),
        (
            "fn f() { let g = fn() -> Unit { let mut a = alloc.fixed(8); match (a.alloc(8)) {
                std.Result::Ok(b) => { tagged([|&b|], rel(&mut a, b)); },
                std.Result::Err(_) => {}
            } alloc.finish(a); }; }",
            CONSUMED,
        ),
        (
            "fn f() { let g = fn() -> Unit { let mut a = alloc.fixed(8); match (a.alloc(8)) {
                std.Result::Ok(b) => { if let t = strview::from_utf8(&b) { a.free([|b|]); } else {} },
                std.Result::Err(_) => {}
            } alloc.finish(a); }; }",
            LOAN,
        ),
    ] {
        assert_rejected(&format!("{DECLARATIONS}{CALLEES}{function}"), &[message]);
    }
}

#[test]
fn an_element_is_captured_before_any_later_operand_moves_the_block() {
    for (expression, aggregate) in [
        ("value(b[0], rel(&mut a, b))", false),
        ("value(b[start()], same_int(rel(&mut a, b)))", false),
        ("b[0] == release(&mut a, b)", false),
        ("(b[0], rel(&mut a, b))", true),
        ("Pair { first: b[0], n: rel(&mut a, b) }", true),
        ("Item::Full(b[0], rel(&mut a, b))", true),
    ] {
        let source = taken(&format!("let x = {expression};"));
        let plans = plans_at(&source, expression);
        let element = call_at(&source, "b[", 0).start;
        match plans.as_slice() {
            [EvaluationPlan::OrderedAggregate { .. }] => assert!(aggregate, "{expression}"),
            [EvaluationPlan::OrderedValues { captures }] => {
                assert!(!aggregate, "{expression}");
                assert_eq!(captures.len(), 1, "{expression}");
                assert_eq!(captures[0].operand().start, element, "{expression}");
            }
            _ => panic!("{expression}: {plans:?}"),
        }
    }
}

#[test]
fn places_and_endpoints_are_planned_once_from_the_left() {
    let function =
        |body: &str| format!("{DECLARATIONS}{CALLEES} fn f(s: &mut Holder) {{ {body} }}");
    for (access, call) in [("&", "tagged"), ("&mut ", "tagged_mut")] {
        let argument = format!("{access}s.block[start()..end()]");
        let call = format!("{call}({argument}, same_int(1))");
        let source = function(&format!("{call};"));
        let site = call_at(&source, &argument, 0);
        let plans = plans_at(&source, &argument);
        let [
            EvaluationPlan::ReferencePlace { anchors, .. },
            EvaluationPlan::Subslice(range),
        ] = plans.as_slice()
        else {
            panic!("{plans:?}");
        };
        assert!(anchors.is_empty());
        assert_eq!(range.base.key.owner, site);
        assert_eq!(range.start.operand, call_at(&source, "start()", 1));
        assert_eq!(range.end.operand, call_at(&source, "end()", 1));
        let plans = plans_at(&source, &call);
        let [EvaluationPlan::OrderedValues { captures }] = plans.as_slice() else {
            panic!("{plans:?}");
        };
        assert_eq!(captures.len(), 1);
        assert_eq!(captures[0].operand(), site);
    }
    for operator in ["=", "+=", "|="] {
        let assignment = format!("s.block[start()] {operator} release(&mut a, b)");
        let source = format!(
            "{DECLARATIONS}{CALLEES}
             fn f(a: &mut alloc.Fixed, s: &mut Holder, b: alloc.Block) {{ {assignment}; }}"
        );
        let plans = plans_at(&source, &assignment);
        let [EvaluationPlan::AssignmentPlace { anchors }] = plans.as_slice() else {
            panic!("{plans:?}");
        };
        assert_eq!(anchors.len(), 1);
        let place = call_at(&source, "s.block[start()]", 0);
        assert_eq!(anchors[0].anchor.access, place);
    }
}
