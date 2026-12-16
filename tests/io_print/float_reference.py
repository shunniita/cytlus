#!/usr/bin/env python3
"""Independent float output oracle (io-print-float task 1.2).

Public API: reference(bits, width), decompose(bits, width), fixed_cases(width),
iter_cases(width, random_count=10000, seed=SEED). Cases are JSON-compatible
records containing raw bits, expected text and runtime decomposition. No C
runtime or generated output is used. Run --self-test for handwritten checks;
run without it for a deterministic JSONL corpus (metadata is the first line).
"""
from __future__ import annotations

import argparse
from fractions import Fraction
import json
import random
import struct

SEED = 0x4359544C5553
FORMATS = {32: (23, 8, 127), 64: (52, 11, 1023)}


def decompose(bits: int, width: int) -> dict:
    """Return sign (0/1), integer significand, binary exponent and gap flag.

    Finite magnitude = significand * 2**binary_exponent. The flag describes
    the shorter lower rounding half-interval at normal powers of two, except
    the smallest normal. Special values retain their raw fraction payload.
    """
    fraction_bits, exponent_bits, bias = FORMATS[width]
    if not 0 <= bits < 1 << width:
        raise ValueError(f"bits outside binary{width}: {bits}")
    fraction = bits & ((1 << fraction_bits) - 1)
    exponent = (bits >> fraction_bits) & ((1 << exponent_bits) - 1)
    special = exponent == (1 << exponent_bits) - 1
    kind = "finite"
    if special:
        kind = "nan" if fraction else "infinity"
    elif exponent == 0 and fraction == 0:
        kind = "zero"
    return {
        "sign": bits >> (width - 1),
        "significand": fraction + ((1 << fraction_bits) if exponent and not special else 0),
        "binary_exponent": (exponent if exponent else 1) - bias - fraction_bits,
        "lower_narrow": exponent > 1 and not special and fraction == 0,
        "kind": kind,
    }


def _power(base: int, exponent: int) -> Fraction:
    return Fraction(base ** exponent) if exponent >= 0 else Fraction(1, base ** -exponent)


def rounding_interval(bits: int) -> tuple[Fraction, Fraction, Fraction, bool]:
    """Exact positive binary32 value, lower/upper endpoints, inclusivity."""
    parts = decompose(bits, 32)
    if parts["kind"] != "finite":
        raise ValueError("rounding interval requires a nonzero finite binary32")
    unit = _power(2, parts["binary_exponent"])
    value = parts["significand"] * unit
    lower_gap = unit / (4 if parts["lower_narrow"] else 2)
    return value, value - lower_gap, value + unit / 2, parts["significand"] % 2 == 0


def _decimal_order(value: Fraction) -> int:
    order = len(str(value.numerator)) - len(str(value.denominator))
    if value < _power(10, order):
        order -= 1
    return order


