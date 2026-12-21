"""Compare a compiler build against the frozen c-internal-linkage observations.

    python3 tests/c_internal_linkage/compat.py [compiler] [--only SUBSTRING] [-j N] [--scratch DIR]
    python3 tests/c_internal_linkage/compat.py --self-test

For every input x profile in compat/inventory.json.gz the compiler is run on the embedded source and the
result is checked against the frozen reference output (design section 5, checks 1-4 and the demand
check). --self-test never runs a compiler: it builds the output a correct compiler would produce from
the frozen reference and verifies that the comparator accepts it and rejects mutated copies.
"""

import argparse
import gzip
import itertools
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import NamedTuple, Optional

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import freeze_baseline as freezer  # noqa: E402  (shares the freezer's profile list, probe variables and fact helpers)

INVENTORY = freezer.COMPAT / "inventory.json.gz"
HEADER_MARK = "#[export]"
DEFINITION = re.compile(r"^(?!static\b|extern\b|typedef\b|#)[A-Za-z_][^;{}]*?\b(\w+)\([^;]*\)\s*\{$")
# cytlus_trap_handler is the only unprefixed non-static prototype the freestanding runtime declares.
RUNTIME_PROTOTYPES = {"cytlus_trap_handler"}

# Strings that exist only because an unused function demanded them. The demand is hard-coded and searched
# for as plain text so that a mistake which leaves the same leftovers in the reference and in the current
# output cannot hide behind the byte comparison.
C_INT_DEMAND = ("cytlus_cast_i32_to_c_int", "cytlus_cast_c_int_to_i32", "cytlus_size_fits_uintmax", "#include <stddef.h>")
BOUNDS_DEMAND = ("cytlus_index_i64", "cytlus_cast_i64_to_i32", "cytlus_checked_add_i32", "cytlus_trap(", "cytlus_callback_0")
IO_DEMAND = ("cytlus_io_read_line", "cytlus_io_read_byte", "cytlus_io_peek_byte", "cytlus_io_stdin_eof")
DEMAND = {
    ("selected.cyt", "hosted"): ("cytlus_cast_i32_to_c_int", "cytlus_index_i64", "cytlus_io_", "#include <stddef.h>"),
    ("rename.cyt", "hosted"): ("cytlus_close(", "_setmode("),
    # dead() alone casts to c_int, indexes an array and calls a callback; main() uses none of it.
    ("demand.cyt", "hosted"): C_INT_DEMAND + BOUNDS_DEMAND,
    # Freestanding additionally checks <limits.h> names and declares the trap handler only for that demand.
    ("demand.cyt", "freestanding"): C_INT_DEMAND + BOUNDS_DEMAND + ("#include <limits.h>", "cytlus_trap_handler"),
    # read_line() is used only by dead(); main() prints, so only the stdin runtime must disappear.
    ("io_live.cyt", "hosted"): IO_DEMAND,
    # take() is the only user of a callable type.
    ("legacy.cyt", "hosted"): ("cytlus_callable_0",),
    ("legacy.cyt", "freestanding"): ("cytlus_callable_0",),
}


class Current(NamedTuple):
    exit: int
    stdout: str
    stderr: str
    header: Optional[str]


def first_diff(expected, actual):
    want, got = expected.split("\n"), actual.split("\n")
    for number, (a, b) in enumerate(itertools.zip_longest(want, got), 1):
        if a != b:
            return f"line {number}: expected {a!r:.160} got {b!r:.160}"
    return "no difference"


def load_inventory(path=INVENTORY):
    return json.loads(gzip.decompress(Path(path).read_bytes()))


def public_ids(facts):
    exports = {f["id"] for f in facts["functions"] if f["export"]}
    main = {f["id"] for f in facts["functions"] if freezer.is_public_main(f)}
    return exports, main


def expected_definitions(observation):
    exports, main = public_ids(observation["facts"])
    kept = {f["id"]: f for f in observation["reference"]["functions"]}
    names = [kept[i]["c_name"] for i in sorted(exports) if i in kept]
    return sorted(names + (["main"] if main else []))


