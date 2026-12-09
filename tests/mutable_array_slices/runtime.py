"""Freeze the sensor oracle and compare the mutable-slice boundary with its baseline."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT / "tests/readonly_array_slices"))
from runtime import FLAGS, run_logged
UNCHANGED = {
    "sensor-fixed": 0, "compatibility": 0,
    "readonly-write": 1, "readonly-borrow": 1,
    "fixed-length-mismatch": 1, "fixed-overlap": 1,
}
MUTATIONS = {
    "four": ("[0, 3, 7, 10]", "[0, 3, 7, 9]", 1),
    "copy": ("[11, 10, 9, 8, 7, 6, 5, 4]", "[11, 10, 9, 8, 7, 6, 5, 3]", 2),
    "original": ("let original: [i32; 8] = [8, 7, 6, 5, 4, 3, 2, 1];",
                 "let original: [i32; 8] = [8, 7, 6, 5, 4, 3, 2, 0];", 3),
}


def compile_cytlus(compiler, profile, source, directory, stem, expected):
    command = [compiler, *(["--freestanding"] if profile == "freestanding" else []), source]
    result = run_logged(command, directory, stem)
    assert result.returncode == expected, (stem, result.returncode, result.stderr)
    if expected:
        assert not result.stdout and b"error:" in result.stderr, (stem, result.stdout, result.stderr)
    else:
        assert not result.stderr and result.stdout, (stem, result.stdout, result.stderr)
    return result


def execute_c(c_source, profile, directory, stem, expected, extra_sources=()):
    generated = directory / f"{stem}.c"
    generated.write_bytes(c_source)
    for tool in ("gcc", "clang"):
        resolved = shutil.which(tool)
        assert resolved, f"{tool} is required"
        version = run_logged([resolved, "--version"], directory, f"{tool}-version")
        assert version.returncode == 0, version.stderr
        obj = directory / f"{stem}-{tool}.o"
        extra = ["-ffreestanding", "-fno-builtin"] if profile == "freestanding" else []
        result = run_logged([resolved, *FLAGS, *extra, "-c", generated, "-o", obj], directory, f"{stem}-{tool}-object")
        assert result.returncode == 0, result.stderr
        exe = directory / f"{stem}-{tool}.exe"
        harness = ROOT / "tests/readonly_array_slices/docs-harness.c"
        result = run_logged([resolved, *FLAGS, obj, harness, *extra_sources, "-o", exe], directory, f"{stem}-{tool}-link")
        assert result.returncode == 0, result.stderr
        result = run_logged([exe], directory, f"{stem}-{tool}-run")
        assert (result.returncode, result.stdout, result.stderr) == (expected, b"", b""), (
            stem, profile, tool, expected, result.returncode, result.stdout, result.stderr)


def check(baseline, logs, candidate=None):
    logs.mkdir(parents=True, exist_ok=True)
    logs = Path(tempfile.mkdtemp(prefix="run-", dir=logs))
    print(f"logs={logs}", flush=True)
    inputs = [*sorted(FIXTURES.glob("*.cyt")), FIXTURES / "lowering-support.c", Path(__file__).resolve(),
              ROOT / "tests/readonly_array_slices/docs-harness.c",
              ROOT / "tests/readonly_array_slices/runtime.py"]
    identity = {
        "baseline": str(baseline), "baseline_sha256": hashlib.sha256(baseline.read_bytes()).hexdigest(),
        "expected_baseline_revision": "a1b14d2", "flags": FLAGS,
        "candidate": str(candidate) if candidate else None,
        "candidate_sha256": hashlib.sha256(candidate.read_bytes()).hexdigest() if candidate else None,
        "inputs": {str(path.relative_to(ROOT)): hashlib.sha256(path.read_bytes()).hexdigest() for path in inputs},
    }
    (logs / "identity.json").write_text(json.dumps(identity, indent=2) + "\n", encoding="utf-8")
    executions = 0
    for profile in ("hosted", "freestanding"):
        directory = logs / profile
        directory.mkdir(parents=True, exist_ok=True)
        for name, expected in UNCHANGED.items():
            source = FIXTURES / f"{name}.cyt"
            old = compile_cytlus(baseline, profile, source, directory, f"baseline-{name}", expected)
            if expected == 0:
                execute_c(old.stdout, profile, directory, f"baseline-{name}", 0)
                executions += 2
            if candidate:
                new = compile_cytlus(candidate, profile, source, directory, f"candidate-{name}", expected)
                assert (new.stdout, new.stderr) == (old.stdout, old.stderr), (profile, name, "compatibility bytes changed")
                if expected == 0:
                    execute_c(new.stdout, profile, directory, f"candidate-{name}", 0)
                    executions += 2
        source = FIXTURES / "sensor-mutable.cyt"
        rejected = compile_cytlus(baseline, profile, source, directory, "baseline-sensor-mutable", 1)
        errors = [line for line in rejected.stderr.decode().splitlines() if line.startswith("error:")]
        assert errors == ["error: mutable slice parameters are not supported"], errors
        compilers = [("baseline", baseline, "sensor-fixed")]
        if candidate:
            accepted = compile_cytlus(candidate, profile, source, directory, "candidate-sensor-mutable", 0)
            execute_c(accepted.stdout, profile, directory, "candidate-sensor-mutable", 0)
            executions += 2
            lowered = compile_cytlus(candidate, profile, FIXTURES / "lowering.cyt", directory,
                                     "candidate-lowering", 0)
            execute_c(lowered.stdout, profile, directory, "candidate-lowering", 0,
                      [FIXTURES / "lowering-support.c"])
            executions += 2
            compilers.append(("candidate", candidate, "sensor-mutable"))
        for label, compiler, fixture in compilers:
            text = (FIXTURES / f"{fixture}.cyt").read_text(encoding="utf-8")
            for case, (before, after, exit_code) in MUTATIONS.items():
                assert text.count(before) == 1, (fixture, before)
                mutated = directory / f"{label}-wrong-{case}.cyt"
                mutated.write_text(text.replace(before, after), encoding="utf-8")
                result = compile_cytlus(compiler, profile, mutated, directory, f"{label}-wrong-{case}", 0)
                execute_c(result.stdout, profile, directory, f"{label}-wrong-{case}", exit_code)
                executions += 2
    summary = {"executions": executions, "profiles": 2, "toolchains": 2, "failures": 0,
               "candidate_checked": candidate is not None}
    (logs / "summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(f"PASS mutable slice baseline: {executions} C executions; logs={logs}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=lambda value: Path(value).resolve())
    parser.add_argument("logs", type=lambda value: Path(value).resolve())
    parser.add_argument("--candidate", type=lambda value: Path(value).resolve())
    args = parser.parse_args()
    check(args.baseline, args.logs, args.candidate)
