"""Run independent Cytlus oracles through the CLI and both C toolchains."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/readonly_array_slices"
FLAGS = ["-std=c11", "-pedantic-errors", "-Wall", "-Wextra", "-Werror", "-O2"]
SUCCESS = {
    "values": "RESULT 103\n",
    "effects": "O1\nO2\nO3\nO4\nO5\nRESULT 22\n",
    "projections": "RESULT 163\n",
    "bound_values": "RESULT 9\n",
}
TRAP_PREFIXES = {
    "trap_signed": "", "trap_unsigned": "", "trap_equal": "", "trap_huge_constant": "",
    "trap_outer": "O1\n", "trap_argument": "O1\n", "trap_element_reference": "",
    "trap_projection": "", "trap_reference_huge": "", "trap_deferred": "O6\n",
    "trap_generic": "", "trap_forwarded": "", "trap_constant_nested": "",
}


def run_logged(command, directory, stem):
    result = subprocess.run([str(arg) for arg in command], cwd=ROOT, capture_output=True, timeout=60)
    (directory / f"{stem}.stdout").write_bytes(result.stdout)
    (directory / f"{stem}.stderr").write_bytes(result.stderr)
    (directory / f"{stem}.json").write_text(json.dumps({
        "command": [str(arg) for arg in command], "exit": result.returncode,
    }, indent=2) + "\n", encoding="utf-8")
    return result


def check(compiler, logs):
    logs.mkdir(parents=True, exist_ok=True)
    identity = {
        "compiler": str(compiler), "sha256": hashlib.sha256(compiler.read_bytes()).hexdigest(),
        "flags": FLAGS,
        "fixtures": {name: hashlib.sha256((FIXTURES / name).read_bytes()).hexdigest()
                     for name in ("runtime.cyt", "slice_module.cyt", "harness.c", "runtime.py")},
    }
    (logs / "compiler.json").write_text(json.dumps(identity, indent=2) + "\n", encoding="utf-8")
    executions = 0
    for profile in ("hosted", "freestanding"):
        directory = logs / profile
        directory.mkdir(parents=True, exist_ok=True)
        command = [compiler]
        if profile == "freestanding":
            command += ["--freestanding"]
        result = run_logged(command + [FIXTURES / "runtime.cyt"], directory, "cytlusc")
        assert result.returncode == 0, result.stderr.decode(errors="replace")
        assert not result.stderr, result.stderr
        generated = directory / "generated.c"
        generated.write_bytes(result.stdout)
        c = result.stdout.decode()
        assert "malloc(" not in c and "memcpy(" not in c
        for tool in ("gcc", "clang"):
            executable = directory / f"{tool}.exe"
            resolved = shutil.which(tool)
            assert resolved, f"{tool} is required"
            version = run_logged([resolved, "--version"], directory, f"{tool}-version")
            assert version.returncode == 0, version.stderr
            source_to_link = generated
            if profile == "freestanding":
                source_to_link = directory / f"{tool}.o"
                result = run_logged([resolved, *FLAGS, "-ffreestanding", "-fno-builtin", "-c", generated, "-o", source_to_link], directory, f"{tool}-object")
                assert result.returncode == 0, result.stderr.decode(errors="replace")
            result = run_logged([resolved, *FLAGS, source_to_link, FIXTURES / "harness.c", "-o", executable], directory, tool)
            assert result.returncode == 0, result.stderr.decode(errors="replace")
            marker, code = ("CYTLUS_ABORT\n", 43) if profile == "hosted" else ("CYTLUS_TRAP\n", 42)
            oracles = {name: (value, 0) for name, value in SUCCESS.items()}
            oracles.update({name: (prefix + marker, code) for name, prefix in TRAP_PREFIXES.items()})
            for case, (expected, exit_code) in oracles.items():
                result = run_logged([executable, case], directory, f"{tool}-case-{case}")
                assert (result.returncode, result.stdout.decode().replace("\r\n", "\n"), result.stderr) == (exit_code, expected, b""), (
                    profile, tool, case, expected, exit_code, result.returncode, result.stdout, result.stderr
                )
                executions += 1
    (logs / "summary.json").write_text(json.dumps({"executions": executions, "profiles": 2, "toolchains": 2, "failures": 0}, indent=2) + "\n", encoding="utf-8")
    print(f"PASS readonly slices: {executions} C executions; logs={logs}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=lambda value: Path(value).resolve())
    parser.add_argument("logs", type=lambda value: Path(value).resolve())
    args = parser.parse_args()
    check(args.compiler, args.logs)
