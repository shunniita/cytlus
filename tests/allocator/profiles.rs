use super::PROFILES;
use super::compilers::succeed;
use super::owners::linked;
use super::programs::generate;

const SEQUENCE: &str = r#"import alloc; import std;
    extern "C" fn note(v: i64);
    extern "C" fn dump(bytes: &[u8], #[length_of(bytes)] n: i64);
    extern "C" fn lend(bytes: &[u8], #[length_of(bytes)] n: i64);
    extern "C" fn check(bytes: &[u8], #[length_of(bytes)] n: i64);
    #[move] struct Holder { arena: alloc.Fixed, moves: i32 }

    fn status(r: std.Result<Unit, alloc.Error>) {
        match (r) { std.Result::Ok(_) => { note(1); }, std.Result::Err(_) => { note(0); } }
    }
    fn refused(a: &mut alloc.Fixed, n: i64) {
        match (a.alloc(n)) { std.Result::Ok(b) => { a.free(b); note(9); }, std.Result::Err(_) => { note(-1); } }
    }
    // 残り容量を、確保できる最大の長さとして記録する。試した領域は0で埋まる。
    fn room(a: &mut alloc.Fixed) {
        let mut n: i64 = 32;
        while (n > 0) {
            match (a.alloc(n)) {
                std.Result::Ok(b) => { a.free(b); note(n); return; },
                std.Result::Err(_) => {}
            }
            n -= 1;
        }
        note(0);
    }
    fn paint(b: &mut alloc.Block, base: u8) {
        for i in 0..b.len { b[i] = base + (i as u8); }
    }
    // 残り全体に値を残し、次の伸長がゼロ初期化を省けば見えるようにする。
    fn soil(a: &mut alloc.Fixed, n: i64) {
        match (a.alloc(n)) {
            std.Result::Ok(p) => { let mut b = p; paint(&mut b, 100); a.free(b); },
            std.Result::Err(_) => { note(-8); }
        }
    }
    fn shrink(h: &mut Holder, b: &mut alloc.Block) { status(h.arena.resize(&mut b, 6)); h.moves += 1; }
    fn pass(a: alloc.Fixed) -> alloc.Fixed { return a; }

    fn sequence(start: alloc.Fixed) -> std.Result<alloc.Fixed, alloc.Error> {
        let mut a = start;
        room(&mut a);
        let mut x = a.alloc(8)?;
        dump(&x);
        paint(&mut x, 1);
        room(&mut a);
        // 失敗と同じ長さの指定は、内容も残り容量も変えない。
        refused(&mut a, 25);
        status(a.resize(&mut x, 33));
        status(a.resize(&mut x, 8));
        dump(&x);
        room(&mut a);
        soil(&mut a, 24);
        let mut e = a.alloc(0)?;
        status(a.resize(&mut e, 25));
        status(a.resize(&mut e, 4));
        dump(&e);
        paint(&mut e, 9);
        room(&mut a);
        status(a.resize(&mut x, 30));
        room(&mut a);
        soil(&mut a, 20);
        status(a.resize(&mut x, 12));
        dump(&x);
        dump(&e);
        room(&mut a);
        // 縮めて空いた所に値を残したまま伸ばすので、間では `room` を呼ばない。
        paint(&mut x, 1);
        let mut h = Holder { arena: a, moves: 0 };
        shrink(&mut h, &mut x);
        let Holder { arena: back, moves: _ } = h;
        a = pass(back);
        dump(&x);
        status(a.resize(&mut x, 10));
        dump(&x);
        room(&mut a);
        a.free(e);
        room(&mut a);
        a.free(x);
        room(&mut a);
        let mut first = a.alloc(10)?;
        let mut second = a.alloc(21)?;
        let mut third = a.alloc(1)?;
        refused(&mut a, 1);
        dump(&first);
        room(&mut a);
        paint(&mut first, 1);
        paint(&mut second, 11);
        paint(&mut third, 32);
        a.free(first);
        a.free(second);
        a.free(third);
        let mut whole = a.alloc(32)?;
        dump(&whole);
        a.free(whole);
        room(&mut a);
        return std.Result::<alloc.Fixed, alloc.Error>::Ok(a);
    }

    // `view` を借りたまま、同じ領域の別のブロックを確保、伸縮、解放する。
    fn churn(a: &mut alloc.Fixed, view: &[u8], before: alloc.Block) -> std.Result<Unit, alloc.Error> {
        let mut old = before;
        lend(&view);
        let mut s = a.alloc(4)?;
        check(&view);
        let mut t = a.alloc(2)?;
        check(&view);
        status(a.resize(&mut s, 6));
        check(&view);
        status(a.resize(&mut old, 5));
        check(&view);
        status(a.resize(&mut t, 1));
        check(&view);
        status(a.resize(&mut s, 0));
        check(&view);
        a.free(old);
        check(&view);
        a.free(t);
        check(&view);
        a.free(s);
        check(&view);
        return std.Result::<Unit, alloc.Error>::Ok(());
    }
    fn exclusive(a: &mut alloc.Fixed, view: &mut [u8], before: alloc.Block) {
        view[0] = 90;
        status(churn(&mut a, &view, before));
    }
    fn textual(a: &mut alloc.Fixed, view: strview, before: alloc.Block) {
        status(churn(&mut a, &view.bytes, before));
    }
    fn lending(a: &mut alloc.Fixed) -> std.Result<Unit, alloc.Error> {
        let mut before = a.alloc(3)?;
        let mut p = a.alloc(4)?;
        paint(&mut p, 65);
        exclusive(&mut a, &mut p, before);
        dump(&p);
        // いったん空にして穴を回収し、借用文字列でも同じ成功と失敗になるようにする。
        a.free(p);
        let mut again = a.alloc(3)?;
        let mut q = a.alloc(4)?;
        paint(&mut q, 65);
        if let text = strview::from_utf8(&q) {
            textual(&mut a, text, again);
        } else {
            a.free(again);
            note(-9);
        }
        dump(&q);
        a.free(q);
        room(&mut a);
        return std.Result::<Unit, alloc.Error>::Ok(());
    }

    fn run() -> std.Result<Unit, alloc.Error> {
        let mut a = sequence(alloc.fixed(32))?;
        lending(&mut a)?;
        alloc.finish(a);
        return std.Result::<Unit, alloc.Error>::Ok(());
    }
    #[export] fn profile_run() -> i32 {
        return match (run()) { std.Result::Ok(_) => 0, std.Result::Err(_) => 1 };
    }
    "#;

fn zeros(n: usize) -> String {
    format!("[{}]", "0,".repeat(n))
}

fn expected() -> String {
    // `churn` の操作ごとの結果と、借りた範囲が位置も内容も変わらないこと。
    let churn = "same same 1 same 1 same 1 same 1 same same same same 1";
    [
        "32",
        &zeros(8),
        "24",
        // 失敗と同じ長さ
        "-1 0 1 [1,2,3,4,5,6,7,8,] 24",
        // 空のまま失敗し、再試行して空から伸ばす
        "0 1 [0,0,0,0,] 20",
        // 途中のブロックの伸長は、失敗してから収まる長さで再試行する
        "0 20 1 [1,2,3,4,5,6,7,8,0,0,0,0,] [9,10,11,12,] 8",
        // 移した allocator で縮めて伸ばす
        "1 [1,2,3,4,5,6,] 1 [1,2,3,4,5,6,0,0,0,0,] 10",
        "10 32",
        // 合計32バイトの順次確保
        "-1",
        &zeros(10),
        "0",
        &zeros(32),
        "32",
        churn,
        "[90,66,67,68,]",
        churn,
        "[65,66,67,68,]",
        "32 end 0",
    ]
    .join(" ")
}

#[test]
fn a_fixed_region_behaves_the_same_in_both_profiles() {
    let driver = include_str!("profiles.c");
    for profile in PROFILES {
        let c = generate(SEQUENCE, profile);
        linked("profile", profile, &c, driver, &[], |command| {
            let log = succeed(command);
            assert_eq!(log.trim(), expected(), "{profile:?}");
        });
    }
}
