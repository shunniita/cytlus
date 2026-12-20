"""Build the hosted runtime drivers on every target compiler and check their bytes."""

import os
import shutil
import subprocess
import sys
import tempfile
from itertools import product
from pathlib import Path

sys.dont_write_bytecode = True
import run
from utf8_fixtures import ALL_CASES

SOURCE = Path(__file__).resolve().with_name("test_runtime_posix.c")
ROOT = Path.home() / "AI-Temp" / "work" / "io-print-5-4"
UCRT64 = r"C:\msys64\ucrt64\bin"
STRICT = ["-Wall", "-Wextra", "-Wpedantic", "-Wunused", "-Werror"]
WINDOWS_MOCK = SOURCE.with_name("test_runtime_windows.c")
EXPECTED_WRITE = (b"a\x00b\n", b"e\r\n")
FORMAT = SOURCE.with_name("test_runtime_format.c")
CHAR = SOURCE.with_name("test_runtime_char.c")
CHAR_CODEPOINTS = [0, 0x7F, 0x80, 0x7FF, 0x800, 0xFFFF, 0x10000, 0x10FFFF]
FORMAT_VALUES = [
    0, -128, 127, -32768, 32767, -2**31, 2**31 - 1, -2**63, 2**63 - 1,
    0, 255, 65535, 2**32 - 1, 2**64 - 1,
    "true", "false",
]


def expected_format(native):
    body = b"".join(str(value).encode() + b"\n" for value in FORMAT_VALUES)
    return body + b"a\x00b\n" + b"a\nb\rc\r\nd\n" + b"\n" + b"\r\n" + native + b"\n" + native


def windows_env():
    env = os.environ.copy()
    key = next(k for k in env if k.upper() == "PATH")
    env[key] = UCRT64 + os.pathsep + env[key]
    return env


def builds(directory):
    wsl_src = run.win_to_wsl_path(SOURCE)
    wsl_dir = run.win_to_wsl_path(directory)
    for compiler, std, opt, mock in product(("gcc", "/usr/bin/clang-18"), run.GCC_CLANG_STDS, run.GCC_CLANG_OPTS, (True, False)):
        exe = f"{wsl_dir}/driver"
        flags = [f"-std={std}", f"-{opt}", *STRICT, *(["-DCYTLUS_IO_TEST_MOCK"] if mock else [])]
        yield "wsl", [compiler, *flags, wsl_src, "-o", exe], None, mock, exe

    env = windows_env()
    path = next(value for key, value in env.items() if key.upper() == "PATH")
    for compiler, std, opt, mock in product(("gcc", "clang"), run.GCC_CLANG_STDS, run.GCC_CLANG_OPTS, (True, False)):
        exe = str(directory / "driver.exe")
        flags = [f"-std={std}", f"-{opt}", *STRICT, *(["-DCYTLUS_IO_TEST_MOCK"] if mock else [])]
        yield "windows", [shutil.which(compiler, path=path) or compiler, *flags, str(SOURCE), "-o", exe], env, mock, exe

    msvc_env, detail = run.load_msvc_env()
    if msvc_env is None:
        raise RuntimeError(detail)
    path = next(value for key, value in msvc_env.items() if key.upper() == "PATH")
    cl = shutil.which("cl.exe", path=path)
    if not cl:
        raise FileNotFoundError(f"cl.exe after {detail}")
    for opt, mock in product(run.MSVC_OPTS, (True, False)):
        flags = ["/nologo", "/std:c11", f"/{opt}", "/W4", "/WX", *(["/DCYTLUS_IO_TEST_MOCK"] if mock else [])]
        yield "windows", [cl, *flags, str(SOURCE), f"/Fe{directory / 'driver.exe'}"], msvc_env, mock, str(directory / "driver.exe")


def execute(platform, args, directory, shell=None):
    if platform == "wsl":
        command = ["wsl", "-e", "sh", "-c", shell] if shell else ["wsl", "-e", *args]
    else:
        command = args
    proc = subprocess.run(command, cwd=directory, capture_output=True, timeout=30)
    return proc.returncode, proc.stdout, proc.stderr


def expect(actual, wanted, label):
    print(f"  {label}: exit={actual[0]} stdout={actual[1].hex()} stderr={actual[2].hex()}")
    if actual != wanted:
        raise RuntimeError(f"{label}: expected {wanted!r}, got {actual!r}")


