"""Run from Windows with WSL. Only the test compiler entry selects bundled io."""

import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
import verify_runtime as runtime

ROOT = Path.home() / "AI-Temp" / "work" / "io-print-6-2"
DRIVER = Path(__file__).with_name("pre_release_driver.c")


def cases(windows):
    native = b"\r\n" if windows else b"\n"
    yield "invalidBytes", 0, 0, (1, b"", b"")
    yield "brokenPrint", 0, 0, (2, b"", b"7")
    for stream, integer, fixed in (("Out", b"42", b"\n"), ("Err", b"-128", b"\r\n")):
        def expected(status, data):
            return (status, data, b"") if stream == "Out" else (status, b"", data)

        yield "integer" + stream, 0, 0, expected(0, integer)
        yield "native" + stream, 0, 0, expected(0, native)
        yield "fixed" + stream, 0, 0, expected(0, fixed)
        yield "line" + stream, 0, 0, expected(0, integer + b"\n")
        yield "line" + stream, 1, 0, expected(2, b"")
        yield "line" + stream, 2, 0, expected(2, integer)
        # Windows flushes before the descriptor write. Linux has already
        # buffered the body, which the next external flush or exit delivers.
        yield "line" + stream, 0, 1, expected(3, b"" if windows else integer)
        yield "flush" + stream, 0, 1, expected(3, b"")


def generate(directory):
    env = runtime.windows_env()
    env["CYTLUS_IO_TEST_C"] = str(directory / "generated.c")
    subprocess.run(
        ["cargo", "test", "--test", "io_print", "io_print_pre_release_exports", "--", "--exact"],
        cwd=DRIVER.resolve().parents[2], env=env, check=True,
    )
    shutil.copyfile(DRIVER, directory / DRIVER.name)


def drivers(directory):
    for platform, command, build_env, mock, exe in runtime.builds(directory):
        if mock:
            continue
        # Use the same strict flags and toolchain discovery as the runtime suite.
        build = [DRIVER.name if Path(arg).name == runtime.SOURCE.name else arg for arg in command]
        if platform == "wsl":
            build = ["wsl", "-e", "env", "TMPDIR=" + exe.rsplit("/", 1)[0], *build]
        print(subprocess.list2cmdline(build), flush=True)
        subprocess.run(build, cwd=directory, env=build_env, check=True, timeout=180)
        yield platform, exe


def with_markers(expected, mode):
    if mode == "plain":
        return expected
    nl = b"\r\n" if mode == "text" else b"\n"
    stdout, stderr = (b"pre" + nl + data + b"post" + nl for data in expected[1:])
    return expected[0], stdout, stderr


def verify(directory):
    generate(directory)
    count = 0
    builds = 0
    for platform, exe in drivers(directory):
        builds += 1
        windows = platform == "windows"
        modes = ("plain", "text", "binary") if windows else ("plain",)
        for name, write, flush, expected in cases(windows):
            for mode in modes:
                args = [exe, name, str(write), str(flush), mode]
                actual = runtime.execute(platform, args, directory)
                runtime.expect(actual, with_markers(expected, mode), " ".join(args[1:]))
                count += 1
    if builds != 34:
        raise RuntimeError(f"expected 34 builds, got {builds}")
    print(f"PASS {count} cases across {builds} builds")


if __name__ == "__main__":
    ROOT.mkdir(parents=True, exist_ok=True)
    try:
        with tempfile.TemporaryDirectory(dir=ROOT) as tmp:
            for key in ("TEMP", "TMP", "TMPDIR"):
                os.environ[key] = tmp
            tempfile.tempdir = tmp
            verify(Path(tmp))
    finally:
        if not any(ROOT.iterdir()):
            ROOT.rmdir()
