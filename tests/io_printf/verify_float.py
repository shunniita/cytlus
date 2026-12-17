"""Compare the isolated printf float section with the decimal oracle."""

from itertools import product
import argparse
import json
import os
import sys
from pathlib import Path
import subprocess
import tempfile

import float_reference as ref
from verify_int_text import FLAGS
from verify_sink import STRICT, sink_header

DRIVER = Path(__file__).with_name("test_runtime_float.c").resolve()


def ratio_checks():
    for width in ref.FORMATS:
        for row in ref.iter_values(width):
            special = {"infinity": 1, "nan": 2}.get(row["kind"], 0)
            sign = 0 if special == 2 else row["sign"]
            first = 0
            if row["kind"] == "finite":
                first = ref.Decimal.from_float(ref.bits_to_float(row["bits"], width)).as_tuple().digits[0]
            yield (f'N {width} {row["bits_hex"]}',
                   f'{sign} {special} {row["decimal_exponent"] or 0} {first}')


def digit_checks():
    for width in ref.FORMATS:
        for row in ref.iter_values(width):
            if row["kind"] not in ("finite", "zero"):
                continue
            value = ref.Decimal.from_float(abs(ref.bits_to_float(row["bits"], width)))
            for conversion, precision in product("feg", (0, 1, 2, 3, 6, 24, 4095)):
                limit = {"f": value.adjusted() + 1 + precision, "e": precision + 1,
                         "g": max(precision, 1)}[conversion]
                result = ref.rounded_decimal(value, conversion, precision)
                digits = "".join(map(str, result.as_tuple().digits)).rstrip("0")
                yield (f'D {width} {row["bits_hex"]} {limit}',
                       f'{result.adjusted() if result else 0} {digits or "-"}')


def format_checks(directory):
    values = directory / "values.jsonl"
    with values.open("wb") as stream:
        subprocess.run([sys.executable, "-B", DRIVER.with_name("float_reference.py"), "values"],
                       stdout=stream, check=True)
    args = [sys.executable, "-B", DRIVER.with_name("int_text_reference.py"), "--float-values", values]
    result = subprocess.run(args, stdout=subprocess.PIPE, check=True)
    rows = (json.loads(line) for line in result.stdout.splitlines())
    floats = (row for row in rows if row["type"] in ("f32", "f64"))
    cases = (case for width in ref.FORMATS for case in ref.iter_cases(width))
    count = 0
    for case, row in zip(cases, floats, strict=True):
        width = case["width"]
        if (row["type"], row["bits_hex"], row["format"], bytes.fromhex(row["expected_hex"])) != (
                f"f{width}", case["bits_hex"], case["format"], case["expected"].encode("ascii")):
            raise AssertionError((case, row))
        bits = sum(FLAGS[f] for f in case["flags"])
        precision = -1 if case["precision"] is None else case["precision"]
        yield (f'F {width} {case["bits_hex"]} {bits} {case["field_width"]} {precision} {case["conversion"]}',
               case["expected"])
        count += 1
    if count != 14784:
        raise AssertionError(f"incomplete float matrix: {count}")


def verify(directory, locale):
    sections = ("core", "put", "pad", "float")
    (directory / "format.h").write_text(sink_header(sections), encoding="utf-8")
    defines = [f"-DCYTLUS_IO_FORMAT_{name.upper()}" for name in sections]
    exe = directory / ("format.exe" if os.name == "nt" else "format")
    checks = [*ratio_checks(), *digit_checks(), *format_checks(directory)]
    data = "".join(line + "\n" for line, _ in checks).encode("ascii")
    for cc, std, opt in product(("gcc", "clang"), ("c99", "c11", "c17", "c23"), ("O0", "O2")):
        cmd = [cc, f"-std={std}", f"-{opt}", *STRICT, *defines, "-I", directory, DRIVER, "-o", exe]
        print(subprocess.list2cmdline(cmd), flush=True)
        subprocess.run(cmd, cwd=directory, check=True, timeout=60)
        program = [exe, locale] if locale else [exe]
        result = subprocess.run(program, input=data, cwd=directory, stdout=subprocess.PIPE,
                                check=True, timeout=90)
        for (line, expected), actual in zip(checks, result.stdout.splitlines(), strict=True):
            if actual != expected.encode("ascii"):
                raise AssertionError((line, expected, actual))
        print(f"PASS {cc} {std} {opt}: {len(checks)} cases", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--locale", help="require a comma decimal point, e.g. de-DE on Windows")
    args = parser.parse_args()
    target = DRIVER.parents[2] / "target"
    target.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="io-printf-float-", dir=target) as tmp:
        verify(Path(tmp), args.locale)
