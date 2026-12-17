"""Build a standalone stdin probe and exercise the runner with real pipes."""

import os
from pathlib import Path
import subprocess
import tempfile
import unittest

from stdin_runner import check


class StdinRunnerTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        tmp = tempfile.TemporaryDirectory(prefix="io-input-test-")
        cls.addClassCleanup(tmp.cleanup)
        cls.exe = Path(tmp.name) / ("probe.exe" if os.name == "nt" else "probe")
        source = Path(__file__).resolve().with_name("stdin_helper.c")
        subprocess.run([os.environ.get("CC", "gcc"), "-std=c11", "-O2", "-Wall", "-Wextra",
                        "-Wpedantic", "-Wunused", "-Werror", "-o", cls.exe, source],
                       cwd=tmp.name, check=True, timeout=180)

    def test_binary_pipe(self):
        check(self.exe, b"\x1a\r\x00\xff\xc3\r\nA", b"1a0d00ffc30d0a41")

    def test_more_than_pipe_capacity(self):
        data = bytes(range(256)) * 512
        check(self.exe, data, data.hex().encode("ascii"))

    def test_eof(self):
        check(self.exe)

    def test_read_failure(self):
        check(self.exe, unreadable=True, code=1, stderr=b"read failed")

    def test_prompt_before_input(self):
        check(self.exe, b"42\n", b"value? 34320a", args=("value? ",), prompt=b"? ")

    def test_missing_prompt_times_out(self):
        with self.assertRaises(subprocess.TimeoutExpired):
            check(self.exe, b"42\n", prompt=b"? ", timeout=1)

    def test_mismatches(self):
        for options in (dict(expected=b"x"), dict(stderr=b"x"), dict(code=1)):
            with self.subTest(options=options), self.assertRaises(AssertionError):
                check(self.exe, **options)


if __name__ == "__main__":
    unittest.main()
