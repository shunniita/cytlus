"""Compare CLI output and ordered diagnostic ranges for two build artifacts."""

import argparse
from hashlib import file_digest
import importlib.util
from itertools import product
import json
from pathlib import Path
from shutil import copytree
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
START = "7f1b651b2af8b2950990c2b11bf6588732e5094d"
PROFILES = ("hosted", "freestanding")
INVENTORY = Path(__file__).with_name("compat") / "inventory.json"
ITERATOR_INVENTORY = "tests/iterator_for/compat/inventory.json"
QUALIFIED = "tests/std_core_functions/compat/qualified"
EXPLICIT_ENTRY = f"{QUALIFIED}/explicit_type.cyt"
MIXED_ENTRY = f"{QUALIFIED}/mixed.cyt"
MIXED_START_REFERENCE = ["undefined function `min`", MIXED_ENTRY, 40, 43]
MIXED_IMPLEMENTATION_REFERENCE = [
    "generic function requires explicit type arguments", MIXED_ENTRY, 36, 43,
]
C_FLAGS = (
    "-std=c99", "-pedantic-errors", "-Werror=implicit-function-declaration",
    "-Werror=unused-function", "-Werror=parentheses", "-Werror=unused-label",
    "-Wall", "-Wextra", "-Werror",
)

sys.dont_write_bytecode = True
sibling_spec = importlib.util.spec_from_file_location(
    "associated_functions_compat", ROOT / "tests/associated_functions/compat.py"
)
sibling = importlib.util.module_from_spec(sibling_spec)
sibling_spec.loader.exec_module(sibling)
from compat import (
    assert_compatible, digest, expect_failure, load_result, result_directory,
    result_hashes, save_result, stage_inputs,
)


def read_pinned_inventory(path, expected_hash):
    data = subprocess.check_output(["git", "show", f"{START}:{path}"], cwd=ROOT)
    if digest(data) != expected_hash:
        raise ValueError(f"upstream inventory hash mismatch: {path}")
    return json.loads(data)


def read_inventory(data):
    inventory = json.loads(data)
    iterator_hash = inventory["iterator_inventory_sha256"]
    iterator = read_pinned_inventory(ITERATOR_INVENTORY, iterator_hash)
    entries, files = {}, {}
    for path, expected_hash in iterator["upstream"].items():
        sibling.merge_inventory(entries, files, read_pinned_inventory(path, expected_hash))
    sibling.merge_inventory(entries, files, iterator)
    if len(entries) != iterator["unique_entries"] or len(files) != iterator["unique_files"]:
        raise ValueError("merged upstream inventory count differs")
    if entries.keys() & inventory["entries"].keys():
        raise ValueError("std-core-functions inventory overlaps upstream entries")
    expected_exits = inventory["expected_exits"]
    versioned = inventory["versioned_expectations"]
    if (expected_exits.keys() & versioned.keys()
            or expected_exits.keys() | versioned.keys() != inventory["entries"].keys()):
        raise ValueError("exit codes and versioned expectations must partition the std-core-functions entries")
    expectations = read_versioned_expectations(versioned)
    sibling.merge_inventory(entries, files, inventory)
    upstream_hashes = {ITERATOR_INVENTORY: iterator_hash, **iterator["upstream"]}
    return entries, files, expected_exits, expectations, upstream_hashes


def read_versioned_expectations(versioned):
    expectations = {}
    for entry, profiles in versioned.items():
        if Path(entry).parent.as_posix() != QUALIFIED or profiles.keys() != set(PROFILES):
            raise ValueError(f"versioned expectations require a dedicated input and both profiles: {entry}")
        for profile, versions in profiles.items():
            if versions.keys() not in ({"start"}, {"start", "current"}):
                raise ValueError(f"invalid expected versions: {entry} [{profile}]")
            if entry in (f"{QUALIFIED}/const_call.cyt", MIXED_ENTRY) and "current" in versions:
                raise ValueError(f"input must be compared against the start observation: {entry} [{profile}]")
            expectations[entry, profile] = versions
    return expectations


def read_artifacts(manifest, expected_commit=None):
    data = manifest.read_bytes()
    record = json.loads(data)
    commit = record["source"]["commit"]
    if record["format"] != 1 or (expected_commit is not None and commit != expected_commit):
        raise ValueError(f"unexpected artifact format or revision: {manifest}")
    artifacts = {}
    for name in ("cli", "rlib", "observer"):
        entry = record["artifacts"][name]
        path = Path(entry["path"])
        if not path.is_absolute():
            raise ValueError(f"expected an absolute {name} path in {manifest}: {path}")
        with path.open("rb") as artifact:
            actual = file_digest(artifact, "sha256").hexdigest()
        if actual != entry["sha256"]:
            raise ValueError(f"{name} SHA-256 mismatch: {path}")
        artifacts[name] = entry
    return {
        "manifest": str(manifest), "sha256": digest(data), "commit": commit,
        "artifacts": artifacts, "tools": record["tools"],
    }


