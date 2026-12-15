"""Check public cytlusc output on Windows and WSL. Run with Windows Python."""

import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
import verify_runtime as runtime
from utf8_fixtures import ALL_CASES, verify_fixtures

ROOT = Path.home() / "AI-Temp" / "work" / "io-print-7-1"
PRELUDE = """import io;
import std;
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
"""
DRIVER = """#include <stdlib.h>
#include "generated.c"
int main(int argc, char **argv) {
    if (argc != 2) return 91;
    switch (atoi(argv[1])) {
%s
    default: return 92;
    }
}
"""


def values():
    for bits in (8, 16, 32, 64):
        limit = 1 << (bits - 1)
        for ty, low, high in ((f"i{bits}", -limit, limit - 1), (f"u{bits}", 0, 2 * limit - 1)):
            for name, num in (("min", low), ("max", high), ("zero", 0)):
                yield f"{ty}-{name}", f"let v: {ty} = {num};", "v", str(num).encode()
    for literal in ("42", "true", "false"):
        yield literal, "", literal, literal.encode()
    yield "japanese", "", '"日本語"', "日本語".encode()
    yield "nul", "", r'"a\0b"', b"a\0b"
    yield "empty", "", '""', b""


def sequence(*calls):
    return " ".join(f"if code({call}) != 0 {{ return 4; }}" for call in calls) + " return 0;"


def text_cases(p, native):
    for name, setup, expr, expected in values():
        yield name, f"{setup} return code({p}({expr}));", expected
    yield "blank", f"return code({p}ln());", native
    for kind, nl in (("Lf", b"\n"), ("CrLf", b"\r\n"), ("Native", native)):
        line = f"io.Newline::{kind}()"
        yield kind, f"return code({p}ln_with({line}));", nl
        yield kind + "-body", f'return code({p}ln_with("a\\nb", {line}));', b"a\nb" + nl
        yield kind + "-double", f'return code({p}ln_with("x\\n", {line}));', b"x\n" + nl
        fixed = f"{p}ln_with({line})"
        yield kind + "-default", sequence(fixed, f"{p}ln()"), nl + native
        yield kind + "-native", sequence(fixed, f"{p}ln_with(io.Newline::Native())"), nl + native
    yield "default-body", f'return code({p}ln("a\\nb"));', b"a\nb" + native
    yield "raw-lf", f'return code({p}("a\\nb"));', b"a\nb"
    yield "concat", sequence(f'{p}("x")', f"{p}(42)", f"{p}(false)"), b"x42false"
    marker = "nextErr" if p == "io.eprint" else "nextOut"
    yield "once", f"""let mut n = 0;
        let status = code({p}({marker}(&mut n)));
        if n != 1 {{ return 5; }}
        return status;""", b"before1"


def byte_modes(native):
    for p in ("io.print", "io.eprint"):
        yield p + "_bytes(&data)", None
        for kind, nl in (("Lf", b"\n"), ("CrLf", b"\r\n"), ("Native", native)):
            yield f"{p}ln_bytes(&data, io.Newline::{kind}())", nl


def expected(native):
    for p in ("io.print", "io.eprint"):
        for name, _, data in text_cases(p, native):
            yield f"{p}-{name}", 0, data
    for fixture in ALL_CASES:
        for call, nl in byte_modes(native):
            data = fixture.expected_stdout_no_nl if nl is None else fixture.expected_with_newline(nl)
            yield f"{call}-{fixture.id}", int(not fixture.valid), data


def exports(source):
    for name, p in (("nextOut", "io.print"), ("nextErr", "io.eprint")):
        source.append(f"""fn {name}(n: &mut i32) -> i32 {{
            n = n + 1;
            if code({p}("before")) != 0 {{ return -1; }}
            return n;
        }}""")
        for index, (_, body, _) in enumerate(text_cases(p, b"\n")):
            source.append(f"#[export] fn {name}{index}() -> i32 {{ {body} }}")
            yield f"{name}{index}()"
    source.append("fn emitBytes(data: &[u8], mode: i32) -> i32 {")
    modes = list(byte_modes(b"\n"))
    for mode, (call, _) in enumerate(modes):
        source.append(f"if mode == {mode} {{ return code({call}); }}")
    source.append("return 90; }")
    for index, fixture in enumerate(ALL_CASES):
        # The empty fixture uses a zero-length slice with an invalid byte outside it.
        buf = fixture.buffer or b"\xff"
        source.append(f"""#[export] fn fixture{index}(mode: i32) -> i32 {{
            let buf: [u8; {len(buf)}] = [{", ".join(map(str, buf))}];
            return emitBytes(&buf[{fixture.start}..{fixture.end}], mode);
        }}""")
        for mode in range(len(modes)):
            yield f"fixture{index}({mode})"


def generate(directory):
    compiler = runtime.run.build_cytlusc()
    source = [PRELUDE]
    dispatch = [f"case {i}: return {call};" for i, call in enumerate(exports(source))]
    (directory / "bytes.cyt").write_bytes("\n".join(source).encode())
    (directory / "driver.c").write_bytes((DRIVER % "\n".join(dispatch)).encode())
    with (directory / "generated.c").open("wb") as out:
        subprocess.run([compiler, "bytes.cyt"], cwd=directory, stdout=out, check=True, timeout=120)


def check(exe):
    native = b"\r\n" if os.name == "nt" else b"\n"
    count = 0
    for index, (name, status, data) in enumerate(expected(native)):
        proc = subprocess.run([exe, str(index)], capture_output=True, timeout=10)
        streams = (b"", data) if name.startswith("io.e") else (data, b"")
        actual = proc.returncode, proc.stdout, proc.stderr
        if actual != (status, *streams):
            raise RuntimeError(f"{name}: expected {(status, *streams)!r}, got {actual!r}")
        count += 1
    if count != 756:
        raise RuntimeError(f"expected 756 cases, got {count}")
    print(f"PASS {count} cases", flush=True)


def drivers(directory, full):
    for platform, cmd, env, mock, exe in runtime.builds(directory):
        quick = ("-std=c11" in cmd and "-O0" in cmd) or "/Od" in cmd
        if mock or not (full or quick):
            continue
        build = ["driver.c" if Path(arg).name == runtime.SOURCE.name else arg for arg in cmd]
        if platform == "wsl":
            build = ["wsl", "-e", "env", "TMPDIR=" + exe.rsplit("/", 1)[0], *build]
        print(subprocess.list2cmdline(build), flush=True)
        subprocess.run(build, cwd=directory, env=env, check=True, timeout=180)
        yield platform, exe


def verify(directory, full):
    errors = verify_fixtures()
    if errors or len(ALL_CASES) != 82 or sum(c.valid for c in ALL_CASES) != 20:
        raise RuntimeError(f"expected 20 valid and 62 invalid fixtures: {errors}")
    generate(directory)
    builds = 0
    for platform, exe in drivers(directory, full):
        if platform == "wsl":
            # Capture inside Linux to avoid one WSL startup per test.
            subprocess.run(["wsl", "-e", "python3", "-B", "-c",
                            "import sys, verify_bytes; verify_bytes.check(sys.argv[1])", exe],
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
