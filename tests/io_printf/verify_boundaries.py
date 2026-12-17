"""Run io-printf buffer, stream boundary, fault injection and trap checks."""

from collections import Counter
import os
from pathlib import Path
import shutil
import signal
import sys
import time

from generated import build, check, generate, options, prepare
from verify_codegen import printf_cases, sprintf_cases

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "io_print"))
from verify_bytes import PRELUDE

PROBE = PRELUDE + """
extern "C" fn observe(value: i32);
#[export] fn probe(index: i32) -> i32 {
    let values: [i32; 1] = [7];
    let status = code(io.printf("A%0511d%0512d%0512d%s", 1, 2, 3, "end"));
    if status != 0 { return 10 + status; }
    observe(values[index]);
    return 0;
}
"""
MESSAGE = b"A" + b"1".zfill(511) + b"2".zfill(512) + b"3".zfill(512) + b"end"


def standalone():
    for name, source, expected in printf_cases():
        if name in ("empty", "literal", "integers", "order"):
            yield name, source, expected
    yield from sprintf_cases()
    for size in (511, 512, 513, 1700):
        yield f"chunk-{size}", PRELUDE + f"""
fn main() -> i32 {{ return code(io.printf("%{size}s", "x")); }}
""", b"x".rjust(size)


def faults():
    # Windows flushes before each descriptor write. POSIX flushes after fwrite,
    # so normal process exit can still drain the failed flush's pending bytes.
    windows = int(os.name == "nt")
    yield "success", (0, 0, 0, 4, 4), (0,), MESSAGE
    for n in (1, 2, 4):
        yield f"write-{n}", (0, n, n + windows, n, n - 1 + windows), (12,), MESSAGE[:512 * (n - 1)]
        writes = n - windows
        yield f"flush-{n}", (0, writes + 1, n, writes, n), (13,), MESSAGE[:512 * writes]
    abnormal = (3, 0xC0000409) if windows else (-signal.SIGABRT,)
    yield "trap", (1, 0, 0, 4, 4), abnormal, MESSAGE


def verify(args):
    counts = Counter()
    programs = [(generate(args, name, source), expected) for name, source, expected in standalone()]
    directory = generate(args, "faults", PROBE)
    shutil.copyfile(HERE / "test_generated_failures.c", directory / "driver.c")
    tests = list(faults())
    for config in args.configs:
        for case, expected in programs:
            check(build(case, config), expected)
            counts[config] += 1
        exe = build(directory, config, "driver.c")
        for name, parameters, codes, expected in tests:
            print(exe.name, name, parameters, flush=True)
            check(exe, expected, args=parameters, codes=codes)
            counts[config] += 1
        print(f"PASS {exe.name} {len(programs)} standalone, {len(tests)} driver cases", flush=True)
    return counts


if __name__ == "__main__":
    args = options(__doc__).parse_args()
    start = time.monotonic()
    prepare(args)
    verify(args)
    print(f"Elapsed {time.monotonic() - start:.2f}s")
