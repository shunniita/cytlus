"""Generic-slice fixed-start comparison. References are never written by this command.

python3 tests/generic_slices/compat.py COMPILER --through 1.2 --scratch NEW_DIRECTORY
python3 tests/generic_slices/compat.py --self-test --scratch NEW_DIRECTORY
Run separately on Windows and WSL. Stages 2.2 and 3.1 activate only the listed transitions.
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
STAGES = ("1.2", "2.2", "3.1")
# Several files are named compat.py, so load by location.
spec = importlib.util.spec_from_file_location("owned_array_compat", ROOT / "tests/owned_array/compat.py")
array = importlib.util.module_from_spec(spec)
spec.loader.exec_module(array)
string, allocator = array.string, array.allocator
# The reused stage lookups read this module-level tuple.
string.STAGES = STAGES


def read_fixed():
    raw = (HERE / "start.json.gz").read_bytes()
    digest = (HERE / "start.sha256").read_text("ascii").strip()
    if hashlib.sha256(raw).hexdigest() != digest:
        raise ValueError("generic-slice start SHA256 differs")
    inventory = json.loads(gzip.decompress(raw))
    _, groups, wanted, _ = array.read_fixed()
    groups["slices"] = inventory
    wanted["slices"] = {key: allocator.decode(value) for key, value in inventory["observations"].items()}
    for group, values in inventory["overrides"].items():
        wanted[group].update({key: allocator.decode(value) for key, value in values.items()})
    return inventory, groups, wanted, digest


def split(inventory):
    """The reused comparison only knows accepted transitions; changed diagnostics become exact records."""
    rows = inventory["transitions"]
    accepted = {"transitions": [row for row in rows if row["oracle"] != "diagnostic"]}
    return accepted, {"transitions": [row for row in rows if row["oracle"] == "diagnostic"]}


def with_diagnostics(wanted, rows):
    changed = {group: dict(records) for group, records in wanted.items()}
    for qualified, row in rows.items():
        group, key = qualified.split(":", 1)
        changed[group][key] = {**wanted[group][key], "stderr": bytes.fromhex(row["stderr"])}
    return changed


def check_headers(results, rows):
    """An exported input also emits a header, which the reused comparison does not expect: match it here in full."""
    checked = {group: dict(records) for group, records in results.items()}
    problems = []
    for qualified, row in rows.items():
        group, key = qualified.split(":", 1)
        record = checked[group].get(key)
        if "header" not in row or record is None:
            continue
        if record["header"] != bytes.fromhex(row["header"]):
            problems.append(f"{qualified}: header differs")
        checked[group][key] = {**record, "header": None}
    return checked, problems


def header_controls(inventory):
    controls = 0
    for row in (row for row in inventory["transitions"] if "header" in row):
        group, key = row["key"].split(":", 1)
        header = bytes.fromhex(row["header"])
        good = {"exit": 0, "stdout": b"C", "stderr": b"", "header": header}
        assert header and not check_headers({group: {key: good}}, {row["key"]: row})[1]
        for bad in (None, b"", bytes([header[0] ^ 1]) + header[1:]):
            assert check_headers({group: {key: {**good, "header": bad}}}, {row["key"]: row})[1]
            controls += 1
    return controls


def diagnostic_controls(inventory, wanted):
    controls = 0
    for row in inventory["transitions"]:
        qualified = row["key"]
        group, key = qualified.split(":", 1)
        before = STAGES[STAGES.index(row["stage"]) - 1]
        assert qualified not in string.active_transitions(inventory, before)
        active = {qualified: string.active_transitions(inventory, row["stage"])[qualified]}
        expected = with_diagnostics(wanted, active)
        record, start = expected[group][key], wanted[group][key]
        only = {group: {key: record}}
        assert not string.compare(only, only, {})
        # The start record belongs to earlier stages and the changed record to this one only.
        assert string.compare({group: {key: start}}, only, {}) and string.compare(only, {group: {key: start}}, {})
        for bad in string.record_mutations(record):
            assert string.compare(only, {group: {key: bad}}, {}), qualified
            controls += 1
        controls += 3
    return controls


def self_test(inventory, wanted, scratch, cc):
    accepted, diagnostics = split(inventory)
    controls = string.self_test(accepted, wanted, scratch, cc)
    controls += diagnostic_controls(diagnostics, wanted) + header_controls(accepted)
    print(f"self-test with changed diagnostics and headers PASS: {controls} negative controls")
    return controls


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
        controls = self_test(inventory, wanted, args.scratch, args.cc)
        (args.scratch / "self-test.json").write_text(json.dumps({"negative_controls": controls, "sha256": digest}), "utf-8")
        return 0
    compiler = args.compiler.resolve()
    results = array.measure(compiler, groups, args.scratch, args.jobs)
    accepted, diagnostics = split(inventory)
    active = string.active_transitions(accepted, args.through)
    expected = with_diagnostics(wanted, string.active_transitions(diagnostics, args.through))
    results, failures = check_headers(results, active)
    failures += string.compare(expected, results, active)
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
