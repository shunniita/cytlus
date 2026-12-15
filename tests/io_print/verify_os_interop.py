"""Check SIGPIPE on Linux and Windows CRT faults around external C output via public cytlusc."""

import argparse
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
from verify_bytes import PRELUDE, drivers, runtime

ROOT = Path.home() / "AI-Temp" / "work" / "io-print-7-4"
SOURCE = PRELUDE + r"""
#[export] fn runOut() -> i32 { return code(io.print("a\nb")); }
#[export] fn runErr() -> i32 { return code(io.eprint("a\nb")); }
"""
BODY = b"a\nb"

DRIVER = r"""
#ifndef _WIN32
#define _POSIX_C_SOURCE 200809L
#endif
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include <limits.h>
#include <io.h>
#include <fcntl.h>

/* Wrappers forward to the real CRT so the stream's mode stays observable. */
static char trace[16];
static size_t used;
static int fault, copy_fd = -1, writes, wrong_fd;
static void note(char call) {
    if (used < sizeof trace - 1) trace[used++] = call;
}
static int inj_fflush(FILE *stream) {
    note('F');
    return fault == 1 ? EOF : fflush(stream);
}
static int inj_fileno(FILE *stream) {
    note('I');
    return fault == 2 ? -1 : _fileno(stream);
}
static int inj_dup(int fd) {
    note('D');
    copy_fd = fault == 3 ? -1 : _dup(fd);
    return copy_fd;
}
static int inj_setmode(int fd, int mode) {
    note('M');
    if (fd != copy_fd) wrong_fd = 1;
    return fault == 4 ? -1 : _setmode(fd, mode);
}
static int inj_write(int fd, const void *data, unsigned int len) {
    note('W');
    if (fd != copy_fd) wrong_fd = 1;
    if (fault == 5) return 0;
    if (fault == 6 || fault == 9) return -1;
    if (fault == 7 && writes++ == 0 && len > 2) len = 2;
    return _write(fd, data, len);
}
static int inj_close(int fd) {
    note('C');
    if (fd != copy_fd) wrong_fd = 1;
    int result = _close(fd);
    return fault == 8 || fault == 9 ? -1 : result;
}
#define fflush inj_fflush
#define _fileno inj_fileno
#define _dup inj_dup
#define _setmode inj_setmode
#define _write inj_write
#define _close inj_close
#include "generated.c"
#undef fflush
#undef _fileno
#undef _dup
#undef _setmode
#undef _write
#undef _close

int main(int argc, char **argv) {
    if (argc != 5) return 91;
    int err = atoi(argv[1]);
    FILE *selected = err ? stderr : stdout;
    int mode = atoi(argv[2]) ? _O_BINARY : _O_TEXT;
    fault = atoi(argv[3]);
    if (_setmode(_fileno(selected), mode) == -1 || fprintf(selected, "pre\n") < 0) return 92;
    int status = err ? runErr() : runOut();
    if (fprintf(selected, "post\n") < 0 || fflush(selected) != 0) return 93;
    if (_setmode(_fileno(selected), mode) != mode) return 94;
    if (wrong_fd || strcmp(trace, argv[4]) != 0) return 95;
    return status;
}
#else
#include <signal.h>
#include "generated.c"

int main(int argc, char **argv) {
    struct sigaction before, after;
    if (argc != 2 || sigaction(SIGPIPE, NULL, &before) != 0) return 91;
    int status = atoi(argv[1]) ? runErr() : runOut();
    if (sigaction(SIGPIPE, NULL, &after) != 0 || before.sa_handler != after.sa_handler) return 94;
    return status;
}
#endif
"""

# name, fault id, expected CRT calls, status, Cytlus bytes between pre and post
WINDOWS_CASES = (
    ("ok", 0, "FIDMWC", 0, BODY),
    ("short-write", 7, "FIDMWWC", 0, BODY),
    ("flush", 1, "F", 3, b""),
    ("fileno", 2, "FI", 2, b""),
    ("dup", 3, "FID", 2, b""),
    ("setmode", 4, "FIDMC", 2, b""),
    ("write-zero", 5, "FIDMWC", 2, b""),
    ("write-negative", 6, "FIDMWC", 2, b""),
    ("close", 8, "FIDMWC", 2, BODY),
    ("write-and-close", 9, "FIDMWC", 2, b""),
)


def check_windows(exe):
    count = 0
    for err in (0, 1):
        for binary in (0, 1):
            nl = b"\n" if binary else b"\r\n"
            for name, fault, calls, status, body in WINDOWS_CASES:
                proc = subprocess.run([exe, str(err), str(binary), str(fault), calls],
                                      capture_output=True, timeout=10)
                data = b"pre" + nl + body + b"post" + nl
                wanted = (status, *((b"", data) if err else (data, b"")))
                actual = proc.returncode, proc.stdout, proc.stderr
                if actual != wanted:
                    raise RuntimeError(f"{name} stream={err} binary={binary}: expected {wanted!r}, got {actual!r}")
                count += 1
    print(f"PASS windows {count} cases", flush=True)


def check_linux(exe):
    # A full stdout buffer fails at fflush; unbuffered stderr fails at fwrite.
    ignored = (3, 2)
    for err in (0, 1):
        for handler in (signal.SIG_DFL, signal.SIG_IGN):
            read, write = os.pipe()
            os.close(read)
            null = subprocess.DEVNULL
            try:
                proc = subprocess.run([exe, str(err)], stdin=null,
                                      stdout=null if err else write, stderr=write if err else null,
                                      preexec_fn=lambda: signal.signal(signal.SIGPIPE, handler), timeout=10)
            finally:
                os.close(write)
            wanted = -signal.SIGPIPE if handler == signal.SIG_DFL else ignored[err]
            label = f"stream={err} {'SIG_DFL' if handler == signal.SIG_DFL else 'SIG_IGN'}"
            print(f"  {label}: returncode={proc.returncode}", flush=True)
            if proc.returncode != wanted:
                raise RuntimeError(f"{label}: expected {wanted}, got {proc.returncode}")
    print("PASS linux 4 cases", flush=True)


def verify(directory, full):
    compiler = runtime.run.build_cytlusc()
    (directory / "interop.cyt").write_bytes(SOURCE.encode())
    (directory / "driver.c").write_bytes(DRIVER.encode())
    with (directory / "generated.c").open("wb") as out:
        subprocess.run([compiler, "interop.cyt"], cwd=directory, stdout=out, check=True, timeout=120)
    count = 0
    for platform, exe in drivers(directory, full):
        if platform == "wsl":
            subprocess.run(["wsl", "-e", "python3", "-B", "-c",
                            "import sys, verify_os_interop; verify_os_interop.check_linux(sys.argv[1])", exe],
                           cwd=Path(__file__).parent, check=True, timeout=120)
        else:
            check_windows(exe)
        count += 1
    if count != (34 if full else 5):
        raise RuntimeError(f"unexpected build count: {count}")
    print(f"PASS {count} builds")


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
            verify(Path(tmp), args.full)
    finally:
        if not any(ROOT.iterdir()):
            ROOT.rmdir()


if __name__ == "__main__":
    main()
