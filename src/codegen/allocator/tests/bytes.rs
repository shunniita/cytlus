use super::{PROFILES, check_c, with_generator};
use crate::TargetProfile::{self, Hosted};

const COMMON: &str = r#"import std; import alloc;
    extern "C" fn t(n: i64) -> i64;
    extern "C" fn t8(n: u8) -> u8;
    extern "C" fn c_sum(data: &[u8], #[length_of(data)] n: size_t) -> i64;
    extern "C" fn c_add(data: &mut [u8], #[length_of(data)] n: i32, by: u8);
    extern "C" fn expose(data: &mut [u8], #[length_of(data)] n: size_t);
    #[move] struct Holder { id: i64, block: alloc.Block }
    struct Pair { first: u8, n: i64 }
    enum Item { Full(u8, i64), Empty }
    fn put(x: u8, n: i64) -> i64 { t(n); return (x as i64) * 10 + n; }
    fn byte(x: &u8, n: i64) -> i64 { t(n); return (x as i64) * 10 + n; }
    fn byte_set(x: &mut u8, n: i64) -> i64 { t(n); x = 77; return n; }
    fn take(xs: &[u8], n: i64) -> i64 { t(n); return xs.len as i64 * 10 + n; }
    fn take_mut(xs: &mut [u8], n: i64) -> i64 {
        t(n);
        for i in 0..xs.len { xs[i] = 9; }
        return xs.len as i64 * 10 + n;
    }
"#;

/// 数値で呼び分ける操作です。先頭の5つが要素、残りが範囲で、`bytes.c` の件数と対応します。
const ACT: &str = "
    fn act_$(b: &mut alloc.Block, operation: i32, i: $) {
        if (operation == 0) { put(b[i], t(1)); }
        if (operation == 1) { b[i] = t8(1); }
        if (operation == 2) { b[i] += t8(1); }
        if (operation == 3) { byte(&b[i], t(1)); }
        if (operation == 4) { byte_set(&mut b[i], t(1)); }
        if (operation == 5) { take(&b[i..b.len], t(1)); }
        if (operation == 6) { take(&b[0..i], t(1)); }
        if (operation == 7) { take_mut(&mut b[i..i], t(1)); }
        if (operation == 8) { c_add(&mut b[0..i], t8(1)); }
        if (operation == 9) { take_mut(&mut b[i..8u8], t(1)); }
        if (operation == 10) { if let v = strview::from_utf8(&b[0..i]) { t(v.len); } else { t(1); } }
    }
    fn acts_$<A: alloc.Allocator>(a: &mut A, operation: i32, i: $) {
        match (a.alloc(8)) {
            std.Result::Ok(p) => {
                let mut b = p;
                expose(&mut b);
                act_$(&mut b, operation, i);
                a.free(b);
            },
            std.Result::Err(_) => {}
        }
    }
    #[export] fn fixed_$(operation: i32, i: $) {
        let mut a = alloc.fixed(16);
        acts_$(&mut a, operation, i);
        alloc.finish(a);
    }
";
const HEAP_ACT: &str = "
    #[export] fn heap_$(operation: i32, i: $) { let mut a = alloc.heap(); acts_$(&mut a, operation, i); }
";

fn run(label: &str, source: &str, main: &str, profile: TargetProfile) {
    let c = with_generator(source, profile, |generator| generator.generate());
    // `abort` の宣言を取り込んだ後で、生成側の呼び出しだけを差し替える。
    let c = format!(
        "#include <setjmp.h>\n#include <stdbool.h>\n#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n#define HOSTED {}\n#define abort harness_abort\nvoid harness_abort(void);\n{c}\n{}\nint main(void) {{\n{main}\n    return 0;\n}}\n",
        i32::from(profile == Hosted),
        include_str!("bytes.c")
    );
    check_c(label, &c, profile, true);
}

#[test]
fn an_index_or_endpoint_outside_the_block_stops_before_anything_else_runs() {
    for profile in PROFILES {
        let mut source = COMMON.to_owned();
        for ty in ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64"] {
            source += &ACT.replace('$', ty);
            if profile == Hosted {
                source += &HEAP_ACT.replace('$', ty);
            }
        }
        let regions: Vec<_> = (0..8)
            .map(|index| format!("&cytlus_alloc_state_{index}"))
            .collect();
        let mut main = format!(
            "cytlus_alloc_control *const regions[] = {{ {} }};\nALL_TYPES(fixed)\n",
            regions.join(", ")
        );
        if profile == Hosted {
            main += "ALL_TYPES(heap)\n";
        }
        run("bytes-bounds", &source, &main, profile);
    }
}

/// 事例の `b` は 1 から 8 までの8バイトで、解放する前に全バイトを238で上書きします。
const CASE_SUPPORT: &str = r#"
    fn digits(xs: &[u8]) -> i64 {
        let mut n = 0i64;
        for i in 0..xs.len { n = n * 256 + (xs[i] as i64); }
        return n;
    }
    fn indexed(b: &alloc.Block) -> i64 {
        let mut n = 0i64;
        for i in 0..b.len { n = n * 256 + (b[i] as i64); }
        return n;
    }
    fn rel<A: alloc.Allocator>(a: &mut A, b: alloc.Block) -> i64 {
        let mut c = b;
        t(90);
        for i in 0..c.len { c[i] = 238; }
        a.free(c);
        return 1;
    }
    fn rel_real<A: alloc.Allocator>(a: &mut A, b: alloc.Block) -> f64 { rel(&mut a, b); return 2.0; }
    fn real(x: u8) -> f64 { if (x == 4u8) { return 4.0; } return 0.0; }
    fn rel_byte<A: alloc.Allocator>(a: &mut A, b: alloc.Block) -> u8 { rel(&mut a, b); return 1; }
    fn rel_try<A: alloc.Allocator>(a: &mut A, b: alloc.Block) -> std.Result<i64, alloc.Error> {
        return std.Result::<i64, alloc.Error>::Ok(rel(&mut a, b));
    }
    fn resized<A: alloc.Allocator>(a: &mut A, b: &mut alloc.Block, n: i64) -> i64 {
        for i in 0..b.len { b[i] = 238; }
        a.resize(&mut b, n);
        return n;
    }
    fn try(n: i64) -> std.Result<i64, alloc.Error> {
        t(n);
        if (n < 0) { return std.Result::<i64, alloc.Error>::Err(alloc.Error::OutOfMemory()); }
        return std.Result::<i64, alloc.Error>::Ok(n);
    }
    fn value(x: std.Result<i64, alloc.Error>) -> i64 {
        return match (x) { std.Result::Ok(n) => n, std.Result::Err(_) => -5 };
    }
    fn fill(b: &mut alloc.Block) { for i in 0..b.len { b[i] = (i + 1) as u8; } }
"#;

/// 本体、評価の記録、戻り値です。`TRY` で始まる本体は `Result` を返し、値だけを比べます。
const CASES: &[(&str, &str, i64)] = &[
    // 値
    (
        "let n = (b[0] as i64) + (b[7u64] as i64) * 10 + b.len * 100; rel(&mut a, b); return n;",
        "90 ",
        881,
    ),
    (
        "b[1] = 20; b[2] += 5; b[3] <<= 1; b[4i8] |= 32; byte_set(&mut b[5], 1); let n = digits(&b);
         if (n != indexed(&b)) { return 0; } a.free(b); return n;",
        "1 ",
        0x0114_0808_254d_0708,
    ),
    (
        "take_mut(&mut b[2..4], 1); take_mut(&mut b[8..8], 2); let n = indexed(&b); a.free(b); return n;",
        "1 2 ",
        0x0102_0909_0506_0708,
    ),
    (
        "let x = b.len; a.resize(&mut b, b.len + 4); let y = b.len; let z = b[11] as i64;
         a.resize(&mut b, 3); let w = b.len; a.resize(&mut b, 0); let v = b.len;
         rel(&mut a, b); return x * 10000 + y * 100 + w * 10 + v + z;",
        "90 ",
        81230,
    ),
    (
        "let n = byte(&b[2], 1) + byte(&b[b.len - 1], 2); a.free(b); return n;",
        "1 2 ",
        113,
    ),
    ("return (b[b[b[0]]] as i64) * 10 + rel(&mut a, b);", "90 ", 31),
    (
        "let xs: [i64; 3] = [5, 6, 7]; b[b[0]] = b[b[2]]; let n = xs[b[0]] * 10 + (b[1] as i64);
         rel(&mut a, b); return n;",
        "90 ",
        64,
    ),
    // C へ渡す範囲
    (
        "c_sum(&b); c_sum(&b[1..3]); c_sum(&b[0..0]); c_sum(&b[8..8]); a.resize(&mut b, 0);
         c_sum(&b); c_sum(&b[0..0]); c_add(&mut b, 1); c_add(&mut b[0..b.len], 1); take(&b, 1);
         a.free(b); return 0;",
        "8036 2005 0 0 0 0 1 ",
        0,
    ),
    (
        "c_add(&mut b[2..5], 16); let n = indexed(&b); c_add(&mut b, 1); let m = indexed(&b);
         a.free(b); return m - n;",
        "",
        0x0101_0101_0101_0101,
    ),
    // UTF-8
    (
        "b[0] = b'h'; b[1] = b'i'; b[2] = 255; let mut n = 0i64;
         if let v = strview::from_utf8(&b[t(0)..t(2)]) { n += v.len * 100 + (v[1] as i64); } else {}
         if let v = strview::from_utf8(&b[2..3]) { n = 0; } else { n += 1000; }
         if let v = strview::from_utf8(&b) { n = 0; } else { n += 2000; }
         if let v = strview::from_utf8(&b[8..8]) { n += v.len; } else { n = 0; }
         a.free(b); return n;",
        "0 2 ",
        3305,
    ),
    // 親の構造体と読み取り専用の参照
    (
        "let mut s = Holder { id: 3, block: b }; s.block[t(1)] = t8(9); s.block[t(2)] += t8(4);
         let mut n = take(&s.block[t(1)..t(4)], t(5)); n += peek(&s) * 100; n += take_mut(&mut s.block, t(6)) * 100000;
         s.id += s.block.len; let Holder { id: m, block: c } = s; rel(&mut a, c); return n * 100 + m;",
        "1 9 2 4 1 4 5 5 5 2 6 6 90 ",
        860_973_511,
    ),
    // 解放より先に要素を読む
    ("return put(b[0], rel(&mut a, b));", "90 1 ", 11),
    ("return put(b[t(3)], rel(&mut a, b));", "3 90 1 ", 41),
    ("let x = (b[0], rel(&mut a, b)); return (x.0 as i64) * 10 + x.1;", "90 ", 11),
    ("let x = Pair { first: b[0], n: rel(&mut a, b) }; return (x.first as i64) * 10 + x.n;", "90 ", 11),
    (
        "match (Item::Full(b[0], rel(&mut a, b))) {
            Item::Full(x, n) => { return (x as i64) * 10 + n; }, Item::Empty() => { return 0; }
         }",
        "90 ",
        11,
    ),
    ("let x: [i64; 2] = [b[0] as i64, rel(&mut a, b)]; return x[0] * 10 + x[1];", "90 ", 11),
    ("if (b[0] == rel_byte(&mut a, b)) { return 1; } return 0;", "90 ", 1),
    ("if ((b[1] as i64) < rel(&mut a, b)) { return 0; } return 1;", "90 ", 1),
    ("return (b[1] as i64) + rel(&mut a, b);", "90 ", 3),
    ("return (b[1] as i64) - rel(&mut a, b);", "90 ", 1),
    ("return (b[1] as i64) | rel(&mut a, b);", "90 ", 3),
    ("return (b[2] as i64) & rel(&mut a, b);", "90 ", 1),
    ("return (b[2] as i64) ^ rel(&mut a, b);", "90 ", 2),
    ("return (b[2] as i64) << rel(&mut a, b);", "90 ", 6),
    ("return (b[6] / rel_byte(&mut a, b)) as i64;", "90 ", 7),
    ("if (real(b[3]) + rel_real(&mut a, b) == 6.0) { return 1; } return 0;", "90 ", 1),
    ("if (real(b[3]) / rel_real(&mut a, b) == 2.0) { return 1; } return 0;", "90 ", 1),
    ("return b.len + rel(&mut a, b);", "90 ", 9),
    ("return (LONG) + rel(&mut a, b);", "90 ", 71),
    ("match (b[0]) { 1u8 => { return rel(&mut a, b) * 5; }, _ => { a.free(b); return 0; } }", "90 ", 5),
    ("match ((b[1] as i64) | rel(&mut a, b)) { 3 => { return 5; }, _ => { return 0; } }", "90 ", 5),
    ("return if (b[0] == 1u8) { rel(&mut a, b) } else { 0 };", "90 ", 1),
    (
        "let x = (b[0], resized(&mut a, &mut b, 0)); let y = (b.len, resized(&mut a, &mut b, 5));
         a.free(b); return (x.0 as i64) * 1000 + y.0 * 10 + y.1;",
        "",
        1005,
    ),
    ("return wrapping_add(b[1], rel_byte(&mut a, b)) as i64;", "90 ", 3),
    ("return put(if (b[0] == 1u8) { b[1] } else { b[2] }, rel(&mut a, b));", "90 1 ", 21),
    ("let mut xs: [i64; 3] = [3, 3, 3]; xs[b[1]] += rel(&mut a, b); return xs[2];", "90 ", 4),
    ("let mut n = 0i64; for i in b.len..resized(&mut a, &mut b, 10) { n += i; } a.free(b); return n;", "", 17),
    // 後始末と関数リテラルの中
    ("defer rel(&mut a, b); return (b[t(4)] as i64) * 10 + b.len;", "4 90 ", 58),
    (
        "let own = fn(i: i64) -> i64 {
            let mut c = alloc.fixed(8);
            match (c.alloc(4)) {
                std.Result::Ok(p) => {
                    let mut d = p; d[i] = 5; d[i + 1] += d[i]; c_add(&mut d[1..3], 1);
                    let n = digits(&d) + d.len; c.free(d); alloc.finish(c); return n;
                },
                std.Result::Err(_) => { return 0; }
            }
         };
         a.free(b); return own(1);",
        "",
        0x0006_0600 + 4,
    ),
    // 早期の戻り
    (
        "TRY defer rel(&mut a, b); b[try(1)?] = b[try(2)?]; b[try(3)?] += (try(4)? as u8); return OK(digits(&b[0..4]));",
        "1 2 3 4 90 ",
        0x0103_0308,
    ),
    (
        "TRY defer rel(&mut a, b); return OK(take_mut(&mut b[try(0)?..try(5)?], try(6)?));",
        "0 5 6 6 90 ",
        56,
    ),
    (
        "TRY defer rel(&mut a, b); return OK(take(&b, try(2)?) + byte(&b[try(1)?], try(3)?) * 100 + c_sum(&b[try(6)?..b.len]));",
        "2 2 1 3 3 6 2015 90 ",
        4397,
    ),
    (
        "TRY defer rel(&mut a, b); let mut n = 0i64;
         if let v = strview::from_utf8(&b[try(1)?..try(3)?]) { n = v.len; } else {} return OK(n + b.len * try(10)?);",
        "1 3 10 90 ",
        82,
    ),
    (
        "TRY defer rel(&mut a, b); return OK(take(&b[try(0)?..try(-1)?], t(6)));",
        "0 -1 90 ",
        -5,
    ),
    (
        "TRY defer rel(&mut a, b); b[try(-2)?] = t8(1); return OK(0);",
        "-2 90 ",
        -5,
    ),
    (
        "TRY let mut s = Holder { id: 1, block: b }; s.block[try(1)?] += (try(2)? as u8);
         let n = take(&s.block, try(3)?) + (s.block[try(1)?] as i64) * 100; let Holder { block: c, .. } = s; a.free(c); return OK(n);",
        "1 2 3 3 1 ",
        483,
    ),
    ("TRY return OK(put(b[0], rel_try(&mut a, b)?));", "90 1 ", 11),
    ("TRY return OK((b[1] as i64) | rel_try(&mut a, b)?);", "90 ", 3),
    ("TRY return OK(b.len + rel_try(&mut a, b)?);", "90 ", 9),
    ("TRY let x = (b[0], rel_try(&mut a, b)?); return OK((x.0 as i64) * 10 + x.1);", "90 ", 11),
    ("TRY if (b[0] as i64 == rel_try(&mut a, b)?) { return OK(1); } return OK(0);", "90 ", 1),
];

