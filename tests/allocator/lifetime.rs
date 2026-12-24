use super::PROFILES;
use super::compilers::succeed;
use super::owners::linked;
use super::programs::generate;
use cytlus::TargetProfile::{Freestanding, Hosted};
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// 解放は `100 + 長さ`、使用終了は `-3` を記録します。
const SOURCE: &str = r#"import alloc; import std;
    extern "C" fn note(v: i64);
    extern "C" fn call_back(depth: i32);
    struct Rec { inner: alloc.Fixed }
    impl alloc.Allocator for Rec {
        fn alloc(self: &mut Self, n: i64) -> std.Result<alloc.Block, alloc.Error> { return self.inner.alloc(n); }
        fn resize(self: &mut Self, b: &mut alloc.Block, n: i64) -> std.Result<Unit, alloc.Error> {
            return self.inner.resize(&mut b, n);
        }
        fn free(self: &mut Self, b: alloc.Block) { note(100 + b.len); self.inner.free(b); }
    }
    fn close(a: Rec) { note(-3); let Rec { inner: inner } = a; alloc.finish(inner); }
    fn probe(a: &mut alloc.Fixed) {
        match (a.alloc(16)) {
            std.Result::Ok(b) => { a.free(b); note(16); },
            std.Result::Err(_) => { note(-16); }
        }
    }

    fn body(first: i64, second: i64, grown: i64) -> std.Result<Unit, alloc.Error> {
        let mut a = Rec { inner: alloc.fixed(16) };
        defer close(a);
        probe(&mut a.inner);
        let mut x = a.alloc(first)?;
        defer a.free(x);
        let mut y = a.alloc(second)?;
        defer a.free(y);
        a.resize(&mut x, grown)?;
        note(1);
        return std.Result::<Unit, alloc.Error>::Ok(());
    }
    #[export] fn scoped(first: i64, second: i64, grown: i64) -> i32 {
        return match (body(first, second, grown)) { std.Result::Ok(_) => 0, std.Result::Err(_) => 1 };
    }

    fn make(a: &mut Rec, spare: i64) -> std.Result<alloc.Block, alloc.Error> {
        let mut b = a.alloc(3)?;
        errdefer a.free(b);
        let c = a.alloc(spare)?;
        a.free(c);
        return std.Result::<alloc.Block, alloc.Error>::Ok(b);
    }
    fn owned(a: &mut Rec, spare: i64) -> std.Result<Unit, alloc.Error> {
        let b = make(&mut a, spare)?;
        note(b.len);
        a.free(b);
        return std.Result::<Unit, alloc.Error>::Ok(());
    }
    #[export] fn transfer(spare: i64) -> i32 {
        let mut a = Rec { inner: alloc.fixed(16) };
        defer close(a);
        probe(&mut a.inner);
        return match (owned(&mut a, spare)) { std.Result::Ok(_) => 0, std.Result::Err(_) => 1 };
    }

    fn pass(a: alloc.Fixed) -> alloc.Fixed { return a; }
    // 確保なしの終了、移動した先での終了、別の位置の同じ容量の併用。
    #[export] fn separate() {
        alloc.finish(alloc.fixed(16));
        let a = alloc.fixed(16);
        let mut b = alloc.fixed(16);
        let mut c = pass(a);
        probe(&mut c);
        match (c.alloc(16)) {
            std.Result::Ok(p) => { probe(&mut b); c.free(p); },
            std.Result::Err(_) => {}
        }
        alloc.finish(pass(c));
        alloc.finish(b);
    }

        fn leaked(n: i64) {
        let mut a = alloc.fixed(16);
        a.alloc(n);
        note(1);
        alloc.finish(a);
        note(999);
    }
    fn overwritten() -> std.Result<Unit, alloc.Error> {
        let mut a = alloc.fixed(16);
        let mut b = a.alloc(4)?;
        b = a.alloc(2)?;
        a.free(b);
        probe(&mut a);
        alloc.finish(a);
        note(999);
        return std.Result::<Unit, alloc.Error>::Ok(());
    }
    fn abandoned() {
        let mut a = alloc.fixed(16);
        a.alloc(4);
        note(1);
    }
    #[move] struct Tagged<T> { tag: T, a: alloc.Fixed }
    fn open<T>(tag: T) -> Tagged<T> { note(1); return Tagged::<T> { tag: tag, a: alloc.fixed(16) }; }
    fn recurse(depth: i32) {
        note(depth as i64);
        let a = alloc.fixed(16);
        if (depth < 3) { recurse(depth + 1); }
        note(999);
        alloc.finish(a);
    }
    #[export] fn reenter(depth: i32) {
        note(depth as i64);
        let a = alloc.fixed(16);
        if (depth == 0) { call_back(depth + 1); }
        note(999);
        alloc.finish(a);
    }
    #[export] fn stop_case(kind: i32) {
        if (kind == 0) { leaked(4); }
        else if (kind == 1) { leaked(0); }
        else if (kind == 2) { overwritten(); }
        else if (kind == 3) { abandoned(); note(2); abandoned(); note(999); }
        else if (kind == 4) {
            for i in 0..3 { note(i as i64); let mut a = alloc.fixed(16); a.alloc(1); }
            note(999);
        }
        else if (kind == 5) { recurse(0); }
        else if (kind == 6) {
            let a = open(1i32);
            let b = open(true);
            note(999);
            note(a.tag as i64);
            if (b.tag) { note(999); }
            let Tagged { a: first, .. } = a;
            let Tagged { a: second, .. } = b;
            alloc.finish(first);
            alloc.finish(second);
        }
        else { reenter(0); }
    }
    "#;

