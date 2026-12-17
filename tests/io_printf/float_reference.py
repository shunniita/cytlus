#!/usr/bin/env python3
"""Independent C11 float printf oracle and value corpus (io-printf task 1.2).

Uses exact IEEE 754 bit decomposition and Python decimal (Decimal.from_float,
ROUND_HALF_EVEN, 4500-digit context) without relying on C snprintf or Python
% formatting.
"""
from __future__ import annotations

import argparse
from dataclasses import dataclass
import decimal
from decimal import Decimal
import json
import math
import random
import struct
import sys
from typing import Iterator, Sequence

SEED = 0x4359544C5553
DECIMAL_PRECISION = 4500
MAX_WIDTH = 4095
MAX_PRECISION = 4095
FORMATS = {32: (23, 8, 127), 64: (52, 11, 1023)}
CONVERSIONS = ("f", "F", "e", "E", "g", "G")

# 309 integer digits for f64 max + 4095 fractional digits = 4404 < 4500.
_DECIMAL_CONTEXT = decimal.Context(
    prec=DECIMAL_PRECISION,
    rounding=decimal.ROUND_HALF_EVEN,
)


@dataclass(frozen=True)
class FormatSpec:
    conversion: str
    left_align: bool = False
    plus: bool = False
    space: bool = False
    alt: bool = False
    zero_pad: bool = False
    width: int = 0
    precision: int | None = None

    def __post_init__(self) -> None:
        if self.conversion not in CONVERSIONS:
            raise ValueError(f"unsupported float conversion: {self.conversion!r}")
        if not 0 <= self.width <= MAX_WIDTH:
            raise ValueError(f"width out of range 0..{MAX_WIDTH}: {self.width}")
        if self.precision is not None and not 0 <= self.precision <= MAX_PRECISION:
            raise ValueError(f"precision out of range 0..{MAX_PRECISION}: {self.precision}")

    @property
    def flags(self) -> str:
        return (
            ("-" if self.left_align else "")
            + ("+" if self.plus else "")
            + (" " if self.space else "")
            + ("#" if self.alt else "")
            + ("0" if self.zero_pad else "")
        )

    def __str__(self) -> str:
        width_str = str(self.width) if self.width else ""
        prec_str = f".{self.precision}" if self.precision is not None else ""
        return f"%{self.flags}{width_str}{prec_str}{self.conversion}"


def parse_format_spec(spec: str) -> FormatSpec:
    """Parse a single C11 float conversion specifier (e.g. '%+#012.4G')."""
    if not spec.startswith("%") or len(spec) < 2:
        raise ValueError(f"invalid format specifier: {spec!r}")
    import re

    match = re.fullmatch(r"%([-+ #0]*)([1-9][0-9]*)?(?:\.([0-9]*))?([fFeEgG])", spec)
    if not match:
        raise ValueError(f"invalid format specifier: {spec!r}")
    flags, width, precision, conversion = match.groups()
    return FormatSpec(conversion, "-" in flags, "+" in flags, " " in flags,
                      "#" in flags, "0" in flags, int(width or 0),
                      None if precision is None else int(precision or 0))


def _check_bits(bits: int, width: int) -> None:
    if width not in FORMATS:
        raise ValueError(f"unsupported float width: {width}")
    if not 0 <= bits < (1 << width):
        raise ValueError(f"bits outside binary{width}: {bits}")


def bits_to_hex(bits: int, width: int) -> str:
    _check_bits(bits, width)
    return f"{bits:0{width // 4}x}"


def float_to_bits(value: float, width: int) -> int:
    """Encode Python float into IEEE 754 binary32 or binary64 raw bits."""
    if width not in FORMATS:
        raise ValueError(f"unsupported float width: {width}")
    if width == 32:
        try:
            packed = struct.pack(">f", value)
        except OverflowError:
            sign = 1 if math.copysign(1.0, value) < 0 else 0
            return (sign << 31) | (0xFF << 23)
        return int.from_bytes(packed, "big")
    return int.from_bytes(struct.pack(">d", value), "big")


