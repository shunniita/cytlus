"""Observe pointer identity, writes, and early exits across the C boundary."""
import argparse
from pathlib import Path
import shutil
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / "tests/result_errdefer"))
from run_integration import digest, runtime_suite, save


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("--negative-control", choices=["stdout", "exit"])
    args = parser.parse_args()
    cli = args.compiler.resolve(strict=True)
    compilers = {name: shutil.which(name) for name in ("gcc", "clang")}
    if not all(compilers.values()):
        raise RuntimeError("both GCC and Clang are required")
    logs = ROOT / "target/test-logs/extern-scalar-references"
    logs.mkdir(parents=True, exist_ok=True)
    folder = Path(tempfile.mkdtemp(prefix="effects-", dir=logs))
    print(folder, flush=True)
    source, harness, cases = (HERE / name for name in ("effects.cyt", "effects.c", "effects.json"))
    inputs = [cli, Path(__file__), source, harness, cases,
              ROOT / "tests/result_errdefer/run_integration.py",
              ROOT / "tests/e2e/c23_reserved_name_probe.h"]
    save(folder / "inputs.json", {str(path): digest(path) for path in inputs})
    count = runtime_suite(args, folder, cli, compilers, source, harness, cases, standard="c99")
    print(f"{count} executions passed")


if __name__ == "__main__":
    main()
