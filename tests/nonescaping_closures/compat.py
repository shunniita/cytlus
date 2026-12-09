"""Freeze closure-free CLI behavior; compare raw observations in both profiles."""

import argparse
from itertools import product
import json
from pathlib import Path
import platform
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
START = "15de0ddb55024b60f6fa8f13e2ad9bba2ae5bd20"
INVENTORY = Path(__file__).with_name("compat") / "inventory.json"
PROFILES = ("hosted", "freestanding")

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "tests/match_patterns"))
from compat import (
    assert_compatible, baseline, digest, load_result, result_directory,
    result_hashes, run_compiler, save_result, stage_inputs,
)


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8")


def native_path(path):
    value = str(path)
    if value.startswith("\\\\?\\UNC\\"):
        return Path("\\\\" + value[8:])
    return Path(value.removeprefix("\\\\?\\"))


def storage_path(path):
    if sys.platform != "win32":
        return path
    value = str(native_path(path))
    return Path("\\\\?\\UNC\\" + value[2:] if value.startswith("\\\\") else "\\\\?\\" + value)


def read_inventory():
    frozen = json.loads(INVENTORY.read_bytes())
    if frozen["start_commit"] != START:
        raise ValueError("frozen inventory start commit mismatch")
    inherited_bytes = subprocess.check_output(
        ["git", "show", f"{START}:tests/match_patterns/compat/inventory.json"], cwd=ROOT
    )
    if digest(inherited_bytes) != frozen["inherited_inventory_sha256"]:
        raise ValueError("inherited inventory hash mismatch")
    inherited = json.loads(inherited_bytes)
    files, entries = inherited["files"], inherited["entries"]
    if inherited["profiles"] != list(PROFILES):
        raise ValueError("inherited inventory must cover both profiles")
    files.update(frozen["files"])
    entries.update(frozen["entries"])
    used = {path for entry, support in entries.items() for path in (entry, *support)}
    if not entries or used != files.keys():
        raise ValueError("inventory files must exactly cover entries and support")
    return frozen, files, entries


def check(run):
    run = storage_path(run)
    plan = json.loads((run / "plan.json").read_bytes())
    _, _, entries = read_inventory()
    if plan["cases"] != [list(case) for case in product(entries, PROFILES)]:
        raise ValueError("comparison plan does not cover the complete frozen inventory")
    if not re.fullmatch(r"baseline/[a-f0-9]{32}", plan["reference"]):
        raise ValueError("invalid baseline generation path")
    failures, observations = [], {}
    reference = run / plan["reference"]
    for path, profile in plan["cases"]:
        case = path, profile
        old = load_result(result_directory(reference, case))
        new = load_result(result_directory(run / "current", case))
        observations[f"{path}/{profile}"] = result_hashes(new)
        try:
            assert_compatible(case, old, new)
        except ValueError as error:
            failures.append(str(error))
            print(f"FAIL {error}")
    print(f"{'FAIL' if failures else 'PASS'} nonescaping-closures compatibility: "
          f"{len(plan['cases'])} cases, {len(failures)} differences; logs={run}")
    return failures, observations


def negative_controls(run, results):
    accepted = next(case for case, result in results.items() if result[0] == 0)
    rejected = next(case for case, result in results.items() if result[0] == 1)
    controls = (
        ("changed-C", accepted, "generated.c", b"\n/* negative control */\n", b"generated C differs:"),
        ("changed-stderr", rejected, "stderr.log", b"\nnegative control\n", b"diagnostics differ:"),
        ("changed-exit", rejected, "exit.txt", b"2\n", b"corrupt compatibility observation:"),
    )
    records = []
    for name, case, filename, mutation, message in controls:
        path = result_directory(run / "current", case) / filename
        original = path.read_bytes()
        try:
            path.write_bytes(mutation if filename == "exit.txt" else original + mutation)
            command = [sys.executable, "-X", "utf8", "-B", str(Path(__file__).resolve()), "check", str(native_path(run))]
            child = subprocess.run(command, cwd=ROOT, capture_output=True, timeout=120)
            save_result(run / "negative-controls" / name, (child.returncode, child.stdout, child.stderr))
            records.append({"name": name, "argv": command, "cwd": str(ROOT), "exit": child.returncode,
                            "path": str(path.relative_to(run)), "original_sha256": digest(original),
                            "mutated_sha256": digest(path.read_bytes())})
            if child.returncode != 1 or message not in child.stdout + child.stderr:
                raise ValueError(f"negative control did not fail: {name}")
        finally:
            path.write_bytes(original)
    write_json(run / "negative-controls" / "summary.json", records)
    failures, _ = check(run)
    if failures:
        raise ValueError("restored observations did not pass")
    print("PASS actual comparison entry negative controls: 3/3 detected; restoration passed")