def bits_to_float(bits: int, width: int) -> float:
    """Decode raw IEEE 754 bits to Python float (exact widening for binary32)."""
    _check_bits(bits, width)
    if width == 32:
        return struct.unpack(">f", bits.to_bytes(4, "big"))[0]
    return struct.unpack(">d", bits.to_bytes(8, "big"))[0]


def _abs_decimal(bits: int, width: int) -> Decimal:
    # Clear the sign bit on raw integer bits so special/signed values never
    # depend on platform float sign handling.
    _check_bits(bits, width)
    mag_bits = bits & ((1 << (width - 1)) - 1)
    return Decimal.from_float(bits_to_float(mag_bits, width))


def decompose(bits: int, width: int) -> dict:
    """Decompose raw IEEE 754 bits into sign, significand, exponents and kind."""
    _check_bits(bits, width)
    fraction_bits, exponent_bits, bias = FORMATS[width]
    fraction = bits & ((1 << fraction_bits) - 1)
    exponent = (bits >> fraction_bits) & ((1 << exponent_bits) - 1)
    special = exponent == (1 << exponent_bits) - 1
    if special:
        kind = "nan" if fraction else "infinity"
        dec_exp: int | None = None
    elif exponent == 0 and fraction == 0:
        kind = "zero"
        dec_exp = 0
    else:
        kind = "finite"
        dec_exp = _abs_decimal(bits, width).adjusted()
    return {
        "sign": bits >> (width - 1),
        "significand": fraction + ((1 << fraction_bits) if exponent and not special else 0),
        "binary_exponent": (exponent if exponent else 1) - bias - fraction_bits,
        "decimal_exponent": dec_exp,
        "kind": kind,
    }


def rounded_decimal(value: Decimal, conversion: str, precision: int) -> Decimal:
    if conversion == "f":
        place = -precision
    else:
        significant = precision + 1 if conversion == "e" else max(1, precision)
        place = value.adjusted() + 1 - significant
    return value.quantize(Decimal(1).scaleb(place), context=_DECIMAL_CONTEXT)


def finite_body(value: Decimal, spec: FormatSpec) -> str:
    conversion = spec.conversion.lower()
    precision = 6 if spec.precision is None else spec.precision
    rounded = rounded_decimal(value, conversion, precision)
    exponent = 0 if not rounded else rounded.adjusted()
    scientific = conversion == "e"
    if conversion == "g":
        significant = max(1, precision)
        scientific = not (-4 <= exponent < significant)
        precision = significant - 1 if scientific else significant - 1 - exponent

    with decimal.localcontext(_DECIMAL_CONTEXT):
        mantissa = rounded.scaleb(-exponent) if scientific else rounded
        body = format(mantissa, f".{precision}f")
    if conversion == "g" and not spec.alt and "." in body:
        body = body.rstrip("0").rstrip(".")
    if spec.alt and "." not in body:
        body += "."
    if scientific:
        marker = "E" if spec.conversion.isupper() else "e"
        body += f"{marker}{exponent:+03d}"
    return body


def _sign_prefix(negative: bool, spec: FormatSpec) -> str:
    if negative:
        return "-"
    if spec.plus:
        return "+"
    if spec.space:
        return " "
    return ""


def _apply_width(sign_str: str, body: str, spec: FormatSpec, allow_zero_pad: bool) -> str:
    pad = max(0, spec.width - len(sign_str) - len(body))
    if spec.left_align:
        return sign_str + body + " " * pad
    if allow_zero_pad and spec.zero_pad:
        return sign_str + "0" * pad + body
    return " " * pad + sign_str + body


def format_float(bits: int, width: int, spec: FormatSpec | str) -> str:
    """Format raw IEEE 754 bits according to C11 float printf rules."""
    parsed = parse_format_spec(spec) if isinstance(spec, str) else spec
    value = _abs_decimal(bits, width)
    negative = bool(bits >> (width - 1)) and not value.is_nan()
    sign = _sign_prefix(negative, parsed)
    if value.is_finite():
        body = finite_body(value, parsed)
    else:
        body = "nan" if value.is_nan() else "inf"
        if parsed.conversion.isupper():
            body = body.upper()
    return _apply_width(sign, body, parsed, allow_zero_pad=value.is_finite())


def format_value(value: float, spec: FormatSpec | str, width: int = 64) -> str:
    """Round Python float to binary32/binary64 first, then format via format_float."""
    return format_float(float_to_bits(value, width), width, spec)


