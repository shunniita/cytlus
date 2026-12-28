//! 借用・走査と変更の競合を、変数・親の構造体・参照引数のどれを基底にしても検出することを確かめます。
use super::*;

const PREFIX: &str = "import array; import alloc; import std;
    struct Holder { xs: array.Array<i32>, id: i64 }
    struct Deep { holder: Holder, n: i64 }
    struct Pair { first: i32, n: i64 }
    enum Item { Full(i32, i64), Empty }
    fn read(xs: &[i32]) {}
    fn write(xs: &mut [i32]) -> i64 { return 0; }
    fn tagged(xs: &[i32], n: i64) -> i64 { return n; }
    fn tagged_mut(xs: &mut [i32], n: i64) -> i64 { return n; }
    fn seen(b: &array.Array<i32>, n: i64) -> i64 { return n; }
    fn item(x: &i32, n: i64) -> i64 { return n; }
    fn item_set(x: &mut i32, n: i64) -> i64 { return n; }
    fn two(x: &mut i32, y: &mut i32) {}
    fn value(x: i32, n: i64) -> i64 { return n; }
    fn both(x: &[i32], y: &[i32]) {}
    fn both_mut(x: &mut [i32], y: &mut [i32]) {}
    fn number(n: i64) {}
    fn same_int(n: i64) -> i64 { return n; }
    fn start() -> i64 { return 0; }
    fn end() -> i64 { return 1; }
    fn touch<T>(x: &mut T) -> i64 { return 0; }
    fn shrink(b: &mut array.Array<i32>) -> i64 { array.clear(&mut b); return 0; }
    fn grow<T: Copy>(a: &mut array.Source<T>, b: &mut array.Array<T>) -> i64 { array.reserve(&mut a, &mut b, 1); return 0; }
    fn rel(a: &mut array.Source<i32>, b: array.Array<i32>) -> i64 { array.free(&mut a, b); return 0; }
    fn rel_holder(a: &mut array.Source<i32>, s: Holder) -> i64 {
        let Holder { xs: b, .. } = s; array.free(&mut a, b); return 0;
    }
    fn rel_deep(a: &mut array.Source<i32>, d: Deep) -> i64 {
        let Deep { holder: s, .. } = d; return rel_holder(&mut a, s);
    }
    ";

const LOAN: &str = "cannot change, mutably borrow or move this place while `x` borrows it";
const MUTATED: &str = "place overlaps a mutable reference call in the same full expression";
const CONSUMED: &str = "reference argument overlaps a move in another argument of the same call";
const PAIRED: &str = "overlapping reference arguments are not allowed when either is mutable";
const MOVED: &str = "use of moved value";

/// 文の `B` は配列、`M` は根を消費する式に置き換わる。
struct Owner {
    function: &'static str,
    array: &'static str,
    /// 配列自身と、それを含む場所。最後が根。
    owners: &'static [&'static str],
    /// 所有する基底だけが持つ、根を消費する式と上書きする文。
    owned: Option<(&'static str, &'static str)>,
}

const OWNERS: &[Owner] = &[
    Owner {
        function: "fn f(a: &mut array.Source<i32>, c: &mut array.Array<i32>, p: array.Array<i32>, q: array.Array<i32>) { let mut b = p; $ }",
        array: "b",
        owners: &["b"],
        owned: Some(("rel(&mut a, b)", "[|b|] = q;")),
    },
    Owner {
        function: "fn f(a: &mut array.Source<i32>, c: &mut array.Array<i32>, p: array.Array<i32>, q: array.Array<i32>) { let mut s = Holder { xs: p, id: 1 }; $ }",
        array: "s.xs",
        owners: &["s.xs", "s"],
        owned: Some(("rel_holder(&mut a, s)", "[|s|] = Holder { xs: q, id: 2 };")),
    },
    Owner {
        function: "fn f(a: &mut array.Source<i32>, c: &mut array.Array<i32>, p: Holder, q: Holder) { let mut d = Deep { holder: p, n: 1 }; $ }",
        array: "d.holder.xs",
        owners: &["d.holder.xs", "d.holder", "d"],
        owned: Some(("rel_deep(&mut a, d)", "[|d|] = Deep { holder: q, n: 2 };")),
    },
    Owner {
        function: "fn f(a: &mut array.Source<i32>, c: &mut array.Array<i32>, b: &mut array.Array<i32>) { $ }",
        array: "b",
        owners: &["b"],
        owned: None,
    },
    Owner {
        function: "fn f(a: &mut array.Source<i32>, c: &mut array.Array<i32>, d: &mut Deep) { $ }",
        array: "d.holder.xs",
        owners: &["d.holder.xs", "d.holder", "d"],
        owned: None,
    },
];

