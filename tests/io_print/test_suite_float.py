"""Contracts for float suite registration and independent evidence counts."""
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
from types import SimpleNamespace
import matrix
import suite
import verify_float

class FloatSuiteTests(unittest.TestCase):
    def exercise(self, fault=None):
        calls = []
        def stage(name, count):
            def check(directory, full=True, **kwargs):
                calls.append((name, kwargs))
                results = {"-".join(c): count for c in matrix.configurations()}
                if fault == (name, "count"):
                    results[next(iter(results))] -= 1
                if fault == (name, "missing"):
                    results.pop(next(iter(results)))
                (directory / "results.json").write_text(json.dumps(results), encoding="utf-8")
            return check
        def docs(directory):
            directory.mkdir()
            examples = [{"rejected": True}] * suite.docs.EXPECTED_REJECTED_EXAMPLES + [
                {"configurations": {"-".join(c): 1 for c in matrix.configurations()}}
                for _ in range(suite.docs.EXPECTED_ACCEPTED_EXAMPLES)]
            if fault == ("docs", "rejected"):
                examples[0] = examples[-1]
            if fault == ("docs", "extra"):
                examples.append(examples[-1])
            if fault == ("docs", "count"):
                examples.pop()
            if fault == ("docs", "missing"):
                examples[-1]["configurations"].pop(next(iter(examples[-1]["configurations"])))
            (directory / "results.json").write_text(json.dumps(examples), encoding="utf-8")
        def failures(directory, full):
            for name, count in (("inject", 26), ("trap", 4)):
                child = directory / name
                child.mkdir()
                stage(name, count)(child)
        def bytes_stage(directory, full):
            stage("bytes", 770)(directory)
            child = directory / "only-c"
            child.mkdir()
            stage("only-c", 1)(child)
        temp_root = Path.home() / "AI-Temp/work"
        temp_root.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=temp_root) as tmp:
            with patch.object(suite.verify_bytes, "verify", bytes_stage), \
                 patch.object(suite.verify_traits, "verify", stage("traits", 39)), \
                 patch.object(suite.verify_os_interop, "verify", stage("interop", 40 if suite.os.name == "nt" else 4)), \
                 patch.object(suite.verify_float, "verify", stage("float", 68)), \
                 patch.object(suite.verify_float_locale, "verify", stage("float-locale", 4)), \
                 patch.object(suite.verify_failures, "run_checks", failures), \
                 patch.object(suite.docs, "main", docs):
                self.assertEqual(suite.native(Path(tmp)), len(matrix.configurations()))
        self.assertEqual([name for name, _ in calls].count("float"), 1)
        self.assertEqual([name for name, _ in calls].count("float-locale"), 1)
        locale_args = next(kwargs for name, kwargs in calls if name == "float-locale")
        self.assertEqual(locale_args.get("generate_locale", False),
                         suite.os.name != "nt" and "WSL_DISTRO_NAME" in suite.os.environ)

    def test_registered(self):
        self.exercise()

    def test_independent_count_and_missing(self):
        for name in ("float", "float-locale", "docs"):
            for fault in ("count", "missing"):
                with self.subTest(stage=name, fault=fault), self.assertRaises(RuntimeError):
                    self.exercise((name, fault))

    def test_document_rejection_and_extra_record(self):
        for fault in ("rejected", "extra"):
            with self.subTest(fault=fault), self.assertRaises(RuntimeError):
                self.exercise(("docs", fault))

    def test_one_byte(self):
        with self.assertRaises(RuntimeError):
            verify_float.check_result(SimpleNamespace(returncode=0, stdout=b"0.1", stderr=b""),
                                      (0, b"0.0", b""), "one byte")

if __name__ == "__main__":
    unittest.main()
