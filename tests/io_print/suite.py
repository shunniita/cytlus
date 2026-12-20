"""Run io-print checks serially, preserving raw streams as hex in commands.jsonl."""
from datetime import datetime, timezone
import json
import os
import subprocess
import sys
import traceback

import docs
import matrix
import run
import verify_bytes
import verify_failures
import verify_float
import verify_float_locale
import verify_os_interop
import verify_traits


def native(root):
    for name, check in (("bytes", verify_bytes.verify), ("traits", verify_traits.verify),
                        ("failures", verify_failures.run_checks), ("interop", verify_os_interop.verify), ("float", verify_float.verify)):
        directory = root / name
        directory.mkdir()
        check(directory, True)
    directory = root / "float-locale"
    directory.mkdir()
    verify_float_locale.verify(directory, True,
                               generate_locale=os.name != "nt" and "WSL_DISTRO_NAME" in os.environ)
    docs.main(root / "docs")
    # Require all independent stage reports, including both failure drivers.
    stages = {"bytes": 770, "bytes/only-c": 1, "traits": 39, "failures/inject": 26, "failures/trap": 4,
              "interop": 40 if os.name == "nt" else 4, "float": 68, "float-locale": 4}
    for name, cases in stages.items():
        matrix.validate(json.loads((root / name / "results.json").read_text(encoding="utf-8")), cases)
    examples = json.loads((root / "docs/results.json").read_text(encoding="utf-8"))
    if (len(examples) != docs.EXPECTED_ACCEPTED_EXAMPLES + docs.EXPECTED_REJECTED_EXAMPLES or
            sum(item.get("rejected", False) for item in examples) != docs.EXPECTED_REJECTED_EXAMPLES):
        raise RuntimeError("incomplete documentation evidence")
    for item in examples:
        if not item.get("rejected"):
            matrix.validate(item["configurations"], 1)
    return len(matrix.configurations())


def linux(root):
    directory = root / "linux"
    cmd = ["wsl", "-e", "bash", "-lc",
           'exec python3 -B tests/io_print/run.py suite --evidence-dir "$1"',
           "io-print", run.win_to_wsl_path(directory)]
    proc = subprocess.run(cmd, cwd=run.REPO_ROOT, capture_output=True)
    (root / "linux.stdout").write_bytes(proc.stdout)
    (root / "linux.stderr").write_bytes(proc.stderr)
    (root / "linux.json").write_text(json.dumps(dict(cmd=cmd, returncode=proc.returncode)), encoding="utf-8")
    proc.check_returncode()
    summary = json.loads((directory / "summary.json").read_text(encoding="utf-8"))
    if summary["passed"] != 16:
        raise RuntimeError(f"incomplete Linux suite: {summary}")
    return 16


def main(args):
    sys.stdout.reconfigure(encoding="utf-8")
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    root = (args.evidence_dir or run.REPO_ROOT / "target/test-logs/io-print" / stamp).resolve()
    root.mkdir(parents=True, exist_ok=True)
    if any(root.iterdir()):
        raise ValueError(f"evidence directory must be empty: {root}")
    print(f"io-print evidence: {root}", flush=True)
    total = 34 if args.include_wsl else (18 if os.name == "nt" else 16)
    passed = 0
    try:
        if args.include_wsl and os.name != "nt":
            raise ValueError("--include-wsl requires Windows")
        if len(matrix.configurations()) != (18 if os.name == "nt" else 16):
            raise RuntimeError("incomplete native configuration list")
        passed = native(root)
        if args.include_wsl:
            passed += linux(root)
    except Exception:
        error = traceback.format_exc()
        (root / "failure.log").write_text(error, encoding="utf-8")
        print(error, file=sys.stderr)
    summary = dict(revision=run.git_rev_head(), command=sys.argv, total=total, passed=passed,
                   failed=total - passed, returncode=int(passed != total))
    (root / "summary.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
    print(f"合計: {total} PASS: {passed} FAIL: {total - passed} SKIP: 0")
    return summary["returncode"]