impl Owner {
    fn with(&self, statement: &str) -> String {
        let consume = self.owned.map_or("", |(consume, _)| consume);
        let statement = statement.replace('M', consume).replace('B', self.array);
        format!("{PREFIX}{}", self.function.replace('$', &statement))
    }
}

fn owned() -> impl Iterator<Item = (&'static Owner, &'static str)> {
    let owners = OWNERS.iter();
    owners.filter_map(|owner| owner.owned.map(|(_, overwrite)| (owner, overwrite)))
}

fn accepts(source: &str) {
    let main = format!("{source} fn main() {{}}");
    for profile in PROFILES {
        assert_eq!(errors(&main, profile), [], "{main}");
    }
}

/// `[|` と `|]` で囲んだ範囲ごとに、同じ診断がちょうど1件ずつ出ることを確かめます。
fn rejects(marked: &str, message: &str) {
    let mut main = String::new();
    let mut expected = Vec::new();
    let mut rest = marked;
    while let Some((before, tail)) = rest.split_once("[|") {
        let (text, after) = tail.split_once("|]").unwrap();
        main.push_str(before);
        let start = main.len();
        main.push_str(text);
        expected.push(Reported::new(message, Span::new(start, main.len())));
        rest = after;
    }
    assert!(!expected.is_empty(), "{marked}");
    main.push_str(rest);
    main.push_str(" fn main() {}");
    for profile in PROFILES {
        assert_eq!(errors(&main, profile), expected, "{main}");
    }
}

/// 長さ・容量・添字・借用・走査のそれぞれを、ほかの読み書きのない関数で確かめます。
/// 所有に関係しない値の判定を誤ると、その関数の所有検査が黙って飛び、二重解放を受理してしまう。
#[test]
fn one_access_of_any_kind_keeps_the_ownership_checks_of_its_function() {
    let accesses = [
        "number(B.len);",
        "let n = B.len;",
        "number(B.capacity);",
        "let n = B.capacity;",
        "let x = B[0];",
        "B[0] = 1;",
        "B[0] += 1;",
        "item(&B[0], 1);",
        "item_set(&mut B[0], 1);",
        "read(&B);",
        "write(&mut B);",
        "read(&B[0..0]);",
        "write(&mut B[start()..end()]);",
        "seen(&B, 1);",
        "for x in B {}",
    ];
    for (owner, _) in owned() {
        let root = owner.owners.last().unwrap();
        let again = owner.owned.unwrap().0;
        let again = again.replace(&format!(", {root})"), &format!(", [|{root}|])"));
        for access in accesses {
            accepts(&owner.with(&format!("{access} M;")));
            rejects(&owner.with(&format!("{access} M; {again};")), MOVED);
            let main = format!("{} fn main() {{}}", owner.with(&format!("M; {access}")));
            for profile in PROFILES {
                let found = errors(&main, profile);
                assert!(!found.is_empty(), "{main}");
                assert!(
                    found.iter().all(|error| error.message == MOVED),
                    "{found:?}: {main}"
                );
            }
        }
    }
}

#[test]
fn a_walk_blocks_every_owner_of_the_array_and_nothing_else() {
    for owner in OWNERS {
        let walk = |body: &str| owner.with(&format!("for x in B {{ {body} }}"));
        for change in [
            "grow(&mut a, [|&mut B|]);",
            "shrink([|&mut B|]);",
            "[|B[0]|] = x;",
            "[|B[start()]|] += x;",
            "write([|&mut B[0..0]|]);",
            "if x == 0 { shrink([|&mut B|]); }",
            "while x == 0 { shrink([|&mut B|]); }",
            "for y in c { shrink([|&mut B|]); }",
            "for y in B {} shrink([|&mut B|]);",
        ] {
            rejects(&walk(change), LOAN);
        }
        for lent in owner.owners {
            rejects(&walk(&format!("touch([|&mut {lent}|]);")), LOAN);
        }
        accepts(&walk(
            "read(&B); number(B.len); value(B[0], 1); item(&B[0], 1); seen(&B, 1); defer number(B.capacity);
             grow(&mut a, &mut c); c[0] = x; shrink(&mut c);",
        ));
        accepts(
            &owner.with("for x in B { break; } grow(&mut a, &mut B); B[0] = 1; shrink(&mut B);"),
        );
    }
    for (owner, overwrite) in owned() {
        let root = owner.owners.last().unwrap();
        let consume = owner.owned.unwrap().0;
        let consume = consume.replace(&format!(", {root})"), &format!(", [|{root}|])"));
        for body in [
            format!("{consume};"),
            format!("let moved = [|{root}|];"),
            format!("defer {consume};"),
            format!("{overwrite} break;"),
        ] {
            rejects(&owner.with(&format!("for x in B {{ {body} }}")), LOAN);
        }
        accepts(&owner.with("defer M; for x in B { return; }"));
        accepts(&owner.with("for x in B {} M;"));
    }
    accepts(&format!(
        "{PREFIX} fn f(d: &mut Deep) {{
            for x in d.holder.xs {{ d.n = x as i64; d.holder.id += 1; touch(&mut d.n); touch(&mut d.holder.id); }}
            tagged(&d.holder.xs, touch(&mut d.holder.id)); tagged(&d.holder.xs[0..0], touch(&mut d.n));
        }}"
    ));
}