def parse_observer(data):
    payload = json.loads(data.decode("utf-8"))
    if not isinstance(payload, list) or len(payload) != 2:
        raise ValueError("expected observer status and diagnostic list")
    status, diagnostics = payload
    if not isinstance(diagnostics, list):
        raise ValueError("expected a diagnostic list")
    if (status, bool(diagnostics)) not in (("accepted", False), ("rejected", True)):
        raise ValueError("invalid observer status or diagnostic count")
    for diagnostic in diagnostics:
        if not isinstance(diagnostic, list) or len(diagnostic) != 4:
            raise ValueError("expected a diagnostic message, display path and byte range")
        message, path, start, end = diagnostic
        if not all(isinstance(value, str) and value.encode("utf-8") for value in (message, path)):
            raise ValueError("empty or invalid diagnostic message or display path")
        if type(start) is not int or type(end) is not int or not 0 <= start <= end:
            raise ValueError("invalid diagnostic byte range")
    return status, diagnostics


def load_observation(directory):
    cli = load_result(directory)
    if cli[0] == 1 and cli[1]:
        raise ValueError(f"rejected CLI input produced stdout: {directory}")
    if (directory / "observer.exit.txt").read_bytes() != b"0\n" or (directory / "observer.stderr.log").read_bytes():
        raise ValueError(f"observer process failed: {directory}")
    try:
        status, diagnostics = parse_observer((directory / "observer.stdout.log").read_bytes())
    except ValueError as error:
        raise ValueError(f"malformed observer output: {directory}: {error}") from error
    if (cli[0] == 0) != (status == "accepted"):
        raise ValueError(f"CLI and observer acceptance differ: {directory}")
    return cli, diagnostics


def observe(artifacts, inputs, case, directory):
    entry, profile = case
    args = ["--freestanding", entry] if profile == "freestanding" else [entry]
    cli_command = [artifacts["cli"]["path"], *args]
    observer_command = [artifacts["observer"]["path"], *args]
    cli = subprocess.run(cli_command, cwd=inputs, capture_output=True, timeout=30)
    save_result(directory, (cli.returncode, cli.stdout, cli.stderr))
    commands = {"cwd": str(inputs), "cli": cli_command, "observer": observer_command}
    (directory / "commands.json").write_text(json.dumps(commands, indent=2) + "\n", encoding="utf-8")
    observer = subprocess.run(observer_command, cwd=inputs, capture_output=True, timeout=30)
    (directory / "observer.exit.txt").write_bytes(f"{observer.returncode}\n".encode("ascii"))
    (directory / "observer.stdout.log").write_bytes(observer.stdout)
    (directory / "observer.stderr.log").write_bytes(observer.stderr)
    return load_observation(directory)


def check_expectation(case, version, observation, expected):
    cli, diagnostics = observation
    code, stdout, stderr = cli
    if expected["exit_code"] == 0:
        matches = code == 0 and digest(stdout) == expected["generated_c_sha256"]
    elif expected["exit_code"] == 1:
        matches = cli == (1, b"", expected["stderr"].encode("utf-8")) and diagnostics == expected["diagnostics"]
    else:
        raise ValueError(f"invalid expected exit code: {expected['exit_code']}")
    if not matches:
        entry, profile = case
        raise ValueError(f"{version} observation differs: {entry} [{profile}]")


def without_one_diagnostic(diagnostics, diagnostic):
    remaining = diagnostics.copy()
    if diagnostic not in remaining:
        raise ValueError(f"expected reference diagnostic is missing: {diagnostic}")
    remaining.remove(diagnostic)
    return remaining


def compare_case(case, old, new, expected=None):
    old_cli, old_diagnostics = old
    new_cli, new_diagnostics = new
    entry, profile = case
    if expected is not None:
        check_expectation(case, "start", old, expected["start"])
        if entry == MIXED_ENTRY:
            if new_cli[0] != 1 or new_cli[1]:
                raise ValueError(f"mixed input must be rejected without C output: {entry} [{profile}]")
            if without_one_diagnostic(old_diagnostics, MIXED_START_REFERENCE) != without_one_diagnostic(
                new_diagnostics, MIXED_IMPLEMENTATION_REFERENCE
            ):
                raise ValueError(f"remaining diagnostic sequence differs: {entry} [{profile}]")
        else:
            check_expectation(case, "current", new, expected.get("current", expected["start"]))
        return
    assert_compatible(case, old_cli, new_cli)
    if old_diagnostics != new_diagnostics:
        raise ValueError(f"diagnostic sequence differs: {entry} [{profile}]")


