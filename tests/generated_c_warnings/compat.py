"""Fixed-start comparison for generated C without compiler warnings. References are never written by this command.

python3 tests/generated_c_warnings/compat.py COMPILER --through 2.1 --scratch NEW_DIRECTORY
python3 tests/generated_c_warnings/compat.py --self-test --scratch NEW_DIRECTORY
Later stages apply two rules to the start outputs; every other byte stays fixed. Run separately on Windows and WSL.
"""
import argparse
import gzip
import hashlib
import importlib.util
import itertools
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
HERE = Path(__file__).resolve().parent
STAGES = ("1", "2.1", "2.3")
# Several files are named compat.py, so load by location.
spec = importlib.util.spec_from_file_location("repr_c_slices_compat", ROOT / "tests/repr_c_slices/compat.py")
slices = importlib.util.module_from_spec(spec)
spec.loader.exec_module(slices)
repeat, string, allocator = slices.repeat, slices.string, slices.allocator
PROFILES = slices.PROFILES

# 2.1: a bound of a conversion check becomes a compound literal.
BOUND = re.compile(r"(?<=[<>] )\((u?intmax_t)\)\((\w+)\)")
LOW = r"\((?:0|(?:INT(?:8|16|32|64)|CHAR|SCHAR|SHRT|INT|LONG|LLONG)_MIN)\)"
HIGH = r"\((?:U?INT(?:8|16|32|64)|CHAR|[SU]CHAR|U?SHRT|U?INT|U?LONG|U?LLONG|SIZE)_MAX\)"
VALUE = r"cytlus_value(?:_\d+)?(?:\.\w+)?"
UNSIGNED = rf"\(uintmax_t\){VALUE} > \(uintmax_t\){HIGH}"
SIGNED = rf"\(intmax_t\){VALUE} < \(intmax_t\){LOW} \|\| \({VALUE} > 0 && {UNSIGNED}\)"
CONDITION = rf"(?:{SIGNED}|{UNSIGNED}|\(CHAR_MIN < 0\) \? \({SIGNED}\) : \({UNSIGNED}\))"
CHECK = re.compile(rf"    if \({CONDITION}\) \{{ cytlus_trap(?:_\d+)?\(\); \}}")
# 2.3: these declarations of temporaries disappear. Every other observation keeps all of its declarations.
UNUSED = {
    "warnings:fixed/unused/main.cyt": ["    cytlus_array_i32_2 cytlus_temp2;"],
    "warnings:fixed/unused-and-cast/main.cyt": ["    cytlus_array_i32_2 cytlus_temp3;"],
    "warnings:fixed/unused-closure/main.cyt": ["    cytlus_array_i32_2 cytlus_closure_temp_0_0;"],
    "warnings:fixed/unused-generic/main.cyt": [
        "    cytlus_array_u8_2 cytlus_temp3;",
        "    cytlus_array_i64_2 cytlus_temp4;",
    ],
    "warnings:fixed/unused-value-if/main.cyt": ["    cytlus_array_i32_2 cytlus_temp2;"],
}


def read_fixed():
    raw = (HERE / "start.json.gz").read_bytes()
    digest = (HERE / "start.sha256").read_text("ascii").strip()
    if hashlib.sha256(raw).hexdigest() != digest:
        raise ValueError("generated-c-warnings start SHA256 differs")
    inventory = json.loads(gzip.decompress(raw))
    _, groups, wanted, _ = slices.read_fixed()
    wanted, accepted = slices.expected_at(slices.STAGES[-1], groups, wanted)
    overrides = {key: allocator.decode(value) for key, value in inventory["overrides"]["struct"].items()}
    # The previous comparison fixes only the declarations of these, so the start outputs fix them from here on.
    if overrides.keys() != accepted.keys():
        raise ValueError("the overrides are not the inputs accepted by the previous comparison")
    wanted["struct"] = {**wanted["struct"], **overrides}
    groups["warnings"] = inventory
    wanted["warnings"] = {key: allocator.decode(value) for key, value in inventory["observations"].items()}
    return inventory, groups, wanted, digest


def with_literal_bounds(code):
    lines = code.split("\n")
    for index, line in enumerate(lines):
        if BOUND.search(line):
            if not CHECK.fullmatch(line):
                raise ValueError(f"a bound outside a conversion check: {line}")
            lines[index] = BOUND.sub(r"(\1){ \2 }", line)
    return "\n".join(lines)


def without_declarations(code, declarations):
    lines = code.split("\n")
    for declaration in declarations:
        if lines.count(declaration) != 1:
            raise ValueError(f"not declared exactly once: {declaration}")
        lines.remove(declaration)
    return "\n".join(lines)