#[test]
fn a_borrow_conflicts_with_a_mutable_lend_elsewhere_in_the_expression() {
    let rejected = [
        "tagged([|&B|], L);",
        "tagged([|&B[0..0]|], same_int(same_int(L)));",
        "tagged([|&B[0..L]|], 1);",
        "tagged([|&B[L..1]|], 1);",
        "seen([|&B|], L);",
        "item([|&B[0]|], L);",
        "value([|B[0]|], L);",
        "[|B[L]|] = 1;",
        "[|B[L]|] += 1;",
        "[|B[0]|] = L as i32;",
        "[|B[0]|] |= L as i32;",
        "let n = [|B.len|] + L;",
        "let n = L + [|B.capacity|];",
        "let x = [|B[0]|] == 0 && L == 0;",
        "let x = Pair { first: [|B[0]|], n: L };",
        "let x = Item::Full([|B[0]|], L);",
        "let xs: [i64; 2] = [[|B.capacity|], L];",
        "if tagged([|&B|], L) == 0 {}",
        "while tagged([|&B|], L) == 0 {}",
        "match (tagged([|&B|], L)) { _ => {} }",
        "tagged([|&B|], if (true) { L } else { 0 });",
        "defer tagged([|&B|], L);",
    ];
    for owner in OWNERS {
        let direct = [
            format!("shrink(&mut {})", owner.array),
            format!("grow(&mut a, &mut {})", owner.array),
        ];
        let parents = owner
            .owners
            .iter()
            .map(|lent| format!("touch(&mut {lent})"));
        for lend in direct.into_iter().chain(parents) {
            for statement in rejected {
                rejects(&owner.with(&statement.replace('L', &lend)), MUTATED);
            }
            for statement in [
                "let n = L; tagged(&B, n);",
                "tagged(&c, L);",
                "value(1, L);",
            ] {
                accepts(&owner.with(&statement.replace('L', &lend)));
            }
        }
        // 先に終わった読み取りと呼び出しは、後の変更と競合しない。
        for statement in [
            "array.reserve(&mut a, &mut B, B.len * 2);",
            "array.push(&mut a, &mut B, B[0]);",
            "array.reserve(&mut a, &mut B, tagged(&B, 1));",
            "let pair = (tagged(&B[0..1], 1), shrink(&mut B));",
            "let pair = (B[0], grow(&mut a, &mut B));",
            "if tagged(&B, 1) == 0 { shrink(&mut B); }",
            "match (B[0]) { 0 => { shrink(&mut B); }, _ => {} }",
            "for i in B.len..shrink(&mut B) {}",
        ] {
            accepts(&owner.with(statement));
        }
    }
}

#[test]
fn a_borrow_conflicts_with_a_move_in_another_argument_but_a_read_does_not() {
    for (owner, _) in owned() {
        for statement in [
            "tagged([|&B|], M);",
            "tagged([|&B[0..0]|], same_int(M));",
            "tagged_mut([|&mut B|], M);",
            "seen([|&B|], M);",
            "item([|&B[0]|], M);",
            "item_set([|&mut B[0]|], M);",
            "tagged([|&B|], if (B.len > 1) { M } else { 0 });",
            "value(B[0], value(B[1], tagged([|&B|], M)));",
            "defer { tagged([|&B|], M); }",
        ] {
            rejects(&owner.with(statement), CONSUMED);
        }
        for statement in [
            "[|B[0]|] = M as i32;",
            "[|B[0]|] += M as i32;",
            "[|B[M]|] = 1;",
            "let x = [|B[M]|];",
            "let x = value(1, M) + value([|B[0]|], 1);",
            "let x = Pair { n: M, first: [|B[0]|] };",
            "read(&[|B[M..1]|]);",
            "tagged_mut(&mut [|B[0..M]|], 1);",
        ] {
            rejects(&owner.with(statement), MOVED);
        }
        for statement in [
            "value(B[0], M);",
            "value(B[start()], same_int(M));",
            "value(B[0], if (B.capacity > 1) { M } else { 0 });",
            "let x = (B[0] as i64) + M;",
            "let x = (B[0], M);",
            "let x = Pair { first: B[0], n: M };",
            "let x = Item::Full(B[0], M);",
            "let xs: [i64; 2] = [B.capacity, M];",
            "let x = tagged(&B, 1) + M;",
        ] {
            accepts(&owner.with(statement));
        }
    }
}

