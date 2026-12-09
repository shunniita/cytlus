"""Verify normal CLI propagation across modules, closures, and statement entries."""

import argparse
from datetime import datetime, timezone
from pathlib import Path
import shutil
import sys

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[3]
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT / "tests/result_errdefer"))
from run_integration import digest, rejection_suite, runtime_suite, save


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("--negative-control", action="store_const", const="stdout")
    args = parser.parse_args()
    compiler = args.compiler.resolve(strict=True)
    compilers = {name: shutil.which(name) for name in ("gcc", "clang")}
    if not all(compilers.values()):
        raise RuntimeError("both GCC and Clang are required")
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    folder = ROOT / "target/test-logs/postfix-propagation/task5-4" / stamp
    folder.mkdir(parents=True)
    paths = [*HERE.iterdir(), ROOT / "tests/postfix_propagation/task5_3/harness.c",
             ROOT / "tests/result_errdefer/run_integration.py",
             ROOT / "tests/e2e/c23_reserved_name_probe.h"]
    hashes = {str(path.relative_to(ROOT)): digest(path) for path in paths if path.is_file()}
    compiler_hash = digest(compiler)
    save(folder / "inputs.json", {"compiler": str(compiler), "compiler_sha256": compiler_hash,
                                 "inputs_sha256": hashes})
    try:
        count = runtime_suite(args, folder, compiler, compilers, HERE / "main.cyt",
                              ROOT / "tests/postfix_propagation/task5_3/harness.c",
                              HERE / "cases.json")
        count += rejection_suite(folder / "rejected", compiler, HERE / "rejections.json")
        if digest(compiler) != compiler_hash or any(
                digest(ROOT / path) != expected for path, expected in hashes.items()):
            raise RuntimeError("inputs changed during the run")
    except Exception as error:
        save(folder / "summary.json", {"passed": False, "error": str(error)})
        raise
    save(folder / "summary.json", {"passed": True, "observations": count})
    print(f"PASS: {count} CLI observations; logs={folder}")


if __name__ == "__main__":
    main()
