"""Negative controls for the io-input suite, through its ordinary entry point."""

from contextlib import redirect_stdout, redirect_stderr
import io
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import stdin_runner
import suite


class SuiteTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.output = Path(tmp.name) / "evidence"
        self.enterContext(patch.object(suite, "references"))
        self.enterContext(patch.object(suite.matrix.run, "git_rev_head", return_value="test"))

    def fails(self, message):
        with redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
            code = suite.main(["--compiler", __file__, "--evidence-dir", str(self.output)])
        self.assertEqual(code, 1)
        summary = json.loads((self.output / "summary.json").read_text(encoding="utf-8"))
        self.assertEqual((summary["returncode"], summary["passed"]), (1, 0))
        self.assertIn(message, (self.output / "failure.log").read_text(encoding="utf-8"))

    def test_missing_configuration(self):
        with patch.object(suite.matrix, "configurations", return_value=sorted(suite.CONFIGS)[1:]):
            self.fails("incomplete configuration list")

    def test_duplicate_in_place_of_required_configuration(self):
        configs = sorted(suite.CONFIGS)
        configs[0] = configs[-1]
        with patch.object(suite.matrix, "configurations", return_value=configs):
            self.fails("incomplete configuration list")

    def stub_builds(self, programs):
        self.enterContext(patch.object(suite.clients, "compile_clients", return_value=programs))
        self.enterContext(patch.object(suite.clients, "build", return_value=Path(__file__)))
        self.enterContext(patch.object(suite.runtime, "verify_reads",
                                       side_effect=lambda d, c, n: n.update(builds=6, runs=649)))
        self.enterContext(patch.object(suite.runtime, "verify_parse"))

    def test_missing_client(self):
        self.stub_builds({})
        self.fails("incomplete client checks")

    def test_one_wrong_byte(self):
        self.stub_builds({"sum": self.output})
        result = subprocess.CompletedProcess([], 0, b"12", b"")
        real = stdin_runner.check

        def changed(exe, data, expected, **kwargs):
            self.assertEqual(expected, b"12")
            return real(exe, data, b"13", **kwargs)

        with patch.object(stdin_runner, "_pipe", return_value=result), \
             patch.object(suite.clients, "check", side_effect=changed):
            self.fails("AssertionError: (")


if __name__ == "__main__":
    unittest.main()