def compare_inputs(run, inputs, entries, expected_exits, expectations, versions):
    results = []
    for case in product(entries, PROFILES):
        entry, profile = case
        result = {"entry": entry, "profile": profile}
        observations = {}
        try:
            for version, record in versions.items():
                directory = result_directory(run / version, case)
                cli, diagnostics = observe(record["artifacts"], inputs, case, directory)
                observations[version] = (cli, diagnostics)
                result[version] = {"cli": result_hashes(cli), "diagnostics": diagnostics}
                if entry in expected_exits and cli[0] != expected_exits[entry]:
                    raise ValueError(f"unexpected exit code {cli[0]} for {version}")
            compare_case(case, observations["start"], observations["current"], expectations.get(case))
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            result["failure"] = str(error)
            print(f"FAIL {entry} [{profile}]: {error}", file=sys.stderr)
        results.append(result)
    return results


def check_control(run, case, label, filename, data, message, expected=None):
    old = load_observation(result_directory(run / "start", case))
    original = result_directory(run / "current", case)
    copy = result_directory(run / "negative-controls" / label, case)
    copytree(original, copy)
    (copy / filename).write_bytes(data)
    expect_failure(message, compare_case, case, old, load_observation(copy), expected)
    compare_case(case, old, load_observation(original), expected)


def negative_controls(run):
    prefix = "tests/std_core_functions/compat"
    accepted = (f"{prefix}/switch_accepted.cyt", "hosted")
    rejected = (f"{prefix}/switch_rejected.cyt", "hosted")
    multiline = (f"{prefix}/after_std/main.cyt", "hosted")
    current = run / "current"

    (current_cli, _) = load_observation(result_directory(current, accepted))
    data = current_cli[1]
    changed = bytes([data[0] ^ 1]) + data[1:]
    check_control(run, accepted, "changed-C", "generated.c", changed, "generated C differs:")

    _, diagnostics = load_observation(result_directory(current, rejected))
    if len(diagnostics) < 2 or diagnostics[0] == diagnostics[1]:
        raise ValueError("diagnostic controls need two distinct diagnostics")
    message, path, start, end = diagnostics[0]
    _, multiline_diagnostics = load_observation(result_directory(current, multiline))
    multi_message, multi_path, multi_start, multi_end = multiline_diagnostics[0]
    for label, case, changed in (
        ("diagnostic-count", rejected, diagnostics[:-1]),
        ("diagnostic-order", rejected, [diagnostics[1], diagnostics[0], *diagnostics[2:]]),
        ("diagnostic-wording", rejected, [[message + "!", path, start, end], *diagnostics[1:]]),
        ("diagnostic-range", multiline,
         [[multi_message, multi_path, multi_start, multi_end - 1], *multiline_diagnostics[1:]]),
    ):
        data = (json.dumps(["rejected", changed]) + "\n").encode("utf-8")
        check_control(run, case, label, "observer.stdout.log", data, "diagnostic sequence differs:")
    print("PASS std-core-functions negative controls (5/5 detected; originals match)")


def versioned_controls(run, expectations):
    for profile in PROFILES:
        case = (EXPLICIT_ENTRY, profile)
        rejected = load_observation(result_directory(run / "start", case))
        accepted = load_observation(result_directory(run / "current", case))
        expected = expectations[case]
        start, current = expected["start"], expected["current"]
        compare_case(case, rejected, accepted, expected)
        for version, changed in (
            ("start", {**start, "stderr": start["stderr"] + "!"}),
            ("current", {**current, "generated_c_sha256": "0" * 64}),
        ):
            expect_failure(
                f"{version} observation differs:", compare_case, case, rejected, accepted,
                {**expected, version: changed},
            )
            compare_case(case, rejected, accepted, expected)

        mixed_case = (MIXED_ENTRY, profile)
        _, diagnostics = load_observation(result_directory(run / "current", mixed_case))
        diagnostics.remove(["undefined function `missing`", MIXED_ENTRY, 55, 62])
        data = (json.dumps(["rejected", diagnostics]) + "\n").encode("utf-8")
        check_control(
            run, mixed_case, "missing-diagnostic", "observer.stdout.log", data,
            "remaining diagnostic sequence differs:", expectations[mixed_case],
        )
        print(f"PASS std-core-functions versioned controls [{profile}] (reject -> accept; 3/3 detected; originals match)")


