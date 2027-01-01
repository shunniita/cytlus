"""Run every documentation example checker with the arguments it needs.

These checkers are not part of run_compact.ps1, so a document edit can break one without any
standard step failing. Run this after changing docs/ or README files:

    python tests/run_docs.py

Each checker is judged by its exit code only. The STD.md checker needs the diagnostic observer,
which tests/std_core_functions/artifacts.ps1 builds next to the CLI.
"""
import json
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def run(command):
    return subprocess.run(command, cwd=ROOT, capture_output=True, text=True, encoding="utf-8", errors="replace")


def main():
    subprocess.run(["cargo", "build", "--quiet"], cwd=ROOT, check=True)
    compiler = ROOT / "target/debug/cytlusc.exe"
    if not compiler.exists():
        compiler = ROOT / "target/debug/cytlusc"
    logs = ROOT / "target/test-logs/run-docs" / time.strftime("%Y%m%dT%H%M%S")
    logs.mkdir(parents=True)

    artifacts_dir = ROOT / "target/std-core-artifacts"
    subprocess.run(
        ["pwsh", "-NoProfile", "-File", str(ROOT / "tests/std_core_functions/artifacts.ps1"),
         "-SourceRoot", str(ROOT), "-TargetDir", str(artifacts_dir)],
        cwd=ROOT, check=True, stdout=subprocess.DEVNULL)
    artifacts = json.loads((artifacts_dir / "artifacts.json").read_text(encoding="utf-8"))["artifacts"]

    py = sys.executable
    checkers = [
        [py, "tests/allocator/docs.py", str(compiler), str(logs / "allocator")],
        [py, "tests/str_operations/docs.py", str(compiler), str(logs / "str-operations")],
        [py, "tests/compound_assignment/docs.py"],
        [py, "tests/generic_types/docs.py"],
        [py, "tests/generic_types/test_docs.py"],
        [py, "tests/let_else/docs.py"],
        [py, "tests/let_patterns/docs.py"],
        [py, "tests/loop_control/docs.py"],
        [py, "tests/moves/docs.py"],
        [py, "tests/references/docs.py"],
        [py, "tests/tagged_unions/docs.py"],
        [py, "tests/traits/docs.py"],
        [py, "tests/traits/docs.py", "--document", "docs/STD.md",
         "--compiler", artifacts["cli"]["path"], "--diagnostics", artifacts["observer"]["path"]],
        [py, "tests/mutable_array_slices/docs.py", str(compiler), str(logs / "mutable-slices")],
        [py, "tests/readonly_array_slices/docs.py", str(compiler), str(logs / "readonly-slices")],
        [py, "tests/nonescaping_closures/docs.py", "--compiler", str(compiler),
         "--output", str(logs / "closures")],
        [py, "tests/postfix_propagation/docs.py", str(compiler)],
        [py, "-B", "tests/value_if_expressions/run.py", str(compiler)],
        [py, "tests/compile_time_functions/run_guide.py", str(compiler)],
        [py, "tests/extern_repr_c_references/run_guide.py", str(compiler)],
        [py, "tests/extern_scalar_references/run_guide.py", str(compiler)],
        [py, "tests/io_print/docs.py"],
        [py, "tests/generic_slices/docs.py", "--compiler", str(compiler), "--output", str(logs / "generic-slices")],
        [py, "tests/array_repeat/docs.py", "--compiler", str(compiler), "--output", str(logs / "array-repeat")],
        [py, "tests/export_buffers/docs.py", "--compiler", str(compiler), "--output", str(logs / "export-buffers")],
        [py, "tests/repr_c_slices/docs.py", "--compiler", str(compiler), "--output", str(logs / "repr-c-slices")],
    ]
    with ThreadPoolExecutor(max_workers=6) as pool:
        results = list(pool.map(run, checkers))
    failed = []
    for command, result in zip(checkers, results):
        label = " ".join(Path(part).as_posix() if part.endswith(".py") else part
                         for part in command[1:3] if not part.startswith(str(ROOT)))
        status = "PASS" if result.returncode == 0 else f"FAIL (exit {result.returncode})"
        print(f"{status} {label}")
        if result.returncode != 0:
            failed.append(label)
            print((result.stdout + result.stderr).strip()[-2000:])
    print(f"{len(checkers) - len(failed)}/{len(checkers)} documentation checkers passed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
