"""Check io.Print implementations through public cytlusc on Windows and WSL. Run with Windows Python."""

import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
import verify_bytes

ROOT = Path.home() / "AI-Temp" / "work" / "io-print-7-2"
PRELUDE = """import std;
import io;
extern "C" fn hit();
extern "C" fn hits() -> i32;
fn code(r: std.Result<Unit, io.Error>) -> i32 {
    return match (r) {
        std.Result::Ok(_) => 0,
        std.Result::Err(e) => match (e) {
            io.Error::InvalidUtf8() => 1,
            io.Error::Write() => 2,
            io.Error::Flush() => 3,
        },
    };
}
struct Point { x: i32, y: i32 }
enum Color { Red, Blue }
#[move]
struct Item { n: i32 }
impl io.Print for Point {
    fn write(p: &Self, dest: io.Stream) -> std.Result<Unit, io.Error> {
        hit();
        io.write_str("P(", dest)?;
        io.Print::<i32>::write(&p.x, dest)?;
        io.write_str(",", dest)?;
        io.Print::<i32>::write(&p.y, dest)?;
        return io.write_str(")", dest);
    }
}
impl io.Print for Color {
    fn write(c: &Self, dest: io.Stream) -> std.Result<Unit, io.Error> {
        hit();
        return match (c) {
            Color::Red() => io.write_str("red", dest),
            Color::Blue() => io.write_str("blue", dest),
        };
    }
}
impl io.Print for Item {
    fn write(item: &Self, dest: io.Stream) -> std.Result<Unit, io.Error> {
        hit();
        if item.n < 0 { return std.Result::<Unit, io.Error>::Err(io.Error::Write()); }
        io.write_str("I", dest)?;
        return io.Print::<i32>::write(&item.n, dest);
    }
}
fn consume(item: Item) -> i32 {
    return item.n;
}
fn emit_both<T: io.Print>(x: &T) -> std.Result<Unit, io.Error> {
    io.print_ref(&x)?;
    io.eprint_ref(&x)?;
    io.println_ref(&x, io.Newline::Lf())?;
    return io.eprintln_ref(&x, io.Newline::CrLf());
}
"""
# The driver owns the call counter so the count survives any Cytlus-side failure path.
DRIVER = """#include <stdint.h>
#include <stdlib.h>
static int32_t hit_count;
void hit(void) { hit_count++; }
int32_t hits(void) { return hit_count; }
#include "generated.c"
int main(int argc, char **argv) {
    if (argc != 2) return 91;
    switch (atoi(argv[1])) {
%s
    default: return 92;
    }
}
"""
BUILTINS = [(f"{s}{bits}", f"{'-' if s == 'i' else ''}{bits}") for s in "iu" for bits in (8, 16, 32, 64)]
BUILTINS += [("bool", "true"), ("str", '"text"')]
USER = [("Point", "Point { x: 1, y: -2 }", b"P(1,-2)"), ("Color", "Color::Blue()", b"blue")]
VALUE_OPS = ["print({v})", "println({v})", "println_with({v}, io.Newline::CrLf())"]
REF_OPS = ["print_ref(&{v})", "println_ref(&{v}, io.Newline::Lf())"]


def suffix(op, native):
    if "CrLf" in op:
        return b"\r\n"
    if "Lf" in op:
        return b"\n"
    return native if op.startswith("println") else b""


def both(out, err=None):
    return out, out if err is None else err


