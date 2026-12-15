"""Check public io failures, cleanup order and output surviving a trap on Windows and WSL."""

import argparse
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
from verify_bytes import PRELUDE, drivers, runtime

ROOT = Path.home() / "AI-Temp" / "work" / "io-print-7-3"
MESSAGE = b"before-trap-no-newline"

PROBE = """
fn probe{suffix}(mode: i32) -> std.Result<Unit, io.Error> {{
    defer record(1);
    errdefer record(2);
    defer record(3);
    errdefer record(4);
    if mode == 0 {{
        io.{prefix}println_with("body", io.Newline::Lf())?;
    }} else if mode == 1 {{
        io.{prefix}print("body")?;
    }} else if mode == 2 {{
        let bad: [u8; 2] = [65, 255];
        io.{prefix}println_bytes(&bad, io.Newline::Lf())?;
    }} else {{
        io.{prefix}flush()?;
    }}
    record(5);
    return std.Result::<Unit, io.Error>::Ok(());
}}
#[export] fn run{suffix}(mode: i32) -> i32 {{
    return code(probe{suffix}(mode));
}}
"""

INJECT = r"""
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include <io.h>
#include <fcntl.h>
#endif

static FILE *selected;
static int fail_write, fail_flush, writes, flushes, wrong_stream;
static int checked_flush(FILE *stream) {
    if (stream != selected) wrong_stream = 1;
    if (++flushes == fail_flush) return EOF;
    return fflush(stream);
}
#ifdef _WIN32
static int checked_write(int fd, const void *data, unsigned int len) {
    if (++writes == fail_write) return -1;
    return _write(fd, data, len);
}
#define _write checked_write
#else
static size_t checked_write(const void *data, size_t size, size_t count, FILE *stream) {
    if (stream != selected) wrong_stream = 1;
    if (++writes == fail_write) return 0;
    return fwrite(data, size, count, stream);
}
#define fwrite checked_write
#endif
#define fflush checked_flush
#include "generated.c"
#undef fflush
#undef fwrite
#undef _write

static char events[16];
static size_t used;
void record(i32 n) {
    if (used >= sizeof events - 1) exit(90);
    events[used++] = (char)('0' + n);
}

int main(int argc, char **argv) {
    static char buffer[4096];
    if (argc != 7) return 91;
    selected = atoi(argv[1]) ? stderr : stdout;
    int mode = atoi(argv[2]);
    fail_write = atoi(argv[3]);
    fail_flush = atoi(argv[4]);
    if (setvbuf(selected, buffer, _IOFBF, sizeof buffer)) return 92;
    if (mode == 3 && fputs("pending", selected) == EOF) return 93;
    int status = selected == stdout ? runOut(mode) : runErr(mode);
    if (wrong_stream || writes != atoi(argv[5]) || flushes != atoi(argv[6])) return 94;
    if (strcmp(events, status ? "4321" : "531")) return 95;
    /* Normal exit would also drain a forgotten flush. On failure let exit
       drain the original pending bytes so any added bytes are observable. */
    if (mode == 3 && !status) _Exit(0);
    return status;
}
"""

TRAP = """
fn before{suffix}(index: i32) -> std.Result<Unit, io.Error> {{
    let values: [i32; 1] = [7];
    io.{prefix}print("before-trap-no-newline")?;
    observe(values[index]);
    return std.Result::<Unit, io.Error>::Ok(());
}}
#[export] fn trap{suffix}(index: i32) -> i32 {{
    return code(before{suffix}(index));
}}
"""

STANDALONE = """
#include <stdio.h>
#include <stdlib.h>
#include "generated.c"
static volatile i32 observed;
void observe(i32 value) { observed = value; }
int main(int argc, char **argv) {
    static char buffer[4096];
    if (argc != 3) return 91;
    int err = atoi(argv[1]);
    int index = atoi(argv[2]);
    if (setvbuf(err ? stderr : stdout, buffer, _IOFBF, sizeof buffer)) return 92;
    int status = err ? trapErr(index) : trapOut(index);
    return status || observed != 7 ? 93 : 0;
}
"""


