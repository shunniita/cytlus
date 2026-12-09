"""Compile/run handwritten array-value design probes using only the stdlib."""

import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import time


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
SPEC = HERE.parent


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compiler", action="append", help="default: gcc and clang")
    parser.add_argument("--run-id", help="optional unique log-directory suffix")
    args = parser.parse_args()
    run_id = args.run_id or datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    if not re.fullmatch(r"[A-Za-z0-9_-]+", run_id):
        parser.error("run-id must contain only letters, digits, underscore and hyphen")
    output = ROOT / "target" / "test-logs" / ("array-value-design-" + run_id)
    output.mkdir(parents=True, exist_ok=False)
    tracked = sorted(HERE.glob("*.c")) + sorted(HERE.glob("*.h"))
    tracked += [Path(__file__).resolve(), SPEC / "design.md", SPEC / "requirements.md"]
    hashes_before = {str(path.relative_to(ROOT)): digest(path) for path in tracked}
    executions = []
    cases = []
    resource_measurements = []

    def execute(command, name, timeout):
        started = time.monotonic()
        record = {"command": [str(arg) for arg in command], "timeout_seconds": timeout}
        try:
            result = subprocess.run(
                command, cwd=ROOT, capture_output=True, timeout=timeout, check=False
            )
            record.update(exit_code=result.returncode, timed_out=False)
            stdout, stderr = result.stdout, result.stderr
        except subprocess.TimeoutExpired as error:
            record.update(exit_code=None, timed_out=True)
            stdout, stderr = error.stdout or b"", error.stderr or b""
        except OSError as error:
            record.update(exit_code=None, timed_out=False, launch_error=str(error))
            stdout, stderr = b"", str(error).encode("utf-8")
        record["seconds"] = round(time.monotonic() - started, 4)
        record["name"] = name
        record["stdout"] = stdout.decode("utf-8", errors="replace")
        record["stderr"] = stderr.decode("utf-8", errors="replace")
        (output / (name + ".stdout.txt")).write_bytes(stdout)
        (output / (name + ".stderr.txt")).write_bytes(stderr)
        executions.append(record)
        return record

    compilers = []
    for requested in args.compiler or ["gcc", "clang"]:
        executable = shutil.which(requested)
        if executable is None:
            cases.append({"case": requested + ":available", "passed": False})
            continue
        key = "compiler" + str(len(compilers))
        version = execute([executable, "--version"], key + "-version", 10)
        compilers.append({"requested": requested, "executable": executable,
                          "version": version["stdout"], "key": key})

    for compiler in compilers:
        for standard in ["c99", "c11", "c17", "c23"]:
            for optimization in ["O0", "O2"]:
                prefix = compiler["key"] + "-" + standard + "-" + optimization
                flags = [compiler["executable"], "-std=" + standard,
                         "-" + optimization, "-pedantic-errors", "-Wall", "-Wextra", "-Werror"]
                fixtures = [
                    ("value_semantics", [], [(None, 0, "value semantics: ok\n")]),
                    ("shared_slots", [], [(None, 0, "shared slots: ok\n")]),
                    ("order_exit", [], [("outer", 71, "outer\n"),
                                         ("rhs", 73, "index\nindex\nrhs\n"),
                                         ("reversed-control", 72, "inner\n")]),
                    ("const_mutation", ["-DNEGATIVE=0"], [(None, 0, "")]),
                ]
                for fixture, extra, runs in fixtures:
                    name = prefix + "-" + fixture
                    binary = output / (name + (".exe" if os.name == "nt" else ""))
                    build = execute(flags + extra + [str(HERE / (fixture + ".c")),
                                                    "-o", str(binary)],
                                    name + "-compile", 30)
                    compiled = build["exit_code"] == 0
                    cases.append({"case": name + ":compile", "passed": compiled})
                    if compiled:
                        for argument, expected_exit, expected_stdout in runs:
                            command = [str(binary)] + ([] if argument is None else [argument])
                            run_name = name + "-" + (argument or "run")
                            run = execute(command, run_name, 5)
                            passed = (run["exit_code"] == expected_exit and
                                      run["stdout"].replace("\r\n", "\n") == expected_stdout and
                                      run["stderr"] == "")
                            cases.append({"case": run_name, "passed": passed,
                                          "expected_exit": expected_exit,
                                          "expected_stdout": expected_stdout})
                for negative in [1, 2, 3]:
                    name = prefix + "-const-negative-" + str(negative)
                    build = execute(flags + ["-DNEGATIVE=" + str(negative), "-c",
                                             str(HERE / "const_mutation.c"),
                                             "-o", str(output / (name + ".o"))],
                                    name, 30)
                    rejected_for_const = bool(re.search(
                        r"read.only|const.qualified|cannot assign to", build["stderr"], re.I
                    ))
                    passed = (build["exit_code"] not in (None, 0) and rejected_for_const)
                    cases.append({"case": name, "passed": passed,
                                  "diagnostic_mentions_const": rejected_for_const})

                name = prefix + "-call-result-stack"
                object_file = output / (name + ".o")
                stack_file = output / (name + ".su")
                build = execute(flags + ["-fstack-usage", "-c",
                                         str(HERE / "call_result_stack.c"),
                                         "-o", str(object_file)], name + "-compile", 30)
                raw_stack = (stack_file.read_text(encoding="utf-8", errors="replace")
                             if stack_file.exists() else "")
                functions = []
                for line in raw_stack.splitlines():
                    fields = line.split("\t")
                    if len(fields) == 3 and fields[1].isdigit():
                        functions.append({"function": fields[0].rsplit(":", 1)[-1],
                                          "stack_bytes": int(fields[1]),
                                          "qualifier": fields[2], "raw": line})
                measured = (build["exit_code"] == 0 and
                            {item["function"] for item in functions} ==
                            {"read_one_scalar", "read_two_scalars"})
                resource_measurements.append({
                    "name": name, "compiler": compiler["requested"],
                    "standard": standard, "optimization": optimization,
                    "status": "measured" if measured else "unavailable",
                    "metric": "compiler-reported per-function static stack usage",
                    "acceptance_threshold": None,
                    "includes_callee_or_recursion": False,
                    "compile_execution": name + "-compile",
                    "stack_file": str(stack_file), "raw_stack_usage": raw_stack,
                    "functions": functions,
                })
                print(prefix + ": complete", flush=True)

    hashes_after = {str(path.relative_to(ROOT)): digest(path) for path in tracked}
    cases.append({"case": "inputs-stable-during-run",
                  "passed": hashes_before == hashes_after})
    summary = {
        "scope": "handwritten design candidate C; not Cyan compiler implementation validation",
        "created_utc": datetime.now(timezone.utc).isoformat(),
        "platform": platform.platform(), "python": sys.version,
        "cwd": str(ROOT), "compilers": compilers,
        "sha256_before": hashes_before, "sha256_after": hashes_after,
        "cases": cases, "executions": executions,
        "resource_measurements": resource_measurements,
        "passed": sum(case["passed"] for case in cases), "total": len(cases),
    }
    (output / "summary.json").write_text(
        json.dumps(summary, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print(str(summary["passed"]) + "/" + str(summary["total"]) + " passed")
    measured = sum(item["status"] == "measured" for item in resource_measurements)
    print(str(measured) + "/" + str(len(resource_measurements)) + " stack measurements available")
    print(output / "summary.json")
    return 0 if summary["passed"] == summary["total"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
