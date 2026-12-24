use super::PROFILES;
use super::compilers::{CCompiler, succeed};
use super::owners::linked;
use super::programs::{generate, write_c};
use cytlus::TargetProfile::{self, Freestanding, Hosted};
use std::path::Path;
use std::process::Command;

const COMMON: &str = r#"import alloc; import std;
    extern "C" fn note(v: i64);
    extern "C" fn same(x: &[u8], #[length_of(x)] nx: i64, y: &[u8], #[length_of(y)] ny: i64);
    extern "C" fn bump(data: &mut [u8], #[length_of(data)] n: i64);

    fn sum(xs: &[u8]) -> i64 {
        let mut n = 0i64;
        for i in 0..xs.len { n += xs[i] as i64; }
        return n;
    }
    fn get(x: &u8) -> i64 { return x as i64; }
    fn set(x: &mut u8) { x += 1; }
    fn text(b: &alloc.Block) {
        if let v = strview::from_utf8(&b) { note(v.len); } else { note(-1); }
    }
    // 解放後の読み取りを AddressSanitizer なしでも値の違いにする。
    fn release<A: alloc.Allocator>(a: &mut A, b: alloc.Block) -> i64 {
        let mut c = b;
        for i in 0..c.len { c[i] = 238; }
        a.free(c);
        return 1;
    }
    fn both(x: u8, n: i64) -> i64 { return (x as i64) * 10 + n; }
    fn scenario<A: alloc.Allocator>(a: &mut A) -> std.Result<Unit, alloc.Error> {
        let mut b = a.alloc(4)?;
        for i in 0..b.len { b[i] = b'a' + (i as u8); }
        same(&b, &b[0..4]);
        same(&b[b.len..b.len], &b[4..4]);
        bump(&mut b);
        note(b[0] as i64);
        note(sum(&b));
        bump(&mut b[1..3]);
        note(b[2] as i64);
        note(sum(&b[1..b.len]));
        set(&mut b[1]);
        note(get(&b[1]));
        b[1] += 2;
        note(sum(&b[1..2]));
        b[3] = 255;
        text(&b);
        b[3] = b'z';
        text(&b);
        a.resize(&mut b, 6)?;
        note(b.len);
        note(both(b[0], release(&mut a, b)));
        let mut c = a.alloc(2)?;
        c[1] = 3;
        note((c[1] as i64) + release(&mut a, c));
        let mut d = a.alloc(2)?;
        d[1] = 1;
        d[0] = 4;
        note(both(d[d[1]], release(&mut a, d)));
        return std.Result::<Unit, alloc.Error>::Ok(());
    }
    #[export] fn fixed_case() {
        let mut a = alloc.fixed(16);
        scenario(&mut a);
        alloc.finish(a);
    }

    fn mark() -> u8 { note(5); return 9; }
    fn touch(a: &mut alloc.Fixed, kind: i32, i: i64, j: i64) {
        match (a.alloc(4)) {
            std.Result::Ok(p) => {
                let mut b = p;
                if (kind == 0) { note(b[i] as i64); }
                else if (kind == 1) { b[i] = mark(); }
                else { note(sum(&b[i..j])); }
                note(7);
                a.free(b);
            },
            std.Result::Err(_) => {}
        }
    }
    #[export] fn stop_case(kind: i32, i: i64, j: i64) {
        let mut a = alloc.fixed(8);
        touch(&mut a, kind, i, j);
        alloc.finish(a);
    }
    "#;

const HEAP_CASE: &str = "
    #[export] fn heap_case() { let mut a = alloc.heap(); scenario(&mut a); }
";

const DRIVER: &str = r#"
void note(int64_t v) { printf("%lld ", (long long)v); fflush(stdout); }
void same(const uint8_t *x, int64_t nx, const uint8_t *y, int64_t ny) {
    CHECK(x != NULL && y != NULL);
    note(nx);
    note(ny);
    note(x == y);
}
void bump(uint8_t *data, int64_t n) {
    for (int64_t i = 0; i < n; i++) { data[i]++; }
}
void cytlus_trap_handler(void) { exit(99); }

int main(int argc, char **argv) {
    if (argc == 4) {
        stop_case(atoi(argv[1]), atoi(argv[2]), atoi(argv[3]));
        return 0;
    }
    fixed_case();
#if HEAP
    heap_case();
    CHECK(mallocs == 3 && reallocs == 1 && frees == 3);
#endif
    return 0;
}
"#;