def fixed_values(width: int) -> list[tuple[str, int]]:
    """Named raw-bit fixtures covering boundaries, 2^53 neighborhood and exact ties."""
    if width not in FORMATS:
        raise ValueError(f"unsupported float width: {width}")
    fraction_bits, exponent_bits, _ = FORMATS[width]
    infinity = ((1 << exponent_bits) - 1) << fraction_bits
    max_bits = infinity - 1
    sign_bit = 1 << (width - 1)

    unsigned_cases: list[tuple[str, int]] = [
        ("zero", 0),
        ("min_subnormal", 1),
        ("max_subnormal", (1 << fraction_bits) - 1),
        ("min_normal", 1 << fraction_bits),
        ("max_finite", max_bits),
        ("infinity", infinity),
        ("nan_payload_one", infinity | 1),
        ("nan_quiet", infinity | (1 << (fraction_bits - 1))),
        ("nan_quiet_payload", infinity | (1 << (fraction_bits - 1)) | 0x2A),
        ("nan_payload_all", infinity | ((1 << fraction_bits) - 1)),
    ]

    # Exact integer precision boundaries (2^53 for both, plus 2^52 for f64 / 2^24 for f32).
    pow_targets = [(2.0 ** 53, "pow2_53", (-2, -1, 0, 1, 2))]
    if width == 64:
        pow_targets.append((2.0 ** 52, "pow2_52", (-1, 0, 1)))
    else:
        pow_targets.append((2.0 ** 24, "pow2_24", (-1, 0, 1)))
    for value, label, deltas in pow_targets:
        base = float_to_bits(value, width)
        for delta in deltas:
            unsigned_cases.append((f"{label}_{delta:+d}", base + delta))

    # Exact dyadic halfway values for ties-to-even and carry-over rounding.
    halfway_values = [
        0.5, 1.5, 2.5, 3.5, 9.5, 12.5, 13.5, 99.5,
        0.25, 0.75, 0.125, 0.375, 0.625, 0.875,
        0.0625, 0.1875, 0.03125,
        0.0078125, 0.0234375, 1.0078125, 1.0234375,
    ]
    if width == 64:
        halfway_values.extend((999998.5, 999999.5))
    for value in halfway_values:
        unsigned_cases.append((f"halfway_{value!r}", float_to_bits(value, width)))

    # Neighbors of 0.5 test N=0 rounding (2r < s, 2r == s, 2r > s).
    half_bits = float_to_bits(0.5, width)
    unsigned_cases.append(("near_0.5_-1", half_bits - 1))
    unsigned_cases.append(("near_0.5_+1", half_bits + 1))

    # Fixed spec examples and %g / exponent transition values.
    notable_values = [
        0.001, 0.06, 0.1, 0.49, 0.51, 1.0, 10.0, 100.0,
        0.0001, 0.00009999999, 9.999, 9.999999,
        999999.0, 999999.9, 1000000.0,
        1e-5, 1e-30, 1e30,
    ]
    if width == 64:
        notable_values.extend((1e-100, 1e100, 9.999e99, 9.999e-100))
    for value in notable_values:
        unsigned_cases.append((f"value_{value!r}", float_to_bits(value, width)))

    seen: set[int] = set()
    result: list[tuple[str, int]] = []
    for name, raw in unsigned_cases:
        for sign in (0, 1):
            signed_bits = raw | (sign_bit if sign else 0)
            if signed_bits in seen:
                continue
            seen.add(signed_bits)
            suffix = "_negative" if sign else "_positive"
            result.append((name + suffix, signed_bits))
    return result


def _random_values(width: int, random_count: int, seed: int) -> list[tuple[str, int]]:
    if random_count < 0:
        raise ValueError("random_count must be nonnegative")
    fraction_bits, _, bias = FORMATS[width]
    rng = random.Random(seed ^ width)
    # Split draws between full IEEE bit patterns and moderate exponents so %f/%g
    # transition zones are exercised alongside extreme exponents and specials.
    full_range_count = random_count // 2
    result: list[tuple[str, int]] = []
    for index in range(random_count):
        if index < full_range_count:
            bits = rng.getrandbits(width)
        else:
            sign = rng.getrandbits(1)
            exp = bias + rng.randint(-20, 25)
            frac = rng.getrandbits(fraction_bits)
            bits = (sign << (width - 1)) | (exp << fraction_bits) | frac
        result.append((f"random_{index:05d}", bits))
    return result


