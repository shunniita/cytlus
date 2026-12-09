"""Compare arithmetic-bounds CLI observations against the pinned start compiler."""

import argparse
from itertools import product
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
START = "0ef51c8f2b240a118cbd718d808b0d52c53fa862"
PROFILES = ("hosted", "freestanding")
INVENTORY = Path(__file__).with_name("compat") / "inventory.json"
EXPECTATIONS = INVENTORY.with_name("expectations.json")

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "tests/match_patterns"))
from compat import (
    assert_compatible, baseline, digest, expect_failure, load_result, result_directory, result_hashes,
    run_compiler, save_result, stage_inputs,
)


def merge_inventory(entries, files, incoming_entries, incoming_files):
    used = {path for entry, support in incoming_entries.items() for path in (entry, *support)}
    if used != incoming_files.keys():
        raise ValueError("inventory must cover exactly its entry and support files")
    for entry, support in incoming_entries.items():
        if entry in entries and sorted(entries[entry]) != sorted(support):
            raise ValueError(f"conflicting support files for {entry}")
    for path, hashes in incoming_files.items():
        if path in files and files[path] != hashes:
            raise ValueError(f"conflicting input hashes for {path}")
    entries.update(incoming_entries)
    files.update(incoming_files)


def read_inventory(data):
    inventory = json.loads(data)
    if inventory["start_commit"] != START or inventory["profiles"] != list(PROFILES):
        raise ValueError("incorrect start commit or profiles")
    entries, files, hashes = {}, {}, {}
    for path in inventory["imports"]:
        source = subprocess.check_output(["git", "show", f"{START}:{path}"], cwd=ROOT)
        hashes[path] = digest(source)
        imported = json.loads(source)
        merge_inventory(entries, files, imported["entries"], imported["files"])
    merge_inventory(entries, files, inventory["entries"], inventory["files"])
    return entries, files, hashes, set(inventory["versioned"])


def read_expectations(data, entries, versioned):
    expectations = json.loads(data)
    if not versioned <= expectations.keys() <= entries.keys():
        raise ValueError("expectations must refer to registered inputs and cover all versioned inputs")
    cases = {}
    for entry, record in expectations.items():
        profiles = record["profiles"]
        is_versioned = entry in versioned
        if profiles.keys() != set(PROFILES) or (is_versioned and not record.get("reason")):
            raise ValueError(f"expectation must cover both profiles and explain any change: {entry}")
        expected_keys = {"start", "current"} if is_versioned else {"start"}
        for profile, expected in profiles.items():
            if expected.keys() != expected_keys:
                raise ValueError(f"invalid expected versions: {entry} [{profile}]")
            if is_versioned and expected["current"] is None:
                raise ValueError(f"current expectation is missing: {entry} [{profile}]")
            cases[entry, profile] = expected
    return cases


def check_observation(case, version, result, expected):
    if expected["exit_code"] == 0:
        code, stdout, stderr = result
        matches = code == 0 and stdout and not stderr and digest(stdout) == expected["generated_c_sha256"]
    elif expected["exit_code"] == 1:
        matches = result == (1, b"", expected["stderr"].encode("utf-8"))
    else:
        raise ValueError(f"invalid expected exit code: {expected['exit_code']}")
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


def negative_controls(run, old_results, versioned):
    controls = {}
    for label, code, stream, message in (
        ("changed-C", 0, 1, "generated C differs:"),
        ("changed-diagnostic", 1, 2, "diagnostics differ:"),
    ):
        case, old = next(
            (case, result) for case, result in old_results.items()
            if result[0] == code and result[stream] and case[0] not in versioned
            and (code == 0 or not result[1])
        )
        current = result_directory(run / "current", case)
        original = load_result(current)
        changed = list(original)
        data = changed[stream]
        changed[stream] = bytes([data[0] ^ 1]) + data[1:]
        mutated = result_directory(run / "negative-controls" / label, case)
        save_result(mutated, tuple(changed))
        changed = load_result(mutated)
        expect_failure(message, assert_compatible, case, old, changed)
        assert_compatible(case, old, load_result(current))
        controls[code] = case, old, changed
    print("PASS arithmetic-bounds negative controls (2/2 detected; originals match)")

    accepted_case, accepted, changed_c = controls[0]
    rejected_case, rejected, changed_diagnostic = controls[1]
    accepted_oracle = {"exit_code": 0, "generated_c_sha256": digest(accepted[1])}
    rejected_oracle = {"exit_code": 1, "stderr": rejected[2].decode("utf-8")}
    for case, old, new, altered, expected in (
        (accepted_case, accepted, rejected, changed_diagnostic,
         {"start": accepted_oracle, "current": rejected_oracle}),
        (rejected_case, rejected, accepted, changed_c,
         {"start": rejected_oracle, "current": accepted_oracle}),
    ):
        expect_failure("exit code changed:", assert_compatible, case, old, new)
        expect_failure("current observation differs:", compare_case, case, old, old, expected)
        expect_failure("current observation differs:", compare_case, case, old, altered, expected)
        compare_case(case, old, new, expected)
    print("PASS arithmetic-bounds versioned controls (exit code, generated C, diagnostics)")


