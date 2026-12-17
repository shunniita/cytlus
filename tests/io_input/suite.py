"""Run all io-input checks serially. Each native configuration is mandatory."""

import argparse
from collections import Counter
from datetime import datetime, timezone
from itertools import product
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import traceback
from types import SimpleNamespace

import verify_clients as clients
import verify_input_runtime as runtime
from generated import matrix

HERE = Path(__file__).resolve().parent
CONFIGS = set(product(("gcc", "clang"), ("c99", "c11", "c17", "c23"), ("O0", "O2")))
if os.name == "nt":
    CONFIGS.update({("msvc", "c11", "Od"), ("msvc", "c11", "O2")})
CLIENTS = {"lines", "bytes", "mixed", "read_only", "read_line_only", "parse_only",
           "parse", "all_inputs", "echo", "sum", "effects", "fault"}


def references():
    for filename in ("test_baseline.py", "test_int_reference.py", "test_stdin_runner.py",
                     "../io_print/test_docs.py", "test_suite.py"):
        print(filename, flush=True)
        subprocess.run([sys.executable, "-B", HERE / filename], check=True, timeout=180)


def verify_config(directory, config, cases, programs):
    counts = Counter()
    runtime.verify_reads(directory, config, counts)
    runtime.verify_parse(directory, config, counts, cases)
    if counts != {"builds": 6, "runs": 649}:
        raise RuntimeError(f"incomplete runtime checks for {config}: {counts}")
    checked = clients.run_config(programs, config)
    if set(checked) != CLIENTS or len(checked) != len(CLIENTS):
        raise RuntimeError(f"incomplete client checks for {config}: {checked}")


def native(root, compiler, completed):
    configs = matrix.configurations()
    if len(configs) != len(CONFIGS) or set(configs) != CONFIGS:
        raise RuntimeError(f"incomplete configuration list: {configs}")
    runtime.self_check()
    cases = runtime.parse_cases()
    programs = clients.compile_clients(SimpleNamespace(output=root, compiler=compiler))
    for config in configs:
        start = time.monotonic()
        name = "-".join(config)
        directory = root / name
        directory.mkdir()
        verify_config(directory, config, cases, programs)
        completed[name] = round(time.monotonic() - start, 3)
    if set(completed) != {"-".join(config) for config in CONFIGS}:
        raise RuntimeError(f"missing configuration results: {completed}")


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compiler", type=Path)
    parser.add_argument("--evidence-dir", type=Path)
    args = parser.parse_args(argv)
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    output = (args.evidence_dir or HERE.parents[1] / "target/test-logs/io-input" / stamp).resolve()
    output.mkdir(parents=True)
    print(f"io-input evidence: {output}", flush=True)
    start = time.monotonic()
    completed = {}
    summary = dict(revision=matrix.run.git_rev_head(), command=sys.argv, total=len(CONFIGS),
                   seconds=completed, returncode=1)
    try:
        references()
        compiler = args.compiler.resolve(strict=True) if args.compiler else matrix.run.build_cytlusc()
        summary["compiler"] = str(compiler)
        with tempfile.TemporaryDirectory(prefix="io-input-") as tmp:
            native(Path(tmp), compiler, completed)
        summary["returncode"] = 0
    except Exception:
        error = traceback.format_exc()
        (output / "failure.log").write_text(error, encoding="utf-8")
        print(error, file=sys.stderr)
    summary.update(passed=len(completed), elapsed=round(time.monotonic() - start, 3))
    (output / "summary.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
    print(json.dumps(summary))
    print(f"合計: {len(CONFIGS)} PASS: {len(completed)} FAIL: {len(CONFIGS) - len(completed)} SKIP: 0")
    return summary["returncode"]


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    sys.exit(main())
