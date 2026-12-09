"""Compare associated-functions CLI observations against the pinned start compiler."""

import argparse
from itertools import product
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
START = "0582f2fae2df50e94b453ce927086d46b4339ab4"
PROFILES = ("hosted", "freestanding")
BASE_INVENTORIES = (
    "tests/match_patterns/compat/inventory.json",
    "tests/method_syntax/compat/inventory.json",
)
EXTRA_INVENTORY = Path(__file__).with_name("compat") / "inventory.json"

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "tests/match_patterns"))
from compat import (
    assert_compatible, baseline, digest, expect_failure, load_result, result_directory,
    result_hashes, run_compiler, save_result, stage_inputs,
)


def check_observation(case, version, result, expected):
    code = expected["exit_code"]
    if code == 0:
        observed_code, stdout, stderr = result
        matches = (
            observed_code == 0 and stdout and not stderr
            and digest(stdout) == expected["generated_c_sha256"]
        )
    elif code == 1:
        matches = result == (1, b"", expected["stderr"].encode("utf-8"))
    else:
        raise ValueError(f"invalid expected exit code: {code}")
    if not matches:
        path, profile = case
        raise ValueError(f"{version} observation differs: {path} [{profile}]")


def compare_case(case, old, new, expected):
    if "start" in expected:
        check_observation(case, "start", old, expected["start"])
    if "current" in expected:
        check_observation(case, "current", new, expected["current"])
    else:
        assert_compatible(case, old, new)


def negative_controls(run, results, exceptions):
    for label, code, stream, message in (
        ("changed-C", 0, 1, "generated C differs:"),
        ("changed-diagnostic", 1, 2, "diagnostics differ:"),
    ):
        case, old = next(
            (case, result) for case, result in results.items()
            if result[0] == code and result[stream] and case not in exceptions
        )
        original = load_result(result_directory(run / "current", case))
        changed = list(original)
        data = changed[stream]
        changed[stream] = bytes([data[0] ^ 1]) + data[1:]
        mutated = result_directory(run / "negative-controls" / label, case)
        save_result(mutated, tuple(changed))
        expect_failure(message, assert_compatible, case, old, load_result(mutated))
        assert_compatible(case, old, original)
    print("PASS associated-functions negative controls (2/2 detected; originals match)")

    for profile in PROFILES:
        accepted_case, accepted = next(
            (case, versions["start"]) for case, versions in exceptions.items()
            if case[1] == profile and versions["start"]["exit_code"] == 0
        )
        rejected_case, rejected = next(
            (case, versions["start"]) for case, versions in exceptions.items()
            if case[1] == profile and versions["start"]["exit_code"] == 1
        )
        old_c, old_error = results[accepted_case], results[rejected_case]
        compare_case(accepted_case, old_c, old_error, {"start": accepted, "current": rejected})
        acceptance = {"start": rejected, "current": accepted}
        compare_case(rejected_case, old_error, old_c, acceptance)
        code, stdout, stderr = old_c
        changed_c = bytes([stdout[0] ^ 1]) + stdout[1:]
        expect_failure(
            "current observation differs:", compare_case,
            rejected_case, old_error, (code, changed_c, stderr), acceptance,
        )
    print("PASS associated-functions exception controls (0 -> 1, 1 -> 0, changed C)")


def merge_inventory(entries, files, inventory):
    new_entries, new_files = inventory["entries"], inventory["files"]
    used = {path for entry, support in new_entries.items() for path in (entry, *support)}
    if used != new_files.keys():
        raise ValueError("inventory must cover exactly its entry and support files")
    for entry, support in new_entries.items():
        if entry in entries and sorted(entries[entry]) != sorted(support):
            raise ValueError(f"conflicting support files for {entry}")
    for path, hashes in new_files.items():
        if path in files and files[path] != hashes:
            raise ValueError(f"conflicting input hashes for {path}")
    entries.update(new_entries)
    files.update(new_files)


