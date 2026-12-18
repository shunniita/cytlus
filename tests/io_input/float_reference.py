"""Independent decimal-to-IEEE oracle using exact integer division only.

reference(raw, kind) returns (status, bits_or_classification). Failures have
None as their value; NaN is classified rather than promising a payload.
Run with --self-test or --cases (JSONL, including raw bytes as hexadecimal).
"""

import argparse
import json
import re

FORMATS = {"f32": (23, 127, 32), "f64": (52, 1023, 64)}
GRAMMAR = re.compile(rb"([+-]?)([0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE]([+-]?[0-9]+))?")
SPACE = b" \t\n\r\v\f"


def integer_digits(digits):
    """Avoid Python's decimal string conversion limit, without changing it."""
    value = 0
    for start in range(0, len(digits), 9):
        chunk = digits[start:start + 9]
        value = value * 10 ** len(chunk) + int(chunk)
    return value


def decimal_exponent(text, limit):
    if text is None:
        return 0
    negative = text.startswith(b"-")
    digits = text.lstrip(b"+-").lstrip(b"0")
    # This bound exceeds every possible mantissa-length cancellation.
    if len(digits) > len(str(limit)):
        return -limit if negative else limit
    value = min(integer_digits(digits), limit)
    return -value if negative else value


def round_ratio(numerator, denominator, shift):
    if shift >= 0:
        denominator <<= shift
    else:
        numerator <<= -shift
    quotient, remainder = divmod(numerator, denominator)
    twice = 2 * remainder
    return quotient + (twice > denominator or (twice == denominator and quotient % 2))


def binary_bits(numerator, denominator, kind):
    """Align the ratio's binary exponent, divide once, and round ties to even."""
    fraction, bias, _ = FORMATS[kind]
    exponent = numerator.bit_length() - denominator.bit_length()
    if exponent >= 0:
        below = numerator < denominator << exponent
    else:
        below = numerator << -exponent < denominator
    exponent -= below
    shift = max(exponent, 1 - bias) - fraction
    significand = round_ratio(numerator, denominator, shift)
    if significand == 0:
        return None
    if significand == 1 << (fraction + 1):
        significand >>= 1
        exponent += 1
    if exponent > bias:
        return None
    if significand < 1 << fraction:
        return significand
    return ((max(exponent, 1 - bias) + bias) << fraction) | (significand - (1 << fraction))


def reference(raw, kind):
    """Validate all bytes before inspecting range; never use host floats."""
    fraction, bias, width = FORMATS[kind]
    text = raw.strip(SPACE)
    infinity = (2 * bias + 1) << fraction
    special = {b"NaN": "NaN", b"inf": infinity,
               b"-inf": infinity | (1 << (width - 1))}
    if text in special:
        return "Ok", special[text]
    match = GRAMMAR.fullmatch(text)
    if match is None:
        return "Invalid", None
    sign, mantissa, exp_text = match.groups()
    sign_bit = (1 << (width - 1)) if sign == b"-" else 0
    digits = mantissa.replace(b".", b"").lstrip(b"0")
    if not digits:
        return "Ok", sign_bit
    decimal_places = len(mantissa) - mantissa.index(b".") - 1 if b"." in mantissa else 0
    exponent = decimal_exponent(exp_text, len(raw) + 4096) - decimal_places
    magnitude = len(digits) - 1 + exponent
    low, high = (-46, 38) if kind == "f32" else (-324, 308)
    if magnitude < low or magnitude > high:
        return "OutOfRange", None
    numerator = integer_digits(digits)
    denominator = 1
    if exponent >= 0:
        numerator *= 10 ** exponent
    else:
        denominator = 10 ** -exponent
    bits = binary_bits(numerator, denominator, kind)
    return ("OutOfRange", None) if bits is None else ("Ok", bits | sign_bit)


def dyadic_decimal(coefficient, exponent):
    """Exact finite decimal bytes for coefficient * 2**exponent."""
    if exponent >= 0:
        return str(coefficient << exponent).encode("ascii")
    places = -exponent
    digits = str(coefficient * 5 ** places).rjust(places + 1, "0")
    return (digits[:-places] + "." + digits[-places:]).encode("ascii")


