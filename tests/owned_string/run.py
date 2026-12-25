#!/usr/bin/env python3
"""Execute public CLI/library generated owned-string operations with fixed oracles.

Use --generated public-operations-*/cli or /library. Repeat --cc for Task 6.3.
"""
import argparse
import copy
from pathlib import Path
import sys

from docs import PREAMBLE, AFTER, compile_command
from runtime import compiler_configurations, execute, matches, save_json

NAMES = ("hosted", "freestanding", "heap-hosted")
DRIVER = r"""
bool check_bytes(const u8 *bytes, i64 expected) {
    static const unsigned char content[] = {65, 0, 0xc3, 0xa9, 0xf0, 0x9f, 0x98, 0x80};
    if (bytes == NULL) { return false; }
    if (expected == 0) { return true; }
    if (expected != 8) { return false; }
    for (i64 i = 0; i < expected; ++i) { if (bytes[i] != content[i]) { return false; } }
    return true;
}
"""
EXPECTED = {"exit": 0, "stdout": "", "stderr": ""}


def validate(rows, configurations):
    keys = {(cc, name) for cc in configurations for name in NAMES}
    observed = [(row["configuration"], row["case"]) for row in rows]
    if len(observed) != len(keys) or set(observed) != keys:
        raise ValueError("missing, duplicate or unexpected public operation execution")
    if any(not matches(row, EXPECTED) for row in rows):
        raise ValueError("public operation result differed from exit 0 and empty output")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--generated", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--cc", action="append")
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True)
    summary = {"passed": False, "inputs": 3, "executions": 0}
    rows, builds = [], []
    try:
        configurations = compiler_configurations(args.cc)
        for number, cc in enumerate(configurations):
            for name in NAMES:
                profile = "freestanding" if name == "freestanding" else "hosted"
                directory = output / str(number) / name
                directory.mkdir(parents=True)
                source = directory / "program.c"
                c = (args.generated / f"{name}.c").read_text(encoding="utf-8")
                source.write_text(PREAMBLE + c + DRIVER + AFTER, encoding="utf-8", newline="\n")
                executable = directory / "program.exe"
                build = execute(compile_command(cc, source, executable, profile), directory / "build", 120)
                builds.append({"configuration": cc, "case": name, **build})
                if build["exit"] != 0 or build["error"] or build["timed_out"]:
                    continue
                rows.append({"configuration": cc, "case": name,
                             **execute([str(executable)], directory / "run", 20)})
        save_json(output / "builds.json", builds)
        save_json(output / "observations.json", rows)
        validate(rows, configurations)
        controls = []
        changed = [rows[1:], rows + rows[:1]]
        for field, value in (("exit", 1), ("stdout", "78"), ("stderr", "78"),
                             ("timed_out", True), ("error", "startup failure")):
            mutant = copy.deepcopy(rows)
            mutant[0][field] = value
            changed.append(mutant)
        for number, mutant in enumerate(changed):
            try:
                validate(mutant, configurations)
            except ValueError:
                controls.append({"control": number, "detected": True})
            else:
                raise ValueError(f"public result control {number} was accepted")
        save_json(output / "result-controls.json", controls)
        summary.update(passed=True, executions=len(rows), negative_controls=len(controls))
    except (ValueError, OSError) as error:
        summary["error"] = str(error)
    save_json(output / "summary.json", summary)
    print(summary)
    return 0 if summary["passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
