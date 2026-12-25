"""Strict v0.3 index comparison against the owned-string 6.3 observations.

The pinned pre-change files are read-only external evidence. No capture/update mode.
Run on each OS, reusing the historical corpus and compiler runner unchanged.
"""
import argparse
import hashlib
import importlib.util
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BEFORE_REVISION = "b1d721e8fefbae78195165200935401c54b7f73f"
GROUPS = {
    "frozen": (2382, "1ee43e8d1e3abc96039b1e8374d4a4bba6f5c1ed5f2982c8ae37175b17a969cc"),
    "allocator": (11208, "cf9dbd46585139b5d043b8c497afda9f7e27142187a991a6b118caa3e7ff2d99"),
    "owned": (988, "cdfa03a940f79a721eccc86ae59e873bf4a785401eee9562819301221303642d"),
}
INPUTS = {
    "tests/c_internal_linkage/compat/after.json.gz": "b79831b797c478938c3eb132f3c8f286a4cf254e778cbde21176df1cdfdc6981",
    "tests/allocator/compat/start.json.gz": "735a040ac39f6c3d7c3705922dfe0b5a33e5a329cb562b23944bc1058ec1b4f3",
    "tests/owned_string/start.json.gz": "8bfd95b19b38120a52f2eb8be21d044e6c9b58dcdc81c29973612ac97f004160",
}
TARGET = "embedded/b8737da87c674c93/main.cyt"
CHANGED = tuple(TARGET + "|" + profile for profile in ("hosted", "freestanding"))
FIELDS = {"exit", "stdout", "stderr", "header"}
# From the approved diagnostic contract and the fixed source, not measured output.
DIAGNOSTIC = (
    "error: string index `-1` cannot be negative\n"
    " --> embedded/b8737da87c674c93/main.cyt:5:33\n"
    "  |\n"
    "5 |         if mode == 1 { return t[-1]; }\n"
    "  |                                 ^^\n\n"
).encode("utf-8")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def check_digest(raw, digest, label):
    require(hashlib.sha256(raw).hexdigest() == digest, f"{label}: SHA256 differs")


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, f"duplicate JSON key: {key}")
        result[key] = value
    return result


def decode(record):
    require(isinstance(record, dict) and record.keys() == FIELDS, "record fields differ")
    require(type(record["exit"]) is int, "exit must be an integer")
    result = {"exit": record["exit"]}
    for field in ("stdout", "stderr", "header"):
        value = record[field]
        if field == "header" and value is None:
            result[field] = None
            continue
        require(isinstance(value, str), f"{field} must be hex bytes")
        require(len(value) % 2 == 0 and all(c in "0123456789abcdef" for c in value),
                f"{field} must be canonical hex bytes")
        result[field] = bytes.fromhex(value)
    return result


def load_observations(directory, pinned=False):
    files = {path.name for path in directory.glob("*.observations.json")}
    require(files == {group + ".observations.json" for group in GROUPS},
            "observation groups missing or added")
    groups = {}
    for group, (count, digest) in GROUPS.items():
        raw = (directory / (group + ".observations.json")).read_bytes()
        if pinned:
            check_digest(raw, digest, group)
        rows = json.loads(raw, object_pairs_hook=unique_object)
        require(isinstance(rows, dict), f"{group}: observations must be an object")
        if pinned:
            require(len(rows) == count, f"{group}: observation count differs")
        groups[group] = {key: decode(record) for key, record in rows.items()}
    return groups


def load_before(directory):
    for name, digest in INPUTS.items():
        check_digest((ROOT / name).read_bytes(), digest, name)
    before = load_observations(directory, pinned=True)
    for key in CHANGED:
        record = before["allocator"].get(key)
        require(record is not None and record["exit"] == 0 and record["stdout"]
                and record["stderr"] == b"" and record["header"] is not None,
                f"{key}: pre-change acceptance differs")
    return before


def post_change(before):
    wanted = {group: dict(records) for group, records in before.items()}
    for key in CHANGED:
        wanted["allocator"][key] = {"exit": 1, "stdout": b"", "stderr": DIAGNOSTIC, "header": None}
    return wanted


def record_differences(wanted, actual):
    if actual is None:
        return ["missing observation"]
    if not isinstance(actual, dict) or actual.keys() != FIELDS:
        return ["record fields differ"]
    return [field + " differs" for field in sorted(FIELDS)
            if type(wanted[field]) is not type(actual[field]) or wanted[field] != actual[field]]


