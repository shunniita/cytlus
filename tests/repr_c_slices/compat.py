"""Fixed-start comparison for slices of `#[repr(C)]` structs. References are never written by this command.

python3 tests/repr_c_slices/compat.py COMPILER --through 2.1 --scratch NEW_DIRECTORY
python3 tests/repr_c_slices/compat.py --self-test --scratch NEW_DIRECTORY
Stage 2.1 replaces the listed observations only; every other byte stays fixed. Run separately on Windows and WSL.
"""
import argparse
import gzip
import hashlib
import importlib.util
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
HERE = Path(__file__).resolve().parent
STAGES = ("1", "2.1")
# Several files are named compat.py, so load by location.
spec = importlib.util.spec_from_file_location("export_buffers_compat", ROOT / "tests/export_buffers/compat.py")
exports = importlib.util.module_from_spec(spec)
spec.loader.exec_module(exports)
repeat, string, allocator = exports.repeat, exports.string, exports.allocator
PROFILES = exports.PROFILES

OLD = "external C slice elements must be fixed-width integers or `c_char`"
NEW = "external C slice elements must be fixed-width integers, `c_char` or `#[repr(C)]` structs"
FIELD = "`#[repr(C)]` struct fields must be fixed-width integers, f32, f64, bool or `#[repr(C)]` structs"


def undeclared(kind):
    return f"struct `S` must be declared with `#[repr(C)]` to be used in {kind} function types"


# For each input, the diagnostics at the start and at 2.1 as (message, highlighted source).
# A string is the declaration that an accepted input must have: in the header of an export, in the C code otherwise.
CHANGED = {
    "list-external": ([(OLD, "&[f64]")], [(NEW, "&[f64]")]),
    "list-exported": ([(OLD, "&mut [(i32, bool)]")], [(NEW, "&mut [(i32, bool)]")]),
    "external": ([(OLD, "&[S]")], "extern void f(const S *xs, size_t n);"),
    "external-mutable": ([(OLD, "&mut [S]")], "extern void f(u32 n, S *xs);"),
    "exported": ([(OLD, "&[S]")], "void f(const S *xs, size_t n);"),
    "exported-mutable": ([(OLD, "&mut [S]")], "void f(S *xs, size_t n);"),
    "plain-external": ([(OLD, "&[S]")], [(undeclared("external"), "&[S]")]),
    "plain-exported": ([(OLD, "&mut [S]")], [(undeclared("exported"), "&mut [S]")]),
    "plain-generic-program": ([(OLD, "&[S]")], [(undeclared("external"), "&[S]")]),
    "generic-element": ([(OLD, "&[G<i32>]")], [(NEW, "&[G<i32>]")]),
    "invalid-field": ([(FIELD, "char"), (OLD, "&[S]")], [(FIELD, "char")]),
    "missing-length": (
        [(exports.needs_length("xs"), "&[S]"), (OLD, "&[S]")],
        [(exports.needs_length("xs"), "&[S]")],
    ),
}
# Move types are refused before the element type is checked, twice in programs with a generic struct.
UNCHANGED = {"move": 1, "move-generic-struct": 2, "move-generic-function": 1}


def read_fixed():
    raw = (HERE / "start.json.gz").read_bytes()
    digest = (HERE / "start.sha256").read_text("ascii").strip()
    if hashlib.sha256(raw).hexdigest() != digest:
        raise ValueError("struct-slices start SHA256 differs")
    inventory = json.loads(gzip.decompress(raw))
    _, groups, wanted, _ = exports.read_fixed()
    wanted, accepted = exports.expected_at(exports.STAGES[-1], groups, wanted)
    overrides = {
        (group, key): allocator.decode(value)
        for group, values in inventory["overrides"].items()
        for key, value in values.items()
    }
    # The previous comparison fixes only the declarations of these, so the start outputs fix them from here on.
    if overrides.keys() != accepted.keys():
        raise ValueError("the overrides are not the inputs accepted by the previous comparison")
    for (group, key), record in overrides.items():
        wanted[group][key] = record
    groups["struct"] = inventory
    wanted["struct"] = {key: allocator.decode(value) for key, value in inventory["observations"].items()}
    return inventory, groups, wanted, digest


def expected_at(stage, groups, wanted):
    """The exact records, and the declarations of the observations that are accepted by now."""
    records = dict(wanted["struct"])
    accepted = {}
    for name, steps in CHANGED.items():
        path = f"fixed/{name}/main.cyt"
        expected = steps[STAGES.index(stage)]
        for profile in PROFILES:
            key = f"{path}|{profile}"
            if isinstance(expected, str):
                accepted[key] = expected
                del records[key]
            else:
                stderr = exports.rendered(path, groups["struct"]["files"][path], expected)
                records[key] = {**records[key], "stderr": stderr}
    return {**wanted, "struct": records}, accepted


