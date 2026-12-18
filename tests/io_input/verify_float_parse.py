"""Observe a standalone fixed mock C driver; no oracle or production conversion."""
import argparse
from pathlib import Path
import subprocess

HERE = Path(__file__).resolve().parent
CASES = (
    (b"1", 0, 1, 0, "3f800000", "3ff0000000000000"),
    (b"x1y", 1, 1, 0, "3f800000", "3ff0000000000000"),
    (b"\xff1\x00", 1, 1, 0, "3f800000", "3ff0000000000000"),
    (b"\r\n\x1a1\xff", 3, 1, 0, "3f800000", "3ff0000000000000"),
    (b"", 0, 0, 1, "-", "-"),
    (b"garbage", 3, 0, 1, "-", "-"),
    (b"1\x00", 0, 2, 1, "-", "-"),
    (b"R", 0, 1, 2, "-", "-"),
    (b"N", 0, 1, 0, "7fc00000", "7ff8000000000000"),
    (b"-0", 0, 2, 0, "80000000", "8000000000000000"),
    (b"1" * 12000, 0, 12000, 1, "-", "-"),
)


def observe(executable, kind, raw, offset, length):
    """Keep process outcome separate from conversion status and bits."""
    result = subprocess.run(
        [str(executable), kind, str(len(raw)), str(offset), str(length)],
        input=raw, capture_output=True, timeout=15,
    )
    if result.returncode != 0 or result.stderr:
        raise AssertionError(f"process exit={result.returncode} stderr={result.stderr!r}")
    fields = result.stdout.decode("ascii").split()
    if len(fields) != 5 or result.stdout != (" ".join(fields) + "\n").encode():
        raise AssertionError(f"missing or extra result: {result.stdout!r}")
    status, bits, intact, guards, output = fields
    if status not in ("0", "1", "2") or (intact, guards, output) != ("1", "1", "1"):
        raise AssertionError(f"status/integrity: {fields}")
    width = 8 if kind == "f32" else 16
    if status == "0":
        if len(bits) != width or any(c not in "0123456789abcdef" for c in bits):
            raise AssertionError(f"invalid result bits: {bits}")
    elif bits != "-":
        raise AssertionError("failure exposed result bits")
    return int(status), bits


def check(executable):
    count = 0
    for kind, column in (("f32", 4), ("f64", 5)):
        for case in CASES:
            raw, offset, length, status = case[:4]
            actual = observe(executable, kind, raw, offset, length)
            assert actual == (status, case[column]), (kind, case, actual)
            count += 1
    return count


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--cc", default="gcc")
    args = parser.parse_args()
    args.work_dir.mkdir(parents=True, exist_ok=True)
    total = 0
    for fault in range(9):
        executable = args.work_dir / f"driver-{fault}.exe"
        command = [args.cc, "-std=c99", "-O2", "-Wall", "-Wextra", "-Werror",
                   f"-DFLOAT_DRIVER_FAULT={fault}", str(HERE / "test_float_parse.c"),
                   "-o", str(executable)]
        subprocess.run(command, check=True)
        try:
            count = check(executable)
        except AssertionError as error:
            if fault == 0:
                raise
            print(f"negative-control {fault}: detected {error}")
        else:
            if fault:
                raise AssertionError(f"negative-control {fault} escaped")
            total = count
    print(f"PASS fixed mock observations={total}; negative controls=8")


if __name__ == "__main__":
    main()