def check_public_functions(observation, text):
    lines = text.split("\n")
    defined = sorted(m.group(1) for m in map(DEFINITION.match, lines) if m)
    want = expected_definitions(observation)
    problems = []
    if defined != want:
        problems.append(f"non-static definitions {defined} but the public functions are {want}")
    prototypes = re.findall(r"(?m)^(?!static\b|extern\b|typedef\b|#)[A-Za-z_][^;{}]*?\b(\w+)\([^;]*\);$", text)
    stray = sorted(set(prototypes) - set(want) - RUNTIME_PROTOTYPES)
    if stray:
        problems.append(f"non-static prototypes for non-public functions {stray}")
    return problems


def needs_static(observation):
    exports, main = public_ids(observation["facts"])
    return [f for f in observation["reference"]["functions"]
            if not f["static"] and f["id"] not in exports and f["id"] not in main]


def add_statics(observation):
    """Return (text, inserted line numbers, problems): the reference C with `static ` put on private functions."""
    lines = observation["reference"]["stdout"].split("\n")
    inserted, problems = [], []
    for function in needs_static(observation):
        for role in ("prototype", "definition"):
            hits = [i for i, line in enumerate(lines) if line == function[role]]
            if len(hits) != 1:
                problems.append(f"{role} of {function['c_name']} matches {len(hits)} lines: {function[role]!r}")
                continue
            lines[hits[0]] = "static " + lines[hits[0]]
            inserted.append(hits[0])
    if len(inserted) != 2 * len(needs_static(observation)) and not problems:
        problems.append(f"{len(inserted)} lines modified for {len(needs_static(observation))} functions")
    return "\n".join(lines), inserted, problems


def check_generated(observation, current):
    text, _, problems = add_statics(observation)
    if text != current.stdout:
        problems.append(f"generated C differs from the reference with static added: {first_diff(text, current.stdout)}")
    return problems


def check_demand(key, text):
    path, profile = key.split("|")
    present = [s for s in DEMAND.get((Path(path).name, profile), ()) if path.startswith(freezer.NEW_INPUTS) and s in text]
    return [f"output still contains {s!r} that only an unused function demanded" for s in present]


def check_status(want_exit, want_stderr, current):
    problems = []
    if current.exit != want_exit:
        problems.append(f"exit code expected {want_exit} got {current.exit}")
    if current.stderr != want_stderr:
        problems.append(f"stderr differs: {first_diff(want_stderr, current.stderr)}")
    return problems


def reviewed_change(inventory, path, profile):
    return any(c["input"] == path and c["profile"] == profile and c["entry"] == "cli" and c["reviewed"]
               for c in inventory["intended_changes"])


def check_observation(inventory, key, current):
    """Return (check number, message) for every failed check of one observation."""
    path, profile = key.split("|")
    observation = inventory["observations"][key]
    baseline, reference = observation["baseline"], observation.get("reference")
    if current.exit != 0 and current.header is not None:
        return [(1, "header emitted on rejection")]
    if reference is None:
        failures = [(1, m) for m in check_status(baseline["exit"], baseline["stderr"], current)]
        return failures + ([(1, "stdout is not empty for an input rejected before keep computation")] if current.stdout else [])
    failures = [(1, m) for m in check_status(reference["exit"], reference["stderr"], current)]
    if reference["exit"] != 0:
        failures += [(1, "stdout is not empty for a rejected input")] if current.stdout else []
    if (reference["exit"], reference["stderr"]) != (baseline["exit"], baseline["stderr"]) and not reviewed_change(inventory, path, profile):
        failures.append((1, "acceptance or diagnostics changed from the baseline without a reviewed intended change"))
    if reference["exit"] != 0:
        return failures
    generated = 4 if baseline["exit"] != 0 else 3
    failures += [(2, m) for m in check_public_functions(observation, current.stdout)]
    failures += [(generated, m) for m in check_generated(observation, current)]
    if current.header != reference["header"]:
        failures.append((generated, f"header differs: {first_diff(reference['header'] or '', current.header or '')}"))
    failures += [(7, m) for m in check_demand(key, current.stdout)]
    return failures


