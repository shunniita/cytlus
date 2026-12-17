"""Compare the isolated printf float section with the decimal oracle."""

from itertools import product
import os
from pathlib import Path
import subprocess
import tempfile

import float_reference as ref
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


def verify(directory):
    sections = ("float",)
    (directory / "format.h").write_text(sink_header(sections), encoding="utf-8")
    defines = [f"-DCYTLUS_IO_FORMAT_{name.upper()}" for name in sections]
    exe = directory / ("format.exe" if os.name == "nt" else "format")
    checks = [*ratio_checks(), *digit_checks()]
    data = "".join(line + "\n" for line, _ in checks).encode("ascii")
    for cc, std, opt in product(("gcc", "clang"), ("c99", "c11", "c17", "c23"), ("O0", "O2")):
        cmd = [cc, f"-std={std}", f"-{opt}", *STRICT, *defines, "-I", directory, DRIVER, "-o", exe]
        print(subprocess.list2cmdline(cmd), flush=True)
        subprocess.run(cmd, cwd=directory, check=True, timeout=60)
        result = subprocess.run([exe], input=data, cwd=directory, stdout=subprocess.PIPE,
                                check=True, timeout=90)
        for (line, expected), actual in zip(checks, result.stdout.splitlines(), strict=True):
            if actual != expected.encode("ascii"):
                raise AssertionError((line, expected, actual))
        print(f"PASS {cc} {std} {opt}: {len(checks)} cases", flush=True)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="io-printf-float-", dir=DRIVER.parents[2] / "target") as tmp:
        verify(Path(tmp))
