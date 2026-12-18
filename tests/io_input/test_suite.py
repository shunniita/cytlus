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

    def test_float_groups_missing_duplicate_and_unrun(self):
        records = [{"group": name, "returncode": 0, "status": "passed",
                    "inputs": 1} for name in suite.FLOAT_GROUPS]
        suite.validate_float_records(records)
        for changed in (records[:-1], [records[-1], *records[1:]],
                        [{**row, "status": "unrun"} for row in records],
                        [{**row, "inputs": 0} for row in records]):
            with self.assertRaises(RuntimeError):
                suite.validate_float_records(changed)

    def test_missing_locale_continues_other_groups(self):
        calls = []
        def action(name):
            calls.append(name)
            if name == "locale":
                raise SystemExit(3)
            return {"inputs": 1}
        records = suite.run_float_groups(self.output, {
            name: lambda name=name: action(name) for name in suite.FLOAT_GROUPS})
        self.assertEqual(calls, list(suite.FLOAT_GROUPS))
        self.assertEqual(next(r for r in records if r["group"] == "locale")["status"], "unrun")
        with self.assertRaises(RuntimeError):
            suite.validate_float_records(records)

    def test_locale_failure_reaches_main_summary(self):
        config = ("gcc", "c11", "O0")
        observed = []
        def action(name):
            observed.append(name)
            if name == "locale":
                raise SystemExit(3)
            return {"inputs": 1}
        with patch.object(suite, "CONFIGS", {config}), \
             patch.object(suite.matrix, "configurations", return_value=[config]), \
             patch.object(suite.runtime, "self_check"), \
             patch.object(suite.runtime, "parse_cases"), \
             patch.object(suite.clients, "compile_clients"), \
             patch.object(suite, "verify_config", return_value={"builds": 6, "runs": 649}), \
             patch.object(suite.floats, "compile_float_clients"), \
             patch.object(suite.floats, "compile_roundtrip"), \
             patch.object(suite.floats, "compile_minimal"), \
             patch.object(suite, "float_actions", return_value={
                 name: lambda name=name: action(name) for name in suite.FLOAT_GROUPS}):
            self.fails("missing configuration results")
        summary = json.loads((self.output / "summary.json").read_text(encoding="utf-8"))
        rows = summary["configurations"]["gcc-c11-O0"]["groups"]
        self.assertEqual(observed, list(suite.FLOAT_GROUPS))
        self.assertEqual([r["status"] for r in rows],
                         ["passed", "unrun", "passed", "passed", "passed", "passed"])
        self.assertEqual(rows[1]["returncode"], 3)

    def test_nonzero_group_exit_is_preserved(self):
        def failure():
            raise subprocess.CalledProcessError(17, ["driver"])
        rows = suite.run_float_groups(self.output, {
            name: failure if name == "unit" else lambda: {"inputs": 1}
            for name in suite.FLOAT_GROUPS})
        self.assertEqual(rows[0]["returncode"], 17)
        with self.assertRaises(RuntimeError):
            suite.validate_float_records(rows)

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
