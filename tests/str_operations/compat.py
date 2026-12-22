"""Frozen str-operations compatibility; no command writes reference expectations.

Use --through 1.2, 2.2 or 2.4 and --scratch under AI-Temp/work.
The embedded corpus covers hosted/freestanding, not Windows/Linux: run both OSes.
"""
import argparse
import hashlib
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests/c_internal_linkage"))
import compat as linkage

if not __debug__:
    raise RuntimeError("optimized Python disables validation assertions; use Python without -O")

INVENTORY = ROOT / "tests/c_internal_linkage/compat/after.json.gz"
DIGEST = "b79831b797c478938c3eb132f3c8f286a4cf254e778cbde21176df1cdfdc6981"
CHANGED = "tests/char_type/compat/docs/blocks/STD/007.cyt"
STAGES = {"1.2": (), "2.2": tuple(f"{CHANGED}|{p}" for p in ("hosted", "freestanding"))}
STAGES["2.4"] = STAGES["2.2"]  # No string-for input is in this frozen CLI corpus.


class ByteRunner(linkage.Runner):
    """Reuse embedded source/dependency restoration, preserve all output bytes."""
    def run(self, key):
        path, profile = key.split("|")
        args = [str(self.compiler), *(["--freestanding"] if profile == "freestanding" else []), path]
        header = self.scratch / f"raw-header-{next(self.counter)}.h"
        header.unlink(missing_ok=True)
        facts = self.inventory["observations"][key].get("facts", {})
        if linkage.HEADER_MARK in self.inventory["files"][path] or any(
                function["export"] for function in facts.get("functions", [])):
            args += ["--emit-header", str(header)]
        child = subprocess.run(args, cwd=self.stage, env=self.env, capture_output=True, timeout=120)
        return {"exit": child.returncode, "stdout": child.stdout, "stderr": child.stderr,
                "header": header.read_bytes() if header.exists() else None}


def expected(inventory, key):
    record = inventory["observations"][key]
    return record.get("reference") or record["baseline"]


def byte_record(record):
    return {k: v.encode("utf-8") if isinstance(v, str) else v for k, v in record.items()
            if k in ("exit", "stdout", "stderr", "header")}


def differences(want, got):
    if got is None:
        return ["missing observation"]
    return [f"{name} differs" for name in ("exit", "stdout", "stderr", "header") if want[name] != got.get(name)]


def check_all(inventory, results, through):
    problems = []
    keys = set(inventory["observations"])
    problems.extend(f"unexpected observation {key}" for key in results.keys() - keys)
    for key in sorted(keys):
        got = results.get(key)
        if key in STAGES[through]:
            errors = accepted_content(got)
        else:
            errors = differences(byte_record(expected(inventory, key)), got)
        problems.extend(f"{key}: {error}" for error in errors)
    return problems


def accepted_content(got):
    # Independent content oracle, deliberately independent of generated numeric IDs.
    if got is None:
        return ["missing observation"]
    errors = []
    if (got["exit"], got["stderr"], got["header"]) != (0, b"", None):
        errors.append("new acceptance must succeed silently without header")
    for token in (b"main(void)", b"return 0;", b"selected", b"cytlus_generic_fn_"):
        if token not in got["stdout"]:
            errors.append(f"new acceptance missing C content {token!r}")
    return errors


def execute_c(text, cc, folder, stem):
    source = folder / f"{stem}.c"
    executable = folder / (stem + (".exe" if sys.platform == "win32" else ""))
    source.write_bytes(text)
    build = subprocess.run([cc, "-std=c11", str(source), "-o", str(executable)], capture_output=True)
    (folder / f"{stem}.build.log").write_bytes(build.stdout + build.stderr)
    if build.returncode:
        raise RuntimeError(f"{stem}: C build exit {build.returncode}")
    run = subprocess.run([str(executable)], capture_output=True, timeout=30)
    (folder / f"{stem}.run.json").write_text(json.dumps({"exit": run.returncode,
        "stdout_hex": run.stdout.hex(), "stderr_hex": run.stderr.hex()}), encoding="utf-8")
    if (run.returncode, run.stdout, run.stderr) != (0, b"", b""):
        raise RuntimeError(f"{stem}: independent execution oracle failed: {run.returncode}")


