"""Exercise the real capture and comparison paths with a tiny fake compiler."""
import contextlib
import io
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import baseline


class BaselineTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.compiler = self.root / "compiler"
        self.compiler.write_bytes(b"test")
        self.start = self.root / "start"
        self.output = self.root / "candidate"
        self.base = baseline.helpers(baseline.REPO)
        self.c = b"int i;\n"
        self.header = b"extern int i;\n"
        self.enterContext(patch.object(self.base.fb, "execute", self.execute))
        cases = [baseline.case("one", "fn main() {}\n")]
        self.base.materialize(self.root, self.start / "inputs", cases)
        expected = baseline.observe(self.base, self.compiler, self.start / "inputs", cases,
                                    self.start / "expected", self.start / "commands.jsonl")
        self.manifest = dict(schema=1, revision=baseline.START, cases=cases, expected=expected,
                             inputs=self.base.fb.inventory(self.start / "inputs"))
        path = self.start / "manifest.json"
        self.base.fb.save_json(path, self.manifest)
        (self.start / "manifest.sha256").write_text(self.base.fb.digest(path.read_bytes()))

    def execute(self, command, directory, log):
        if "--emit-header" in command:
            command[-1].write_bytes(self.header)
        return subprocess.CompletedProcess(command, 0, self.c, b"")

    def compare(self):
        with contextlib.redirect_stdout(io.StringIO()):
            return baseline.check(self.start, self.compiler, self.output)

    def test_identical(self):
        self.assertEqual(self.compare(), 0)

    def test_changed_frozen_byte(self):
        for filename in ("generated.c", "cytlus_exports.h"):
            with self.subTest(filename=filename):
                path = self.start / "expected/header/one" / filename
                original = path.read_bytes()
                path.write_bytes(b"!" + original[1:])
                with self.assertRaisesRegex(ValueError, "frozen output"):
                    self.compare()
                path.write_bytes(original)

    def test_changed_candidate_c_byte(self):
        self.c = b"int j;\n"
        self.assertEqual(self.compare(), 1)

    def test_changed_candidate_header_byte(self):
        self.header = b"extern int j;\n"
        self.assertEqual(self.compare(), 1)

    def test_missing_frozen_input(self):
        (self.start / "inputs/one/main.cyt").unlink()
        with self.assertRaisesRegex(ValueError, "missing"):
            self.compare()

    def test_missing_candidate_input(self):
        with patch("baseline.shutil.copytree", return_value=None):
            with self.assertRaisesRegex(RuntimeError, "input file is missing"):
                self.compare()


if __name__ == "__main__":
    unittest.main()