fn program(profile: TargetProfile) -> (String, String) {
    let mut source = COMMON.to_owned();
    // `same` 2回、外部 C の変更、要素の借用、UTF-8、解放と同じ式の読み取りの順。
    let one = "4 4 1 0 0 1 98 398 101 302 101 103 -1 4 6 981 4 11 ";
    let mut expected = one.to_owned();
    if profile == Hosted {
        source += HEAP_CASE;
        expected += one;
    }
    (generate(&source, profile), expected)
}

#[test]
fn borrowed_bytes_and_bounds_stops_behave_in_whole_programs() {
    // 種類、添字または両端、停止しない場合の出力。
    let cases: [([i32; 3], Option<&str>); 9] = [
        ([0, 3, 0], Some("0 7 ")),
        ([1, 3, 0], Some("5 7 ")),
        ([2, 4, 4], Some("0 7 ")),
        ([0, 4, 0], None),
        ([0, -1, 0], None),
        ([1, 4, 0], None),
        ([2, 3, 2], None),
        ([2, 0, 5], None),
        ([2, -1, 2], None),
    ];
    for profile in PROFILES {
        let (c, expected) = program(profile);
        linked("bytes", profile, &c, DRIVER, &["-DREAL"], |command| {
            assert_eq!(succeed(command), expected, "{profile:?}");
            for (arguments, completes) in cases {
                let output = Command::new(command.get_program())
                    .args(arguments.map(|n| n.to_string()))
                    .output()
                    .unwrap();
                let printed = String::from_utf8_lossy(&output.stdout);
                let code = output.status.code();
                match completes {
                    Some(text) => assert_eq!((code, &*printed), (Some(0), text), "{arguments:?}"),
                    None => {
                        assert_eq!(printed, "", "{arguments:?}");
                        match profile {
                            Hosted => assert_ne!(code, Some(0), "{arguments:?}"),
                            Freestanding => assert_eq!(code, Some(99), "{arguments:?}"),
                        }
                    }
                }
            }
        });
    }
}

/// ASan 付きで `source` をビルドして実行します。ビルドできなければ `None` です。
fn sanitized(
    compiler: &str,
    optimization: &str,
    label: &str,
    source: &str,
) -> Option<std::process::Output> {
    let path = write_c(label, source);
    let exe = path.with_extension("exe");
    let configuration = format!("{compiler} -std=c99 {optimization} -fsanitize=address");
    let built = CCompiler::new(&configuration)
        .command(false, &[&path], &exe)
        .args(["-DHEAP=1", "-DREAL"])
        .output()
        .ok()?;
    if !built.status.success() {
        return None;
    }
    let mut command = Command::new(exe);
    // 負の対照の報告で、Windows の llvm-symbolizer の起動に20秒以上かかる。
    command.env("ASAN_OPTIONS", "symbolize=0");
    // Windows では ASan のランタイム DLL がコンパイラと同じ場所にある。
    if let Some(directory) = Path::new(compiler).parent()
        && !directory.as_os_str().is_empty()
    {
        let inherited = std::env::var_os("PATH").unwrap_or_default();
        let paths = std::iter::once(directory.to_owned()).chain(std::env::split_paths(&inherited));
        command.env("PATH", std::env::join_paths(paths).unwrap());
    }
    command.output().ok()
}

#[test]
fn elements_read_before_a_free_are_clean_under_address_sanitizer() {
    const PROBE: &str = "int main(void) { return 0; }\n";
    const USE_AFTER_FREE: &str = "#include <stdlib.h>\nint main(void) {\n    volatile char *p = malloc(1);\n    if (p == 0) { return 0; }\n    free((void *)p);\n    return p[0];\n}\n";
    let compiler = ["clang", "C:/msys64/clang64/bin/clang.exe", "gcc"]
        .into_iter()
        .find(|compiler| {
            sanitized(compiler, "-O0", "asan-probe", PROBE).is_some_and(|run| run.status.success())
        });
    let Some(compiler) = compiler else {
        eprintln!("skip: AddressSanitizer を使えるコンパイラがありません");
        return;
    };
    let detected = sanitized(compiler, "-O0", "asan-control", USE_AFTER_FREE).unwrap();
    assert!(
        !detected.status.success()
            && String::from_utf8_lossy(&detected.stderr).contains("heap-use-after-free"),
        "{compiler}: {detected:?}"
    );
    let (c, expected) = program(Hosted);
    let unit = format!("{}\n{c}\n{DRIVER}", include_str!("record.c"));
    for optimization in ["-O0", "-O2"] {
        let label = format!("asan-bytes{optimization}");
        let run = sanitized(compiler, optimization, &label, &unit).unwrap();
        assert!(run.status.success(), "{compiler} {optimization}: {run:?}");
        assert_eq!(String::from_utf8_lossy(&run.stdout), expected);
    }
}