def cases(native):
    """Yield (name, body, stdout, stderr); every body returns 0 only when its checks pass."""
    for ty, literal in BUILTINS:
        text = literal.strip('"').encode()
        body = f"let v: {ty} = {literal}; return code(emit_both::<{ty}>(&v));"
        yield f"generic-{ty}", body, *both(text + text + b"\n", text + text + b"\r\n")
    for ty, literal, text in USER:
        body = f"""let v = {literal};
            let status = code(emit_both::<{ty}>(&v));
            if hits() != 4 {{ return 10 + hits(); }}
            return status;"""
        yield f"generic-{ty}", body, *both(text + text + b"\n", text + text + b"\r\n")
        for op in VALUE_OPS + REF_OPS:
            for p, stream in (("io.", 0), ("io.e", 1)):
                body = f"""let v = {literal};
                    let status = code({p}{op.format(v="v")});
                    if hits() != 1 {{ return 10 + hits(); }}
                    return status;"""
                data = text + suffix(op, native)
                out = (data, b"") if stream == 0 else (b"", data)
                yield f"{ty}-{p}{op.split('(')[0]}", body, *out
    yield "move-success", """let item = Item { n: 3 };
        if code(io.print_ref(&item)) != 0 { return 1; }
        if code(io.println_ref(&item, io.Newline::Lf())) != 0 { return 1; }
        if code(io.eprint_ref(&item)) != 0 { return 1; }
        if code(io.eprintln_ref(&item, io.Newline::CrLf())) != 0 { return 1; }
        if code(io.print_ref(&item)) != 0 { return 1; }
        if hits() != 5 { return 10 + hits(); }
        if item.n != 3 { return 20; }
        return consume(item) - 3;""", b"I3I3\nI3", b"I3I3\r\n"
    for op in REF_OPS + ["println_ref(&{v}, io.Newline::Native())"]:
        for p in ("io.", "io.e"):
            call = p + op.format(v="item")
            yield f"move-failure-{call}", f"""let item = Item {{ n: -1 }};
                if code({call}) != 2 {{ return 1; }}
                if hits() != 1 {{ return 10 + hits(); }}
                if code({call}) != 2 {{ return 1; }}
                if hits() != 2 {{ return 10 + hits(); }}
                if item.n != -1 {{ return 20; }}
                return consume(item) + 1;""", b"", b""


def generate(directory):
    compiler = verify_bytes.runtime.run.build_cytlusc()
    source = [PRELUDE]
    dispatch = []
    for index, (_, body, _, _) in enumerate(cases(b"\n")):
        source.append(f"#[export] fn case{index}() -> i32 {{ {body} }}")
        dispatch.append(f"case {index}: return case{index}();")
    (directory / "traits.cyt").write_bytes("\n".join(source).encode())
    (directory / "driver.c").write_bytes((DRIVER % "\n".join(dispatch)).encode())
    with (directory / "generated.c").open("wb") as out:
        subprocess.run([compiler, "traits.cyt"], cwd=directory, stdout=out, check=True, timeout=120)


def check(exe):
    native = b"\r\n" if os.name == "nt" else b"\n"
    count = 0
    for index, (name, _, out, err) in enumerate(cases(native)):
        proc = subprocess.run([exe, str(index)], capture_output=True, timeout=10)
        actual = proc.returncode, proc.stdout, proc.stderr
        if actual != (0, out, err):
            raise RuntimeError(f"{name}: expected {(0, out, err)!r}, got {actual!r}")
        count += 1
    if count != 39:
        raise RuntimeError(f"expected 39 cases, got {count}")
    print(f"PASS {count} cases", flush=True)


def verify(directory, full):
    generate(directory)
    builds = 0
    for platform, exe in verify_bytes.drivers(directory, full):
        if platform == "wsl":
            subprocess.run(["wsl", "-e", "python3", "-B", "-c",
                            "import sys, verify_traits; verify_traits.check(sys.argv[1])", exe],
                           cwd=Path(__file__).parent, check=True, timeout=300)
        else:
            check(exe)
        builds += 1
    if builds != (34 if full else 5):
        raise RuntimeError(f"unexpected build count: {builds}")
    print(f"PASS {builds} builds")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--quick", action="store_true", help="C11 without optimization (default)")
    mode.add_argument("--full", action="store_true", help="all 34 configurations")
    args = parser.parse_args()
    ROOT.mkdir(parents=True, exist_ok=True)
    try:
        with tempfile.TemporaryDirectory(dir=ROOT) as tmp:
            for key in ("TEMP", "TMP", "TMPDIR"):
                os.environ[key] = tmp
            tempfile.tempdir = tmp
            verify(Path(tmp), args.full)
    finally:
        if not any(ROOT.iterdir()):
            ROOT.rmdir()
