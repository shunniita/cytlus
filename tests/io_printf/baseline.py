"""Freeze io-printf task 1.1 inputs and outputs from 23c932d; compare a later compiler against them."""
import argparse
import copy
import importlib
import io
import json
from pathlib import Path
import shutil
import subprocess
import sys
import zipfile

sys.dont_write_bytecode = True
REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "tests/io_print"))
import float_baseline as fb  # noqa: E402

START = "23c932db64cb1af54378c0bfa007ec7f38f70fcb"
EXTRA = [
    dict(id="unused-import-io", files={"main.cyt": "import io;\nfn main() -> i32 {\n    return 0;\n}\n"}),
    dict(id="unused-import-io-header", emit_header=True, files={"main.cyt":
         "import io;\n#[export] fn twice(x: i32) -> i32 {\n    return x * 2;\n}\n"
         "fn main() -> i32 {\n    return twice(2);\n}\n"}),
    dict(id="local-io-printf", files={
        "io.cyt": "pub fn printf(x: i32) -> i32 {\n    return x;\n}\n",
        "main.cyt": "import io;\nfn main() -> i32 {\n    return io.printf(3);\n}\n"}),
    dict(id="freestanding-import-io", freestanding=True,
         files={"main.cyt": "import io;\nfn main() -> i32 {\n    return 0;\n}\n"}),
]


def io_cases(source):
    """io-print and io-print-float inputs, read from the start archive."""
    cases = fb.inputs(source)
    float_verify = importlib.import_module("verify_float")
    cases.append(dict(id="io-float", files={"main.cyt": float_verify.source()}, entry="main.cyt",
                      freestanding=False, emit_header=False))
    for case in EXTRA:
        cases.append({**dict(entry="main.cyt", freestanding=False, emit_header=False), **case})
    for case in cases:
        case.pop("expect_ok", None)
    return cases


def sweep_cases(source):
    """Every tracked .cyt compiled from its own directory, so sibling modules resolve as in the tests."""
    cases = []
    for path in sorted((source / "tests").rglob("*.cyt")):
        directory = path.parent.relative_to(source).as_posix()
        cases.append(dict(id="sweep/" + path.relative_to(source).as_posix(), directory=directory,
                          entry=path.name, freestanding=False, emit_header=False))
    return cases


def materialize(source, corpus, cases):
    copied = set()
    for case in cases:
        if "directory" in case:
            if case["directory"] not in copied:
                copied.add(case["directory"])
                target = corpus / "sweep" / case["directory"]
                target.mkdir(parents=True, exist_ok=True)
                for item in (source / case["directory"]).glob("*.cyt"):
                    shutil.copyfile(item, target / item.name)
            continue
        directory = corpus / case["id"]
        directory.mkdir(parents=True)
        for name, text in case["files"].items():
            (directory / name).write_bytes(text.encode("utf-8"))


def case_dir(corpus, case):
    return corpus / "sweep" / case["directory"] if "directory" in case else corpus / case["id"]


def observe(compiler, corpus, cases, output, log):
    output.mkdir()
    result = {}
    for case in cases:
        destination = output / case["id"]
        destination.mkdir(parents=True)
        if not (case_dir(corpus, case) / case["entry"]).is_file():
            raise RuntimeError(f"{case['id']}: input file is missing")
        command = [compiler] + (["--freestanding"] if case["freestanding"] else []) + [case["entry"]]
        if case["emit_header"]:
            command += ["--emit-header", destination / "cytlus_exports.h"]
        proc = fb.execute(command, case_dir(corpus, case), log)
        (destination / "generated.c").write_bytes(proc.stdout)
        (destination / "stderr.bin").write_bytes(proc.stderr)
        names = ["generated.c", "stderr.bin"]
        if case["emit_header"] and (destination / "cytlus_exports.h").exists():
            names.append("cytlus_exports.h")
        result[case["id"]] = dict(returncode=proc.returncode,
                                  files={name: fb.digest((destination / name).read_bytes()) for name in names})
    return result


