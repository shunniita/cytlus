"""Compare the start-version observations in tests/char_type/compat/inventory.json.gz with a current compiler.

    python3 tests/char_type/compat.py <repo-root> <compiler> <run-directory> [--self-test]

Generated C must match for every input. Diagnostics are reported per input as (message, line,
column); only the changes fixed in the inventory under "intended_changes" are tolerated.
"""

import argparse
import gzip
import importlib.util
import json
import re
import subprocess
import sys
from itertools import product
from pathlib import Path

PROFILES = ["hosted", "freestanding"]
SCRUTINEE = re.compile(r"(`match` scrutinee must be )(.*), or (.*?)(, found `[^`]+`)")
RESERVED = re.compile(r"`char` is a C keyword and cannot be used as a (.*) name")
DIAGNOSTIC = re.compile(rb"^(?:error|warning): (.*)\n --> .*?:(\d+):(\d+)", re.M)

# Probes whose reserved-name diagnostic is followed by the same kind of cascade `str` produces. The whole
# stderr is pinned byte for byte (@PATH@ is the input path) so no other cascade passes.
PINNED_CASCADES = {
    "tests/char_type/compat/inputs/char_name_enum/main.cyt": "error: reserved type name `char` cannot be used as a enum name\n --> @PATH@:1:6\n  |\n1 | enum char { A, B }\n  |      ^^^^\n\nerror: `char` is not an enum\n --> @PATH@:4:19\n  |\n4 |     let c: char = char::A();\n  |                   ^^^^\n\nerror: `match` scrutinee must be an enum, a struct, a tuple, an array, an integer, `bool`, `str`, `f32`, or `f64`, found `char`\n --> @PATH@:5:19\n  |\n5 |     return match (c) { char::A() => 0, char::B() => 1 };\n  |                   ^\n\nerror: `char` is not an enum\n --> @PATH@:5:24\n  |\n5 |     return match (c) { char::A() => 0, char::B() => 1 };\n  |                        ^^^^\n\nerror: `char` is not an enum\n --> @PATH@:5:40\n  |\n5 |     return match (c) { char::A() => 0, char::B() => 1 };\n  |                                        ^^^^\n\n",
    "tests/char_type/compat/inputs/char_name_struct/main.cyt": "error: reserved type name `char` cannot be used as a struct name\n --> @PATH@:1:8\n  |\n1 | struct char { x: i32 }\n  |        ^^^^\n\nerror: member access does not accept `char`\n --> @PATH@:5:12\n  |\n5 |     return c.x - 1;\n  |            ^\n\n",
}


