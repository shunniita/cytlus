#!/usr/bin/env python3
"""io-print の UTF-8 境界例と期待値（要件 3.1〜3.3）。

各ケースは `buffer[start:end]` を検証対象とする。範囲外のバイトは検証に含めない。
`python3 utf8_fixtures.py` で、独立した厳密検証器と標準の strict 復号の両方が
手書きの判定・期待出力と一致することを確かめる。
"""

from __future__ import annotations

import sys
from dataclasses import dataclass

NEWLINES = {"Lf": b"\n", "CrLf": b"\r\n"}
POSITIONS = ("head", "middle", "tail")
INVALID_CATEGORIES = ("truncated", "lone_continuation", "overlong", "surrogate", "out_of_range")


@dataclass(frozen=True)
class Utf8Case:
    id: str
    category: str
    position: str | None
    buffer: bytes
    start: int
    end: int
    valid: bool
    expected_stdout_no_nl: bytes
    # None は「本文の後ろに選んだ改行を1個付ける」。不正時は改行も含めて b""。
    expected_stdout_with_nl: bytes | None
    expected_error: str | None = None

    @property
    def data(self) -> bytes:
        return self.buffer[self.start:self.end]

    def expected_with_newline(self, newline: bytes) -> bytes:
        if self.expected_stdout_with_nl is not None:
            return self.expected_stdout_with_nl
        return self.expected_stdout_no_nl + newline


def _valid(id: str, category: str, buffer: bytes, start: int = 0, end: int | None = None) -> Utf8Case:
    end = len(buffer) if end is None else end
    return Utf8Case(id, category, None, buffer, start, end, True, buffer[start:end], None)


def _invalid(id: str, category: str, position: str, buffer: bytes, start: int, end: int) -> Utf8Case:
    return Utf8Case(id, category, position, buffer, start, end, False, b"", b"", "InvalidUtf8")


def _cp(code_point: int) -> bytes:
    return chr(code_point).encode("utf-8")


VALID_CASES: tuple[Utf8Case, ...] = (
    _valid("empty", "empty", b""),
    _valid("empty-range-in-invalid-buffer", "empty", b"\xff\xfe", 1, 1),
    _valid("nul-only", "nul", b"\x00"),
    _valid("nul-head-middle-tail", "nul", b"\x00a\x00b\x00"),
    _valid("ascii-bounds", "ascii", b"\x00\x7f"),
    _valid("japanese", "japanese", "こんにちは、世界".encode("utf-8")),
    _valid("japanese-mixed-ascii-nul", "japanese", "a日本\x00語z".encode("utf-8")),
    _valid("2byte-min-U+0080", "2byte", _cp(0x80)),
    _valid("2byte-max-U+07FF", "2byte", _cp(0x7FF)),
    _valid("3byte-min-U+0800", "3byte", _cp(0x800)),
    _valid("3byte-below-surrogates-U+D7FF", "3byte", _cp(0xD7FF)),
    _valid("3byte-above-surrogates-U+E000", "3byte", _cp(0xE000)),
    _valid("3byte-max-U+FFFF", "3byte", _cp(0xFFFF)),
    _valid("4byte-min-U+10000", "4byte", _cp(0x10000)),
    _valid("4byte-max-U+10FFFF", "4byte", _cp(0x10FFFF)),
    _valid("all-boundaries-concatenated", "mixed",
           b"".join(_cp(c) for c in (0x00, 0x7F, 0x80, 0x7FF, 0x800, 0xD7FF, 0xE000, 0xFFFF, 0x10000, 0x10FFFF))),
    # 範囲外にだけ不正列があり、指定範囲は妥当。
    _valid("outside-invalid-before", "outside_range", b"\xff" + "日本".encode("utf-8"), 1),
    _valid("outside-invalid-after", "outside_range", "日本".encode("utf-8") + b"\xe3\x81", 0, 6),
    _valid("outside-invalid-both", "outside_range", b"\x80\xc0\x80ok\x00\xf0\x9f\x98", 3, 6),
    _valid("outside-split-chars", "outside_range", "あいう".encode("utf-8")[1:7], 2, 5),
)

_BAD_SEQUENCES: dict[str, tuple[tuple[str, bytes], ...]] = {
    "truncated": (
        ("2of2-missing1", b"\xc3"),
        ("3-missing1", b"\xe3\x81"),
        ("3-missing2", b"\xe3"),
        ("4-missing1", b"\xf0\x9f\x98"),
        ("4-missing2", b"\xf0\x9f"),
        ("4-missing3", b"\xf0"),
    ),
    "lone_continuation": (("80", b"\x80"), ("bf", b"\xbf")),
    "overlong": (
        ("c0-80", b"\xc0\x80"),
        ("c1-bf", b"\xc1\xbf"),
        ("e0-80-80", b"\xe0\x80\x80"),
        ("e0-9f-bf", b"\xe0\x9f\xbf"),
        ("f0-80-80-80", b"\xf0\x80\x80\x80"),
        ("f0-8f-bf-bf", b"\xf0\x8f\xbf\xbf"),
    ),
    "surrogate": (("U+D800", b"\xed\xa0\x80"), ("U+DFFF", b"\xed\xbf\xbf")),
    "out_of_range": (
        ("U+110000", b"\xf4\x90\x80\x80"),
        ("f5-80-80-80", b"\xf5\x80\x80\x80"),
        ("fe", b"\xfe"),
        ("ff", b"\xff"),
    ),
}