def read_inventories(extra_bytes):
    entries, files, hashes = {}, {}, {}
    for path in BASE_INVENTORIES:
        data = subprocess.check_output(["git", "show", f"{START}:{path}"], cwd=ROOT)
        hashes[path] = digest(data)
        inventory = json.loads(data)
        if inventory.get("profiles", list(PROFILES)) != list(PROFILES) or not inventory["entries"]:
            raise ValueError(f"invalid start inventory: {path}")
        merge_inventory(entries, files, inventory)
    extra = json.loads(extra_bytes)
    merge_inventory(entries, files, extra)
    exceptions = {}
    for entry, exception in extra["exceptions"].items():
        profiles = exception["profiles"]
        if entry not in extra["entries"] or not exception["reason"] or profiles.keys() != set(PROFILES):
            raise ValueError(f"exception must have a reason and both profiles: {entry}")
        for profile, versions in profiles.items():
            if versions.keys() not in ({"start"}, {"start", "current"}):
                raise ValueError(f"invalid expected versions: {entry} [{profile}]")
            exceptions[entry, profile] = versions
    return entries, files, hashes, exceptions


def compare(start, current, logs, run, check_negatives):
    if start.samefile(current):
        raise ValueError("start and current must be distinct executables")
    if sys.platform == "win32":
        logs, run = (Path("\\\\?\\" + str(path).removeprefix("\\\\?\\")) for path in (logs, run))
    extra_bytes = EXTRA_INVENTORY.read_bytes()
    entries, files, inventory_hashes, exceptions = read_inventories(extra_bytes)
    cases = list(product(entries, PROFILES))
    run.mkdir(parents=True, exist_ok=False)
    inputs = run / "inputs"
    stage_inputs(ROOT, files, inputs)
    current_sha256 = digest(current.read_bytes())
    identity = {
        "format": 1,
        "start_commit": START,
        "inventory_sha256": inventory_hashes,
        "extra_inventory_sha256": digest(extra_bytes),
        "files": files,
        "runner_sha256": digest(Path(__file__).read_bytes()),
        "helper_sha256": digest((ROOT / "tests/match_patterns/compat.py").read_bytes()),
        "start_compiler_sha256": digest(start.read_bytes()),
    }
    cache = logs / "compat-baseline"
    old_results = baseline(cache, identity, cases, str(start), inputs)
    accepted = sum(result[0] == 0 for result in old_results.values())
    failures, observations = [], {}
    for case, old in old_results.items():
        path, profile = case
        new = run_compiler(str(current), inputs, path, profile)
        save_result(result_directory(run / "start", case), old)
        save_result(result_directory(run / "current", case), new)
        observations[f"{path}/{profile}"] = {"start": result_hashes(old), "current": result_hashes(new)}
        try:
            compare_case(case, old, new, exceptions.get(case, {}))
        except ValueError as error:
            failures.append(str(error))
            print(f"FAIL {error}")

    stage_inputs(ROOT, files)
    stage_inputs(inputs, files)
    if EXTRA_INVENTORY.read_bytes() != extra_bytes:
        raise ValueError("extra inventory changed during comparison")
    if (digest(start.read_bytes()), digest(current.read_bytes())) != (
        identity["start_compiler_sha256"], current_sha256
    ):
        raise ValueError("compiler changed during comparison")
    summary = {
        "identity": identity,
        "argv": sys.argv,
        "start_executable": str(start),
        "current_executable": str(current),
        "current_compiler_sha256": current_sha256,
        "compiler_cwd": str(inputs),
        "compiler_arguments": {"hosted": ["<entry>"], "freestanding": ["--freestanding", "<entry>"]},
        "start_cache": str(cache),
        "entries": entries,
        "exception_observations": len(exceptions),
        "cases": len(cases),
        "accepted": accepted,
        "rejected": len(cases) - accepted,
        "failures": failures,
        "observations": observations,
    }
    (run / "summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    if failures:
        print(f"FAIL associated-functions compatibility: {len(failures)}/{len(cases)} changed; logs={run}")
        return 1
    if check_negatives:
        negative_controls(run, old_results, exceptions)
    print(
        f"PASS associated-functions compatibility: {len(cases)} cases, "
        f"start accepted={accepted}, rejected={len(cases) - accepted}; logs={run}"
    )
    return 0


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for argument in ("start", "current", "logs", "run"):
        parser.add_argument(argument, type=lambda path: Path(path).resolve())
    parser.add_argument("--negative-controls", action="store_true")
    args = parser.parse_args()
    try:
        sys.exit(compare(args.start, args.current, args.logs, args.run, args.negative_controls))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
        sys.exit(f"FAIL associated-functions compatibility: {error}; logs={args.run}")
