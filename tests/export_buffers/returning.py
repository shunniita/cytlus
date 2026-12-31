#!/usr/bin/env python3
"""Check that a stop handler that returns, against its contract, never lets the exported call continue.

python3 tests/export_buffers/returning.py --generated DIRECTORY --output NEW [--cc "gcc -std=c99 -O2" ...]

DIRECTORY holds freestanding.c and freestanding.h of the suite `minimal`.
"""
import argparse
import importlib.util
from pathlib import Path
import shutil
import sys

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("export_buffers_runtime", HERE / "runtime.py")
runtime = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runtime)
runner = runtime.runner
HANDLED = b"freestanding-handler".hex()


def without(text, part):
    if text.count(part) != 1:
        raise ValueError(f"expected one {part!r}")
    return text.replace(part, "")


def never_resumes(row):
    return row["timed_out"] and not row["stdout"] and row["stderr"] == HANDLED


def resumes(row):
    """The call goes on to its result: `accepts` returns true, and the caller reports that it came back."""
    return row["exit"] == 93 and row["stdout"] == b"1 ".hex() and row["stderr"] == HANDLED


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--generated", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--cc", action="append")
    args = parser.parse_args()
    output = args.output.resolve()
    inputs = output / "input"
    inputs.mkdir(parents=True)
    # The executor needs both profiles; only the freestanding one has a handler.
    for profile in runner.PROFILES:
        for extension in ("c", "h"):
            shutil.copyfile(args.generated / f"freestanding.{extension}", inputs / f"{profile}.{extension}")
    args.suite, args.compiler, args.generated = "minimal", None, inputs
    runtime.input_directory(args, output, None)
    driver = output / "driver.c"
    driver.write_text(without((inputs / "driver.c").read_text("utf-8"), "    _Exit(99);\n"), "utf-8", newline="\n")
    source = (inputs / "freestanding.c").read_text("utf-8")
    # Without the loop, the call that ignores its slice must visibly continue, so the check can tell the difference.
    # A null reference has no such control, because its body would read through the null pointer.
    programs = (
        ("stops", source, ("bounds", "null-reference"), never_resumes),
        ("continues", without(source, " for (;;) {}"), ("bounds",), resumes),
    )
    failures = []
    for number, configuration in enumerate(runner.compiler_configurations(args.cc)):
        for name, text, cases, expected in programs:
            directory = output / f"{number}-{name}"
            directory.mkdir()
            (directory / "generated.c").write_text(text, "utf-8", newline="\n")
            executable = directory / "program.exe"
            command = runner.compiler_command(configuration, "freestanding", directory / "generated.c", driver, executable)
            build = runner.execute(command, directory / "build", 120)
            if build["exit"] != 0:
                failures.append(f"{configuration}/{name}: build failed")
                continue
            for case in cases:
                row = runner.execute([str(executable), case], directory / case, 2)
                if not expected(row):
                    failures.append(f"{configuration}/{name}/{case}: {row}")
    for failure in failures:
        print(f"FAIL {failure}")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