def compare(before, actual):
    wanted = post_change(before)
    errors = ["unexpected group " + group for group in sorted(actual.keys() - wanted.keys())]
    for group, records in wanted.items():
        if group not in actual:
            errors.append("missing group " + group)
            continue
        observed = actual[group]
        errors.extend(f"{group}:{key}: unexpected observation" for key in sorted(observed.keys() - records.keys()))
        for key, record in records.items():
            differences = record_differences(record, observed.get(key))
            if differences:
                errors.append(f"{group}:{key}: {', '.join(differences)}")
    return errors


def mutations(record):
    yield None
    yield {**record, "exit": record["exit"] + 1}
    yield {**record, "exit": bool(record["exit"])}
    for field in ("stdout", "stderr", "header"):
        value = record[field]
        yield {**record, field: None if value is not None else b""}
        if value is not None:
            changed = bytes([value[0] ^ 1]) + value[1:] if value else b"X"
            yield {**record, field: changed}


def self_test(before):
    wanted = post_change(before)
    require(not compare(before, wanted), "correct post-change records rejected")
    old_errors = compare(before, before)
    require(len(old_errors) == 2 and all(any(key in error for error in old_errors) for key in CHANGED),
            "unchanged old output was not rejected at exactly both targets")
    controls = 1
    for group, records in wanted.items():
        for key, record in records.items():
            for bad in mutations(record):
                require(record_differences(record, bad), f"{group}:{key}: mutation accepted")
                controls += 1
        first = next(iter(records))
        for changed in ({k: v for k, v in records.items() if k != first},
                        {**records, "extra|hosted": records[first]}):
            require(compare(before, {**wanted, group: changed}), "observation missing/added accepted")
            controls += 1
        require(compare(before, {g: v for g, v in wanted.items() if g != group}), "missing group accepted")
        controls += 1
        other = next(key for key in records if group != "allocator" or key not in CHANGED)
        for bad in mutations(records[other]):
            errors = compare(before, {**wanted, group: {**records, other: bad}})
            require(len(errors) == 1 and f"{group}:{other}:" in errors[0],
                    "non-target corruption not isolated by full comparison")
            controls += 1
    require(compare(before, {**wanted, "extra": {}}), "extra group accepted")
    controls += 1
    for key in CHANGED:
        # Exercise the complete comparator separately for both profiles, all fields and old C/header.
        for bad in (*mutations(wanted["allocator"][key]), before["allocator"][key]):
            changed = {**wanted, "allocator": {**wanted["allocator"], key: bad}}
            errors = compare(before, changed)
            require(len(errors) == 1 and key in errors[0], f"{key}: individual corruption not isolated")
            controls += 1
    print(f"self-test PASS: 14578 records; 2 required transitions; {controls} negative controls")
    return controls


def execute(compiler, scratch, jobs):
    spec = importlib.util.spec_from_file_location("owned_index_runner", ROOT / "tests/owned_string/compat.py")
    runner = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(runner)
    _, groups, _, _ = runner.read_fixed()
    results = {}
    for group, corpus in groups.items():
        results[group] = runner.allocator.execute(compiler, corpus, scratch / group, jobs)
        encoded = {key: runner.allocator.encode(record) for key, record in results[group].items()}
        (scratch / (group + ".observations.json")).write_text(json.dumps(encoded, sort_keys=True), "utf-8")
        print(f"{group}: {len(results[group])} observations", flush=True)
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--compiler", type=Path)
    source.add_argument("--observations", type=Path)
    source.add_argument("--self-test", action="store_true")
    parser.add_argument("--before", type=Path, required=True)
    parser.add_argument("--scratch", type=Path, required=True)
    parser.add_argument("--jobs", type=int, default=8)
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("jobs must be positive")
    args.scratch.mkdir(parents=True, exist_ok=False)
    summary = {"before_revision": BEFORE_REVISION, "before_sha256": {g: row[1] for g, row in GROUPS.items()},
               "input_sha256": INPUTS, "failures": []}
    try:
        require(__debug__, "optimized Python disables historical runner assertions; use Python without -O")
        before = load_before(args.before)
        if args.self_test:
            summary["negative_controls"] = self_test(before)
        else:
            if args.compiler:
                compiler = args.compiler.resolve()
                summary["compiler_sha256"] = hashlib.sha256(compiler.read_bytes()).hexdigest()
                observed = execute(compiler, args.scratch, args.jobs)
            else:
                observed = load_observations(args.observations)
            summary["observations"] = {group: len(records) for group, records in observed.items()}
            summary["failures"] = compare(before, observed)
    except (OSError, ValueError, KeyError, TypeError) as error:
        summary["failures"] = [str(error)]
    (args.scratch / "summary.json").write_text(json.dumps(summary, indent=2), "utf-8")
    for error in summary["failures"][:40]:
        print("FAIL " + error)
    print(f"{len(summary['failures'])} failures; strict post-change comparison")
    return bool(summary["failures"])


if __name__ == "__main__":
    sys.exit(main())