def check_new_acceptances(runner, results, through, cc):
    for index, key in enumerate(STAGES[through]):
        if accepted_content(results[key]):
            continue
        execute_c(results[key]["stdout"], cc, runner.scratch, f"original-{index}")
        # Original selected is unused. Observe the chosen value independently of C names.
        path, profile = key.split("|")
        probe = f"str-selection-probe-{index}.cyt"
        source = runner.inventory["files"][path].replace("return 0;",
            'if selected == first { return 0; } return 1;')
        (runner.stage / probe).write_bytes(source.encode("utf-8"))
        args = [str(runner.compiler), *(["--freestanding"] if profile == "freestanding" else []), probe]
        generated = subprocess.run(args, cwd=runner.stage, env=runner.env, capture_output=True, timeout=120)
        if generated.returncode or generated.stderr:
            raise RuntimeError(f"selection probe rejected: {generated.stderr!r}")
        execute_c(generated.stdout, cc, runner.scratch, f"selection-{index}")


def self_test(inventory):
    results = {k: byte_record(expected(inventory, k)) for k in inventory["observations"]}
    assert not check_all(inventory, results, "1.2")
    controls = 0
    for key, record in results.items():
        assert check_all(inventory, {k: v for k, v in results.items() if k != key}, "1.2")
        controls += 1
        for field in ("stdout", "stderr", "header"):
            value = record[field]
            if value is None:
                continue
            mutated = {**record, field: (bytes([value[0] ^ 1]) + value[1:]) if value else b"X"}
            assert differences(record, mutated)
            controls += 1
        assert differences(record, {**record, "exit": record["exit"] + 1})
        controls += 1
    assert len(STAGES["2.2"]) == 2 and STAGES["2.4"] == STAGES["2.2"]
    assert all(expected(inventory, key)["exit"] == 1 for key in STAGES["2.2"])
    print(f"self-test PASS: {len(results)} correct records, {controls} negative controls")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", nargs="?", type=Path)
    parser.add_argument("--through", choices=STAGES, default="1.2")
    parser.add_argument("--scratch", required=True, type=Path)
    parser.add_argument("--cc", default="gcc")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if hashlib.sha256(INVENTORY.read_bytes()).hexdigest() != DIGEST:
        parser.error("frozen inventory SHA256 differs")
    inventory = linkage.load_inventory(path=INVENTORY)
    observations = inventory["observations"]
    assert len(inventory["files"]) == 1196
    assert len({key.split("|")[0] for key in observations}) == 1191
    assert len(observations) == 2382
    assert sum(expected(inventory, key)["exit"] == 0 for key in observations) == 1680
    assert sum(expected(inventory, key)["header"] is not None for key in observations) == 319
    args.scratch.mkdir(parents=True, exist_ok=True)
    if args.self_test:
        self_test(inventory)
        return 0
    if args.compiler is None:
        parser.error("compiler is required")
    runner = ByteRunner(args.compiler.resolve(), inventory, args.scratch)
    results = {key: runner.run(key) for key in sorted(observations)}
    failures = check_all(inventory, results, args.through)
    check_new_acceptances(runner, results, args.through, args.cc)
    serialized = {key: {field: value.hex() if isinstance(value, bytes) else value
        for field, value in record.items()} for key, record in results.items()}
    (args.scratch / "observations.json").write_text(json.dumps(serialized, ensure_ascii=True), encoding="utf-8")
    summary = {"through": args.through, "observations": len(results), "failures": failures,
        "inventory_sha256": DIGEST, "compiler_sha256": hashlib.sha256(args.compiler.read_bytes()).hexdigest()}
    (args.scratch / "summary.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
    for failure in failures:
        print(f"FAIL {failure}")
    print(f"{len(results)} observations; {len(failures)} failures; through {args.through}")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
