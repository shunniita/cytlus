"""Fixed-start comparison for exported slices and references. References are never written by this command.

python3 tests/export_buffers/compat.py COMPILER --through 1.2 --scratch NEW_DIRECTORY
python3 tests/export_buffers/compat.py --self-test --scratch NEW_DIRECTORY
Later stages replace the listed observations only; every other byte stays fixed. Run separately on Windows and WSL.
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
STAGES = ("1.2", "2.1", "2.2", "2.3", "2.4")
PROFILES = ("hosted", "freestanding")
# Several files are named compat.py, so load by location.
spec = importlib.util.spec_from_file_location("enum_constructor_compat", ROOT / "tests/enum_constructor_inference/compat.py")
constructors = importlib.util.module_from_spec(spec)
spec.loader.exec_module(constructors)
repeat, string, allocator = constructors.repeat, constructors.string, constructors.allocator

ATTRIBUTE_START = "parameter attributes are only allowed in `extern \"C\"` function declarations"
ATTRIBUTE = ATTRIBUTE_START + ", and `#[length_of]` also in `#[export]` functions"
CALLBACK_DATA = "`#[callback_data]` is only allowed in `extern \"C\"` function declarations"
SLICE = "slice parameters cannot be used at the external C boundary"
REFERENCE = "references cannot be used at the external C boundary"
NOT_INTEGER = "a length parameter must have a fixed-width integer or C integer type"
MUTABLE = "mutable parameter is unsupported"
PENDING = "`#[export]` functions cannot receive this parameter type yet"


def needs_length(name):
    return f"slice parameter `{name}` of an exported function needs a length parameter marked `#[length_of({name})]`"


def not_a_slice(name):
    return f"`#[length_of({name})]` must name a slice parameter of the same declaration"


def missing_length(name, ty):
    return {
        "1.2": [(SLICE, "&")],
        "2.1": [(needs_length(name), ty), (SLICE, "&")],
        "2.2": [(needs_length(name), ty)],
    }


# Each stage lists the diagnostics as (message, highlighted source), or the exported declaration once it is accepted.
# A stage that is not listed keeps the previous one. The first occurrence of the source is the highlighted one.
CHANGED = {
    "allocator:embedded/29720892ff59a251/main.cyt": missing_length("xs", "&[i32]"),
    "allocator:embedded/78815d46148a65d6/main.cyt": missing_length("xs", "&mut [i32]"),
    "allocator:embedded/f12436851129cedd/main.cyt": missing_length("view", "&[u8]"),
    "allocator:embedded/b31a490cf7643b10/main.cyt": {
        "1.2": [(REFERENCE, "&")],
        "2.2": [(PENDING, "&A")],
        "2.4": "void take(const struct A *value);",
    },
    "allocator:embedded/a4ceabc938d54ddc/main.cyt": {
        "1.2": [(REFERENCE, "&")],
        "2.2": [(PENDING, "&mut A")],
        "2.4": "void take(struct A *value);",
    },
    "export:fixed/attribute-ordinary/main.cyt": {
        "1.2": [(ATTRIBUTE_START, "#[length_of(x)]")],
        "2.1": [(ATTRIBUTE, "#[length_of(x)]")],
    },
    "export:fixed/attribute-method/main.cyt": {
        "1.2": [(ATTRIBUTE_START, "#[length_of(x)]")],
        "2.1": [(ATTRIBUTE, "#[length_of(x)]")],
    },
    "export:fixed/attribute-callback-data/main.cyt": {
        "1.2": [(ATTRIBUTE_START, "#[callback_data(n)]")],
        "2.1": [(CALLBACK_DATA, "#[callback_data(n)]")],
    },
    "export:fixed/length-without-slice/main.cyt": {
        "1.2": [(ATTRIBUTE_START, "#[length_of(x)]")],
        "2.1": [(not_a_slice("x"), "#[length_of(x)]")],
    },
    "export:fixed/length-of-another-name/main.cyt": {
        "1.2": [(ATTRIBUTE_START, "#[length_of(ys)]")],
        "2.1": [(needs_length("xs"), "&[i32]"), (SLICE, "&"), (not_a_slice("ys"), "#[length_of(ys)]")],
        "2.2": [(needs_length("xs"), "&[i32]"), (not_a_slice("ys"), "#[length_of(ys)]")],
    },
    "export:fixed/length-of-struct-type/main.cyt": {
        "1.2": [(ATTRIBUTE_START, "#[length_of(xs)]")],
        "2.1": [(SLICE, "&"), (NOT_INTEGER, "S) {}")],
        "2.2": [(NOT_INTEGER, "S) {}")],
    },
    "export:fixed/length-mutable/main.cyt": {
        "1.2": [(ATTRIBUTE_START, "#[length_of(xs)]")],
        "2.1": [(SLICE, "&"), (MUTABLE, "mut")],
        "2.2": [(MUTABLE, "mut")],
    },
    "export:fixed/slice/main.cyt": {
        "1.2": [(ATTRIBUTE_START, "#[length_of(xs)]")],
        "2.1": [(SLICE, "&")],
        "2.2": [(PENDING, "&[i32]")],
        "2.3": "void f(const int32_t *xs, size_t n);",
    },
    "export:fixed/reference/main.cyt": {
        "1.2": [(REFERENCE, "&")],
        "2.2": [(PENDING, "&i32")],
        "2.4": "void f(const int32_t *x);",
    },
    "export:fixed/slice-and-reference/main.cyt": {
        "1.2": [(ATTRIBUTE_START, "#[length_of(xs)]")],
        "2.1": [(SLICE, "&"), (REFERENCE, "&mut S")],
        "2.2": [(PENDING, "&mut [u8]"), (PENDING, "&mut S")],
        "2.3": [(PENDING, "&mut S")],
        "2.4": "void f(uint8_t *xs, uint32_t n, S *out);",
    },
}
# These exports stay rejected exactly as at the start: an external C declaration rejects the same types the same way.
STILL_REJECTED = {
    "allocator:embedded/02bc9998b9ae3f0f/main.cyt",  # &&i32
    "allocator:embedded/1188a9a3071a9457/main.cyt",  # an undefined type
    "allocator:embedded/166d1a39d29f5498/main.cyt",  # an undefined type
    "allocator:embedded/7222fd72f8dcc796/main.cyt",  # an undefined type
    "allocator:embedded/fde81146a8b2c58a/main.cyt",  # &str
}
# The highlighted text is only part of the text used to find the place.
WIDTH = {(SLICE, "&"): 1, (REFERENCE, "&mut S"): 1, (NOT_INTEGER, "S) {}"): 1}


def read_fixed():
    raw = (HERE / "start.json.gz").read_bytes()
    digest = (HERE / "start.sha256").read_text("ascii").strip()
    if hashlib.sha256(raw).hexdigest() != digest:
        raise ValueError("export-buffers start SHA256 differs")
    inventory = json.loads(gzip.decompress(raw))
    _, groups, wanted, _ = constructors.read_fixed()
    wanted = constructors.expected_at(constructors.STAGES[-1], wanted)
    groups["export"] = inventory
    wanted["export"] = {key: allocator.decode(value) for key, value in inventory["observations"].items()}
    return inventory, groups, wanted, digest


def rendered(path, text, diagnostics):
    out = []
    for message, place in diagnostics:
        line, = text.splitlines()
        column = line.index(place)
        carets = "^" * WIDTH.get((message, place), len(place))
        out.append(f"error: {message}\n --> {path}:1:{column + 1}\n  |\n1 | {line}\n  | {' ' * column}{carets}\n\n")
    return "".join(out).encode()


def at_stage(steps, stage):
    return steps[max(step for step in steps if step <= stage)]


def expected_at(stage, groups, wanted):
    """The exact records, and the declarations of the observations that are accepted by now."""
    changed = {group: dict(records) for group, records in wanted.items()}
    accepted = {}
    for name, steps in CHANGED.items():
        group, path = name.split(":", 1)
        for profile in PROFILES:
            key = f"{path}|{profile}"
            expected = at_stage(steps, stage)
            if isinstance(expected, str):
                accepted[group, key] = expected
                del changed[group][key]
            else:
                stderr = rendered(path, groups[group]["files"][path], expected)
                changed[group][key] = {**wanted[group][key], "stderr": stderr}
    return changed, accepted


def accepted_problems(record, declaration):
    """The behaviour of accepted programs is checked by the runtime tests, so only the public interface is fixed here."""
    if record is None:
        return ["missing observation"]
    problems = []
    if record["exit"] != 0 or record["stderr"]:
        problems.append("not accepted")
    if (record["header"] or b"").decode().splitlines().count(declaration) != 1:
        problems.append("the header does not declare it once")
    name = re.search(r"(\w+)\(", declaration)[1]
    # Only a definition starts its line with the return type.
    if len(re.findall(rf"^(?!static )\w[\w ]*[ *]{name}\(.*\) \{{$", record["stdout"].decode(), re.M)) != 1:
        problems.append("the C code does not define it once")
    return problems


def compare(stage, groups, wanted, results):
    exact, accepted = expected_at(stage, groups, wanted)
    results = {group: dict(records) for group, records in results.items()}
    failures = []
    for (group, key), declaration in accepted.items():
        record = results.get(group, {}).pop(key, None)
        failures += [f"{group}:{key}: {problem}" for problem in accepted_problems(record, declaration)]
    return string.compare(exact, results, {}) + failures


def check_changed_inputs(groups, wanted):
    # The renderer reproduces the start compiler, so the later stages differ from it only by the listed diagnostics.
    exact, accepted = expected_at("1.2", groups, wanted)
    assert exact == wanted and not accepted
    affected = {
        f"{group}:{key.rsplit('|', 1)[0]}"
        for group, records in wanted.items()
        for key, record in records.items()
        if ATTRIBUTE_START.encode() in record["stderr"]
        or "#[export]" in groups[group]["files"][key.rsplit("|", 1)[0]]
        and (SLICE.encode() in record["stderr"] or REFERENCE.encode() in record["stderr"])
    }
    assert affected == CHANGED.keys() | STILL_REJECTED, affected ^ (CHANGED.keys() | STILL_REJECTED)


def check_accepted_controls():
    good = {"exit": 0, "stderr": b"", "header": b"void f(int32_t n);\n", "stdout": b"void f(i32 n) {\n}\n"}
    assert not accepted_problems(good, "void f(int32_t n);")
    for bad in (
        None,
        {**good, "exit": 1},
        {**good, "stderr": b"error"},
        {**good, "header": None},
        {**good, "header": b"void f(const int32_t *n);\n"},
        {**good, "stdout": b"static void f(i32 n) {\n}\n"},
        {**good, "stdout": b"    static void f(i32 n) {\n}\n"},
        {**good, "stdout": b"    if (f(n)) {\n    }\n"},
        {**good, "stdout": b"if (f(n)) {\n}\n"},
    ):
        assert accepted_problems(bad, "void f(int32_t n);"), bad


def results_at(stage, groups, wanted):
    """What a correct compiler of the stage returns, with the smallest accepted records."""
    results, accepted = expected_at(stage, groups, wanted)
    for (group, key), declaration in accepted.items():
        body = declaration.replace(";", " {\n}\n")
        results[group][key] = {"exit": 0, "stderr": b"", "header": declaration.encode(), "stdout": body.encode()}
    return results


def check_stages(groups, wanted):
    results = {stage: results_at(stage, groups, wanted) for stage in STAGES}
    for stage in STAGES:
        assert not compare(stage, groups, wanted, results[stage]), stage
    # Using a stage too early or too late fails for exactly the observations that change between the two.
    for stage, other in itertools.permutations(STAGES, 2):
        failed = {failure.split("|", 1)[0] for failure in compare(other, groups, wanted, results[stage])}
        moved = {name for name, steps in CHANGED.items() if at_stage(steps, stage) != at_stage(steps, other)}
        assert moved and failed == moved, (stage, other)
    # An unlisted observation stays fixed after some inputs are accepted.
    key, record = next(iter(wanted["frozen"].items()))
    broken = {**results["2.4"], "frozen": {**results["2.4"]["frozen"], key: {**record, "stdout": record["stdout"] + b" "}}}
    assert {failure.split(": ")[0] for failure in compare("2.4", groups, wanted, broken)} == {f"frozen:{key}"}


def self_test(inventory, groups, wanted):
    repeat.self_test(groups, wanted, inventory["compiler_commit"])
    check_changed_inputs(groups, wanted)
    check_accepted_controls()
    check_stages(groups, wanted)
    print(f"stage self-test PASS: {len(CHANGED) * len(PROFILES)} listed observations")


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