const PEEK: &str = "
    fn peek(s: &Holder) -> i64 {
        return byte(&s.block[2], s.block.len - 3) + take(&s.block[1..3], s.block[0] as i64 + 1);
    }
";

#[test]
fn bytes_are_read_and_written_in_order_through_every_path() {
    let long = vec!["(b[0] as i64)"; 70].join(" + ");
    for profile in PROFILES {
        let mut source = format!("{COMMON}{}{PEEK}", CASE_SUPPORT);
        let mut main = String::new();
        for (index, (body, order, value)) in CASES.iter().enumerate() {
            let body = body.replace("LONG", &long);
            let (result, body, call) = match body.strip_prefix("TRY ") {
                Some(body) => (
                    "std.Result<i64, alloc.Error>",
                    body.replace("OK(", "std.Result::<i64, alloc.Error>::Ok("),
                    "value(case(&mut a, b))",
                ),
                None => ("i64", body, "case(&mut a, b)"),
            };
            let call = call.replace("case", &format!("case_{index}"));
            source += &format!(
                "fn case_{index}<A: alloc.Allocator>(a: &mut A, p: alloc.Block) -> {result} {{ let mut b = p; {body} }}
                 fn start_{index}<A: alloc.Allocator>(a: &mut A) -> i64 {{
                     match (a.alloc(8)) {{
                         std.Result::Ok(p) => {{ let mut b = p; fill(&mut b); return {call}; }},
                         std.Result::Err(_) => {{ return -9; }}
                     }}
                 }}
                 #[export] fn fixed_{index}() -> i64 {{
                     let mut a = alloc.fixed(32); let n = start_{index}(&mut a); alloc.finish(a); return n;
                 }}\n"
            );
            main += &format!(
                "    expect(\"fixed {index}\", fixed_{index}, \"{order}\", INT64_C({value}));\n"
            );
            if profile == Hosted {
                source += &format!(
                    "#[export] fn heap_{index}() -> i64 {{ let mut a = alloc.heap(); return start_{index}(&mut a); }}\n"
                );
                main += &format!(
                    "    expect(\"heap {index}\", heap_{index}, \"{order}\", INT64_C({value}));\n"
                );
            }
        }
        run("bytes-order", &source, &main, profile);
    }
}

