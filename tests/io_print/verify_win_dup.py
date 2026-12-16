"""Build the Windows CRT probe and check both redirected streams byte for byte."""

import os
import shutil
import subprocess
import sys
import tempfile
from itertools import product
from pathlib import Path

sys.dont_write_bytecode = True
import run

SOURCE = Path(__file__).resolve().with_name("driver.c")
ROOT = Path.home() / "AI-Temp" / "work" / "io-print-2-1"
EXPECTED = {
    ("text", "ok"): b"pre\r\nmid\npost\r\n",
    ("text", "fail"): b"pre\r\npost\r\n",
    ("binary", "ok"): b"pre\nmid\npost\n",
    ("binary", "fail"): b"pre\npost\n",
}


def builds():
    for compiler in ("gcc", "clang"):
        env = run.compiler_env_for_binary(compiler)
        if env is None:
            raise FileNotFoundError(compiler)
        for std, opt in product(run.GCC_CLANG_STDS, run.GCC_CLANG_OPTS):
            flags = [f"-std={std}", f"-{opt}", "-Wall", "-Wextra", "-Wpedantic", "-Wunused", "-Werror"]
            yield [compiler, *flags, str(SOURCE), "-o", "driver.exe"], env

    env, detail = run.load_msvc_env()
    if env is None:
        raise RuntimeError(detail)
    path = next(value for key, value in env.items() if key.upper() == "PATH")
    cl = shutil.which("cl.exe", path=path)
    if not cl:
        raise FileNotFoundError(f"cl.exe after {detail}")
    for opt in run.MSVC_OPTS:
        yield [cl, "/nologo", "/std:c11", f"/{opt}", "/W4", "/WX", str(SOURCE)], env


def capture(args, directory, sink):
    if sink == "pipe":
        proc = subprocess.run(args, cwd=directory, capture_output=True, timeout=10)
        return proc.returncode, proc.stdout, proc.stderr
    out, err = directory / "stdout.bin", directory / "stderr.bin"
    with out.open("wb") as stdout, err.open("wb") as stderr:
        proc = subprocess.run(args, cwd=directory, stdout=stdout, stderr=stderr, timeout=10)
    return proc.returncode, out.read_bytes(), err.read_bytes()


def verify(directory):
    cases = 0
    for command, env in builds():
        print(subprocess.list2cmdline(command), flush=True)
        exe = directory / "driver.exe"
        exe.unlink(missing_ok=True)
        subprocess.run(command, cwd=directory, env=env, check=True, timeout=120)
        for stream, sink, key in product(("stdout", "stderr"), ("pipe", "file"), EXPECTED):
            mode, action = key
            expected = EXPECTED[key]
            outputs = (expected, b"") if stream == "stdout" else (b"", expected)
            actual = capture([exe, stream, mode, action], directory, sink)
            code, out, err = actual
            print(stream, sink, mode, action, f"exit={code} stdout={out.hex()} stderr={err.hex()}")
            wanted = (int(action == "fail"), *outputs)
            if actual != wanted:
                raise RuntimeError(f"expected {wanted!r}, got {actual!r}")
            cases += 1
    print(f"PASS {cases} cases")


def main():
    if os.name != "nt":
        raise SystemExit("Windows CRT required")
    ROOT.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=ROOT) as tmp:
        tempfile.tempdir = tmp
        os.environ.update(TEMP=tmp, TMP=tmp, TMPDIR=tmp)
        verify(Path(tmp))


if __name__ == "__main__":
    main()
