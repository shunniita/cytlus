"""Compare CLI propagation with fixed match oracles and cleanup boundaries."""

import argparse
from datetime import datetime, timezone
from pathlib import Path
import shutil
import subprocess
import sys
from types import SimpleNamespace

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[3]
HERE = Path(__file__).resolve().parent
REFERENCE = ROOT / ".kiro/specs/postfix-propagation/verification"
HARNESS = ROOT / "tests/postfix_propagation/task5_1/harness.c"
sys.path.insert(0, str(ROOT / "tests/result_errdefer"))
from run_integration import digest, run, runtime_suite, save


def verify(args, folder):
    compiler = args.compiler.resolve(strict=True)
    compilers = {name: shutil.which(name) for name in ("gcc", "clang")}
    if not all(compilers.values()):
        raise RuntimeError("both GCC and Clang are required")
    option = HERE.parent / "option"
    paths = [*HERE.glob("*.*"), option / "flow.cyt", option / "cases.json", HARNESS, REFERENCE / "explicit-result.cyt",
             REFERENCE / "explicit-result-cases.json",
             ROOT / "tests/result_errdefer/run_integration.py",
             ROOT / "tests/e2e/c23_reserved_name_probe.h"]
    hashes = {str(path.relative_to(ROOT)): digest(path) for path in paths if path.is_file()}
    compiler_hash = digest(compiler)
    save(folder / "inputs.json", {
        "compiler": str(compiler), "compiler_sha256": compiler_hash,
        "inputs_sha256": hashes, "python": sys.version,
        "head": run(["git", "rev-parse", "HEAD"], folder, "head").stdout.decode().strip(),
    })
    for name, cc in compilers.items():
        run([cc, "--version"], folder, name + "-version")
    sources = [("match-reference", REFERENCE / "explicit-result.cyt",
                REFERENCE / "explicit-result-cases.json"),
               ("postfix-reference", HERE / "reference.cyt",
                REFERENCE / "explicit-result-cases.json"),
               ("boundaries", HERE / "boundaries.cyt", HERE / "cases.json"),
               ("option", option / "flow.cyt", option / "cases.json")]
    if args.negative_control:
        mutated = folder / "mutated.cyt"
        text = (HERE / "boundaries.cyt").read_text(encoding="utf-8")
        old, new = {
            "cleanup": ("errdefer record(109);", "defer record(109);"),
            "write": ("rows[index()]=read(1,mode)?;", "rows[0]=88; rows[index()]=read(1,mode)?;"),
        }[args.negative_control]
        if text.count(old) != 1:
            raise RuntimeError("negative-control mutation site is not unique")
        mutated.write_text(text.replace(old, new), encoding="utf-8")
        save(folder / "mutation.json", {"kind": args.negative_control, "before": old,
                                       "after": new, "source_sha256": digest(mutated)})
        sources = [("mutated-boundaries", mutated, HERE / "cases.json")]
    counts = {}
    for name, source, cases in sources:
        counts[name] = runtime_suite(SimpleNamespace(negative_control=None), folder / name,
                                     compiler, compilers, source, HARNESS, cases)
    if digest(compiler) != compiler_hash or any(
            digest(ROOT / path) != expected for path, expected in hashes.items()):
        raise RuntimeError("inputs changed during the run")
    save(folder / "counts.json", counts)
    return sum(counts.values())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("--negative-control", choices=("cleanup", "write"))
    args = parser.parse_args()
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    folder = ROOT / "target/test-logs/postfix-propagation/task6-1" / stamp
    folder.mkdir(parents=True)
    try:
        count = verify(args, folder)
    except (OSError, ValueError, RuntimeError, subprocess.TimeoutExpired) as error:
        save(folder / "summary.json", {"passed": False, "error": str(error)})
        print(f"FAIL: {error}; logs={folder}")
        return 1
    save(folder / "summary.json", {"passed": True, "observations": count})
    print(f"PASS: {count} CLI observations; logs={folder}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
