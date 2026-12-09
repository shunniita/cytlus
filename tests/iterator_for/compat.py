"""Compare iterator-for CLI observations using the frozen start corpus."""

import argparse
import importlib.util
from itertools import product
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
START = "78ef77a4081f1693f59c4cdc0637b86b3ce2caf7"
INVENTORY = Path(__file__).with_name("compat") / "inventory.json"
PROFILES = ("hosted", "freestanding")

sys.dont_write_bytecode = True
sibling_path = ROOT / "tests/associated_functions/compat.py"
sibling_spec = importlib.util.spec_from_file_location("associated_functions_compat", sibling_path)
sibling = importlib.util.module_from_spec(sibling_spec)
sibling_spec.loader.exec_module(sibling)
from compat import (
    assert_compatible, digest, expect_failure, load_result, result_directory,
    result_hashes, run_compiler, save_result, stage_inputs,
)


def read_inventory(data):
    inventory = json.loads(data)
    entries, files = {}, {}
    for path, expected_hash in inventory["upstream"].items():
        pinned = subprocess.check_output(["git", "show", f"{START}:{path}"], cwd=ROOT)
        if digest(pinned) != expected_hash:
            raise ValueError(f"upstream inventory hash mismatch: {path}")
        sibling.merge_inventory(entries, files, json.loads(pinned))
    sibling.merge_inventory(entries, files, inventory)
    if len(entries) != inventory["unique_entries"] or len(files) != inventory["unique_files"]:
        raise ValueError("merged inventory count differs")
    exceptions = {}
    for entry, profiles in inventory["iterator_candidates"].items():
        if entry not in inventory["entries"] or profiles.keys() != set(PROFILES):
            raise ValueError(f"iterator candidate requires both profiles: {entry}")
        for profile, versions in profiles.items():
            if (
                versions.keys() not in ({"start"}, {"start", "current"})
                or versions["start"]["exit_code"] != 1
            ):
                raise ValueError(f"iterator candidate requires a start rejection: {entry} [{profile}]")
            exceptions[entry, profile] = versions
    return entries, files, exceptions


def negative_controls(run, observations):
    for label, code, stream, message in (
        ("changed-C", 0, 1, "generated C differs:"),
        ("changed-diagnostic", 1, 2, "diagnostics differ:"),
    ):
        case = next(case for case, result in observations.items()
                    if result["start"][0] == code and result["start"] == result["current"])
        old = load_result(result_directory(run / "start", case))
        original = result_directory(run / "current", case)
        changed = list(load_result(original))
        data = changed[stream]
        changed[stream] = bytes([data[0] ^ 1]) + data[1:]
        copy = result_directory(run / "negative-controls" / label, case)
        save_result(copy, tuple(changed))
        expect_failure(message, assert_compatible, case, old, load_result(copy))
        assert_compatible(case, old, load_result(original))
    print("PASS iterator-for negative controls (2/2 detected; originals match)")


def compare(start, current, run, check_negatives):
    if start.samefile(current):
        raise ValueError("start and current must be distinct executables")
    compiler_hashes = [digest(executable.read_bytes()) for executable in (start, current)]
    inventory_bytes = INVENTORY.read_bytes()
    entries, files, exceptions = read_inventory(inventory_bytes)
    run.mkdir(parents=True, exist_ok=False)
    if sys.platform == "win32":
        run = Path("\\\\?\\" + str(run).removeprefix("\\\\?\\"))
    inputs = run / "inputs"
    stage_inputs(ROOT, files, inputs)
    failures, observations = [], {}
    for case in product(entries, PROFILES):
        old = run_compiler(str(start), inputs, *case)
        new = run_compiler(str(current), inputs, *case)
        save_result(result_directory(run / "start", case), old)
        save_result(result_directory(run / "current", case), new)
        observations[case] = {"start": result_hashes(old), "current": result_hashes(new)}
        try:
            sibling.compare_case(case, old, new, exceptions.get(case, {}))
        except ValueError as error:
            failures.append(str(error))
            print(f"FAIL {error}")

    stage_inputs(ROOT, files)
    stage_inputs(inputs, files)
    if INVENTORY.read_bytes() != inventory_bytes:
        raise ValueError("inventory changed during comparison")
    if [digest(executable.read_bytes()) for executable in (start, current)] != compiler_hashes:
        raise ValueError("compiler changed during comparison")
    accepted = sum(result["start"][0] == 0 for result in observations.values())
    summary = {
        "start_commit": START,
        "argv": sys.argv,
        "compiler_cwd": str(inputs),
        "compiler_arguments": {"hosted": ["<entry>"], "freestanding": ["--freestanding", "<entry>"]},
        "start_executable": str(start),
        "current_executable": str(current),
        "start_compiler_sha256": compiler_hashes[0],
        "current_compiler_sha256": compiler_hashes[1],
        "inventory_sha256": digest(inventory_bytes),
        "runner_sha256": digest(Path(__file__).read_bytes()),
        "helper_sha256": {str(path.relative_to(ROOT)): digest(path.read_bytes()) for path in (
            sibling_path, ROOT / "tests/match_patterns/compat.py",
        )},
        "entries": entries,
        "files": files,
        "cases": len(observations),
        "start_accepted": accepted,
        "start_rejected": len(observations) - accepted,
        "failures": failures,
        "observations": {f"{path}/{profile}": result for (path, profile), result in observations.items()},
    }
    (run / "summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    if failures:
        print(f"FAIL iterator-for compatibility: {len(failures)}/{len(observations)} changed; logs={run}")
        return 1
    if check_negatives:
        negative_controls(run, observations)
    print(f"PASS iterator-for compatibility: {len(observations)} observations; logs={run}")
    return 0


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for argument in ("start", "current", "logs", "run"):
        parser.add_argument(argument, type=Path)
    parser.add_argument("--negative-controls", action="store_true")
    args = parser.parse_args()
    run = args.run.resolve() if args.run.parent != Path(".") else (args.logs / args.run).resolve()
    try:
        sys.exit(compare(args.start.resolve(), args.current.resolve(), run, args.negative_controls))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
        sys.exit(f"FAIL iterator-for compatibility: {error}; logs={run}")
