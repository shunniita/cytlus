"""Negative controls for native coverage and the two raw byte streams."""

import unittest

import suite
from verify_formats import compare


class SuiteTests(unittest.TestCase):
    def setUp(self):
        configs = suite.Configurations().items
        self.first = configs[0]
        self.results = {stage: dict.fromkeys(configs, count) for stage, count in suite.CASES.items()}
        self.results["formats"] = {(config, locale): 97944 for config in configs
                                   for locale in ("C", suite.LOCALE)}
        suite.validate(self.results)

    def test_missing_configuration(self):
        del self.results["codegen"][self.first]
        with self.assertRaisesRegex(RuntimeError, "incomplete codegen"):
            suite.validate(self.results)

    def test_missing_locale(self):
        del self.results["formats"][self.first, suite.LOCALE]
        with self.assertRaisesRegex(RuntimeError, "incomplete formats"):
            suite.validate(self.results)

    def test_short_run(self):
        self.results["float"][self.first] -= 1
        with self.assertRaisesRegex(RuntimeError, "incomplete float"):
            suite.validate(self.results)

    def test_one_byte(self):
        rows = [{"expected_hex": "302e31"}]
        for stream in ("printf", "sprintf"):
            with self.subTest(stream=stream), self.assertRaisesRegex(AssertionError, stream):
                compare(rows, stream, b"A%\x007\n0,1\n", b"A%\x007\n0.1\n")


if __name__ == "__main__":
    unittest.main()
