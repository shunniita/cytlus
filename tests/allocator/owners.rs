use super::programs::{compiler_command, each_compiler, generate, succeed, write_c};
use cytlus::TargetProfile::{self, Freestanding, Hosted};
use std::process::Command;

const PRELUDE: &str = include_str!("record.c");

/// 生成 C を `record.c` と `driver` で挟んでビルドし、実行ファイルを `run` に渡します。
pub(super) fn linked(
    name: &str,
    profile: TargetProfile,
    c: &str,
    driver: &str,
    flags: &[&str],
    run: impl Fn(&mut Command) + Sync,
) {
    let unit = format!("{PRELUDE}\n{c}\n{driver}");
    each_compiler(|compiler, optimization| {
        let path = write_c(
            &format!("{name}-{profile:?}-{compiler}{optimization}"),
            &unit,
        );
        let exe = path.with_extension("exe");
        succeed(
            compiler_command(compiler, optimization, profile)
                .arg(format!("-DHEAP={}", i32::from(profile == Hosted)))
                .args(flags)
                .arg(&path)
                .arg("-o")
                .arg(&exe),
        );
        run(&mut Command::new(&exe));
    });
}

/// `Count<{inner}>` の実装です。受け取った引数と委譲先の結果を記録してそのまま返します。
fn wrapper(inner: &str) -> String {
    format!(
        "impl alloc.Allocator for Count<{inner}> {{
            fn alloc(self: &mut Self, n: i64) -> std.Result<alloc.Block, alloc.Error> {{
                self.calls += 1;
                note(1000 + n);
                match (self.inner.alloc(n)) {{
                    std.Result::Ok(b) => {{ note(b.len); return std.Result::<alloc.Block, alloc.Error>::Ok(b); }},
                    std.Result::Err(e) => {{ note(-1); return std.Result::<alloc.Block, alloc.Error>::Err(e); }}
                }}
            }}
            fn resize(self: &mut Self, b: &mut alloc.Block, n: i64) -> std.Result<Unit, alloc.Error> {{
                self.calls += 1;
                note(2000 + n);
                match (self.inner.resize(&mut b, n)) {{
                    std.Result::Ok(_) => {{ note(1); return std.Result::<Unit, alloc.Error>::Ok(()); }},
                    std.Result::Err(e) => {{ note(0); return std.Result::<Unit, alloc.Error>::Err(e); }}
                }}
            }}
            fn free(self: &mut Self, b: alloc.Block) {{
                self.calls += 1;
                note(3000);
                self.inner.free(b);
                note(0);
            }}
        }}"
    )
}

const FORWARD: &str = r#"import alloc; import std;
    extern "C" fn note(v: i64);
    extern "C" fn note_memory();
    struct Count<A> { inner: A, calls: i64 }
    fn status(r: std.Result<Unit, alloc.Error>) -> i64 {
        return match (r) { std.Result::Ok(_) => 100, std.Result::Err(_) => 0 };
    }
    fn exercise<A: alloc.Allocator>(a: &mut A) -> std.Result<Unit, alloc.Error> {
        let mut b = a.alloc(8)?;
        note(b.len);
        let grown = status(a.resize(&mut b, 16));
        note(grown + b.len);
        let refused = status(a.resize(&mut b, 17));
        note(refused + b.len);
        match (a.alloc(17)) { std.Result::Ok(c) => { a.free(c); note(9); }, std.Result::Err(_) => { note(-1); } }
        let shrunk = status(a.resize(&mut b, 4));
        note(shrunk + b.len);
        let same = status(a.resize(&mut b, 4));
        note(same + b.len);
        let emptied = status(a.resize(&mut b, 0));
        note(emptied + b.len);
        let regrown = status(a.resize(&mut b, 2));
        note(regrown + b.len);
        a.free(b);
        return std.Result::<Unit, alloc.Error>::Ok(());
    }
    #[export] fn fixed_bare() {
        let mut a = alloc.fixed(16);
        exercise(&mut a);
        note_memory();
        alloc.finish(a);
    }
    #[export] fn fixed_counted() {
        let mut a = Count::<alloc.Fixed> { inner: alloc.fixed(16), calls: 0 };
        exercise(&mut a);
        note(a.calls);
        note_memory();
        let Count { inner: inner, calls: _ } = a;
        alloc.finish(inner);
    }
    #[export] fn fixed_nested() {
        let inner = Count::<alloc.Fixed> { inner: alloc.fixed(16), calls: 0 };
        let mut a = Count::<Count<alloc.Fixed>> { inner: inner, calls: 0 };
        exercise(&mut a);
        note(a.inner.calls);
        note(a.calls);
        note_memory();
        let Count { inner: middle, calls: _ } = a;
        let Count { inner: last, calls: _ } = middle;
        alloc.finish(last);
    }
    // 移した先のラッパーからも、同じ固定領域として扱える。
    fn moved() -> std.Result<Unit, alloc.Error> {
        let mut f = alloc.fixed(16);
        let mut b = f.alloc(4)?;
        let mut first = Count::<alloc.Fixed> { inner: f, calls: 0 };
        note(status(first.resize(&mut b, 8)));
        let Count { inner: back, calls: _ } = first;
        let inner = Count::<alloc.Fixed> { inner: back, calls: 0 };
        let mut second = Count::<Count<alloc.Fixed>> { inner: inner, calls: 0 };
        note(status(second.resize(&mut b, 12)));
        second.free(b);
        let Count { inner: middle, calls: _ } = second;
        let Count { inner: last, calls: _ } = middle;
        alloc.finish(last);
        return std.Result::<Unit, alloc.Error>::Ok(());
    }
    #[export] fn moved_region() { moved(); note_memory(); }
    "#;