def freeze(root):
    root.mkdir(parents=True, exist_ok=False)
    log = root / "commands.jsonl"
    proc = subprocess.run(["git", "archive", "--format=zip", START], cwd=REPO, capture_output=True, timeout=120)
    proc.check_returncode()
    archive = proc.stdout
    (root / "start.zip").write_bytes(archive)
    source = root / "start-source"
    with zipfile.ZipFile(io.BytesIO(archive)) as bundle:
        bundle.extractall(source)
    fb.execute(["cargo", "build", "--locked", "--manifest-path", source / "Cargo.toml",
                "--target-dir", root / "start-build", "--bin", "cytlusc"], source, log).check_returncode()
    compiler = root / "start-build/debug" / ("cytlusc.exe" if sys.platform == "win32" else "cytlusc")
    cases = io_cases(source) + sweep_cases(source)
    corpus = root / "inputs"
    materialize(source, corpus, cases)
    observations = observe(compiler, corpus, cases, root / "expected", log)
    if not any(record["returncode"] == 0 for record in observations.values()):
        raise RuntimeError("no input compiled at the start revision")
    manifest = dict(schema=1, revision=START, archive_sha256=fb.digest(archive),
                    compiler_sha256=fb.digest(compiler.read_bytes()), cases=cases,
                    inputs=fb.inventory(corpus), expected=observations)
    fb.save_json(root / "manifest.json", manifest)
    (root / "manifest.sha256").write_text(fb.digest((root / "manifest.json").read_bytes()) + "\n")
    accepted = sum(record["returncode"] == 0 for record in observations.values())
    print(f"Frozen {len(cases)} inputs ({accepted} accepted) from {START} at {root}")


def check(root, compiler, output, controls):
    output.mkdir(parents=True, exist_ok=False)
    manifest_bytes = (root / "manifest.json").read_bytes()
    if fb.digest(manifest_bytes) != (root / "manifest.sha256").read_text().strip():
        raise ValueError("frozen manifest integrity mismatch")
    manifest = json.loads(manifest_bytes)
    if manifest["revision"] != START or fb.inventory(root / "inputs") != manifest["inputs"]:
        raise ValueError("frozen input revision/inventory mismatch (missing, changed or extra input)")
    frozen = {case: {"returncode": record["returncode"], "files": {
        name: fb.digest((root / "expected" / case / name).read_bytes()) for name in record["files"]}}
        for case, record in manifest["expected"].items()}
    if fb.compare(manifest["expected"], frozen):
        raise ValueError("frozen output integrity mismatch")
    actual = observe(compiler, root / "inputs", manifest["cases"], output / "actual", output / "commands.jsonl")
    differences = fb.compare(manifest["expected"], actual)
    negative = []
    if controls and not differences:
        first = next(name for name, record in actual.items() if record["returncode"] == 0)
        changed = copy.deepcopy(actual)
        changed[first]["files"]["generated.c"] = fb.digest(b"\x01")
        negative.append(dict(control="one-byte C mutation", differences=fb.compare(manifest["expected"], changed)))
        missing = copy.deepcopy(actual)
        del missing[first]
        negative.append(dict(control="missing comparison input",
                             differences=fb.compare(manifest["expected"], missing)))
        control_corpus = output / "control-inputs"
        shutil.copytree(root / "inputs", control_corpus)
        next(control_corpus.rglob("*.cyt")).unlink()
        negative.append(dict(control="missing frozen input", differences=
            ["inventory mismatch"] if fb.inventory(control_corpus) != manifest["inputs"] else []))
        if not all(item["differences"] for item in negative):
            raise RuntimeError("negative control accepted corruption")
    summary = dict(revision=START, compiler=str(compiler), compiler_sha256=fb.digest(compiler.read_bytes()),
                   inputs=len(actual), differences=sorted(differences), controls=negative,
                   returncode=int(bool(differences)))
    fb.save_json(output / "summary.json", summary)
    print(json.dumps(dict(summary, controls=len(negative)), ensure_ascii=False))
    return summary["returncode"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("freeze", "compare", "selftest"))
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--compiler", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    root = args.baseline.resolve()
    if args.mode == "freeze":
        freeze(root)
        return 0
    if args.compiler is None or args.output is None:
        parser.error("compare/selftest require --compiler and --output")
    return check(root, args.compiler.resolve(), args.output.resolve(), args.mode == "selftest")


if __name__ == "__main__":
    sys.exit(main())