def _build_invalid_cases() -> tuple[Utf8Case, ...]:
    cases = []
    # 範囲外の [ ] は妥当な ASCII。不正の原因は指定範囲の内側だけにある。
    for category, sequences in _BAD_SEQUENCES.items():
        for name, bad in sequences:
            bodies = {
                "head": bad + b"ok",
                "middle": "あ".encode("utf-8") + bad + b"ok",
                "tail": b"ok" + bad,
            }
            for position, body in bodies.items():
                buffer = b"[" + body + b"]"
                cases.append(_invalid(f"{category}-{name}-{position}", category, position,
                                      buffer, 1, len(buffer) - 1))
    # バッファ上は完全な文字を、指定範囲の端が切る。
    full = "あ".encode("utf-8")
    cases.append(_invalid("truncated-by-range-end-tail", "truncated", "tail", b"ok" + full, 0, 4))
    cases.append(_invalid("lone_continuation-by-range-start-head", "lone_continuation", "head", full + b"ok", 1, 5))
    return tuple(cases)


INVALID_CASES = _build_invalid_cases()
ALL_CASES: tuple[Utf8Case, ...] = VALID_CASES + INVALID_CASES


def strict_utf8_valid(data: bytes) -> bool:
    """RFC 3629 の厳密検証。標準ライブラリの復号に依存しない。"""
    i, n = 0, len(data)
    while i < n:
        b0 = data[i]
        if b0 <= 0x7F:
            i += 1
            continue
        if 0xC2 <= b0 <= 0xDF:
            need, lo, hi = 1, 0x80, 0xBF
        elif b0 == 0xE0:
            need, lo, hi = 2, 0xA0, 0xBF
        elif b0 == 0xED:
            need, lo, hi = 2, 0x80, 0x9F
        elif 0xE1 <= b0 <= 0xEF:
            need, lo, hi = 2, 0x80, 0xBF
        elif b0 == 0xF0:
            need, lo, hi = 3, 0x90, 0xBF
        elif b0 == 0xF4:
            need, lo, hi = 3, 0x80, 0x8F
        elif 0xF1 <= b0 <= 0xF3:
            need, lo, hi = 3, 0x80, 0xBF
        else:
            return False
        if n - i - 1 < need:
            return False
        if not lo <= data[i + 1] <= hi:
            return False
        for k in range(2, need + 1):
            if not 0x80 <= data[i + k] <= 0xBF:
                return False
        i += need + 1
    return True


def _stdlib_valid(data: bytes) -> bool:
    try:
        data.decode("utf-8", errors="strict")
    except UnicodeDecodeError:
        return False
    return True


def verify_fixtures(cases: tuple[Utf8Case, ...] = ALL_CASES) -> list[str]:
    errors = []
    seen = set()
    for case in cases:
        if case.id in seen:
            errors.append(f"{case.id}: duplicate id")
        seen.add(case.id)
        if not 0 <= case.start <= case.end <= len(case.buffer):
            errors.append(f"{case.id}: range out of buffer")
            continue
        data = case.data
        mine, std = strict_utf8_valid(data), _stdlib_valid(data)
        if not mine == std == case.valid:
            errors.append(f"{case.id}: valid={case.valid} strict={mine} stdlib={std} data={data.hex(' ')}")
        expected = data if case.valid else b""
        if case.expected_stdout_no_nl != expected:
            errors.append(f"{case.id}: expected_stdout_no_nl mismatch")
        for nl in NEWLINES.values():
            if case.expected_with_newline(nl) != (expected + nl if case.valid else b""):
                errors.append(f"{case.id}: expected_stdout_with_nl mismatch for {nl!r}")
        if case.valid != (case.expected_error is None) or (not case.valid and case.expected_error != "InvalidUtf8"):
            errors.append(f"{case.id}: expected_error mismatch")
        if case.category == "outside_range" and strict_utf8_valid(case.buffer):
            errors.append(f"{case.id}: buffer must be invalid outside the range")

    invalid = [c for c in cases if not c.valid]
    for category in INVALID_CATEGORIES:
        for position in POSITIONS:
            if not any(c.category == category and c.position == position for c in invalid):
                errors.append(f"missing invalid case: {category}/{position}")
    for category in ("empty", "nul", "ascii", "japanese", "2byte", "3byte", "4byte", "outside_range"):
        if not any(c.valid and c.category == category for c in cases):
            errors.append(f"missing valid case: {category}")
    return errors


def main() -> int:
    errors = verify_fixtures()
    for error in errors:
        print(f"FAIL {error}")
    valid = sum(c.valid for c in ALL_CASES)
    print(f"cases={len(ALL_CASES)} valid={valid} invalid={len(ALL_CASES) - valid}")
    for category in INVALID_CATEGORIES:
        print(f"  invalid/{category}={sum(1 for c in INVALID_CASES if c.category == category)}")
    print("FAIL" if errors else "PASS")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
