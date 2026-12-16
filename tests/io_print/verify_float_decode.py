#!/usr/bin/env python3
"""Task 2.2: raw IEEE inputs, exact output bytes on the native io-print matrix."""
import argparse
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile

sys.dont_write_bytecode = True
from float_reference import iter_cases
import matrix

ROOT = Path(__file__).resolve().parents[2]


def verify(args, directory):
    runtime = (ROOT / "src/codegen/io_runtime.c").read_text(encoding="utf-8")
    sections = []
    for name in ("float_digits", "write_f32", "write_f64"):
        begin = f"/* cytlus-io:begin {name} */"
        end = f"/* cytlus-io:end {name} */"
        sections.append(runtime.split(begin)[1].split(end)[0] if begin in runtime else "")
    (directory / "float_runtime.h").write_text("\n".join(sections), encoding="ascii")
    shutil.copyfile(ROOT / "tests/io_print/test_runtime_float_decode.c", directory / "driver.c")
    cases = [case for width in (32, 64) for case in iter_cases(width, args.random_count)]
    payload = "".join(f'{c["width"]} {c["bits"]:x}\n' for c in cases).encode("ascii")
    expected = [c["expected"].encode("ascii").hex().encode("ascii") for c in cases]
    results = {}
    for config in matrix.configurations():
        key = "-".join(config)
        evidence = matrix.Evidence(args.log_dir / key)
        exe = matrix.build(directory, config, evidence, "driver.c")
        for status in (0, 2, 3):
            proc = evidence.execute([exe, str(status)], input=payload, timeout=180,
                                    label=f"{len(cases)} raw IEEE inputs; status={status}")
            actual = proc.stdout.splitlines()
            if proc.returncode or proc.stderr or actual != expected:
                mismatch = next((i for i in range(len(cases))
                                 if i >= len(actual) or actual[i] != expected[i]), None)
                detail = cases[mismatch] if mismatch is not None else "extra output or execution failure"
                raise RuntimeError(f"{key}: exit={proc.returncode} lines={len(actual)}/{len(cases)} first={detail!r} stderr={proc.stderr!r}")
        results[key] = 3
        print(f"PASS {key}: {len(cases)} raw inputs x status 0/2/3; single write, alternating streams", flush=True)
    matrix.validate(results, 3)
    (args.log_dir / "results.json").write_text(json.dumps(dict(configurations=results, inputs=len(cases)), indent=2), encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--log-dir", type=Path, required=True)
    parser.add_argument("--random-count", type=int, default=10000)
    args = parser.parse_args()
    args.log_dir = args.log_dir.resolve()
    args.log_dir.mkdir(parents=True, exist_ok=True)
    temp_root = Path("C:/Users/Astromeda/AI-Temp/work" if os.name == "nt" else "/mnt/c/Users/Astromeda/AI-Temp/work")
    with tempfile.TemporaryDirectory(prefix="io-print-float-decode22-", dir=temp_root) as tmp:
        verify(args, Path(tmp))


if __name__ == "__main__":
    main()