#[test]
fn a_whole_block_is_lent_from_one_captured_place() {
    let source = format!(
        "{COMMON} #[export] fn f() {{ let mut a = alloc.fixed(8); a.alloc(0); }}
         fn g(s: &mut Holder) -> i64 {{ let n = take(&s.block, 1); return n + take_mut(&mut s.block, 2); }}
         fn h(a: &mut alloc.Fixed) {{
             match (a.alloc(1)) {{
                 std.Result::Ok(b) => {{
                     let mut s = Holder {{ id: 1, block: b }}; g(&mut s);
                     let Holder {{ block: c, .. }} = s; a.free(c);
                 }},
                 std.Result::Err(_) => {{}}
             }}
         }}
         #[export] fn i() {{ let mut a = alloc.fixed(8); h(&mut a); alloc.finish(a); }}"
    );
    for profile in PROFILES {
        let c = with_generator(&source, profile, |generator| generator.generate());
        let captures: Vec<_> = c.match_indices(" = &(*s).block").collect();
        assert_eq!(captures.len(), 2, "{c}");
        for (position, capture) in captures {
            let name = c[..position].rsplit(['(', ' ']).next().unwrap();
            let rest = &c[position + capture.len()..];
            let lent = &rest[..rest.find('}').unwrap()];
            assert!(
                lent.ends_with(&format!(
                    "= (*{name}).cytlus_alloc_block_data, .cytlus_len = (uint64_t)(*{name}).cytlus_alloc_block_len "
                )),
                "{lent}"
            );
        }
    }
}
