"""Compare slice-free CLI observations against the pinned start compiler."""

import argparse
from itertools import product
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
START = "4afe3f5273c423cea2320e55651f42321edf42e5"
PROFILES = ("hosted", "freestanding")
EXTRA = {
    "fixed_reference": (0, "a33a5b5d595651a59e8f7efc33aa2c134f9962e24644a399f512bddda14d62f7"),
    "fixed_reference_length_mismatch": (1, "7af116a9bc7912b081b95a0003d6d4d13cf730bd31518fb6ed1b5e3d59b48a18"),
    "array_value_generic": (0, "3033de9f2b29e353bf3092890e35e549eb4d4489b5f021ac9f1c6bf1fb3abe60"),
    "reference_order": (0, "339516d120b2aac5753c5570744815ac691dd44bfd38cf019a52dc8908e2a5de"),
    "string_index": (0, "c5f1330f1a3f4d11995e9721fd9798e138d261e64e2f0c55a3c909490070e16d"),
    "fixed_reference_syntax": (1, "d241c145be34ef55c012eb1c4c24d362a7e9818dbe6ebc5b5dcae7f85af75a6b"),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "tests/match_patterns"))
from compat import (
    assert_compatible, baseline, digest, result_directory, result_hashes,
    run_compiler, run_negative_controls, save_result, stage_inputs,
)


def compare(start, current, logs, run, negative_controls):
    if sys.platform == "win32":
        logs = Path("\\\\?\\" + str(logs).removeprefix("\\\\?\\"))
        run = Path("\\\\?\\" + str(run).removeprefix("\\\\?\\"))
    inventory_bytes = subprocess.check_output(
        ["git", "show", f"{START}:tests/match_patterns/compat/inventory.json"], cwd=ROOT
    )
    inventory = json.loads(inventory_bytes)
    files, entries = inventory["files"], inventory["entries"]
    if inventory["profiles"] != list(PROFILES) or not entries:
        raise ValueError("inventory must contain hosted and freestanding entries")
    used = {path for entry, support in entries.items() for path in (entry, *support)}
    if used != files.keys():
        raise ValueError("inventory file hashes do not match entries and support files")
    for name, (_, expected_hash) in EXTRA.items():
        path = f"tests/readonly_array_slices/compat/{name}.cyt"
        data = (ROOT / path).read_bytes().replace(b"\r\n", b"\n")
        if digest(data) != expected_hash:
            raise ValueError(f"input hash mismatch: {path}")
        files[path] = [expected_hash, digest((ROOT / path).read_bytes())]
        entries[path] = []
    cases = list(product(entries, PROFILES))
    run.mkdir(parents=True, exist_ok=False)
    inputs = run / "inputs"
    stage_inputs(ROOT, files, inputs)
    current_sha256 = digest(current.read_bytes())
    identity = {
        "format": 1,
        "start_commit": START,
        "inventory_sha256": digest(inventory_bytes),
        "files": files,
        "runner_sha256": digest(Path(__file__).read_bytes()),
        "helper_sha256": digest((ROOT / "tests/match_patterns/compat.py").read_bytes()),
        "start_compiler_sha256": digest(start.read_bytes()),
    }
    old_results = baseline(logs / "compat-baseline", identity, cases, str(start), inputs)
    accepted = sum(result[0] == 0 for result in old_results.values())
    if not 0 < accepted < len(cases):
        raise ValueError("baseline must contain accepted and rejected inputs")
    failures, observations = [], {}
    for case, old in old_results.items():
        path, profile = case
        if path.startswith("tests/readonly_array_slices/compat/"):
            if old[0] != EXTRA[Path(path).stem][0]:
                raise ValueError(f"unexpected start acceptance: {path} [{profile}]")
        new = run_compiler(str(current), inputs, *case)
        save_result(result_directory(run / "current", case), new)
        observations[f"{path}/{profile}"] = result_hashes(new)
        try:
            assert_compatible(case, old, new)
        except ValueError as error:
            failures.append(str(error))
            print(f"FAIL {error}")
    stage_inputs(ROOT, files)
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
        "cases": len(cases), "accepted": accepted, "rejected": len(cases) - accepted,
        "failures": failures, "observations": observations,
    }
    (run / "summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    if failures:
        print(f"FAIL readonly-array-slices compatibility: {len(failures)}/{len(cases)} changed; logs={run}")
        return 1
    if negative_controls:
        run_negative_controls(run, old_results, files, inputs)
    print(
        f"PASS readonly-array-slices compatibility: {len(cases)} cases, "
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
        sys.exit(f"FAIL readonly-array-slices compatibility: {error}; logs={args.run}")
