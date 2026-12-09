"""Compare start and current CLI results on the same frozen files and arguments."""

import argparse
from collections import Counter
from hashlib import sha256
from itertools import product
import json
from pathlib import Path, PurePosixPath
import re
import runpy
import subprocess
import sys
from tempfile import mkdtemp
from zipfile import ZIP_DEFLATED, ZipFile

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
COMPAT = HERE / "compat"
START = "1d2ed3b00c85f772806dc24e3e63954eeec40bfb"
PROFILES = ["hosted", "freestanding"]

_match_patterns = runpy.run_path(str(ROOT / "tests/match_patterns/compat.py"))
assert_compatible = _match_patterns["assert_compatible"]
run_compiler = _match_patterns["run_compiler"]


def digest(data):
    return sha256(data).hexdigest()


def save(path, value):
    path.write_bytes((json.dumps(value, indent=2, ensure_ascii=False) + "\n").encode("utf-8"))


def validate_path(path):
    if not re.fullmatch(r"(?:[A-Za-z0-9_.-]+/)*[A-Za-z0-9_.-]+\.cyt", path):
        raise ValueError(f"invalid fixture path: {path}")
    if any(part in {".", ".."} for part in path.split("/")):
        raise ValueError(f"invalid fixture path: {path}")


def stage(entries, sources, folder):
    expected = set()
    paths = {}
    roots = {}
    for index, case in enumerate(entries):
        layout = case["layout"]
        if layout not in {"tree", "case"} or case["entry"] not in case["files"]:
            raise ValueError(f"invalid entry or layout: {case}")
        root = folder / ("tree" if layout == "tree" else str(index))
        roots[index] = root
        for path, signature in case["files"].items():
            validate_path(path)
            expected.add(signature)
            if signature not in sources:
                raise ValueError(f"missing input: {case['origin']} / {path}")
            destination = root / path
            previous = paths.setdefault(destination, signature)
            if previous != signature:
                raise ValueError(f"conflicting bytes for {destination}")
    if expected != sources.keys():
        raise ValueError("fixture sources do not match the inventory")
    for path, signature in paths.items():
        data = sources[signature].encode("utf-8")
        if digest(data) != signature:
            raise ValueError(f"input hash mismatch: {path}")
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    return roots, paths


def check_staged(paths):
    for path, signature in paths.items():
        if not path.is_file():
            raise ValueError(f"missing staged input: {path}")
        if digest(path.read_bytes()) != signature:
            raise ValueError(f"staged input hash mismatch: {path}")


def identity(path):
    return {"path": str(path), "sha256": digest(path.read_bytes())}


def record(archive, key, result, compiler, cwd, entry, profile):
    code, stdout, stderr = result
    flags = ["--freestanding"] if profile == "freestanding" else []
    for channel, data in (("stdout", stdout), ("stderr", stderr)):
        archive.writestr(f"{key}/{channel}", data)
    archive.writestr(f"{key}/run.json", json.dumps({
        "argv": [str(compiler), *flags, entry], "cwd": str(cwd), "exit": code,
        "stdout_sha256": digest(stdout), "stderr_sha256": digest(stderr),
    }))


