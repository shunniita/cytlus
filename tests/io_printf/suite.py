"""Run all native io-printf checks serially and require every configuration."""

import argparse
from collections import Counter
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import traceback
from types import SimpleNamespace

from generated import matrix
import verify_codegen
import verify_float
import verify_formats
import verify_int_text
import verify_sink
import verify_boundaries
import verify_compat

HERE = Path(__file__).resolve().parent
LOCALE = "de-DE" if os.name == "nt" else "de_DE.UTF-8"
TOTAL = 18 if os.name == "nt" else 16
CASES = {"sink": 8, "int-text": 83163 + 8 * 4 + 4 * 4 + 1, "float": 24220, "codegen": 20,
         "formats": 97944, "boundaries": 24, "compat": 4}


class Configurations:
    def __init__(self):
        self.items = matrix.configurations()
        if len(self.items) != TOTAL or len(set(self.items)) != TOTAL:
            raise RuntimeError(f"incomplete configuration list: {self.items}")
        self.seconds = Counter()

    def __len__(self):
        return len(self.items)

    def __iter__(self):
        for config in self.items:
            start = time.monotonic()
            yield config
            self.seconds["-".join(config)] += time.monotonic() - start


def validate(results):
    if results.keys() != CASES.keys():
        raise RuntimeError(f"incomplete suite: {list(results)}")
    for stage, count in CASES.items():
        if stage == "formats":
            expected = {(config, locale): count for config in matrix.configurations()
                        for locale in ("C", LOCALE)}
        else:
            expected = dict.fromkeys(matrix.configurations(), count)
        if dict(results[stage]) != expected:
            raise RuntimeError(f"incomplete {stage}: expected {expected}, got {results[stage]}")


def references(glibc):
    commands = [("float_reference.py", "selftest"), ("test_int_text_reference.py",),
                ("test_suite.py",)]
    if glibc:
        commands.extend([("float_reference.py", "glibc"),
                         ("int_text_reference.py", "--check-python", "--check-glibc")])
    for script, *args in commands:
        print(script, *args, flush=True)
        subprocess.run([sys.executable, "-B", HERE / script, *args], check=True, timeout=180)


def native(root, compiler):
    configs = Configurations()

    def directory(name):
        path = root / name
        path.mkdir()
        return path

    def generated(name):
        return SimpleNamespace(compiler=compiler, output=directory(name), configs=configs, locale=[LOCALE])

    results = {
        "sink": verify_sink.verify(directory("sink"), configs),
        "int-text": verify_int_text.verify(directory("int-text"), configs),
        "float": verify_float.verify(directory("float"), LOCALE, configs),
        "codegen": verify_codegen.verify(compiler, root / "codegen", configs=configs),
        "formats": verify_formats.verify(generated("formats")),
        "boundaries": verify_boundaries.verify(generated("boundaries")),
        "compat": verify_compat.verify(generated("compat")),
    }
    validate(results)
    return {key: round(seconds, 3) for key, seconds in configs.seconds.items()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--evidence-dir", type=Path)
    parser.add_argument("--compiler", type=Path)
    parser.add_argument("--glibc", action="store_true", help="also run Linux CI oracle comparisons")
    options = parser.parse_args()
    sys.stdout.reconfigure(encoding="utf-8")
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    root = (options.evidence_dir or HERE.parents[1] / "target/test-logs/io-printf" / stamp).resolve()
    root.mkdir(parents=True, exist_ok=False)
    print(f"io-printf evidence: {root}", flush=True)
    start = time.monotonic()
    summary = dict(revision=matrix.run.git_rev_head(), command=sys.argv, total=TOTAL, passed=0,
                   cases=CASES, format_locales=["C", LOCALE])
    try:
        references(options.glibc)
        compiler = options.compiler.resolve(strict=True) if options.compiler else matrix.run.build_cytlusc()
        with tempfile.TemporaryDirectory(prefix="io-printf-", dir=root if os.name == "nt" else None) as tmp:
            if "WSL_DISTRO_NAME" in os.environ and sys.platform.startswith("linux"):
                locales = Path(tmp) / "locales"
                locales.mkdir()
                subprocess.run(["localedef", "--no-archive", "-i", "de_DE", "-f", "UTF-8",
                                locales / LOCALE], check=True, timeout=120)
                os.environ["LOCPATH"] = str(locales)
            summary["seconds"] = native(Path(tmp), compiler)
        summary["passed"] = TOTAL
    except Exception:
        error = traceback.format_exc()
        (root / "failure.log").write_text(error, encoding="utf-8")
        print(error, file=sys.stderr)
    summary["elapsed"] = round(time.monotonic() - start, 3)
    summary["returncode"] = int(summary["passed"] != TOTAL)
    (root / "summary.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
    print(json.dumps(summary))
    print(f"合計: {TOTAL} PASS: {summary['passed']} FAIL: {TOTAL - summary['passed']} SKIP: 0")
    return summary["returncode"]


if __name__ == "__main__":
    sys.exit(main())