class Runner:
    def __init__(self, compiler, inventory, scratch):
        self.compiler, self.inventory, self.scratch = compiler, inventory, scratch
        self.stage = scratch / "stage"
        self.counter = itertools.count()
        self.env = {k: v for k, v in os.environ.items() if k not in freezer.PROBE_VARIABLES}
        for path, text in inventory["files"].items():
            target = self.stage / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(text.encode())

    def run(self, key):
        path, profile = key.split("|")
        arguments = [str(self.compiler), *(["--freestanding"] if profile == "freestanding" else []), path]
        header = None
        facts = self.inventory["observations"][key].get("facts", {})
        if HEADER_MARK in self.inventory["files"][path] or any(f["export"] for f in facts.get("functions", [])):
            header = self.scratch / f"header{next(self.counter)}.h"
            arguments += ["--emit-header", str(header)]
        child = subprocess.run(arguments, cwd=self.stage, env=self.env, capture_output=True, timeout=120)
        text = header.read_text("utf-8") if header and header.exists() else None
        return Current(child.returncode, child.stdout.decode("utf-8"), child.stderr.decode("utf-8"), text)


def compare(compiler, inventory, only, jobs, scratch):
    runner = Runner(compiler, inventory, scratch)
    keys = [k for k in inventory["observations"] if only in k]
    with ThreadPoolExecutor(jobs) as pool:
        results = list(pool.map(lambda key: check_observation(inventory, key, runner.run(key)), keys))
    failed = {k: f for k, f in zip(keys, results) if f}
    for key, failures in failed.items():
        path, profile = key.split("|")
        for number, message in failures:
            print(f"FAIL {path} [{profile}] check {number}: {message}")
    observations = inventory["observations"]
    by_check = defaultdict(int)
    for failures in failed.values():
        for number in {n for n, _ in failures}:
            by_check[number] += 1
    print(f"observations {len(keys)}, keep-changed {sum(bool(observations[k].get('keep_changed')) for k in keys)}, "
          f"intended changes {len(inventory['intended_changes'])}, failures {len(failed)} "
          f"(observations per check: {dict(sorted(by_check.items()))})")
    return 1 if failed else 0


def expected_current(inventory, key):
    observation = inventory["observations"][key]
    reference = observation.get("reference")
    if reference is None:
        base = observation["baseline"]
        return Current(base["exit"], base["stdout"], base["stderr"], None)
    text = add_statics(observation)[0] if reference["exit"] == 0 else reference["stdout"]
    return Current(reference["exit"], text, reference["stderr"], reference["header"])


def replace_line(text, index, line):
    lines = text.split("\n")
    lines[index] = line
    return "\n".join(lines)


def function_block(lines, function):
    """Indexes of a kept function's prototype line and of its definition through the closing brace."""
    names = {function["prototype"], "static " + function["prototype"]}
    prototype = next(i for i, line in enumerate(lines) if line in names)
    start = next(i for i, line in enumerate(lines) if line in {function["definition"], "static " + function["definition"]})
    end = next(i for i in range(start, len(lines)) if lines[i] == "}")
    return prototype, start, end


def drop_function(observation, current):
    lines = current.stdout.split("\n")
    kept = [f for f in observation["reference"]["functions"] or [] if f["c_name"] != "cytlus_entry_body"]
    if not kept:
        return None
    prototype, start, end = function_block(lines, kept[0])
    keep = [line for i, line in enumerate(lines) if i != prototype and not start <= i <= end]
    return current._replace(stdout="\n".join(keep))