def expected_at(stage, wanted):
    changed = {}
    for group, records in wanted.items():
        changed[group] = {}
        for key, record in records.items():
            code = (record["stdout"] or b"").decode()
            if stage >= "2.1":
                code = with_literal_bounds(code)
            if stage >= "2.3":
                code = without_declarations(code, UNUSED.get(f"{group}:{key.rsplit('|', 1)[0]}", ()))
            changed[group][key] = {**record, "stdout": code.encode()} if record["stdout"] else record
    return changed


def rejects(action):
    try:
        action()
    except ValueError:
        return True
    return False


def check_rules():
    v = "cytlus_value"
    check = f"    if ((intmax_t){v} < (intmax_t)(INT8_MIN) || ({v} > 0 && (uintmax_t){v} > (uintmax_t)(INT8_MAX))) {{ cytlus_trap(); }}"
    literal = f"    if ((intmax_t){v} < (intmax_t){{ INT8_MIN }} || ({v} > 0 && (uintmax_t){v} > (uintmax_t){{ INT8_MAX }})) {{ cytlus_trap(); }}"
    assert with_literal_bounds(f"a\n{check}\n") == f"a\n{literal}\n"
    for other in (
        "    if (x > (uintmax_t)(y)) { foo(); }",
        f"    return {v} > (uintmax_t)(INT8_MAX);",
        check.replace("cytlus_trap", "foo"),
        check.replace("INT8_MAX", "limit"),
        check.replace(" || ", " && "),
        check.replace(f"{v} > 0", "other > 0"),
        check + " foo();",
    ):
        assert other != check and rejects(lambda: with_literal_bounds(other)), other
    assert without_declarations("a\nb\nc", ["b"]) == "a\nc"
    assert rejects(lambda: without_declarations("a\nc", ["b"])) and rejects(lambda: without_declarations("b\nb", ["b"]))


def self_test(inventory, groups, wanted):
    repeat.self_test(groups, wanted, inventory["compiler_commit"])
    check_rules()
    stages = {stage: expected_at(stage, wanted) for stage in STAGES}
    assert stages["1"] == wanted
    flat = {stage: {f"{g}:{k}": r for g, rows in groups_.items() for k, r in rows.items()} for stage, groups_ in stages.items()}
    moved = {}
    for stage, other in itertools.permutations(STAGES, 2):
        moved[stage, other] = {key for key in flat[stage] if flat[stage][key] != flat[other][key]}
        failed = {failure.split(": ", 1)[0] for failure in string.compare(stages[other], stages[stage], {})}
        assert failed == moved[stage, other] and failed, (stage, other)
    assert moved["2.1", "2.3"] == {f"{name}|{profile}" for name in UNUSED for profile in PROFILES}
    for key in moved["1", "2.3"]:
        before, after = flat["1"][key], flat["2.3"][key]
        assert before["exit"] == 0 and all(before[field] == after[field] for field in ("exit", "stderr", "header")), key
    controls = 0
    for group, key in [("struct", key) for key in inventory["overrides"]["struct"]] + [("warnings", key) for key in wanted["warnings"]]:
        record = stages["2.3"][group][key]
        late = [{**record, field: record[field] + b" "} for field in ("stdout", "header") if record[field]]
        for bad in (*string.record_mutations(record), *late):
            assert string.compare({group: {key: record}}, {group: {key: bad}}, {}), key
            controls += 1
    counts = {f"{a} to {b}": len(moved[a, b]) for a, b in (("1", "2.1"), ("2.1", "2.3"))}
    print(f"stage self-test PASS: changed observations {counts}; {controls} negative controls")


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
    # The compilers run in another working directory, so a relative path would be read from there.
    scratch = args.scratch.resolve()
    scratch.mkdir(parents=True, exist_ok=False)
    inventory, groups, wanted, digest = read_fixed()
    if args.self_test:
        self_test(inventory, groups, wanted)
        return 0
    compiler = args.compiler.resolve()
    results = repeat.slices.array.measure(compiler, groups, scratch, args.jobs)
    failures = string.compare(expected_at(args.through, wanted), results, {})
    summary = {"observations": {g: len(v) for g, v in results.items()}, "failures": failures, "through": args.through,
               "inventory_sha256": digest, "compiler_sha256": hashlib.sha256(compiler.read_bytes()).hexdigest()}
    (scratch / "summary.json").write_text(json.dumps(summary, ensure_ascii=True, indent=2), "utf-8")
    for failure in failures[:40]:
        print(f"FAIL {failure}")
    print(f"{sum(map(len, results.values()))} observations; {len(failures)} failures; through {args.through}")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
