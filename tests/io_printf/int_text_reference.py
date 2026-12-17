#!/usr/bin/env python3
"""Emit io-printf cases as JSON Lines, with counts and seeds on stderr.

Use --check-python and/or --check-glibc to check integers and strings instead.
With --float-values FILE, append cases using float_reference.py's 'values'
JSONL and default formats if FILE exists. Float bits are hexadecimal.
"""
from __future__ import annotations

import argparse
from collections import Counter
from dataclasses import dataclass
from itertools import combinations, product
import json
from pathlib import Path
import subprocess
import sys
import tempfile


FLAGS = {"d": "-+ 0", "i": "-+ 0", "u": "-0", "x": "-#0", "X": "-#0", "o": "-#0", "s": "-"}
# A literal 0 is a flag (invalid for %s), so zero width is spelled by omission.
WIDTHS = (0, 1, 2, 3, 5, 8, 24)
PRECISIONS = ("", ".", ".0", ".1", ".2", ".3", ".4", ".5", ".6", ".7", ".8", ".24")


def digits(value: int, conversion: str) -> str:
    value = abs(value)
    base = {"o": 8, "x": 16, "X": 16}.get(conversion, 10)
    alphabet = "0123456789ABCDEF" if conversion == "X" else "0123456789abcdef"
    result = ""
    while value:
        value, remainder = divmod(value, base)
        result = alphabet[remainder] + result
    return result or "0"


def sign(value, flags):
    if value < 0:
        return "-"
    if "+" in flags:
        return "+"
    return " " if " " in flags else ""


def integer(value: int, conversion: str, flags="", width=0, precision=None) -> bytes:
    if conversion not in ("d", "i", "u", "x", "X", "o") or set(flags) - set(FLAGS[conversion]):
        raise ValueError("invalid integer conversion or flags")
    if value < 0 and conversion not in ("d", "i"):
        raise ValueError("negative value for unsigned conversion")
    body = digits(value, conversion)
    if precision == 0 and value == 0:
        body = ""
    body = body.rjust(precision or 0, "0")
    prefix = sign(value, flags)
    if "#" in flags:
        if conversion == "o" and not body.startswith("0"):
            body = "0" + body
        elif conversion in ("x", "X") and value:
            prefix = "0" + conversion
    if "0" in flags and "-" not in flags and precision is None:
        body = body.rjust(width - len(prefix), "0")
    result = (prefix + body).encode("ascii")
    return result.ljust(width) if "-" in flags else result.rjust(width)


def text(value: str, flags="", width=0, precision=None) -> bytes:
    if set(flags) - set(FLAGS["s"]):
        raise ValueError("invalid string flags")
    data = value.encode("utf-8")
    if precision is not None:
        cut = min(len(data), precision)
        while 0 < cut < len(data) and data[cut] & 0xC0 == 0x80:
            cut -= 1
        data = data[:cut]
    return data.ljust(width) if "-" in flags else data.rjust(width)


@dataclass(frozen=True)
class Case:
    kind: str
    value: int | str
    fmt: str
    flags: str
    width: int
    precision: int | None
    expected: bytes

    def record(self):
        row = {"type": self.kind, "format": self.fmt, "expected_hex": self.expected.hex()}
        if self.kind == "str":
            row["value_hex"] = self.value.encode("utf-8").hex()
        else:
            row["value"] = self.value
        return row


def inputs():
    for bits in (8, 16, 32, 64):
        limit = 1 << (bits - 1)
        for value in (-limit, -1, 0, 1, limit - 1):
            yield f"i{bits}", value, "di"
        for value in (0, 1, (1 << bits) - 1):
            yield f"u{bits}", value, "uxXo"
    for value in ("", "ASCII", "a\0b", "日本", "😀", "a日😀", "\0日"):
        yield "str", value, "s"


def subsets(flags):
    for size in range(len(flags) + 1):
        for subset in combinations(flags, size):
            yield "".join(subset)


def formats(conversions):
    for conv in conversions:
        for flags, width, suffix in product(subsets(FLAGS[conv]), WIDTHS, PRECISIONS):
            fmt = f"%{flags}{width or ''}{suffix}{conv}"
            precision = int(suffix[1:] or "0") if suffix else None
            yield fmt, flags, width, precision


def cases():
    for kind, value, conversions in inputs():
        for fmt, flags, width, precision in formats(conversions):
            if kind == "str":
                expected = text(value, flags, width, precision)
            else:
                expected = integer(value, fmt[-1], flags, width, precision)
            yield Case(kind, value, fmt, flags, width, precision, expected)


