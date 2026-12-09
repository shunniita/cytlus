"""Run internal generated C after the codegen::propagation_tests Rust test."""

import hashlib
import json
from pathlib import Path
import shutil
import sys
from types import SimpleNamespace

ROOT = Path(__file__).resolve().parents[3]
HERE = Path(__file__).resolve().parent
OUTPUT = ROOT / "target/task5-1"
sys.path.insert(0, str(ROOT / "tests/result_errdefer"))
from run_integration import check_runtime, run


def main():
    cases = [
        {"mode": 0, "name": "ok-once", "stdout": "1 12 2 10 11 10 1 2 3 8 6 4 7 => 10\n"},
        {"mode": 1, "name": "first-error-and-literal-exit", "stdout": "1 13 12 41 10 11 10 1 9 8 5 6 4 7 => -41\n"},
        {"mode": 2, "name": "discarded-error", "stdout": "1 12 2 10 11 10 1 2 9 8 5 6 4 7 => -42\n"},
        {"mode": 3, "name": "outer-error", "stdout": "1 12 2 10 11 10 1 2 3 9 8 5 6 4 7 => -43\n"},
        {"mode": 4, "name": "inner-error", "stdout": "1 12 2 10 11 10 1 2 3 9 8 5 6 4 7 => -44\n"},
        {"mode": 5, "name": "snapshot-error", "stdout": "1 12 2 1 9 5 6 4 7 => -41\n"},
        {"mode": 6, "name": "snapshot-ok", "stdout": "1 12 2 1 6 4 7 => 10\n"},
        {"mode": 7, "name": "input-trap", "stdout": "1 12 2 4 ", "exit": {"hosted": 43, "freestanding": 42}},
        {"mode": 8, "name": "input-nonreturn", "stdout": "1 12 2 99 ", "exit": 44},
    ]
    folder = OUTPUT / "runtime"
    folder.mkdir(parents=True, exist_ok=True)
    count = 0
    inputs = [HERE / "main.cyt", HERE / "harness.c", Path(__file__).resolve()]
    for profile in ("Hosted", "Freestanding"):
        source = OUTPUT / "generated" / (profile + ".c")
        inputs.append(source)
        for name in ("gcc", "clang"):
            cc = shutil.which(name)
            if cc is None:
                raise RuntimeError(f"{name} is required on PATH")
            label = profile.lower() + "-" + name
            common = [cc, "-std=c11", "-O2", "-Wall", "-Wextra", "-Werror", "-pedantic-errors",
                      "-include", ROOT / "tests/e2e/c23_reserved_name_probe.h"]
            flags = ["-ffreestanding", "-fno-builtin"] if profile == "Freestanding" else []
            obj = folder / (label + ".o")
            exe = folder / (label + (".exe" if sys.platform == "win32" else ""))
            run(common + flags + ["-c", source, "-o", obj], folder, label + "-compile")
            run(common + [obj, HERE / "harness.c", "-o", exe], folder, label + "-link")
            count += check_runtime(SimpleNamespace(negative_control=None), folder, label,
                                   exe, cases, profile.lower())
    (OUTPUT / "runtime-inputs-sha256.json").write_text(json.dumps({
        str(path.relative_to(ROOT)): hashlib.sha256(path.read_bytes()).hexdigest()
        for path in inputs
    }, indent=2) + "\n", encoding="utf-8")
    print(f"PASS: {count} internal generated-C observations")


if __name__ == "__main__":
    main()
