"""Frozen pre-parse-float compatibility corpus; never refresh from a candidate."""
import argparse
import copy
import io
import json
from pathlib import Path
import shutil
import subprocess
import sys
import zipfile

sys.dont_write_bytecode = True
REPO = Path(__file__).resolve().parents[2]
START = "1cd1ac1ba7402ddf576c948e9c9f0e79b279ec77"
import baseline as legacy


def validate(base, root, manifest):
    if manifest["revision"] != START or manifest["schema"] != 1:
        raise ValueError("unexpected baseline revision/schema")
    ids = [item["id"] for item in manifest["cases"]]
    expected = {f"{mode}/{name}" for name in ids for mode in ("plain", "header")}
    if len(ids) != len(set(ids)) or set(manifest["expected"]) != expected:
        raise ValueError("missing or duplicate input/configuration")
    legacy.verify_inventory(base.fb, root, manifest)


def freeze(root, temporary):
    root.mkdir(parents=True)
    temporary.mkdir(parents=True)
    log = root / "commands.jsonl"
    archive = subprocess.check_output(["git", "archive", "--format=zip", START], cwd=REPO)
    (root / "start.zip").write_bytes(archive)
    source = temporary / "source"
    with zipfile.ZipFile(io.BytesIO(archive)) as bundle:
        bundle.extractall(source)
    base = legacy.helpers(source)
    base.fb.execute(["cargo", "build", "--locked", "--manifest-path", source / "Cargo.toml",
                     "--target-dir", temporary / "build", "--bin", "cytlusc"], source, log).check_returncode()
    compiler = temporary / "build/debug" / ("cytlusc.exe" if sys.platform == "win32" else "cytlusc")
    cases = base.io_cases(source) + base.sweep_cases(source) + list(legacy.extra_cases(source, root))
    sys.path.insert(0, str(source / "tests/io_input"))
    import verify_clients
    cases += [legacy.case("stdin-" + name, text) for name, text in verify_clients.programs()]
    base.materialize(source, root / "inputs", cases)
    results = legacy.observe(base, compiler, root / "inputs", cases, root / "expected", log)
    legacy.validate_start(cases, results)
    manifest = dict(schema=1, revision=START, archive_sha256=base.fb.digest(archive),
                    compiler_sha256=base.fb.digest(compiler.read_bytes()), cases=cases,
                    inputs=base.fb.inventory(root / "inputs"), expected=results)
    validate(base, root, manifest)
    base.fb.save_json(root / "manifest.json", manifest)
    (root / "manifest.sha256").write_bytes((base.fb.digest((root / "manifest.json").read_bytes()) + "\n").encode())
    shutil.copyfile(compiler, root / compiler.name)
    print(json.dumps(dict(revision=START, inputs=len(cases), **legacy.counts(results))))


def controls(base, root, manifest, output):
    copy_root = output / "control-copy"
    shutil.copytree(root / "inputs", copy_root / "inputs")
    shutil.copytree(root / "expected", copy_root / "expected")
    passed = []
    generated = next(path for path in (copy_root / "expected").rglob("generated.c") if path.stat().st_size)
    original = generated.read_bytes()
    generated.write_bytes(bytes([original[0] ^ 1]) + original[1:])
    reject(base, copy_root, manifest, "one-byte-output", passed)
    generated.write_bytes(original)
    source = next((copy_root / "inputs").rglob("*.cyt"))
    original = source.read_bytes()
    source.unlink()
    reject(base, copy_root, manifest, "missing-input", passed)
    source.write_bytes(original)
    altered = copy.deepcopy(manifest)
    del altered["expected"][next(iter(altered["expected"]))]
    reject(base, copy_root, altered, "missing-configuration", passed)
    shutil.rmtree(copy_root)
    return passed


def reject(base, root, manifest, name, passed):
    try:
        validate(base, root, manifest)
    except ValueError:
        passed.append(name)
        return
    raise RuntimeError(f"control accepted: {name}")


def compare(root, compiler, output, selftest):
    base = legacy.helpers(REPO)
    raw = (root / "manifest.json").read_bytes()
    if base.fb.digest(raw) != (root / "manifest.sha256").read_text().strip():
        raise ValueError("manifest integrity mismatch")
    manifest = json.loads(raw)
    validate(base, root, manifest)
    output.mkdir(parents=True)
    shutil.copytree(root / "inputs", output / "inputs")
    actual = legacy.observe(base, compiler, output / "inputs", manifest["cases"], output / "actual", output / "commands.jsonl")
    differences = base.fb.compare(manifest["expected"], actual)
    if base.fb.inventory(output / "inputs") != manifest["inputs"]:
        differences.append("candidate input inventory mismatch")
    negative = controls(base, root, manifest, output) if selftest else []
    summary = dict(revision=START, compiler=str(compiler), compiler_sha256=base.fb.digest(compiler.read_bytes()),
                   inputs=len(manifest["cases"]), **legacy.counts(actual), differences=differences,
                   controls=negative, returncode=int(bool(differences)))
    base.fb.save_json(output / "summary.json", summary)
    print(json.dumps(summary))
    return summary["returncode"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("freeze", "compare", "selftest"))
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--temporary", type=Path)
    parser.add_argument("--compiler", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if args.mode == "freeze":
        if args.temporary is None:
            parser.error("freeze requires a unique --temporary archive/build directory")
        freeze(args.baseline.resolve(), args.temporary.resolve())
        return 0
    if args.compiler is None or args.output is None:
        parser.error("compare/selftest require --compiler and --output")
    return compare(args.baseline.resolve(), args.compiler.resolve(), args.output.resolve(), args.mode == "selftest")


if __name__ == "__main__":
    sys.exit(main())
