"""Run with python3 tests/io_printf/test_int_text_reference.py."""

from collections import Counter
from dataclasses import replace
import unittest

from int_text_reference import Case, agrees, cases, integer, text


class ReferenceTest(unittest.TestCase):
    def test_integer(self):
        self.assertEqual(integer(-(1 << 63), "i"), b"-9223372036854775808")
        self.assertEqual(integer((1 << 64) - 1, "u"), b"18446744073709551615")
        self.assertEqual(integer(0, "d", " +", 2, 0), b" +")
        self.assertEqual(integer(-1, "d", "+ 0", 8, 3), b"    -001")
        self.assertEqual(integer(1, "d", "0- +", 4), b"+1  ")
        self.assertEqual(integer(0, "o", "#", 0, 0), b"0")
        self.assertEqual(integer(8, "o", "#", 0, 3), b"010")
        self.assertEqual(integer(8, "o", "#"), b"010")
        self.assertEqual(integer(0, "x", "#", 0, 0), b"")
        self.assertEqual(integer(0, "X", "#"), b"0")
        self.assertEqual(integer(250, "X", "#0", 7), b"0X000FA")

    def test_text(self):
        self.assertEqual(text("a\0日", "-", 5, 4), b"a\0   ")
        self.assertEqual(text("a\0日", "", 6, 5), b" a\0\xe6\x97\xa5")
        for cut in (1, 2, 3):
            self.assertEqual(text("😀", "", 2, cut), b"  ")
        self.assertEqual(text("😀", "-", 2, 4), b"\xf0\x9f\x98\x80")

    def test_matrix(self):
        counts = Counter()
        seen = set()
        allowed = {"d": "-+ 0", "i": "-+ 0", "u": "-0", "s": "-",
                   "x": "-#0", "X": "-#0", "o": "-#0"}
        for case in cases():
            conv = case.fmt[-1]
            self.assertFalse(set(case.flags) - set(allowed[conv]))
            counts[conv] += 1
            seen.add((case.kind, case.value, case.fmt))
        self.assertEqual(counts, dict(d=26880, i=26880, u=4032, x=8064, X=8064, o=8064, s=1176))
        self.assertEqual(len(seen), sum(counts.values()))
        self.assertIn(("i8", 0, "%.i"), seen)
        self.assertIn(("u64", 0, "%#.0o"), seen)
        self.assertIn(("str", "日本", "%-8.4s"), seen)

    def test_known_differences_do_not_hide_wrong_bytes(self):
        examples = [
            ("python", Case("u8", 8, "%#o", "#", 0, None, b"010"), b"0o10"),
            ("python", Case("i8", 0, "%.d", "", 0, 0, b""), b"0"),
            ("python", Case("i8", 1, "%08.3d", "0", 8, 3, b"     001"), b"00000001"),
            ("python", Case("u8", 0, "%#x", "#", 0, None, b"0"), b"0x0"),
            ("python", Case("str", "日", "%.1s", "", 0, 1, b""), b"\xe6\x97\xa5"),
            ("glibc", Case("str", "a\0b", "%s", "", 0, None, b"a\0b"), b"a"),
            ("glibc", Case("str", "日", "%.1s", "", 0, 1, b""), b"\xe6"),
        ]
        for backend, case, actual in examples:
            self.assertTrue(agrees(case, backend, actual))
            self.assertFalse(agrees(replace(case, expected=actual), backend, actual))


if __name__ == "__main__":
    unittest.main()