def boundary_cases():
    """Hand-derived dyadic boundaries, with independently specified bit oracles."""
    for kind, (p, bias, width) in FORMATS.items():
        one = bias << p
        minimum_normal = 1 << p
        infinity = (2 * bias + 1) << p
        # Lower/upper midpoint parity and a carry into the next exponent.
        boundaries = [
            (2 ** (p + 1) + 1, -p - 1, one, one, "tie-even-down"),
            (2 ** (p + 1) + 3, -p - 1, one + 1, one + 2, "tie-even-up"),
            (2 ** (p + 2) - 1, -p - 1, ((bias + 1) << p) - 1, (bias + 1) << p, "carry"),
            (1, -bias - p, 0, 0, "zero-midpoint"),
            (3, -bias - p, 1, 2, "subnormal-tie"),
            (2 ** (p + 1) - 1, -bias - p, minimum_normal - 1, minimum_normal, "normal-midpoint"),
            (2 ** (p + 2) - 1, bias - p - 1, infinity - 1, infinity, "overflow-midpoint"),
        ]
        for coefficient, exponent, lower, tie, name in boundaries:
            # One tenth of the exact decimal's last place remains inside
            # either neighboring rounding interval, including zero/overflow.
            places = max(0, -exponent) + 1
            scaled = (coefficient << exponent) * 10 ** places if exponent >= 0 else coefficient * 5 ** -exponent * 10
            for delta, bits, side in ((-1, lower, "below"), (0, tie, "tie"), (1, lower + 1, "above")):
                raw = str(scaled + delta).encode() + b"e-" + str(places).encode()
                expected = ("OutOfRange", None) if bits in (0, infinity) else ("Ok", bits)
                yield kind, name + "-" + side, raw, expected
        yield kind, "negative-zero", b"-0e" + b"9" * 5000, ("Ok", 1 << (width - 1))
        yield kind, "negative-one", b"-1", ("Ok", one | (1 << (width - 1)))
        yield kind, "half", b"-.5", ("Ok", ((bias - 1) << p) | (1 << (width - 1)))
        yield kind, "positive-zero", b"+00.0e-99999999999", ("Ok", 0)
        yield kind, "leading-zero-exponent", b"01.25e+0", ("Ok", one | (1 << (p - 2)))
        yield kind, "minimum-subnormal", dyadic_decimal(1, 1 - bias - p), ("Ok", 1)
        yield kind, "maximum-finite", dyadic_decimal(2 ** (p + 1) - 1, bias - p), ("Ok", infinity - 1)
        yield kind, "nan", b"NaN", ("Ok", "NaN")
        yield kind, "infinity", b"inf", ("Ok", infinity)
        yield kind, "negative-infinity", b"-inf", ("Ok", infinity | (1 << (width - 1)))
        yield kind, "cancel-long", b"1" + b"0" * 10000 + b"e-10000", ("Ok", one)
        for raw in (b"1e" + b"9" * 5000, b"1e-" + b"9" * 5000):
            yield kind, "extreme-exponent", raw, ("OutOfRange", None)
        for raw in (b"", SPACE, b".", b"1e+", b"1 2", b"1,5", b"1_0", b"0x1p0", "１２".encode(), b"1\0", b"nan", b"+inf", b"1e9999x", b"-0e9999x", b"\xc2\xa01"):
            yield kind, "invalid", raw, ("Invalid", None)
        yield kind, "ascii-whitespace", SPACE + b"+1." + SPACE, ("Ok", one)
    # The final nonzero digit is far past the production 800-digit prefix.
    middle = b"1.000000059604644775390625"
    yield "f32", "late-sticky", middle + b"0" * (900 - 24 - 1) + b"1", ("Ok", 0x3f800001)
    for coefficient, lower, tie in ((2 ** 54 - 1, 0x001fffffffffffff, 0x0020000000000000),
                                    (2 ** 54 - 3, 0x001ffffffffffffe, 0x001ffffffffffffe)):
        midpoint = coefficient * 5 ** 1075 * 10 ** 125
        for delta, bits in ((-1, lower), (0, tie), (1, lower + 1)):
            raw = b"0." + str(midpoint + delta).rjust(1200, "0").encode()
            yield "f64", "late-midpoint", raw, ("Ok", bits)


    for kind, raw, expected in (("f32", b"1e-46", None), ("f32", b"9e-46", 1),
                                ("f32", b"3e38", 0x7f61b1e6), ("f32", b"4e38", None),
                                ("f64", b"1e-324", None), ("f64", b"9e-324", 2),
                                ("f64", b"1e308", 0x7fe1ccf385ebc8a0), ("f64", b"2e308", None)):
        yield kind, "decimal-endpoint", raw, (("OutOfRange", None) if expected is None else ("Ok", expected))


def self_test():
    cases = list(boundary_cases())
    for kind, name, raw, expected in cases:
        actual = reference(raw, kind)
        assert actual == expected, (kind, name, expected, actual)
    print(json.dumps({"self_test": "passed", "cases": len(cases)}))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--cases", action="store_true")
    args = parser.parse_args()
    if args.self_test or not args.cases:
        self_test()
    if args.cases:
        for kind, name, raw, expected in boundary_cases():
            print(json.dumps({"type": kind, "name": name, "length": len(raw),
                              "raw_hex": raw.hex(), "status": expected[0],
                              "bits": expected[1] if isinstance(expected[1], int) else None,
                              "classification": expected[1] if isinstance(expected[1], str) else None}))


if __name__ == "__main__":
    main()