def compare(start, current, run, trusted_start_sha256, controls):
    frozen, files, entries = read_inventory()
    if digest(start.read_bytes()) != trusted_start_sha256.lower():
        raise ValueError("start compiler does not match --trusted-start-sha256")
    inputs = native_path(run) / "inputs"
    run = storage_path(run)
    run.mkdir(parents=True, exist_ok=False)
    stage_inputs(ROOT, files, inputs)
    cases = list(product(entries, PROFILES))
    identity = {
        "start_commit": START, "trusted_start_sha256": trusted_start_sha256.lower(),
        "start_compiler_sha256": digest(start.read_bytes()),
        "current_compiler_sha256": digest(current.read_bytes()),
        "inventory_sha256": digest(INVENTORY.read_bytes()),
        "runner_sha256": digest(Path(__file__).read_bytes()),
        "helper_sha256": digest((ROOT / "tests/match_patterns/compat.py").read_bytes()),
        "files": files, "entries": entries, "profiles": PROFILES,
        "python": sys.version, "platform": platform.platform(),
        "checkout": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT).decode().strip(),
    }
    commands = {profile: ["--freestanding", "<relative-entry>"] if profile == "freestanding"
                else ["<relative-entry>"] for profile in PROFILES}
    write_json(run / "identity.json", identity)
    write_json(run / "commands.json", {"invocation": sys.argv, "cwd": str(inputs),
               "start_executable": str(start), "current_executable": str(current),
               "argv_after_executable": commands, "entries": list(entries)})
    old_results = baseline(run / "baseline", identity, cases, str(start), inputs)
    manifest = json.loads((run / "baseline/manifest.json").read_bytes())
    accepted = sum(result[0] == 0 for result in old_results.values())
    if not 0 < accepted < len(cases):
        raise ValueError("baseline must include accepted and rejected programs")
    for case, old in old_results.items():
        path, profile = case
        if path in frozen["expected_exit"] and old[0] != frozen["expected_exit"][path]:
            raise ValueError(f"unexpected baseline exit: {path} [{profile}]: {old[0]}")
        save_result(result_directory(run / "current", case), run_compiler(str(current), inputs, *case))
    write_json(run / "plan.json", {"cases": cases, "reference": "baseline/" + manifest["generation"]})
    failures, observations = check(run)
    stage_inputs(ROOT, files)
    stage_inputs(inputs, files)
    if (digest(start.read_bytes()), digest(current.read_bytes())) != (
        identity["start_compiler_sha256"], identity["current_compiler_sha256"]
    ):
        raise ValueError("compiler changed during comparison")
    for path, key in (
        (INVENTORY, "inventory_sha256"), (Path(__file__), "runner_sha256"),
        (ROOT / "tests/match_patterns/compat.py", "helper_sha256"),
    ):
        if digest(path.read_bytes()) != identity[key]:
            raise ValueError(f"comparison implementation changed during run: {path}")
    summary = {"files": len(files), "programs": len(entries), "profiles": len(PROFILES),
               "cases": len(cases), "accepted_cases": accepted, "rejected_cases": len(cases) - accepted,
               "failures": failures, "observations": observations}
    write_json(run / "summary.json", summary)
    if failures:
        return 1
    if controls:
        negative_controls(run, old_results)
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="mode", required=True)
    execute = modes.add_parser("run")
    for name in ("start", "current", "run"):
        execute.add_argument(name, type=lambda value: Path(value).resolve())
    execute.add_argument("--trusted-start-sha256", required=True)
    execute.add_argument("--negative-controls", action="store_true")
    inspect = modes.add_parser("check")
    inspect.add_argument("run", type=lambda value: Path(value).resolve())
    args = parser.parse_args()
    if args.mode == "check":
        failures, _ = check(args.run)
        return int(bool(failures))
    return compare(args.start, args.current, args.run, args.trusted_start_sha256, args.negative_controls)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
        sys.exit(f"FAIL nonescaping-closures compatibility: {error}")