def _integer_bounds(lower: Fraction, upper: Fraction, inclusive: bool) -> tuple[int, int]:
    lo = -(-lower.numerator // lower.denominator)
    hi = upper.numerator // upper.denominator
    if not inclusive:
        lo += lower.denominator == 1
        hi -= upper.denominator == 1
    return lo, hi


def _nearest_even(value: Fraction) -> int:
    floor, remainder = divmod(value.numerator, value.denominator)
    twice = remainder * 2
    return floor + (twice > value.denominator or (twice == value.denominator and floor % 2 == 1))


def f32_digits(bits: int) -> tuple[str, int]:
    """Enumerate all feasible decimal grids by increasing significant length.

    For each grid the complete admissible integer range is computed exactly;
    its nearest member is sufficient because distance is convex. Adjacent
    decimal orders are included: the rounding interval may cross a power of
    ten even when the exact value lies on the other side of that boundary.
    """
    value, lower, upper, inclusive = rounding_interval(bits)
    order = _decimal_order(value)
    for length in range(1, 10):
        candidates = []
        for decimal_order in range(order - 1, order + 2):
            scale = _power(10, decimal_order - length + 1)
            lo, hi = _integer_bounds(lower / scale, upper / scale, inclusive)
            lo, hi = max(lo, 10 ** (length - 1)), min(hi, 10 ** length - 1)
            if lo <= hi:
                coefficient = min(hi, max(lo, _nearest_even(value / scale)))
                candidates.append((abs(coefficient * scale - value), coefficient % 2,
                                   coefficient, decimal_order))
        if candidates:
            _, _, coefficient, decimal_order = min(candidates)
            return str(coefficient).rstrip("0"), decimal_order
    raise AssertionError("binary32 requires at most nine significant digits")


def _repr_digits(bits: int) -> tuple[str, int]:
    text = repr(struct.unpack(">d", bits.to_bytes(8, "big"))[0]).lstrip("-")
    mantissa, _, exponent = text.partition("e")
    whole, _, fractional = mantissa.partition(".")
    digits = (whole + fractional).lstrip("0")
    decimal_order = int(exponent or "0") + len(whole) - len(whole + fractional) + len(digits) - 1
    return digits.rstrip("0"), decimal_order


def format_digits(digits: str, exponent: int, sign: int = 0) -> str:
    """Apply the approved E=-5..15 ordinary-notation boundary."""
    if exponent < -5 or exponent > 15:
        body = digits[0] + ("." + digits[1:] if len(digits) > 1 else "") + "e" + str(exponent)
    elif exponent < 0:
        body = "0." + "0" * (-exponent - 1) + digits
    else:
        point = exponent + 1
        if point >= len(digits):
            body = digits + "0" * (point - len(digits)) + ".0"
        else:
            body = digits[:point] + "." + digits[point:]
    return ("-" if sign else "") + body


def reference(bits: int, width: int) -> str:
    parts = decompose(bits, width)
    if parts["kind"] == "nan":
        return "NaN"
    if parts["kind"] == "infinity":
        return "-inf" if parts["sign"] else "inf"
    if parts["kind"] == "zero":
        return "-0.0" if parts["sign"] else "0.0"
    digits, exponent = f32_digits(bits) if width == 32 else _repr_digits(bits)
    return format_digits(digits, exponent, parts["sign"])


def _bits(value: float, width: int) -> int:
    return int.from_bytes(struct.pack(">f" if width == 32 else ">d", value), "big")


def fixed_cases(width: int) -> list[tuple[str, int]]:
    """Named raw-bit fixtures; both signs for every finite boundary."""
    fraction_bits, exponent_bits, _ = FORMATS[width]
    infinity = ((1 << exponent_bits) - 1) << fraction_bits
    cases = [("zero", 0), ("min_subnormal", 1),
             ("max_subnormal", (1 << fraction_bits) - 1),
             ("min_normal", 1 << fraction_bits), ("max_finite", infinity - 1),
             ("infinity", infinity), ("nan_payload_one", infinity | 1),
             ("nan_quiet", infinity | (1 << (fraction_bits - 1))),
             ("nan_payload_all", infinity | ((1 << fraction_bits) - 1))]
    for value in (0.1, 1.0, 3.0, 100.0, 123.5, 1e-5, 1e16, 1e21, 1.5e-7, 2.0 ** 53):
        bits = _bits(value, width)
        for delta in (-1, 0, 1):
            cases.append((f"near_{value!r}_{delta:+d}", bits + delta))
    if width == 32:
        cases.extend((("tie_even_down", 0x3F808000), ("tie_even_up", 0x3F818000)))
    return [(name + ("_negative" if sign else "_positive"), bits | (sign << (width - 1)))
            for name, bits in cases for sign in (0, 1)]


def iter_cases(width: int, random_count: int = 10000, seed: int = SEED):
    """Yield fixed cases then exactly random_count seeded raw-bit draws."""
    if random_count < 0:
        raise ValueError("random_count must be nonnegative")
    rng = random.Random(seed ^ width)
    cases = fixed_cases(width)
    cases.extend((f"random_{index:05d}", rng.getrandbits(width)) for index in range(random_count))
    for name, bits in cases:
        yield {"id": name, "width": width, "bits": bits,
               "expected": reference(bits, width), **decompose(bits, width)}


def self_test() -> None:
    handwritten32 = {0x3DCCCCCD: "0.1", 0x3727C5AB: "9.999999e-6",
                     0x3727C5AC: "0.00001", 0x3727C5AD: "0.000010000001",
                     0x5A0E1BC9: "9999999000000000.0", 0x5A0E1BCA: "1e16",
                     0x5A0E1BCB: "1.0000001e16",
                     0x4A000001: "2097152.2", 0x4A000003: "2097152.8",
                     0x3F808000: "1.0039062", 0x3F818000: "1.0117188",
                     1: "1e-45", 0x00800000: "1.1754944e-38", 0x7F7FFFFF: "3.4028235e38"}
    handwritten64 = {0x3EE4F8B588E368F1: "0.00001", 0x4340000000000000: "9007199254740992.0",
                     0x433FFFFFFFFFFFFF: "9007199254740991.0", 0x4340000000000001: "9007199254740994.0",
                     1: "5e-324", 0x0010000000000000: "2.2250738585072014e-308",
                     0x7FEFFFFFFFFFFFFF: "1.7976931348623157e308"}
    for width, expected in ((32, handwritten32), (64, handwritten64)):
        for bits, text in expected.items():
            assert reference(bits, width) == text, (width, hex(bits), reference(bits, width), text)
            assert reference(bits | (1 << (width - 1)), width) == "-" + text
        for value, text in ((1e21, "1e21"), (1.5e-7, "1.5e-7"), (1e16, "1e16"),
                            (1e-5, "0.00001"), (1.0, "1.0"), (100.0, "100.0")):
            assert reference(_bits(value, width), width) == text
        infinity = ((1 << FORMATS[width][1]) - 1) << FORMATS[width][0]
        for sign in (0, 1):
            mask = sign << (width - 1)
            assert reference(mask, width) == ("-0.0" if sign else "0.0")
            assert reference(mask | infinity, width) == ("-inf" if sign else "inf")
            for payload in (1, 2, (1 << FORMATS[width][0]) - 1):
                assert reference(mask | infinity | payload, width) == "NaN"
    value, lower, upper, inclusive = rounding_interval(0x3F800000)
    assert (value, lower, upper, inclusive) == (1, 1 - Fraction(1, 2**25), 1 + Fraction(1, 2**24), True)
    assert not rounding_interval(0x3F800001)[3]
    assert not decompose(0x00800000, 32)["lower_narrow"]
    assert decompose(0x01000000, 32)["lower_narrow"]
    assert _integer_bounds(Fraction(2), Fraction(4), False) == (3, 3)
    assert _integer_bounds(Fraction(2), Fraction(4), True) == (2, 4)
    assert (_nearest_even(Fraction(5, 2)), _nearest_even(Fraction(7, 2))) == (2, 4)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--random-count", type=int, default=10000)
    parser.add_argument("--seed", type=lambda value: int(value, 0), default=SEED)
    args = parser.parse_args()
    self_test()
    if args.self_test:
        print("PASS handwritten values, endpoint inclusion, narrow gap and ties-to-even")
        return
    print(json.dumps({"schema": 1, "seed": args.seed, "random_count_per_width": args.random_count,
                      "fixed_count_per_width": {width: len(fixed_cases(width)) for width in FORMATS}}))
    for width in FORMATS:
        for case in iter_cases(width, args.random_count, args.seed):
            print(json.dumps(case, ensure_ascii=True, sort_keys=True))


if __name__ == "__main__":
    main()
