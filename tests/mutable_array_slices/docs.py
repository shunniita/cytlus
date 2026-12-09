"""Extract mutable-slice examples and verify their diagnostics and sensor oracles."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests/readonly_array_slices"))
from runtime import FLAGS, run_logged

DOCUMENT = ROOT / "docs/LANGUAGE_SPEC.md"
HARNESS = ROOT / "tests/readonly_array_slices/docs-harness.c"
REJECTED = {
    "overlap": (4, 21, "overlapping reference arguments are not allowed when either is mutable"),
    "duplicate": (4, 21, "overlapping reference arguments are not allowed when either is mutable"),
    "immutable": (4, 17, "cannot create mutable reference to immutable place `a`"),
    "save": (1, 39, "a slice parameter cannot be used as a value"),
    "negative": (1, 45, "slice index `-1` cannot be negative"),
}
MUTATIONS = {
    "four": ("[0, 3, 7, 10]", "[0, 3, 7, 9]", 1),
    "copy": ("[11, 10, 9, 8, 7, 6, 5, 4]", "[11, 10, 9, 8, 7, 6, 5, 3]", 2),
    "original": ("let original: [i32; 8] = [8, 7, 6, 5, 4, 3, 2, 1];",
                 "let original: [i32; 8] = [8, 7, 6, 5, 4, 3, 2, 0];", 3),
}


def extract():
    text = DOCUMENT.read_text(encoding="utf-8")
    section = text.split("### 可変スライス引数\n", 1)[1].split("### 配列値のコピーと代入", 1)[0]
    matches = list(re.finditer(r"<!-- mutable-slice-example: ([a-z]+) -->\n```cytlus\n(.*?)```", section, re.S))
    assert len(matches) == len(re.findall(r"```cytlus\n", section)) == 7, "unmarked or missing example"
    assert {match[1] for match in matches} == set(REJECTED) | {"sensor", "payload"}, "duplicate or unknown example"
    for index, match in enumerate(matches):
        if match[1] in REJECTED:
            line, column, message = REJECTED[match[1]]
            end = matches[index + 1].start() if index + 1 < len(matches) else len(section)
            prose = section[match.end():end]
            assert "error: " + message in prose and f"{line}行{column}列" in prose, match[1]
    return {match[1]: match[2] for match in matches}


def execute(source, profile, directory, stem, expected):
    for tool in ("gcc", "clang"):
        resolved = shutil.which(tool)
        assert resolved, f"{tool} is required"
        obj = directory / f"{stem}-{tool}.o"
        exe = obj.with_suffix(".exe")
        extra = ["-ffreestanding", "-fno-builtin"] if profile == "freestanding" else []
        result = run_logged([resolved, *FLAGS, *extra, "-Dmain=slice_docs_main", "-c", source, "-o", obj],
                            directory, f"{stem}-{tool}-object")
        assert result.returncode == 0, result.stderr
        result = run_logged([resolved, *FLAGS, obj, HARNESS, "-o", exe], directory, f"{stem}-{tool}-link")
        assert result.returncode == 0, result.stderr
        result = run_logged([exe], directory, f"{stem}-{tool}-run")
        assert (result.returncode, result.stdout, result.stderr) == (expected, b"", b""), (
            profile, stem, tool, expected, result.returncode, result.stdout, result.stderr)


def check(compiler, logs):
    blocks = extract()
    logs.mkdir(parents=True, exist_ok=True)
    logs = Path(tempfile.mkdtemp(prefix="run-", dir=logs))
    print(f"logs={logs}", flush=True)
    inputs = [DOCUMENT, HARNESS, compiler, Path(__file__).resolve(), HARNESS.with_name("runtime.py")]
    hashes = {str(path): hashlib.sha256(path.read_bytes()).hexdigest() for path in inputs}
    (logs / "input-hashes.json").write_text(json.dumps(hashes, indent=2) + "\n", encoding="utf-8")
    for tool in ("gcc", "clang"):
        result = run_logged([tool, "--version"], logs, f"{tool}-version")
        assert result.returncode == 0, result.stderr
    examples = {name: (block, 1 if name in REJECTED else 0) for name, block in blocks.items()}
    for name, (before, after, expected) in MUTATIONS.items():
        assert blocks["sensor"].count(before) == 1, before
        examples[f"wrong-{name}"] = (blocks["sensor"].replace(before, after), expected)
    transpiles = 0
    executions = 0
    for profile in ("hosted", "freestanding"):
        directory = logs / profile
        directory.mkdir()
        flags = ["--freestanding"] if profile == "freestanding" else []
        for name, (block, expected) in examples.items():
            source = directory / f"{name}.cyt"
            source.write_text(block, encoding="utf-8")
            result = run_logged([compiler, *flags, source], directory, name + "-transpile")
            transpiles += 1
            if name in REJECTED:
                line, column, message = REJECTED[name]
                diagnostic = result.stderr.decode().replace("\r\n", "\n")
                assert result.returncode == 1 and not result.stdout, (name, result.returncode, result.stdout)
                assert diagnostic.count("error:") == 1 and diagnostic.splitlines()[0] == "error: " + message, diagnostic
                assert f" --> {source}:{line}:{column}\n" in diagnostic, diagnostic
            else:
                assert result.returncode == 0 and not result.stderr, result.stderr
                generated = source.with_suffix(".c")
                generated.write_bytes(result.stdout)
                execute(generated, profile, directory, name, expected)
                executions += 2
    assert all(hashlib.sha256(path.read_bytes()).hexdigest() == hashes[str(path)] for path in inputs), "input changed during check"
    assert (transpiles, executions) == (20, 20), (transpiles, executions)
    summary = {"accepted_examples": 2, "rejected_examples": 5, "negative_controls": 3,
               "profiles": 2, "toolchains": 2, "transpiles": transpiles, "executions": executions, "failures": 0}
    (logs / "summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(f"PASS mutable slice docs: 2 accepted, 5 rejected, 3 negative controls; 20 transpiles, 20 C executions; logs={logs}")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run without -O or PYTHONOPTIMIZE: verification requires assertions")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=lambda value: Path(value).resolve())
    parser.add_argument("logs", type=lambda value: Path(value).resolve())
    args = parser.parse_args()
    check(args.compiler, args.logs)
