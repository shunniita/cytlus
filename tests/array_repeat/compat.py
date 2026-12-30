"""Fixed-start comparison for repeat literals. References are never written by this command.

python3 tests/array_repeat/compat.py COMPILER --scratch NEW_DIRECTORY
python3 tests/array_repeat/compat.py --self-test --scratch NEW_DIRECTORY
No existing input uses the new syntax, so every observation must stay identical. Run separately on Windows and WSL.
"""
import argparse
import gzip
import hashlib
import importlib.util
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
HERE = Path(__file__).resolve().parent
# Several files are named compat.py, so load by location.
spec = importlib.util.spec_from_file_location("generic_slices_compat", ROOT / "tests/generic_slices/compat.py")
slices = importlib.util.module_from_spec(spec)
spec.loader.exec_module(slices)
string, allocator = slices.string, slices.allocator


def read_fixed():
    raw = (HERE / "start.json.gz").read_bytes()
    digest = (HERE / "start.sha256").read_text("ascii").strip()
    if hashlib.sha256(raw).hexdigest() != digest:
        raise ValueError("repeat-literal start SHA256 differs")
    inventory = json.loads(gzip.decompress(raw))
    _, groups, wanted, _ = slices.read_fixed()
    groups["repeat"] = inventory
    wanted["repeat"] = {key: allocator.decode(value) for key, value in inventory["observations"].items()}
    for group, values in inventory["overrides"].items():
        wanted[group].update({key: allocator.decode(value) for key, value in values.items()})
    return inventory, groups, wanted, digest


def missing_sources(groups, wanted, paths):
    """Every .cyt tracked at the start must be compared in both profiles, by path or by identical content."""
    compared = {}
    for group, corpus in groups.items():
        for key in wanted[group]:
            path, profile = key.rsplit("|", 1)
            compared.setdefault(corpus["files"][path], set()).add(profile)
    return [path for path, text in paths.items() if compared.get(text) != set(allocator.PROFILES)]


def tracked_at_start(commit):
    # core.quotepath would escape non-ASCII names.
    names = subprocess.run(["git", "-c", "core.quotepath=off", "ls-tree", "-r", "--name-only", commit], cwd=ROOT, check=True, capture_output=True)
    names = [name for name in names.stdout.decode("utf-8").splitlines() if name.endswith(".cyt")]
    return {name: (ROOT / name).read_bytes().decode("utf-8").replace("\r\n", "\n") for name in names if (ROOT / name).is_file()}


def self_test(groups, wanted, commit):
    paths = tracked_at_start(commit)
    assert paths and not missing_sources(groups, wanted, paths), missing_sources(groups, wanted, paths)
    assert missing_sources(groups, wanted, {**paths, "new.cyt": "fn new_input() {}\n"}) == ["new.cyt"]
    controls = 1
    assert not string.compare(wanted, wanted, {})
    for group, records in wanted.items():
        for key in list(records)[:: max(1, len(records) // 40)]:
            only = {group: {key: records[key]}}
            for bad in string.record_mutations(records[key]):
                assert string.compare(only, {group: {key: bad}}, {}), key
                controls += 1
        assert string.compare(wanted, {**wanted, group: dict(list(records.items())[1:])}, {})
        assert string.compare(wanted, {**wanted, group: {**records, "extra|hosted": next(iter(records.values()))}}, {})
        controls += 2
    print(f"self-test PASS: {len(paths)} tracked sources covered; {controls} negative controls")
    return controls


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("compiler", nargs="?", type=Path)
    parser.add_argument("--scratch", type=Path, required=True)
    parser.add_argument("--jobs", type=int, default=8)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("jobs must be positive")
    if args.compiler is None and not args.self_test:
        parser.error("compiler is required")
    args.scratch.mkdir(parents=True, exist_ok=False)
    inventory, groups, wanted, digest = read_fixed()
    if args.self_test:
        self_test(groups, wanted, inventory["compiler_commit"])
        return 0
    compiler = args.compiler.resolve()
    results = slices.array.measure(compiler, groups, args.scratch, args.jobs)
    failures = string.compare(wanted, results, {})
    summary = {"observations": {g: len(v) for g, v in results.items()}, "failures": failures, "inventory_sha256": digest,
               "compiler_sha256": hashlib.sha256(compiler.read_bytes()).hexdigest()}
    (args.scratch / "summary.json").write_text(json.dumps(summary, ensure_ascii=True, indent=2), "utf-8")
    for failure in failures[:40]:
        print(f"FAIL {failure}")
    print(f"{sum(map(len, results.values()))} observations; {len(failures)} failures")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
