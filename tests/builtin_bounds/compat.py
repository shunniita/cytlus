"""Compare builtin-bounds CLI observations against the pinned start compiler."""

import argparse
from itertools import product
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
START = "61b590ae6ca40a9a3d5b04c12a0affe8f99c8c06"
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
    result_hashes, run_compiler, run_negative_controls, save_result, stage_inputs,
)


def check_observation(case, version, result, expected):
    code, stdout, stderr = result
    expected_stdout = (
        expected["generated_c_sha256"] if expected["exit_code"] == 0
        else digest(expected["stdout"].encode("utf-8"))
    )
    if (code, digest(stdout), stderr) != (
        expected["exit_code"], expected_stdout, expected["stderr"].encode("utf-8")
    ):
        path, profile = case
        raise ValueError(f"{version} observation differs: {path} [{profile}]")


def compare_case(case, old, new, expected):
    if "start" in expected:
        check_observation(case, "start", old, expected["start"])
    if "current" in expected:
        check_observation(case, "current", new, expected["current"])
    else:
        assert_compatible(case, old, new)


def negative_controls(run, results, files, inputs, expectations):
    run_negative_controls(run, results, files, inputs)
    case, old = next(
        (case, result) for case, result in results.items()
        if result[0] == 1 and case not in expectations
    )
    directory = result_directory(run / "negative-controls" / "changed-diagnostic", case)
    save_result(directory, load_result(result_directory(run / "current", case)))
    stderr = directory / "stderr.log"
    original = stderr.read_bytes()
    try:
        stderr.write_bytes(bytes([original[0] ^ 1]) + original[1:])
        expect_failure("diagnostics differ:", compare_case, case, old, load_result(directory), {})
    finally:
        stderr.write_bytes(original)
    compare_case(case, old, load_result(directory), {})
    compare_case(case, old, load_result(result_directory(run / "current", case)), {})
    print("PASS builtin-bounds negative controls (4/4 detected; diagnostic restored)")


def read_inventories(extra_bytes):
    entries, files, hashes = {}, {}, {}
    for path in BASE_INVENTORIES:
        data = subprocess.check_output(["git", "show", f"{START}:{path}"], cwd=ROOT)
        hashes[path] = digest(data)
        inventory = json.loads(data)
        if inventory.get("profiles", list(PROFILES)) != list(PROFILES) or not inventory["entries"]:
            raise ValueError(f"invalid start inventory: {path}")
        entries.update(inventory["entries"])
        files.update(inventory["files"])

    extra = json.loads(extra_bytes)
    if entries.keys() & extra["entries"].keys() or files.keys() & extra["files"].keys():
        raise ValueError("extra inventory overlaps the start inventories")
    entries.update(extra["entries"])
    files.update(extra["files"])
    used = {path for entry, support in entries.items() for path in (entry, *support)}
    if used != files.keys():
        raise ValueError("inventories must cover all entry and support files")

    expectations = {}
    for path, profiles in extra["expectations"].items():
        if path not in extra["entries"] or profiles.keys() != set(PROFILES):
            raise ValueError(f"expected observations must cover both profiles: {path}")
        for profile, versions in profiles.items():
            if versions.keys() not in ({"start"}, {"start", "current"}):
                raise ValueError(f"invalid expected versions: {path} [{profile}]")
            expectations[path, profile] = versions
    return entries, files, hashes, expectations


def compare(start, current, logs, run, check_negatives):
    if start.samefile(current):
        raise ValueError("start and current must be distinct executables")
    if sys.platform == "win32":
        logs, run = (Path("\\\\?\\" + str(path).removeprefix("\\\\?\\")) for path in (logs, run))
    extra_bytes = EXTRA_INVENTORY.read_bytes()
    entries, files, inventory_hashes, expectations = read_inventories(extra_bytes)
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
        save_result(result_directory(run / "current", case), new)
        observations[f"{path}/{profile}"] = {"start": result_hashes(old), "current": result_hashes(new)}
        try:
            compare_case(case, old, new, expectations.get(case, {}))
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
        "cases": len(cases),
        "accepted": accepted,
        "rejected": len(cases) - accepted,
        "failures": failures,
        "observations": observations,
    }
    (run / "summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    if failures:
        print(f"FAIL builtin-bounds compatibility: {len(failures)}/{len(cases)} changed; logs={run}")
        return 1
    if check_negatives:
        negative_controls(run, old_results, files, inputs, expectations)
        stage_inputs(ROOT, files)
        stage_inputs(inputs, files)
    print(
        f"PASS builtin-bounds compatibility: {len(cases)} cases, "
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
        sys.exit(f"FAIL builtin-bounds compatibility: {error}; logs={args.run}")