const FORWARD_HEAP: &str = "
    #[export] fn heap_bare() {
        let mut a = alloc.heap();
        exercise(&mut a);
        note_memory();
    }
    #[export] fn heap_counted() {
        let mut a = Count::<alloc.Heap> { inner: alloc.heap(), calls: 0 };
        exercise(&mut a);
        note(a.calls);
        note_memory();
    }
    fn shared() -> std.Result<Unit, alloc.Error> {
        let mut first = alloc.heap();
        let mut b = first.alloc(4)?;
        let mut second = Count::<alloc.Heap> { inner: alloc.heap(), calls: 0 };
        note(status(second.resize(&mut b, 8)));
        let mut third = alloc.heap();
        third.free(b);
        return std.Result::<Unit, alloc.Error>::Ok(());
    }
    #[export] fn same_heap() { shared(); note_memory(); }
    // ヒープがあっても、固定領域の失敗はそのまま失敗になる。
    fn full(h: &mut alloc.Heap) -> std.Result<Unit, alloc.Error> {
        let mut spare = h.alloc(1)?;
        note_memory();
        let mut f = alloc.fixed(4);
        match (f.alloc(5)) { std.Result::Ok(c) => { f.free(c); note(9); }, std.Result::Err(_) => { note(-1); } }
        let mut b = f.alloc(4)?;
        match (f.alloc(1)) { std.Result::Ok(c) => { f.free(c); note(9); }, std.Result::Err(_) => { note(-1); } }
        let kept = status(f.resize(&mut b, 5));
        note(kept + b.len);
        note_memory();
        f.free(b);
        h.free(spare);
        alloc.finish(f);
        return std.Result::<Unit, alloc.Error>::Ok(());
    }
    #[export] fn no_fallback() { let mut h = alloc.heap(); full(&mut h); }
    ";

/// `exercise` の呼び出しごとの、ラッパーが見る引数と結果、呼び出し元が見る値。
const CALLS: [(i64, i64, Option<i64>); 9] = [
    (1008, 8, Some(8)),
    (2016, 1, Some(116)),
    (2017, 0, Some(16)),
    (1017, -1, Some(-1)),
    (2004, 1, Some(104)),
    (2004, 1, Some(104)),
    (2000, 1, Some(100)),
    (2002, 1, Some(102)),
    (3000, 0, None),
];
const HEAP_CALLS: [i64; 3] = [3, 3, 2];

fn exercised(depth: usize, memory: [i64; 3]) -> Vec<i64> {
    let mut log = Vec::new();
    for (entry, result, seen) in CALLS {
        log.extend(std::iter::repeat_n(entry, depth));
        log.extend(std::iter::repeat_n(result, depth));
        log.extend(seen);
    }
    log.extend(std::iter::repeat_n(CALLS.len() as i64, depth));
    log.extend(memory);
    log
}