def compare(args, folder):
    paths = (COMPAT / "inventory.json", COMPAT / "sources.json")
    manifest, payload = (path.read_bytes() for path in paths)
    inventory, sources = json.loads(manifest), json.loads(payload)
    compilers = {name: getattr(args, name).resolve(strict=True) for name in ("start", "current")}
    identities = {name: identity(path) for name, path in compilers.items()}
    entries = inventory["entries"]
    profiles = inventory["profiles"]
    if inventory["start_commit"] != START or profiles != PROFILES or not entries:
        raise ValueError("unexpected start commit, profiles, or empty inventory")
    differences = [case for case in entries if case["comparison"] == "intended"]
    if len(differences) != inventory["intended_difference_count"]:
        raise ValueError("intended differences do not match the inventory count")
    for case in entries:
        if case["comparison"] not in {"exact", "intended"}:
            raise ValueError(f"unknown comparison mode: {case['comparison']}")
        if case["comparison"] == "intended" and (
            not case["reason"] or set(case["expected"]) != set(PROFILES)
        ):
            raise ValueError(f"incomplete intended difference: {case['origin']}")

    save(folder / "run.json", {"argv": [sys.executable, *sys.argv], "compilers": identities,
         "start_commit": START, "head": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT)
         .decode().strip(), "sha256": {path.name: digest(data) for path, data in zip(paths, (manifest, payload))},
         "python": sys.version, "runner": identity(Path(__file__))})

    first = next(iter(entries[0]["files"].values()))
    if args.negative_control == "missing":
        sources.pop(first)
    if args.negative_control == "hash":
        sources[first] += "!"
    roots, staged = stage(entries, sources, folder / "i")
    check_staged(staged)
    counts = Counter()
    outcomes = Counter()
    failures = []
    mutated = False
    with ZipFile(folder / "start.zip", "w", compression=ZIP_DEFLATED) as old_log, \
         ZipFile(folder / "current.zip", "w", compression=ZIP_DEFLATED) as new_log:
        for index, profile in product(range(len(entries)), profiles):
            case = entries[index]
            entry, cwd = case["entry"], roots[index]
            old, new = (run_compiler(path, cwd, entry, profile) for path in compilers.values())
            key = f"{index}/{profile}"
            record(old_log, key, old, compilers["start"], cwd, entry, profile)
            record(new_log, key, new, compilers["current"], cwd, entry, profile)
            outcomes[f"{profile}:{'accepted' if old[0] == 0 else 'rejected'}"] += 1
            expected = None
            if case["comparison"] == "intended" and not args.baseline:
                expected = case["expected"][profile]
                counts["intended_checked"] += 1
            else:
                counts["exact_checked"] += 1
            if args.negative_control == "stdout" and not mutated and expected is None and new[0] == 0:
                changed = bytes([new[1][0] ^ 1]) + new[1][1:]
                (folder / "altered.stdout").write_bytes(changed)
                save(folder / "negative.json", {"key": key, "offset": 0,
                     "original_byte": new[1][0], "altered_byte": changed[0]})
                new = new[0], changed, new[2]
                mutated = True
            try:
                assert_compatible((entry, profile), old, new, expected)
            except ValueError as error:
                failures.append({"key": key, "origin": case["origin"], "error": str(error)})
                if args.negative_control == "stdout":
                    break
    if args.negative_control == "stdout" and (not mutated or not failures):
        raise ValueError("the one-byte change did not reach the comparison")
    check_staged(staged)
    if tuple(path.read_bytes() for path in paths) != (manifest, payload):
        raise ValueError("corpus changed during comparison")
    if any(identity(path) != identities[name] for name, path in compilers.items()):
        raise ValueError("compiler changed during comparison")
    save(folder / "summary.json", {"passed": not failures, "entries": len(entries),
         "by_source": Counter(case["group"] for case in entries), "counts": counts,
         "start_outcomes": outcomes, "failures": failures, "exclusions": inventory["exclusions"],
         "intended_differences": differences})
    for failure in failures:
        print(f"FAIL {failure['key']} {failure['error']}")
    print(f"{'FAIL' if failures else 'PASS'}: {len(failures)} differences, "
          f"{counts['exact_checked']} exact comparisons, {counts['intended_checked']} intended; logs={folder}")
    return int(bool(failures))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("start", type=Path)
    parser.add_argument("current", type=Path)
    parser.add_argument("--baseline", action="store_true", help="compare intended differences before implementation")
    parser.add_argument("--negative-control", choices=("missing", "hash", "stdout"))
    parser.add_argument("--logs", type=Path, default=ROOT / "target/er")
    args = parser.parse_args()
    args.logs.mkdir(parents=True, exist_ok=True)
    folder = Path(mkdtemp(prefix="c", dir=args.logs)).resolve()
    try:
        sys.exit(compare(args, folder))
    except (OSError, ValueError, KeyError, TypeError, subprocess.TimeoutExpired) as error:
        save(folder / "failure.json", {"passed": False, "error": str(error)})
        sys.exit(f"FAIL {error}; logs={folder}")
