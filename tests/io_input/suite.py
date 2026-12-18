"""Run all io-input checks serially. Each native configuration is mandatory."""

import argparse
from contextlib import redirect_stdout, redirect_stderr
from collections import Counter
from datetime import datetime, timezone
from itertools import product
import json
import os
from pathlib import Path
import subprocess
import sys
import time
import traceback
from types import SimpleNamespace

import verify_clients as clients
import verify_input_runtime as runtime
from generated import matrix
import verify_float_parse as floats

HERE = Path(__file__).resolve().parent
CONFIGS = set(product(("gcc", "clang"), ("c99", "c11", "c17", "c23"), ("O0", "O2")))
if os.name == "nt":
    CONFIGS.update({("msvc", "c11", "Od"), ("msvc", "c11", "O2")})
CLIENTS = {"lines", "bytes", "mixed", "read_only", "read_line_only", "parse_only",
           "parse", "all_inputs", "echo", "sum", "effects", "fault"}

FLOAT_GROUPS = ("unit", "locale", "performance", "minimal", "clients", "roundtrip")


def references():
    for filename in ("test_baseline.py", "test_int_reference.py", "test_stdin_runner.py",
                     "../io_print/test_docs.py", "float_reference.py", "test_suite.py"):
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
    return {**counts, "clients": checked}


def validate_float_records(records):
    names = [row["group"] for row in records]
    if len(names) != len(FLOAT_GROUPS) or set(names) != set(FLOAT_GROUPS):
        raise RuntimeError(f"incomplete or duplicate float groups: {names}")
    if any(row["status"] != "passed" or row["returncode"] != 0 or
           row.get("inputs", 0) <= 0 for row in records):
        raise RuntimeError(f"failed or unrun float groups: {records}")


def run_float_groups(directory, actions):
    directory.mkdir(parents=True, exist_ok=True)
    records = []
    for name in FLOAT_GROUPS:
        start = time.monotonic()
        row = dict(group=name, status="failed", returncode=1, inputs=0)
        with (directory / (name + ".stdout.log")).open("w", encoding="utf-8") as out, \
             (directory / (name + ".stderr.log")).open("w", encoding="utf-8") as err:
            with redirect_stdout(out), redirect_stderr(err):
                try:
                    row.update(actions[name]())
                    row.update(status="passed", returncode=0)
                except SystemExit as error:
                    row.update(status="unrun", returncode=error.code or 1)
                    traceback.print_exc()
                except Exception as error:
                    row.update(returncode=getattr(error, "returncode", 1), error=str(error))
                    traceback.print_exc()
        row["elapsed_s"] = round(time.monotonic() - start, 3)
        records.append(row)
        print(f"float {directory.name} {name}: {row['status']}", flush=True)
    return records


def float_actions(directory, config, programs):
    cc, std, opt = config
    actions = {}
    for name, function in (("unit", floats.run_unit), ("locale", floats.run_locale),
                           ("performance", floats.run_performance)):
        work = directory / name
        work.mkdir()
        args = SimpleNamespace(work_dir=work, cc=cc, std=std, opt=opt, locale_name=None)
        actions[name] = lambda function=function, args=args: function(args)
    actions.update(minimal=lambda: floats.run_minimal(programs["minimal"], config),
                   clients=lambda: floats.run_float_clients(programs["clients"], config),
                   roundtrip=lambda: floats.run_roundtrip(programs["roundtrip"], config))
    return actions


def native(root, compiler, completed, reports=None):
    configs = matrix.configurations()
    if len(configs) != len(CONFIGS) or set(configs) != CONFIGS:
        raise RuntimeError(f"incomplete configuration list: {configs}")
    runtime.self_check()
    cases = runtime.parse_cases()
    args = SimpleNamespace(output=root, compiler=compiler)
    programs = clients.compile_clients(args)
    float_programs = None
    reports = reports if reports is not None else {}
    for config in configs:
        start = time.monotonic()
        name = "-".join(config)
        directory = root / name
        directory.mkdir()
        legacy = verify_config(directory, config, cases, programs)
        if float_programs is None:
            float_programs = {"clients": floats.compile_float_clients(args),
                              "roundtrip": floats.compile_roundtrip(args),
                              "minimal": floats.compile_minimal(args)}
        records = run_float_groups(directory, float_actions(directory, config, float_programs))
        reports[name] = dict(configuration=list(config), legacy=legacy, groups=records)
        try:
            validate_float_records(records)
        except RuntimeError:
            continue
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
                   seconds=completed, returncode=1, configurations={})
    try:
        references()
        compiler = args.compiler.resolve(strict=True) if args.compiler else matrix.run.build_cytlusc()
        summary["compiler"] = str(compiler)
        native(output, compiler, completed, summary["configurations"])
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
