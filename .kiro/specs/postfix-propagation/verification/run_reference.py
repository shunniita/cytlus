"""Compare the explicit Result program (or its replacement) with the fixed traces."""

import argparse
from datetime import datetime, timezone
from pathlib import Path
import shutil
import sys


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
FIXTURES = ROOT / "tests" / "result_errdefer"
sys.path.insert(0, str(FIXTURES))
from run_integration import runtime_suite


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("--source", type=Path, default=HERE / "explicit-result.cyt")
    parser.add_argument("--negative-control", action="store_const", const="stdout")
    args = parser.parse_args()
    compilers = {name: shutil.which(name) for name in ("gcc", "clang")}
    if not all(compilers.values()):
        parser.error("both gcc and clang must be on PATH")
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    folder = ROOT / "target/test-logs/postfix-propagation" / stamp
    folder.mkdir(parents=True)
    print(f"logs: {folder}", flush=True)
    count = runtime_suite(args, folder, args.compiler.resolve(strict=True), compilers,
                          args.source.resolve(strict=True), FIXTURES / "integration.c",
                          HERE / "explicit-result-cases.json")
    print(f"PASS: {count} observations")


if __name__ == "__main__":
    main()