#[test]
fn wrappers_forward_each_call_once_to_the_same_source() {
    let driver = include_str!("forward.c");
    let none = [0; 3];
    for profile in [Hosted, Freestanding] {
        let mut wrappers = wrapper("alloc.Fixed") + &wrapper("Count<alloc.Fixed>");
        let mut source = FORWARD.to_owned();
        let mut expected = vec![
            exercised(0, none),
            exercised(1, none),
            exercised(2, none),
            // `moved_region`
            [2008, 1, 100, 2012, 2012, 1, 1, 100, 3000, 3000, 0, 0]
                .into_iter()
                .chain(none)
                .collect(),
        ];
        if profile == Hosted {
            wrappers += &wrapper("alloc.Heap");
            source += FORWARD_HEAP;
            expected.extend([
                exercised(0, HEAP_CALLS),
                exercised(1, HEAP_CALLS),
                // `same_heap`
                vec![2008, 1, 100, 1, 1, 1],
                // `no_fallback`
                vec![1, 0, 0, -1, -1, 4, 0, 0, 0],
            ]);
        }
        let c = generate(&(source + &wrappers), profile);
        let expected: String = expected.iter().map(|log| format!("{log:?}\n")).collect();
        linked("forward", profile, &c, driver, &[], |command| {
            assert_eq!(succeed(command).replace('\r', ""), expected, "{profile:?}");
        });
    }
}

const STOP: &str = r#"import alloc; import std;
    extern "C" fn watch(x: &[u8], #[length_of(x)] nx: i64, y: &[u8], #[length_of(y)] ny: i64);
    extern "C" fn guard(attempt: fn(c_int, &mut Env) -> c_int, #[callback_data(attempt)] env: &mut Env) -> i32;
    struct Count<A> { inner: A, calls: i64 }
    #[move] struct Env {
        a: Count<alloc.Fixed>, b: Count<alloc.Fixed>, c: Count<HeapType>,
        x: alloc.Block, y: alloc.Block,
        to: i32, wrapped: i32, n: i64,
    }
    #[callback] fn attempt(unused: c_int, e: &mut Env) -> c_int {
        if (e.wrapped != 0) {
            if (e.to == 0) { e.a.resize(&mut e.x, e.n); }
            else if (e.to == 1) { e.b.resize(&mut e.x, e.n); }
            else { e.c.resize(&mut e.x, e.n); }
        } else {
            if (e.to == 0) { e.a.inner.resize(&mut e.x, e.n); }
            else if (e.to == 1) { e.b.inner.resize(&mut e.x, e.n); }
            else { e.c.inner.resize(&mut e.x, e.n); }
        }
        return unused;
    }
    fn paint(b: &mut alloc.Block, base: u8) {
        for i in 0..b.len { b[i] = base + (i as u8); }
    }
    fn holds(b: &alloc.Block, len: i64, base: u8) -> bool {
        if (b.len != len) { return false; }
        for i in 0..b.len { if (b[i] != base + (i as u8)) { return false; } }
        return true;
    }
    fn settle<A: alloc.Allocator>(a: &mut A, b: alloc.Block) -> bool {
        let mut x = b;
        let grown = match (a.resize(&mut x, x.len + 1)) { std.Result::Ok(_) => true, std.Result::Err(_) => false };
        a.free(x);
        return grown;
    }
    fn room(a: &mut alloc.Fixed, n: i64) -> bool {
        match (a.alloc(n)) {
            std.Result::Ok(b) => {
                let mut more = false;
                match (a.alloc(1)) {
                    std.Result::Ok(c) => { a.free(c); more = true; },
                    std.Result::Err(_) => {}
                }
                a.free(b);
                return !more;
            },
            std.Result::Err(_) => { return false; }
        }
    }
    fn run(from: i32, to: i32, wrapped: i32, len: i64, op: i32) -> std.Result<i32, alloc.Error> {
        let mut a = Count::<alloc.Fixed> { inner: alloc.fixed(16), calls: 0 };
        let mut b = Count::<alloc.Fixed> { inner: alloc.fixed(16), calls: 0 };
        let mut c = Count::<HeapType> { inner: HeapNew, calls: 0 };
        let mut x = if (from == 0) { a.inner.alloc(len)? }
            else if (from == 1) { b.inner.alloc(len)? }
            else { c.inner.alloc(len)? };
        let mut y = if (to == 0) { a.inner.alloc(4)? }
            else if (to == 1) { b.inner.alloc(4)? }
            else { c.inner.alloc(4)? };
        paint(&mut x, 1);
        paint(&mut y, 101);
        if (op == 4) {
            watch(&x, &y);
            if (wrapped != 0) {
                if (to == 0) { a.free(x); } else if (to == 1) { b.free(x); } else { c.free(x); }
            } else {
                if (to == 0) { a.inner.free(x); } else if (to == 1) { b.inner.free(x); } else { c.inner.free(x); }
            }
            return std.Result::<i32, alloc.Error>::Ok(1);
        }
        let n = if (op == 0) { len } else if (op == 1) { 0i64 } else if (op == 2) { len + 4 } else { -1i64 };
        let mut e = Env { a: a, b: b, c: c, x: x, y: y, to: to, wrapped: wrapped, n: n };
        watch(&e.x, &e.y);
        if (guard(attempt, &mut e) != 1) { return std.Result::<i32, alloc.Error>::Ok(2); }
        let calls = if (to == 0) { e.a.calls } else if (to == 1) { e.b.calls } else { e.c.calls };
        if (calls != (wrapped as i64)) { return std.Result::<i32, alloc.Error>::Ok(3); }
        let Env { a: a1, b: b1, c: c1, x: x1, y: y1, to: _, wrapped: _, n: _ } = e;
        let mut a2 = a1;
        let mut b2 = b1;
        let mut c2 = c1;
        if (!holds(&x1, len, 1) || !holds(&y1, 4, 101)) { return std.Result::<i32, alloc.Error>::Ok(4); }
        let used_a = (if (from == 0) { len } else { 0i64 }) + (if (to == 0) { 4i64 } else { 0i64 });
        let used_b = (if (from == 1) { len } else { 0i64 }) + (if (to == 1) { 4i64 } else { 0i64 });
        if (!room(&mut a2.inner, 16 - used_a) || !room(&mut b2.inner, 16 - used_b)) {
            return std.Result::<i32, alloc.Error>::Ok(5);
        }
        let grown = if (from == 0) { settle(&mut a2.inner, x1) }
            else if (from == 1) { settle(&mut b2.inner, x1) }
            else { settle(&mut c2.inner, x1) };
        if (to == 0) { a2.inner.free(y1); } else if (to == 1) { b2.inner.free(y1); } else { c2.inner.free(y1); }
        if (!grown) { return std.Result::<i32, alloc.Error>::Ok(6); }
        let Count { inner: first, calls: _ } = a2;
        let Count { inner: second, calls: _ } = b2;
        alloc.finish(first);
        alloc.finish(second);
        return std.Result::<i32, alloc.Error>::Ok(0);
    }
    #[export] fn stop_case(from: i32, to: i32, wrapped: i32, len: i64, op: i32) -> i32 {
        return match (run(from, to, wrapped, len, op)) {
            std.Result::Ok(code) => code,
            std.Result::Err(_) => 9,
        };
    }
    "#;

