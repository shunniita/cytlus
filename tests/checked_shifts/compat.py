"""Compare the pinned checked-shifts corpus with two CLI executables."""

import argparse
from collections import Counter
import json
from pathlib import Path
import re
import subprocess
import sys
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
START = "1d2ed3b00c85f772806dc24e3e63954eeec40bfb"
PROFILES = ["hosted", "freestanding"]
INVENTORY = Path(__file__).with_name("compat") / "inventory.json"
LOGS = ROOT / "target/test-logs/checked-shifts"
sys.path.insert(0, str(ROOT / "tests"))
from match_patterns.compat import assert_compatible, digest, expect_failure, load_result, run_compiler, save_result
from match_patterns.freeze_inventory import git


def write_json(path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")


def verify_start(record_path, executable):
    record = json.loads(record_path.read_bytes())["start"]
    if record["commit"] != START or not executable.samefile(record["executable"]):
        raise ValueError("start build record does not match the pinned commit and selected executable")
    if digest(executable.read_bytes()) != record["sha256"].lower():
        raise ValueError("start executable SHA-256 does not match the build record")
    return record


def stage(inventory, run):
    if inventory["start_commit"] != START or inventory["profiles"] != PROFILES:
        raise ValueError("inventory does not match the pinned commit and profiles")
    counts = Counter(case["kind"] for case in inventory["entries"])
    if not counts or counts != inventory["counts"]:
        raise ValueError(f"inventory count mismatch: {counts} != {inventory['counts']}")
    for number, case in enumerate(inventory["entries"], 1):
        directory = run / "i" / f"{number:03}"
        if case["entry"] not in case["files"] or not case["entry"].endswith(".cyt"):
            raise ValueError(f"entry missing from inventory files: {case['origin']}")
        for name, pinned in case["files"].items():
            if not re.fullmatch(r"(?:[\w.-]+/)*[\w.-]+\.(?:cyt|c)", name, re.ASCII) or (
                {"..", "."} & set(name.split("/"))
            ):
                raise ValueError(f"invalid inventory path: {name}")
            if "source" in pinned:
                if pinned["source"] != name:
                    raise ValueError(f"source must keep its original relative path: {name}")
                data = git(ROOT, "show", f"{START}:{name}")
            else:
                data = pinned["text"].encode("utf-8")
            if digest(data) != pinned["sha256"]:
                raise ValueError(f"input hash mismatch: {case['origin']} ({name})")
            target = directory / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
        yield number, directory, case["entry"]


def flip_first(data):
    return bytes([data[0] ^ 1]) + data[1:]


def negative_controls(run, accepted, rejected):
    accepted_case, accepted_dir, success = accepted
    rejected_case, rejected_dir, failure = rejected
    controls = (
        ("exit", accepted_case, success, (1, success[1], success[2]), "exit code changed:"),
        ("c", accepted_case, success, (0, flip_first(success[1]), success[2]), "generated C differs:"),
        ("stderr", rejected_case, failure, (1, failure[1], flip_first(failure[2])), "diagnostics differ:"),
    )
    evidence = {}
    for label, case, original, changed, message in controls:
        directory = run / "n" / label
        save_result(directory, changed)
        expect_failure(message, assert_compatible, case, original, changed)
        evidence[label] = {"case": case, "mismatch": message.removesuffix(":")}
    for case, directory, original in (accepted, rejected):
        assert_compatible(case, original, load_result(directory))
    write_json(run / "n" / "summary.json", {"detected": evidence, "originals_match": True})
    print("PASS negative controls (3/3 detected; original observations match)")


def compare(args, run):
    record = verify_start(args.build_record, args.start)
    inventory_bytes = INVENTORY.read_bytes()
    inventory = json.loads(inventory_bytes)
    inputs = list(stage(inventory, run))
    write_json(run / "run.json", {
        "start": record,
        "current": {"executable": str(args.current), "sha256": digest(args.current.read_bytes())},
        "build_record": str(args.build_record.resolve()),
        "inventory_sha256": digest(inventory_bytes),
        "inputs": {f"{number:03}": str(directory.relative_to(run)) for number, directory, _ in inputs},
        "profile_args": {"hosted": [], "freestanding": ["--freestanding"]},
        "argv": sys.argv,
    })
    (run / "inventory.json").write_bytes(inventory_bytes)
    counts = {profile: Counter() for profile in PROFILES}
    controls = {}
    for number, directory, entry in inputs:
        for profile in PROFILES:
            case = (f"{number:03}/{entry}", profile)
            path = run / f"{number:03}" / profile[0]
            old = run_compiler(args.start, directory, entry, profile)
            save_result(path / "s", old)
            new = run_compiler(args.current, directory, entry, profile)
            save_result(path / "c", new)
            assert_compatible(case, old, new)
            counts[profile][old[0]] += 1
            controls.setdefault(old[0], (case, path / "c", new))
    summary = {
        profile: {"accepted": codes[0], "rejected": codes[1]} for profile, codes in counts.items()
    }
    for profile, codes in counts.items():
        if not codes[0] or not codes[1] or codes.total() != len(inputs):
            raise ValueError(f"incomplete observations for {profile}: {summary[profile]}")
    if args.check_negative_controls:
        negative_controls(run, controls[0], controls[1])
    write_json(run / "summary.json", summary)
    print(f"PASS {len(inputs) * len(PROFILES)} comparisons: {summary}; logs={run}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--start", type=Path, required=True)
    parser.add_argument("--current", type=Path, required=True)
    parser.add_argument("--logs", type=Path, default=LOGS)
    parser.add_argument("--build-record", type=Path, required=True,
                        help="compiler-builds.json from build_start.ps1 or the design's build procedure")
    parser.add_argument("--check-negative-controls", action="store_true")
    args = parser.parse_args()
    args.start = args.start.resolve(strict=True)
    args.current = args.current.resolve(strict=True)
    run = args.logs.resolve() / f"c-{uuid4().hex[:8]}"
    run.mkdir(parents=True)
    try:
        compare(args, run)
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        (run / "error.log").write_text(str(error) + "\n", encoding="utf-8")
        print(f"FAIL {error}; logs={run}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
