"""Freeze io-print-float task 1.1 inputs and C from 84a3dbb; compare without rebuilding the oracle."""
import argparse
import copy
import hashlib
import importlib
import io
import json
import shutil
from pathlib import Path
import subprocess
import sys
import zipfile

sys.dont_write_bytecode = True
REPO = Path(__file__).resolve().parents[2]
START = "84a3dbb228a7e65546b73c38133f190483a91a2f"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def save_json(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")


def execute(command, directory, log):
    proc = subprocess.run(list(map(str, command)), cwd=directory, capture_output=True, timeout=600)
    with log.open("a", encoding="utf-8") as stream:
        stream.write(json.dumps(dict(command=list(map(str, command)), cwd=str(directory),
                                     returncode=proc.returncode, stdout=proc.stdout.hex(),
                                     stderr=proc.stderr.hex())) + "\n")
    return proc


def inputs(source):
    """Read generators from the immutable start archive, once, and save their concrete inputs."""
    sys.path.insert(0, str(source / "tests/io_print"))
    run, byte, trait, failure, interop, docs = [importlib.import_module(name) for name in
        ("run", "verify_bytes", "verify_traits", "verify_failures", "verify_os_interop", "docs")]
    result = copy.deepcopy(run.BASELINE_CASES)
    byte_source = [byte.PRELUDE]
    list(byte.exports(byte_source))
    trait_source = [trait.PRELUDE]
    for index, (_, body, _, _) in enumerate(trait.cases(b"\n")):
        trait_source.append(f"#[export] fn case{index}() -> i32 {{ {body} }}")
    generated = {"bytes": "\n".join(byte_source), "traits": "\n".join(trait_source),
                 "interop": interop.SOURCE,
                 "pre-release": byte.PRELUDE + (source / "tests/io_print/pre_release.cyt").read_text(encoding="utf-8")}
    for name, external, template in (("failures", "record", failure.PROBE),
                                     ("trap", "observe", failure.TRAP)):
        text = failure.PRELUDE + f'extern "C" fn {external}(n: i32);\n'
        for suffix, prefix in (("Out", ""), ("Err", "e")):
            text += template.format(suffix=suffix, prefix=prefix)
        generated[name] = text
    for name, text in generated.items():
        result.append(dict(id="io-" + name, files={"main.cyt": text}, entry="main.cyt",
                           freestanding=False, emit_header=False, expect_ok=True))
    for document in docs.DOCUMENTS:
        for example in docs.read_examples(document):
            # This one reaches float output and is intentionally changed by task 3.2.
            if example["name"] == "io-unsupported":
                continue
            result.append(dict(id="doc-" + example["name"], files={"main.cyt": example["source"]},
                               entry="main.cyt", freestanding=example["freestanding"],
                               emit_header=False, expect_ok="diagnostics" not in example))
    return result


def materialize(root, cases):
    for case in cases:
        directory = root / case["id"]
        directory.mkdir(parents=True)
        for name, text in case["files"].items():
            (directory / name).write_bytes(text.encode("utf-8"))


def observe(compiler, corpus, cases, output, log):
    output.mkdir()
    result = {}
    for case in cases:
        directory = corpus / case["id"]
        destination = output / case["id"]
        destination.mkdir()
        command = [compiler]
        if case["freestanding"]:
            command.append("--freestanding")
        command.append(case["entry"])
        if case["emit_header"]:
            command += ["--emit-header", destination / "cytlus_exports.h"]
        proc = execute(command, directory, log)
        if (proc.returncode == 0) != case["expect_ok"]:
            raise RuntimeError(f"{case['id']}: unexpected exit {proc.returncode}: {proc.stderr!r}")
        if case["expect_ok"] and (not proc.stdout or proc.stderr):
            raise RuntimeError(f"{case['id']}: missing C or unexpected diagnostic")
        (destination / "generated.c").write_bytes(proc.stdout)
        (destination / "stderr.bin").write_bytes(proc.stderr)
        names = ["generated.c", "stderr.bin"]
        if case["emit_header"]:
            names.append("cytlus_exports.h")
        result[case["id"]] = dict(returncode=proc.returncode,
            files={name: digest((destination / name).read_bytes()) for name in names})
    return result


def inventory(corpus):
    return {path.relative_to(corpus).as_posix(): digest(path.read_bytes())
            for path in sorted(corpus.rglob("*")) if path.is_file()}


def compare(expected, actual):
    errors = []
    if expected.keys() != actual.keys():
        errors.append("missing or extra input")
    for name in expected.keys() & actual.keys():
        if expected[name] != actual[name]:
            errors.append(name + ": output differs")
    return errors


def freeze(root):
    root.mkdir(parents=True, exist_ok=False)
    log = root / "commands.jsonl"
    proc = subprocess.run(["git", "archive", "--format=zip", START], cwd=REPO, capture_output=True, timeout=120)
    proc.check_returncode()
    archive = proc.stdout
    # The archive itself is retained; its hex is unnecessary duplication in command evidence.
    save_json(root / "archive-command.jsonl", dict(command=["git", "archive", "--format=zip", START],
        returncode=proc.returncode, archive_sha256=digest(archive), stderr=proc.stderr.hex()))
    (root / "start.zip").write_bytes(archive)
    source = root / "start-source"
    with zipfile.ZipFile(io.BytesIO(archive)) as bundle:
        bundle.extractall(source)
    build = execute(["cargo", "build", "--locked", "--manifest-path", source / "Cargo.toml",
                     "--target-dir", root / "start-build", "--bin", "cytlusc"], source, log)
    build.check_returncode()
    compiler = root / "start-build/debug" / ("cytlusc.exe" if sys.platform == "win32" else "cytlusc")
    cases = inputs(source)
    corpus = root / "inputs"
    materialize(corpus, cases)
    observations = observe(compiler, corpus, cases, root / "expected", log)
    manifest = dict(schema=1, revision=START, archive_sha256=digest(archive),
                    compiler_sha256=digest(compiler.read_bytes()), cases=cases,
                    inputs=inventory(corpus), expected=observations,
                    excluded=["io-unsupported: reaches float output, task 3.2 changes rejection"])
    save_json(root / "manifest.json", manifest)
    (root / "manifest.sha256").write_text(digest((root / "manifest.json").read_bytes()) + "\n")
    print(f"Frozen {len(cases)} inputs from {START} at {root}")


def check(root, compiler, output, controls):
    output.mkdir(parents=True, exist_ok=False)
    manifest_bytes = (root / "manifest.json").read_bytes()
    if digest(manifest_bytes) != (root / "manifest.sha256").read_text().strip():
        raise ValueError("frozen manifest integrity mismatch")
    manifest = json.loads(manifest_bytes)
    if manifest["revision"] != START or inventory(root / "inputs") != manifest["inputs"]:
        raise ValueError("frozen input revision/inventory mismatch (missing, changed or extra input)")
    frozen = {case: {"returncode": record["returncode"], "files": {
        name: digest((root / "expected" / case / name).read_bytes()) for name in record["files"]}}
        for case, record in manifest["expected"].items()}
    if compare(manifest["expected"], frozen):
        raise ValueError("frozen output integrity mismatch")
    actual = observe(compiler, root / "inputs", manifest["cases"], output / "actual", output / "commands.jsonl")
    differences = compare(manifest["expected"], actual)
    negative = []
    if controls and not differences:
        first = next(name for name, record in actual.items() if record["returncode"] == 0)
        path = output / "actual" / first / "generated.c"
        original = path.read_bytes()
        path.write_bytes(bytes([original[0] ^ 1]) + original[1:])
        changed = copy.deepcopy(actual)
        changed[first]["files"]["generated.c"] = digest(path.read_bytes())
        negative.append(dict(control="one-byte C mutation", differences=compare(manifest["expected"], changed)))
        path.write_bytes(original)
        missing = copy.deepcopy(actual)
        del missing[first]
        negative.append(dict(control="missing comparison input", differences=compare(manifest["expected"], missing)))
        # Controls use copies; the frozen oracle is never rewritten.
        control_corpus = output / "control-inputs"
        shutil.copytree(root / "inputs", control_corpus)
        input_path = next(control_corpus.rglob("*.cyt"))
        input_path.unlink()
        negative.append(dict(control="missing frozen input", differences=
            ["inventory mismatch"] if inventory(control_corpus) != manifest["inputs"] else []))
        if not all(item["differences"] for item in negative):
            raise RuntimeError("negative control accepted corruption")
    summary = dict(revision=START, compiler=str(compiler), compiler_sha256=digest(compiler.read_bytes()),
                   inputs=len(actual), differences=differences, controls=negative,
                   returncode=int(bool(differences)))
    save_json(output / "summary.json", summary)
    print(json.dumps(summary, ensure_ascii=False))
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