def value_record(name: str, category: str, bits: int, width: int) -> dict:
    return {
        "id": name,
        "category": category,
        "width": width,
        "bits": bits,
        "bits_hex": bits_to_hex(bits, width),
        **decompose(bits, width),
    }


def iter_values(width: int, random_count: int = 100, seed: int = SEED) -> Iterator[dict]:
    """Yield fixed boundary/halfway values then seeded random values."""
    for name, bits in fixed_values(width):
        yield value_record(name, "fixed", bits, width)
    for name, bits in _random_values(width, random_count, seed):
        yield value_record(name, "random", bits, width)


def default_format_specs() -> list[FormatSpec]:
    """Representative C11 float format specifications for corpus emission."""
    specs = (
        "%f", "%F", "%.0f", "%#.0f", "%.2f", "%.20f",
        "%+f", "% f", "%05f", "%+010.2f", "%-10.2f", "% 08.2f",
        "%e", "%E", "%.0e", "%#.0e", "%.2e", "%+012.3E",
        "%g", "%G", "%#g", "%.0g", "%#.0g", "%.3g", "%#.3g", "%-12.4G",
        "%-+ #012.3G", "% #010.2F", "%+08E", "%#4095.0G",
        "%.4095f", "%.4095E", "%#.4095g",
    )
    return [parse_format_spec(s) for s in specs]


def iter_cases(
    width: int,
    specs: Sequence[FormatSpec | str] | None = None,
    random_count: int = 100,
    seed: int = SEED,
) -> Iterator[dict]:
    """Yield value x format-spec records with C11 expected strings."""
    parsed_specs = [
        parse_format_spec(s) if isinstance(s, str) else s
        for s in (default_format_specs() if specs is None else specs)
    ]
    for record in iter_values(width, random_count=random_count, seed=seed):
        for spec in parsed_specs:
            yield {
                "value_id": record["id"],
                "category": record["category"],
                "width": width,
                "bits": record["bits"],
                "bits_hex": record["bits_hex"],
                "kind": record["kind"],
                "format": str(spec),
                "conversion": spec.conversion,
                "flags": spec.flags,
                "field_width": spec.width,
                "precision": spec.precision,
                "expected": format_float(record["bits"], width, spec),
            }


