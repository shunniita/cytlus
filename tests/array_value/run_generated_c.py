"""Validate array-value generated C with GCC and Clang in C99 and C11 modes."""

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

from compiler_evidence import SUPPORT, record_compiler


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
E2E_CASES = ROOT / "tests" / "e2e" / "cases"
CASE_NAMES = [
    "10_array",
    "11_array_assign",
    "12_loop_array",
    "78_array_value_copies",
    "79_array_value_positions",
    "80_array_assignment",
    "81_array_assignment_place_trap_precedes_value_spin",
    "82_array_assignment_outer_index_trap_precedes_inner_spin",
    "83_array_call_result_composition",
]
CONST_SOURCE = HERE / "const_mutation.cyt"
CONST_MUTATIONS = {
    "immutable-wrapper": "immutable_wrapper.cytlus_items[0] = 9;",
    "struct-array-field": "immutable_box.values.cytlus_items[0] = 9;",
    "array-struct-array-field": (
        "immutable_cells.cytlus_items[0].values.cytlus_items[0] = 9;"
    ),
}
CONST_DECLARATIONS = {
    "immutable-wrapper": r"const\s+cytlus_array_i32_2\s+immutable_wrapper\s*=\s*source;",
    "struct-array-field": r"const\s+Box\s+immutable_box\s*=",
    "array-struct-array-field": (
        r"const\s+cytlus_array_Box_2\s+immutable_cells\s*=\s*cell_source;"
    ),
}
CONST_DIAGNOSTIC = re.compile(
    r"read.only|read-only|const.qualified|cannot assign", re.IGNORECASE
)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def expected_result(source):
    match = re.search(r"^// expect: (?P<value>\d+|trap)\s*$", source, re.MULTILINE)
    if match is None:
        raise ValueError("missing // expect metadata")
    return match.group("value")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compiler", action="append", help="default: gcc and clang")
    parser.add_argument("--run-id", help="optional unique log-directory suffix")
    args = parser.parse_args()

    run_id = args.run_id or datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    if not re.fullmatch(r"[A-Za-z0-9_-]+", run_id):
        parser.error("run-id must contain only letters, digits, underscore and hyphen")
    output = ROOT / "target" / "test-logs" / ("array-value-generated-c-" + run_id)
    output.mkdir(parents=True, exist_ok=False)
    generated = output / "generated"
    generated.mkdir()

    tracked = [
        Path(__file__).resolve(), HERE / "compiler_evidence.py",
        SUPPORT / "cargo_artifact.py", CONST_SOURCE,
    ]
    tracked += [E2E_CASES / (name + ".cyt") for name in CASE_NAMES]
    hashes_before = {str(path.relative_to(ROOT)): digest(path) for path in tracked}
    executions = []
    checks = []

    def execute(command, name, timeout=30):
        started = time.monotonic()
        record = {
            "name": name,
            "command": [str(argument) for argument in command],
            "timeout_seconds": timeout,
        }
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
            record.update(
                exit_code=None, timed_out=False, launch_error=str(error)
            )
            stdout, stderr = b"", str(error).encode("utf-8")
        record["seconds"] = round(time.monotonic() - started, 4)
        record["stdout"] = stdout.decode("utf-8", errors="replace")
        record["stderr"] = stderr.decode("utf-8", errors="replace")
        (output / (name + ".stdout.txt")).write_bytes(stdout)
        (output / (name + ".stderr.txt")).write_bytes(stderr)
        executions.append(record)
        return record

    build = execute(
        ["cargo", "build", "--quiet", "--offline", "--message-format=json-render-diagnostics"],
        "cargo-build", 120,
    )
    checks.append({"check": "cargo-build", "passed": build["exit_code"] == 0})
    cytlus_exe = record_compiler(build, checks, hashes_before)

    sources = {name: E2E_CASES / (name + ".cyt") for name in CASE_NAMES}
    sources["const-control"] = CONST_SOURCE
    generated_files = {}
    expected = {}
    for name, source_path in sources.items():
        source = source_path.read_text(encoding="utf-8")
        expected[name] = expected_result(source)
        transpile = None
        if cytlus_exe:
            transpile = execute([str(cytlus_exe), str(source_path)], name + "-transpile")
        c_path = generated / (name + ".c")
        c_path.write_text(transpile["stdout"] if transpile else "", encoding="utf-8", newline="")
        generated_files[name] = c_path
        passed = transpile is not None and transpile["exit_code"] == 0 and transpile["stderr"] == ""
        checks.append({"check": name + ":transpile", "passed": passed})

    const_c = generated_files["const-control"].read_text(encoding="utf-8")
    for name, pattern in CONST_DECLARATIONS.items():
        checks.append(
            {
                "check": "const-declaration:" + name,
                "passed": re.search(pattern, const_c) is not None,
                "pattern": pattern,
            }
        )

    return_line = "    return "
    # The entry body is a separate function; the last return in the file belongs to the generated main.
    main_start = const_c.find("int main(void)")
    insertion = const_c.rfind(return_line, 0, main_start if main_start >= 0 else len(const_c))
    checks.append({"check": "const-mutation-insertion-point", "passed": insertion >= 0})
    mutant_files = {}
    if insertion >= 0:
        for name, statement in CONST_MUTATIONS.items():
            mutant = const_c[:insertion] + "    " + statement + "\n" + const_c[insertion:]
            mutant_path = generated / ("const-negative-" + name + ".c")
            mutant_path.write_text(mutant, encoding="utf-8", newline="")
            mutant_files[name] = mutant_path

    compilers = []
    for requested in args.compiler or ["gcc", "clang"]:
        executable = shutil.which(requested)
        available = executable is not None
        checks.append({"check": requested + ":available", "passed": available})
        if not available:
            continue
        version = execute([executable, "--version"], requested + "-version", 10)
        compilers.append(
            {
                "requested": requested,
                "executable": executable,
                "version": version["stdout"],
            }
        )

    outcomes = {}
    for compiler in compilers:
        for standard in ["c99", "c11"]:
            prefix = compiler["requested"] + "-" + standard
            flags = [
                compiler["executable"],
                "-std=" + standard,
                "-O0",
                "-pedantic-errors",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-Werror=implicit-function-declaration",
                "-Werror=unused-function",
                "-Werror=parentheses",
            ]
            for name in sources:
                binary = output / (prefix + "-" + name + (".exe" if os.name == "nt" else ""))
                compile_record = execute(
                    flags + [str(generated_files[name]), "-o", str(binary)],
                    prefix + "-" + name + "-compile",
                )
                compile_passed = compile_record["exit_code"] == 0
                checks.append(
                    {"check": prefix + ":" + name + ":compile", "passed": compile_passed}
                )
                if not compile_passed:
                    continue
                run = execute([str(binary)], prefix + "-" + name + "-run", 5)
                expectation = expected[name]
                if expectation == "trap":
                    passed = not run["timed_out"] and run["exit_code"] not in (None, 0)
                    outcome = "trap" if passed else "unexpected"
                else:
                    passed = not run["timed_out"] and run["exit_code"] == int(expectation)
                    outcome = str(run["exit_code"])
                outcomes[(compiler["requested"], standard, name)] = outcome
                checks.append(
                    {
                        "check": prefix + ":" + name + ":run",
                        "passed": passed,
                        "expected": expectation,
                        "actual_exit": run["exit_code"],
                        "timed_out": run["timed_out"],
                    }
                )

            for name, mutant_path in mutant_files.items():
                object_path = output / (prefix + "-const-negative-" + name + ".o")
                record = execute(
                    flags + ["-c", str(mutant_path), "-o", str(object_path)],
                    prefix + "-const-negative-" + name,
                )
                diagnostic_mentions_const = CONST_DIAGNOSTIC.search(record["stderr"]) is not None
                checks.append(
                    {
                        "check": prefix + ":const-negative:" + name,
                        "passed": record["exit_code"] not in (None, 0) and diagnostic_mentions_const,
                        "exit_code": record["exit_code"],
                        "diagnostic_mentions_const": diagnostic_mentions_const,
                    }
                )

    for compiler in compilers:
        for name in CASE_NAMES:
            c99 = outcomes.get((compiler["requested"], "c99", name))
            c11 = outcomes.get((compiler["requested"], "c11", name))
            checks.append(
                {
                    "check": compiler["requested"] + ":c99-c11-match:" + name,
                    "passed": c99 is not None and c99 == c11,
                    "c99": c99,
                    "c11": c11,
                }
            )

    hashes_after = {key: digest(ROOT / key) for key in hashes_before}
    checks.append(
        {
            "check": "inputs-stable-during-run",
            "passed": hashes_before == hashes_after,
        }
    )
    summary = {
        "scope": "actual Cytlus-generated C for array value semantics",
        "created_utc": datetime.now(timezone.utc).isoformat(),
        "platform": platform.platform(),
        "python": sys.version,
        "cwd": str(ROOT),
        "compilers": compilers,
        "standards": ["c99", "c11"],
        "optimization": "O0",
        "case_names": CASE_NAMES,
        "sha256_before": hashes_before,
        "sha256_after": hashes_after,
        "checks": checks,
        "executions": executions,
        "passed": sum(check["passed"] for check in checks),
        "total": len(checks),
    }
    summary_path = output / "summary.json"
    summary_path.write_text(
        json.dumps(summary, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print(str(summary["passed"]) + "/" + str(summary["total"]) + " passed")
    print(summary_path)
    return 0 if summary["passed"] == summary["total"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
