#!/usr/bin/env python3
"""Task 2.1: compare decomposed finite inputs with the independent oracle."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
from float_reference import iter_cases

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "tests/io_print/test_runtime_float_digits.c"
STRICT = ["-Wall", "-Wextra", "-Wpedantic", "-Wunused", "-Werror"]


def verify(args, directory):
    runtime = args.runtime.read_text(encoding="utf-8")
    begin = "/* cytlus-io:begin float_digits */"
    end = "/* cytlus-io:end float_digits */"
    section = runtime.split(begin)[1].split(end)[0] if begin in runtime else ""
    (directory / "float_digits.h").write_text(section, encoding="ascii")
    exe = directory / ("driver.exe" if os.name == "nt" else "driver")
    compiler = shutil.which(args.compiler) or args.compiler
    command = [compiler, "-std=" + args.std, "-" + args.opt, *STRICT,
               "-I" + str(directory), str(SOURCE), "-o", str(exe)]
    print(subprocess.list2cmdline(command), flush=True)
    subprocess.run(command, check=True, timeout=180)
    cases = [case for width in (32, 64) for case in iter_cases(width, args.random_count)
             if case["kind"] == "finite"]
    payload = "".join(f'{c["sign"]} {c["significand"]} {c["binary_exponent"]} {int(c["lower_narrow"])}\n'
                      for c in cases).encode("ascii")
    expected = b"".join(c["expected"].encode("ascii") + b"\n" for c in cases)
    for status in (0, 2, 3):
        result = subprocess.run([str(exe), str(status)], input=payload, capture_output=True, timeout=120)
        # The Windows text stdout translates the driver's separators to CRLF.
        actual = result.stdout.replace(b"\r\n", b"\n")
        if result.returncode or result.stderr or actual != expected:
            lines = actual.splitlines()
            mismatch = next((i for i, c in enumerate(cases)
                             if i >= len(lines) or lines[i] != c["expected"].encode()), None)
            detail = cases[mismatch] if mismatch is not None else "no mismatched line"
            raise RuntimeError(f"exit={result.returncode} status={status} lines={len(lines)} expected={len(cases)} first={detail!r} stderr={result.stderr!r}")
        print(f"PASS {len(cases)} finite inputs, one write per input, alternating streams, propagated status={status}", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime", type=Path, default=ROOT / "src/codegen/io_runtime.c")
    parser.add_argument("--compiler", default="gcc")
    parser.add_argument("--std", default="c99")
    parser.add_argument("--opt", default="O2")
    parser.add_argument("--random-count", type=int, default=10000)
    args = parser.parse_args()
    if os.name == "nt":
        os.environ["PATH"] = "C:/msys64/ucrt64/bin" + os.pathsep + os.environ["PATH"]
    temp_root = Path.home() / "AI-Temp/work/io-print-float-digits21"
    temp_root.mkdir(parents=True, exist_ok=True)
    try:
        with tempfile.TemporaryDirectory(dir=temp_root) as tmp:
            verify(args, Path(tmp))
    finally:
        if not any(temp_root.iterdir()):
            temp_root.rmdir()


if __name__ == "__main__":
    main()
