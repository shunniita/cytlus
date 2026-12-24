"""Owned-string fixed-start comparison. References are never written by this command.

python3 tests/owned_string/compat.py COMPILER --through 1.2 --scratch NEW_DIRECTORY
python3 tests/owned_string/compat.py --self-test --scratch NEW_DIRECTORY
Run separately on Windows and WSL. Stages 2.1 and 6.2 activate only listed transitions.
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
STAGES = ("1.2", "2.1", "6.2")
spec = importlib.util.spec_from_file_location("allocator_compat", ROOT / "tests/allocator/compat.py")
allocator = importlib.util.module_from_spec(spec)
spec.loader.exec_module(allocator)
frozen = allocator.frozen


def read_fixed():
    raw = (HERE / "start.json.gz").read_bytes()
    digest = (HERE / "start.sha256").read_text("ascii").strip()
    if hashlib.sha256(raw).hexdigest() != digest:
        raise ValueError("owned-string start SHA256 differs")
    if hashlib.sha256(frozen.INVENTORY.read_bytes()).hexdigest() != frozen.DIGEST:
        raise ValueError("historical inventory SHA256 differs")
    inventory = json.loads(gzip.decompress(raw))
    old = allocator.linkage.load_inventory(path=frozen.INVENTORY)
    supplement = allocator.load_supplement()
    groups = {"frozen": old, "allocator": supplement, "owned": inventory}
    wanted = {"frozen": {key: frozen.byte_record(frozen.expected(old, key))
                          for key in old["observations"]},
              "allocator": {key: allocator.decode(value) for key, value in supplement["observations"].items()},
              "owned": {key: allocator.decode(value) for key, value in inventory["observations"].items()}}
    for group, values in inventory["overrides"].items():
        wanted[group].update({key: allocator.decode(value) for key, value in values.items()})
    return inventory, groups, wanted, digest


def active_transitions(inventory, through):
    return {row["key"]: row for row in inventory["transitions"]
            if STAGES.index(row["stage"]) <= STAGES.index(through)}


def accepted(record):
    if record is None:
        return ["missing observation"]
    errors = []
    if record.get("exit") != 0 or record.get("stderr") != b"" or not record.get("stdout"):
        errors.append("transition must succeed with C output and no diagnostics")
    if record.get("header") is not None:
        errors.append("transition unexpectedly emitted a header")
    return errors


def compare(wanted, results, transitions):
    problems = [f"unexpected group {group}" for group in results.keys() - wanted.keys()]
    for group, records in wanted.items():
        actual = results.get(group, {})
        problems += [f"{group}:{key}: unexpected observation" for key in actual.keys() - records.keys()]
        for key, record in records.items():
            qualified = f"{group}:{key}"
            errors = accepted(actual.get(key)) if qualified in transitions else frozen.differences(record, actual.get(key))
            problems += [f"{qualified}: {error}" for error in errors]
    return problems


def execute_oracle(key, record, row, wanted, scratch, cc):
    """Independent source assertions determine exit/stdout; generated C never supplies expectations."""
    if accepted(record):
        return [f"{key}: cannot execute rejected transition"]
    if row["oracle"] == "equivalent":
        group, target = row["equivalent"].split(":", 1)
        return [f"{key}: {error}" for error in frozen.differences(wanted[group][target], record)]
    stem = hashlib.sha256(key.encode()).hexdigest()[:20]
    directory = scratch / stem
    directory.mkdir(parents=True)
    source = directory / "program.c"
    executable = directory / ("program.exe" if sys.platform == "win32" else "program")
    source.write_bytes(record["stdout"] + b"\n#include <stdlib.h>\nvoid cytlus_trap_handler(void) { exit(99); }\n" + row.get("driver", "").encode("utf-8"))
    build = subprocess.run([cc, "-std=c11", str(source), "-o", str(executable)], capture_output=True, timeout=120)
    (directory / "build.stdout").write_bytes(build.stdout)
    (directory / "build.stderr").write_bytes(build.stderr)
    outcome = {"build_exit": build.returncode}
    if build.returncode == 0:
        child = subprocess.run([str(executable)], capture_output=True, timeout=30)
        outcome.update(allocator.encode({"exit": child.returncode, "stdout": child.stdout, "stderr": child.stderr}))
        errors = [] if (child.returncode, child.stdout, child.stderr) == (0, b"", b"") else [f"{key}: independent runtime oracle failed"]
    else:
        errors = [f"{key}: C build failed ({build.returncode})"]
    (directory / "result.json").write_text(json.dumps(outcome, indent=2), "utf-8")
    return errors


def record_mutations(record):
    yield None
    yield {**record, "exit": record["exit"] + 1}
    for field in ("stdout", "stderr", "header"):
        value = record[field]
        yield {**record, field: None if value is not None else b""}
        if value is not None:
            changed = bytes([value[0] ^ 1]) + value[1:] if value else b"X"
            yield {**record, field: changed}


def corpus_controls(wanted):
    controls = 0
    for group, records in wanted.items():
        for key, record in records.items():
            for got in record_mutations(record):
                assert frozen.differences(record, got), (group, key)
                controls += 1
        first = next(iter(records))
        assert compare(wanted, {**wanted, group: {k: v for k, v in records.items() if k != first}}, {})
        assert compare(wanted, {**wanted, group: {**records, "extra|hosted": records[first]}}, {})
        controls += 2
    assert compare(wanted, {**wanted, "extra": {}}, {})
    return controls + 1


def stage_controls(inventory, wanted):
    controls = 0
    for row in inventory["transitions"]:
        group, key = row["key"].split(":", 1)
        record = {"exit": 0, "stdout": b"int main(void) { return 0; }", "stderr": b"", "header": None}
        changed = {**wanted, group: {**wanted[group], key: record}}
        before = STAGES[STAGES.index(row["stage"]) - 1]
        inactive = active_transitions(inventory, before)
        assert row["key"] not in inactive
        errors = compare(wanted, changed, {})
        assert errors and all(error.startswith(row["key"] + ":") for error in errors), row
        active = active_transitions(inventory, row["stage"])
        current = {row["key"]: active[row["key"]]}
        assert not compare(wanted, changed, current), row
        for bad in (None, {**record, "exit": 1}, {**record, "stderr": b"X"}, {**record, "stdout": b""}, {**record, "header": b""}):
            assert compare(wanted, {**wanted, group: {**wanted[group], key: bad}}, current)
        # An enabled transition does not relax another input in its own group.
        other = next(item for item in wanted[group] if item != key)
        corrupt = {**changed, group: {**changed[group], other: {**wanted[group][other], "exit": 99}}}
        errors = compare(wanted, corrupt, current)
        assert errors and all(error.startswith(f"{group}:{other}:") for error in errors), row
        controls += 8
    return controls


def runtime_controls(wanted, scratch, cc):
    good = {"exit": 0, "stdout": b"int main(void) { return 0; }", "stderr": b"", "header": None}
    assert not execute_oracle("control-good", good, {"oracle": "run"}, wanted, scratch / "oracle-controls", cc)
    for label, body in (("bad-exit", b"int main(void) { return 7; }"), ("bad-output", b'#include <stdio.h>\nint main(void) { puts("unexpected"); return 0; }')):
        assert execute_oracle(label, {**good, "stdout": body}, {"oracle": "run"}, wanted, scratch / "oracle-controls", cc)
    return 2


def self_test(inventory, wanted, scratch, cc):
    assert not compare(wanted, wanted, {})
    controls = corpus_controls(wanted) + stage_controls(inventory, wanted) + runtime_controls(wanted, scratch, cc)
    print(f"self-test PASS: {sum(map(len, wanted.values()))} records; {controls} negative controls")
    return controls


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("compiler", nargs="?", type=Path)
    parser.add_argument("--scratch", type=Path, required=True)
    parser.add_argument("--through", choices=STAGES, default="1.2")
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
    results = {}
    for group, corpus in groups.items():
        results[group] = allocator.execute(compiler, corpus, args.scratch / group, args.jobs)
        encoded = {key: allocator.encode(value) for key, value in results[group].items()}
        (args.scratch / f"{group}.observations.json").write_text(json.dumps(encoded, sort_keys=True), "utf-8")
        print(f"{group}: {len(results[group])} observations", flush=True)
    active = active_transitions(inventory, args.through)
    failures = compare(wanted, results, active)
    for key, row in active.items():
        group, path = key.split(":", 1)
        failures += execute_oracle(key, results[group].get(path), row, wanted, args.scratch / "oracles", args.cc)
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
