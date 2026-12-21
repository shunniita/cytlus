"""Record the next baseline only after every output matches the independent reference.

Run with <compiler> --source-revision <commit> to write, or <compiler> --check
to verify the complete inventory. The source revision identifies the compiler,
not the commit that adds the inventory. No compiler probes are enabled here.
"""

import argparse
import gzip
import json
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import compat

AFTER = compat.INVENTORY.with_name("after.json.gz")


def observe(runner, key):
    current = runner.run(key)
    failures = compat.check_observation(runner.inventory, key, current)
    if failures:
        raise ValueError(f"{key}: {failures}")
    result = {"baseline": current._asdict()}
    old = runner.inventory["observations"][key]
    if "facts" not in old:
        return result

    # Resolution precedes selection. Carry the original resolved edges and
    # attributes forward, rebasing only membership and emitted signatures.
    facts = old["facts"]
    kept = compat.freezer.expected_keep(facts)
    if kept != old["reference"]["kept"] or kept != old["expected_keep"]:
        raise ValueError(f"{key}: inconsistent reachability")
    for function in facts["functions"]:
        function["kept_in_baseline"] = function["id"] in kept
    functions = old["reference"]["functions"]
    if current.exit == 0:
        for function in compat.needs_static(old):
            function["static"] = True
            for role in ("prototype", "definition"):
                function[role] = "static " + function[role]
    result.update(facts=facts, expected_keep=kept, keep_changed=False,
                  reference=dict(result["baseline"], kept=kept, functions=functions))
    return result


def freeze(compiler, revision, jobs):
    inventory = compat.load_inventory()
    keys = sorted(inventory["observations"])
    expected = {f"{path}|{profile}" for path in inventory["entries"] for profile in inventory["profiles"]}
    if set(keys) != expected or len(keys) != 2382:
        raise ValueError("incomplete source inventory")
    with tempfile.TemporaryDirectory() as scratch, ThreadPoolExecutor(jobs) as pool:
        runner = compat.Runner(compiler, inventory, Path(scratch))
        observations = dict(zip(keys, pool.map(lambda key: observe(runner, key), keys)))
    metadata = {
        "source_revision": revision,
        "compiler_sha256": compat.freezer.sha256_file(compiler),
        "facts_source": inventory["metadata"]["source_revision"],
        "counts": {
            "inputs": len(inventory["entries"]), "observations": len(keys),
            "baseline_accepted": sum(o["baseline"]["exit"] == 0 for o in observations.values()),
            "rejected_before_keep": sum("facts" not in o for o in observations.values()),
            "keep_changed": 0, "intended_changes": 0,
        },
    }
    return dict(metadata=metadata, profiles=inventory["profiles"], entries=inventory["entries"],
                files=inventory["files"], observations=observations, intended_changes=[])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("--output", type=Path, default=AFTER)
    parser.add_argument("--source-revision")
    parser.add_argument("--check", action="store_true")
    parser.add_argument("-j", "--jobs", type=int, default=8)
    args = parser.parse_args()
    if not args.source_revision and not args.check:
        parser.error("--source-revision is required when writing")
    revision = args.source_revision or compat.load_inventory(args.output)["metadata"]["source_revision"]
    frozen = freeze(args.compiler.resolve(), revision, args.jobs)
    data = json.dumps(frozen, sort_keys=True, separators=(",", ":")).encode()
    if args.check:
        if gzip.decompress(args.output.read_bytes()) != data:
            raise SystemExit("inventory differs")
    else:
        args.output.write_bytes(gzip.compress(data, mtime=0))
    print("verified" if args.check else "saved", frozen["metadata"])


if __name__ == "__main__":
    main()
