"""Build and execute generated io-printf test programs with native C compilers."""

import argparse
from itertools import product
import os
from pathlib import Path
import subprocess
import sys
import time

sys.path.append(str(Path(__file__).resolve().parents[1] / "io_print"))
import matrix


def runtime_configs():
    return [c for c in matrix.configurations() if c[0] != "msvc"]


def options(description):
    parser = argparse.ArgumentParser(description=description)
    parser.add_argument("--compiler", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True, help="new evidence directory")
    parser.add_argument("--cc", nargs="+", default=["gcc", "clang"])
    parser.add_argument("--std", nargs="+", default=["c11"])
    parser.add_argument("--opt", nargs="+", default=["O0", "O2"])
    return parser


def prepare(args):
    args.compiler = args.compiler.resolve(strict=True)
    args.output = args.output.resolve()
    args.output.mkdir(parents=True)
    args.configs = list(product(args.cc, args.std, args.opt))


def generate(args, name, source, *, files=None, flags=()):
    directory = args.output / name
    directory.mkdir()
    (directory / "main.cyt").write_bytes(source.encode())
    for path, content in (files or {}).items():
        (directory / path).write_bytes(content.encode())
    cmd = [args.compiler, "main.cyt", *flags]
    print(name, subprocess.list2cmdline(cmd), flush=True)
    with (directory / "generated.c").open("wb") as output:
        subprocess.run(cmd, cwd=directory, stdout=output, check=True, timeout=180)
    return directory


def build(directory, config, source="generated.c", defines=()):
    cc, std, opt = config
    exe = directory / ("-".join((Path(cc).stem, std, opt)) + (".exe" if os.name == "nt" else ""))
    binary, env = matrix.toolchain(cc)
    if cc == "msvc":
        flags = ["/nologo", "/std:" + std, "/" + opt, "/W4", "/WX", "/utf-8",
                 "/I.", "/Fe" + exe.name, *("/D" + name for name in defines)]
        if source == "driver.c" or defines:
            flags.append("/D_CRT_SECURE_NO_WARNINGS")
    else:
        flags = ["-std=" + std, "-" + opt, *matrix.STRICT, "-I.", "-o", exe.name,
                 *("-D" + name for name in defines)]
        # Clang on the CI runner uses the UCRT headers, which deprecate the drivers' scanf.
        if os.name == "nt" and (source == "driver.c" or defines):
            flags.append("-D_CRT_SECURE_NO_WARNINGS")
    cmd = [binary, *flags, source]
    print(directory.name, subprocess.list2cmdline(cmd), flush=True)
    start = time.monotonic()
    subprocess.run(cmd, cwd=directory, env=env, check=True, timeout=600)
    print(f"Built {exe.name} in {time.monotonic() - start:.2f}s", flush=True)
    return exe


def check(exe, expected=b"", *, args=(), codes=(0,), stderr=b""):
    result = subprocess.run([exe, *map(str, args)], cwd=exe.parent, capture_output=True, timeout=30)
    if result.returncode not in codes or (result.stdout, result.stderr) != (expected, stderr):
        raise AssertionError((exe, args, codes, expected, stderr, result))
