"""Run with python3 -B tests/io_input/test_int_reference.py."""

from collections import Counter
import unittest

from int_reference import cases, parse


class ReferenceTest(unittest.TestCase):
    def test_format(self):
        for data in (b"1_000", "１２".encode(), b"1\x002", b"1 2", b"- 5", b"12x",
                     b"0x10", b"1,000", b"+-1", b"", b" ", b"+", b"-", "\u30001".encode()):
            self.assertEqual(parse("i64", data), ("Invalid", None), data)
        for data in (b"-0", b" -1 ", b"-18446744073709551616"):
            self.assertEqual(parse("u64", data), ("Invalid", None), data)
        self.assertEqual(parse("i8", b"-0"), ("Ok", 0))
        self.assertEqual(parse("i8", b"0" * 30 + b"1"), ("Ok", 1))
        self.assertEqual(parse("u8", b" \t\n\v\f\r+007\r\f\v\n\t "), ("Ok", 7))

    def test_long_inputs(self):
        self.assertEqual(parse("u64", b"99999999999999999999x"), ("Invalid", None))
        self.assertEqual(parse("i8", b"9" * 5000 + b"x"), ("Invalid", None))
        self.assertEqual(parse("u64", b"9" * 5000), ("OutOfRange", None))
        self.assertEqual(parse("i8", b"-" + b"0" * 5000 + b"1"), ("Ok", -1))

    def test_matrix(self):
        items = list(cases())
        results = {(c.target, c.data): (c.kind, c.value) for c in items}
        self.assertEqual(len(results), len(items))
        bounds = {
            "i8": (-128, 127), "i16": (-32768, 32767),
            "i32": (-2147483648, 2147483647),
            "i64": (-9223372036854775808, 9223372036854775807),
            "u8": (0, 255), "u16": (0, 65535),
            "u32": (0, 4294967295), "u64": (0, 18446744073709551615),
        }
        self.assertEqual(Counter(c.target for c in items), {t: 39 for t in bounds})
        for target, (low, high) in bounds.items():
            with self.subTest(target=target):
                for value in (low, low + 1, high - 1, high):
                    self.assertEqual(results[target, str(value).encode()], ("Ok", value))
                below = "Invalid" if low == 0 else "OutOfRange"
                self.assertEqual(results[target, str(low - 1).encode()], (below, None))
                self.assertEqual(results[target, str(high + 1).encode()], ("OutOfRange", None))
                self.assertEqual(results[target, b"9" * 100], ("OutOfRange", None))
                self.assertEqual(results[target, b"9" * 20 + b"x"], ("Invalid", None))
                self.assertEqual(results[target, b"-0"], ("Invalid", None) if low == 0 else ("Ok", 0))
                for space in (b" ", b"\t", b"\n", b"\v", b"\f", b"\r"):
                    self.assertEqual(results[target, space + b"5"], ("Ok", 5))
                    self.assertEqual(results[target, b"5" + space], ("Ok", 5))

    def test_outputs(self):
        rows = {(c.target, c.data): c for c in cases()}
        nul = rows["u8", b"1\x002"]
        self.assertEqual(nul.record(), {"type": "u8", "input_hex": "310032",
                                        "kind": "Invalid", "value": None})
        self.assertIn(r'"\x31\x00\x32", 3, INT_INVALID', nul.c_row())
        self.assertIn("INT64_MIN", rows["i64", b"-9223372036854775808"].c_row())
        maximum = rows["u64", b"18446744073709551615"]
        self.assertEqual(maximum.record()["value"], 18446744073709551615)
        self.assertIn("UINT64_C(18446744073709551615)", maximum.c_row())


if __name__ == "__main__":
    unittest.main()
