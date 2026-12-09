"""Run conditional-parent generated C after the propagation_conditional_parents Rust test."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import sys

ROOT = Path(__file__).resolve().parents[3]
HERE = Path(__file__).resolve().parent
OUTPUT = ROOT / "target/task5-3"
sys.path.insert(0, str(ROOT / "tests/result_errdefer"))
from run_integration import check_runtime, run


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--standards", default="c11")
    parser.add_argument("--negative-control", choices=("stdout", "exit"))
    args = parser.parse_args()
    cases = json.loads((HERE / "cases.json").read_text(encoding="utf-8"))
    folder = OUTPUT / "runtime"
    folder.mkdir(parents=True, exist_ok=True)
    count = 0
    inputs = [HERE / name for name in ("main.cyt", "harness.c", "cases.json", "run.py")]
    for profile in ("Hosted", "Freestanding"):
        source = OUTPUT / "generated" / (profile + ".c")
        inputs.append(source)
        for name in ("gcc", "clang"):
            cc = shutil.which(name)
            driver = []
            if cc is None and name == "clang":
                cc = shutil.which("clang++")
                driver = ["--driver-mode=gcc"]
            if cc is None:
                raise RuntimeError(f"{name} is required on PATH")
            for standard in args.standards.split(","):
                for opt in ("O0", "O2"):
                    label = "-".join((profile.lower(), name, standard, opt))
                    common = [cc, *driver, "-std=" + standard, "-" + opt, "-Wall", "-Wextra",
                              "-Werror", "-pedantic-errors", "-include",
                              ROOT / "tests/e2e/c23_reserved_name_probe.h"]
                    flags = ["-ffreestanding", "-fno-builtin"] if profile == "Freestanding" else []
                    obj = folder / (label + ".o")
                    exe = folder / (label + (".exe" if sys.platform == "win32" else ""))
                    run(common + flags + ["-c", source, "-o", obj], folder, label + "-compile")
                    run(common + [obj, HERE / "harness.c", "-o", exe], folder, label + "-link")
                    count += check_runtime(args, folder, label, exe, cases, profile.lower())
    (OUTPUT / "runtime-inputs-sha256.json").write_text(json.dumps({
        str(path.relative_to(ROOT)): hashlib.sha256(path.read_bytes()).hexdigest()
        for path in inputs
    }, indent=2) + "\n", encoding="utf-8")
    print(f"PASS: {count} conditional-parent generated-C observations")


if __name__ == "__main__":
    main()