def compare(start, current, logs, run, check_negatives, smoke):
    if start.samefile(current):
        raise ValueError("start and current must be distinct executables")
    if sys.platform == "win32":
        logs, run = (Path("\\\\?\\" + str(path).removeprefix("\\\\?\\")) for path in (logs, run))
    inventory_bytes = INVENTORY.read_bytes()
    expectations_bytes = EXPECTATIONS.read_bytes()
    entries, files, import_hashes, versioned = read_inventory(inventory_bytes)
    expectations = read_expectations(expectations_bytes, entries, versioned)
    if smoke:
        entries = {
            path: entries[path] for path in (
                "examples/hello.cyt",
                "tests/match_patterns/compat/docs/tagged_unions/nonexhaustive/main.cyt",
            )
        }
        files = {path: files[path] for entry, support in entries.items() for path in (entry, *support)}
    cases = list(product(entries, PROFILES))
    run.mkdir(parents=True, exist_ok=False)
    inputs = run / "inputs"
    stage_inputs(ROOT, files, inputs)
    compiler_hashes = {"start": digest(start.read_bytes()), "current": digest(current.read_bytes())}
    identity = {
        "start_commit": START,
        "inventory_sha256": digest(inventory_bytes),
        "expectations_sha256": digest(expectations_bytes),
        "import_sha256": import_hashes,
        "files": files,
        "runner_sha256": digest(Path(__file__).read_bytes()),
        "helper_sha256": digest((ROOT / "tests/match_patterns/compat.py").read_bytes()),
        "start_compiler_sha256": compiler_hashes["start"],
    }
    old_results = baseline(logs / "compat-baseline", identity, cases, str(start), inputs)
    observations, failures = {}, []
    for case, old in old_results.items():
        path, profile = case
        new = run_compiler(str(current), inputs, path, profile)
        save_result(result_directory(run / "start", case), old)
        save_result(result_directory(run / "current", case), new)
        observations[f"{path}/{profile}"] = {"start": result_hashes(old), "current": result_hashes(new)}
        try:
            compare_case(case, old, new, expectations.get(case, {}))
        except ValueError as error:
            failures.append(str(error))
            print(f"FAIL {error}")

    stage_inputs(ROOT, files)
    stage_inputs(inputs, files)
    if INVENTORY.read_bytes() != inventory_bytes or EXPECTATIONS.read_bytes() != expectations_bytes:
        raise ValueError("inventory or expectations changed during comparison")
    if [digest(exe.read_bytes()) for exe in (start, current)] != list(compiler_hashes.values()):
        raise ValueError("compiler changed during comparison")
    accepted = sum(result[0] == 0 for result in old_results.values())
    summary = {
        "identity": identity,
        "argv": sys.argv,
        "start_executable": str(start),
        "current_executable": str(current),
        "current_compiler_sha256": compiler_hashes["current"],
        "compiler_cwd": str(inputs),
        "compiler_arguments": {"hosted": ["<entry>"], "freestanding": ["--freestanding", "<entry>"]},
        "entries": entries,
        "versioned_entries": sorted(versioned),
        "cases": len(cases),
        "accepted": accepted,
        "rejected": len(cases) - accepted,
        "failures": failures,
        "observations": observations,
    }
    (run / "summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    if failures:
        return 1
    if smoke and (accepted != len(PROFILES) or len(cases) - accepted != len(PROFILES)):
        raise ValueError("smoke test requires one accepted and one rejected entry per profile")
    if check_negatives:
        negative_controls(run, old_results, versioned)
    print(
        f"PASS arithmetic-bounds compatibility: {len(cases)} cases, "
        f"start accepted={accepted}, rejected={len(cases) - accepted}; logs={run}"
    )
    return 0


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for argument in ("start", "current", "logs", "run"):
        parser.add_argument(argument, type=lambda path: Path(path).resolve())
    parser.add_argument("--negative-controls", action="store_true")
    parser.add_argument("--smoke", action="store_true")
    args = parser.parse_args()
    try:
        sys.exit(compare(
            args.start, args.current, args.logs, args.run,
            args.negative_controls, args.smoke,
        ))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
        sys.exit(f"FAIL arithmetic-bounds compatibility: {error}; logs={args.run}")
