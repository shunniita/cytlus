"""Check slice bounds and evaluation order in the standard C matrix."""

import argparse
import hashlib
import json
from itertools import product
from pathlib import Path
import shutil
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT / "tests/readonly_array_slices"))
from runtime import run_logged


def check(compiler, logs):
    logs.mkdir(parents=True, exist_ok=True)
    logs = Path(tempfile.mkdtemp(prefix="run-", dir=logs))
    print(f"logs={logs}", flush=True)
    source = FIXTURES / "boundary.cyt"
    harness = FIXTURES / "boundary-harness.c"
    inputs = [source, harness, compiler, Path(__file__).resolve(),
              ROOT / "tests/readonly_array_slices/runtime.py"]
    hashes = {str(path): hashlib.sha256(path.read_bytes()).hexdigest() for path in inputs}
    (logs / "input-hashes.json").write_text(json.dumps(hashes, indent=2) + "\n", encoding="utf-8")
    tools = {name: shutil.which(name) for name in ("gcc", "clang")}
    for name, tool in tools.items():
        assert tool, f"{name} is required"
        version = run_logged([tool, "--version"], logs, f"{name}-version")
        assert version.returncode == 0, version.stderr
    observations = []
    builds = 0
    for profile in ("hosted", "freestanding"):
        directory = logs / profile
        directory.mkdir()
        flags = ["--freestanding"] if profile == "freestanding" else []
        result = run_logged([compiler, *flags, source], directory, "transpile")
        assert result.returncode == 0 and not result.stderr, result.stderr
        generated = directory / "generated.c"
        generated.write_bytes(result.stdout)
        for (name, tool), standard, opt in product(tools.items(), ("c99", "c11", "c17", "c23"), ("O0", "O2")):
            stem = f"{name}-{standard}-{opt}"
            cflags = [f"-std={standard}", f"-{opt}", "-Wall", "-Wextra", "-Werror", "-pedantic-errors"]
            obj = directory / f"{stem}.o"
            exe = directory / f"{stem}.exe"
            extra = ["-ffreestanding", "-fno-builtin"] if flags else []
            result = run_logged([tool, *cflags, *extra, "-c", generated, "-o", obj], directory, stem + "-object")
            assert result.returncode == 0, result.stderr
            result = run_logged([tool, *cflags, obj, harness, "-o", exe], directory, stem + "-link")
            assert result.returncode == 0, result.stderr
            builds += 1
            stop = 42 if flags else 43
            cases = {(op, 0): (0, trace) for op, trace in enumerate(
                (b"16524=7", b"16523=11", b"16523=18", b"165234=11"))}
            stops = ((1, b"1652"), (2, b"1652"), (3, b"1652"), (4, b"1"), (5, b"16"))
            cases.update({(op, edge): (stop, trace) for op, (edge, trace) in product(range(4), stops)})
            cases.update({(4, 2): (stop, b""), (4, 3): (0, b"=5")})
            cases.update({
                (5, 0): (0, b"012345=27"),
                (5, 1): (stop, b"012"),
                (5, 2): (stop, b"012"),
                (5, 3): (stop, b"012"),
                (5, 4): (stop, b"0"),
                (5, 5): (stop, b"012345"),
                (5, 6): (0, b"012346=20"),
            })
            for (op, edge), expected in cases.items():
                result = run_logged([exe, op, edge], directory, f"{stem}-{op}-{edge}")
                assert (result.returncode, result.stdout, result.stderr) == (*expected, b""), (
                    profile, stem, op, edge, expected, result.returncode, result.stdout, result.stderr)
                observations.append([profile, name, standard, opt, op, edge, result.returncode, result.stdout.decode()])
    assert all(hashlib.sha256(path.read_bytes()).hexdigest() == hashes[str(path)] for path in inputs), "input changed during check"
    assert builds == 32 and len(observations) == 1056, (builds, len(observations))
    summary = {"builds": builds, "executions": len(observations), "profiles": 2, "failures": 0,
               "observations": observations}
    (logs / "summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(f"PASS mutable slice bounds: 32 builds, {len(observations)} C executions; logs={logs}")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run without -O or PYTHONOPTIMIZE: verification requires assertions")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=lambda value: Path(value).resolve())
    parser.add_argument("logs", type=lambda value: Path(value).resolve())
    args = parser.parse_args()
    check(args.compiler, args.logs)
