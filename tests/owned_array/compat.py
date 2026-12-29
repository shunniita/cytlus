"""Owned-array fixed-start comparison. References are never written by this command.

python3 tests/owned_array/compat.py COMPILER --through 1.2 --scratch NEW_DIRECTORY
python3 tests/owned_array/compat.py --self-test --scratch NEW_DIRECTORY
Run separately on Windows and WSL. Stage 7.2 activates only the listed transitions.
"""
import argparse
import gzip
import hashlib
import importlib.util
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
HERE = Path(__file__).resolve().parent
STAGES = ("1.2", "7.2")
# Several files are named compat.py, so load by location.
spec = importlib.util.spec_from_file_location("owned_string_compat", ROOT / "tests/owned_string/compat.py")
string = importlib.util.module_from_spec(spec)
spec.loader.exec_module(string)
# The reused stage lookups read this module-level tuple.
string.STAGES = STAGES
allocator = string.allocator


def read_fixed():
    raw = (HERE / "start.json.gz").read_bytes()
    digest = (HERE / "start.sha256").read_text("ascii").strip()
    if hashlib.sha256(raw).hexdigest() != digest:
        raise ValueError("owned-array start SHA256 differs")
    inventory = json.loads(gzip.decompress(raw))
    _, groups, wanted, _ = string.read_fixed()
    groups["array"] = inventory
    wanted["array"] = {key: allocator.decode(value) for key, value in inventory["observations"].items()}
    for group, values in inventory["overrides"].items():
        wanted[group].update({key: allocator.decode(value) for key, value in values.items()})
    return inventory, groups, wanted, digest


def measure(compiler, groups, scratch, jobs):
    results = {}
    for group, corpus in groups.items():
        results[group] = allocator.execute(compiler, corpus, scratch / group, jobs)
        encoded = {key: allocator.encode(value) for key, value in results[group].items()}
        (scratch / f"{group}.observations.json").write_text(json.dumps(encoded, sort_keys=True), "utf-8")
        print(f"{group}: {len(results[group])} observations", flush=True)
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("compiler", nargs="?", type=Path)
    parser.add_argument("--scratch", type=Path, required=True)
    parser.add_argument("--through", choices=STAGES, default=STAGES[0])
    parser.add_argument("--jobs", type=int, default=8)
    parser.add_argument("--cc", default="gcc")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("jobs must be positive")
    if args.compiler is None and not args.self_test:
        parser.error("compiler is required")
    args.scratch.mkdir(parents=True, exist_ok=False)
    inventory, groups, wanted, digest = read_fixed()
    if args.self_test:
        controls = string.self_test(inventory, wanted, args.scratch, args.cc)
        (args.scratch / "self-test.json").write_text(json.dumps({"negative_controls": controls, "sha256": digest}), "utf-8")
        return 0
    compiler = args.compiler.resolve()
    results = measure(compiler, groups, args.scratch, args.jobs)
    active = string.active_transitions(inventory, args.through)
    failures = string.compare(wanted, results, active)
    for key, row in active.items():
        group, path = key.split(":", 1)
        failures += string.execute_oracle(key, results[group].get(path), row, wanted, args.scratch / "oracles", args.cc)
    summary = {"through": args.through, "observations": {g: len(v) for g, v in results.items()},
               "failures": failures, "inventory_sha256": digest,
               "compiler_sha256": hashlib.sha256(compiler.read_bytes()).hexdigest()}
    (args.scratch / "summary.json").write_text(json.dumps(summary, ensure_ascii=True, indent=2), "utf-8")
    for failure in failures[:40]:
        print(f"FAIL {failure}")
    print(f"{sum(map(len, results.values()))} observations; {len(failures)} failures; through {args.through}")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