#[test]
fn a_mismatched_source_stops_before_either_side_changes() {
    let driver = include_str!("owners.c");
    for profile in [Hosted, Freestanding] {
        // freestanding にはヒープがないので、3つ目も固定領域にして組から外す。
        let (ty, new) = match profile {
            Hosted => ("alloc.Heap", "alloc.heap()"),
            Freestanding => ("alloc.Fixed", "alloc.fixed(16)"),
        };
        let mut source =
            STOP.replace("HeapType", ty).replace("HeapNew", new) + "extern \"C\" fn note(v: i64);";
        source += &wrapper("alloc.Fixed");
        if profile == Hosted {
            source += &wrapper(ty);
        }
        let c = generate(&source, profile);
        linked("stop", profile, &c, driver, &[], |command| {
            succeed(command);
        });
        // 記録用の停止に差し替えず、実際の `abort` と handler を子プロセスで通す。
        linked("stop-real", profile, &c, driver, &["-DREAL"], |command| {
            for op in 0..5 {
                let output = command.env("STOP_OP", op.to_string()).output().unwrap();
                let code = output.status.code();
                match profile {
                    Hosted => assert!(
                        !output.status.success() && code != Some(1),
                        "{op}: {code:?}"
                    ),
                    Freestanding => assert_eq!(code, Some(99), "{op}"),
                }
            }
        });
    }
}
