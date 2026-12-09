"""Compare method-syntax CLI observations against the pinned start compiler."""

import argparse
from itertools import product
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
START = "e67b4f849d4aa6b2fad525025d009662e771d807"
PROFILES = ("hosted", "freestanding")
BASE_INVENTORY = "tests/match_patterns/compat/inventory.json"
EXTRA_INVENTORY = Path(__file__).with_name("compat") / "inventory.json"

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "tests/match_patterns"))
from compat import (
    assert_compatible, baseline, digest, expect_failure, load_result,
    result_directory, result_hashes, run_compiler, save_result, stage_inputs,
)


def compare_case(case, old, new, specialization):
    path, profile = case
    if path != specialization["path"]:
        assert_compatible(case, old, new)
        return
    for version, result in (("start", old), ("current", new)):
        expected = (1, b"", specialization[f"{version}_stderr"].encode("utf-8"))
        if result != expected:
            raise ValueError(f"{version} specialization rejection differs: {path} [{profile}]")


def negative_controls(run, results, specialization):
    for label, code, stream, message in (
        ("changed-C", 0, 1, "generated C differs:"),
        ("changed-diagnostic", 1, 2, "diagnostics differ:"),
    ):
        case, old = next(
            (case, result) for case, result in results.items()
            if result[0] == code and result[stream] and case[0] != specialization["path"]
        )
        changed = list(load_result(result_directory(run / "current", case)))
        data = changed[stream]
        changed[stream] = bytes([data[0] ^ 1]) + data[1:]
        save_result(result_directory(run / "negative-controls" / label, case), tuple(changed))
        mutated = load_result(result_directory(run / "negative-controls" / label, case))
        expect_failure(message, compare_case, case, old, mutated, specialization)
        restored = load_result(result_directory(run / "current", case))
        compare_case(case, old, restored, specialization)
    print("PASS method-syntax negative controls (2/2 detected; originals match)")


def compare(start, current, logs, run, check_negatives):
    if start.samefile(current):
        raise ValueError("start and current must be distinct executables")
    if sys.platform == "win32":
        logs, run = (Path("\\\\?\\" + str(path).removeprefix("\\\\?\\")) for path in (logs, run))
    base_bytes = subprocess.check_output(["git", "show", f"{START}:{BASE_INVENTORY}"], cwd=ROOT)
    extra_bytes = EXTRA_INVENTORY.read_bytes()
    base, extra = json.loads(base_bytes), json.loads(extra_bytes)
    if base["profiles"] != list(PROFILES) or not base["entries"]:
        raise ValueError("start inventory must contain hosted and freestanding entries")
    if base["entries"].keys() & extra["entries"].keys() or base["files"].keys() & extra["files"].keys():
        raise ValueError("extra inventory overlaps the start inventory")
    entries, files = base["entries"] | extra["entries"], base["files"] | extra["files"]
    used = {path for entry, support in entries.items() for path in (entry, *support)}
    if used != files.keys() or extra["specialization"]["path"] not in entries:
        raise ValueError("inventories must cover all entry and support files, including specialization")
    cases = list(product(entries, PROFILES))

    run.mkdir(parents=True, exist_ok=False)
    inputs = run / "inputs"
    stage_inputs(ROOT, files, inputs)
    current_sha256 = digest(current.read_bytes())
    identity = {
        "format": 1,
        "start_commit": START,
        "inventory_sha256": digest(base_bytes),
        "extra_inventory_sha256": digest(extra_bytes),
        "files": files,
        "runner_sha256": digest(Path(__file__).read_bytes()),
        "helper_sha256": digest((ROOT / "tests/match_patterns/compat.py").read_bytes()),
        "start_compiler_sha256": digest(start.read_bytes()),
    }
    old_results = baseline(logs / "compat-baseline", identity, cases, str(start), inputs)
    accepted = sum(result[0] == 0 for result in old_results.values())
    failures, observations = [], {}
    for case, old in old_results.items():
        path, profile = case
        new = run_compiler(str(current), inputs, path, profile)
        save_result(result_directory(run / "current", case), new)
        observations[f"{path}/{profile}"] = {"start": result_hashes(old), "current": result_hashes(new)}
        try:
            compare_case(case, old, new, extra["specialization"])
        except ValueError as error:
            failures.append(str(error))
            print(f"FAIL {error}")

    stage_inputs(ROOT, files)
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
        "cases": len(cases),
        "accepted": accepted,
        "rejected": len(cases) - accepted,
        "failures": failures,
        "observations": observations,
    }
    (run / "summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    if failures:
        print(f"FAIL method-syntax compatibility: {len(failures)}/{len(cases)} changed; logs={run}")
        return 1
    if check_negatives:
        negative_controls(run, old_results, extra["specialization"])
    print(
        f"PASS method-syntax compatibility: {len(cases)} cases, "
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
        sys.exit(f"FAIL method-syntax compatibility: {error}; logs={args.run}")
