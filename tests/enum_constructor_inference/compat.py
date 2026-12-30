"""Fixed-start comparison for omitted constructor type arguments. References are never written by this command.

python3 tests/enum_constructor_inference/compat.py COMPILER --through 1.2 --scratch NEW_DIRECTORY
python3 tests/enum_constructor_inference/compat.py --self-test --scratch NEW_DIRECTORY
Stage 2.2 replaces one message in the listed inputs; every other byte stays fixed. Run separately on Windows and WSL.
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
STAGES = ("1.2", "2.2")
# The program written with `Maybe::Some(1)` and no annotation is the only existing input that omits the arguments.
OLD = b"expected 1 type argument for `Maybe`, found 0"
NEW = b"cannot determine the type argument of `Maybe`; add a type annotation or write `Maybe::<...>::Some`"
CHANGED = {
    f"frozen:{path}|{profile}"
    for path in (
        "tests/char_type/compat/docs/blocks/GENERIC_TYPES/007.cyt",
        "tests/char_type/compat/docs/examples/generic_types/omitted/main.cyt",
        "tests/match_patterns/compat/docs/generic_types/omitted/main.cyt",
    )
    for profile in ("hosted", "freestanding")
}
# Several files are named compat.py, so load by location.
spec = importlib.util.spec_from_file_location("array_repeat_compat", ROOT / "tests/array_repeat/compat.py")
repeat = importlib.util.module_from_spec(spec)
spec.loader.exec_module(repeat)
string, allocator = repeat.string, repeat.allocator


def read_fixed():
    raw = (HERE / "start.json.gz").read_bytes()
    digest = (HERE / "start.sha256").read_text("ascii").strip()
    if hashlib.sha256(raw).hexdigest() != digest:
        raise ValueError("enum-constructor start SHA256 differs")
    inventory = json.loads(gzip.decompress(raw))
    _, groups, wanted, _ = repeat.read_fixed()
    groups["constructor"] = inventory
    wanted["constructor"] = {key: allocator.decode(value) for key, value in inventory["observations"].items()}
    return inventory, groups, wanted, digest


def expected_at(stage, wanted):
    if stage == "1.2":
        return wanted
    changed = {group: dict(records) for group, records in wanted.items()}
    for qualified in CHANGED:
        group, key = qualified.split(":", 1)
        record = wanted[group][key]
        if record["stderr"].count(OLD) != 1:
            raise ValueError(f"{qualified}: the start diagnostic is not the expected one")
        changed[group][key] = {**record, "stderr": record["stderr"].replace(OLD, NEW)}
    return changed


def self_test(inventory, groups, wanted):
    repeat.self_test(groups, wanted, inventory["compiler_commit"])
    after = expected_at("2.2", wanted)
    affected = {
        f"{group}:{key}"
        for group, records in wanted.items()
        for key, record in records.items()
        if OLD in record["stderr"]
    }
    assert affected == CHANGED, affected ^ CHANGED
    # Using a stage too early or too late fails for exactly the listed inputs.
    assert len(string.compare(wanted, after, {})) == len(string.compare(after, wanted, {})) == len(CHANGED)
    for qualified in CHANGED:
        group, key = qualified.split(":", 1)
        for bad in string.record_mutations(after[group][key]):
            assert string.compare({group: {key: after[group][key]}}, {group: {key: bad}}, {}), qualified
    print(f"stage self-test PASS: {len(CHANGED)} listed observations")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("compiler", nargs="?", type=Path)
    parser.add_argument("--through", choices=STAGES)
    parser.add_argument("--scratch", type=Path, required=True)
    parser.add_argument("--jobs", type=int, default=8)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("jobs must be positive")
    if not args.self_test and (args.compiler is None or args.through is None):
        parser.error("compiler and --through are required")
    args.scratch.mkdir(parents=True, exist_ok=False)
    inventory, groups, wanted, digest = read_fixed()
    if args.self_test:
        self_test(inventory, groups, wanted)
        return 0
    compiler = args.compiler.resolve()
    results = repeat.slices.array.measure(compiler, groups, args.scratch, args.jobs)
    failures = string.compare(expected_at(args.through, wanted), results, {})
    summary = {"observations": {g: len(v) for g, v in results.items()}, "failures": failures, "through": args.through,
               "inventory_sha256": digest, "compiler_sha256": hashlib.sha256(compiler.read_bytes()).hexdigest()}
    (args.scratch / "summary.json").write_text(json.dumps(summary, ensure_ascii=True, indent=2), "utf-8")
    for failure in failures[:40]:
        print(f"FAIL {failure}")
    print(f"{sum(map(len, results.values()))} observations; {len(failures)} failures; through {args.through}")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