def accepted_problems(record, declaration):
    """The behaviour of accepted programs is checked by the runtime tests, so only the interface is fixed here."""
    if record is None:
        return ["missing observation"]
    problems = []
    if record["exit"] != 0 or record["stderr"] != b"":
        problems.append("not accepted")
    external = declaration.startswith("extern ")
    if not external and (record["header"] or b"").decode().splitlines().count(declaration) != 1:
        problems.append("the header does not declare it once")
    # The names in these declarations are the same in the header and in the C code. Calls are indented.
    lines = [line for line in (record["stdout"] or b"").decode().splitlines() if re.match(r"\S.*\bf\(", line)]
    wanted = [declaration] if external else [declaration, declaration[:-1] + " {"]
    if sorted(lines) != sorted(wanted):
        problems.append("the C code does not declare and define exactly this function")
    return problems


def compare(stage, groups, wanted, results):
    exact, accepted = expected_at(stage, groups, wanted)
    records = dict(results["struct"])
    failures = []
    for key, declaration in accepted.items():
        problems = accepted_problems(records.pop(key, None), declaration)
        failures += [f"struct:{key}: {problem}" for problem in problems]
    return string.compare(exact, {**results, "struct": records}, {}) + failures


def results_at(stage, groups, wanted):
    """What a correct compiler of the stage returns, with the smallest accepted records."""
    results, accepted = expected_at(stage, groups, wanted)
    for key, declaration in accepted.items():
        external = declaration.startswith("extern ")
        body = f"{declaration}\n" if external else f"{declaration}\n{declaration[:-1]} {{\n}}\n"
        header = b"" if external else declaration.encode()
        results["struct"][key] = {"exit": 0, "stderr": b"", "header": header, "stdout": body.encode()}
    return results


def check_listed(groups, wanted):
    affected = {
        f"{group}:{key}" for group, records in wanted.items() for key, record in records.items() if OLD.encode() in record["stderr"]
    }
    listed = {f"struct:fixed/{name}/main.cyt|{profile}" for name in CHANGED for profile in PROFILES}
    assert affected == listed, affected ^ listed
    # The renderer reproduces the start compiler, so the later stage differs from it only by the listed diagnostics.
    exact, accepted = expected_at("1", groups, wanted)
    assert exact == wanted and not accepted
    for name, count in UNCHANGED.items():
        for profile in PROFILES:
            stderr = wanted["struct"][f"fixed/{name}/main.cyt|{profile}"]["stderr"]
            assert stderr.count(b"error: ") == stderr.count(b"array element types cannot contain move types") == count
    return listed


def check_overrides(inventory, groups, wanted):
    overrides = [(group, key) for group, values in inventory["overrides"].items() for key in values]
    for group, key in overrides:
        record = wanted[group][key]
        assert record["exit"] == 0 and record["stdout"] and record["header"]
        late = ({**record, field: record[field] + b" "} for field in ("stdout", "header"))
        for bad in (*string.record_mutations(record), *late):
            assert compare("2.1", groups, wanted, with_record(results_at("2.1", groups, wanted), group, key, bad)), key
    return len(overrides)


def check_stages(groups, wanted, listed):
    results = {stage: results_at(stage, groups, wanted) for stage in STAGES}
    for stage in STAGES:
        for other in STAGES:
            failed = {failure.split(": ", 1)[0] for failure in compare(other, groups, wanted, results[stage])}
            assert failed == (set() if stage == other else listed), (stage, other)
    controls = 0
    for key, declaration in expected_at("2.1", groups, wanted)[1].items():
        good = results["2.1"]["struct"][key]
        field = "stdout" if declaration.startswith("extern ") else "header"
        other = declaration.replace("const S *", "S *") if "const" in declaration else declaration.replace("S *", "const S *")
        for change in (
            {"exit": 1}, {"stderr": b"warning"}, {"stderr": None}, {"stdout": None}, {"stdout": b""},
            {field: None}, {field: other.encode()}, {field: good[field] * 2},
            {"stdout": b"void f(void) {\n}\n"}, {"stdout": good["stdout"] + other.encode() + b"\n"},
        ):
            assert compare("2.1", groups, wanted, with_record(results["2.1"], "struct", key, {**good, **change})), (key, change)
            controls += 1
    return controls


def self_test(inventory, groups, wanted):
    repeat.self_test(groups, wanted, inventory["compiler_commit"])
    listed = check_listed(groups, wanted)
    overrides = check_overrides(inventory, groups, wanted)
    controls = check_stages(groups, wanted, listed)
    print(f"stage self-test PASS: {len(listed)} listed, {overrides} newly fixed observations; {controls} negative controls")


def with_record(results, group, key, record):
    return {**results, group: {**results[group], key: record}}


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
    failures = compare(args.through, groups, wanted, results)
    summary = {"observations": {g: len(v) for g, v in results.items()}, "failures": failures, "through": args.through,
               "inventory_sha256": digest, "compiler_sha256": hashlib.sha256(compiler.read_bytes()).hexdigest()}
    (scratch / "summary.json").write_text(json.dumps(summary, ensure_ascii=True, indent=2), "utf-8")
    for failure in failures[:40]:
        print(f"FAIL {failure}")
    print(f"{sum(map(len, results.values()))} observations; {len(failures)} failures; through {args.through}")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
