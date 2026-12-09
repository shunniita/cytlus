"""Compare legacy .cyt corpus outputs between baseline 1d2ed3b0 and current CLI."""

import argparse
from itertools import product
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
START = "1d2ed3b00c85f772806dc24e3e63954eeec40bfb"
PROFILES = ("hosted", "freestanding")
INVENTORY_PATHS = (
    "tests/match_patterns/compat/inventory.json",
    "tests/method_syntax/compat/inventory.json",
    "tests/associated_functions/compat/inventory.json",
    "tests/builtin_bounds/compat/inventory.json",
    "tests/arithmetic_bounds/compat/inventory.json",
)

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "tests/match_patterns"))
from compat import (
    assert_compatible,
    baseline,
    digest,
    expect_failure,
    load_result,
    result_directory,
    result_hashes,
    run_compiler,
    save_result,
    stage_inputs,
)


def merge_entries(entries, files, incoming_entries, incoming_files):
    for entry, support in incoming_entries.items():
        if entry in entries and sorted(entries[entry]) != sorted(support):
            raise ValueError(f"conflicting support files for {entry}")
        entries[entry] = list(support)
    for path, hashes in incoming_files.items():
        if path in files and files[path] != hashes:
            # 同一内容が重複登録された場合のみ許容し、不整合は拒否する。
            raise ValueError(f"conflicting hashes for {path}")
        files[path] = list(hashes)


def collect_corpus():
    entries, files, meta = {}, {}, {}
    for inv_path in INVENTORY_PATHS:
        raw = subprocess.check_output(["git", "show", f"{START}:{inv_path}"], cwd=ROOT)
        meta[inv_path] = digest(raw)
        data = json.loads(raw)
        merge_entries(entries, files, data["entries"], data["files"])
    for e2e_path in sorted((ROOT / "tests/e2e/cases").glob("*.cyt")):
        rel = e2e_path.relative_to(ROOT).as_posix()
        data = e2e_path.read_bytes()
        h_raw = digest(data)
        h_lf = digest(data.replace(b"\r\n", b"\n"))
        hashes = [h_raw] if h_raw == h_lf else [h_raw, h_lf]
        if rel not in entries:
            entries[rel] = []
            files[rel] = hashes
    return entries, files, meta


def verify_negative_controls(run_dir, old_results):
    checked = 0
    for label, code, stream, needle in (
        ("changed-C", 0, 1, "generated C differs:"),
        ("changed-diagnostic", 1, 2, "diagnostics differ:"),
    ):
        case, old = next(
            (case, res)
            for case, res in old_results.items()
            if res[0] == code and res[stream] and (code == 0 or not res[1])
        )
        original = load_result(result_directory(run_dir / "current", case))
        changed = list(original)
        payload = changed[stream]
        changed[stream] = bytes([payload[0] ^ 1]) + payload[1:]
        mutated_dir = result_directory(run_dir / "negative-controls" / label, case)
        save_result(mutated_dir, tuple(changed))
        mutated = load_result(mutated_dir)
        expect_failure(needle, assert_compatible, case, old, mutated)
        assert_compatible(case, old, original)
        checked += 1
    print(f"PASS const-bitwise-shifts negative controls ({checked}/2 detected)")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("start", type=Path)
    parser.add_argument("current", type=Path)
    parser.add_argument("--logs", type=Path, default=ROOT / "target/test-logs/const-bitwise-shifts/compat")
    parser.add_argument("--smoke", action="store_true")
    args = parser.parse_args()

    start = args.start.resolve(strict=True)
    current = args.current.resolve(strict=True)
    if start.samefile(current):
        raise ValueError("start and current must be distinct executables")

    entries, files, inv_hashes = collect_corpus()
    if args.smoke:
        keys = sorted(entries)
        rejected = [k for k in keys if "reject" in k or "bad" in k or "nonexhaustive" in k]
        accepted = [k for k in keys if k not in rejected]
        sample = accepted[:2] + rejected[:2]
        entries = {k: entries[k] for k in sample}
        files = {p: files[p] for k, sup in entries.items() for p in (k, *sup)}

    logs = args.logs
    if sys.platform == "win32":
        logs = Path("\\\\?\\" + str(logs.resolve()).removeprefix("\\\\?\\"))
    logs.mkdir(parents=True, exist_ok=True)

    run_dir = logs / "latest-run"
    if run_dir.exists():
        import shutil
        shutil.rmtree(run_dir)
    run_dir.mkdir(parents=True)
    inputs = run_dir / "inputs"
    stage_inputs(ROOT, files, inputs)

    cases = list(product(sorted(entries), PROFILES))
    identity = {
        "start_commit": START,
        "inventory_sha256": inv_hashes,
        "files": files,
        "runner_sha256": digest(Path(__file__).read_bytes()),
        "helper_sha256": digest((ROOT / "tests/match_patterns/compat.py").read_bytes()),
        "start_compiler_sha256": digest(start.read_bytes()),
    }
    old_results = baseline(logs / "baseline-cache", identity, cases, str(start), inputs)
    observations = {}
    for case, old in old_results.items():
        path, profile = case
        new = run_compiler(str(current), inputs, path, profile)
        save_result(result_directory(run_dir / "start", case), old)
        save_result(result_directory(run_dir / "current", case), new)
        assert_compatible(case, old, new)
        observations[f"{path}/{profile}"] = {
            "start": result_hashes(old),
            "current": result_hashes(new),
        }

    verify_negative_controls(run_dir, old_results)
    summary = {
        "passed": True,
        "start_commit": START,
        "entry_count": len(entries),
        "comparison_count": len(cases),
        "diffs": 0,
        "start_compiler_sha256": digest(start.read_bytes()),
        "current_compiler_sha256": digest(current.read_bytes()),
    }
    (run_dir / "summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    (run_dir / "observations.json").write_text(json.dumps(observations, indent=2) + "\n", encoding="utf-8")
    print(f"PASS const-bitwise-shifts compat: {len(entries)} entries x {len(PROFILES)} profiles = {len(cases)} comparisons (0 diffs)")


if __name__ == "__main__":
    main()