def self_test() -> None:
    handwritten = [
        ("%.2f", 0.125, "0.12"),
        ("%.2f", 0.375, "0.38"),
        ("%.2f", -0.001, "-0.00"),
        ("%.0f", 0.06, "0"),
        ("%.0f", 0.5, "0"),
        ("%.0f", 0.51, "1"),
        ("%.0f", 1.5, "2"),
        ("%.0f", 2.5, "2"),
        ("%#.0g", 0.0, "0."),
        ("%e", 1.5, "1.500000e+00"),
        ("%f", 0.0, "0.000000"),
        ("%e", 0.0, "0.000000e+00"),
        ("%g", 0.0, "0"),
        ("%#g", 0.0, "0.00000"),
        ("%f", -0.0, "-0.000000"),
        ("%e", -0.0, "-0.000000e+00"),
        ("%g", -0.0, "-0"),
        ("%#g", -0.0, "-0.00000"),
        ("%#.0g", -0.0, "-0."),
        ("%#.0f", 0.0, "0."),
        ("%#.0f", -0.001, "-0."),
        ("%#.0e", 0.0, "0.e+00"),
        ("%.0e", 9.5, "1e+01"),
        ("%#.0e", 9.5, "1.e+01"),
        ("%.2e", 9.999, "1.00e+01"),
        ("%g", 999998.5, "999998"),
        ("%g", 999999.5, "1e+06"),
        ("%#g", 999999.5, "1.00000e+06"),
        ("%#g", 100000.0, "100000."),
        ("%.3g", 0.00009999999, "0.0001"),
        ("%#.3g", 0.00009999999, "0.000100"),
        ("%.3g", 0.00009, "9e-05"),
        ("%#.3g", 0.00009, "9.00e-05"),
        ("%+f", 1.25, "+1.250000"),
        ("% f", 1.25, " 1.250000"),
        ("%+ f", 1.25, "+1.250000"),
        ("% +f", 1.25, "+1.250000"),
        ("%08.2f", 1.5, "00001.50"),
        ("%08.2f", -1.5, "-0001.50"),
        ("%+08.2f", 1.5, "+0001.50"),
        ("% 08.2f", 1.5, " 0001.50"),
        ("%-08.2f", 1.5, "1.50    "),
        ("%08.2f", -0.001, "-0000.00"),
        ("%--++  00##8.f", 0.0, "+0.     "),
    ]
    for spec, value, expected in handwritten:
        actual = format_value(value, spec, width=64)
        assert actual == expected, f"{spec} on {value!r}: got {actual!r}, expected {expected!r}"

    # NaN ignores sign and payload; infinity keeps sign; both ignore '0' padding.
    for width in (32, 64):
        fraction_bits, exponent_bits, _ = FORMATS[width]
        inf = ((1 << exponent_bits) - 1) << fraction_bits
        sign_bit = 1 << (width - 1)
        for sign in (0, 1):
            mask = sign_bit if sign else 0
            for payload in (1, 1 << (fraction_bits - 1), (1 << fraction_bits) - 1):
                nan_bits = mask | inf | payload
                assert format_float(nan_bits, width, "%f") == "nan"
                assert format_float(nan_bits, width, "%F") == "NAN"
                assert format_float(nan_bits, width, "%e") == "nan"
                assert format_float(nan_bits, width, "%E") == "NAN"
                assert format_float(nan_bits, width, "%g") == "nan"
                assert format_float(nan_bits, width, "%G") == "NAN"
                assert format_float(nan_bits, width, "%+f") == "+nan"
                assert format_float(nan_bits, width, "% f") == " nan"
                assert format_float(nan_bits, width, "%05f") == "  nan"
                assert format_float(nan_bits, width, "%+05F") == " +NAN"
                assert format_float(nan_bits, width, "%-5g") == "nan  "

            inf_bits = mask | inf
            if sign == 0:
                assert format_float(inf_bits, width, "%f") == "inf"
                assert format_float(inf_bits, width, "%F") == "INF"
                assert format_float(inf_bits, width, "%+f") == "+inf"
                assert format_float(inf_bits, width, "% f") == " inf"
                assert format_float(inf_bits, width, "%05f") == "  inf"
                assert format_float(inf_bits, width, "%+05f") == " +inf"
                assert format_float(inf_bits, width, "%-5E") == "INF  "
            else:
                assert format_float(inf_bits, width, "%f") == "-inf"
                assert format_float(inf_bits, width, "%F") == "-INF"
                assert format_float(inf_bits, width, "%+f") == "-inf"
                assert format_float(inf_bits, width, "% f") == "-inf"
                assert format_float(inf_bits, width, "%05f") == " -inf"
                assert format_float(inf_bits, width, "%-5G") == "-INF "

    # f32 0.1 formatted with %.20f must match its widened f64 representation.
    f32_point_one_bits = float_to_bits(0.1, 32)
    widened_f64_bits = float_to_bits(bits_to_float(f32_point_one_bits, 32), 64)
    f32_text = format_float(f32_point_one_bits, 32, "%.20f")
    widened_text = format_float(widened_f64_bits, 64, "%.20f")
    f64_text = format_value(0.1, "%.20f", width=64)
    assert f32_text == widened_text == "0.10000000149011611938", (f32_text, widened_text)
    assert f64_text == "0.10000000000000000555", f64_text
    assert f32_text != f64_text

    # Every fixed f32 value must format identically to its widened f64 value.
    for _, bits32 in fixed_values(32):
        bits64 = float_to_bits(bits_to_float(bits32, 32), 64)
        for spec in ("%f", "%.0f", "%#.0g", "%e", "%+010.3G"):
            assert format_float(bits32, 32, spec) == format_float(bits64, 64, spec)

    # Extreme precisions (4095) on max_finite and min_subnormal stay within 4500-digit context.
    max_f64 = 0x7FEFFFFFFFFFFFFF
    min_sub_f64 = 1
    max_f64_text = format_float(max_f64, 64, "%.4095f")
    assert max_f64_text.startswith("17976931348623157") and max_f64_text.endswith("." + "0" * 4095)
    min_sub_text = format_float(min_sub_f64, 64, "%.4095f")
    assert min_sub_text.startswith("0." + "0" * 323 + "49406564584124654417656879286822")
    assert len(min_sub_text) == 2 + 4095
    assert format_float(min_sub_f64, 64, "%.323f") == "0." + "0" * 323
    assert format_float(min_sub_f64, 64, "%.324f") == "0." + "0" * 323 + "5"
    assert format_float(max_f64, 64, "%e") == "1.797693e+308"
    assert format_float(min_sub_f64, 64, "%e") == "4.940656e-324"

    for bad in ("", "f", "%", "%d", "%lf", "%*f", "%.*f", "%4096f", "%.4096f", "%f "):
        try:
            parse_format_spec(bad)
        except ValueError:
            continue
        raise AssertionError(f"invalid spec accepted: {bad!r}")

    v1 = list(iter_values(64, random_count=10, seed=SEED))
    v2 = list(iter_values(64, random_count=10, seed=SEED))
    assert v1 == v2
    assert all(len(r["bits_hex"]) == 16 for r in v1)
    assert all(len(r["bits_hex"]) == 8 for r in iter_values(32, random_count=10, seed=SEED))