def mutations(observation, current):
    """Yield (name, mutated Current) for every corruption that applies to this observation."""
    _, inserted, _ = add_statics(observation) if observation["reference"]["exit"] == 0 else ("", [], [])
    lines = current.stdout.split("\n")
    blocks = freezer.diagnostic_blocks(current.stderr)
    yield "extra dead function", current._replace(stdout=current.stdout + "static i32 cytlus_extra_dead(void) {\n    return 0;\n}\n")
    yield "extra public function", current._replace(stdout=current.stdout + "i32 cytlus_extra_dead(void) {\n    return 0;\n}\n")
    if observation["baseline"]["stdout"] != current.stdout:
        yield "baseline C with dead functions", current._replace(stdout=observation["baseline"]["stdout"])
    yield "wrong exit code", current._replace(exit=current.exit + 1)
    mutated = drop_function(observation, current)
    if mutated:
        yield "deleted kept function", mutated
    for index, label in zip(inserted[:2], ("prototype", "definition")):
        yield f"dropped inserted static ({label})", current._replace(stdout=replace_line(current.stdout, index, lines[index][len("static "):]))
    exports, _ = public_ids(observation["facts"])
    for function in observation["reference"]["functions"] or []:
        if function["id"] in exports:
            for role in ("prototype", "definition"):
                at = lines.index(function[role])
                yield f"static on export ({role})", current._replace(stdout=replace_line(current.stdout, at, "static " + lines[at]))
            break
    body = next((i for i, line in enumerate(lines) if line.startswith("    ") and re.search(r"\w", line)), None)
    if body is not None:
        text = re.sub(r"\w", lambda m: "z" if m.group() != "z" else "y", lines[body], count=1)
        yield "one character in a body", current._replace(stdout=replace_line(current.stdout, body, text))
    if len(blocks) >= 1:
        yield "deleted diagnostic block", current._replace(stderr="".join(blocks[1:]))
    if len(set(blocks)) >= 2 and blocks[0] != blocks[1]:
        yield "swapped diagnostic blocks", current._replace(stderr="".join([blocks[1], blocks[0], *blocks[2:]]))
    if current.exit != 0:
        yield "C on stdout of a rejected input", current._replace(stdout="int x;\n")


def categories(inventory):
    """Corpus observations that carry the static-insertion edge cases, by category."""
    found = defaultdict(list)
    patterns = {
        "multi-word return type": re.compile(r"^(unsigned|signed|long) \w+( \w+)? \w+\("),
        "struct tag pointer return": re.compile(r"^(const )?struct \w+ \*"),
        "function-pointer parameter": re.compile(r"\(\*"),
        "pointer return type": re.compile(r"^[\w ]+ \*\w+\("),
        "pointer parameter": re.compile(r"\w \*\w*[,)]"),
    }
    for key, observation in inventory["observations"].items():
        if observation.get("reference") is None or observation["reference"]["exit"] != 0:
            continue
        for function in needs_static(observation):
            for name, pattern in patterns.items():
                if pattern.search(function["prototype"]):
                    found[name].append(key)
            if "import io;" in inventory["files"][key.split("|")[0]] and function["c_name"] in {"print", "println", "read_line", "read_byte"}:
                found["io leaf replaced function"].append(key)
        if "\nstatic " in observation["reference"]["stdout"] and "// C Callback Entries" in observation["reference"]["stdout"]:
            found["already static callback entry"].append(key)
        for function in observation["reference"]["functions"]:
            if function["static"]:
                kind = ("checked shift" if re.search(r"\b(shl|shr)_", function["c_name"]) else
                        "entry body" if function["c_name"] == "cytlus_entry_body" else
                        "generic instance" if "generic_fn" in function["c_name"] else None)
                if kind:
                    found[f"already static {kind}"].append(key)
    return found


def check_static_fixture():
    signature = "struct Tag *adapt(int (*cb)(int))"
    function = {"id": 0, "c_name": "adapt", "static": False, "prototype": signature + ";", "definition": signature + " {"}
    source = signature + ";", signature + " {", "    return 0;", "}"
    observation = {"facts": {"functions": []},
                   "reference": {"functions": [function], "stdout": "\n".join(source)}}
    expected = "\n".join(["static " + source[0], "static " + source[1], *source[2:]])
    if add_statics(observation) != (expected, [0, 1], []):
        return ["pointer return and callback signature mismatch"]
    observation["reference"]["stdout"] += "\n" + source[0]
    return [] if add_statics(observation)[2] else ["duplicate prototype accepted"]


