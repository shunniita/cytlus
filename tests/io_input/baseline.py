"""Freeze io-input compatibility cases at 7739e97 or compare a candidate CLI."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import sys

REPO = Path(__file__).resolve().parents[2]
START = "7739e97b233ab02818d5994d9413eab5d1aadd9b"
READ = """fn read() -> i32 { return 7; }
#[export] fn run() -> i32 { return read(); }
fn main() -> i32 { return run(); }
"""


def start_helpers(source):
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=source).decode().strip()
    if revision != START or subprocess.check_output(
            ["git", "status", "--porcelain", "--untracked-files=all"], cwd=source):
        raise ValueError(f"expected a clean worktree at {START}")
    return helpers(source)


def helpers(source):
    sys.path.insert(0, str(source / "tests"))
    from io_printf import baseline
    return baseline


def case(name, text, **modules):
    return dict(id=name, entry="main.cyt", files={"main.cyt": text, **modules},
                freestanding=False, emit_header=False)


def extra_cases(source, root):
    # io_print and io_printf both have a verify_float.py. Load io_print's collector first.
    sys.path.insert(0, str(source / "tests/io_printf"))
    import verify_boundaries as boundaries
    import verify_codegen as codegen
    import verify_compat as compat
    import verify_formats as formats
    import docs

    for document in docs.DOCUMENTS:
        for example in docs.read_examples(document):
            if example["name"] == "io-unsupported":
                yield case("doc-io-unsupported", example["source"])
    for name, text, _ in codegen.printf_cases():
        yield case("printf-" + name, text)
    for name, text, _ in codegen.sprintf_cases():
        yield case("sprintf-" + name, text)
    for name, text, _ in boundaries.standalone():
        if name.startswith("chunk-"):
            yield case("boundary-" + name, text)
    yield case("printf-probe", boundaries.PROBE)
    yield case("printf-formats", formats.program(formats.reference(root)))
    yield case("compat-control", compat.CONTROL)
    yield case("compat-error-only", compat.ERROR_ONLY)
    yield case("compat-legacy", compat.LEGACY)
    yield case("compat-local", compat.LOCAL, **{"io.cyt": compat.MODULE})
    yield case("compat-formatted", compat.FORMATTED)
    yield dict(case("freestanding-printf", 'import io;\nfn main() { io.printf("x"); }\n'),
               freestanding=True)
    yield case("user-read", READ)
    yield case("user-read-import-io", "import io;\n" + READ)
    yield case("local-io-read", "import io;\nfn main() -> i32 { return io.read(); }\n",
               **{"io.cyt": "pub fn read() -> i32 { return 7; }\n"})


def observe(base, compiler, inputs, cases, output, log):
    output.mkdir()
    results = {}
    for mode, header in (("plain", False), ("header", True)):
        batch = [dict(item, emit_header=header) for item in cases]
        observed = base.observe(compiler, inputs, batch, output / mode, log)
        results.update({f"{mode}/{name}": record for name, record in observed.items()})
    return results


def counts(results):
    return dict(observations=len(results),
                accepted=sum(record["returncode"] == 0 for record in results.values()),
                headers=sum("cytlus_exports.h" in record["files"] for record in results.values()))


def validate_start(cases, results):
    for item in cases:
        name = item["id"]
        plain, header = (results[f"{mode}/{name}"] for mode in ("plain", "header"))
        if plain["returncode"] == 0:
            if header["returncode"] or "cytlus_exports.h" not in header["files"]:
                raise ValueError(f"{name}: missing start header")
        elif not name.startswith(("sweep/", "doc-", "freestanding", "local_io_missing")):
            raise ValueError(f"{name}: unexpected start rejection")


def freeze(root, source):
    base = start_helpers(source)
    fb = base.fb
    root.mkdir(parents=True)
    log = root / "commands.jsonl"
    fb.execute(["cargo", "build", "--locked", "--target-dir", root / "start-build",
                "--bin", "cytlusc"], source, log).check_returncode()
    compiler = root / "start-build/debug" / ("cytlusc.exe" if sys.platform == "win32" else "cytlusc")
    cases = base.io_cases(source) + base.sweep_cases(source) + list(extra_cases(source, root))
    inputs = root / "inputs"
    base.materialize(source, inputs, cases)
    results = observe(base, compiler, inputs, cases, root / "expected", log)
    validate_start(cases, results)
    manifest = dict(schema=1, revision=START, compiler_sha256=fb.digest(compiler.read_bytes()),
                    cases=cases, inputs=fb.inventory(inputs), expected=results)
    fb.save_json(root / "manifest.json", manifest)
    digest = fb.digest((root / "manifest.json").read_bytes())
    (root / "manifest.sha256").write_bytes((digest + "\n").encode())
    print(json.dumps(dict(revision=START, inputs=len(cases), **counts(results))))


def verify_inventory(fb, root, manifest):
    if fb.inventory(root / "inputs") != manifest["inputs"]:
        raise ValueError(f"{root}: missing, changed or extra input")
    files = {f"{name}/{path}": digest for name, record in manifest["expected"].items()
             for path, digest in record["files"].items()}
    if fb.inventory(root / "expected") != files:
        raise ValueError("frozen output integrity mismatch")


def check(root, compiler, output):
    base = helpers(REPO)
    fb = base.fb
    data = (root / "manifest.json").read_bytes()
    if fb.digest(data) != (root / "manifest.sha256").read_text().strip():
        raise ValueError("frozen manifest integrity mismatch")
    manifest = json.loads(data)
    if manifest["revision"] != START or manifest["schema"] != 1:
        raise ValueError("unexpected baseline revision or schema")
    verify_inventory(fb, root, manifest)
    output.mkdir(parents=True)
    inputs = output / "inputs"
    shutil.copytree(root / "inputs", inputs)
    actual = observe(base, compiler, inputs, manifest["cases"], output / "actual", output / "commands.jsonl")
    differences = fb.compare(manifest["expected"], actual)
    if fb.inventory(inputs) != manifest["inputs"]:
        differences.append("missing, changed or extra candidate input")
    summary = dict(revision=START, compiler=str(compiler), compiler_sha256=fb.digest(compiler.read_bytes()),
                   inputs=len(manifest["cases"]), **counts(actual), differences=sorted(differences),
                   returncode=int(bool(differences)))
    fb.save_json(output / "summary.json", summary)
    print(json.dumps(summary))
    return summary["returncode"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("freeze", "compare"))
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--source", type=Path, default=REPO / "target/wt-io-input-base")
    parser.add_argument("--compiler", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    root = args.baseline.resolve()
    if args.mode == "freeze":
        freeze(root, args.source.resolve())
        return 0
    if args.compiler is None or args.output is None:
        parser.error("compare requires --compiler and --output")
    return check(root, args.compiler.resolve(), args.output.resolve())


if __name__ == "__main__":
    sys.exit(main())