def _selected_widths(width_arg: str) -> tuple[int, ...]:
    if width_arg == "both":
        return (32, 64)
    return (int(width_arg),)


def _emit_values(widths: tuple[int, ...], random_count: int, seed: int) -> None:
    meta = {
        "schema": 1,
        "record_type": "values",
        "seed": seed,
        "seed_hex": f"0x{seed:x}",
        "decimal_precision": DECIMAL_PRECISION,
        "rounding": "ROUND_HALF_EVEN",
        "widths": list(widths),
        "random_count_per_width": random_count,
        "fixed_count_per_width": {str(w): len(fixed_values(w)) for w in widths},
    }
    print(json.dumps(meta, ensure_ascii=True, sort_keys=True))
    for w in widths:
        for record in iter_values(w, random_count=random_count, seed=seed):
            print(json.dumps(record, ensure_ascii=True, sort_keys=True))


def _emit_cases(
    widths: tuple[int, ...],
    specs: Sequence[str] | None,
    random_count: int,
    seed: int,
) -> None:
    parsed_specs = [parse_format_spec(s) for s in specs] if specs else default_format_specs()
    meta = {
        "schema": 1,
        "record_type": "cases",
        "seed": seed,
        "seed_hex": f"0x{seed:x}",
        "decimal_precision": DECIMAL_PRECISION,
        "rounding": "ROUND_HALF_EVEN",
        "widths": list(widths),
        "random_count_per_width": random_count,
        "fixed_count_per_width": {str(w): len(fixed_values(w)) for w in widths},
        "formats": [str(s) for s in parsed_specs],
    }
    print(json.dumps(meta, ensure_ascii=True, sort_keys=True))
    for w in widths:
        for record in iter_cases(w, specs=parsed_specs, random_count=random_count, seed=seed):
            print(json.dumps(record, ensure_ascii=True, sort_keys=True))


def _glibc_alternate_g_carry(fmt: str, expected: str, actual: str) -> bool:
    """glibc drops the kept zeros when `%#g` rounding carries into a new digit (999999.5 -> 1.e+06).

    C11 7.21.6.1 keeps trailing zeros under `#`, and CPython's `'%#g' % 999999.5` gives
    1.00000e+06, so only this exact zero-stripped form is accepted as a glibc difference.
    """
    spec = parse_format_spec(fmt)
    if not spec.alt or spec.conversion not in "gG":
        return False
    mantissa, marker, exponent = expected.strip().partition("eE"[spec.conversion == "G"])
    # A carry past the last kept digit always leaves 1.000... in exponent form.
    if not marker or mantissa.lstrip("+- ").rstrip("0") != "1.":
        return False
    stripped = mantissa.rstrip("0") + marker + exponent
    return stripped != expected.strip() and actual.strip() == stripped