def check_fixture_coverage(inventory):
    failures = check_static_fixture()
    for (name, profile), tokens in DEMAND.items():
        baseline = inventory["observations"][f"{freezer.NEW_INPUTS}/{name}|{profile}"]["baseline"]
        failures.extend(f"{name}: missing baseline demand {t}" for t in tokens if t not in baseline["stdout"])
    for key, observation in inventory["observations"].items():
        reference = observation.get("reference")
        if reference and not reference["exit"] and public_ids(observation["facts"])[0] and reference["header"] is None:
            failures.append(f"{key}: no reference header for exported functions")
    return failures


def mutation_sample(observations, wanted):
    sample = {k for keys in wanted.values() for k in keys[:3]}
    accepted = [k for k, o in observations.items() if o.get("reference") and not o["reference"]["exit"]]
    sample.update(accepted[::25])
    for key, observation in observations.items():
        if observation.get("keep_changed") or len(freezer.diagnostic_blocks(observation["baseline"]["stderr"])) >= 2:
            sample.add(key)
    return sample


def test_mutations(observation, current, sampled):
    if current.exit:
        yield "header on rejection", current._replace(header="")
    elif current.header is not None:
        yield "missing export header", current._replace(header=None)
    if not sampled:
        return
    if observation.get("reference") is None:
        yield "C on stdout of a rejected input", current._replace(stdout="int x;\n")
    else:
        yield from mutations(observation, current)


def self_test(inventory):
    observations = inventory["observations"]
    failures = check_fixture_coverage(inventory)
    wanted = categories(inventory)
    sample = mutation_sample(observations, wanted)
    applied, rejected = defaultdict(int), defaultdict(int)
    passed = 0
    for key, observation in observations.items():
        current = expected_current(inventory, key)
        problems = check_observation(inventory, key, current)
        passed += not problems
        failures.extend(f"{key}: accepted correct output rejected: {f}" for f in problems)
        for name, mutant in test_mutations(observation, current, key in sample):
            applied[name] += 1
            if check_observation(inventory, key, mutant):
                rejected[name] += 1
            else:
                failures.append(f"{key}: mutation not detected: {name}")
    print(f"correct output accepted for {passed} of {len(observations)} observations")
    unreviewed = {**inventory, "intended_changes": [{**c, "reviewed": False} for c in inventory["intended_changes"]]}
    for change in inventory["intended_changes"]:
        key = f"{change['input']}|{change['profile']}"
        applied["unreviewed intended change"] += 1
        rejected["unreviewed intended change"] += bool(check_observation(unreviewed, key, expected_current(inventory, key)))
    for name in applied:
        print(f"mutation {name}: rejected {rejected[name]} of {applied[name]}")
    failures += [f"mutation not detected: {n}" for n in applied if rejected[n] != applied[n] and not any(n in f for f in failures)]
    for name in ("multi-word return type", "struct tag pointer return", "function-pointer parameter", "pointer return type", "pointer parameter", "io leaf replaced function",
                 "already static checked shift", "already static callback entry", "already static entry body", "already static generic instance"):
        print(f"category {name}: " + (f"{len(wanted[name])} observations, e.g. {wanted[name][0]}" if wanted[name] else "absent from the corpus"))
    for failure in failures:
        print(f"SELF-TEST FAIL {failure}")
    print("self-test", "FAILED" if failures else "passed")
    return 1 if failures else 0


def default_compiler():
    return next((p for p in (freezer.REPO / "target/debug/cytlusc.exe", freezer.REPO / "target/debug/cytlusc") if p.exists()), None)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", nargs="?", type=Path, default=default_compiler())
    parser.add_argument("--only", default="")
    parser.add_argument("-j", "--jobs", type=int, default=os.cpu_count() or 4)
    parser.add_argument("--scratch", type=Path)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    inventory = load_inventory()
    if args.self_test:
        return self_test(inventory)
    if args.compiler is None:
        parser.error("no compiler given and target/debug/cytlusc was not found")
    scratch = Path(tempfile.mkdtemp(dir=args.scratch))
    started = time.time()
    try:
        code = compare(args.compiler.resolve(), inventory, args.only, args.jobs, scratch)
    finally:
        shutil.rmtree(scratch, ignore_errors=True)
    print(f"{'FAIL' if code else 'PASS'} in {time.time() - started:.0f}s")
    return code


if __name__ == "__main__":
    sys.exit(main())
