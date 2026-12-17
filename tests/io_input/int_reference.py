#!/usr/bin/env python3
"""Emit io-input integer cases as JSON Lines or a C table (--c-header).

Input bytes are hexadecimal in JSON. Counts go to stderr in both modes.
"""
from __future__ import annotations

import argparse
from collections import Counter
from dataclasses import dataclass
import json
import re
import sys


DECIMAL = re.compile(rb"[ \t\n\v\f\r]*([+-]?)([0-9]+)[ \t\n\v\f\r]*")
BOUNDS = {}
for bits in (8, 16, 32, 64):
    limit = 1 << (bits - 1)
    BOUNDS[f"i{bits}"] = (-limit, limit - 1)
    BOUNDS[f"u{bits}"] = (0, (1 << bits) - 1)


def parse(target: str, data: bytes) -> tuple[str, int | None]:
    low, high = BOUNDS[target]
    match = DECIMAL.fullmatch(data)
    if not match or (low == 0 and match[1] == b"-"):
        return "Invalid", None
    # Avoid Python's decimal digit limit even with arbitrarily many leading zeros.
    digits = match[2].lstrip(b"0") or b"0"
    if len(digits) > 20:
        return "OutOfRange", None
    value = int(match[1] + digits)
    if not low <= value <= high:
        return "OutOfRange", None
    return "Ok", value


def inputs(low, high):
    for value in (low - 1, low, low + 1, high - 1, high, high + 1):
        yield str(value).encode("ascii")
    yield from (b"0" * 30 + b"1", b"  007 ", b"+5", b"-12", b"-0")
    for space in (b" ", b"\t", b"\n", b"\v", b"\f", b"\r"):
        yield space + b"5"
        yield b"5" + space
    yield from (b"1 2", b"- 5", b"12x", b"0x10", b"1_000", b"1,000", b"+-1",
                "１２".encode("utf-8"), b"1\x002", b"", b" ", b"+", b"-",
                "\u30001".encode("utf-8"), b"9" * 100, b"9" * 20 + b"x")


@dataclass(frozen=True)
class Case:
    target: str
    data: bytes
    kind: str
    value: int | None

    def record(self):
        return {"type": self.target, "input_hex": self.data.hex(),
                "kind": self.kind, "value": self.value}

    def c_row(self):
        data = "".join(f"\\x{byte:02x}" for byte in self.data)
        kind = {"Ok": "INT_OK", "Invalid": "INT_INVALID", "OutOfRange": "INT_OUT_OF_RANGE"}
        signed = unsigned = "0"
        if self.value is not None:
            if self.target.startswith("u"):
                unsigned = f"UINT64_C({self.value})"
            elif self.value == -(1 << 63):
                signed = "INT64_MIN"
            else:
                sign = "-" if self.value < 0 else ""
                signed = f"{sign}INT64_C({abs(self.value)})"
        return (f'    {{"{self.target}", (const unsigned char *)"{data}", {len(self.data)}, '
                f'{kind[self.kind]}, {signed}, {unsigned}}},')


def cases():
    for target, bounds in BOUNDS.items():
        for data in inputs(*bounds):
            yield Case(target, data, *parse(target, data))


HEADER = """#ifndef IO_INPUT_INT_REFERENCE_H
#define IO_INPUT_INT_REFERENCE_H
#include <stddef.h>
#include <stdint.h>

static const struct int_case {
    const char *type;
    const unsigned char *input;
    size_t length;
    enum int_result { INT_OK, INT_INVALID, INT_OUT_OF_RANGE } kind;
    int64_t signed_value;
    uint64_t unsigned_value;
} int_cases[] = {"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--c-header", action="store_true")
    args = parser.parse_args()
    sys.stdout.reconfigure(newline="\n")
    sys.stderr.reconfigure(newline="\n")
    counts = Counter()
    if args.c_header:
        print(HEADER)
    for case in cases():
        print(case.c_row() if args.c_header else json.dumps(case.record()))
        counts[case.target] += 1
    if args.c_header:
        print("};")
        print("#define INT_CASE_COUNT (sizeof int_cases / sizeof int_cases[0])")
        print("#endif")
    print(json.dumps({"counts": counts, "total": sum(counts.values())}), file=sys.stderr)


if __name__ == "__main__":
    main()
