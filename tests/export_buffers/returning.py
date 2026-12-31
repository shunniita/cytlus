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
CASES = ("bounds", "null-reference")


def without(text, part):
    if text.count(part) != 1:
        raise ValueError(f"expected one {part!r}")
    return text.replace(part, "")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--generated", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--cc", action="append")
    args = parser.parse_args()
    args.suite, args.compiler = "minimal", None
    output = args.output.resolve()
    output.mkdir(parents=True)
    # The executor needs both headers; only the freestanding profile has a handler.
    for extension in ("c", "h"):
        shutil.copyfile(args.generated / f"freestanding.{extension}", args.generated / f"hosted.{extension}")
    generated = runtime.input_directory(args, output, None)
    driver = output / "driver.c"
    driver.write_text(without((generated / "driver.c").read_text("utf-8"), "    _Exit(99);\n"), "utf-8", newline="\n")
    source = (generated / "freestanding.c").read_text("utf-8")
    programs = {"stops": source, "continues": without(source, " for (;;) {}")}
    failures = []
    for number, configuration in enumerate(runner.compiler_configurations(args.cc)):
        for name, text in programs.items():
            directory = output / f"{number}-{name}"
            directory.mkdir()
            (directory / "generated.c").write_text(text, "utf-8", newline="\n")
            executable = directory / "program.exe"
            command = runner.compiler_command(configuration, "freestanding", directory / "generated.c", driver, executable)
            build = runner.execute(command, directory / "build", 120)
            if build["exit"] != 0:
                failures.append(f"{configuration}/{name}: build failed")
                continue
            for case in CASES:
                row = runner.execute([str(executable), case], directory / case, 2)
                stopped = row["timed_out"] and not row["stdout"] and row["stderr"] == b"freestanding-handler".hex()
                # The second program shows that this check notices a call that continues.
                if stopped != (name == "stops"):
                    failures.append(f"{configuration}/{name}/{case}: timed out {row['timed_out']}, exit {row['exit']}")
    for failure in failures:
        print(f"FAIL {failure}")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