def prepare_utf8(directory):
    runtime = (SOURCE.parents[2] / "src/codegen/io_runtime.c").read_text(encoding="utf-8")
    section = runtime.split("/* cytlus-io:begin validate_utf8 */")[1].split("/* cytlus-io:end validate_utf8 */")[0]
    (directory / "validate_utf8.h").write_text(section, encoding="ascii")
    with (directory / "utf8_cases.h").open("w", encoding="ascii") as out:
        for case in ALL_CASES:
            data = ", ".join(map(str, case.buffer)) or "0"
            print(f"{{ static const unsigned char buf[] = {{{data}}};", file=out)
            print(f"if (check(buf + {case.start}, {len(case.data)}, {int(case.valid)})) {{", file=out)
            print(f'    fputs("{case.id}", stderr); return 1; }} }}', file=out)


def verify_utf8(platform, command, env, exe, directory):
    path = run.win_to_wsl_path if platform == "wsl" else str
    source = path(SOURCE.with_name("test_runtime_utf8.c"))
    args = [source if arg == path(SOURCE) else arg for arg in command]
    args.append(("/I" if Path(args[0]).name.lower() == "cl.exe" else "-I") + path(directory))
    print(subprocess.list2cmdline(args), flush=True)
    build = ["wsl", "-e", *args] if platform == "wsl" else args
    subprocess.run(build, cwd=directory, env=env, check=True, timeout=180)
    expect(execute(platform, [exe], directory), (0, b"", b""), f"utf8 {len(ALL_CASES)} cases + NULL")


def verify(directory):
    prepare_utf8(directory)
    count = 0
    for platform, command, env, mock, exe in builds(directory):
        print(subprocess.list2cmdline(command), flush=True)
        build = ["wsl", "-e", *command] if platform == "wsl" else command
        subprocess.run(build, cwd=directory, env=env, check=True, timeout=180)
        if mock:
            expect(execute(platform, [exe], directory), (0, b"PASS mock" + (b"\r\n" if platform == "windows" else b"\n"), b""), "mock")
            count += 1
        if mock and platform == "windows":
            native = [str(WINDOWS_MOCK) if arg == str(SOURCE) else arg for arg in command]
            print(subprocess.list2cmdline(native), flush=True)
            subprocess.run(native, cwd=directory, env=env, check=True, timeout=180)
            expect(execute(platform, [exe], directory), (0, b"PASS windows\r\n", b""), "windows mock")
            count += 1
        if mock:
            continue
        expect(execute(platform, [exe, "write"], directory), (0, *EXPECTED_WRITE), "write")
        mixed = b"pre\r\na\x00b\npost\r\n" if platform == "windows" else b"pre\na\x00b\npost\n"
        expect(execute(platform, [exe, "mixed"], directory), (0, mixed, mixed), "mixed")
        count += 2
        if platform == "wsl":
            # /dev/full accepts the buffered fwrite and fails only at fflush.
            expect(execute(platform, [], directory, f"'{exe}' write-stdout >/dev/full"), (3, b"", b""), "write to /dev/full")
            expect(execute(platform, [], directory, f"'{exe}' flush-stdout >/dev/full"), (3, b"", b""), "flush to /dev/full")
            count += 2
        path = run.win_to_wsl_path if platform == "wsl" else str
        fmt = [path(FORMAT) if arg == path(SOURCE) else arg for arg in command]
        print(subprocess.list2cmdline(fmt), flush=True)
        subprocess.run(["wsl", "-e", *fmt] if platform == "wsl" else fmt, cwd=directory, env=env, check=True, timeout=180)
        wanted = expected_format(b"\r\n" if platform == "windows" else b"\n")
        expect(execute(platform, [exe], directory), (0, wanted, wanted), "format")
        count += 1
        chars = [path(CHAR) if arg == path(SOURCE) else arg for arg in command]
        print(subprocess.list2cmdline(chars), flush=True)
        subprocess.run(["wsl", "-e", *chars] if platform == "wsl" else chars, cwd=directory, env=env, check=True, timeout=180)
        wanted = b"".join(chr(cp).encode() + b"\n" for cp in CHAR_CODEPOINTS)
        expect(execute(platform, [exe], directory), (0, wanted, wanted), "char")
        count += 1
        verify_utf8(platform, command, env, exe, directory)
        count += len(ALL_CASES) + 1
    print(f"PASS {count} cases")


def main():
    if os.name != "nt":
        raise SystemExit("run from Windows with WSL available")
    ROOT.mkdir(parents=True, exist_ok=True)
    try:
        with tempfile.TemporaryDirectory(dir=ROOT) as tmp:
            verify(Path(tmp))
    finally:
        if not any(ROOT.iterdir()):
            ROOT.rmdir()


if __name__ == "__main__":
    main()
