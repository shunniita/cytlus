"""Compare trait-free CLI observations against the pinned start compiler."""

import argparse
from itertools import product
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
START = "76b9be6d5156a6813cf09ca4b59a6c3822ec980f"
PROFILES = ("hosted", "freestanding")
EXTRA = {
    "identifier_fn_trait": (0, "468545212890afe25767676748fd579aec449d44b961ba8357306d9eb741472b"),
    "identifier_let_impl_self": (0, "eb5c034e08116badf5799374b5f6abe6d7fb02aa19c5eb40a2a01f8f6c124a69"),
    "identifier_struct_impl": (0, "37f811fb986fcf6f21701c312b268a83d6bce6739f5370e0013c875a2e8f4039"),
    "identifier_struct_self": (0, "b33ffba5b021342ee34f360dbeb9099d719380991a164beecaacb70c326c550b"),
    "recovery_trait_call": (1, "a5bccd988efd1ca5397007fda842c67b20fbc547700e9bbf169886b82f9752e9"),
    "recovery_trait_return": (1, "7073276138db51449594845b70a80793fee4429b6f3f256009881fc307727201"),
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
    # The frozen corpus predates trait/impl parsing; docs.py checks the new oracles.
    for example in ("trait", "specialization"):
        path = f"tests/match_patterns/compat/docs/generic_types/{example}/main.cyt"
        del entries[path]
        del files[path]
    for name, (_, expected_hash) in EXTRA.items():
        path = f"tests/traits/compat/{name}.cyt"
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
        if path.startswith("tests/traits/compat/"):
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
        print(f"FAIL trait-bounds compatibility: {len(failures)}/{len(cases)} changed; logs={run}")
        return 1
    if negative_controls:
        run_negative_controls(run, old_results, files, inputs)
    print(
        f"PASS trait-bounds compatibility: {len(cases)} cases, "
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
        sys.exit(f"FAIL trait-bounds compatibility: {error}; logs={args.run}")