def compare_glibc() -> None:
    import ctypes
    import locale

    locale.setlocale(locale.LC_NUMERIC, "C")
    libc = ctypes.CDLL(None)
    libc.gnu_get_libc_version.restype = ctypes.c_char_p
    version = libc.gnu_get_libc_version().decode()
    snprintf = libc.snprintf
    snprintf.argtypes = (ctypes.c_char_p, ctypes.c_size_t, ctypes.c_char_p)
    snprintf.restype = ctypes.c_int
    buf = ctypes.create_string_buffer(4500)
    total = signs = carries = failed = 0
    for width in FORMATS:
        for case in iter_cases(width):
            total += 1
            value = bits_to_float(case["bits"], width)
            fmt = case["format"]
            size = snprintf(buf, len(buf), fmt.encode(), ctypes.c_double(value))
            if not 0 <= size < len(buf):
                raise RuntimeError(f"snprintf returned {size}")
            actual = buf.value.decode("ascii")
            if actual == case["expected"]:
                continue
            if case["kind"] == "nan" and case["bits"] >> (width - 1):
                spec = parse_format_spec(fmt)
                token = "NAN" if spec.conversion.isupper() else "nan"
                if actual == _apply_width("-", token, spec, False):
                    signs += 1
                    continue
            if _glibc_alternate_g_carry(fmt, case["expected"], actual):
                carries += 1
                continue
            failed += 1
            if failed <= 20:
                print(f'f{width} {case["bits_hex"]} {fmt}: expected {case["expected"]!r}, got {actual!r}')
    print(f"glibc {version}: {total} cases, {signs} NaN sign differences, "
          f"{carries} %#g carry differences, {failed} mismatches")
    if failed:
        raise SystemExit(1)


def _build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="run handwritten self-tests and exit",
    )
    sub = parser.add_subparsers(dest="command")

    sub.add_parser("glibc", help="compare the default cases with glibc snprintf on Linux")
    sub.add_parser("selftest", help="run handwritten self-tests and exit")

    for name, help_text in (
        ("values", "emit JSONL float value set (fixed boundaries, halfways, seeded random)"),
        ("cases", "emit JSONL value x format-spec test cases with expected C11 output"),
    ):
        p = sub.add_parser(name, help=help_text)
        p.add_argument("--width", choices=("32", "64", "both"), default="both")
        p.add_argument("--random-count", type=int, default=100)
        p.add_argument("--seed", type=lambda v: int(v, 0), default=SEED)
        if name == "cases":
            p.add_argument(
                "--format",
                dest="formats",
                action="append",
                help="format specifier to include (repeatable; defaults to curated matrix)",
            )

    fmt_p = sub.add_parser("format", help="format a single float value or raw IEEE bit pattern")
    fmt_p.add_argument("spec", help="C11 float format specifier (e.g. '%%.2f')")
    fmt_p.add_argument("--width", type=int, choices=(32, 64), default=64)
    val_group = fmt_p.add_mutually_exclusive_group(required=True)
    val_group.add_argument("--value", type=float, help="floating-point value")
    val_group.add_argument("--bits", help="raw IEEE 754 bit pattern in hexadecimal")

    return parser


def main(argv: Sequence[str] | None = None) -> None:
    parser = _build_parser()
    args = parser.parse_args(argv)

    if args.self_test or args.command == "selftest":
        self_test()
        print("PASS handwritten rounding, zero/NaN/inf flags, f32 widening and extreme precision checks")
        return

    if args.command == "glibc":
        self_test()
        compare_glibc()
        return

    if args.command == "format":
        bits = int(args.bits, 16) if args.bits is not None else float_to_bits(args.value, args.width)
        print(format_float(bits, args.width, args.spec))
        return

    if args.command == "values":
        self_test()
        _emit_values(_selected_widths(args.width), args.random_count, args.seed)
        return

    if args.command == "cases":
        self_test()
        _emit_cases(_selected_widths(args.width), args.formats, args.random_count, args.seed)
        return

    # Default (no subcommand): run self-test and emit the value set JSONL.
    self_test()
    _emit_values((32, 64), 100, SEED)


if __name__ == "__main__":
    main(sys.argv[1:])
