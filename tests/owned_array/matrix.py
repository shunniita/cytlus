#!/usr/bin/env python3
"""Run every owned-array fixture and documentation example in every requested C configuration.

python3 tests/owned_array/matrix.py --generated RUN_ROOT --output NEW --cc "gcc -std=c99 -O2" ...

RUN_ROOT is the CYTLUS_OWNED_ARRAY_RUN_ROOT of one run of tests/owned_array.rs. An execution counts
only when it was planned, happened exactly once and matched its fixed expectation.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import importlib.util
import json
from pathlib import Path
import shutil
import sys

HERE = Path(__file__).resolve().parent


def load(name):
    spec = importlib.util.spec_from_file_location(f"owned_array_{name}", HERE / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


runner = load("runtime").runner
docs = load("docs")


def only(parent, pattern):
    found = [path for path in parent.glob(pattern) if path.is_dir()]
    docs.require(len(found) == 1, f"expected exactly one {pattern}, found {len(found)}")
    return found[0]


def suite_groups(parent):
    """Map each suite to its generated directory and its planned (profile, case) pairs."""
    groups = {}
    for suite in runner.SUITE_PINS:
        expected = runner.expectations(HERE / suite / "expectations.json", suite)
        cases = {(profile, case) for case, profiles in expected.items() for profile in profiles}
        groups[suite] = (only(parent, f"{suite}-*"), cases)
    return groups


def document_groups(parent):
    generated = only(parent, "docs-*") / "generated"
    rows = docs.records(docs.extract(docs.read_documents()))
    return {"docs": (generated, {(row["profile"], row["stem"]) for row in rows if row["expected"] != "rejected"})}


def run_group(name, generated, configuration, directory):
    inputs = directory / "input"
    inputs.mkdir(parents=True)
    # runtime.py が入力の置き場所へ共通の C を写すので、並行する構成どうしで分ける。
    for path in generated.iterdir():
        if path.is_file():
            shutil.copyfile(path, inputs / path.name)
    script = ["docs.py", "--jobs", "1"] if name == "docs" else ["runtime.py", "--suite", name]
    command = [sys.executable, "-B", str(HERE / script[0]), *script[1:], "--generated", str(inputs),
               "--output", str(directory / "result"), "--cc", configuration]
    result = runner.execute(command, directory / "runner", 900)
    summary = json.loads((directory / "result/summary.json").read_text(encoding="utf-8"))
    observations = directory / "result/observations.json"
    rows = json.loads(observations.read_text(encoding="utf-8")) if observations.exists() else []
    observed = [(row["profile"], row.get("case") or row["stem"]) for row in rows]
    return {"group": name, "configuration": configuration, "observed": observed,
            "passed": result["exit"] == 0 and summary["passed"] is True, "error": summary.get("error", "")}


def problems(groups, configurations, results):
    """Return one line for every group and configuration that is missing, repeated, failed or incomplete."""
    planned = {(name, cc) for name in groups for cc in configurations}
    found = [(row["group"], row["configuration"]) for row in results]
    lines = [f"{name}/{cc}: not run exactly once" for name, cc in planned if found.count((name, cc)) != 1]
    lines += [f"{name}/{cc}: unexpected group" for name, cc in found if (name, cc) not in planned]
    for row in results:
        cases = groups.get(row["group"], (None, set()))[1]
        if not row["passed"]:
            lines.append(f"{row['group']}/{row['configuration']}: failed: {row['error']}")
        elif len(row["observed"]) != len(cases) or set(map(tuple, row["observed"])) != cases:
            lines.append(f"{row['group']}/{row['configuration']}: missing, extra or duplicate execution")
    return sorted(lines)


def controls(groups, configurations, results):
    """Every way of losing a result must be reported."""
    first, *rest = results
    changed = {
        "missing-group": rest,
        "duplicate-group": [*results, first],
        "failed-group": [{**first, "passed": False}, *rest],
        "missing-execution": [{**first, "observed": first["observed"][1:]}, *rest],
        "duplicate-execution": [{**first, "observed": [*first["observed"][1:], first["observed"][1]]}, *rest],
        "other-configuration": [{**first, "configuration": "unlisted"}, *rest],
    }
    return [name for name, rows in changed.items() if not problems(groups, configurations, rows)]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--generated", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True, help="new output directory")
    parser.add_argument("--cc", action="append", required=True)
    parser.add_argument("--jobs", type=int, default=8)
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True)
    configurations = runner.compiler_configurations(args.cc)
    generated = args.generated.resolve()
    groups = {**suite_groups(generated), **document_groups(generated)}
    with ThreadPoolExecutor(args.jobs) as pool:
        # 構成の名前をフォルダーに使うと、Windows のパスの長さの上限を超える。番号は summary.json の順。
        jobs = [pool.submit(run_group, name, generated, cc, output / str(number) / name)
                for name, (generated, _) in groups.items() for number, cc in enumerate(configurations)]
        results = [job.result() for job in jobs]
    failures = problems(groups, configurations, results)
    accepted = [] if failures else controls(groups, configurations, results)
    failures += [f"control was accepted: {name}" for name in accepted]
    summary = {"passed": not failures, "configurations": configurations, "groups": list(groups),
               "planned": sum(len(cases) for _, cases in groups.values()) * len(configurations),
               "matched": sum(len(row["observed"]) for row in results if row["passed"]), "failures": failures}
    runner.save_json(output / "results.json", results)
    runner.save_json(output / "summary.json", summary)
    print(json.dumps({key: value for key, value in summary.items() if key != "groups"}, indent=2))
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