def float_rows(stream):
    from float_reference import bits_to_hex, default_format_specs, format_float

    specs = default_format_specs()
    for line in stream:
        row = json.loads(line)
        bits, width = row["bits"], row["width"]
        if row["bits_hex"] != bits_to_hex(bits, width):
            raise ValueError("inconsistent float bit pattern")
        for spec in specs:
            result = format_float(bits, width, spec)
            yield {"type": f"f{width}", "bits_hex": row["bits_hex"],
                   "format": str(spec), "expected_hex": result.encode("ascii").hex()}


def emit(float_values):
    counts = Counter()
    seed = None
    for case in cases():
        print(json.dumps(case.record()))
        counts[case.kind] += 1
    if float_values and float_values.exists():
        with float_values.open(encoding="utf-8") as stream:
            meta = json.loads(next(stream))
            if meta.get("record_type") != "values" or meta.get("schema") != 1:
                raise ValueError("expected float_reference.py values JSONL")
            seed = meta["seed"]
            for row in float_rows(stream):
                print(json.dumps(row))
                counts[row["type"]] += 1
    print(json.dumps({"counts": counts, "total": sum(counts.values()), "seed": None,
                      "float_seed": seed}), file=sys.stderr)


def byte_field(case, data):
    pattern = "%-" if "-" in case.flags else "%"
    return ((pattern + str(case.width or "") + "s").encode("ascii") % data)


def checked_text(case):
    # Input is valid UTF-8, so only a partial final character can be discarded.
    prefix = case.value.encode("utf-8")[:case.precision]
    return byte_field(case, prefix.decode("utf-8", "ignore").encode("utf-8"))


def adjusted_python(case, actual):
    """Re-express only the known differences with Python's % operator."""
    conv = case.fmt[-1]
    flags, precision, value = case.flags, case.precision, case.value
    if value == 0 and precision == 0:
        sign = "+" if "+" in flags else " " if " " in flags else ""
        return byte_field(case, b"0" if conv == "o" and "#" in flags else sign.encode())
    if precision is not None:
        flags = flags.replace("0", "")
    if conv == "o" and "#" in flags:
        flags = flags.replace("#", "")
        if value:
            precision = max(precision or 0, len(oct(value)) - 1)
    if conv in ("x", "X") and value == 0:
        flags = flags.replace("#", "")
    if flags == case.flags and precision == case.precision:
        return actual
    suffix = "" if precision is None else f".{precision}"
    fmt = f"%{flags}{case.width or ''}{suffix}{conv}"
    return (fmt % value).encode("ascii")


def glibc_outputs(items):
    source = Path(__file__).with_name("snprintf_reference.c")
    with tempfile.TemporaryDirectory(prefix="io-printf-glibc-") as directory:
        exe = Path(directory) / "snprintf"
        subprocess.run(["gcc", "-std=c11", "-Wall", "-Wextra", "-Werror",
                        source, "-o", exe], check=True)
        data = b"".join(case.fmt.encode() + b"\t" + str(case.value).encode() + b"\n"
                        for case in items)
        output = subprocess.run([exe], input=data, stdout=subprocess.PIPE, check=True).stdout
    return output.split(b"\n")[:-1]


def agrees(case, backend, actual):
    if case.kind == "str":
        if backend == "python":
            chars = case.value[:case.precision]
            align = chars.ljust if "-" in case.flags else chars.rjust
            external = align(case.width).encode("utf-8")
        else:
            c_string = case.value.encode("utf-8").split(b"\0", 1)[0][:case.precision]
            external = byte_field(case, c_string)
        return actual == external and case.expected == checked_text(case)
    if backend == "python":
        return adjusted_python(case, actual) == case.expected
    return actual == case.expected


def compare(items, backend):
    known = unexpected = 0
    if backend == "python":
        outputs = ((case.fmt % case.value).encode("utf-8") for case in items)
    else:
        outputs = glibc_outputs(items)
    for case, actual in zip(items, outputs, strict=True):
        if not agrees(case, backend, actual):
            unexpected += 1
            if unexpected <= 5:
                print(backend, case.record(), "actual_hex", actual.hex(), file=sys.stderr)
        elif actual != case.expected:
            known += 1
    print(json.dumps({"backend": backend, "total": len(items), "seed": None,
                      "known": known, "unexpected": unexpected}), file=sys.stderr)
    return unexpected


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check-python", action="store_true")
    parser.add_argument("--check-glibc", action="store_true", help="run under Linux with gcc")
    parser.add_argument("--float-values", type=Path)
    args = parser.parse_args()
    if not (args.check_python or args.check_glibc):
        emit(args.float_values)
        return 0
    if args.float_values:
        parser.error("--float-values is only for case emission")
    items = list(cases())
    failures = 0
    if args.check_python:
        failures += compare(items, "python")
    if args.check_glibc:
        failures += compare(items, "glibc")
    return int(failures != 0)


if __name__ == "__main__":
    sys.exit(main())
