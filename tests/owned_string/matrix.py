#!/usr/bin/env python3
"""Explicit owned-string C matrix; every requested configuration runs every group."""
import argparse
import json
from pathlib import Path
import shutil
import sys

import docs
import run as operations
import runtime

HERE = Path(__file__).resolve().parent
KEYS = ("group", "configuration", "profile", "case")
DECODE_CASES = (-1, *range(10, 36))
DECODE_VALID = (0, 0x7f, 0x80, 0x7ff, 0x800, 0xd7ff, 0xe000, 0xffff, 0x10000, 0x10ffff)
DECODE_INVALID = ("80", "bf", "c080", "c1bf", "f5808080", "ff", "c2", "e0", "e0a0",
                  "f0", "f090", "f09080", "c200", "c2c0", "e1807f", "e1ff80",
                  "f18080ff", "f180c080", "e08080", "e09fbf", "f0808080", "f08fbfbf",
                  "eda080", "edbfbf", "f4908080", "f4bfbfbf")


def validate_oracle(raw):
    records = [(chr(scalar).encode("utf-8"), True, scalar) for scalar in DECODE_VALID]
    records += [(bytes.fromhex(data), False, 0) for data in DECODE_INVALID]
    expected = b"".join(bytes((len(data), int(valid))) + data.ljust(4, b"\0")
                        + scalar.to_bytes(4, "little") for data, valid, scalar in records)
    if raw != expected:
        raise ValueError("decoder oracle differs from the fixed UTF-8 boundary and malformed records")


def configurations(requested):
    if not requested:
        raise ValueError("at least one explicit --cc is required")
    return runtime.compiler_configurations(requested)


def key(row):
    return tuple(row[name] for name in KEYS)


def validate(plan, rows, groups, names):
    planned, observed = [key(row) for row in plan], [key(row) for row in rows]
    if not planned or len(set(planned)) != len(planned):
        raise ValueError("empty or duplicate planned execution")
    if len(observed) != len(planned) or set(observed) != set(planned):
        raise ValueError("missing, duplicate or unexpected execution")
    found = [row["group"] for row in groups]
    if len(found) != len(names) or set(found) != set(names):
        raise ValueError("missing, duplicate or unexpected group")
    if any(not row["passed"] or row["exit"] != 0 or row["timed_out"] or row["error"] for row in groups):
        raise ValueError("a group failed, timed out or did not start")
    if any(row["timed_out"] or row["error"] for row in rows):
        raise ValueError("an execution timed out or did not start")


def only(parent, pattern):
    found = [path for path in parent.glob(pattern) if path.is_dir()]
    if len(found) != 1:
        raise ValueError(f"expected exactly one {pattern} directory, found {len(found)}")
    return found[0]


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def inventory(parent):
    groups = []
    for suite in runtime.SUITE_PINS:
        generated = only(parent, suite + "-*")
        expected = runtime.expectations(HERE / suite / "expectations.json", suite)
        if runtime.expectations(generated / "expectations.json", suite) != expected:
            raise ValueError(f"{suite}: copied expectations differ")
        cases = [{"profile": profile, "case": case}
                 for case, profiles in expected.items() for profile in profiles]
        groups.append({"group": suite, "script": "runtime.py", "generated": str(generated),
                       "arguments": ["--suite", suite], "cases": cases})
    documents = {path: (docs.ROOT / path).read_text(encoding="utf-8") for path in docs.EXAMPLES}
    manifest = docs.records(docs.extract(documents))
    for family, script in (("docs", "docs.py"), ("operations", "run.py")):
        directory = only(parent, f"public-{family}-*")
        for entry in ("cli", "library"):
            generated = directory / entry
            if family == "docs":
                if read_json(generated / "manifest.json") != manifest:
                    raise ValueError("generated inputs differ from current documentation")
                cases = [{"profile": item["profile"], "case": item["stem"]} for item in manifest]
            else:
                cases = [{"profile": "freestanding" if name == "freestanding" else "hosted", "case": name}
                         for name in operations.NAMES]
            groups.append({"group": f"{family}-{entry}", "script": script,
                           "generated": str(generated), "arguments": [], "cases": cases})
    generated = only(parent, "decode-*")
    oracle = (generated / "oracle.bin").read_bytes()
    validate_oracle(oracle)
    groups.append({"group": "decode", "generated": str(generated),
                   "cases": [{"profile": profile, "case": str(case)}
                             for profile in runtime.PROFILES for case in DECODE_CASES]})
    for group in groups:
        generated = Path(group["generated"])
        if group["group"] in runtime.SUITE_PINS:
            required = ["hosted.c", "freestanding.c", "driver.c"]
        elif group["group"].startswith("docs-"):
            required = [f"{item['stem']}-{item['profile']}.c" for item in manifest]
        elif group["group"].startswith("operations-"):
            required = [f"{name}.c" for name in operations.NAMES]
        else:
            required = ["gcc-Hosted.c", "gcc-Freestanding.c"]
        for filename in required:
            if not (generated / filename).is_file():
                raise ValueError(f"missing input: {generated / filename}")
    return groups