/// `stop_case` の番号ごとの、停止までの記録です。
const STOPS: [&str; 8] = [
    "1 ", "1 ",
    // 上書きで失った4バイトは残るので、全容量は取れない。
    "-16 ", "1 2 ", "0 1 ", "0 1 ", "1 1 ", "0 1 ",
];

#[test]
fn cleanup_runs_in_order_and_every_call_from_c_gets_the_whole_region() {
    let driver = include_str!("lifetime.c");
    for profile in PROFILES {
        let c = generate(SOURCE, profile);
        linked("lifetime", profile, &c, driver, &["-DREAL"], |command| {
            succeed(command);
            for (kind, expected) in STOPS.iter().enumerate() {
                let output = command.env("STOP_CASE", kind.to_string()).output().unwrap();
                let printed = String::from_utf8_lossy(&output.stdout);
                let code = output.status.code();
                match profile {
                    Hosted => {
                        assert_eq!(printed, *expected, "{kind}");
                        assert_ne!(code, Some(0), "{kind}");
                    }
                    Freestanding => {
                        assert_eq!(printed, format!("{expected}trap "), "{kind}");
                        assert_eq!(code, Some(99), "{kind}");
                    }
                }
            }
            command.env_remove("STOP_CASE");
        });
    }
}

#[test]
fn a_returning_trap_handler_is_called_once_and_nothing_follows() {
    let c = generate(SOURCE, Freestanding);
    let driver = include_str!("lifetime.c");
    linked(
        "lifetime-return",
        Freestanding,
        &c,
        driver,
        &["-DREAL"],
        |command| {
            let mut child = Command::new(command.get_program())
                .env("STOP_CASE", "0")
                .env("RETURNS", "1")
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let mut printed = [0; 7];
            child
                .stdout
                .as_mut()
                .unwrap()
                .read_exact(&mut printed)
                .unwrap();
            let deadline = Instant::now() + Duration::from_millis(300);
            while Instant::now() < deadline && child.try_wait().unwrap().is_none() {
                std::thread::sleep(Duration::from_millis(20));
            }
            let running = child.try_wait().unwrap().is_none();
            child.kill().unwrap();
            let mut rest = String::new();
            child
                .stdout
                .take()
                .unwrap()
                .read_to_string(&mut rest)
                .unwrap();
            child.wait().unwrap();
            assert_eq!((&printed, rest.as_str(), running), (b"1 trap ", "", true));
        },
    );
}