#[test]
fn arrays_and_slices_overlap_by_the_same_rules() {
    let rejected = [
        ("both_mut(&mut b, [|&mut b|]);", PAIRED),
        ("both_mut(&mut b[0..1], [|&mut b[1..2]|]);", PAIRED),
        ("both_mut(&mut b[0..0], [|&mut b[0..0]|]);", PAIRED),
        ("two(&mut b[0], [|&mut b[0]|]);", PAIRED),
        ("two(&mut b[0], [|&mut b[b.len - 1]|]);", PAIRED),
        ("item([|&b[0]|], item_set(&mut b[start()], 1));", MUTATED),
        ("tagged([|&b|], item_set(&mut b[0], 1));", MUTATED),
        ("let n = [|b.len|] + write(&mut b[0..1]);", MUTATED),
    ];
    let accepted = [
        "both(&b, &b[0..1]);",
        "both_mut(&mut b, &mut c);",
        "two(&mut b[0], &mut b[1]);",
        "item(&b[0], item_set(&mut b[1], 1));",
        "item_set(&mut b[0], b.len);",
        "let n = b.len + item_set(&mut b[start()], 1);",
    ];
    for container in ["array.Array<i32>", "[i32]"] {
        let function = |body: &str| {
            format!("{PREFIX} fn f(b: &mut {container}, c: &mut {container}) {{ {body} }}")
        };
        for (body, message) in rejected {
            rejects(&function(body), message);
        }
        for body in accepted {
            accepts(&function(body));
        }
    }
}

#[test]
fn releases_are_checked_across_iterations_literals_and_generic_bodies() {
    let taken = |body: &str| {
        format!(
            "{PREFIX} fn f(a: &mut array.Source<i32>, p: array.Array<i32>) {{ let mut b = p; {body} }}"
        )
    };
    for body in [
        "while b.len > 0 { for x in b {} array.pop(&mut b); } array.free(&mut a, b);",
        "for i in 0i64..2 { read(&b); array.free(&mut a, b); break; }",
        "for i in 0i64..2 { for x in b { if x == 0 { continue; } break; } grow(&mut a, &mut b); } array.free(&mut a, b);",
    ] {
        accepts(&taken(body));
    }
    for body in [
        "for i in 0i64..2 { read(&[|b|]); array.free(&mut a, [|b|]); }",
        "for i in 0i64..2 { for x in [|b|] {} array.free(&mut a, [|b|]); }",
        "for i in 0i64..2 { number([|b.capacity|]); array.free(&mut a, [|b|]); }",
    ] {
        rejects(&taken(body), MOVED);
    }
    for (function, message) in [
        (
            "fn f<T: Copy>(a: &mut array.Source<T>, b: &mut array.Array<T>) { let n = [|b.len|] + grow(&mut a, &mut b); }",
            MUTATED,
        ),
        (
            "fn f<T: Copy>(a: &mut array.Source<T>, b: &mut array.Array<T>) { for x in b { grow(&mut a, [|&mut b|]); } }",
            LOAN,
        ),
        (
            "fn f<T: Copy>(a: &mut array.Source<T>, b: array.Array<T>) { number(b.capacity); array.free(&mut a, b); array.free(&mut a, [|b|]); }",
            MOVED,
        ),
        (
            "fn f() { let g = fn() -> Unit { let mut a = array.fixed::<i32>(8); match (array.create(&mut a, 8)) {
                std.Result::Ok(b) => { tagged([|&b|], rel(&mut a, b)); },
                std.Result::Err(_) => {}
            } array.finish(a); }; }",
            CONSUMED,
        ),
    ] {
        rejects(&format!("{PREFIX}{function}"), message);
    }
}
