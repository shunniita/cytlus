"""Check io module resolution, legacy results and public headers alongside baseline.py compare."""

from collections import Counter
from pathlib import Path
import subprocess
import sys
import time

from generated import build, check, generate, options, prepare

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "io_print"))
from verify_bytes import PRELUDE

CONTROL = """#[export] fn show() -> i32 { return 0; }
fn main() -> i32 { return show(); }
"""
ERROR_ONLY = """import io;
enum Outcome { Failed(io.SprintfError), Done }
#[export] fn show() -> i32 {
    let result = Outcome::Failed(io.SprintfError::BufferTooSmall());
    return match (result) {
        Outcome::Failed(e) => match (e) { io.SprintfError::BufferTooSmall() => 0 },
        Outcome::Done() => 1,
    };
}
fn main() -> i32 { return show(); }
"""
LEGACY = PRELUDE + r"""
#[export] fn show() -> i32 {
    let bad: [u8; 1] = [255];
    if code(io.print_bytes(&bad)) != 1 { return 1; }
    if code(io.print("a\0b")) != 0 { return 2; }
    if code(io.println_with(-128i8, io.Newline::Lf())) != 0 { return 3; }
    if code(io.eprint(true)) != 0 { return 4; }
    return code(io.flush());
}
fn main() -> i32 { return show(); }
"""
LOCAL = """import io;
#[export] fn show() -> i32 {
    let fmt = "%q";
    if io.printf(fmt) != 113 { return 1; }
    if io.sprintf("%d") != 100 { return 2; }
    return 0;
}
fn main() -> i32 { return show(); }
"""
MODULE = """pub fn printf(s: str) -> i32 { return s[1] as i32; }
pub fn sprintf(s: str) -> i32 { return s[1] as i32; }
"""
FORMATTED = """import io;
#[export] fn show() -> i32 {
    let mut b: [u8; 3] = [0, 0, 0];
    let n = match (io.sprintf(&mut b, "%s%d", "x", 42)) {
        std.Result::Ok(count) => count, std.Result::Err(_) => -1i64
    };
    if n != 3 { return 1; }
    return match (io.printf("%s%d%.1f", "x", 42, 1.5)) {
        std.Result::Ok(_) => 0, std.Result::Err(_) => 2
    };
}
fn main() -> i32 { return show(); }
"""


def freestanding(args):
    directory = args.output / "freestanding"
    directory.mkdir()
    (directory / "main.cyt").write_bytes(b'import io;\nfn main() { io.printf("x"); }\n')
    cmd = [args.compiler, "--freestanding", "main.cyt"]
    result = subprocess.run(cmd, cwd=directory, capture_output=True, timeout=30)
    expected = (b"error: module file `io.cyt` was not found\n --> main.cyt:1:8\n"
                b"  |\n1 | import io;\n  |        ^^\n\n")
    if (result.returncode, result.stdout, result.stderr) != (1, b"", expected):
        raise AssertionError(result)
    print("PASS freestanding: no bundled io", flush=True)


def verify(args):
    counts = Counter()
    freestanding(args)
    header = ("--emit-header", "exports.h")
    control = generate(args, "control", CONTROL, flags=header)
    public = (control / "exports.h").read_bytes()
    if b"show(" not in public:
        raise AssertionError(public)
    cases = [
        ("error-only", ERROR_ONLY, {}, b"", b""),
        ("legacy", LEGACY, {}, b"a\0b-128\n", b"true"),
        ("local", LOCAL, {"io.cyt": MODULE}, b"", b""),
        ("formatted", FORMATTED, {}, b"x421.5", b""),
    ]
    for name, source, files, stdout, stderr in cases:
        directory = generate(args, name, source, files=files, flags=header)
        actual = (directory / "exports.h").read_bytes()
        if actual != public:
            raise AssertionError((name, "export header differs from control", public, actual))
        if name != "formatted" and b"cytlus_io_fmt_" in (directory / "generated.c").read_bytes():
            raise AssertionError((name, "unexpected formatting runtime"))
        for config in args.configs:
            check(build(directory, config), stdout, stderr=stderr)
            counts[config] += 1
        print(f"PASS {name} header and {len(args.configs)} runs", flush=True)
    return counts


if __name__ == "__main__":
    args = options(__doc__).parse_args()
    start = time.monotonic()
    prepare(args)
    verify(args)
    print(f"Elapsed {time.monotonic() - start:.2f}s")
