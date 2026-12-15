"""Native io-print builds and per-configuration execution evidence."""
import json
import os
import shutil
import subprocess
import sys
from functools import lru_cache
from itertools import product

import run
from verify_runtime import STRICT, windows_env


def configurations(full=True):
    options = product(("gcc", "clang"), ("c99", "c11", "c17", "c23"), ("O0", "O2"))
    result = [item for item in options if full or item[1:] == ("c11", "O0")]
    if os.name == "nt":
        result.extend(("msvc", "c11", opt) for opt in (("Od", "O2") if full else ("Od",)))
    elif not sys.platform.startswith("linux"):
        raise RuntimeError("io-print requires Windows or Linux")
    return result


@lru_cache
def toolchain(cc):
    if cc == "msvc":
        env, detail = run.load_msvc_env()
        if env is None:
            raise RuntimeError(detail)
        return run.find_in_env_path("cl.exe", env), env
    env = windows_env() if os.name == "nt" else os.environ.copy()
    path = next(v for k, v in env.items() if k.upper() == "PATH")
    binary = shutil.which(cc, path=path)
    if cc == "clang" and os.name != "nt":
        binary = shutil.which("clang-18") or binary
    if not binary:
        raise FileNotFoundError(cc)
    return binary, env


class Evidence:
    def __init__(self, directory):
        self.directory = directory
        directory.mkdir()
        self.count = 0

    def execute(self, cmd, *, label="", **kwargs):
        if "stdout" not in kwargs:
            kwargs["capture_output"] = True
        proc = subprocess.run(cmd, **kwargs)
        record = dict(cmd=list(map(str, cmd)), label=label, returncode=proc.returncode,
                      stdout=None if proc.stdout is None else proc.stdout.hex(),
                      stderr=None if proc.stderr is None else proc.stderr.hex())
        with (self.directory / "commands.jsonl").open("a", encoding="utf-8") as log:
            print(json.dumps(record), file=log)
        self.count += 1
        return proc


def transpile(directory, compiler, name, flags=(), output="generated.c", check=True):
    cmd = [str(compiler), *flags, name]
    proc = subprocess.run(cmd, cwd=directory, capture_output=True, timeout=120)
    (directory / output).write_bytes(proc.stdout)
    (directory / "transpile.stderr").write_bytes(proc.stderr)
    record = dict(cmd=cmd, returncode=proc.returncode, stdout=output, stderr="transpile.stderr")
    (directory / "transpile.json").write_text(json.dumps(record), encoding="utf-8")
    if check:
        proc.check_returncode()
    return proc


def build(directory, config, evidence, source):
    cc, std, opt = config
    binary, env = toolchain(cc)
    exe = evidence.directory / ("driver.exe" if os.name == "nt" else "driver")
    if cc == "msvc":
        flags = ["/nologo", "/std:c11", "/" + opt, "/W4", "/WX", "/utf-8",
                 "/Fo" + str(exe.with_suffix(".obj")), "/Fe" + str(exe)]
    else:
        flags = ["-std=" + std, "-" + opt, *STRICT, "-pedantic-errors", "-o", str(exe)]
    proc = evidence.execute([binary, *flags, source], cwd=directory, env=env, timeout=180)
    if proc.returncode or proc.stderr:
        raise RuntimeError(f"{config}: {proc.stdout!r} {proc.stderr!r}")
    return str(exe)


def verify(directory, check, cases, full=True, source="driver.c"):
    results = {}
    for config in configurations(full):
        key = "-".join(config)
        evidence = Evidence(directory / key)
        exe = build(directory, config, evidence, source)
        check(exe, evidence.execute)
        count = evidence.count - 1
        if count != cases:
            raise RuntimeError(f"{directory.name}/{key}: expected {cases} cases, got {count}")
        results[key] = count
        print(f"PASS {directory.name}/{key} {count} cases", flush=True)
    validate(results, cases, full)
    (directory / "results.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    return results


def validate(results, cases, full=True):
    expected = {"-".join(c): cases for c in configurations(full)}
    if results != expected:
        raise RuntimeError(f"incomplete matrix: expected {expected}, got {results}")