def load_helpers(root):
    path = root / "tests/match_patterns/compat.py"
    spec = importlib.util.spec_from_file_location("match_patterns_compat", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def diagnostics(stderr):
    return [(m[1].decode("utf-8", "replace"), int(m[2]), int(m[3])) for m in DIAGNOSTIC.finditer(stderr)]


def allowed_messages(kind, old):
    """Every exact message the listed change may produce for the old message."""
    if kind == "char_reserved_name":
        return {f"reserved type name `char` cannot be used as a {m[1]} name" for m in [RESERVED.fullmatch(old)] if m}
    m = SCRUTINEE.fullmatch(old)
    if not m:
        return set()
    items = [*m[2].split(", "), m[3]]
    result = set()
    for index in range(len(items) + 1):
        grown = [*items[:index], "`char`", *items[index:]]
        result.add(f"{m[1]}{', '.join(grown[:-1])}, or {grown[-1]}{m[4]}")
    return result


def expected_stderr(old, new, intended):
    """The old stderr with each listed message replaced by the one the new compiler printed, or None."""
    before = list(DIAGNOSTIC.finditer(old))
    after = diagnostics(new)
    if len(before) != len(after):
        return None
    pieces, last = [], 0
    for match, (new_message, line, column) in zip(before, after):
        message = match[1].decode("utf-8", "replace")
        position = (int(match[2]), int(match[3]))
        pieces.append(old[last:match.start(1)])
        last = match.end(1)
        listed = any(
            new_message in allowed_messages(kind, message)
            for kind, records in intended.items() for r in records
            if (r["old_message"], r["line"], r["column"]) == (message, *position)
        )
        pieces.append(new_message.encode() if listed and position == (line, column) else match[1])
    return b"".join(pieces) + old[last:]


def compare_case(case, old, new, intended):
    """Return the differences between two observations, ignoring listed diagnostic changes."""
    label = f"{case[0]} [{case[1]}]"
    if old[0] != new[0]:
        return [f"{label}: exit code {old[0]} -> {new[0]}"]
    found = []
    if old[1] != new[1]:
        found.append(f"{label}: {'generated C' if old[0] == 0 else 'stdout'} differs (SHA-256 {new[1]})")
    if old[2] == new[2] or expected_stderr(old[2], new[2], intended) == new[2]:
        return found
    pinned = PINNED_CASCADES.get(case[0])
    if pinned is not None and new[2] == pinned.replace("@PATH@", case[0]).encode():
        return found
    before, after = diagnostics(old[2]), diagnostics(new[2])
    changed = [f"{label}: removed {d}" for d in before if d not in after]
    changed += [f"{label}: added {d}" for d in after if d not in before]
    if not changed:
        changed = [f"{label}: stderr text differs outside the diagnostic header (caret, snippet or note)"]
    return found + [f"{label}: diagnostic changed ({len(before)} -> {len(after)} diagnostics)"] + changed


def intended_by_case(inventory):
    table = {}
    for kind, records in inventory["intended_changes"].items():
        for record in records:
            table.setdefault((record["path"], record["profile"]), {}).setdefault(kind, []).append(record)
    return table


def load_baseline(helpers, inventory):
    """Observations as (exit code, SHA-256 of stdout, stderr bytes); the stored text is all there is."""
    return {
        tuple(key.split("|")): (code, stdout_hash, stderr.encode("utf-8"))
        for key, (code, stdout_hash, stderr) in inventory["observations"].items()
    }


def differences(helpers, inventory, baseline, observed):
    table = intended_by_case(inventory)
    found = []
    for case, old in baseline.items():
        if case not in observed:
            found.append(f"{case[0]} [{case[1]}]: missing observation")
        else:
            found += compare_case(case, old, observed[case], table.get(case, {}))
    return found


def expect_failure(label, check):
    try:
        check()
    except ValueError as error:
        print(f"EXPECTED FAIL {label}: {error}")
        return
    raise ValueError(f"self-test: {label} was not detected")


def self_test(helpers, inventory, baseline, root, work):
    # Only hashes of the start output are stored, so the changed-artifact case uses a stand-in output.
    cases = list(baseline)
    accepted = next(c for c in cases if baseline[c][0] == 0)
    code, _, stderr = baseline[accepted]
    stdout = b"generated"
    baseline = {**baseline, accepted: (code, helpers.digest(stdout), stderr)}

    def detected(observed, needle):
        found = differences(helpers, inventory, baseline, observed)
        if not any(needle in line for line in found):
            raise ValueError(f"not detected: {needle}")
        print(f"DETECTED {found[0]}")

    detected({**baseline, accepted: (code, helpers.digest(bytes([stdout[0] ^ 1]) + stdout[1:]), stderr)}, "generated C differs")
    detected({c: r for c, r in baseline.items() if c != accepted}, "missing observation")
    rejected = next(c for c in cases if baseline[c][0] == 1 and diagnostics(baseline[c][2]) and c not in intended_by_case(inventory))
    old = baseline[rejected]
    detected({**baseline, rejected: (1, old[1], old[2].replace(b"error: ", b"error: X", 1))}, "diagnostic changed")
    detected({**baseline, rejected: (1, old[1], old[2].replace(b":1:", b":2:", 1))}, "diagnostic changed")

    for needle, edit in (
        ("caret width", lambda t: t.replace(b"^", b"^^", 1)),
        ("snippet line", lambda t: t.replace(b" | ", b" |x", 1)),
        ("extra note", lambda t: t + b"note: extra\n"),
    ):
        detected({**baseline, rejected: (1, old[1], edit(old[2]))}, "diagnostic changed")
    listed = next(c for c in intended_by_case(inventory) if c[0].endswith("unit_bare/main.cyt"))
    old = baseline[listed]
    text = old[2].decode()
    start = text.index("`match` scrutinee")
    message = text[start:text.index("\n", start)]
    good = sorted(allowed_messages("match_scrutinee_type_list", message))
    if differences(helpers, inventory, baseline, {**baseline, listed: (1, old[1], text.replace(message, good[0]).encode())}):
        raise ValueError("self-test: a listed diagnostic change was rejected")
    print("ACCEPTED listed match scrutinee change")
    for edit in (
        text.replace(message, good[0].replace("found `Unit`", "found `i32`")),
        text.replace(message, "`match` scrutinee must be `char`, found `Unit`"),
        text.replace(message, good[0]).replace("^", "^^", 1),
        text.replace(message, good[0]) + "note: extra\n",
    ):
        detected({**baseline, listed: (1, old[1], edit.encode())}, "diagnostic changed")

    for path in PINNED_CASCADES:
        for profile in PROFILES:
            case = (path, profile)
            old = baseline[case]
            pinned = PINNED_CASCADES[path].replace("@PATH@", path).encode()
            if differences(helpers, inventory, baseline, {**baseline, case: (1, old[1], pinned)}):
                raise ValueError("self-test: a pinned cascade was rejected")
            for edit in (pinned.replace(b"error: ", b"error: X", 2), pinned + b"note: extra\n"):
                detected({**baseline, case: (1, old[1], edit)}, "diagnostic changed")
    print("ACCEPTED pinned char-name cascades")

    path = rejected[0]
    selected = {path: inventory["files"][path]}
    expect_failure("missing input", lambda: helpers.stage_inputs(work / "empty", selected))
    changed = work / "changed"
    (changed / path).parent.mkdir(parents=True)
    original = (root / path).read_bytes()
    (changed / path).write_bytes(bytes([original[0] ^ 1]) + original[1:])
    expect_failure("1-byte input change", lambda: helpers.stage_inputs(changed, selected))
    print("PASS char-type compatibility self-test (listed and pinned changes accepted, others detected)")


def main(root, compiler, run, with_self_test):
    helpers = load_helpers(root)
    inventory = json.loads(gzip.decompress((root / "tests/char_type/compat/inventory.json.gz").read_bytes()))
    if inventory["profiles"] != PROFILES:
        raise ValueError("inventory profiles must be hosted and freestanding")
    baseline = load_baseline(helpers, inventory)
    folded = {}
    for path in inventory["files"]:
        if folded.setdefault(path.lower(), path) != path:
            raise ValueError(f"inventory paths differ only by case: {folded[path.lower()]} and {path}")
    inputs = run / "inputs"
    # The compiler reads only Cytlus sources; pinning C drivers would block later tasks that update them.
    sources = {path: sha for path, sha in inventory["files"].items() if path.endswith(".cyt")}
    helpers.stage_inputs(root, sources, inputs)
    observed = {}
    for case in baseline:
        code, stdout, stderr = helpers.run_compiler(compiler, inputs, *case)
        observed[case] = code, helpers.digest(stdout), stderr
    found = differences(helpers, inventory, baseline, observed)
    for line in found:
        print(f"DIFF {line}")
    print(f"{'FAIL' if found else 'PASS'} char-type compatibility: {len(baseline)} observations "
          f"({len(inventory['entries'])} inputs), {len(found)} differences; logs={run}")
    if with_self_test:
        self_test(helpers, inventory, baseline, root, run / "self-test")
    return 1 if found else 0


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("run", type=Path)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    try:
        sys.exit(main(args.root.resolve(), args.compiler.resolve(), args.run.resolve(), args.self_test))
    except (OSError, ValueError, KeyError, TypeError, subprocess.TimeoutExpired) as error:
        sys.exit(f"FAIL char-type compatibility: {error}")