def check_explicit_call(run, expectations, tools):
    for profile in PROFILES:
        case = (EXPLICIT_ENTRY, profile)
        expected = expectations[case]["current"]
        (code, generated, _), _ = load_observation(result_directory(run / "current", case))
        target = expected["call_target"]
        lines = generated.splitlines()
        if (code != 0 or lines.count(f"    return {target}(1, 2);".encode()) != 1
                or lines.count(f"static i32 {target}(i32 a, i32 b) {{".encode()) != 1):
            raise ValueError(f"generated call target differs: {EXPLICIT_ENTRY} [{profile}]")

        directory = run / "explicit" / profile
        directory.mkdir(parents=True)
        (directory / "input.c").write_bytes(generated)
        # Windows の GCC リンカーは拡張長パスの作業ディレクトリに出力できない。
        cwd = Path(str(directory).removeprefix("\\\\?\\"))
        flags = ("-ffreestanding", "-fno-builtin") if profile == "freestanding" else ()
        for compiler in ("gcc", "clang"):
            executable = f"{compiler}.exe"
            build = [tools[compiler]["path"], *C_FLAGS, *flags, "input.c", "-o", executable]
            result = subprocess.run(build, cwd=cwd, capture_output=True, timeout=30)
            if result.returncode or result.stderr:
                raise ValueError(f"{compiler} rejected generated C [{profile}]: {result.stderr!r}")
            command = [str(cwd / executable)]
            result = subprocess.run(command, cwd=cwd, capture_output=True, timeout=30)
            (directory / f"{compiler}.json").write_text(json.dumps({
                "cwd": str(cwd), "build": build, "build_exit": 0, "execute": command,
                "exit": result.returncode, "expected_exit": expected["expected_exit"],
            }, indent=2) + "\n", encoding="utf-8")
            if result.returncode != expected["expected_exit"]:
                raise ValueError(f"{compiler} generated program exited {result.returncode} [{profile}]")
        print(f"PASS std-core-functions explicit call [{profile}] (GCC and Clang exit {expected['expected_exit']})")


def compare(start_manifest, current_manifest, run, check_negatives):
    versions = {
        "start": read_artifacts(start_manifest, START),
        "current": read_artifacts(current_manifest),
    }
    if start_manifest != current_manifest:
        for name, artifact in versions["start"]["artifacts"].items():
            current = Path(versions["current"]["artifacts"][name]["path"])
            if current.samefile(artifact["path"]):
                raise ValueError(f"start and current must use separate {name} artifacts")

    inventory_bytes = INVENTORY.read_bytes()
    entries, files, expected_exits, expectations, upstream_hashes = read_inventory(inventory_bytes)
    run.mkdir(parents=True, exist_ok=False)
    if sys.platform == "win32":
        run = Path("\\\\?\\" + str(run).removeprefix("\\\\?\\"))
    inputs = run / "inputs"
    stage_inputs(ROOT, files, inputs)
    results = compare_inputs(run, inputs, entries, expected_exits, expectations, versions)

    stage_inputs(ROOT, files)
    for path, hashes in files.items():
        if digest((inputs / path).read_bytes()) != hashes[0]:
            raise ValueError(f"staged input hash mismatch: {path}")
    if INVENTORY.read_bytes() != inventory_bytes:
        raise ValueError("inventory changed during comparison")

    summary = {
        "argv": sys.argv,
        "inventory_sha256": digest(inventory_bytes),
        "upstream_inventory_sha256": upstream_hashes,
        "inputs": {path: hashes[0] for path, hashes in files.items()},
        "own_entries": len(expected_exits) + len(expectations) // len(PROFILES),
        "imported_entries": len(entries) - len(expected_exits) - len(expectations) // len(PROFILES),
        "versioned_cases": len(expectations),
        "versions": versions,
        "cases": results,
    }
    (run / "summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    failures = sum("failure" in result for result in results)
    if not failures:
        check_explicit_call(run, expectations, versions["current"]["tools"])
        if check_negatives:
            negative_controls(run)
            versioned_controls(run, expectations)
    print(f"{'FAIL' if failures else 'PASS'} std-core-functions compatibility: "
          f"{len(results) - failures}/{len(results)} cases matched; logs={run}")
    return int(failures > 0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for argument in ("--start-artifacts", "--current-artifacts", "--run-dir"):
        parser.add_argument(argument, required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--negative-controls", action="store_true")
    args = parser.parse_args()
    try:
        sys.exit(compare(args.start_artifacts, args.current_artifacts, args.run_dir, args.negative_controls))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
        sys.exit(f"FAIL std-core-functions compatibility: {error}; logs={args.run_dir}")