def plan_rows(groups, requested):
    return [{"group": group["group"], "configuration": cc, **case}
            for group in groups for cc in requested for case in group["cases"]]


def decode(generated, output, requested):
    rows, builds = [], []
    for number, cc in enumerate(requested):
        for profile in runtime.PROFILES:
            directory = output / str(number) / profile
            directory.mkdir(parents=True)
            source = directory / "program.c"
            shutil.copyfile(generated / f"gcc-{profile.title()}.c", source)
            executable = directory / "program.exe"
            command = docs.compile_command(cc, source, executable, profile)
            if command[0] != "cl":
                command.insert(1, "-Wno-unused-function")
            build = runtime.execute(command, directory / "build", 120)
            builds.append({"configuration": cc, "profile": profile, **build})
            if build["exit"] != 0 or build["timed_out"] or build["error"]:
                continue
            for case in DECODE_CASES:
                row = runtime.execute([str(executable), str(generated / "oracle.bin"), str(case)],
                                      directory / str(case), 20)
                rows.append({"configuration": cc, "profile": profile, "case": str(case), **row})
    runtime.save_json(output / "builds.json", builds)
    runtime.save_json(output / "observations.json", rows)
    validate_decode(rows, requested)
    return rows


def validate_decode(rows, requested):
    expected_keys = {(cc, profile, str(case)) for cc in requested
                     for profile in runtime.PROFILES for case in DECODE_CASES}
    observed = [(row["configuration"], row["profile"], row["case"]) for row in rows]
    if len(observed) != len(expected_keys) or set(observed) != expected_keys:
        raise ValueError("missing, duplicate or unexpected decoder execution")
    for row in rows:
        expected_exit = 0 if row["case"] == "-1" else 86 if row["profile"] == "hosted" else 87
        if not runtime.matches(row, {"exit": expected_exit, "stdout": "", "stderr": ""}):
            raise ValueError(f"unexpected decoder execution: {row['configuration']}/{row['profile']}/{row['case']}")


def run_group(group, output, requested):
    generated = Path(group["generated"])
    if group["group"] == "decode":
        output.mkdir(parents=True)
        rows = decode(generated, output, requested)
        return rows, {"exit": 0, "timed_out": False, "error": "", "passed": True}
    command = [sys.executable, "-B", str(HERE / group["script"]), "--generated", str(generated),
               "--output", str(output), *group["arguments"]]
    for cc in requested:
        command += ["--cc", cc]
    # Outer deadline exceeds the existing per-build/per-case deadlines combined.
    timeout = len(requested) * (len(group["cases"]) * 20 + 28 * 120) + 60
    result = runtime.execute(command, output.with_name(output.name + "-runner"), timeout)
    summary = read_json(output / "summary.json") if (output / "summary.json").is_file() else {}
    rows = read_json(output / "observations.json") if (output / "observations.json").is_file() else []
    for row in rows:
        if group["script"] == "docs.py":
            row["case"] = row.pop("stem")
        elif group["script"] == "run.py":
            row["profile"] = "freestanding" if row["case"] == "freestanding" else "hosted"
    result["passed"] = summary.get("passed") is True and summary.get("executions") == len(rows)
    return rows, result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--generated", type=Path, required=True, help="parent containing exactly one generation of each group")
    parser.add_argument("--output", type=Path, required=True, help="new output directory")
    parser.add_argument("--cc", action="append", required=True, help="explicit compiler configuration, repeat for every lane")
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True)  # Never overwrite evidence, including failed evidence.
    summary = {"passed": False, "planned": 0, "executions": 0, "successful_groups": 0}
    rows, results = [], []
    try:
        requested = configurations(args.cc)
        groups = inventory(args.generated.resolve())
        plan = plan_rows(groups, requested)
        runtime.save_json(output / "plan.json", {"configurations": requested, "groups": groups, "executions": plan})
        summary["planned"] = len(plan)
        for group in groups:
            name = group["group"]
            try:
                observed, result = run_group(group, output / name, requested)
                rows.extend({"group": name, **row} for row in observed)
                results.append({"group": name, **result})
            except (OSError, ValueError, KeyError) as error:
                results.append({"group": name, "passed": False, "exit": None,
                                "timed_out": False, "error": str(error)})
            runtime.save_json(output / "groups.json", results)
            runtime.save_json(output / "observations.json", rows)
            print(f"{name}: {'PASS' if results[-1]['passed'] else 'FAIL'}", flush=True)
        validate(plan, rows, results, [group["group"] for group in groups])
        summary.update(passed=True, executions=len(rows), successful_groups=len(results))
    except (OSError, ValueError, KeyError) as error:
        summary["error"] = str(error)
    summary["observed"] = len(rows)
    summary["successful_groups"] = sum(row["passed"] and row["exit"] == 0
                                       and not row["timed_out"] and not row["error"] for row in results)
    runtime.save_json(output / "summary.json", summary)
    print(json.dumps(summary, indent=2))
    return 0 if summary["passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