def generate(directory, compiler, name, external, template, driver):
    directory.mkdir()
    source = PRELUDE + f'extern "C" fn {external}(n: i32);\n'
    for suffix, prefix in (("Out", ""), ("Err", "e")):
        source += template.format(suffix=suffix, prefix=prefix)
    (directory / name).write_bytes(source.encode())
    (directory / "driver.c").write_bytes(driver.encode())
    with (directory / "generated.c").open("wb") as out:
        subprocess.run([compiler, name], cwd=directory, stdout=out, check=True, timeout=120)


def cases(windows):
    # mode, failing write/flush ordinal, expected write/flush counts, status, bytes
    yield "body", (0, 1, 0, 1, int(windows)), 2, b""
    yield "newline", (0, 2, 0, 2, 1 + int(windows)), 2, b"body"
    yield "print-write", (1, 1, 0, 1, int(windows)), 2, b""
    yield "invalid", (2, 0, 0, 0, 0), 1, b""
    yield "print-ok", (1, 0, 0, 1, 1), 0, b"body"
    yield "line-ok", (0, 0, 0, 2, 2), 0, b"body\n"
    # Windows drains stdio before each descriptor write. POSIX flushes after it.
    yield "implicit-first", (0, 0, 1, int(not windows), 1), 3, b"" if windows else b"body"
    yield "implicit-second", (0, 0, 2, 1 if windows else 2, 2), 3, b"body" if windows else b"body\n"
    yield "explicit-ok", (3, 0, 0, 0, 1), 0, b"pending"
    yield "explicit-failure", (3, 0, 1, 0, 1), 3, b"pending"


def check(exe, trap):
    windows = os.name == "nt"
    if trap:
        abnormal = (3, 0xC0000409) if windows else (-signal.SIGABRT,)
        tests = [("in-bounds", (0,), 0, MESSAGE), ("trap", (1,), abnormal, MESSAGE)]
    else:
        tests = list(cases(windows))
    for err in (0, 1):
        for name, args, status, data in tests:
            cmd = [exe, str(err), *map(str, args)]
            proc = subprocess.run(cmd, cwd=Path(exe).parent, capture_output=True, timeout=10)
            streams = (b"", data) if err else (data, b"")
            actual = proc.returncode, proc.stdout, proc.stderr
            codes = status if isinstance(status, tuple) else (status,)
            if proc.returncode not in codes or actual[1:] != streams:
                raise RuntimeError(f"{name} stream={err}: expected {(status, *streams)!r}, got {actual!r}")
    print(f"PASS {'trap' if trap else 'injection'} {2 * len(tests)} cases", flush=True)


def verify(directory, full, trap):
    count = 0
    for platform, exe in drivers(directory, full):
        if platform == "wsl":
            subprocess.run(["wsl", "-e", "python3", "-B", "-c",
                            "import sys, verify_failures; verify_failures.check(sys.argv[1], sys.argv[2]=='1')",
                            exe, str(int(trap))], cwd=Path(__file__).parent, check=True, timeout=120)
        else:
            check(exe, trap)
        count += 1
    if count != (34 if full else 5):
        raise RuntimeError(f"unexpected build count: {count}")


def main():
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
            compiler = runtime.run.build_cytlusc()
            inject, trap = Path(tmp) / "inject", Path(tmp) / "trap"
            generate(inject, compiler, "failures.cyt", "record", PROBE, INJECT)
            generate(trap, compiler, "trap.cyt", "observe", TRAP, STANDALONE)
            verify(inject, args.full, False)
            verify(trap, args.full, True)
    finally:
        if not any(ROOT.iterdir()):
            ROOT.rmdir()


if __name__ == "__main__":
    main()
